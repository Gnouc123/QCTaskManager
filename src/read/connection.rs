//! Các kết nối TCP, UDP của máy và tiến trình giữ chúng, như lệnh `netstat -ano`.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_SUPPORTED, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};

use crate::model::connection::{Connection, State};
use crate::model::{Key, Process};

/// `AF_INET` và `AF_INET6` trong `ws2def.h`.
const IPV4: u32 = 2;
const IPV6: u32 = 23;
const MAX_ATTEMPTS: u32 = 5;
/// Chừa thêm chỗ cho kết nối mới mở giữa hai lần gọi.
const SPARE: u32 = 4096;

type Owners = HashMap<u32, (Key, Arc<str>)>;

/// Mọi kết nối, và tên những phần Windows không cho đọc. `processes` phải vừa được đọc.
pub fn all(processes: &[Process]) -> Result<(Vec<Connection>, Vec<&'static str>), String> {
    let owners: Owners = processes
        .iter()
        .map(|process| (process.key.pid, (process.key, process.name.clone())))
        .collect();
    let mut found = Vec::new();
    let mut unread = Vec::new();
    let parts = [
        ("TCP", tcp4(&owners)),
        ("TCP IPv6", tcp6(&owners)),
        ("UDP", udp4(&owners)),
        ("UDP IPv6", udp6(&owners)),
    ];
    for (name, part) in parts {
        match part {
            Some(part) => found.extend(part),
            None => unread.push(name),
        }
    }
    match unread.len() {
        4 => Err("Windows không cho đọc kết nối mạng".to_owned()),
        _ => Ok((found, unread)),
    }
}

/// Windows ghi cổng ở hai byte đầu, byte cao trước.
fn port(value: u32) -> u16 {
    u16::from_be((value & 0xFFFF) as u16)
}

fn v4(address: u32, number: u32) -> SocketAddr {
    SocketAddr::new(
        IpAddr::V4(Ipv4Addr::from(address.to_ne_bytes())),
        port(number),
    )
}

fn v6(address: [u8; 16], number: u32) -> SocketAddr {
    SocketAddr::new(IpAddr::V6(Ipv6Addr::from(address)), port(number))
}

fn connection(
    owners: &Owners,
    local: SocketAddr,
    remote: Option<SocketAddr>,
    state: State,
    pid: u32,
) -> Connection {
    Connection {
        local,
        // Khi chỉ chờ kết nối thì đầu kia không có nghĩa.
        remote: remote.filter(|_| state != State::Listening),
        state,
        pid,
        owner: owners.get(&pid).cloned(),
    }
}

fn tcp4(owners: &Owners) -> Option<Vec<Connection>> {
    let rows: Vec<MIB_TCPROW_OWNER_PID> = tcp(IPV4)?;
    let found = rows.iter().map(|row| {
        let local = v4(row.dwLocalAddr, row.dwLocalPort);
        let remote = v4(row.dwRemoteAddr, row.dwRemotePort);
        let state = State::of_tcp(row.dwState);
        connection(owners, local, Some(remote), state, row.dwOwningPid)
    });
    Some(found.collect())
}

fn tcp6(owners: &Owners) -> Option<Vec<Connection>> {
    let rows: Vec<MIB_TCP6ROW_OWNER_PID> = tcp(IPV6)?;
    let found = rows.iter().map(|row| {
        let local = v6(row.ucLocalAddr, row.dwLocalPort);
        let remote = v6(row.ucRemoteAddr, row.dwRemotePort);
        let state = State::of_tcp(row.dwState);
        connection(owners, local, Some(remote), state, row.dwOwningPid)
    });
    Some(found.collect())
}

fn udp4(owners: &Owners) -> Option<Vec<Connection>> {
    let rows: Vec<MIB_UDPROW_OWNER_PID> = udp(IPV4)?;
    let found = rows.iter().map(|row| {
        let local = v4(row.dwLocalAddr, row.dwLocalPort);
        connection(owners, local, None, State::Udp, row.dwOwningPid)
    });
    Some(found.collect())
}

fn udp6(owners: &Owners) -> Option<Vec<Connection>> {
    let rows: Vec<MIB_UDP6ROW_OWNER_PID> = udp(IPV6)?;
    let found = rows.iter().map(|row| {
        let local = v6(row.ucLocalAddr, row.dwLocalPort);
        connection(owners, local, None, State::Udp, row.dwOwningPid)
    });
    Some(found.collect())
}

fn tcp<T: Copy>(family: u32) -> Option<Vec<T>> {
    // SAFETY: `table` chỉ gọi hàm này với vùng nhớ có đúng `size` byte.
    table(|target, size| unsafe {
        GetExtendedTcpTable(target, size, false, family, TCP_TABLE_OWNER_PID_ALL, 0)
    })
}

fn udp<T: Copy>(family: u32) -> Option<Vec<T>> {
    // SAFETY: `table` chỉ gọi hàm này với vùng nhớ có đúng `size` byte.
    table(|target, size| unsafe {
        GetExtendedUdpTable(target, size, false, family, UDP_TABLE_OWNER_PID, 0)
    })
}

/// Gọi `read` tới khi vùng nhớ đủ lớn rồi lấy các dòng. `T` phải là kiểu dòng toàn số của bảng đó.
fn table<T: Copy>(
    read: impl Fn(Option<*mut core::ffi::c_void>, *mut u32) -> u32,
) -> Option<Vec<T>> {
    let mut size = 0u32;
    let mut buffer: Vec<u32> = Vec::new();
    for _ in 0..MAX_ATTEMPTS {
        let target = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast());
        let status = read(target, &mut size);
        if status == NO_ERROR.0 && target.is_some() {
            return rows(&buffer);
        }
        // Máy tắt hẳn IPv6.
        if status == ERROR_NOT_SUPPORTED.0 {
            return Some(Vec::new());
        }
        if status != ERROR_INSUFFICIENT_BUFFER.0 {
            return None;
        }
        size = size.checked_add(SPARE)?;
        buffer = vec![0; (size as usize).div_ceil(4)];
        size = size_of_val(buffer.as_slice()) as u32;
    }
    None
}

/// Mọi bảng đều có số dòng ở bốn byte đầu, rồi tới các dòng.
fn rows<T: Copy>(buffer: &[u32]) -> Option<Vec<T>> {
    const { assert!(align_of::<T>() <= 4) };
    let count = *buffer.first()? as usize;
    let list = &buffer[1..];
    let needed = count.checked_mul(size_of::<T>())?;
    if needed > size_of_val(list) {
        return None;
    }
    let first = list.as_ptr().cast::<T>();
    // SAFETY: vừa kiểm tra `count` dòng nằm gọn trong vùng nhớ; mọi trường của dòng đều là số.
    Some(
        (0..count)
            .map(|at| unsafe { first.add(at).read_unaligned() })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream, UdpSocket};

    use super::*;
    use crate::read::process::Reader;

    #[test]
    fn thay_ket_noi_cua_chinh_minh() {
        for host in ["127.0.0.1:0", "[::1]:0"] {
            let server = TcpListener::bind(host).unwrap();
            let address = server.local_addr().unwrap();
            let client = TcpStream::connect(address).unwrap();
            let udp = UdpSocket::bind(host).unwrap();
            let processes = Reader::new().read().unwrap().processes;
            let (found, unread) = all(&processes).unwrap();
            assert!(unread.is_empty(), "{unread:?}");
            let own = |local: SocketAddr, state: State| {
                found.iter().find(|connection| {
                    connection.local == local
                        && connection.state == state
                        && connection.pid == std::process::id()
                })
            };
            let waiting = own(address, State::Listening).unwrap();
            assert!(waiting.remote.is_none() && waiting.owner.is_some());
            let joined = own(client.local_addr().unwrap(), State::Established).unwrap();
            assert_eq!(joined.remote, Some(address));
            assert_eq!(joined.can_cut(), address.is_ipv4());
            assert!(own(udp.local_addr().unwrap(), State::Udp).is_some());
        }
    }

    #[test]
    fn so_dong_vo_ly_thi_bo() {
        assert!(rows::<[u32; 6]>(&[9, 0, 0]).is_none());
        assert!(rows::<[u32; 6]>(&[]).is_none());
        assert_eq!(rows::<[u32; 2]>(&[1, 5, 6, 7]), Some(vec![[5, 6]]));
    }
}

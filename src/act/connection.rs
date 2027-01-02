//! Ngắt một kết nối mạng.

use std::net::SocketAddr;

use windows::Win32::NetworkManagement::IpHelper::{
    MIB_TCP_STATE_DELETE_TCB, MIB_TCPROW_LH, MIB_TCPROW_LH_0, SetTcpEntry,
};

use crate::model::connection::Connection;
use crate::read::connection;
use crate::read::process::Reader;

/// Hai đầu kết nối có thể đã thuộc về app khác, nên đọc lại ngay trước khi ngắt. Cần quyền quản trị:
/// <https://learn.microsoft.com/windows/win32/api/iphlpapi/nf-iphlpapi-settcpentry>
pub fn cut(target: &Connection) -> Result<(), String> {
    let processes = Reader::new().read()?.processes;
    let (now, _) = connection::all(&processes)?;
    let is_there = now
        .iter()
        .any(|other| other.is_same(target) && other.can_cut());
    let (SocketAddr::V4(local), Some(SocketAddr::V4(remote)), true) =
        (target.local, target.remote, is_there)
    else {
        return Err("Kết nối này đã tự đóng.".to_owned());
    };
    let number = |address: std::net::SocketAddrV4| u32::from_ne_bytes(address.ip().octets());
    let port = |address: std::net::SocketAddrV4| u32::from(address.port().to_be());
    let row = MIB_TCPROW_LH {
        Anonymous: MIB_TCPROW_LH_0 {
            State: MIB_TCP_STATE_DELETE_TCB,
        },
        dwLocalAddr: number(local),
        dwLocalPort: port(local),
        dwRemoteAddr: number(remote),
        dwRemotePort: port(remote),
    };
    // SAFETY: `row` là biến cục bộ đã điền đủ mọi trường.
    match unsafe { SetTcpEntry(&row) } {
        0 => Ok(()),
        // 5: bị từ chối. 317: app không có quyền quản trị.
        5 | 317 => Err("Ngắt kết nối cần quyền quản trị.".to_owned()),
        code => Err(format!("Windows không ngắt được kết nối này (lỗi {code}).")),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{ErrorKind, Read};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    use super::*;
    use crate::win::elevation;

    #[test]
    fn ngat_ket_noi_cua_chinh_minh() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(server.local_addr().unwrap()).unwrap();
        let (_held, _) = server.accept().unwrap();
        let processes = Reader::new().read().unwrap().processes;
        let (all, _) = connection::all(&processes).unwrap();
        let local = client.local_addr().unwrap();
        let target = all
            .iter()
            .find(|c| c.local == local && c.can_cut())
            .unwrap();
        // Cùng hai đầu nhưng của tiến trình khác thì không được ngắt.
        let mut other = target.clone();
        other.owner.as_mut().unwrap().0.created += 1;
        assert!(cut(&other).is_err());
        let result = cut(target);
        if !elevation::is_elevated().unwrap() {
            assert!(result.is_err());
            return;
        }
        result.unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // Kết nối mất thật: đọc ra 0 byte hoặc báo lỗi, không phải hết giờ chờ.
        match client.read(&mut [0; 1]) {
            Ok(count) => assert_eq!(count, 0),
            Err(error) => assert!(
                !matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
                "{error}"
            ),
        }
        assert!(cut(target).is_err());
    }
}

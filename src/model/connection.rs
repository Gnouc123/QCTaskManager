//! Một kết nối mạng và cách viết nó. Không gọi Windows nên thử được ở mọi hệ điều hành.

use std::net::SocketAddr;
use std::sync::Arc;

use super::Key;

/// Trạng thái TCP theo thứ tự số của `MIB_TCP_STATE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Listening,
    Established,
    /// Đang mở, tức là đã gửi lời mời và chờ trả lời.
    Opening,
    /// Một trong hai bên đã đóng.
    Closing,
    /// UDP không có kết nối.
    Udp,
    Unknown,
}

impl State {
    /// <https://learn.microsoft.com/windows/win32/api/tcpmib/ns-tcpmib-mib_tcprow_owner_pid>
    pub fn of_tcp(state: u32) -> Self {
        match state {
            2 => Self::Listening,
            3 | 4 => Self::Opening,
            5 => Self::Established,
            1 | 6..=12 => Self::Closing,
            _ => Self::Unknown,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Listening => "Chờ kết nối",
            Self::Established => "Đang kết nối",
            Self::Opening => "Đang mở",
            Self::Closing => "Đang đóng",
            Self::Udp => "",
            Self::Unknown => "Không rõ",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub local: SocketAddr,
    /// `None` khi chỉ chờ kết nối hoặc là UDP.
    pub remote: Option<SocketAddr>,
    pub state: State,
    pub pid: u32,
    /// Tiến trình giữ kết nối. `None` khi nó vừa đóng; lúc đó PID là 0.
    pub owner: Option<(Key, Arc<str>)>,
}

impl Connection {
    pub fn is_tcp(&self) -> bool {
        self.state != State::Udp
    }

    pub fn app(&self) -> String {
        match &self.owner {
            Some((_, name)) => name.to_string(),
            None if self.pid == 0 => "(app đã đóng)".to_owned(),
            None => "Không đọc được".to_owned(),
        }
    }

    pub fn protocol(&self) -> &'static str {
        match (self.is_tcp(), self.local.is_ipv4()) {
            (true, true) => "TCP",
            (true, false) => "TCP IPv6",
            (false, true) => "UDP",
            (false, false) => "UDP IPv6",
        }
    }

    /// Windows chỉ có hàm ngắt kết nối TCP IPv4, và chỉ ngắt khi hai đầu đang nối.
    pub fn can_cut(&self) -> bool {
        let is_joined = matches!(self.state, State::Established | State::Opening);
        is_joined && self.local.is_ipv4() && self.remote.is_some() && self.owner.is_some()
    }

    /// Cùng hai đầu và cùng tiến trình.
    pub fn is_same(&self, other: &Self) -> bool {
        let key = |connection: &Self| connection.owner.as_ref().map(|(key, _)| *key);
        (self.local, self.remote, self.is_tcp(), key(self))
            == (other.local, other.remote, other.is_tcp(), key(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(local: &str, remote: Option<&str>, state: State) -> Connection {
        Connection {
            local: local.parse().unwrap(),
            remote: remote.map(|text| text.parse().unwrap()),
            state,
            pid: 9,
            owner: Some((Key { pid: 9, created: 1 }, "a.exe".into())),
        }
    }

    #[test]
    fn chi_ngat_tcp_ipv4_dang_noi() {
        let (here, there) = ("10.0.0.2:5000", Some("1.2.3.4:443"));
        let joined = connection(here, there, State::Established);
        assert!(joined.can_cut());
        assert!(!connection(here, None, State::Listening).can_cut());
        assert!(!connection(here, there, State::Closing).can_cut());
        assert!(!connection(here, None, State::Udp).can_cut());
        assert!(!connection("[::1]:5000", Some("[::1]:443"), State::Established).can_cut());
        let orphan = Connection {
            owner: None,
            ..joined.clone()
        };
        assert!(!orphan.can_cut() && !orphan.is_same(&joined));
        assert!(joined.is_same(&connection(here, there, State::Closing)));
    }

    #[test]
    fn viet_ten() {
        assert_eq!(State::of_tcp(5), State::Established);
        assert_eq!(State::of_tcp(99), State::Unknown);
        assert_eq!(
            connection("[::]:5", None, State::Udp).protocol(),
            "UDP IPv6"
        );
        assert_eq!(
            connection("0.0.0.0:5", None, State::Listening).protocol(),
            "TCP"
        );
    }
}

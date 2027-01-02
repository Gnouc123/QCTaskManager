//! Tab Kết nối mạng: app nào đang nối tới đâu, và ngắt từng kết nối.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::net::SocketAddr;

use windows::Win32::Foundation::POINT;
use windows::core::w;

use super::actions::{self, Button, Choice, Done};
use super::table::{self, Column, Line, Table};
use super::{Controls, dialogs, processes};
use crate::act;
use crate::model::connection::Connection;
use crate::win::elevation;

pub const HEADS: [Column; 6] = [
    Column::new("App", 140, false),
    Column::new("Loại", 70, false),
    Column::new("Máy này", 145, false),
    Column::new("Đầu bên kia", 150, false),
    Column::new("Trạng thái", 105, false),
    Column::new("PID", 70, true),
];

impl Line for Connection {
    type Key = (bool, SocketAddr, Option<SocketAddr>, u32);

    fn key(&self) -> Self::Key {
        (self.is_tcp(), self.local, self.remote, self.pid)
    }

    fn text(&self, column: usize) -> String {
        match column {
            0 => self.app(),
            1 => self.protocol().to_owned(),
            2 => self.local.to_string(),
            3 => self.remote.map_or(String::new(), |to| to.to_string()),
            4 => self.state.text().to_owned(),
            _ => self.pid.to_string(),
        }
    }

    fn compare(&self, other: &Self, column: usize) -> Ordering {
        match column {
            2 => self.local.cmp(&other.local),
            3 => self.remote.cmp(&other.remote),
            4 => self.state.cmp(&other.state),
            5 => self.pid.cmp(&other.pid),
            _ => table::by_text(self, other, column),
        }
    }
}

thread_local! {
    pub static TABLE: RefCell<Option<Table<Connection>>> = const { RefCell::new(None) };
}

pub fn button() -> Button {
    let text = w!("Ngắt kết nối");
    let Some(can_cut) = table::selected(&TABLE, Connection::can_cut) else {
        return Button::off(text);
    };
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    Button {
        text,
        is_enabled: can_cut && is_elevated,
        note: match (can_cut, is_elevated) {
            (true, true) => None,
            (true, false) => {
                Some("Ngắt kết nối cần quyền quản trị. Chọn Tệp > Mở lại với quyền quản trị.")
            }
            (false, _) => Some("Windows chỉ cho ngắt kết nối TCP đang nối, không phải IPv6."),
        },
    }
}

pub fn press(controls: Controls) {
    let Some(target) = table::selected(&TABLE, Connection::clone) else {
        return;
    };
    let (Some(remote), app) = (target.remote, target.app()) else {
        return;
    };
    if dialogs::ask(
        controls.window,
        &format!("Ngắt kết nối của {app}?"),
        &format!(
            "Kết nối tới {remote} sẽ dừng ngay. Việc đang tải hoặc gửi qua nó sẽ hỏng. App vẫn chạy và \
             có thể tự nối lại."
        ),
        "Ngắt kết nối",
        "Hủy",
        true,
    ) {
        actions::start(controls, "Đang ngắt kết nối...", move || {
            let result = act::connection::cut(&target);
            Done::Change(result.map(|()| format!("Đã ngắt kết nối của {app} tới {remote}.")))
        });
    }
}

pub fn context_menu(controls: Controls, place: POINT) {
    let Some(owner) = table::selected(&TABLE, |line| line.owner.as_ref().map(|(key, _)| *key))
    else {
        return;
    };
    let can_cut = !actions::is_busy() && button().is_enabled;
    let chosen = actions::popup(
        controls.window,
        place,
        &[
            Choice::new(1, w!("&Ngắt kết nối..."), can_cut),
            Choice::new(2, w!("&Tới app này"), owner.is_some()),
            Choice::LINE,
            Choice::new(3, w!("&Chép dòng này"), true),
        ],
    );
    match (chosen, owner) {
        (1, _) => press(controls),
        (2, Some(key)) => processes::reveal_process(key),
        (3, _) => {
            if let Some(line) = table::selected_line(&TABLE) {
                actions::copy(controls.window, &line);
            }
        }
        _ => {}
    }
}

pub fn on_tick(list: Vec<Connection>, unread: &[&str]) {
    let joined = list.iter().filter(|line| line.remote.is_some()).count();
    let waiting = list.len() - joined;
    let mut text = format!("{joined} kết nối, {waiting} cổng đang mở");
    if !unread.is_empty() {
        text += &format!(". Không đọc được {}", unread.join(", "));
    }
    processes::set_status(text);
    table::fill(&TABLE, list);
}

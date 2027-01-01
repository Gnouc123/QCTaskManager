//! Nhận ra hai chương trình làm giao diện của QCsearch: thanh tác vụ và người canh. Chỉ đọc, và chỉ gọi
//! khi người dùng bấm, không gọi theo nhịp đọc.
//!
//! Tên file và thư mục dưới đây do QCsearch đặt; hai app phải dùng đúng một tên.

use windows::Win32::UI::Shell::FOLDERID_ProgramFiles;
use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;

use super::{path, process, session};
use crate::model::{Key, rules};
use crate::win::link::known_folder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// Thanh tác vụ.
    Bar,
    /// Người canh, mở lại thanh khi thanh tắt.
    Shell,
}

impl Program {
    const ALL: [Self; 2] = [Self::Bar, Self::Shell];

    fn file(self) -> &'static str {
        match self {
            Self::Bar => "qcbar.exe",
            Self::Shell => "qcshell.exe",
        }
    }

    /// Nơi QCsearch cài file này.
    pub fn path(self) -> Option<String> {
        let folder = known_folder(&FOLDERID_ProgramFiles)?;
        Some(format!(r"{folder}\QCsearch\{}", self.file()))
    }

    /// Các tiến trình chạy từ đúng file này, trong phiên đăng nhập này.
    pub fn running(self) -> Vec<Key> {
        let (Some(path), Some(own)) = (self.path(), session::own()) else {
            return Vec::new();
        };
        let Ok(list) = process::Reader::new().read() else {
            return Vec::new();
        };
        list.processes
            .iter()
            .filter(|process| {
                process.session == own
                    && process.name.eq_ignore_ascii_case(self.file())
                    && path::from_process(process.key.pid)
                        .is_some_and(|found| found.eq_ignore_ascii_case(&path))
            })
            .map(|process| process.key)
            .collect()
    }
}

/// Windows đang có Explorer, hoặc app khác đăng ký như Explorer, giữ màn hình nền.
pub fn has_explorer() -> bool {
    // SAFETY: hàm không nhận tham số.
    !unsafe { GetShellWindow() }.is_invalid()
}

/// QCsearch đang làm giao diện thay Explorer. Còn Explorer thì trả lời ngay, không đọc tiến trình nào.
pub fn is_shell() -> bool {
    !has_explorer() && !Program::Shell.running().is_empty()
}

/// Tiến trình này là chương trình nào của QCsearch. Trùng tên mà không đọc được đường dẫn thì coi như
/// đúng, vì hỏi thừa một câu tốt hơn mất thanh tác vụ.
pub fn which(pid: u32, name: &str, path: Option<&str>) -> Option<Program> {
    let name = path.map_or(name, rules::file_name);
    let program = Program::ALL
        .into_iter()
        .find(|program| program.file().eq_ignore_ascii_case(name))?;
    let found = match path {
        Some(path) => Some(path.to_owned()),
        None => path::from_process(pid),
    };
    let is_right = match (found, program.path()) {
        (Some(found), Some(path)) => found.eq_ignore_ascii_case(&path),
        _ => true,
    };
    is_right.then_some(program)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dung_thu_muc_moi_nhan() {
        let bar = Program::Bar.path().unwrap();
        assert!(bar.ends_with(r"\QCsearch\qcbar.exe"), "{bar}");
        let which = |path: &str| which(0, "", Some(path));
        assert_eq!(which(&bar.to_uppercase()), Some(Program::Bar));
        let shell = Program::Shell.path().unwrap();
        assert_eq!(which(&shell), Some(Program::Shell));
        assert_eq!(which(r"D:\QCsearch\qcbar.exe"), None);
        assert_eq!(which(&bar.replace("qcbar", "qcsearch")), None);
        // Không đọc được đường dẫn.
        assert_eq!(super::which(0, "QCBAR.EXE", None), Some(Program::Bar));
        assert_eq!(super::which(0, "notepad.exe", None), None);
    }
}

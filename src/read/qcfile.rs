//! Nhận ra QCfile, app quản lý file của cùng tác giả, để đóng nó cho đúng. Chỉ đọc, và chỉ gọi khi
//! người dùng bấm, không gọi theo nhịp đọc.
//!
//! Tên lớp cửa sổ và tên thuộc tính dưới đây do QCfile đặt; hai app phải dùng đúng một tên.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetPropW, GetWindowThreadProcessId, HWND_MESSAGE, IsWindowVisible,
};
use windows::core::{PCWSTR, w};

use super::path;
use crate::model::rules;
use crate::model::tweak::Value;
use crate::win::registry::{self, Hive};

/// Cửa sổ ẩn của `qcfile.exe --canh`, phần chạy nền chuyển cửa sổ Explorer sang QCfile.
pub const WATCHER: PCWSTR = w!("QCfileCanh");
pub const MAIN: PCWSTR = w!("QCfileWindow");
/// Có ở cửa sổ chính khi đang có việc sửa file chưa xong (QCfile từ 1.8.0).
pub const WORKING: PCWSTR = w!("QCfileDangLam");

/// Hộp tiến độ của Windows, hiện riêng khi việc chép kéo dài vài giây. Tên lớp thấy được trên máy ảo
/// Windows Server 2022, Microsoft không ghi trong tài liệu.
pub const PROGRESS: PCWSTR = w!("OperationStatusWindow");

/// Cửa sổ có thể đổi thứ tự trong lúc tìm, nên phải có giới hạn để không tìm mãi.
const MOST: usize = 100;

/// PID của các tiến trình `qcfile.exe --canh`.
pub fn watchers() -> Vec<u32> {
    find(Some(HWND_MESSAGE), WATCHER).map(pid_of).collect()
}

/// QCfile này đang làm dở việc với file: có thuộc tính báo đang làm, hoặc cửa sổ đang ẩn, vì QCfile
/// trước 1.8.0 nhận lệnh đóng thì ẩn đi, làm xong mới thoát.
pub fn is_working(pid: u32) -> bool {
    find(None, MAIN).any(|window| {
        // SAFETY: hai hàm chỉ hỏi thông tin; cửa sổ đã mất thì chúng trả về rỗng.
        let is_busy = unsafe {
            !GetPropW(window, WORKING).is_invalid() || !IsWindowVisible(window).as_bool()
        };
        // Hỏi PID sau cùng: cửa sổ vừa mất thì PID là 0, không bị coi là đang ẩn.
        is_busy && pid_of(window) == pid
    })
}

/// Đây là hộp tiến độ chép file của QCfile. Nó không hỏi gì, và bấm X ở nó là dừng việc chép.
pub fn is_progress(window: isize, pid: u32) -> bool {
    find(None, PROGRESS).any(|progress| progress.0 as isize == window)
        && find(None, MAIN).any(|main| pid_of(main) == pid)
}

/// `qcfile.exe` đang chạy, hoặc file mà `Thay Explorer.cmd` của QCfile đã ghi vào registry. QCfile không có
/// bộ cài nên không có chỗ nào khác để tìm.
pub fn installed() -> Option<String> {
    let open = [(None, MAIN), (Some(HWND_MESSAGE), WATCHER)]
        .into_iter()
        .flat_map(|(parent, class)| find(parent, class))
        .filter_map(|window| path::from_process(pid_of(window)));
    let written = [
        (r"Software\Microsoft\Windows\CurrentVersion\Run", "QCfile"),
        (r"Software\Classes\Directory\shell\open\command", ""),
    ]
    .into_iter()
    .filter_map(
        |(key, name)| match registry::lookup(Hive::CurrentUser, key, name) {
            Ok(Some(Value::Text(line))) => Some(rules::split_command(&line, |_| false)?.0),
            _ => None,
        },
    );
    open.chain(written).find(|path| {
        // App khác cũng có thể ghi vào mục mở thư mục.
        rules::file_name(path).eq_ignore_ascii_case("qcfile.exe")
            && std::path::Path::new(path).is_absolute()
            && std::path::Path::new(path).is_file()
    })
}

fn find(parent: Option<HWND>, class: PCWSTR) -> impl Iterator<Item = HWND> {
    // SAFETY: tên lớp là chuỗi tĩnh; không còn cửa sổ nào thì hàm báo lỗi.
    let next = move |after: Option<HWND>| unsafe {
        FindWindowExW(parent, after, class, PCWSTR::null()).ok()
    };
    std::iter::successors(next(None), move |window| next(Some(*window))).take(MOST)
}

fn pid_of(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` là biến cục bộ; cửa sổ đã mất thì nó vẫn là 0.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

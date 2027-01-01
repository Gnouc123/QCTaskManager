//! Khởi động lại thanh tác vụ của QCsearch, khi QCsearch làm giao diện thay Explorer.
//!
//! `qcshell.exe` đếm mọi lần thanh tắt, kể cả tắt êm: 3 lần trong 60 giây là nó trả lại Explorer. Vì vậy
//! hai lần khởi động lại phải cách nhau ít nhất `REST`. Ở đây không đóng ngang `qcbar.exe` và không đụng
//! tới `qcshell.exe`.

use std::sync::{Mutex, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

use super::run;
use crate::model::Key;
use crate::read::qcsearch::{self, Program};
use crate::read::system;
use crate::win::elevation;

/// Khóa lệnh này sau mỗi lần làm xong.
const REST: Duration = Duration::from_secs(30);
/// Thời gian cho thanh tự tắt.
const END: Duration = Duration::from_secs(10);
/// Thời gian chờ qcshell tự mở lại thanh.
const GRACE: Duration = Duration::from_secs(5);
const RETURN: Duration = Duration::from_secs(10);
/// Thanh phải chạy được chừng này mới coi là đã trở lại, không phải vừa mở đã tắt.
const STEADY: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(200);

/// Lúc lần khởi động lại gần nhất xong.
static LAST: Mutex<Option<Instant>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// App đang có quyền quản trị nên thanh do nó mở cũng sẽ có quyền đó.
    Elevated,
    /// Thanh cũ không chịu tắt.
    NotClosed,
    /// qcshell đã dừng, hoặc đã trả lại Explorer.
    NoShell,
    /// Thanh chưa trở lại.
    NotBack,
}

/// Số giây còn phải chờ trước khi được khởi động lại lần nữa. Xét cả tuổi của thanh đang chạy, vì nó có
/// thể vừa tự tắt, hoặc QCTaskManager vừa được đóng rồi mở lại.
pub fn wait_left() -> Option<u64> {
    let last = *LAST.lock().unwrap_or_else(PoisonError::into_inner);
    // SAFETY: hàm không nhận tham số.
    let now = system::ticks(unsafe { GetSystemTimeAsFileTime() });
    let ages = Program::Bar
        .running()
        .into_iter()
        .map(|key| Duration::from_nanos(now.saturating_sub(key.created).saturating_mul(100)));
    let youngest = ages.chain(last.map(|last| last.elapsed())).min()?;
    let left = REST.checked_sub(youngest)?;
    Some(left.as_secs() + 1)
}

/// Hàm này có thể chờ gần 40 giây nên không được gọi trên luồng giao diện.
pub fn restart() -> Result<(), Failure> {
    // Không biết chắc quyền của mình thì cũng không làm.
    if elevation::is_elevated().unwrap_or(true) {
        return Err(Failure::Elevated);
    }
    restart_any()
}

fn restart_any() -> Result<(), Failure> {
    let result = close_and_wait();
    // Tính từ lúc xong, để các lần thanh tắt luôn cách nhau hơn 30 giây.
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    result
}

fn close_and_wait() -> Result<(), Failure> {
    let path = Program::Bar.path().ok_or(Failure::NotBack)?;
    let old = Program::Bar.running();
    if !old.is_empty() {
        // Lệnh này cũng là một tiến trình qcbar.exe: phải đợi chính nó thoát, kẻo tưởng nó là thanh mới.
        let has_run = run::wait(&path, "--dong", END).unwrap_or(false);
        if !has_run || !wait_gone(&old) {
            return Err(Failure::NotClosed);
        }
    }
    if wait_back(GRACE) {
        return Ok(());
    }
    if !qcsearch::is_shell() {
        return Err(Failure::NoShell);
    }
    run::open(&path, "--thay", false).map_err(|_| Failure::NotBack)?;
    match wait_back(RETURN) {
        true => Ok(()),
        false => Err(Failure::NotBack),
    }
}

fn wait_gone(old: &[Key]) -> bool {
    let started = Instant::now();
    while Program::Bar.running().iter().any(|key| old.contains(key)) {
        if started.elapsed() >= END {
            return false;
        }
        sleep(POLL);
    }
    true
}

/// Chờ tới khi có một thanh chạy ổn định. Hết giờ mà vừa thấy thanh thì chờ thêm cho biết chắc.
fn wait_back(time: Duration) -> bool {
    let started = Instant::now();
    let mut seen: Option<(Key, Instant)> = None;
    loop {
        let running = Program::Bar.running();
        seen = match seen {
            Some((key, since)) if running.contains(&key) => {
                if since.elapsed() >= STEADY {
                    return true;
                }
                Some((key, since))
            }
            _ => running.first().map(|key| (*key, Instant::now())),
        };
        if seen.is_none() && started.elapsed() >= time {
            return false;
        }
        // Thanh cứ mở rồi tắt liên tục thì cũng phải dừng chờ.
        if started.elapsed() >= time + GRACE {
            return false;
        }
        sleep(POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cần Explorer đã tắt và hai chương trình giả ở thư mục của QCsearch: `scripts/thu-khong-explorer.ps1`
    /// dựng sẵn trên máy ảo của GitHub rồi gọi bài này.
    #[test]
    #[ignore = "cần máy ảo đã tắt Explorer"]
    fn khoi_dong_lai_thanh_that() {
        assert!(qcsearch::is_shell());
        let (old, shell) = (Program::Bar.running(), Program::Shell.running());
        assert_eq!(wait_left(), None);
        let started = Instant::now();
        assert_eq!(restart_any(), Ok(()));
        let new = Program::Bar.running();
        println!("Thanh: {old:?} thành {new:?} sau {:?}", started.elapsed());
        assert!(new.len() == 1 && !old.contains(&new[0]));
        assert_eq!(Program::Shell.running(), shell);
        assert!(wait_left().is_some_and(|left| (25..=31).contains(&left)));
    }
}

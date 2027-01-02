//! Đóng nhẹ như bấm nút X, và buộc đóng.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    PROCESS_ACCESS_RIGHTS, PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE, WM_NULL,
};

use super::guard::{Checked, Refusal, Target, open_all};
use crate::read::window::{self, Window};
use crate::read::{qcfile, qcsearch};

/// Thời gian cho app tự đóng.
const WAIT: Duration = Duration::from_secs(5);
const POLL_MS: u32 = 100;
const ANSWER_MS: u32 = 1000;
/// Thời gian chờ Windows dọn một tiến trình bị buộc đóng.
const END_MS: u32 = 5000;
/// Cửa sổ của một app đang thoát cũng bị ẩn trong chốc lát. Ẩn lâu hơn chừng này mới là đang làm nốt.
const HIDDEN: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Closed,
    /// App vẫn phản hồi mà chưa đóng, thường là đang hỏi lưu file. Kèm cửa sổ của nó.
    Waiting(isize),
    /// Không phản hồi.
    Hung,
    /// Không có cửa sổ nào để bấm X.
    NoWindow,
    /// Cửa sổ đã đóng nhưng app còn chạy nền.
    InBackground,
    /// QCfile đã ẩn cửa sổ, đang làm nốt việc với file rồi tự thoát.
    Finishing,
    /// Windows không cho đóng một tiến trình, dù đã đủ quyền mở nó.
    Failed,
}

/// Bỏ phần chạy nền của QCfile và hai chương trình làm giao diện của QCsearch khỏi nhóm có tiến trình
/// khác. Chỉ đóng chúng khi người dùng chọn riêng chúng.
pub fn without_kept(targets: &[Target]) -> Vec<Target> {
    let watchers = qcfile::watchers();
    let mut kept = targets.to_vec();
    kept.retain(|target| {
        !watchers.contains(&target.key.pid)
            && qcsearch::which(target.key.pid, &target.name, target.path.as_deref()).is_none()
    });
    if kept.is_empty() {
        return targets.to_vec();
    }
    kept
}

/// Mở và kiểm tra cả nhóm, rồi chỉ giữ những tiến trình cần đóng.
fn open_wanted(targets: &[Target], access: PROCESS_ACCESS_RIGHTS) -> Result<Vec<Checked>, Refusal> {
    let mut processes = open_all(targets, access)?;
    let wanted = without_kept(targets);
    processes.retain(|process| wanted.iter().any(|target| target.key.pid == process.pid));
    // Cửa sổ QCfile vừa tự đóng, chỉ còn phần chạy nền: không được đóng lây sang nó.
    match processes.is_empty() {
        true => Err(Refusal::Gone),
        false => Ok(processes),
    }
}

/// Đề nghị app tự đóng rồi chờ. Hàm này chờ tới 5 giây nên không được gọi trên luồng giao diện.
pub fn ask(targets: &[Target]) -> Result<Outcome, Refusal> {
    let processes = open_wanted(targets, PROCESS_ACCESS_RIGHTS::default())?;
    let windows = windows_of(&processes);
    if windows.is_empty() {
        return Ok(match is_any(&processes, qcfile::is_finishing) {
            true => Outcome::Finishing,
            false => Outcome::NoWindow,
        });
    }
    for window in windows.iter().filter(|window| window.is_enabled) {
        // Cửa sổ bị khóa là đang có hộp thoại đè lên; bấm X lúc đó cũng không được.
        // SAFETY: lệnh gửi không kèm con trỏ. Cửa sổ vừa mất thì lệnh gửi báo lỗi.
        let sent = unsafe {
            PostMessageW(
                Some(HWND(window.handle as *mut _)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if sent.is_err_and(|error| error.code() == ERROR_ACCESS_DENIED.to_hresult()) {
            return Err(Refusal::NeedsAdmin);
        }
    }
    let started = Instant::now();
    let mut hidden_since: Option<Instant> = None;
    loop {
        if all_ended(&processes) {
            return Ok(Outcome::Closed);
        }
        let left = windows_of(&processes);
        let is_hung = !left.is_empty() && left.iter().all(|window| window.is_hung);
        if is_hung {
            return Ok(Outcome::Hung);
        }
        if left.is_empty() && is_any(&processes, qcfile::is_working) {
            if hidden_since.get_or_insert_with(Instant::now).elapsed() >= HIDDEN {
                return Ok(Outcome::Finishing);
            }
        } else {
            hidden_since = None;
        }
        if started.elapsed() >= WAIT {
            // Windows cần vài giây mới coi một cửa sổ là treo, nên hỏi thẳng từng cửa sổ.
            return Ok(match left.iter().find(|window| responds(window)) {
                Some(window) => Outcome::Waiting(window.handle),
                None if left.is_empty() => match is_any(&processes, qcfile::is_finishing) {
                    true => Outcome::Finishing,
                    false => Outcome::InBackground,
                },
                None => Outcome::Hung,
            });
        }
    }
}

/// Đóng ngay, file chưa lưu sẽ mất. Phải hỏi người dùng trước. Không gọi trên luồng giao diện.
pub fn force(targets: &[Target]) -> Result<Outcome, Refusal> {
    // Mở và kiểm tra hết rồi mới đóng, để không đóng dở một nhóm có tiến trình bị khóa.
    let processes = open_wanted(targets, PROCESS_TERMINATE)?;
    let mut has_failed = false;
    for process in &processes {
        // SAFETY: handle còn mở, có quyền đóng, và đã qua mọi kiểm tra ở `guard`.
        let ended = unsafe { TerminateProcess(process.process.get(), 1) };
        // Tiến trình cùng nhóm có thể đã tự đóng theo.
        has_failed |= ended.is_err() && !process.has_ended(0);
    }
    let started = Instant::now();
    for process in &processes {
        let left = END_MS.saturating_sub(started.elapsed().as_millis() as u32);
        has_failed |= !process.has_ended(left);
    }
    Ok(match has_failed {
        true => Outcome::Failed,
        false => Outcome::Closed,
    })
}

fn is_any(processes: &[Checked], test: fn(u32) -> bool) -> bool {
    processes
        .iter()
        .any(|process| !process.has_ended(0) && test(process.pid))
}

fn responds(window: &Window) -> bool {
    // SAFETY: WM_NULL không làm gì ở cửa sổ nhận và không kèm con trỏ.
    let answer = unsafe {
        SendMessageTimeoutW(
            HWND(window.handle as *mut _),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            ANSWER_MS,
            None,
        )
    };
    answer.0 != 0
}

/// Chờ một nhịp rồi xem các tiến trình đã thoát hết chưa.
fn all_ended(processes: &[Checked]) -> bool {
    match processes.iter().find(|process| !process.has_ended(0)) {
        None => true,
        Some(process) => {
            process.has_ended(POLL_MS) && processes.iter().all(|process| process.has_ended(0))
        }
    }
}

/// Các cửa sổ để bấm X và để chờ, không kể hộp tiến độ chép file của QCfile.
fn windows_of(processes: &[Checked]) -> Vec<Window> {
    let mut windows = window::open().unwrap_or_default();
    windows.retain(|window| {
        processes
            .iter()
            .any(|process| process.pid == window.pid && !process.has_ended(0))
            && !qcfile::is_progress(window.handle, window.pid)
    });
    windows
}

#[cfg(test)]
mod tests {
    use std::process::{Child, Command};

    use windows::Win32::Foundation::{HANDLE, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{HSTRING, w};

    use super::*;
    use crate::act::check;
    use crate::act::guard::{created, path_of};
    use crate::model::Key;
    use crate::win::handle::Handle;

    /// Bài thử tự chạy lại chính nó làm app mẫu; biến này cho biết đóng vai nào.
    const ROLE: &str = "QCTM_VAI";

    struct Sample(Child);

    impl Sample {
        fn window(role: &str) -> Self {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["act::close::tests::vai_app_mau", "--exact", "--nocapture"])
                .env(ROLE, role)
                .spawn()
                .unwrap();
            let sample = Self(child);
            let started = Instant::now();
            let count = || {
                let windows = window::open().unwrap();
                let own = windows.iter().filter(|window| window.pid == sample.0.id());
                own.count()
            };
            let is_ready = || match role {
                "canh" => qcfile::watchers().contains(&sample.0.id()),
                "ban" | "ban-cu" => count() == 2,
                _ => count() > 0,
            };
            while !is_ready() {
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "không thấy cửa sổ"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            sample
        }

        fn without_window() -> Self {
            let mut command = Command::new("ping");
            command.args(["-n", "60", "127.0.0.1"]);
            command.stdout(std::process::Stdio::null());
            Self(command.spawn().unwrap())
        }

        fn target(&self) -> Target {
            let process = Handle::of_process(self.0.id()).unwrap();
            Target {
                key: Key {
                    pid: self.0.id(),
                    created: created(&process).unwrap(),
                },
                name: "".into(),
                path: path_of(&process).map(Into::into),
            }
        }

        fn is_running(&mut self) -> bool {
            self.0.try_wait().unwrap().is_none()
        }
    }

    impl Drop for Sample {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    extern "system" fn sample_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Windows gọi với cửa sổ hợp lệ của bài thử.
        unsafe {
            match (message, GetWindowLongPtrW(window, GWLP_USERDATA)) {
                // Vai "hỏi lưu file": không đóng.
                (WM_CLOSE, 1) => LRESULT(0),
                // Vai QCfile đang chép file: ẩn đi để làm nốt.
                (WM_CLOSE, 2) => {
                    let _ = ShowWindow(window, SW_HIDE);
                    LRESULT(0)
                }
                (WM_DESTROY, _) => {
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(window, message, wparam, lparam),
            }
        }
    }

    #[test]
    fn vai_app_mau() {
        let Ok(role) = std::env::var(ROLE) else {
            return;
        };
        if role == "thoat" {
            return std::thread::sleep(Duration::from_secs(60));
        }
        let (class, style, parent) = match role.as_str() {
            "ban" | "ban-cu" => (qcfile::MAIN, WS_OVERLAPPEDWINDOW | WS_VISIBLE, None),
            "canh" => (qcfile::WATCHER, WINDOW_STYLE(0), Some(HWND_MESSAGE)),
            _ => (w!("QCTMAppMau"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, None),
        };
        // SAFETY: lớp và cửa sổ của riêng bài thử; các chuỗi là chuỗi tĩnh hoặc còn sống khi gọi.
        unsafe {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(sample_proc),
                lpszClassName: class,
                ..Default::default()
            });
            let window = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                &HSTRING::from(role.as_str()),
                style,
                0,
                0,
                300,
                200,
                parent,
                None,
                None,
                None,
            )
            .unwrap();
            let on_close = match role.as_str() {
                "hoi" => 1,
                "ban" | "ban-cu" => 2,
                _ => 0,
            };
            SetWindowLongPtrW(window, GWLP_USERDATA, on_close);
            if role == "ban" {
                SetPropW(
                    window,
                    qcfile::WORKING,
                    Some(HANDLE(std::ptr::dangling_mut())),
                )
                .unwrap();
            }
            if role.starts_with("ban") {
                // Hộp tiến độ của Windows. Nhận lệnh đóng thì cả app mẫu thoát.
                RegisterClassExW(&WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(sample_proc),
                    lpszClassName: qcfile::PROGRESS,
                    ..Default::default()
                });
                CreateWindowExW(
                    WINDOW_EX_STYLE::default(),
                    qcfile::PROGRESS,
                    w!("97%"),
                    style,
                    0,
                    0,
                    300,
                    200,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
            }
            if role == "treo" {
                std::thread::sleep(Duration::from_secs(60));
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                DispatchMessageW(&message);
            }
        }
    }

    #[test]
    fn app_chiu_dong() {
        let mut sample = Sample::window("nhe");
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn app_hoi_luu_file_khong_bi_coi_la_treo() {
        let mut sample = Sample::window("hoi");
        let outcome = ask(&[sample.target()]);
        assert!(matches!(outcome, Ok(Outcome::Waiting(_))), "{outcome:?}");
        assert!(sample.is_running());
        // Người dùng vẫn có thể tự chọn buộc đóng.
        assert_eq!(force(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn app_treo_moi_duoc_bao_la_treo() {
        let mut sample = Sample::window("treo");
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::Hung));
        assert!(sample.is_running());
        assert_eq!(force(&[sample.target()]), Ok(Outcome::Closed));
        assert!(!sample.is_running());
    }

    #[test]
    fn dong_qcfile_thi_chua_phan_chay_nen() {
        let mut app = Sample::window("nhe");
        let mut watcher = Sample::window("canh");
        let targets = [app.target(), watcher.target()];
        assert_eq!(ask(&targets), Ok(Outcome::Closed));
        assert!(!app.is_running());
        assert!(watcher.is_running());
        // Danh sách chưa kịp làm mới: không được đóng lây sang phần chạy nền.
        assert_eq!(ask(&targets), Err(Refusal::Gone));
        assert_eq!(force(&targets), Err(Refusal::Gone));
        assert!(watcher.is_running());
        // Chọn riêng nó thì đóng được.
        assert_eq!(ask(&targets[1..]), Ok(Outcome::NoWindow));
        assert_eq!(force(&targets[1..]), Ok(Outcome::Closed));
        assert!(!watcher.is_running());
    }

    #[test]
    fn qcfile_dang_lam_do() {
        // Bản cũ không có thuộc tính, chỉ ẩn cửa sổ.
        for role in ["ban", "ban-cu"] {
            let mut app = Sample::window(role);
            let mut watcher = Sample::window("canh");
            assert_eq!(qcfile::is_working(app.0.id()), role == "ban", "{role}");
            assert!(!qcfile::is_working(watcher.0.id()));
            let targets = [app.target(), watcher.target()];
            let started = Instant::now();
            assert_eq!(ask(&targets), Ok(Outcome::Finishing), "{role}");
            assert!(started.elapsed() < Duration::from_secs(1), "{role}");
            assert_eq!(ask(&targets), Ok(Outcome::Finishing), "{role}");
            assert_eq!(ask(&targets[..1]), Ok(Outcome::Finishing), "{role}");
            assert!(app.is_running());
            // Người dùng vẫn tắt ngang được.
            assert_eq!(force(&targets), Ok(Outcome::Closed), "{role}");
            assert!(!app.is_running());
            assert!(watcher.is_running());
        }
    }

    /// Chép xong, QCfile đã hủy cửa sổ nhưng chưa thoát: không được mời buộc đóng.
    #[test]
    fn qcfile_het_cua_so_ma_chua_thoat() {
        let folder = std::env::temp_dir().join(format!("qctm-thoat-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("qcfile.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        let child = Command::new(&file)
            .args(["act::close::tests::vai_app_mau", "--exact", "--nocapture"])
            .env(ROLE, "thoat")
            .spawn()
            .unwrap();
        let mut sample = Sample(child);
        let outcome = ask(&[sample.target()]);
        let was_running = sample.is_running();
        let forced = force(&[sample.target()]);
        drop(sample);
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(outcome, Ok(Outcome::Finishing));
        assert!(was_running);
        // Người dùng vẫn tắt ngang được.
        assert_eq!(forced, Ok(Outcome::Closed));
    }

    #[test]
    fn app_khong_co_cua_so() {
        let mut sample = Sample::without_window();
        assert_eq!(ask(&[sample.target()]), Ok(Outcome::NoWindow));
        assert!(sample.is_running());
    }

    #[test]
    fn doi_muc_uu_tien_va_nhan_cpu() {
        use crate::act::tune::{self, Failure, PRIORITIES};
        let sample = Sample::without_window();
        let target = sample.target();
        for (index, (class, name)) in PRIORITIES.into_iter().enumerate() {
            assert_eq!(tune::set_priority(&target, class), Ok(()), "{name}");
            assert_eq!(tune::priority(&target), Some(index), "{name}");
        }
        let (own, system) = tune::affinity(&target).unwrap();
        assert_eq!(own, system);
        assert_eq!(tune::set_affinity(&target, 1), Ok(()));
        assert_eq!(tune::affinity(&target), Ok((1, system)));
        // Phải chọn ít nhất một nhân.
        assert_eq!(tune::set_affinity(&target, 0), Err(Failure::Failed));
        let own = Target {
            key: Key {
                pid: std::process::id(),
                created: 0,
            },
            ..target
        };
        let refused = Err(Failure::Refused(Refusal::Own));
        assert_eq!(tune::set_priority(&own, PRIORITIES[0].0), refused);
        assert_eq!(tune::set_affinity(&own, 1), refused);
    }

    #[test]
    fn dong_ca_cay_tien_trinh() {
        let parent = Command::new("cmd")
            .args(["/c", "ping -n 60 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        let mut parent = Sample(parent);
        // Máy đang bận thì cmd mở ping chậm.
        let started = Instant::now();
        let list = loop {
            std::thread::sleep(Duration::from_millis(500));
            let list = crate::read::process::Reader::new().read().unwrap();
            let tree = crate::model::tree::of(parent.target().key, &list.processes);
            if tree
                .iter()
                .any(|process| process.name.eq_ignore_ascii_case("ping.exe"))
            {
                break list;
            }
            assert!(started.elapsed().as_secs() < 20, "không thấy ping");
        };
        let tree = crate::model::tree::of(parent.target().key, &list.processes);
        let targets: Vec<Target> = tree
            .iter()
            .map(|process| Target {
                key: process.key,
                name: process.name.clone(),
                path: None,
            })
            .collect();
        assert_eq!(force(&targets), Ok(Outcome::Closed));
        assert!(!parent.is_running());
        assert_eq!(check(&targets), Err(Refusal::Gone));
    }

    #[test]
    fn pid_dung_lai_thi_khong_dong() {
        let mut sample = Sample::without_window();
        let mut wrong_time = sample.target();
        wrong_time.key.created += 1;
        let mut wrong_path = sample.target();
        wrong_path.path = Some(r"C:\khac\ping.exe".into());
        for target in [wrong_time, wrong_path] {
            assert_eq!(ask(std::slice::from_ref(&target)), Err(Refusal::Gone));
            assert_eq!(force(&[target]), Err(Refusal::Gone));
        }
        assert!(sample.is_running());
    }

    /// Gọi thẳng hàm đóng, như khi giao diện có lỗi.
    #[test]
    fn tien_trinh_bi_khoa_khong_dong_duoc() {
        let mut sample = Sample::without_window();
        let list = crate::read::process::Reader::new().read().unwrap();
        let target = |key| Target {
            key,
            name: "".into(),
            path: None,
        };
        let mut seen = 0;
        for process in &list.processes {
            let name = process.name.to_lowercase();
            let is_protected = process.key.pid == 4
                || process.key.pid == std::process::id()
                || crate::model::rules::is_locked(&name);
            if !is_protected {
                continue;
            }
            seen += 1;
            // Kèm một tiến trình đóng được: cả nhóm vẫn phải bị từ chối.
            let targets = [sample.target(), target(process.key)];
            for result in [ask(&targets), force(&targets)] {
                assert!(
                    matches!(
                        result,
                        Err(Refusal::Locked | Refusal::Own | Refusal::NeedsAdmin)
                    ),
                    "{name}: {result:?}"
                );
            }
        }
        assert!(seen > 5, "chỉ thấy {seen}");
        assert!(sample.is_running());
        // Tên trong danh sách bị khóa thì khóa luôn, kể cả khi không mở được tiến trình.
        let named = Target {
            path: Some(r"C:\Windows\System32\csrss.exe".into()),
            ..sample.target()
        };
        assert_eq!(check(&[named]), Err(Refusal::Locked));
    }
}

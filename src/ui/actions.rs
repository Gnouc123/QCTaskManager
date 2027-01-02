//! Nút Đóng app, thực đơn chuột phải và các lệnh ở thực đơn Tệp. Việc phải chờ chạy ở luồng riêng.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

use super::processes::{self, Selection};
use super::{
    Controls, WM_ACTION, connections, dialogs, files, process_details, services, startup, users,
};
use crate::act::close::{self, Outcome};
use crate::act::tune::{self, Failure, PRIORITIES};
use crate::act::{Refusal, Target, bar, check, explorer, run};
use crate::model::rules;
use crate::read::holder;
use crate::read::qcsearch::{self, Program};
use crate::read::worker::View;
use crate::read::{qcfile, window};
use crate::replace::{self, Action};
use crate::win::{self, elevation, file_info};

const ID_CLOSE: usize = 1;
const ID_FORCE: usize = 2;
const ID_RESTART: usize = 3;
const ID_FOLDER: usize = 4;
const ID_PROPERTIES: usize = 5;
const ID_COPY: usize = 6;
const ID_TREE: usize = 7;
const ID_CPUS: usize = 8;
const ID_PRIORITY: usize = 20;

pub const RESTART_BAR: PCWSTR = w!("Khởi động lại &thanh QCsearch...");

/// Trạng thái của nút ở góc phải dưới.
pub struct Button {
    pub text: PCWSTR,
    pub is_enabled: bool,
    /// Vì sao nút bị khóa.
    pub note: Option<&'static str>,
}

impl Button {
    /// Chưa chọn dòng nào.
    pub fn off(text: PCWSTR) -> Self {
        Self {
            text,
            is_enabled: false,
            note: None,
        }
    }
}

/// Một dòng trong thực đơn chuột phải.
pub struct Choice {
    id: usize,
    text: PCWSTR,
    is_enabled: bool,
    is_checked: bool,
}

impl Choice {
    /// Đường kẻ ngang.
    pub const LINE: Self = Self {
        id: 0,
        text: PCWSTR::null(),
        is_enabled: false,
        is_checked: false,
    };

    pub fn new(id: usize, text: PCWSTR, is_enabled: bool) -> Self {
        Self {
            id,
            text,
            is_enabled,
            is_checked: false,
        }
    }

    pub fn checked(self, is_checked: bool) -> Self {
        Self { is_checked, ..self }
    }
}

/// Mở thực đơn và chờ chọn. Trả về 0 khi không chọn gì.
pub fn popup(window: HWND, place: POINT, choices: &[Choice]) -> usize {
    // SAFETY: thực đơn do ta tạo và huỷ ở đây; chữ do nơi gọi giữ tới khi hàm này xong.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return 0;
        };
        for choice in choices {
            let flags = match (choice.id, choice.is_enabled) {
                (0, _) => MF_SEPARATOR,
                (_, true) => MF_ENABLED,
                (_, false) => MF_GRAYED,
            };
            let mark = if choice.is_checked {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            let _ = AppendMenuW(menu, flags | mark, choice.id, choice.text);
        }
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, place.x, place.y, None, window, None);
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    }
}

/// Vì sao hỏi buộc đóng.
#[derive(Clone, Copy, PartialEq)]
pub enum Why {
    /// Người dùng tự chọn trong thực đơn.
    Chosen,
    /// Người dùng chọn Kết thúc cả cây.
    Tree,
    Hung,
    NoWindow,
}

/// Những gì đã biết về QCfile và QCsearch trước khi hỏi buộc đóng.
pub struct Found {
    /// Đã bỏ thanh tác vụ hoặc phần canh của QCsearch ra khỏi nhóm.
    is_shell_kept: bool,
    /// QCfile đang làm dở việc với file.
    is_working: bool,
    /// Người dùng chọn riêng phần chạy nền của QCfile.
    is_watcher: bool,
}

/// Kết quả của một việc chạy ở luồng riêng.
pub enum Done {
    /// QCfile đang làm dở việc với file, phải hỏi trước khi đóng.
    Working(Selection),
    /// Đã xem xong, giờ hỏi trước khi buộc đóng.
    Confirm(Selection, Why, Found),
    Ask(Selection, Result<Outcome, Refusal>),
    Force(Selection, Result<Outcome, Refusal>),
    Explorer(Result<(), explorer::Failure>),
    /// Khởi động lại thanh tác vụ của QCsearch.
    Bar(Result<(), bar::Failure>),
    Run(Result<(), run::Failure>),
    /// Đổi app khởi động, dịch vụ hoặc phiên người dùng: câu báo xong hoặc câu báo lỗi.
    Change(Result<String, String>),
    /// Câu cần báo sau khi xem xong, nếu có.
    Note(Option<String>),
    /// Bật, tắt, cập nhật hoặc gỡ phần thay Task Manager.
    Replace(Action, Result<(), replace::Failure>),
    /// Các app đang giữ file, kèm số thứ tự của lần tìm.
    Holders(u32, Result<holder::Found, String>),
    /// Mở lại app với quyền quản trị.
    Elevate(Result<(), run::Failure>),
}

static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

thread_local! {
    /// Đang đóng app hoặc khởi động lại Explorer; mỗi lúc chỉ làm một việc.
    static IS_BUSY: Cell<bool> = const { Cell::new(false) };
    static VERDICT: RefCell<Option<Result<(), Refusal>>> = const { RefCell::new(None) };
}

/// Chạy một việc ở luồng riêng mà không khóa nút.
pub fn spawn(window: HWND, work: impl FnOnce() -> Done + Send + 'static) {
    let window = window.0 as isize;
    thread::spawn(move || {
        let done = work();
        DONE.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(done);
        // SAFETY: lệnh gửi không kèm con trỏ; cửa sổ đã đóng thì lệnh gửi chỉ báo lỗi.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(window as *mut _)),
                WM_ACTION,
                WPARAM(0),
                LPARAM(0),
            )
        };
    });
}

pub fn is_busy() -> bool {
    IS_BUSY.get()
}

/// Làm một việc ở luồng riêng, khóa nút tới khi xong. Đang bận việc khác thì bỏ qua.
pub fn start(controls: Controls, note: &str, work: impl FnOnce() -> Done + Send + 'static) {
    if IS_BUSY.get() {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some(note.to_owned()));
    spawn(controls.window, work);
}

/// Xem một việc ở luồng riêng, không khóa nút. Có gì cần nói thì hiện ở dòng trạng thái.
pub fn check_quietly(controls: Controls, work: impl FnOnce() -> Option<String> + Send + 'static) {
    spawn(controls.window, move || Done::Note(work()));
}

/// Nút của các tab không liên quan tới đóng app.
fn tab_button() -> Option<Button> {
    match super::view() {
        View::Startup => Some(startup::button()),
        View::Users => Some(users::button()),
        View::Services => Some(services::button()),
        View::Connections => Some(connections::button()),
        View::Files => files::button(),
        View::Processes | View::Performance | View::Details => None,
    }
}

/// Cập nhật nút mà giữ nguyên câu đang hiện.
pub fn update() {
    if let Some(controls) = processes::controls() {
        update_button(controls);
    }
}

/// Người dùng chọn dòng khác, hoặc dòng đang chọn đã mất.
pub fn on_selection() {
    let Some(controls) = processes::controls() else {
        return;
    };
    if let Some(button) = tab_button() {
        VERDICT.set(None);
        processes::set_note(button.note.map(str::to_owned));
        update_button(controls);
        return;
    }
    let verdict = super::selection().map(|selection| check(&selection.targets));
    let note = match &verdict {
        Some(Err(refusal @ (Refusal::Locked | Refusal::Own | Refusal::NeedsAdmin))) => {
            Some(reason(*refusal))
        }
        _ => None,
    };
    VERDICT.set(verdict);
    processes::set_note(note.map(str::to_owned));
    update_button(controls);
}

fn update_button(controls: Controls) {
    let button = tab_button().unwrap_or_else(|| {
        let verdict = VERDICT.with_borrow(|verdict| *verdict);
        let is_shell = verdict == Some(Err(Refusal::Shell));
        Button {
            text: match is_shell {
                true => w!("Khởi động lại"),
                false => w!("Đóng app"),
            },
            is_enabled: verdict == Some(Ok(())) || is_shell,
            note: None,
        }
    });
    let is_enabled = button.is_enabled && !IS_BUSY.get();
    // SAFETY: nút còn sống; chữ là chuỗi tĩnh.
    unsafe {
        // Hàm này được gọi theo nhịp đọc, nên chữ không đổi thì không vẽ lại nút.
        let mut now = [0u16; 32];
        let length = GetWindowTextW(controls.button, &mut now) as usize;
        if now.get(..length) != Some(button.text.as_wide()) {
            let _ = SetWindowTextW(controls.button, button.text);
        }
        let _ = EnableWindow(controls.button, is_enabled);
    }
}

fn reason(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Locked => "Windows cần tiến trình này nên không đóng được.",
        Refusal::Own => "Đây là QCTaskManager. Bấm X để đóng.",
        Refusal::Shell => "Đây là thanh tác vụ và màn hình nền, chỉ có thể khởi động lại.",
        Refusal::NeedsAdmin => "Cần quyền quản trị để đóng. Chọn Tệp > Mở lại với quyền quản trị.",
        Refusal::Gone => "App này đã tự đóng.",
    }
}

fn set_busy(controls: Controls, is_busy: bool) {
    IS_BUSY.set(is_busy);
    update_button(controls);
}

/// Nút ở góc phải dưới.
pub fn press_button(controls: Controls) {
    match super::view() {
        // Lệnh gửi thẳng tới cửa sổ thì không qua nút, nên phải tự kiểm tra lại.
        View::Startup if startup::button().is_enabled => startup::press(controls),
        View::Users if users::button().is_enabled => users::press(controls),
        View::Services if services::button().is_enabled => services::press(controls),
        View::Connections if connections::button().is_enabled => connections::press(controls),
        View::Files if files::button().is_some() => files::choose(controls, false),
        View::Processes | View::Details | View::Files => close_selected(controls),
        _ => {}
    }
}

/// Nút Đóng app và phím Delete.
pub fn close_selected(controls: Controls) {
    if IS_BUSY.get() {
        return;
    }
    let Some(selection) = super::selection() else {
        return;
    };
    match check(&selection.targets) {
        Err(Refusal::Shell) => return restart_explorer(controls),
        Err(refusal) => {
            processes::set_note(Some(reason(refusal).to_owned()));
            return;
        }
        Ok(()) => {}
    }
    // Thanh tác vụ không có cửa sổ kiểu app để bấm X; phải nói hậu quả và hỏi trước.
    if lost_shell(&close::without_kept(&selection.targets)).is_some() {
        return force(controls, selection, Why::Chosen);
    }
    set_busy(controls, true);
    processes::set_note(Some(format!("Đang đợi {} đóng...", selection.name)));
    spawn(controls.window, move || {
        let is_working = window::open().unwrap_or_default().iter().any(|window| {
            let mut targets = selection.targets.iter();
            targets.any(|target| target.key.pid == window.pid)
                && !qcfile::is_progress(window.handle, window.pid)
                && qcfile::is_working(window.pid)
        });
        match is_working {
            true => Done::Working(selection),
            false => ask(selection),
        }
    });
}

fn ask(selection: Selection) -> Done {
    let result = close::ask(&selection.targets);
    Done::Ask(selection, result)
}

/// QCfile đang làm dở việc với file: nói trước là nó sẽ làm nốt rồi mới thoát.
fn close_working(controls: Controls, selection: Selection) {
    processes::set_note(None);
    let is_agreed = dialogs::ask(
        controls.window,
        "QCfile đang làm dở việc với file",
        "Đóng bây giờ thì cửa sổ ẩn đi, QCfile làm nốt rồi tự thoát.",
        "Làm xong rồi đóng",
        "Hủy",
        false,
    );
    if is_agreed {
        let note = format!("Đang đợi {} đóng...", selection.name);
        start(controls, &note, move || ask(selection));
    }
}

/// Xem qua rồi hỏi buộc đóng.
fn force(controls: Controls, selection: Selection, why: Why) {
    if IS_BUSY.get() {
        return;
    }
    if let Err(refusal) = check(&selection.targets) {
        processes::set_note(Some(reason(refusal).to_owned()));
        return;
    }
    set_busy(controls, true);
    spawn(controls.window, move || {
        // Bỏ trước khi hỏi, để hộp thoại kể đúng số tiến trình sẽ đóng.
        let targets = close::without_kept(&selection.targets);
        let watchers = qcfile::watchers();
        let pids = || targets.iter().map(|target| target.key.pid);
        let found = Found {
            is_shell_kept: lost_shell(&targets).is_none()
                && lost_shell(&selection.targets).is_some(),
            is_working: pids().any(qcfile::is_finishing),
            is_watcher: pids().all(|pid| watchers.contains(&pid)),
        };
        Done::Confirm(
            Selection {
                targets,
                ..selection
            },
            why,
            found,
        )
    });
}

/// Đóng các tiến trình này thì mất phần nào của giao diện QCsearch; phần canh nặng hơn thanh.
fn lost_shell(targets: &[Target]) -> Option<Program> {
    let mut lost = None;
    for target in targets {
        match qcsearch::which(target.key.pid, &target.name, target.path.as_deref()) {
            Some(Program::Shell) => return Some(Program::Shell),
            Some(Program::Bar) => lost = Some(Program::Bar),
            None => {}
        }
    }
    lost
}

fn force_text(targets: &[Target], why: Why, found: &Found) -> String {
    if found.is_watcher {
        return "Đây là phần chạy nền của QCfile, chuyển cửa sổ Explorer sang QCfile. Đóng nó thì có \
                app sẽ lại mở Explorer tới khi bạn đăng nhập lại. Muốn tắt hẳn, dùng file \
                Tra ve Explorer.cmd."
            .to_owned();
    }
    let lost = match lost_shell(targets) {
        Some(Program::Shell) => {
            "Đây là phần canh giao diện của QCsearch. Đóng nó thì có thể mất cả giao diện: thanh tác vụ \
             tắt mà không tự mở lại. "
        }
        Some(Program::Bar) => {
            "Đây là thanh tác vụ của QCsearch. Đóng nó thì mất thanh tác vụ, tới khi QCsearch mở lại. "
        }
        None if found.is_shell_kept => "Thanh tác vụ và phần canh của QCsearch được giữ lại. ",
        None => "",
    };
    let working = match found.is_working {
        true => {
            "QCfile đang làm dở việc với file. Buộc đóng bây giờ thì mục đang chép có thể thiếu \
             hoặc hỏng. "
        }
        false => "",
    };
    let why = match why {
        Why::Chosen => String::new(),
        Why::Tree => format!("Các tiến trình sẽ bị đóng: {}. ", names(targets)),
        Why::Hung => "App không phản hồi. ".to_owned(),
        Why::NoWindow => "App chạy nền, không có cửa sổ để đóng nhẹ. ".to_owned(),
    };
    let count = match targets.len() {
        1 => String::new(),
        count => format!(" {count} tiến trình sẽ bị đóng cùng lúc."),
    };
    format!("{lost}{working}{why}File chưa lưu sẽ mất.{count}")
}

/// Hỏi rồi buộc đóng.
fn confirm_force(controls: Controls, selection: Selection, why: Why, found: Found) {
    let text = force_text(&selection.targets, why, &found);
    let heading = format!("Buộc đóng {}?", selection.name);
    if !dialogs::ask(controls.window, &heading, &text, "Buộc đóng", "Hủy", true) || IS_BUSY.get()
    {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some(format!("Đang buộc đóng {}...", selection.name)));
    spawn(controls.window, move || {
        let result = close::force(&selection.targets);
        Done::Force(selection, result)
    });
}

/// Khởi động lại Explorer, hoặc thanh QCsearch khi nó đang làm giao diện.
pub fn restart_explorer(controls: Controls) {
    if IS_BUSY.get() {
        return;
    }
    if qcsearch::is_shell() {
        return restart_bar(controls);
    }
    if elevation::is_elevated().unwrap_or(true) {
        return dialogs::error(controls.window, explorer_error(explorer::Failure::Elevated));
    }
    let is_agreed = dialogs::ask(
        controls.window,
        "Khởi động lại Explorer?",
        "Thanh tác vụ và màn hình nền sẽ mất vài giây rồi hiện lại. Các cửa sổ thư mục sẽ đóng, và \
         việc chép file đang chạy sẽ dừng.",
        "Khởi động lại",
        "Hủy",
        true,
    );
    if !is_agreed || IS_BUSY.get() {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some("Đang khởi động lại Explorer...".to_owned()));
    spawn(controls.window, || Done::Explorer(explorer::restart()));
}

/// Đang khóa lệnh khởi động lại thanh QCsearch.
pub fn is_bar_resting() -> bool {
    IS_BUSY.get() || bar::wait_left().is_some()
}

fn restart_bar(controls: Controls) {
    if let Some(left) = bar::wait_left() {
        processes::set_note(Some(format!(
            "Vừa khởi động lại thanh QCsearch. Chờ {left} giây nữa mới làm lại được."
        )));
        return;
    }
    if elevation::is_elevated().unwrap_or(true) {
        return dialogs::error(controls.window, &bar_error(bar::Failure::Elevated));
    }
    let is_agreed = dialogs::ask(
        controls.window,
        "Khởi động lại thanh QCsearch?",
        "Thanh tác vụ sẽ mất vài giây rồi hiện lại. Các app đang mở không bị đóng.",
        "Khởi động lại",
        "Hủy",
        true,
    );
    if !is_agreed || IS_BUSY.get() {
        return;
    }
    set_busy(controls, true);
    processes::set_note(Some("Đang khởi động lại thanh QCsearch...".to_owned()));
    spawn(controls.window, || Done::Bar(bar::restart()));
}

fn bar_error(failure: bar::Failure) -> String {
    match failure {
        bar::Failure::Elevated => {
            "Không khởi động lại thanh QCsearch khi QCTaskManager đang có quyền quản trị, vì thanh mở \
             lên cũng có thể có quyền đó. Hãy đóng QCTaskManager rồi mở lại như bình thường."
                .to_owned()
        }
        bar::Failure::NotClosed => {
            "Thanh QCsearch chưa chịu tắt. QCTaskManager không đóng ngang nó.".to_owned()
        }
        bar::Failure::NoShell => {
            "QCsearch không còn làm giao diện nữa nên QCTaskManager không mở lại thanh. Nếu chưa thấy \
             thanh tác vụ nào, chọn Tệp > Chạy tác vụ mới, gõ explorer rồi bấm Chạy."
                .to_owned()
        }
        bar::Failure::NotBack => format!(
            "Thanh QCsearch chưa trở lại. Chọn Tệp > Chạy tác vụ mới, gõ dòng sau rồi bấm Chạy:\n\n\
             \"{}\" --thay",
            Program::Bar.path().unwrap_or_default()
        ),
    }
}

fn explorer_error(failure: explorer::Failure) -> &'static str {
    match failure {
        explorer::Failure::Elevated => {
            "Không khởi động lại Explorer khi QCTaskManager đang có quyền quản trị, vì Explorer mở lên \
             cũng sẽ có quyền đó. Hãy đóng QCTaskManager rồi mở lại như bình thường."
        }
        explorer::Failure::NotClosed => "Không đóng được Explorer cũ, nên chưa thay đổi gì.",
        explorer::Failure::NotBack => {
            "Thanh tác vụ chưa trở lại. Chọn Tệp > Chạy tác vụ mới, gõ explorer rồi bấm Chạy."
        }
    }
}

pub fn run_command(controls: Controls) {
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    if let Some((line, as_admin)) = dialogs::run_command(controls.window, is_elevated) {
        spawn(controls.window, move || {
            Done::Run(run::command(&line, as_admin))
        });
    }
}

pub fn elevate(controls: Controls) {
    // Bản mở lên phải đọc được cài đặt mới nhất.
    super::save_settings(controls.window);
    spawn(controls.window, || {
        Done::Elevate(match replace::own_exe() {
            Some(path) => run::open(&path.to_string_lossy(), super::REOPEN, true),
            None => Err(run::Failure::Other(
                "Không tìm thấy file của app.".to_owned(),
            )),
        })
    });
}

/// Một việc ở luồng riêng đã xong.
pub fn on_done(controls: Controls) {
    let done = std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner));
    for done in done {
        match done {
            Done::Working(selection) => {
                set_busy(controls, false);
                close_working(controls, selection);
            }
            Done::Confirm(selection, why, found) => {
                set_busy(controls, false);
                confirm_force(controls, selection, why, found);
            }
            Done::Ask(selection, result) => {
                set_busy(controls, false);
                asked(controls, selection, result);
            }
            Done::Force(selection, result) => {
                set_busy(controls, false);
                processes::set_note(Some(match result {
                    Ok(Outcome::Closed) => format!("Đã đóng {}.", selection.name),
                    Ok(_) => format!("Windows không đóng được hết {}.", selection.name),
                    Err(refusal) => reason(refusal).to_owned(),
                }));
                processes::refresh();
            }
            Done::Explorer(result) => {
                set_busy(controls, false);
                match result {
                    Ok(()) => {
                        processes::set_note(Some("Đã khởi động lại Explorer.".to_owned()));
                    }
                    Err(failure) => {
                        processes::set_note(None);
                        dialogs::error(controls.window, explorer_error(failure));
                    }
                }
                processes::refresh();
            }
            Done::Bar(result) => {
                set_busy(controls, false);
                match result {
                    Ok(()) => {
                        processes::set_note(Some("Đã khởi động lại thanh QCsearch.".to_owned()));
                    }
                    Err(failure) => {
                        processes::set_note(None);
                        dialogs::error(controls.window, &bar_error(failure));
                    }
                }
                processes::refresh();
            }
            Done::Change(result) => {
                set_busy(controls, false);
                match result {
                    Ok(note) => processes::set_note(Some(note)),
                    Err(error) => {
                        processes::set_note(None);
                        dialogs::error(controls.window, &error);
                    }
                }
                processes::refresh();
            }
            Done::Note(None) => {}
            Done::Note(note) => processes::set_note(note),
            Done::Replace(action, result) => {
                set_busy(controls, false);
                super::replace::finish(controls, action, result);
            }
            Done::Holders(round, result) => files::on_found(round, result),
            Done::Run(Ok(())) | Done::Run(Err(run::Failure::Cancelled)) => {}
            Done::Run(Err(run::Failure::Other(error))) => {
                dialogs::error(
                    controls.window,
                    &format!("Không chạy được lệnh này.\n\n{error}"),
                );
            }
            Done::Elevate(Ok(())) => {
                // SAFETY: cửa sổ của app; hàm này chạy trên luồng tạo ra nó.
                let _ = unsafe { DestroyWindow(controls.window) };
                return;
            }
            Done::Elevate(Err(run::Failure::Cancelled)) => {}
            Done::Elevate(Err(run::Failure::Other(error))) => {
                dialogs::error(
                    controls.window,
                    &format!("Không mở lại được với quyền quản trị.\n\n{error}"),
                );
            }
        }
    }
}

fn asked(controls: Controls, selection: Selection, result: Result<Outcome, Refusal>) {
    let name = selection.name.clone();
    let note = match result {
        Ok(Outcome::Closed) => format!("Đã đóng {name}."),
        Ok(Outcome::InBackground) => format!(
            "{name} đã đóng cửa sổ nhưng còn chạy nền. Muốn tắt hẳn thì bấm Đóng app lần nữa."
        ),
        Ok(Outcome::Finishing) => {
            "QCfile đang làm nốt việc với file và sẽ tự thoát. Đừng buộc đóng.".to_owned()
        }
        Ok(Outcome::Waiting(window)) => {
            processes::set_note(None);
            let is_agreed = dialogs::ask(
                controls.window,
                &format!("{name} đang chờ bạn trả lời"),
                "App vẫn hoạt động nhưng chưa đóng. Thường là nó đang hỏi bạn có lưu file không.",
                "Chuyển tới app",
                "Để sau",
                false,
            );
            if is_agreed {
                show(HWND(window as *mut _));
            }
            return;
        }
        Ok(Outcome::Hung) => {
            processes::set_note(None);
            return force(controls, selection, Why::Hung);
        }
        Ok(Outcome::NoWindow) => {
            processes::set_note(None);
            return force(controls, selection, Why::NoWindow);
        }
        Ok(Outcome::Failed) => format!("Windows không đóng được {name}."),
        Err(refusal) => reason(refusal).to_owned(),
    };
    processes::set_note(Some(note));
    processes::refresh();
}

fn show(window: HWND) {
    // SAFETY: các hàm chỉ nhận handle; cửa sổ đã đóng thì chúng báo lỗi.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        let _ = SetForegroundWindow(window);
    }
}

/// Chuột phải hoặc phím Menu trên danh sách. `place` là `None` khi dùng bàn phím.
pub fn context_menu(controls: Controls, place: Option<POINT>) {
    let place = place.unwrap_or_else(super::selected_place);
    match super::view() {
        View::Startup => return startup::context_menu(controls, place),
        View::Users => return users::context_menu(controls, place),
        View::Services => return services::context_menu(controls, place),
        View::Connections => return connections::context_menu(controls, place),
        View::Files if files::button().is_some() => return files::context_menu(controls, place),
        View::Processes | View::Performance | View::Details | View::Files => {}
    }
    let Some(selection) = super::selection() else {
        return;
    };
    let verdict = check(&selection.targets);
    let allow = |is_allowed: bool| if is_allowed { MF_ENABLED } else { MF_GRAYED };
    let can_close = verdict.is_ok() && !IS_BUSY.get();
    let is_details = super::view() == View::Details;
    let target = selection.targets.first();
    // SAFETY: thực đơn do ta tạo và huỷ ở đây; chữ là chuỗi tĩnh.
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let add = |flags: MENU_ITEM_FLAGS, id: usize, text: PCWSTR| {
            let _ = AppendMenuW(menu, flags, id, text);
        };
        if verdict == Err(Refusal::Shell) {
            add(
                allow(!IS_BUSY.get()),
                ID_RESTART,
                w!("&Khởi động lại Explorer"),
            );
        } else {
            add(allow(can_close), ID_CLOSE, w!("&Đóng app\tDelete"));
            add(allow(can_close), ID_FORCE, w!("&Buộc đóng..."));
            if lost_shell(&selection.targets).is_some() && qcsearch::is_shell() {
                add(allow(!is_bar_resting()), ID_RESTART, RESTART_BAR);
            }
        }
        if is_details {
            add(allow(can_close), ID_TREE, w!("Kết thúc &cả cây..."));
            if let Ok(priority) = CreatePopupMenu() {
                let current = target.and_then(tune::priority);
                for (index, (_, name)) in PRIORITIES.iter().enumerate() {
                    let name = HSTRING::from(*name);
                    let _ = AppendMenuW(priority, MF_STRING, ID_PRIORITY + index, &name);
                }
                if let Some(current) = current {
                    let id = |index: usize| (ID_PRIORITY + index) as u32;
                    let last = id(PRIORITIES.len() - 1);
                    let _ = CheckMenuRadioItem(priority, id(0), last, id(current), MF_BYCOMMAND.0);
                }
                let flags = MF_POPUP | allow(verdict.is_ok());
                add(flags, priority.0 as usize, w!("Mức &ưu tiên"));
            }
            add(allow(verdict.is_ok()), ID_CPUS, w!("Chọn &nhân CPU..."));
        }
        add(MF_SEPARATOR, 0, PCWSTR::null());
        add(
            allow(selection.path.is_some()),
            ID_FOLDER,
            w!("&Mở thư mục chứa file"),
        );
        add(
            allow(selection.path.is_some()),
            ID_PROPERTIES,
            w!("&Thuộc tính"),
        );
        add(MF_ENABLED, ID_COPY, w!("&Chép dòng này"));
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(menu, flags, place.x, place.y, None, controls.window, None);
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    };
    match chosen {
        ID_CLOSE => close_selected(controls),
        ID_FORCE => force(controls, selection, Why::Chosen),
        ID_RESTART => restart_explorer(controls),
        ID_FOLDER => open_folder(controls, selection.path),
        ID_PROPERTIES => properties(controls, selection.path),
        ID_COPY => copy(controls.window, &selection.line),
        ID_TREE => force_tree(controls, selection),
        ID_CPUS => choose_cpus(controls, &selection),
        id => {
            let chosen = id
                .checked_sub(ID_PRIORITY)
                .and_then(|at| PRIORITIES.get(at));
            if let (Some((class, name)), Some(target)) = (chosen, selection.targets.first()) {
                let done = format!(
                    "Mức ưu tiên của {} là {} tới khi app này đóng.",
                    selection.name,
                    name.to_lowercase()
                );
                show_change(tune::set_priority(target, *class), done);
            }
        }
    }
}

fn show_change(result: Result<(), Failure>, done: String) {
    processes::set_note(Some(match result {
        Ok(()) => done,
        Err(failure) => change_error(failure).to_owned(),
    }));
}

fn change_error(failure: Failure) -> &'static str {
    match failure {
        Failure::Refused(refusal) => reason(refusal),
        Failure::Failed => "Windows không cho đổi với tiến trình này.",
    }
}

fn choose_cpus(controls: Controls, selection: &Selection) {
    let Some(target) = selection.targets.first() else {
        return;
    };
    match tune::affinity(target) {
        Ok((allowed, system)) => {
            let chosen = dialogs::choose_cpus(controls.window, &selection.name, allowed, system);
            if let Some(mask) = chosen {
                let done = format!(
                    "{} chỉ chạy trên {} luồng CPU tới khi đóng.",
                    selection.name,
                    mask.count_ones()
                );
                show_change(tune::set_affinity(target, mask), done);
            }
        }
        Err(failure) => processes::set_note(Some(change_error(failure).to_owned())),
    }
}

/// Buộc đóng tiến trình đang chọn cùng mọi tiến trình do nó mở, sau khi kể đủ tên.
fn force_tree(controls: Controls, selection: Selection) {
    let selection = Selection {
        name: format!("cả cây của {}", selection.name),
        targets: process_details::tree(),
        ..selection
    };
    force(controls, selection, Why::Tree);
}

/// Tên các tiến trình, tên trùng thì kèm số lượng.
fn names(targets: &[Target]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for target in targets {
        *counts.entry(&target.name).or_default() += 1;
    }
    let names: Vec<String> = counts
        .into_iter()
        .map(|(name, count)| match count {
            1 => name.to_owned(),
            count => format!("{name} ({count})"),
        })
        .collect();
    names.join(", ")
}

/// Mở thư mục chứa file. Không có Explorer thì nhờ QCfile chọn sẵn file.
pub fn open_folder(controls: Controls, path: Option<Arc<str>>) {
    let (Some(path), Some(windows)) = (path, win::windows_folder()) else {
        return;
    };
    if !qcsearch::has_explorer() {
        return spawn(controls.window, move || Done::Run(show_file(&path)));
    }
    spawn(controls.window, move || {
        // Giữ explorer.exe: lúc Explorer làm giao diện, đây là cách Windows mở thư mục và chọn sẵn file.
        let explorer = format!(r"{windows}\explorer.exe");
        Done::Run(run::open(&explorer, &format!("/select,\"{path}\""), false))
    });
}

fn show_file(path: &str) -> Result<(), run::Failure> {
    let qcfile =
        qcfile::installed().filter(|exe| file_info::version(exe).is_some_and(rules::can_choose));
    match (qcfile, rules::folder_of(path)) {
        (Some(exe), _) => run::open(&exe, &format!("--chon \"{path}\""), false),
        // Windows tự chọn app mở thư mục: QCfile nếu nó đã nhận việc này.
        (None, Some(folder)) => run::open(folder, "", false),
        (None, None) => Err(run::Failure::Other(
            "Không tìm thấy thư mục của file này.".to_owned(),
        )),
    }
}

pub fn properties(controls: Controls, path: Option<Arc<str>>) {
    let Some(path) = path else {
        return;
    };
    // SAFETY: chuỗi sống tới hết câu lệnh. Bảng thuộc tính cần COM trên luồng có vòng lặp thông điệp;
    // luồng này giữ COM tới khi app đóng, gọi lại nhiều lần thì không sao.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let path = HSTRING::from(&*path);
        if !SHObjectProperties(Some(controls.window), SHOP_FILEPATH, &path, PCWSTR::null())
            .as_bool()
        {
            dialogs::error(
                controls.window,
                "Không mở được bảng thuộc tính của file này.",
            );
        }
    }
}

pub fn copy(window: HWND, text: &str) {
    let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: vùng nhớ xin đủ cho `units`. Khi SetClipboardData thành công thì vùng nhớ thuộc về
    // Windows; thất bại thì bỏ lại một vùng nhỏ, không dùng tới nữa.
    unsafe {
        if OpenClipboard(Some(window)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units.as_slice())) {
            let place = GlobalLock(memory).cast::<u16>();
            if !place.is_null() {
                place.copy_from_nonoverlapping(units.as_ptr(), units.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0)));
            }
        }
        let _ = CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Key;

    #[test]
    fn loi_hoi_buoc_dong() {
        let target = |pid| Target {
            key: Key { pid, created: 1 },
            name: "qcfile.exe".into(),
            path: None,
        };
        let targets = [target(1), target(2)];
        let found = |is_working, is_watcher| Found {
            is_shell_kept: false,
            is_working,
            is_watcher,
        };
        let text = |count, why, found| force_text(&targets[..count], why, &found);
        assert_eq!(
            text(1, Why::Chosen, found(false, false)),
            "File chưa lưu sẽ mất."
        );
        assert_eq!(
            text(2, Why::Tree, found(false, false)),
            "Các tiến trình sẽ bị đóng: qcfile.exe (2). File chưa lưu sẽ mất. 2 tiến trình sẽ bị \
             đóng cùng lúc."
        );
        // Mọi đường tới lệnh buộc đóng đều phải cảnh báo khi QCfile đang làm dở.
        for why in [Why::Chosen, Why::Tree, Why::Hung, Why::NoWindow] {
            let text = text(1, why, found(true, false));
            assert!(
                text.starts_with("QCfile đang làm dở việc với file. Buộc đóng bây giờ"),
                "{text}"
            );
        }
        let text = text(1, Why::NoWindow, found(false, true));
        assert!(
            text.starts_with("Đây là phần chạy nền của QCfile"),
            "{text}"
        );
    }

    #[test]
    fn hoi_truoc_khi_dong_giao_dien_qcsearch() {
        let program = |program: Program| Target {
            key: Key { pid: 1, created: 1 },
            name: "".into(),
            path: program.path().map(Into::into),
        };
        let other = Target {
            path: Some(r"D:\khac\qcbar.exe".into()),
            ..program(Program::Bar)
        };
        let [bar, shell] = [Program::Bar, Program::Shell].map(program);
        let found = |is_shell_kept| Found {
            is_shell_kept,
            is_working: false,
            is_watcher: false,
        };
        let text = |targets: &[Target]| force_text(targets, Why::Chosen, &found(false));
        assert!(text(std::slice::from_ref(&bar)).contains("mất thanh tác vụ"));
        assert!(text(&[bar.clone(), shell.clone()]).contains("mất cả giao diện"));
        assert_eq!(text(std::slice::from_ref(&other)), "File chưa lưu sẽ mất.");
        // Đóng cả nhóm thì chừa hai chương trình này, chọn riêng thì không.
        let kept = close::without_kept(&[bar.clone(), other.clone(), shell]);
        assert!(kept.len() == 1 && kept[0].path == other.path);
        assert_eq!(close::without_kept(&[bar]).len(), 1);
        let text = force_text(&kept, Why::Chosen, &found(true));
        assert!(text.contains("được giữ lại"), "{text}");
    }

    /// `scripts/thu-khong-explorer.ps1` gọi bài này trên máy ảo đã tắt Explorer.
    #[test]
    #[ignore = "cần máy ảo đã tắt Explorer"]
    fn mo_vi_tri_that() {
        assert!(!qcsearch::has_explorer());
        println!("QCfile: {:?}", qcfile::installed());
        assert_eq!(show_file(&std::env::var("QCTM_FILE").unwrap()), Ok(()));
    }
}

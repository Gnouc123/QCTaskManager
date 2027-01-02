//! Cửa sổ chính: thực đơn, cột trái, ô tìm, khung nội dung và dòng trạng thái.

mod actions;
mod connections;
mod dark;
mod details;
mod dialogs;
mod draw;
mod files;
mod list;
mod nav;
mod parts;
mod performance;
mod process_details;
mod processes;
mod replace;
mod search;
mod services;
mod settings;
mod startup;
mod style;
mod table;
mod users;

use std::cell::Cell;
use std::ffi::OsString;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, RDW_ALLCHILDREN, RDW_ERASE,
    RDW_INVALIDATE, RedrawWindow, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{
    SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOPREFIX, SS_NOTIFY,
};
use windows::Win32::UI::Controls::{
    CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT, ICC_LISTVIEW_CLASSES,
    ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CUSTOMDRAW, NMCUSTOMDRAW,
    NMHDR, WC_LISTVIEWW,
};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_F5, VK_F10, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::Shell::HDROP;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, HSTRING, PCWSTR, Result, w};

pub use replace::uninstall;

use parts::Button;
use processes::Selection;
use settings::Settings;
use style::{paint, scale, theme};

use crate::model::Key;
use crate::read::qcsearch;
use crate::read::worker::{Extras, VIEWS, View, Worker};
use crate::win::{elevation, startup as timing};

const CLASS_NAME: PCWSTR = w!("QCTaskManagerMain");
const TITLE: PCWSTR = w!("QCTaskManager");

/// Kích thước ở 96 DPI.
const MIN_WIDTH: i32 = 520;
const MIN_HEIGHT: i32 = 320;
const MIN_COMPACT: (i32, i32) = (300, 240);
const MARGIN: i32 = 8;
/// Hàng trên cùng: nút thực đơn và ô tìm.
const BAR_TOP: i32 = 5;
const BUTTON_HEIGHT: i32 = 28;
/// Mép trên của cột trái và khung nội dung.
const BODY_TOP: i32 = 40;
/// Mép trái của khung, khi có cột trái.
const FRAME_LEFT: i32 = 134;
/// Từ mép ngoài của khung tới danh sách hay trang bên trong: viền 1, rồi 4 điểm trống.
const FRAME_INSET: i32 = 5;
const FRAME_RADIUS: i32 = 8;
const LINE_HEIGHT: i32 = 24;
const SEARCH_WIDTH: i32 = 200;
const BUTTON_WIDTH: i32 = 110;
const MODE_WIDTH: i32 = 130;
const FOOTER_HEIGHT: i32 = 44;
/// Từ nút bên trái tới câu trạng thái, và từ câu trạng thái tới nút bên phải.
const STATUS_GAP: i32 = 12;
/// Chỗ của ký hiệu cảnh báo trước câu trạng thái.
const WARN_WIDTH: i32 = 21;
const BASE_DPI: i32 = 96;

const ID_LIST: usize = 101;
const ID_SEARCH: usize = 102;
const ID_STATUS: usize = 103;
/// Cột trái.
const ID_NAV: usize = 104;
/// Mã của cửa sổ con ở các tab sau tab Tiến trình.
const ID_PERFORMANCE: usize = 106;
const ID_DETAILS: usize = 107;
const ID_STARTUP: usize = 108;
const ID_USERS: usize = 109;
const ID_SERVICES: usize = 110;
const ID_MODE: usize = 111;
const ID_CONNECTIONS: usize = 112;
const ID_FILES: usize = 113;
/// Ba nút mở thực đơn, theo thứ tự của `MENUS`.
const ID_MENU: usize = 120;
const ID_MENU_END: usize = ID_MENU + MENUS.len();
const ID_EXIT: usize = 201;
const ID_TOPMOST: usize = 202;
const ID_REFRESH: usize = 203;
const ID_OPEN_ALL: usize = 204;
const ID_CLOSE_ALL: usize = 205;
const ID_CLOSE: usize = 105;
const ID_RUN: usize = 206;
const ID_ELEVATE: usize = 207;
const ID_EXPLORER: usize = 208;
/// Xem app nào đang giữ một file, một thư mục.
const ID_HOLD_FILE: usize = 214;
const ID_HOLD_FOLDER: usize = 215;
const RESTART_EXPLORER: PCWSTR = w!("Khởi động lại &Explorer...");
/// Bốn mục về việc thay Task Manager, theo thứ tự của `replace::ITEMS`.
const ID_REPLACE: usize = 230;
const ID_REPLACE_END: usize = ID_REPLACE + replace::ITEMS.len();
/// Tab dùng lần cuối, rồi tới các tab theo thứ tự.
const ID_START: usize = 240;
const ID_START_END: usize = ID_START + VIEWS.len() + 1;
const ID_SPEED: usize = 210;
const ID_NETWORK: usize = 220;
const ID_GPU: usize = 221;

/// Tốc độ làm mới giống Task Manager, mili giây; 0 là tạm dừng.
const SPEEDS: [(PCWSTR, u32); 4] = [
    (w!("&Nhanh (0,5 giây)"), 500),
    (w!("&Thường (1 giây)"), 1000),
    (w!("&Chậm (4 giây)"), 4000),
    (w!("Tạm &dừng"), 0),
];
const DEFAULT_SPEED: usize = 1;

/// Chữ, mép trái và bề rộng của các nút thực đơn.
const MENUS: [(PCWSTR, i32, i32); 3] = [
    (w!("&Tệp"), 8, 46),
    (w!("Tùy &chọn"), 54, 84),
    (w!("&Xem"), 138, 48),
];

/// Luồng đọc có kết quả mới.
const WM_TICK: u32 = WM_APP + 1;
/// Luồng đọc tên app và icon có kết quả mới.
const WM_DETAILS: u32 = WM_APP + 2;
/// Việc đóng app, chạy lệnh... ở luồng riêng đã xong.
const WM_ACTION: u32 = WM_APP + 3;
/// Người dùng mở app lần nữa, nên đưa cửa sổ này lên. Kèm PID (WPARAM) và giờ tạo (LPARAM) thì chọn
/// luôn tiến trình đó. QCfile cũng gửi tin này, nên không được đổi số, ý nghĩa và `CLASS_NAME`.
/// Tin đi qua được cả khi app có quyền quản trị, nên không được dùng để làm gì hơn là chọn dòng.
const WM_SHOW: u32 = WM_APP + 4;

/// Tham số khi app tự mở lại với quyền quản trị: bản cũ sắp đóng nên không nhường cho nó.
pub const REOPEN: &str = "--mo-lai";

#[derive(Clone, Copy)]
struct Controls {
    window: HWND,
    /// Các nút mở thực đơn.
    menus: [HWND; MENUS.len()],
    /// Cột trái, liệt kê các tab.
    nav: HWND,
    search: HWND,
    list: HWND,
    status: HWND,
    button: HWND,
    /// Nút đổi giữa đầy đủ và Ít chi tiết hơn.
    mode: HWND,
    /// Cửa sổ con chính của từng tab, theo thứ tự của `VIEWS`. Trừ tab Tiến trình, chúng chỉ được tạo
    /// khi mở tab lần đầu, để app mở nhanh.
    bodies: [HWND; VIEWS.len()],
}

/// Tab là một danh sách, nên có ô tìm và nút ở góc.
fn has_list(view: View) -> bool {
    view != View::Performance
}

fn tab_name(view: View) -> &'static str {
    match view {
        View::Processes => "Tiến trình",
        View::Performance => "Hiệu năng",
        View::Startup => "Khởi động",
        View::Users => "Người dùng",
        View::Details => "Chi tiết",
        View::Services => "Dịch vụ",
        View::Connections => "Kết nối mạng",
        View::Files => "File bị giữ",
    }
}

thread_local! {
    static VIEW: Cell<View> = const { Cell::new(View::Processes) };
    /// Cài đặt đang dùng và cài đặt đã lưu.
    static SETTINGS: Cell<(Settings, Settings)> =
        const { Cell::new((Settings::new(), Settings::new())) };
    /// Mục khởi động lại đang mang tên thanh QCsearch.
    static IS_BAR_ITEM: Cell<bool> = const { Cell::new(false) };
    /// Thực đơn của ba nút. Không gắn vào cửa sổ, nên app phải tự huỷ.
    static MENU: Cell<HMENU> = const { Cell::new(HMENU(std::ptr::null_mut())) };
}

fn settings() -> Settings {
    SETTINGS.get().0
}

fn change_settings(change: impl FnOnce(&mut Settings)) {
    let (mut settings, saved) = SETTINGS.get();
    change(&mut settings);
    SETTINGS.set((settings, saved));
}

/// Các phần thêm thật sự được bật: cột Mạng cần quyền quản trị.
fn active_extras() -> Extras {
    let mut extras = settings().extras;
    extras.network &= elevation::is_elevated().unwrap_or(false);
    extras
}

/// Ghi lại cỡ cửa sổ và tab đang mở.
fn save_settings(window: HWND) {
    if timing::is_on() {
        return; // Đang đo lúc mở, không dùng cài đặt thật.
    }
    change_settings(|settings| {
        if let Some(size) = settings::size_of_window(window) {
            *settings.current_size() = size;
        }
        if !settings.extras.is_compact {
            settings.view = view();
        }
    });
    let (settings, saved) = SETTINGS.get();
    settings.save(&saved);
    SETTINGS.set((settings, settings));
}

/// Tab đang mở.
fn view() -> View {
    VIEW.get()
}

fn controls() -> Option<Controls> {
    processes::controls()
}

/// Dòng đang chọn ở tab đang mở.
fn selection() -> Option<Selection> {
    match view() {
        View::Processes => processes::selection(),
        View::Details => process_details::selection(),
        View::Files => files::selection(),
        View::Performance | View::Startup | View::Users | View::Services | View::Connections => {
            None
        }
    }
}

fn selected_place() -> POINT {
    match view() {
        View::Details => process_details::selected_place(),
        View::Startup => table::selected_place(&startup::TABLE),
        View::Users => table::selected_place(&users::TABLE),
        View::Services => table::selected_place(&services::TABLE),
        View::Connections => table::selected_place(&connections::TABLE),
        View::Files => table::selected_place(&files::TABLE),
        View::Processes | View::Performance => processes::selected_place(),
    }
}

/// Cửa sổ con chính của một tab.
fn body(controls: Controls, view: View) -> HWND {
    controls.bodies[view as usize]
}

/// Các danh sách đã được tạo.
fn lists(controls: Controls) -> impl Iterator<Item = HWND> {
    VIEWS
        .into_iter()
        .filter(|view| has_list(*view))
        .map(move |view| body(controls, view))
        .filter(|list| !list.is_invalid())
}

fn create_body(window: HWND, view: View, dpi: i32) -> Result<HWND> {
    let list = |name, id| create_child(window, WC_LISTVIEWW, name, list::style(), id);
    match view {
        View::Processes => Err(Error::empty()), // Luôn có sẵn.
        View::Performance => performance::create(window, ID_PERFORMANCE, dpi),
        View::Details => {
            let list = list(w!("Chi tiết"), ID_DETAILS)?;
            process_details::start(list, dpi);
            Ok(list)
        }
        View::Startup => {
            let list = list(w!("Khởi động"), ID_STARTUP)?;
            table::start(&startup::TABLE, list, &startup::HEADS, dpi);
            Ok(list)
        }
        View::Users => {
            let list = list(w!("Người dùng"), ID_USERS)?;
            table::start(&users::TABLE, list, &users::HEADS, dpi);
            Ok(list)
        }
        View::Services => {
            let list = list(w!("Dịch vụ"), ID_SERVICES)?;
            table::start(&services::TABLE, list, &services::HEADS, dpi);
            Ok(list)
        }
        View::Connections => {
            let list = list(w!("Kết nối mạng"), ID_CONNECTIONS)?;
            table::start(&connections::TABLE, list, &connections::HEADS, dpi);
            Ok(list)
        }
        View::Files => {
            let list = list(w!("File bị giữ"), ID_FILES)?;
            table::start(&files::TABLE, list, &files::HEADS, dpi);
            Ok(list)
        }
    }
}

/// Lọc và sắp xếp lại các dòng đã đọc của một tab.
fn rebuild(view: View) {
    match view {
        View::Details => process_details::rebuild(),
        View::Startup => table::arrange(&startup::TABLE),
        View::Users => table::arrange(&users::TABLE),
        View::Services => table::arrange(&services::TABLE),
        View::Connections => table::arrange(&connections::TABLE),
        View::Files => table::arrange(&files::TABLE),
        View::Processes | View::Performance => {}
    }
}

/// Mở một tab. Tab cũ bị giấu và luồng đọc thôi đọc phần của nó.
fn show_tab(wanted: View) {
    let Some(mut controls) = controls() else {
        return;
    };
    if body(controls, wanted).is_invalid() {
        let Ok(created) = create_body(controls.window, wanted, processes::dpi()) else {
            return;
        };
        controls.bodies[wanted as usize] = created;
        color_scroll_bars(created);
        let list = has_list(wanted).then_some(created);
        processes::set_controls(controls, list);
    }
    let old = VIEW.replace(wanted);
    if old == wanted {
        return;
    }
    let has_list = has_list(wanted);
    processes::show(wanted);
    layout(controls);
    // SAFETY: các control còn sống.
    unsafe {
        let show = |control, is_shown| {
            let _ = ShowWindow(control, if is_shown { SW_SHOWNA } else { SW_HIDE });
        };
        show(body(controls, wanted), true);
        show(body(controls, old), false);
        show(controls.search, has_list);
        show(controls.button, has_list);
        // Đang bấm ở cột trái thì để phím ở đó, như Task Manager.
        if GetFocus() != controls.nav {
            let _ = SetFocus(Some(body(controls, wanted)));
        }
    }
    if wanted == View::Performance {
        performance::focus();
    }
    // Vẽ lại những gì đã đổi trong lúc tab này bị giấu.
    processes::on_activate();
    rebuild(wanted);
    actions::on_selection();
}

/// Mở một tab từ nơi khác cột trái.
fn open_tab(wanted: View) {
    if let Some(controls) = controls() {
        send(controls.nav, LB_SETCURSEL, wanted as usize, 0);
        show_tab(wanted);
    }
}

/// Đổi giữa đầy đủ và Ít chi tiết hơn.
fn toggle_mode(controls: Controls) {
    change_settings(|settings| {
        if let Some(size) = settings::size_of_window(controls.window) {
            *settings.current_size() = size;
        }
        if !settings.extras.is_compact {
            settings.view = view();
        }
        settings.extras.is_compact = !settings.extras.is_compact;
    });
    let mut settings = settings();
    let is_compact = settings.extras.is_compact;
    let view = if is_compact {
        View::Processes
    } else {
        settings.view
    };
    send(controls.nav, LB_SETCURSEL, view as usize, 0);
    show_tab(view);
    let Some(controls) = processes::controls() else {
        return;
    };
    processes::set_extras(active_extras());
    show_mode(controls, is_compact);
    // SAFETY: cửa sổ còn sống.
    unsafe {
        let dpi = GetDpiForWindow(controls.window) as i32;
        let (width, height) = *settings.current_size();
        if IsZoomed(controls.window).as_bool() {
            let _ = ShowWindow(controls.window, SW_RESTORE);
        }
        let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        let (width, height) = (scale(width, dpi), scale(height, dpi));
        let _ = SetWindowPos(controls.window, None, 0, 0, width, height, flags);
        layout(controls);
        if is_compact || has_list(view) {
            let _ = SetFocus(Some(body(controls, view)));
        }
    }
}

/// Giấu hoặc hiện những phần chỉ có ở chế độ đầy đủ.
fn show_mode(controls: Controls, is_compact: bool) {
    let text = match is_compact {
        true => w!("Nhiều chi tiết hơn"),
        false => w!("Ít chi tiết hơn"),
    };
    let show = |is_shown| if is_shown { SW_SHOWNA } else { SW_HIDE };
    // SAFETY: các control còn sống; chữ là chuỗi tĩnh.
    unsafe {
        let _ = SetWindowTextW(controls.mode, text);
        for control in controls.menus.into_iter().chain([controls.nav]) {
            let _ = ShowWindow(control, show(!is_compact));
        }
        let has_search = !is_compact && has_list(view());
        let _ = ShowWindow(controls.search, show(has_search));
    }
}

/// Bật hoặc tắt một cột ở tab Tiến trình.
fn toggle_column(controls: Controls, id: usize) {
    let is_elevated = elevation::is_elevated().unwrap_or(false);
    if id == ID_NETWORK && !is_elevated {
        if dialogs::ask(
            controls.window,
            "Cột Mạng cần quyền quản trị",
            "Windows chỉ cho người quản trị xem app nào đang dùng mạng. Mở lại QCTaskManager với quyền \
             quản trị để bật cột này?",
            "Mở lại",
            "Hủy",
            false,
        ) {
            change_settings(|settings| settings.extras.network = true);
            actions::elevate(controls);
        }
        return;
    }
    change_settings(|settings| {
        let extras = &mut settings.extras;
        match id {
            ID_NETWORK => extras.network = !extras.network,
            _ => extras.gpu = !extras.gpu,
        }
    });
    check_columns();
    processes::set_extras(active_extras());
}

fn check_columns() {
    let extras = active_extras();
    for (id, is_on) in [(ID_NETWORK, extras.network), (ID_GPU, extras.gpu)] {
        let check = if is_on { MF_CHECKED } else { MF_UNCHECKED };
        // SAFETY: thực đơn còn sống.
        unsafe { CheckMenuItem(MENU.get(), id as u32, check.0) };
    }
}

/// Chuyển sang tab kế tiếp hoặc tab trước.
fn step_tab(controls: Controls, is_back: bool) {
    let step = if is_back { VIEWS.len() - 1 } else { 1 };
    let next = (view() as usize + step) % VIEWS.len();
    send(controls.nav, LB_SETCURSEL, next, 0);
    show_tab(VIEWS[next]);
}

/// Mở cửa sổ chính và chạy tới khi người dùng đóng. App đang mở thì đưa cửa sổ đó lên.
pub fn run(timing: Option<OsString>, is_reopened: bool, wanted: Option<Key>) -> Result<()> {
    // SAFETY: các con trỏ truyền vào là hằng chuỗi tĩnh hoặc biến cục bộ còn sống khi gọi;
    // `window_proc` có đúng chữ ký mà Windows yêu cầu.
    unsafe {
        if !is_reopened && let Ok(window) = FindWindowW(CLASS_NAME, None) {
            // Bản đang mở tự làm việc này: nó có thể có quyền quản trị, và Windows không cho bản này
            // đổi cửa sổ của nó.
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(
                Some(window),
                WM_SHOW,
                WPARAM(wanted.map_or(0, |key| key.pid as usize)),
                LPARAM(wanted.map_or(0, |key| key.created as isize)),
            );
            return Ok(());
        }
        // Đo tốc độ mở thì luôn đo ở tab Tiến trình.
        let mut settings = match timing::is_on() {
            true => Settings::new(),
            false => Settings::read(),
        };
        settings.view = settings.start.unwrap_or(settings.view);
        SETTINGS.set((settings, settings));
        let extras = active_extras();
        let first = if extras.is_compact {
            View::Processes
        } else {
            settings.view
        };
        // Luồng đọc báo có số liệu qua cửa sổ này, 0 là chưa có cửa sổ.
        let target = Arc::new(AtomicIsize::new(0));
        let notify = |message| {
            let target = target.clone();
            move || {
                let window = HWND(target.load(Ordering::Acquire) as *mut _);
                if !window.is_invalid() {
                    // Cửa sổ đã đóng thì lệnh gửi chỉ báo lỗi.
                    let _ = PostMessageW(Some(window), message, WPARAM(0), LPARAM(0));
                }
            }
        };
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(Error::from_thread());
        }
        let system_dpi = GetDpiForSystem() as i32;
        let size = *settings.current_size();
        MENU.set(create_menu()?);
        check_columns();
        let topmost = match settings.is_topmost {
            true => WS_EX_TOPMOST,
            false => WINDOW_EX_STYLE::default(),
        };
        let window = CreateWindowExW(
            // Nhận file thả vào. Đặt cờ này thì khỏi gọi Shell lúc mở.
            WS_EX_CONTROLPARENT | WS_EX_ACCEPTFILES | topmost,
            CLASS_NAME,
            TITLE,
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(size.0, system_dpi),
            scale(size.1, system_dpi),
            None,
            None,
            Some(instance),
            None,
        )?;
        let _ = ChangeWindowMessageFilterEx(window, WM_SHOW, MSGFLT_ALLOW, None);
        // Nền sáng là mặc định của Windows, khỏi phải nạp DWM lúc đang mở.
        if theme().colors.is_dark() {
            color_title(window);
            dark::set_menus(true);
        }
        timing::mark("Tạo cửa sổ");
        // Hiện khung ngay rồi mới dựng bên trong. Chưa kích hoạt ở đây, vì lúc đó Windows nạp bộ gõ
        // và việc này lâu hơn cả phần dựng và vẽ danh sách.
        let _ = ShowWindow(window, SW_SHOWNA);
        timing::mark("Hiện khung");
        // Chạy trong lúc dựng phần bên trong, để danh sách thường đã có ngay từ lần vẽ đầu. Chạy sớm hơn
        // thì ở lần mở đầu sau khi bật máy, hai bên tranh nhau đọc ổ đĩa và cửa sổ hiện chậm.
        let worker = Worker::start(SPEEDS[DEFAULT_SPEED].1, first, extras, notify(WM_TICK))?;
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let icon = app_icon(instance, metric).0 as isize;
            send(window, WM_SETICON, kind as usize, icon);
        }
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES | ICC_STANDARD_CLASSES,
        });
        let controls = create_controls(window, instance)?;
        timing::mark("Tạo cột trái, danh sách, ô tìm");
        let dpi = GetDpiForWindow(window) as i32;
        processes::start(controls, dpi, worker, extras, notify(WM_DETAILS))?;
        target.store(window.0 as isize, Ordering::Release);
        color_scroll_bars(controls.list);
        if dpi != system_dpi {
            let (width, height) = (scale(size.0, dpi), scale(size.1, dpi));
            let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(window, None, 0, 0, width, height, flags);
        }
        layout(controls);
        timing::mark("Phông, sắp chỗ");
        // Luồng nào xong trước khi có cửa sổ thì không báo được, nên tự lấy ở đây.
        processes::on_tick();
        processes::on_details();
        timing::mark("Lấy danh sách đã đọc");
        // Mở ở tab khác thì danh sách tiến trình không được hiện.
        let menus = controls.menus.map(|menu| (menu, !extras.is_compact));
        for (control, is_shown) in menus.into_iter().chain([
            (controls.nav, !extras.is_compact),
            (controls.search, !extras.is_compact),
            (controls.list, first == View::Processes),
            (controls.status, true),
            (controls.mode, true),
            (controls.button, true),
        ]) {
            if is_shown {
                let _ = ShowWindow(control, SW_SHOWNA);
                let _ = UpdateWindow(control);
            }
        }
        if extras.is_compact {
            show_mode(controls, true);
        }
        if first != View::Processes {
            send(controls.nav, LB_SETCURSEL, first as usize, 0);
            show_tab(first);
        }
        let _ = UpdateWindow(window);
        timing::mark("Vẽ lần đầu");
        let _ = SetForegroundWindow(window);
        timing::mark("Kích hoạt");
        finish_timing(window);
        let shown = processes::controls().unwrap_or(controls);
        let _ = SetFocus(Some(body(shown, view())));
        if !timing::is_on() {
            replace::check_returned(controls);
        }
        if let Some(key) = wanted {
            processes::reveal_process(key);
        }
        let result = message_loop(controls);
        let _ = DestroyMenu(MENU.take());
        result?;
    }
    if let (Some(path), Some(report)) = (timing, timing::take()) {
        std::fs::write(path, report).map_err(|_| Error::from_thread())?;
    }
    Ok(())
}

/// Đang đo lúc mở mà danh sách đã có dữ liệu thì vẽ nốt, ghi lại rồi đóng.
fn finish_timing(window: HWND) {
    if timing::is_on() && processes::has_rows() {
        // SAFETY: cửa sổ còn sống.
        unsafe {
            let _ = UpdateWindow(window);
            timing::mark("Danh sách có dữ liệu");
            let _ = DestroyWindow(window);
        }
    }
}

pub fn show_error(text: &str) {
    show_message(text, MB_ICONERROR);
}

fn show_info(text: &str) {
    show_message(text, MB_ICONINFORMATION);
}

fn show_message(text: &str, icon: MESSAGEBOX_STYLE) {
    // SAFETY: chuỗi HSTRING sống tới hết câu lệnh.
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), TITLE, MB_OK | icon);
    }
}

/// Icon trong file exe (`build.rs` đặt mã 1), đúng cỡ theo màn hình.
fn app_icon(instance: HINSTANCE, metric: SYSTEM_METRICS_INDEX) -> HICON {
    // Quy ước MAKEINTRESOURCE: mã tài nguyên được truyền dưới dạng con trỏ.
    let id = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: `id` là mã số, Windows không đọc nó như con trỏ.
    unsafe {
        let size = GetSystemMetrics(metric);
        LoadImageW(Some(instance), id, IMAGE_ICON, size, size, LR_SHARED)
            .map_or(HICON::default(), |handle| HICON(handle.0))
    }
}

fn message_loop(controls: Controls) -> Result<()> {
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` là biến cục bộ hợp lệ trong suốt vòng lặp.
        unsafe {
            match GetMessageW(&mut message, None, 0, 0).0 {
                -1 => return Err(Error::from_thread()),
                0 => return Ok(()),
                // F10 tới bằng thông điệp riêng, vì Windows dành nó cho thực đơn.
                _ if matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN)
                    && shortcut(message.message, message.wParam.0) => {}
                // Cho phép di chuyển giữa các control bằng phím Tab.
                _ if IsDialogMessageW(controls.window, &message).as_bool() => {}
                _ => {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }
}

/// F5 làm mới, Ctrl+F tìm, F10 tới nút thực đơn đầu tiên.
fn shortcut(message: u32, key: usize) -> bool {
    let Some(controls) = processes::controls() else {
        return false;
    };
    let is_full = !settings().extras.is_compact;
    // SAFETY: các hàm chỉ nhận số và handle của cửa sổ này.
    unsafe {
        if message == WM_SYSKEYDOWN {
            let is_menu = is_full && key == usize::from(VK_F10.0);
            if is_menu {
                let _ = SetFocus(Some(controls.menus[0]));
            }
            return is_menu;
        }
        if key == usize::from(VK_F5.0) {
            processes::refresh();
            return true;
        }
        if is_full && key == usize::from(b'F') && GetKeyState(VK_CONTROL.0.into()) < 0 {
            let _ = SetFocus(Some(controls.search));
            return true;
        }
        if is_full && key == usize::from(VK_TAB.0) && GetKeyState(VK_CONTROL.0.into()) < 0 {
            step_tab(controls, GetKeyState(VK_SHIFT.0.into()) < 0);
            return true;
        }
        let is_list = [View::Processes, View::Details, View::Files]
            .map(|view| body(controls, view))
            .contains(&GetFocus());
        if key == usize::from(VK_DELETE.0) && is_list {
            actions::close_selected(controls);
            return true;
        }
    }
    false
}

fn create_menu() -> Result<HMENU> {
    // SAFETY: chữ là chuỗi tĩnh; thực đơn con thuộc về thực đơn cha, và thực đơn cha được huỷ ở cuối `run`.
    unsafe {
        let add = |menu: HMENU, id: usize, text: PCWSTR| AppendMenuW(menu, MF_STRING, id, text);
        let file = CreatePopupMenu()?;
        add(file, ID_RUN, w!("&Chạy tác vụ mới..."))?;
        add(file, ID_EXPLORER, RESTART_EXPLORER)?;
        add(file, ID_HOLD_FILE, w!("Xem app nào giữ &file..."))?;
        add(file, ID_HOLD_FOLDER, w!("Xem app nào giữ thư &mục..."))?;
        add(file, ID_ELEVATE, w!("Mở lại với quyền &quản trị"))?;
        if elevation::is_elevated().unwrap_or(false) {
            let _ = EnableMenuItem(file, ID_ELEVATE as u32, MF_GRAYED);
        }
        AppendMenuW(file, MF_SEPARATOR, 0, None)?;
        add(file, ID_EXIT, w!("T&hoát"))?;
        let options = CreatePopupMenu()?;
        add(options, ID_TOPMOST, w!("&Luôn ở trên cùng"))?;
        if settings().is_topmost {
            CheckMenuItem(options, ID_TOPMOST as u32, MF_CHECKED.0);
        }
        let start = CreatePopupMenu()?;
        add(start, ID_START, w!("Tab &dùng lần cuối"))?;
        for (index, view) in VIEWS.into_iter().enumerate() {
            let name = HSTRING::from(tab_name(view));
            add(start, ID_START + 1 + index, PCWSTR(name.as_ptr()))?;
        }
        check_start(start);
        AppendMenuW(options, MF_POPUP, start.0 as usize, w!("Tab khi &mở app"))?;
        AppendMenuW(options, MF_SEPARATOR, 0, None)?;
        for (index, text) in replace::ITEMS.into_iter().enumerate() {
            add(options, ID_REPLACE + index, text)?;
        }
        let speed = CreatePopupMenu()?;
        for (index, (text, _)) in SPEEDS.into_iter().enumerate() {
            add(speed, ID_SPEED + index, text)?;
        }
        check_speed(speed, DEFAULT_SPEED);
        let view = CreatePopupMenu()?;
        add(view, ID_REFRESH, w!("&Làm mới ngay\tF5"))?;
        AppendMenuW(view, MF_POPUP, speed.0 as usize, w!("&Tốc độ làm mới"))?;
        AppendMenuW(view, MF_SEPARATOR, 0, None)?;
        add(view, ID_OPEN_ALL, w!("&Mở rộng tất cả"))?;
        add(view, ID_CLOSE_ALL, w!("Thu &gọn tất cả"))?;
        AppendMenuW(view, MF_SEPARATOR, 0, None)?;
        add(view, ID_NETWORK, w!("Cột &Mạng (cần quyền quản trị)"))?;
        add(view, ID_GPU, w!("Cột &Card đồ họa"))?;
        let bar = CreateMenu()?;
        AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("&Tệp"))?;
        AppendMenuW(bar, MF_POPUP, options.0 as usize, w!("Tùy &chọn"))?;
        AppendMenuW(bar, MF_POPUP, view.0 as usize, w!("&Xem"))?;
        Ok(bar)
    }
}

fn check_start(menu: HMENU) {
    let index = settings().start.map_or(0, |view| view as usize + 1);
    let [first, last, chosen] = [ID_START, ID_START_END - 1, ID_START + index].map(|id| id as u32);
    // SAFETY: thực đơn còn sống; các mã nằm trong nhóm này.
    let _ = unsafe { CheckMenuRadioItem(menu, first, last, chosen, MF_BYCOMMAND.0) };
}

fn check_speed(menu: HMENU, index: usize) {
    let id = |index: usize| (ID_SPEED + index) as u32;
    // SAFETY: thực đơn còn sống; các mã nằm trong nhóm tốc độ.
    let _ =
        unsafe { CheckMenuRadioItem(menu, id(0), id(SPEEDS.len() - 1), id(index), MF_BYCOMMAND.0) };
}

fn create_controls(window: HWND, instance: HINSTANCE) -> Result<Controls> {
    let create = |class: PCWSTR, text: PCWSTR, style: WINDOW_STYLE, id: usize| {
        // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                text,
                // Hiện ra sau khi đã xếp chỗ, để không phải vẽ nhiều lần.
                WS_CHILD | style,
                0,
                0,
                0,
                0,
                Some(window),
                Some(HMENU(id as *mut _)),
                Some(instance),
                None,
            )
        }
    };
    // WS_GROUP để phím mũi tên chỉ đi trong ba nút thực đơn, còn phím Tab đi qua mọi control.
    let push = WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP;
    let menu = |index: usize| {
        let group = if index == 0 {
            WS_GROUP
        } else {
            WINDOW_STYLE(0)
        };
        create(w!("BUTTON"), MENUS[index].0, push | group, ID_MENU + index)
    };
    let menus = [menu(0)?, menu(1)?, menu(2)?];
    let nav = create(
        w!("LISTBOX"),
        w!("Các tab"),
        nav::style() | WS_TABSTOP | WS_GROUP,
        ID_NAV,
    )?;
    nav::start(nav);
    let list = create(
        WC_LISTVIEWW,
        w!("Tiến trình"),
        list::style() | WS_TABSTOP | WS_GROUP,
        ID_LIST,
    )?;
    let search = create(
        w!("EDIT"),
        w!(""),
        WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP | WS_GROUP,
        ID_SEARCH,
    )?;
    search::start(search);
    let status = create(
        w!("STATIC"),
        w!("Đang đọc danh sách tiến trình..."),
        // Chữ nằm giữa theo chiều dọc, dài quá thì có dấu ba chấm; tên app có thể có dấu &.
        // Bấm vào câu báo rò rỉ thì tới app đó.
        WINDOW_STYLE(SS_CENTERIMAGE.0 | SS_ENDELLIPSIS.0 | SS_NOTIFY.0 | SS_NOPREFIX.0),
        ID_STATUS,
    )?;
    let button = create(
        w!("BUTTON"),
        w!("Đóng app"),
        push | WS_GROUP | WS_DISABLED,
        ID_CLOSE,
    )?;
    let mode = create(
        w!("BUTTON"),
        w!("Ít chi tiết hơn"),
        push | WS_GROUP,
        ID_MODE,
    )?;
    let mut bodies = [HWND::default(); VIEWS.len()];
    bodies[View::Processes as usize] = list;
    Ok(Controls {
        window,
        menus,
        nav,
        search,
        list,
        status,
        button,
        mode,
        bodies,
    })
}

/// Tạo cửa sổ con của một tab, chưa hiện.
fn create_child(
    window: HWND,
    class: PCWSTR,
    text: PCWSTR,
    style: WINDOW_STYLE,
    id: usize,
) -> Result<HWND> {
    // SAFETY: tên lớp và chữ là chuỗi tĩnh; `window` là cửa sổ cha còn sống.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            text,
            WS_CHILD | WS_TABSTOP | style,
            0,
            0,
            0,
            0,
            Some(window),
            Some(HMENU(id as *mut _)),
            Some(GetModuleHandleW(None)?.into()),
            None,
        )
    }
}

/// Khung nội dung, trong vùng trong của cửa sổ chính.
fn frame(area: RECT, dpi: i32) -> RECT {
    let size = |value| scale(value, dpi);
    let (left, top, under) = match settings().extras.is_compact {
        // Ít chi tiết hơn: không có hàng trên và cột trái; dòng trạng thái nằm riêng, phía trên hai nút.
        true => (MARGIN, MARGIN, FOOTER_HEIGHT + LINE_HEIGHT),
        false => (FRAME_LEFT, BODY_TOP, FOOTER_HEIGHT),
    };
    RECT {
        left: size(left),
        top: size(top),
        right: area.right - size(MARGIN),
        bottom: area.bottom - size(under),
    }
}

/// Khung của ô tìm. Ô chữ nằm lọt bên trong, sau kính lúp.
fn search_frame(area: RECT, dpi: i32) -> RECT {
    let right = area.right - scale(MARGIN, dpi);
    let top = scale(BAR_TOP, dpi);
    RECT {
        left: (right - scale(SEARCH_WIDTH, dpi)).max(0),
        top,
        right,
        bottom: top + scale(BUTTON_HEIGHT, dpi),
    }
}

fn layout(controls: Controls) {
    let mut area = RECT::default();
    // SAFETY: các cửa sổ còn sống; `area` là biến cục bộ.
    unsafe {
        let _ = GetClientRect(controls.window, &mut area);
        let dpi = GetDpiForWindow(controls.window) as i32;
        let size = |value| scale(value, dpi);
        let place = |control: HWND, x: i32, y: i32, width: i32, height: i32| {
            let (width, height) = (width.max(0), height.max(0));
            let _ = MoveWindow(control, x, y, width, height, true);
        };
        let tall = size(BUTTON_HEIGHT);
        for (menu, (_, left, width)) in controls.menus.into_iter().zip(MENUS) {
            place(menu, size(left), size(BAR_TOP), size(width), tall);
        }
        let (width, height) = nav::size(dpi);
        // Cửa sổ thấp thì cột trái ngắn lại và tự cuộn theo phím.
        let room = area.bottom - size(BODY_TOP + FOOTER_HEIGHT);
        let height = height.min(room);
        place(controls.nav, size(MARGIN), size(BODY_TOP), width, height);
        let text = search::text_area(search_frame(area, dpi), dpi);
        let (width, height) = (text.right - text.left, text.bottom - text.top);
        place(controls.search, text.left, text.top, width, height);
        let (frame, inset) = (frame(area, dpi), size(FRAME_INSET));
        place(
            body(controls, view()),
            frame.left + inset,
            frame.top + inset,
            frame.right - frame.left - inset * 2,
            frame.bottom - frame.top - inset * 2,
        );
        let top = area.bottom - size(FOOTER_HEIGHT - MARGIN);
        let button_left = (area.right - size(BUTTON_WIDTH + MARGIN)).max(0);
        place(controls.button, button_left, top, size(BUTTON_WIDTH), tall);
        place(controls.mode, size(MARGIN), top, size(MODE_WIDTH), tall);
        // Khung, viền ô tìm và ký hiệu cảnh báo do cửa sổ chính vẽ.
        let _ = InvalidateRect(Some(controls.window), None, false);
    }
    place_status(controls);
    if view() == View::Processes {
        processes::fit_columns();
    }
}

/// Câu trạng thái nhường chỗ cho ký hiệu cảnh báo khi đang báo rò rỉ.
fn place_status(controls: Controls) {
    let mut area = RECT::default();
    // SAFETY: các cửa sổ còn sống; `area` là biến cục bộ.
    unsafe {
        let _ = GetClientRect(controls.window, &mut area);
        let dpi = GetDpiForWindow(controls.window) as i32;
        let status = status_area(area, dpi);
        let warn = match processes::leaking().is_some() {
            true => scale(WARN_WIDTH, dpi),
            false => 0,
        };
        let _ = MoveWindow(
            controls.status,
            status.left + warn,
            status.top,
            (status.right - status.left - warn).max(0),
            (status.bottom - status.top).max(0),
            true,
        );
        // Ký hiệu cảnh báo do cửa sổ chính vẽ.
        let _ = InvalidateRect(Some(controls.window), Some(&status), false);
    }
}

/// Chỗ của ký hiệu cảnh báo và câu trạng thái.
fn status_area(area: RECT, dpi: i32) -> RECT {
    let size = |value| scale(value, dpi);
    let (left, right, top, height) = match settings().extras.is_compact {
        true => (
            MARGIN,
            MARGIN,
            area.bottom - size(FOOTER_HEIGHT + LINE_HEIGHT),
            LINE_HEIGHT,
        ),
        false => (
            MARGIN + MODE_WIDTH + STATUS_GAP,
            MARGIN + BUTTON_WIDTH + STATUS_GAP,
            area.bottom - size(FOOTER_HEIGHT - MARGIN),
            BUTTON_HEIGHT,
        ),
    };
    RECT {
        left: size(left),
        top,
        right: area.right - size(right),
        bottom: top + size(height),
    }
}

/// Vẽ nền, khung nội dung, viền ô tìm và ký hiệu cảnh báo. Các control tự vẽ phần của mình.
fn draw_window(window: HWND) {
    let mut info = PAINTSTRUCT::default();
    let mut area = RECT::default();
    // SAFETY: cửa sổ còn sống và đang được vẽ; vùng vẽ được trả lại ở cuối khối.
    unsafe {
        let dc = BeginPaint(window, &mut info);
        let _ = GetClientRect(window, &mut area);
        let theme = theme();
        let (colors, fonts, dpi) = theme.parts();
        let size = |value| scale(value, dpi);
        let frame = frame(area, dpi);
        let radius = size(FRAME_RADIUS);
        let has_search = !settings().extras.is_compact && has_list(view());
        let has_warn = processes::leaking().is_some();
        // Chỉ hai dải có góc bo cần ảnh đệm. Phần giữa toàn đường thẳng, tô thẳng lên màn hình để ảnh
        // đệm không phải lớn bằng cửa sổ.
        let (upper, lower) = (frame.top + radius, frame.bottom - radius);
        for (top, bottom) in [(0, upper), (lower, area.bottom)] {
            let strip = RECT {
                top,
                bottom,
                ..area
            };
            paint(dc, strip, colors.back, |canvas| {
                canvas.bordered(frame, radius, colors.line, colors.card, size(1));
                if has_search && top == 0 {
                    search::draw(canvas, search_frame(area, dpi), theme.parts());
                }
                if has_warn && top > 0 {
                    let status = status_area(area, dpi);
                    let place = RECT {
                        right: status.left + size(16),
                        ..status
                    };
                    canvas.glyph(0xE7BA, place, fonts.symbol, colors.warn);
                }
            });
        }
        let line = size(1);
        let (left, right) = (frame.left, frame.right);
        for (from, to, color) in [
            (0, left, colors.back),
            (left, left + line, colors.line),
            (left + line, right - line, colors.card),
            (right - line, right, colors.line),
            (right, area.right, colors.back),
        ] {
            let part = RECT {
                left: from,
                right: to,
                top: upper,
                bottom: lower,
            };
            style::fill(dc, part, color);
        }
        let _ = EndPaint(window, &info);
    }
}

/// Đổi mọi phần sang bảng màu vừa chọn.
fn recolor(window: HWND) {
    if let Some(controls) = processes::controls() {
        lists(controls).for_each(list::set_colors);
        let bodies = VIEWS.into_iter().map(|view| body(controls, view));
        bodies
            .filter(|body| !body.is_invalid())
            .for_each(color_scroll_bars);
    }
    dark::set_menus(theme().colors.is_dark());
    color_title(window);
    // SAFETY: cửa sổ còn sống. Đổi trạng thái rồi trả lại để thanh tiêu đề được vẽ bằng màu mới.
    unsafe {
        let is_active = GetForegroundWindow() == window;
        for state in [!is_active, is_active] {
            send(window, WM_NCACTIVATE, state.into(), 0);
        }
        let flags = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
        let _ = RedrawWindow(Some(window), None, None, flags);
    }
}

fn color_scroll_bars(body: HWND) {
    dark::set_scroll_bars(body, theme().colors.is_dark());
}

/// Xin thanh tiêu đề tối hoặc sáng theo bảng màu. Windows quá cũ thì để sáng.
fn color_title(window: HWND) {
    let is_dark = BOOL::from(theme().colors.is_dark());
    // SAFETY: cửa sổ còn sống; giá trị là biến cục bộ và được truyền kèm đúng kích thước.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const is_dark).cast(),
            size_of::<BOOL>() as u32,
        )
    };
}

/// Vẽ nút trong `NM_CUSTOMDRAW`.
///
/// # Safety
/// `info` phải do nút đang vẽ gửi.
unsafe fn draw_button(info: &NMCUSTOMDRAW, kind: Button, under: u32) -> LRESULT {
    if info.dwDrawStage != CDDS_PREPAINT {
        return LRESULT(CDRF_DODEFAULT as isize);
    }
    let mut text = [0u16; 64];
    // SAFETY: nút đang gửi thông báo nên còn sống; vùng nhớ là biến cục bộ.
    unsafe {
        let length = GetWindowTextW(info.hdr.hwndFrom, &mut text) as usize;
        let text = String::from_utf16_lossy(text.get(..length).unwrap_or_default());
        parts::button(info, &text, kind, under, theme().parts());
    }
    LRESULT(CDRF_SKIPDEFAULT as isize)
}

/// Mục khởi động lại đổi theo giao diện đang chạy. Lúc Explorer làm giao diện thì không đổi gì.
fn update_restart_item() {
    let is_bar = qcsearch::is_shell();
    if !IS_BAR_ITEM.replace(is_bar) && !is_bar {
        return;
    }
    let (text, state) = match is_bar {
        true if actions::is_bar_resting() => (actions::RESTART_BAR, MF_GRAYED),
        true => (actions::RESTART_BAR, MF_ENABLED),
        false => (RESTART_EXPLORER, MF_ENABLED),
    };
    // SAFETY: thực đơn còn sống; chữ là chuỗi tĩnh.
    let _ = unsafe {
        ModifyMenuW(
            MENU.get(),
            ID_EXPLORER as u32,
            MF_BYCOMMAND | MF_STRING | state,
            ID_EXPLORER,
            text,
        )
    };
}

/// Mở thực đơn ngay dưới nút thứ `index`.
fn open_menu(controls: Controls, index: usize) {
    if index == 0 {
        update_restart_item();
    }
    let button = controls.menus[index];
    let mut area = RECT::default();
    // SAFETY: cửa sổ, nút và thực đơn còn sống; các biến là biến cục bộ.
    unsafe {
        let _ = GetWindowRect(button, &mut area);
        let menu = GetSubMenu(MENU.get(), index as i32);
        let flags = TPM_LEFTALIGN | TPM_TOPALIGN;
        let _ = TrackPopupMenu(
            menu,
            flags,
            area.left,
            area.bottom,
            None,
            controls.window,
            None,
        );
        // Bấm lại vào nút để đóng thực đơn: lần bấm đó không được mở nó lần nữa.
        let mut click = MSG::default();
        for kind in [WM_LBUTTONDOWN, WM_LBUTTONDBLCLK] {
            let _ = PeekMessageW(&mut click, Some(button), kind, kind, PM_REMOVE);
        }
    }
}

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: con trỏ trong `lparam` (nếu có) trỏ tới biến còn sống tới khi lệnh gửi xong.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
}

fn command(window: HWND, id: usize) {
    // SAFETY: cửa sổ và thực đơn của nó còn sống.
    unsafe {
        match id {
            ID_EXIT => {
                let _ = DestroyWindow(window);
            }
            ID_TOPMOST => {
                let is_topmost =
                    GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                let (place, check) = match is_topmost {
                    true => (HWND_NOTOPMOST, MF_UNCHECKED),
                    false => (HWND_TOPMOST, MF_CHECKED),
                };
                let _ = SetWindowPos(window, Some(place), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                CheckMenuItem(MENU.get(), id as u32, check.0);
                change_settings(|settings| settings.is_topmost = !is_topmost);
            }
            ID_CLOSE | ID_RUN | ID_ELEVATE | ID_EXPLORER | ID_MODE | ID_NETWORK | ID_GPU
            | ID_HOLD_FILE | ID_HOLD_FOLDER => {
                if let Some(controls) = processes::controls() {
                    match id {
                        ID_CLOSE => actions::press_button(controls),
                        ID_MODE => toggle_mode(controls),
                        ID_NETWORK | ID_GPU => toggle_column(controls, id),
                        ID_RUN => actions::run_command(controls),
                        ID_ELEVATE => actions::elevate(controls),
                        ID_HOLD_FILE | ID_HOLD_FOLDER => {
                            files::choose(controls, id == ID_HOLD_FOLDER);
                        }
                        _ => actions::restart_explorer(controls),
                    }
                }
            }
            ID_MENU..ID_MENU_END => {
                if let Some(controls) = processes::controls() {
                    open_menu(controls, id - ID_MENU);
                }
            }
            ID_STATUS => {
                if let Some(key) = processes::leaking() {
                    processes::reveal_process(key);
                }
            }
            ID_REPLACE..ID_REPLACE_END => {
                if let Some(controls) = processes::controls() {
                    replace::choose(controls, id - ID_REPLACE);
                }
            }
            ID_START..ID_START_END => {
                let start = VIEWS.get((id - ID_START).wrapping_sub(1)).copied();
                change_settings(|settings| settings.start = start);
                check_start(MENU.get());
                save_settings(window);
            }
            ID_REFRESH => processes::refresh(),
            ID_OPEN_ALL => processes::open_all(true),
            ID_CLOSE_ALL => processes::open_all(false),
            _ => {
                let index = id.wrapping_sub(ID_SPEED);
                if let Some((_, interval)) = SPEEDS.get(index) {
                    processes::set_interval(*interval);
                    check_speed(MENU.get(), index);
                }
            }
        }
    }
}

extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với `window` hợp lệ. Với từng thông điệp bên dưới,
    // `lparam` trỏ tới đúng cấu trúc nêu trong tài liệu và còn sống trong lúc xử lý.
    unsafe {
        match message {
            WM_TICK => {
                processes::on_tick();
                finish_timing(window);
                LRESULT(0)
            }
            WM_DETAILS => {
                processes::on_details();
                LRESULT(0)
            }
            WM_ACTION => {
                if let Some(controls) = processes::controls() {
                    actions::on_done(controls);
                }
                LRESULT(0)
            }
            WM_SHOW => {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
                let pid = u32::try_from(wparam.0).unwrap_or(0);
                if let Some(key) = Key::received(pid, lparam.0 as u64) {
                    processes::reveal_process(key);
                }
                LRESULT(0)
            }
            WM_DROPFILES => {
                if let Some(controls) = processes::controls() {
                    files::on_drop(controls, HDROP(wparam.0 as *mut _));
                }
                LRESULT(0)
            }
            WM_INITMENUPOPUP => {
                replace::update_menu(HMENU(wparam.0 as *mut _));
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_CONTEXTMENU => {
                match processes::controls() {
                    Some(controls) if lists(controls).any(|list| list.0 as usize == wparam.0) => {
                        // -1 là mở bằng bàn phím; ngược lại là toạ độ màn hình, có thể âm.
                        let place = (lparam.0 != -1).then_some(POINT {
                            x: i32::from(lparam.0 as i16),
                            y: i32::from((lparam.0 >> 16) as i16),
                        });
                        actions::context_menu(controls, place);
                        LRESULT(0)
                    }
                    _ => DefWindowProcW(window, message, wparam, lparam),
                }
            }
            WM_SIZE => {
                let is_minimized = wparam.0 == SIZE_MINIMIZED as usize;
                processes::set_hidden(is_minimized);
                if !is_minimized && let Some(controls) = processes::controls() {
                    layout(controls);
                }
                LRESULT(0)
            }
            WM_ACTIVATE => {
                processes::on_activate();
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_COMMAND => {
                let (id, code) = (wparam.0 & 0xFFFF, (wparam.0 >> 16) as u32);
                match (id, code) {
                    (ID_SEARCH, EN_CHANGE) => processes::search(HWND(lparam.0 as *mut _)),
                    // Viền ô tìm đổi màu theo tiêu điểm.
                    (ID_SEARCH, EN_SETFOCUS | EN_KILLFOCUS) => {
                        let mut area = RECT::default();
                        let _ = GetClientRect(window, &mut area);
                        let frame = search_frame(area, theme().dpi);
                        let _ = InvalidateRect(Some(window), Some(&frame), false);
                    }
                    (ID_NAV, LBN_SELCHANGE) => {
                        let index = send(HWND(lparam.0 as *mut _), LB_GETCURSEL, 0, 0);
                        if let Some(view) = VIEWS.get(index as usize) {
                            show_tab(*view);
                        }
                    }
                    // Bấm trong thực đơn: mã thông báo là 0.
                    (id, 0) => command(window, id),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_LIST => {
                processes::on_notify(lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_DETAILS => {
                process_details::on_notify(lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_STARTUP => {
                table::on_own_notify(&startup::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_USERS => {
                table::on_own_notify(&users::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_SERVICES => {
                table::on_own_notify(&services::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_CONNECTIONS => {
                table::on_own_notify(&connections::TABLE, lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).idFrom == ID_FILES => {
                files::on_notify(lparam)
            }
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMCUSTOMDRAW);
                let kind = match info.hdr.idFrom {
                    ID_CLOSE => Button::Primary,
                    ID_MODE => Button::Bordered,
                    ID_MENU..ID_MENU_END => Button::Flat,
                    _ => return LRESULT(0),
                };
                draw_button(info, kind, theme().colors.back)
            }
            WM_DRAWITEM if wparam.0 == ID_NAV => {
                nav::draw(&*(lparam.0 as *const DRAWITEMSTRUCT));
                LRESULT(1)
            }
            WM_PAINT => {
                draw_window(window);
                LRESULT(0)
            }
            WM_ERASEBKGND => {
                // Chỉ tô lúc vừa hiện khung mà bên trong chưa có gì. Sau đó `WM_PAINT` phủ kín.
                if processes::controls().is_none() {
                    let mut area = RECT::default();
                    let _ = GetClientRect(window, &mut area);
                    style::fill(HDC(wparam.0 as *mut _), area, theme().colors.back);
                }
                LRESULT(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let theme = theme();
                let colors = &theme.colors;
                let (ink, back) = match message {
                    WM_CTLCOLOREDIT => (colors.text, colors.card),
                    WM_CTLCOLORSTATIC if processes::leaking().is_some() => {
                        (colors.warn, colors.back)
                    }
                    _ => (colors.dim, colors.back),
                };
                style::answer(HDC(wparam.0 as *mut _), ink, back)
            }
            WM_LBUTTONDOWN => {
                // Bấm vào viền hay kính lúp cũng là bấm vào ô tìm.
                let mut area = RECT::default();
                let _ = GetClientRect(window, &mut area);
                let frame = search_frame(area, theme().dpi);
                let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
                let is_inside = (frame.left..frame.right).contains(&x.into())
                    && (frame.top..frame.bottom).contains(&y.into());
                if let Some(controls) = processes::controls()
                    && is_inside
                    && IsWindowVisible(controls.search).as_bool()
                {
                    let _ = SetFocus(Some(controls.search));
                }
                LRESULT(0)
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if style::refresh_colors() {
                    recolor(window);
                }
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let dpi = GetDpiForWindow(window) as i32;
                let (width, height) = match settings().extras.is_compact {
                    true => MIN_COMPACT,
                    false => (MIN_WIDTH, MIN_HEIGHT),
                };
                info.ptMinTrackSize.x = scale(width, dpi);
                info.ptMinTrackSize.y = scale(height, dpi);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let area = &*(lparam.0 as *const RECT);
                let dpi = (wparam.0 & 0xFFFF) as i32;
                // Giữ phông cũ tới khi mọi tab đã nhận phông mới.
                let _old = processes::apply_dpi(dpi);
                process_details::apply_dpi(dpi);
                table::apply_dpi(&startup::TABLE, dpi);
                table::apply_dpi(&users::TABLE, dpi);
                table::apply_dpi(&services::TABLE, dpi);
                performance::apply_dpi(dpi);
                table::apply_dpi(&connections::TABLE, dpi);
                table::apply_dpi(&files::TABLE, dpi);
                let _ = SetWindowPos(
                    window,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                LRESULT(0)
            }
            WM_DESTROY => {
                save_settings(window);
                processes::stop();
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

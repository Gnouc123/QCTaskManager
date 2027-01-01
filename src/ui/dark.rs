//! Thực đơn và thanh cuộn tối. Windows chỉ có cách không ghi trong tài liệu: ba hàm của `uxtheme.dll` gọi
//! theo số thứ tự, và tên bộ hình `DarkMode_Explorer`. Chủ dự án đã đồng ý dùng ngày 01/01/2027, chỉ để đổi
//! màu. Thiếu hàm nào thì phần đó vẫn sáng. Nền sáng không nạp và không gọi gì ở đây.

use std::cell::Cell;

use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HRESULT, PCSTR, PCWSTR, s, w};

/// `SetPreferredAppMode`, có từ Windows 10 bản 1903: 0 là mặc định, 2 là luôn tối.
const SET_APP_MODE: usize = 135;
/// `FlushMenuThemes`: bỏ hình thực đơn đã nhớ, để lần mở sau dùng màu mới.
const FLUSH_MENUS: usize = 136;

type SetAppMode = unsafe extern "system" fn(i32) -> i32;
type FlushMenus = unsafe extern "system" fn();
type SetWindowTheme = unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> HRESULT;

#[derive(Clone, Copy)]
struct Calls {
    app: Option<(SetAppMode, FlushMenus)>,
    window: Option<SetWindowTheme>,
}

thread_local! {
    /// Rỗng là chưa cần tới nền tối lần nào.
    static CALLS: Cell<Option<Calls>> = const { Cell::new(None) };
}

fn load() -> Calls {
    // SAFETY: chỉ tìm trong thư mục của Windows; thư viện được giữ tới khi app thoát. Hai hàm theo số
    // thứ tự có chữ ký này ở mọi bản Windows mà app hỗ trợ (từ 19041).
    unsafe {
        let flags = LOAD_LIBRARY_SEARCH_SYSTEM32;
        let library = LoadLibraryExW(w!("uxtheme.dll"), None, flags).unwrap_or(HMODULE::default());
        let find = |name: PCSTR| match library.is_invalid() {
            true => None,
            false => GetProcAddress(library, name),
        };
        let by_number = |number: usize| find(PCSTR(number as *const u8));
        Calls {
            app: by_number(SET_APP_MODE)
                .zip(by_number(FLUSH_MENUS))
                .map(|(set, flush)| {
                    (
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, SetAppMode>(
                            set,
                        ),
                        std::mem::transmute::<unsafe extern "system" fn() -> isize, FlushMenus>(
                            flush,
                        ),
                    )
                }),
            window: find(s!("SetWindowTheme")).map(|set| {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, SetWindowTheme>(set)
            }),
        }
    }
}

/// `None` khi đang sáng và chưa từng tối: không có gì phải đổi.
fn calls(is_dark: bool) -> Option<Calls> {
    if CALLS.get().is_none() && is_dark {
        CALLS.set(Some(load()));
    }
    CALLS.get()
}

/// Màu của mọi thực đơn mở từ lúc này.
pub fn set_menus(is_dark: bool) {
    if let Some((set, flush)) = calls(is_dark).and_then(|calls| calls.app) {
        // SAFETY: hai hàm do `load` tìm thấy; chỉ nhận một số.
        unsafe {
            set(if is_dark { 2 } else { 0 });
            flush();
        }
    }
}

/// Màu thanh cuộn của một cửa sổ con.
pub fn set_scroll_bars(window: HWND, is_dark: bool) {
    if let Some(set) = calls(is_dark).and_then(|calls| calls.window) {
        let name = match is_dark {
            true => w!("DarkMode_Explorer"),
            false => PCWSTR::null(),
        };
        // SAFETY: cửa sổ còn sống; tên là chuỗi tĩnh, rỗng là trả về hình mặc định.
        let _ = unsafe { set(window, name, PCWSTR::null()) };
    }
}

//! Cột trái: danh sách tám tab, tự vẽ. Dùng LISTBOX của Windows để phím mũi tên và trình đọc màn hình
//! dùng được.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED, WM_MOUSELEAVE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

use super::style::{fill, scale, theme};
use super::{parts, send, tab_name};
use crate::read::worker::{VIEWS, View};

/// Kích thước ở 96 DPI.
const WIDTH: i32 = 122;
const ITEM_HEIGHT: i32 = 30;

thread_local! {
    /// Mục đang ở dưới chuột.
    static HOT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Ký hiệu trong Segoe MDL2 Assets.
fn glyph(view: View) -> u16 {
    match view {
        View::Processes => 0xE8FD,
        View::Performance => 0xE9D9,
        View::Startup => 0xE7E8,
        View::Users => 0xE716,
        View::Details => 0xE8E4,
        View::Services => 0xE713,
        View::Connections => 0xE774,
        View::Files => 0xE72E,
    }
}

pub fn style() -> WINDOW_STYLE {
    // LBS_HASSTRINGS để trình đọc màn hình đọc được tên.
    WINDOW_STYLE((LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32)
}

/// Điền tên các tab vào danh sách vừa tạo.
pub fn start(nav: HWND) {
    for view in VIEWS {
        let name = HSTRING::from(tab_name(view));
        send(nav, LB_ADDSTRING, 0, name.as_ptr() as isize);
    }
    send(nav, LB_SETCURSEL, 0, 0);
    // SAFETY: control vừa tạo ở luồng này; hàm có đúng chữ ký.
    let _ = unsafe { SetWindowSubclass(nav, Some(nav_proc), 1, 0) };
}

pub fn apply_dpi(nav: HWND, dpi: i32) {
    send(nav, LB_SETITEMHEIGHT, 0, scale(ITEM_HEIGHT, dpi) as isize);
}

/// Rộng và cao khi đủ chỗ.
pub fn size(dpi: i32) -> (i32, i32) {
    (
        scale(WIDTH, dpi),
        scale(ITEM_HEIGHT, dpi) * VIEWS.len() as i32,
    )
}

/// # Safety
/// `info` phải đi kèm `WM_DRAWITEM` đang xử lý.
pub unsafe fn draw(info: &DRAWITEMSTRUCT) {
    let index = info.itemID as usize;
    let Some(view) = VIEWS.get(index) else {
        return;
    };
    let is = |flag: u32| info.itemState.0 & flag != 0;
    let state = parts::State {
        is_selected: is(ODS_SELECTED.0),
        is_hot: HOT.get() == Some(index),
        is_active: is(ODS_FOCUS.0),
        // Windows chỉ cho hiện khung tiêu điểm khi người dùng đang dùng bàn phím.
        has_ring: is(ODS_FOCUS.0) && !is(ODS_NOFOCUSRECT.0),
    };
    let (name, glyph, theme) = (tab_name(*view), glyph(*view), theme());
    // SAFETY: vùng vẽ do Windows đưa và còn dùng được trong lúc xử lý.
    unsafe { parts::nav_item(info.hDC, info.rcItem, name, glyph, state, theme.parts()) };
}

fn set_hot(nav: HWND, hot: Option<usize>) {
    let old = HOT.replace(hot);
    if old == hot {
        return;
    }
    for index in [old, hot].into_iter().flatten() {
        let mut area = RECT::default();
        if send(nav, LB_GETITEMRECT, index, &raw mut area as isize) != LB_ERR as isize {
            // SAFETY: control còn sống; `area` là biến cục bộ.
            let _ = unsafe { InvalidateRect(Some(nav), Some(&area), false) };
        }
    }
}

unsafe extern "system" fn nav_proc(
    nav: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với control còn sống.
    unsafe {
        match message {
            WM_ERASEBKGND => {
                let mut area = RECT::default();
                let _ = GetClientRect(nav, &mut area);
                // Các mục tự phủ kín chỗ của mình, chỉ tô phần dưới mục cuối.
                let mut last = RECT::default();
                let end = VIEWS.len() - 1;
                send(nav, LB_GETITEMRECT, end, &raw mut last as isize);
                area.top = last.bottom;
                fill(HDC(wparam.0 as *mut _), area, theme().colors.back);
                return LRESULT(1);
            }
            WM_MOUSEMOVE => {
                parts::watch_leave(nav);
                let found = send(nav, LB_ITEMFROMPOINT, 0, lparam.0);
                // Nửa cao khác 0 là chuột ở ngoài mọi mục.
                let hot = (found >> 16 & 0xFFFF == 0).then_some((found & 0xFFFF) as usize);
                set_hot(nav, hot);
            }
            WM_MOUSELEAVE => set_hot(nav, None),
            _ => {}
        }
        DefSubclassProc(nav, message, wparam, lparam)
    }
}

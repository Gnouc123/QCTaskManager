//! Các lệnh dùng chung cho danh sách ảo.

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;

use super::style::{gdi, paint, scale, theme};
use super::{parts, send};

/// Ở 96 DPI.
const ROW_HEIGHT: i32 = 26;

thread_local! {
    /// Danh sách và dòng đang ở dưới chuột. Chuột ra khỏi danh sách thì cửa sổ là rỗng.
    static HOT: Cell<(HWND, Option<usize>)> =
        const { Cell::new((HWND(std::ptr::null_mut()), None)) };
}

/// Vẽ một ô đầu cột.
pub type DrawHead = fn(&NMCUSTOMDRAW);

/// Gắn màu, dòng dưới chuột và đầu cột tự vẽ vào danh sách vừa tạo. `head_height` ở 96 DPI.
pub fn attach(list: HWND, head_height: i32, draw: DrawHead) {
    let extended = LVS_EX_FULLROWSELECT as isize;
    send(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        extended as usize,
        extended,
    );
    set_colors(list);
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as *mut _);
    // SAFETY: hai control vừa tạo ở luồng này; hai hàm có đúng chữ ký. Số gửi kèm chỉ được đọc lại
    // thành đúng kiểu đã gửi.
    unsafe {
        let _ = SetWindowSubclass(list, Some(list_proc), 1, draw as usize);
        let _ = SetWindowSubclass(header, Some(head_proc), 1, head_height as usize);
    }
}

pub fn set_colors(list: HWND) {
    let colors = theme().colors;
    for (message, color) in [
        (LVM_SETBKCOLOR, colors.card),
        (LVM_SETTEXTBKCOLOR, colors.card),
        (LVM_SETTEXTCOLOR, colors.text),
    ] {
        send(list, message, 0, gdi(color).0 as isize);
    }
}

/// Bộ ảnh rỗng để dòng cao đúng `ROW_HEIGHT`. Windows cộng thêm vài điểm, nên đặt thử rồi đo lại. Bên gọi
/// giữ bộ ảnh và huỷ khi danh sách không còn dùng.
pub fn set_row_height(list: HWND, dpi: i32) -> HIMAGELIST {
    let wanted = scale(ROW_HEIGHT, dpi);
    let set = |height| {
        // SAFETY: không truyền con trỏ.
        let images = unsafe { ImageList_Create(1, height, ILC_COLOR32, 1, 1) };
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, images.0);
        images
    };
    let images = set(wanted);
    // Danh sách trống thì không đo được, nên cho nó tạm một dòng.
    let is_empty = send(list, LVM_GETITEMCOUNT, 0, 0) == 0;
    let keep = (LVSICF_NOINVALIDATEALL | LVSICF_NOSCROLL) as isize;
    if is_empty {
        send(list, LVM_SETITEMCOUNT, 1, keep);
    }
    let extra = row_area(list, 0).map_or(0, |area| area.bottom - area.top - wanted);
    if is_empty {
        send(list, LVM_SETITEMCOUNT, 0, keep);
    }
    if !(1..wanted / 2).contains(&extra) {
        return images;
    }
    let fixed = set(wanted - extra);
    // SAFETY: danh sách đã nhận bộ ảnh khác.
    let _ = unsafe { ImageList_Destroy(Some(images)) };
    fixed
}

pub fn is_hot(list: HWND, row: usize) -> bool {
    HOT.get() == (list, Some(row))
}

/// Tính lại dòng dưới chuột, vì danh sách vừa cuộn hoặc đổi số dòng.
pub fn track(list: HWND) {
    if HOT.get().0 != list {
        return;
    }
    let mut place = POINT::default();
    // SAFETY: `place` là biến cục bộ.
    unsafe {
        if GetCursorPos(&mut place).is_ok() {
            let _ = ScreenToClient(list, &mut place);
        }
    }
    set_hot(list, place);
}

fn set_hot(list: HWND, place: POINT) {
    change_hot(list, row_at(list, place));
}

/// Tính từ vị trí dòng trên cùng. Không dùng `LVM_HITTEST`: lần hỏi đầu tiên có lúc mất 300 đến 500 ms.
fn row_at(list: HWND, place: POINT) -> Option<usize> {
    let top = usize::try_from(send(list, LVM_GETTOPINDEX, 0, 0)).ok()?;
    let first = row_area(list, top)?;
    let is_inside = (first.left..first.right).contains(&place.x) && place.y >= first.top;
    let height = first.bottom - first.top;
    if !is_inside || height <= 0 {
        return None;
    }
    let row = top + usize::try_from((place.y - first.top) / height).ok()?;
    let count = usize::try_from(send(list, LVM_GETITEMCOUNT, 0, 0)).ok()?;
    (row < count).then_some(row)
}

fn change_hot(list: HWND, row: Option<usize>) {
    let (old_list, old) = HOT.replace((list, row));
    if (old_list, old) == (list, row) {
        return;
    }
    let old = old.filter(|_| old_list == list);
    for row in [old, row].into_iter().flatten() {
        if let Some(area) = row_area(list, row) {
            invalidate(list, area);
        }
    }
}

/// Đứng trước danh sách: theo dõi chuột, và vẽ đầu cột vì đầu cột báo cho danh sách chứ không báo cho
/// cửa sổ chính.
unsafe extern "system" fn list_proc(
    list: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với danh sách còn sống; `lparam` của từng thông điệp trỏ tới đúng cấu
    // trúc trong tài liệu; `data` là con trỏ hàm do `attach` gửi.
    unsafe {
        match message {
            WM_NOTIFY if (*(lparam.0 as *const NMHDR)).code == NM_CUSTOMDRAW => {
                let info = &*(lparam.0 as *const NMCUSTOMDRAW);
                let draw = std::mem::transmute::<usize, DrawHead>(data);
                return LRESULT(custom_head(info, draw) as isize);
            }
            WM_MOUSEMOVE => {
                parts::watch_leave(list);
                let place = POINT {
                    x: i32::from(lparam.0 as i16),
                    y: i32::from((lparam.0 >> 16) as i16),
                };
                set_hot(list, place);
            }
            WM_MOUSELEAVE => {
                change_hot(list, None);
                HOT.set((HWND::default(), None));
            }
            _ => {}
        }
        let result = DefSubclassProc(list, message, wparam, lparam);
        if matches!(
            message,
            WM_MOUSEWHEEL | WM_VSCROLL | WM_KEYDOWN | LVM_ENSUREVISIBLE
        ) {
            track(list);
        }
        result
    }
}

unsafe fn custom_head(info: &NMCUSTOMDRAW, draw: DrawHead) -> u32 {
    match info.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT,
        CDDS_ITEMPREPAINT => {
            draw(info);
            CDRF_SKIPDEFAULT
        }
        CDDS_POSTPAINT => {
            // Phần trống bên phải cột cuối.
            let header = info.hdr.hwndFrom;
            let mut area = RECT::default();
            let mut last = RECT::default();
            let theme = theme();
            // SAFETY: đầu cột đang gửi thông báo nên còn sống; các khung là biến cục bộ.
            unsafe {
                let _ = GetClientRect(header, &mut area);
                let count = send(header, HDM_GETITEMCOUNT, 0, 0).max(1) as usize;
                send(header, HDM_GETITEMRECT, count - 1, &raw mut last as isize);
                area.left = last.right;
                paint(info.hdc, area, theme.colors.card, |canvas| {
                    parts::head_line(canvas, area, &theme.colors, theme.dpi);
                });
            }
            CDRF_DODEFAULT
        }
        _ => CDRF_DODEFAULT,
    }
}

/// Đứng trước đầu cột: đặt chiều cao, và không tô nền trước khi vẽ để không nháy.
unsafe extern "system" fn head_proc(
    header: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    height: usize,
) -> LRESULT {
    if message == WM_ERASEBKGND {
        return LRESULT(1);
    }
    // SAFETY: Windows gọi hàm này với đầu cột còn sống; `HDM_LAYOUT` luôn kèm HDLAYOUT.
    unsafe {
        let result = DefSubclassProc(header, message, wparam, lparam);
        // Chế độ Ít chi tiết hơn giấu đầu cột: khi đó Windows trả về chiều cao 0.
        let is_hidden = GetWindowLongPtrW(header, GWL_STYLE) as u32 & HDS_HIDDEN != 0;
        if message == HDM_LAYOUT && !is_hidden {
            parts::set_head_height(lparam, scale(height as i32, theme().dpi));
        }
        result
    }
}

pub fn style() -> WINDOW_STYLE {
    let list = LVS_REPORT | LVS_OWNERDATA | LVS_SINGLESEL | LVS_SHOWSELALWAYS;
    // Bộ ảnh do app giữ, danh sách không được tự huỷ.
    WINDOW_STYLE(list | LVS_SHAREIMAGELISTS)
}

pub fn selected(list: HWND) -> Option<usize> {
    let from = usize::MAX; // -1: tìm từ đầu.
    usize::try_from(send(list, LVM_GETNEXTITEM, from, LVNI_SELECTED as isize)).ok()
}

/// Bỏ chọn hết rồi chọn `row`.
pub fn select(list: HWND, row: Option<usize>) {
    let mask = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);
    let mut item = LVITEMW {
        stateMask: mask,
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, usize::MAX, &raw const item as isize);
    if let Some(row) = row {
        item.state = mask;
        send(list, LVM_SETITEMSTATE, row, &raw const item as isize);
    }
}

pub fn row_area(list: HWND, row: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    (send(list, LVM_GETITEMRECT, row, &raw mut area as isize) != 0).then_some(area)
}

pub fn invalidate(list: HWND, area: RECT) {
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { InvalidateRect(Some(list), Some(&area), false) };
}

/// Xoá chỗ của các dòng cuối vừa mất; `count` là số dòng còn lại.
pub fn erase_below(list: HWND, count: usize) {
    let mut area = RECT::default();
    // SAFETY: danh sách còn sống; `area` là biến cục bộ.
    let _ = unsafe { GetClientRect(list, &mut area) };
    if let Some(last) = count.checked_sub(1).and_then(|row| row_area(list, row)) {
        area.top = last.bottom;
    }
    // SAFETY: danh sách còn sống; cần xoá nền vì không còn dòng nào vẽ lên đó.
    let _ = unsafe { InvalidateRect(Some(list), Some(&area), true) };
}

/// Trả chữ của một ô cho Windows, gồm cả trình đọc màn hình và các công cụ hỗ trợ.
///
/// # Safety
/// `item` phải là cấu trúc danh sách gửi kèm `LVN_GETDISPINFOW`.
pub unsafe fn write_text(item: &mut LVITEMW, text: &str) {
    if !item.mask.contains(LVIF_TEXT) || item.cchTextMax <= 0 {
        return;
    }
    let room = item.cchTextMax as usize - 1;
    let units: Vec<u16> = text.encode_utf16().take(room).chain([0]).collect();
    // SAFETY: vùng nhớ có `cchTextMax` ký tự và `units` không dài hơn thế.
    unsafe {
        item.pszText
            .0
            .copy_from_nonoverlapping(units.as_ptr(), units.len());
    }
}

/// Cửa sổ chứa `control` đang thu nhỏ hoặc bị che kín, hoặc `control` thuộc tab không mở.
pub fn is_out_of_sight(control: HWND) -> bool {
    // SAFETY: các hàm chỉ hỏi thông tin.
    unsafe {
        let window = GetAncestor(control, GA_ROOT);
        IsIconic(window).as_bool() || !IsWindowVisible(control).as_bool() || is_covered(window)
    }
}

/// Cửa sổ đang dùng che kín cửa sổ này. Che bằng nhiều cửa sổ ghép lại thì không nhận ra; khi đó app
/// chỉ vẽ thừa chứ không sai.
fn is_covered(window: HWND) -> bool {
    let bounds = |window: HWND| {
        let mut area = RECT::default();
        // SAFETY: `area` là biến cục bộ và được truyền kèm đúng kích thước.
        unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut area).cast(),
                size_of::<RECT>() as u32,
            )
        }
        .ok()
        .map(|()| area)
    };
    // SAFETY: các hàm chỉ hỏi thông tin.
    let front = unsafe {
        let front = GetForegroundWindow();
        let style = |window| GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        // Cửa sổ có thể trong suốt thì không coi là che.
        if front.is_invalid()
            || front == window
            || style(window) & WS_EX_TOPMOST.0 != 0
            || style(front) & (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 != 0
            || !IsWindowVisible(front).as_bool()
            || IsIconic(front).as_bool()
        {
            return false;
        }
        front
    };
    match (bounds(window), bounds(front)) {
        (Some(own), Some(front)) => {
            front.left <= own.left
                && front.top <= own.top
                && front.right >= own.right
                && front.bottom >= own.bottom
        }
        _ => false,
    }
}

//! Vẽ một dòng của danh sách bằng GDI.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, DC_BRUSH, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DrawFocusRect, DrawTextW, ETO_CLIPPED, ETO_OPAQUE, ExtTextOutW, FillRect,
    GetStockObject, GetSysColor, GetTextMetricsW, HBRUSH, HDC, RectVisible, SetBkColor, SetBkMode,
    SetDCBrushColor, SetTextAlign, SetTextColor, TA_RIGHT, TEXT_ALIGN_OPTIONS, TEXTMETRICW,
    TRANSPARENT,
};
use windows::core::PCWSTR;

use super::parts::Arrow;
use super::style::scale;

/// Số cột nhiều nhất. Cột không hiện thì rộng 0.
pub const COLUMNS: usize = 6;

pub const fn rgb(red: u32, green: u32, blue: u32) -> COLORREF {
    COLORREF(red | green << 8 | blue << 16)
}

pub const SELECTED: COLORREF = rgb(0xCC, 0xE8, 0xFF);
/// Chữ trên nền màu của app. Nền của Windows thì dùng màu chữ của Windows.
pub const DARK: COLORREF = rgb(0, 0, 0);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    None,
    Selected,
    /// Đang chọn và danh sách đang nhận phím.
    Focused,
}

/// Mọi thứ cần để vẽ một dòng. Hai dòng bằng nhau thì trên màn hình cũng giống nhau.
#[derive(Clone, PartialEq, Eq)]
pub struct Cells {
    pub texts: [String; COLUMNS],
    /// Mức tô màu của các cột số. `None` là dòng tiêu đề nhóm.
    pub levels: Option<[usize; COLUMNS - 1]>,
    pub arrow: Arrow,
    pub is_member: bool,
    /// Vị trí icon trong bộ icon.
    pub icon: Option<i32>,
}

/// Vùng bấm được của mũi tên, tính từ mép trái của dòng, và cỡ icon.
pub struct Layout {
    pub arrow_right: i32,
    pub icon_size: i32,
}

impl Layout {
    pub fn new(dpi: i32) -> Self {
        Self {
            arrow_right: scale(22, dpi),
            icon_size: scale(16, dpi),
        }
    }
}

/// Một dòng chỉ có chữ. `cells` gồm khung, chữ và có phải cột số không.
///
/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
pub unsafe fn plain_row(
    dc: HDC,
    row: RECT,
    cells: impl Iterator<Item = (RECT, String, bool)>,
    padding: i32,
    mark: Mark,
) {
    // SAFETY: `dc` còn dùng được theo điều kiện của hàm.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        let (back, ink) = match mark {
            Mark::None => (
                COLORREF(GetSysColor(COLOR_WINDOW)),
                COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
            ),
            _ => (SELECTED, DARK),
        };
        SetTextColor(dc, ink);
        let mut right = row.left;
        for (cell, text, is_number) in cells {
            right = cell.right;
            if !RectVisible(dc, &cell).as_bool() {
                continue;
            }
            if is_number {
                number(dc, &text, cell, padding, back);
                continue;
            }
            fill(dc, cell, back);
            let inside = RECT {
                left: cell.left + padding,
                right: cell.right - padding,
                ..cell
            };
            name(dc, &text, inside);
        }
        if right < row.right {
            fill(dc, RECT { left: right, ..row }, back);
        }
        if mark == Mark::Focused {
            let _ = DrawFocusRect(dc, &row);
        }
    }
}

pub unsafe fn fill(dc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: `dc` còn dùng được; DC_BRUSH là cọ có sẵn của Windows.
    unsafe {
        SetDCBrushColor(dc, color);
        FillRect(dc, &area, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

/// Số canh phải. Nền và chữ được vẽ trong một lệnh nên không nháy.
unsafe fn number(dc: HDC, text: &str, area: RECT, padding: i32, back: COLORREF) {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: `dc` còn dùng được; chữ, khung và số đo là biến cục bộ. Chuỗi có đúng độ dài đã báo.
    unsafe {
        let _ = GetTextMetricsW(dc, &mut metrics);
        let top = (area.top + area.bottom - metrics.tmHeight) / 2;
        SetBkColor(dc, back);
        let old = SetTextAlign(dc, TA_RIGHT);
        let _ = ExtTextOutW(
            dc,
            area.right - padding,
            top,
            ETO_OPAQUE | ETO_CLIPPED,
            Some(&area),
            PCWSTR(text.as_ptr()),
            text.len() as u32,
            None,
        );
        SetTextAlign(dc, TEXT_ALIGN_OPTIONS(old));
    }
}

unsafe fn name(dc: HDC, text: &str, mut area: RECT) {
    if text.is_empty() || area.left >= area.right {
        return;
    }
    let mut text: Vec<u16> = text.encode_utf16().collect();
    let format = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | DT_LEFT;
    // SAFETY: `dc` còn dùng được; chữ và khung là biến cục bộ.
    unsafe { DrawTextW(dc, &mut text, &mut area, format) };
}

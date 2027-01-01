//! Ô tìm: ô chữ của Windows nằm trong một khung bo góc do cửa sổ chính vẽ.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DT_LEFT, GetDC, ReleaseDC};
use windows::Win32::UI::Controls::{EM_GETRECT, EM_SETCUEBANNER};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use super::send;
use super::style::{Canvas, Colors, Fonts, paint, scale, theme};

/// Kích thước ở 96 DPI.
const PADDING: i32 = 10;
const GLYPH: i32 = 14;
const GLYPH_GAP: i32 = 7;
const TEXT_HEIGHT: i32 = 18;
const HINT: &str = "Tìm app (Ctrl+F)";

pub fn start(edit: HWND) {
    // Chữ gợi ý của Windows để trình đọc màn hình đọc; `edit_proc` vẽ lại nó bằng màu của bảng màu.
    send(edit, EM_SETCUEBANNER, 1, w!("Tìm app (Ctrl+F)").0 as isize);
    // SAFETY: control vừa tạo ở luồng này; hàm có đúng chữ ký.
    let _ = unsafe { SetWindowSubclass(edit, Some(edit_proc), 1, 0) };
}

/// Chỗ của ô chữ trong khung.
pub fn text_area(frame: RECT, dpi: i32) -> RECT {
    let height = scale(TEXT_HEIGHT, dpi);
    let top = (frame.top + frame.bottom - height) / 2;
    RECT {
        left: frame.left + scale(PADDING + GLYPH + GLYPH_GAP, dpi),
        top,
        right: frame.right - scale(PADDING, dpi),
        bottom: top + height,
    }
}

pub fn draw(canvas: &Canvas, frame: RECT, (colors, fonts, dpi): (&Colors, &Fonts, i32)) {
    // SAFETY: hàm chỉ hỏi thông tin.
    let focus = unsafe { GetFocus() };
    let has_focus = super::controls().is_some_and(|controls| controls.search == focus);
    let rim = if has_focus {
        colors.accent
    } else {
        colors.line
    };
    canvas.bordered(frame, scale(6, dpi), rim, colors.card, scale(1, dpi));
    let place = RECT {
        left: frame.left + scale(PADDING, dpi),
        right: frame.left + scale(PADDING + GLYPH, dpi),
        ..frame
    };
    canvas.glyph(0xE721, place, fonts.symbol_medium, colors.dim);
}

unsafe extern "system" fn edit_proc(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: Windows gọi hàm này với ô chữ còn sống; vùng vẽ được trả lại ngay.
    unsafe {
        let result = DefSubclassProc(edit, message, wparam, lparam);
        // Màu chữ gợi ý của Windows cố định, khó đọc trên nền tối.
        if message == WM_PAINT && GetWindowTextLengthW(edit) == 0 {
            let mut area = RECT::default();
            send(edit, EM_GETRECT, 0, &raw mut area as isize);
            let theme = theme();
            let (ink, font) = (theme.colors.dim, theme.fonts.normal);
            let dc = GetDC(Some(edit));
            let _ = HideCaret(Some(edit));
            paint(dc, area, theme.colors.card, |canvas| {
                canvas.text(HINT, area, font, ink, DT_LEFT);
            });
            let _ = ShowCaret(Some(edit));
            ReleaseDC(Some(edit), dc);
        }
        result
    }
}

//! Các phần của giao diện, vẽ bằng `style`. Kích thước ghi ở 96 DPI.

use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, HDC, RectVisible,
};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};

use super::style::{Canvas, Colors, Fonts, paint, scale};

/// Dòng, mục cột trái đang ở trạng thái nào.
#[derive(Clone, Copy, Default)]
pub struct State {
    pub is_selected: bool,
    pub is_hot: bool,
    /// Control chứa dòng đang nhận phím.
    pub is_active: bool,
    /// Khung tiêu điểm nằm ở đúng dòng này.
    pub has_ring: bool,
}

impl State {
    fn back(self, colors: &Colors, under: u32) -> u32 {
        match (self.is_selected, self.is_hot, self.is_active) {
            (true, true, _) => colors.selected_hover,
            (true, false, true) => colors.selected,
            (true, false, false) => colors.selected_idle,
            (false, true, _) => colors.hover,
            (false, false, _) => under,
        }
    }
}

/// Nền bo góc của một dòng, kèm khung tiêu điểm.
fn row_back(canvas: &Canvas, area: RECT, state: State, colors: &Colors, under: u32, dpi: i32) {
    let back = state.back(colors, under);
    let radius = scale(6, dpi);
    if state.has_ring && state.is_active {
        canvas.bordered(area, radius, colors.accent, back, scale(1, dpi));
    } else if back != under {
        canvas.round(area, radius, back);
    }
}

/// Đặt chiều cao đầu cột. Gọi sau khi control đã tự xử lý `HDM_LAYOUT`.
///
/// # Safety
/// `lparam` phải là của thông điệp `HDM_LAYOUT`.
pub unsafe fn set_head_height(lparam: LPARAM, height: i32) {
    // SAFETY: HDM_LAYOUT luôn đi với HDLAYOUT có hai con trỏ còn dùng được.
    unsafe {
        let layout = &*(lparam.0 as *const HDLAYOUT);
        (*layout.pwpos).cy = height;
        (*layout.prc).top = height;
    }
}

/// Nhờ Windows báo `WM_MOUSELEAVE`. Gọi trong mỗi `WM_MOUSEMOVE`.
pub fn watch_leave(window: HWND) {
    let mut event = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `event` là biến cục bộ, cỡ đã điền.
    let _ = unsafe { TrackMouseEvent(&mut event) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Flat,
    Bordered,
    Primary,
}

/// Vẽ nút trong `NM_CUSTOMDRAW`, bước `CDDS_PREPAINT`. `under` là nền phía sau nút.
///
/// # Safety
/// `info` phải là của nút đang vẽ.
pub unsafe fn button(
    info: &NMCUSTOMDRAW,
    text: &str,
    kind: Button,
    under: u32,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let is = |state: NMCUSTOMDRAW_DRAW_STATE_FLAGS| info.uItemState.0 & state.0 != 0;
    let (is_off, is_down) = (is(CDIS_DISABLED), is(CDIS_SELECTED));
    let has_focus = is(CDIS_FOCUS) && !is_off;
    let has_line = is_alt_shown(info);
    let pick = |normal, hover, pressed| match () {
        () if is_off => normal,
        () if is_down => pressed,
        () if is(CDIS_HOT) => hover,
        () => normal,
    };
    let area = info.rc;
    let (radius, one) = (scale(6, dpi), scale(1, dpi));
    // SAFETY: DC do thông báo đưa, còn dùng được trong lúc xử lý.
    unsafe {
        paint(info.hdc, area, under, |canvas| {
            let ink = match kind {
                Button::Primary => {
                    let back = match is_off {
                        true => colors.line,
                        false => pick(colors.accent, colors.accent_hover, colors.accent_pressed),
                    };
                    if is_off && colors.on_selected.is_some() {
                        // Tương phản cao: chữ bị khóa chỉ đọc được trên nền cửa sổ.
                        canvas.bordered(area, radius, colors.disabled, colors.card, one);
                    } else {
                        canvas.round(area, radius, back);
                    }
                    if has_focus {
                        let ring = inset(area, one);
                        canvas.bordered(ring, radius - one, colors.on_accent, back, one);
                    }
                    colors.on_accent
                }
                Button::Bordered => {
                    let back = pick(colors.card, colors.hover, colors.pressed);
                    let rim = match () {
                        () if is_off => colors.line,
                        () if has_focus => colors.accent,
                        () => colors.rim,
                    };
                    canvas.bordered(area, radius, rim, back, one);
                    colors.text
                }
                Button::Flat => {
                    let back = pick(under, colors.hover, colors.pressed);
                    if has_focus {
                        canvas.bordered(area, radius, colors.accent, back, one);
                    } else if back != under {
                        canvas.round(area, radius, back);
                    }
                    colors.text
                }
            };
            let ink = if is_off { colors.disabled } else { ink };
            let font = match kind {
                Button::Primary => fonts.strong,
                _ => fonts.normal,
            };
            canvas.label(text, area, font, ink, has_line);
        });
    }
}

/// Người dùng đã bấm Alt hoặc bật "gạch chân phím tắt" trong Windows.
fn is_alt_shown(info: &NMCUSTOMDRAW) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, UISF_HIDEACCEL, WM_QUERYUISTATE};
    // SAFETY: nút đang gửi thông báo nên còn sống.
    let state = unsafe { SendMessageW(info.hdr.hwndFrom, WM_QUERYUISTATE, None, None) };
    state.0 as u32 & UISF_HIDEACCEL == 0
}

fn inset(area: RECT, by: i32) -> RECT {
    RECT {
        left: area.left + by,
        top: area.top + by,
        right: area.right - by,
        bottom: area.bottom - by,
    }
}

/// Một ô chữ trong dòng của bảng thường.
pub struct Cell<'a> {
    pub text: &'a str,
    pub width: i32,
    pub is_number: bool,
}

/// Dòng của bảng thường. Chỉ vẽ ô nằm trong vùng phải vẽ lại; nền bo góc của cả dòng vẫn liền.
///
/// # Safety
/// `dc` phải còn dùng được.
pub unsafe fn plain_row(
    dc: HDC,
    area: RECT,
    cells: &[Cell],
    state: State,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let px = |value| scale(value, dpi);
    let draw = |place: RECT, text: Option<&Cell>| {
        // SAFETY: theo điều kiện của hàm.
        unsafe {
            if !RectVisible(dc, &place).as_bool() {
                return;
            }
            paint(dc, place, colors.card, |canvas| {
                row_back(canvas, area, state, colors, colors.card, dpi);
                let Some(cell) = text else { return };
                let words = RECT {
                    left: place.left + px(10),
                    right: place.right - px(10),
                    ..place
                };
                let ink = colors.ink(colors.text, state.is_selected);
                canvas.text(cell.text, words, fonts.normal, ink, side(cell.is_number));
            });
        }
    };
    let mut left = area.left;
    for cell in cells {
        let right = left + cell.width;
        draw(
            RECT {
                left,
                right,
                ..area
            },
            Some(cell),
        );
        left = right;
    }
    // Phần trống bên phải cột cuối.
    draw(RECT { left, ..area }, None);
}

fn side(is_number: bool) -> DRAW_TEXT_FORMAT {
    DT_END_ELLIPSIS | if is_number { DT_RIGHT } else { DT_LEFT }
}

/// Ô đầu cột một hàng chữ, cao 33: chữ, rồi vạch, rồi 3 điểm trống.
///
/// # Safety
/// `info` phải là của đầu cột đang vẽ, bước `CDDS_ITEMPREPAINT`.
pub unsafe fn head(
    info: &NMCUSTOMDRAW,
    text: &str,
    is_number: bool,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let area = info.rc;
    let px = |value| scale(value, dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(info.hdc, area, colors.card, |canvas| {
            head_line(canvas, area, colors, dpi);
            let is_hot = info.uItemState.0 & (CDIS_HOT.0 | CDIS_SELECTED.0) != 0;
            let words = RECT {
                left: area.left + px(10),
                right: area.right - px(10),
                bottom: area.bottom - px(4),
                ..area
            };
            let ink = if is_hot { colors.text } else { colors.dim };
            column_name(canvas, text, words, ink, is_number, (fonts, dpi));
        });
    }
}

/// Tên cột. Mũi tên sắp xếp ở cuối chữ được vẽ bằng ký hiệu: phông chữ thường không có sẵn mũi tên, và
/// lần đầu Windows đi tìm phông khác thay thế mất tới 200 ms.
fn column_name(
    canvas: &Canvas,
    text: &str,
    area: RECT,
    ink: u32,
    is_number: bool,
    (fonts, dpi): (&Fonts, i32),
) {
    let whole = || canvas.text(text, area, fonts.small, ink, side(is_number));
    let (name, code) = match (text.strip_suffix(" ↑"), text.strip_suffix(" ↓")) {
        (Some(name), _) => (name, 0xE74A),
        (_, Some(name)) => (name, 0xE74B),
        _ => return whole(),
    };
    let (wide, gap) = (scale(10, dpi), scale(4, dpi));
    let room = (area.right - area.left - wide - gap).max(0);
    let width = canvas.width(name, fonts.small).min(room);
    let left = match is_number {
        true => area.right - wide - gap - width,
        false => area.left,
    };
    let arrow = RECT {
        left: left + width + gap,
        right: left + width + gap + wide,
        ..area
    };
    if !canvas.glyph(code, arrow, fonts.symbol_small, ink) {
        return whole();
    }
    let words = RECT {
        left,
        right: left + width,
        ..area
    };
    canvas.text(name, words, fonts.small, ink, side(false));
}

/// Vạch dưới đầu cột. Phần trống bên phải cột cuối cũng phải gọi hàm này.
pub fn head_line(canvas: &Canvas, area: RECT, colors: &Colors, dpi: i32) {
    let top = area.bottom - scale(4, dpi);
    let line = RECT {
        top,
        bottom: top + scale(1, dpi),
        ..area
    };
    canvas.fill(line, colors.line);
}

/// Ô đầu cột hai hàng, cao 45: tên cột ở trên, số của cả máy ở dưới.
///
/// # Safety
/// `info` phải là của đầu cột đang vẽ, bước `CDDS_ITEMPREPAINT`.
pub unsafe fn head_with_figure(
    info: &NMCUSTOMDRAW,
    text: &str,
    figure: &str,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let area = info.rc;
    let px = |value| scale(value, dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(info.hdc, area, colors.card, |canvas| {
            head_line(canvas, area, colors, dpi);
            let is_hot = info.uItemState.0 & (CDIS_HOT.0 | CDIS_SELECTED.0) != 0;
            let part = |top, bottom| RECT {
                left: area.left + px(9),
                right: area.right - px(9),
                top: area.top + px(top),
                bottom: area.top + px(bottom),
            };
            let ink = if is_hot { colors.text } else { colors.dim };
            column_name(canvas, text, part(4, 19), ink, true, (fonts, dpi));
            // "Không đọc được" dài hơn một con số nhiều, nên dùng chữ nhỏ.
            let font = match figure.ends_with('%') {
                true => fonts.figure,
                false => fonts.small,
            };
            canvas.text(figure, part(18, 38), font, colors.text, side(true));
        });
    }
}

/// Một mục của cột trái, vẽ trong `WM_DRAWITEM`.
///
/// # Safety
/// `dc` phải còn dùng được.
pub unsafe fn nav_item(
    dc: HDC,
    area: RECT,
    text: &str,
    glyph: u16,
    state: State,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let px = |value| scale(value, dpi);
    // SAFETY: theo điều kiện của hàm.
    unsafe {
        paint(dc, area, colors.back, |canvas| {
            // Mục đang mở luôn đậm màu, kể cả khi phím đang ở danh sách.
            let back = State {
                is_active: true,
                has_ring: state.has_ring && state.is_active,
                ..state
            };
            row_back(canvas, area, back, colors, colors.back, dpi);
            let place = RECT {
                left: area.left + px(8),
                right: area.left + px(24),
                ..area
            };
            let ink = colors.ink(colors.accent, state.is_selected);
            canvas.glyph(glyph, place, fonts.symbol, ink);
            let words = RECT {
                left: area.left + px(33),
                right: area.right - px(4),
                ..area
            };
            let font = match state.is_selected {
                true => fonts.strong,
                false => fonts.normal,
            };
            let ink = colors.ink(colors.text, state.is_selected);
            canvas.text(text, words, font, ink, side(false));
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Arrow {
    None,
    Closed,
    Open,
}

/// Dòng của tab Tiến trình.
pub struct Process<'a> {
    pub texts: &'a [String],
    pub widths: &'a [i32],
    /// Mức 0 đến 4 của từng cột số. `None` là dòng tiêu đề nhóm.
    pub levels: Option<&'a [usize]>,
    pub arrow: Arrow,
    pub is_member: bool,
}

/// Chỉ vẽ ô nằm trong vùng phải vẽ lại, từng ô một; nền bo góc của cả dòng vẫn liền.
///
/// # Safety
/// `dc` phải còn dùng được.
pub unsafe fn process_row(
    dc: HDC,
    area: RECT,
    row: &Process,
    icon: impl Fn(HDC, i32, i32),
    state: State,
    (colors, fonts, dpi): (&Colors, &Fonts, i32),
) {
    let px = |value| scale(value, dpi);
    let mut left = area.left;
    for (column, (text, width)) in row.texts.iter().zip(row.widths).enumerate() {
        let cell = RECT {
            left,
            right: left + width,
            ..area
        };
        left = cell.right;
        // SAFETY: theo điều kiện của hàm.
        if !unsafe { RectVisible(dc, &cell) }.as_bool() {
            continue;
        }
        let draw = |canvas: &Canvas| {
            row_back(canvas, area, state, colors, colors.card, dpi);
            let ink = colors.ink(colors.text, state.is_selected);
            let Some(levels) = row.levels else {
                if column == 0 {
                    let words = RECT {
                        left: cell.left + px(10),
                        top: cell.top + px(7),
                        bottom: cell.bottom - px(2),
                        ..cell
                    };
                    let ink = colors.ink(colors.accent, state.is_selected);
                    canvas.text(text, words, fonts.small_strong, ink, side(false));
                }
                return;
            };
            if column > 0 {
                let level = levels[column - 1].min(4);
                if level > 0 && colors.on_selected.is_none() {
                    let pill = RECT {
                        left: cell.left + px(3),
                        top: cell.top + px(2),
                        right: cell.right - px(3),
                        bottom: cell.top + px(24),
                    };
                    canvas.round(pill, px(5), colors.heat[level]);
                }
                let words = RECT {
                    left: cell.left + px(9),
                    right: cell.right - px(9),
                    ..cell
                };
                canvas.text(text, words, fonts.normal, ink, side(true));
                return;
            }
            let part = |from: i32, to: i32| RECT {
                left: cell.left + px(from),
                right: cell.left + px(to),
                ..cell
            };
            let code = match row.arrow {
                Arrow::None => None,
                Arrow::Closed => Some(0xE76C),
                Arrow::Open => Some(0xE70D),
            };
            if let Some(code) = code {
                let ink = colors.ink(colors.dim, state.is_selected);
                if !canvas.glyph(code, part(8, 20), fonts.symbol_small, ink) {
                    // Thiếu phông ký hiệu thì vẫn phải thấy nhóm nào mở ra được.
                    let text = if code == 0xE70D { "v" } else { ">" };
                    canvas.text(text, part(8, 20), fonts.small, ink, DT_CENTER);
                }
            }
            let indent = if row.is_member { 16 } else { 0 };
            let inside = canvas.inside(cell);
            let top = (inside.top + inside.bottom - px(16)) / 2;
            icon(canvas.dc(), inside.left + px(23 + indent), top);
            let words = RECT {
                left: cell.left + px(45 + indent),
                right: cell.right - px(6),
                ..cell
            };
            canvas.text(text, words, fonts.normal, ink, side(false));
        };
        // SAFETY: theo điều kiện của hàm.
        unsafe { paint(dc, cell, colors.card, draw) };
    }
}

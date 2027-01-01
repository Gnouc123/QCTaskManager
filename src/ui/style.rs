//! Màu, chữ và cách vẽ chung của giao diện. Kích thước ghi ở 96 DPI.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, LRESULT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCWSTR, w};

use crate::model::tweak::Value;
use crate::win::registry::{Hive, lookup};

/// Bảng màu, viết `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    /// Nền cửa sổ, cột trái, dòng trạng thái.
    pub back: u32,
    /// Nền khung nội dung, thanh nút, tab đang mở.
    pub card: u32,
    pub text: u32,
    pub dim: u32,
    pub disabled: u32,
    pub line: u32,
    /// Viền của nút viền.
    pub rim: u32,
    /// Chuột đang chỉ vào, và đang bấm xuống.
    pub hover: u32,
    pub pressed: u32,
    pub selected: u32,
    pub selected_hover: u32,
    /// Đang chọn nhưng danh sách không nhận phím.
    pub selected_idle: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_pressed: u32,
    pub on_accent: u32,
    pub warn: u32,
    /// Nền ô số theo mức 0 đến 4. Mức 0 trùng `card`: không tô.
    pub heat: [u32; 5],
    /// Màu mọi chữ và ký hiệu trên nền đang chọn. Chỉ có ở chế độ tương phản cao.
    pub on_selected: Option<u32>,
}

impl Colors {
    /// Bảng màu theo cài đặt Windows lúc này. Không đọc được thì dùng nền sáng.
    fn current() -> Self {
        let read = |path, name| lookup(Hive::CurrentUser, path, name).ok().flatten();
        // Windows giữ cờ tương phản cao dưới dạng chữ; bit đầu là đang bật (HCF_HIGHCONTRASTON).
        let contrast = match read(r"Control Panel\Accessibility\HighContrast", "Flags") {
            Some(Value::Text(flags)) => flags.trim().parse().unwrap_or(0),
            Some(Value::Number(flags)) => flags,
            None => 0,
        };
        if contrast & 1 != 0 {
            return Self::high_contrast();
        }
        let path = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
        match read(path, "AppsUseLightTheme") {
            Some(Value::Number(0)) => DARK,
            _ => LIGHT,
        }
    }

    pub fn is_dark(&self) -> bool {
        *self == DARK
    }

    /// Màu của Windows cho chế độ tương phản cao. Không có màu khi chuột chỉ vào và không tô ô số.
    pub fn high_contrast() -> Self {
        let color = |index: SYS_COLOR_INDEX| {
            // SAFETY: hàm chỉ nhận một số.
            let color = unsafe { GetSysColor(index) };
            gdi(color).0
        };
        let [back, text, disabled, selected, on_selected] = [
            COLOR_WINDOW,
            COLOR_WINDOWTEXT,
            COLOR_GRAYTEXT,
            COLOR_HIGHLIGHT,
            COLOR_HIGHLIGHTTEXT,
        ]
        .map(color);
        Self {
            back,
            card: back,
            text,
            dim: text,
            disabled,
            line: text,
            rim: text,
            hover: back,
            pressed: back,
            selected,
            selected_hover: selected,
            selected_idle: selected,
            accent: selected,
            accent_hover: selected,
            accent_pressed: selected,
            on_accent: on_selected,
            warn: text,
            heat: [back; 5],
            on_selected: Some(on_selected),
        }
    }

    /// Màu `ink` khi nằm trên dòng này.
    pub fn ink(&self, ink: u32, is_selected: bool) -> u32 {
        self.on_selected.filter(|_| is_selected).unwrap_or(ink)
    }
}

pub const LIGHT: Colors = Colors {
    back: 0xF1F3F6,
    card: 0xFFFFFF,
    text: 0x1C2024,
    dim: 0x5C646E,
    disabled: 0x9AA2AB,
    line: 0xE1E5EA,
    rim: 0xAEB6C0,
    hover: 0xE6EBF1,
    pressed: 0xD8DFE7,
    selected: 0xDCE9F8,
    selected_hover: 0xD2E3F6,
    selected_idle: 0xE4E8ED,
    accent: 0x1763B6,
    accent_hover: 0x1B70CC,
    accent_pressed: 0x124F92,
    on_accent: 0xFFFFFF,
    warn: 0x8A4B00,
    heat: [0xFFFFFF, 0xEAF2FB, 0xD5E5F7, 0xBFD8F3, 0xA9CBEF],
    on_selected: None,
};

pub const DARK: Colors = Colors {
    back: 0x1E2125,
    card: 0x282C31,
    text: 0xF1F3F5,
    dim: 0xA9B1BB,
    disabled: 0x6B737C,
    line: 0x383D44,
    rim: 0x454B53,
    hover: 0x343A41,
    pressed: 0x3F464E,
    selected: 0x2B4562,
    selected_hover: 0x25405C,
    selected_idle: 0x3A4048,
    accent: 0x6FB2F5,
    accent_hover: 0x86BFF8,
    accent_pressed: 0x5A9BDC,
    on_accent: 0x0C1A28,
    warn: 0xF2BE6A,
    heat: [0x282C31, 0x293644, 0x2B4056, 0x2F5073, 0x33608F],
    on_selected: None,
};

/// Đổi `0xRRGGBB` sang kiểu của GDI.
pub const fn gdi(color: u32) -> COLORREF {
    COLORREF((color & 0xFF) << 16 | color & 0xFF00 | color >> 16)
}

/// Làm tròn tới điểm gần nhất, để 125% và 150% không bị hụt.
pub const fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

/// Trộn `over` lên `under`; `alpha` từ 0 đến 255.
pub fn mix(under: u32, over: u32, alpha: u32) -> u32 {
    let part = |shift: u32| {
        let (under, over) = (under >> shift & 0xFF, over >> shift & 0xFF);
        ((under * (255 - alpha) + over * alpha + 127) / 255) << shift
    };
    part(16) | part(8) | part(0)
}

/// Phần của điểm ảnh nằm trong ô bo góc, từ 0 đến 255.
fn covered(area: &RECT, radius: i32, x: i32, y: i32) -> u32 {
    if x < area.left || x >= area.right || y < area.top || y >= area.bottom {
        return 0;
    }
    let near_x = x < area.left + radius || x >= area.right - radius;
    let near_y = y < area.top + radius || y >= area.bottom - radius;
    if !near_x || !near_y {
        return 255;
    }
    let middle = |at: i32, low: i32, high: i32| {
        let center = if at < low + radius {
            low + radius
        } else {
            high - radius
        };
        (at as f32 + 0.5) - center as f32
    };
    let far = middle(x, area.left, area.right).hypot(middle(y, area.top, area.bottom));
    ((radius as f32 + 0.5 - far).clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Tô ô bo góc lên mảng điểm ảnh rộng `width`.
pub fn cover(pixels: &mut [u32], width: i32, area: &RECT, radius: i32, color: u32) {
    let height = pixels.len() as i32 / width.max(1);
    let (left, right) = (area.left.max(0), area.right.min(width));
    if left >= right {
        return;
    }
    for y in area.top.max(0)..area.bottom.min(height) {
        let line = &mut pixels[(y * width) as usize..][..width as usize];
        let is_corner = y < area.top + radius || y >= area.bottom - radius;
        // Phần giữa tô thẳng; chỉ hai đầu của hàng có góc mới phải tính.
        let (from, to) = match is_corner {
            true => (
                (area.left + radius).clamp(left, right),
                (area.right - radius).clamp(left, right),
            ),
            false => (left, right),
        };
        if from < to {
            line[from as usize..to as usize].fill(color);
        }
        for x in (left..from).chain(to.max(from)..right) {
            let pixel = &mut line[x as usize];
            *pixel = mix(*pixel & 0xFF_FFFF, color, covered(area, radius, x, y));
        }
    }
}

/// Ảnh đệm dùng chung cho mọi lần vẽ, chỉ lớn lên khi cần.
struct Sheet {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u32,
    width: i32,
    height: i32,
}

impl Sheet {
    fn new(width: i32, height: i32) -> Option<Self> {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        // Chiều cao âm: hàng trên cùng đứng trước.
        (info.bmiHeader.biWidth, info.bmiHeader.biHeight) = (width, -height);
        (info.bmiHeader.biPlanes, info.bmiHeader.biBitCount) = (1, 32);
        let mut pixels = std::ptr::null_mut();
        // SAFETY: `info` mô tả đúng ảnh 32 bit; mọi đối tượng được trả lại trong `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let Ok(bitmap) =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut pixels, None, 0)
            else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            Some(Self {
                dc,
                bitmap,
                old,
                pixels: pixels.cast(),
                width,
                height,
            })
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        // SAFETY: các đối tượng do `new` tạo, trả lại đúng một lần.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

thread_local! {
    static SHEET: RefCell<Option<Sheet>> = const { RefCell::new(None) };
}

/// Chỗ vẽ một phần cửa sổ. Tọa độ giống tọa độ của `target`, nên gọi như vẽ thẳng lên màn hình.
pub struct Canvas<'a> {
    sheet: &'a Sheet,
    area: RECT,
}

/// Vẽ `area` vào ảnh đệm, nền `back`, rồi chép một lần lên `target`: không nháy.
///
/// # Safety
/// `target` phải còn dùng được trong lúc gọi.
pub unsafe fn paint(target: HDC, area: RECT, back: u32, draw: impl FnOnce(&Canvas)) {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    if width <= 0 || height <= 0 {
        return;
    }
    SHEET.with_borrow_mut(|sheet| {
        let is_big_enough = |sheet: &Sheet| sheet.width >= width && sheet.height >= height;
        if !sheet.as_ref().is_some_and(is_big_enough) {
            let (old_width, old_height) = sheet.as_ref().map_or((0, 0), |s| (s.width, s.height));
            *sheet = Sheet::new(width.max(old_width), height.max(old_height));
        }
        let Some(sheet) = sheet else { return };
        let canvas = Canvas { sheet, area };
        canvas.fill(area, back);
        draw(&canvas);
        // SAFETY: hai DC còn dùng được; vùng chép nằm trong ảnh đệm.
        unsafe {
            let _ = BitBlt(
                target,
                area.left,
                area.top,
                width,
                height,
                Some(sheet.dc),
                0,
                0,
                SRCCOPY,
            );
        }
    });
}

impl Canvas<'_> {
    pub fn dc(&self) -> HDC {
        self.sheet.dc
    }

    /// Đổi sang tọa độ của ảnh đệm.
    pub fn inside(&self, area: RECT) -> RECT {
        RECT {
            left: area.left - self.area.left,
            top: area.top - self.area.top,
            right: area.right - self.area.left,
            bottom: area.bottom - self.area.top,
        }
    }

    pub fn fill(&self, area: RECT, color: u32) {
        // SAFETY: DC của ảnh đệm còn sống; DC_BRUSH là cọ có sẵn của Windows.
        unsafe {
            SetDCBrushColor(self.dc(), gdi(color));
            FillRect(
                self.dc(),
                &self.inside(area),
                HBRUSH(GetStockObject(DC_BRUSH).0),
            );
        }
    }

    /// Ô bo góc, mép mịn. Phần nằm ngoài vùng đang vẽ bị cắt, nên vẽ từng ô của một dòng vẫn liền.
    pub fn round(&self, area: RECT, radius: i32, color: u32) {
        let sheet = self.sheet;
        // SAFETY: GdiFlush để các lệnh vẽ trước đã xong; vùng nhớ dài đúng `width * height`.
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(sheet.pixels, (sheet.width * sheet.height) as usize)
        };
        cover(pixels, sheet.width, &self.inside(area), radius, color);
    }

    /// Ô bo góc có viền một điểm.
    pub fn bordered(&self, area: RECT, radius: i32, rim: u32, inside: u32, thickness: i32) {
        self.round(area, radius, rim);
        let inner = RECT {
            left: area.left + thickness,
            top: area.top + thickness,
            right: area.right - thickness,
            bottom: area.bottom - thickness,
        };
        self.round(inner, radius - thickness, inside);
    }

    pub fn text(&self, text: &str, area: RECT, font: HFONT, color: u32, format: DRAW_TEXT_FORMAT) {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        self.units(&mut units, area, font, color, format);
    }

    /// Chữ của nút có phím tắt Alt, ví dụ `&Tệp`. Chỉ gạch chân khi `has_line`.
    pub fn label(&self, text: &str, area: RECT, font: HFONT, color: u32, has_line: bool) {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        let mut area = self.inside(area);
        let line = if has_line {
            DRAW_TEXT_FORMAT(0)
        } else {
            DT_HIDEPREFIX
        };
        // SAFETY: DC và phông còn sống; chữ và khung là biến cục bộ.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            SetTextColor(self.dc(), gdi(color));
            DrawTextW(
                self.dc(),
                &mut units,
                &mut area,
                line | DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
            SelectObject(self.dc(), old);
        }
    }

    /// Bề ngang của chữ khi vẽ trên một hàng.
    pub fn width(&self, text: &str, font: HFONT) -> i32 {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        // SAFETY: DC và phông còn sống; `size` là biến cục bộ.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            let _ = GetTextExtentPoint32W(self.dc(), &units, &mut size);
            SelectObject(self.dc(), old);
        }
        size.cx
    }

    /// Ký hiệu trong Segoe MDL2 Assets, canh giữa ô. Phông không có ký hiệu này thì bỏ qua và trả về
    /// `false`.
    pub fn glyph(&self, code: u16, area: RECT, font: HFONT, color: u32) -> bool {
        let mut index = [0u16];
        let text = [code, 0];
        // SAFETY: DC và phông còn sống; chuỗi dài đúng một ký tự, `index` có chỗ cho một số.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            let (text, mark) = (PCWSTR(text.as_ptr()), GGI_MARK_NONEXISTING_GLYPHS);
            GetGlyphIndicesW(self.dc(), text, 1, index.as_mut_ptr(), mark);
            SelectObject(self.dc(), old);
        }
        let is_there = index[0] != 0xFFFF;
        if is_there {
            self.units(&mut [code], area, font, color, DT_CENTER);
        }
        is_there
    }

    fn units(
        &self,
        units: &mut [u16],
        area: RECT,
        font: HFONT,
        color: u32,
        format: DRAW_TEXT_FORMAT,
    ) {
        if units.is_empty() || area.left >= area.right {
            return;
        }
        let mut area = self.inside(area);
        // SAFETY: DC và phông còn sống; chữ và khung là biến cục bộ.
        unsafe {
            let old = SelectObject(self.dc(), font.into());
            SetTextColor(self.dc(), gdi(color));
            DrawTextW(
                self.dc(),
                units,
                &mut area,
                format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(self.dc(), old);
        }
    }
}

/// Tô thẳng lên `dc`, không qua ảnh đệm.
///
/// # Safety
/// `dc` phải còn dùng được trong lúc gọi.
pub unsafe fn fill(dc: HDC, area: RECT, color: u32) {
    // SAFETY: theo điều kiện của hàm; DC_BRUSH là cọ có sẵn của Windows.
    unsafe {
        SetDCBrushColor(dc, gdi(color));
        FillRect(dc, &area, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
}

/// Trả lời `WM_CTLCOLOR...`: màu chữ và nền của một control.
///
/// # Safety
/// `dc` phải đi kèm thông điệp đang xử lý.
pub unsafe fn answer(dc: HDC, ink: u32, back: u32) -> LRESULT {
    // SAFETY: theo điều kiện của hàm; DC_BRUSH là cọ có sẵn của Windows.
    unsafe {
        SetTextColor(dc, gdi(ink));
        SetBkColor(dc, gdi(back));
        SetDCBrushColor(dc, gdi(back));
        LRESULT(GetStockObject(DC_BRUSH).0 as isize)
    }
}

/// Phông theo cỡ ở 96 DPI. Bên gọi phải tự hủy bằng `DeleteObject`.
fn font(name: PCWSTR, size: i32, weight: i32, quality: FONT_QUALITY, dpi: i32) -> HFONT {
    // SAFETY: tên phông là chuỗi tĩnh.
    unsafe {
        CreateFontW(
            -scale(size, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            quality,
            0,
            name,
        )
    }
}

/// Bộ phông của một cửa sổ. Tạo lại khi đổi DPI.
pub struct Fonts {
    /// Chữ thường, 13.
    pub normal: HFONT,
    pub strong: HFONT,
    /// Chữ phụ, 12.
    pub small: HFONT,
    pub small_strong: HFONT,
    /// Số tổng ở đầu cột và chữ to trong trang, 15.
    pub figure: HFONT,
    /// Tên mục đang xem ở tab Hiệu năng, 19.
    pub title: HFONT,
    /// Ký hiệu 16, 14 (kính lúp trong ô tìm) và 10.
    pub symbol: HFONT,
    pub symbol_medium: HFONT,
    pub symbol_small: HFONT,
}

impl Fonts {
    pub fn new(dpi: i32) -> Self {
        const SEMIBOLD: i32 = 600;
        let text = |size, weight| font(w!("Segoe UI"), size, weight, CLEARTYPE_QUALITY, dpi);
        // ClearType làm ký hiệu mảnh bị viền màu.
        let symbol = |size| font(w!("Segoe MDL2 Assets"), size, 400, ANTIALIASED_QUALITY, dpi);
        Self {
            normal: text(13, 400),
            strong: text(13, SEMIBOLD),
            small: text(12, 400),
            small_strong: text(12, SEMIBOLD),
            figure: text(15, SEMIBOLD),
            title: text(19, SEMIBOLD),
            symbol: symbol(16),
            symbol_medium: symbol(14),
            symbol_small: symbol(10),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        let all = [
            self.normal,
            self.strong,
            self.small,
            self.small_strong,
            self.figure,
            self.title,
            self.symbol,
            self.symbol_medium,
            self.symbol_small,
        ];
        for font in all {
            // SAFETY: phông do `new` tạo; mọi control đã nhận phông khác.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

/// Màu, chữ và DPI mà mọi phần của cửa sổ đang dùng.
pub struct Theme {
    pub colors: Colors,
    pub fonts: Rc<Fonts>,
    pub dpi: i32,
}

impl Theme {
    /// Bộ ba mà `parts` cần.
    pub fn parts(&self) -> (&Colors, &Fonts, i32) {
        (&self.colors, &self.fonts, self.dpi)
    }
}

thread_local! {
    static THEME: RefCell<Option<Rc<Theme>>> = const { RefCell::new(None) };
}

/// Giữ giá trị trả về trong lúc vẽ, để phông không bị hủy giữa chừng.
pub fn theme() -> Rc<Theme> {
    THEME.with_borrow_mut(|theme| theme.get_or_insert_with(|| Rc::new(create(96))).clone())
}

/// Đổi phông theo DPI. Phông cũ còn sống tới khi bên gọi bỏ giá trị trả về, nên phải gửi phông mới cho
/// các control trước.
pub fn set_dpi(dpi: i32) -> Option<Rc<Theme>> {
    let new = Theme {
        colors: theme().colors,
        fonts: Rc::new(Fonts::new(dpi)),
        dpi,
    };
    THEME.replace(Some(Rc::new(new)))
}

/// Xem lại cài đặt màu của Windows. Trả về `true` nếu bảng màu đã đổi, khi đó phải vẽ lại hết.
pub fn refresh_colors() -> bool {
    let old = theme();
    let colors = Colors::current();
    if old.colors == colors {
        return false;
    }
    THEME.set(Some(Rc::new(Theme {
        colors,
        fonts: old.fonts.clone(),
        dpi: old.dpi,
    })));
    true
}

fn create(dpi: i32) -> Theme {
    Theme {
        colors: Colors::current(),
        fonts: Rc::new(Fonts::new(dpi)),
        dpi,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: RECT = RECT {
        left: 0,
        top: 0,
        right: 20,
        bottom: 12,
    };

    #[test]
    fn goc_trong_suot_giua_dac() {
        assert_eq!(covered(&BOX, 6, 0, 0), 0);
        assert_eq!(covered(&BOX, 6, 10, 6), 255);
        assert!((1..255).contains(&covered(&BOX, 6, 1, 2)));
    }

    #[test]
    fn bon_goc_doi_xung() {
        for y in 0..12 {
            for x in 0..20 {
                let here = covered(&BOX, 6, x, y);
                assert_eq!(here, covered(&BOX, 6, 19 - x, y));
                assert_eq!(here, covered(&BOX, 6, x, 11 - y));
            }
        }
    }

    #[test]
    fn ve_tung_phan_giong_ve_ca_o() {
        let mut whole = vec![0xFFFFFF; 20 * 12];
        cover(&mut whole, 20, &BOX, 6, 0x1763B6);
        let mut left = vec![0xFFFFFF; 10 * 12];
        cover(&mut left, 10, &BOX, 6, 0x1763B6);
        for y in 0..12 {
            assert_eq!(whole[y * 20..y * 20 + 10], left[y * 10..y * 10 + 10]);
        }
    }

    #[test]
    fn doi_mau_va_kich_thuoc() {
        assert_eq!(gdi(0x1763B6).0, 0xB66317);
        assert_eq!(
            [scale(26, 96), scale(26, 120), scale(26, 144)],
            [26, 33, 39]
        );
        assert_eq!([mix(0, 0xFFFFFF, 0), mix(0, 0xFFFFFF, 255)], [0, 0xFFFFFF]);
    }

    /// Chữ thường phải đọc được trên mọi nền: tương phản ít nhất 4,5.
    #[test]
    fn chu_du_tuong_phan() {
        let light = |color: u32| {
            let part = |shift: u32| {
                let value = f64::from(color >> shift & 0xFF) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        };
        let contrast = |a: u32, b: u32| {
            let (a, b) = (light(a), light(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for c in [LIGHT, DARK] {
            let mut pairs = vec![
                (c.on_accent, c.accent),
                (c.on_accent, c.accent_hover),
                (c.on_accent, c.accent_pressed),
                (c.accent, c.card),
                (c.warn, c.back),
            ];
            for back in [
                c.back,
                c.card,
                c.hover,
                c.selected,
                c.selected_hover,
                c.selected_idle,
            ] {
                pairs.extend([(c.text, back), (c.dim, back)]);
            }
            pairs.extend(c.heat.map(|back| (c.text, back)));
            for (ink, back) in pairs {
                let found = contrast(ink, back);
                assert!(found >= 4.5, "{ink:06X} trên {back:06X}: {found:.2}");
            }
        }
    }
}

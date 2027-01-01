//! Những gì cần để vẽ một dòng của tab Tiến trình.

use super::parts::Arrow;
use super::style::scale;

/// Số cột nhiều nhất. Cột không hiện thì rộng 0.
pub const COLUMNS: usize = 6;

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

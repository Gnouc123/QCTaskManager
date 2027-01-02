//! Tab File bị giữ: đưa vào file hoặc thư mục, xem app nào đang giữ nó.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::UI::Controls::{EMF_CENTERED, LVN_GETEMPTYMARKUP, NMHDR, NMLVEMPTYMARKUP};
use windows::Win32::UI::Shell::{
    DragFinish, DragQueryFileW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, HDROP,
    IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::core::{Result, w};

use super::actions::{self, Button, Choice, Done};
use super::processes::Selection;
use super::table::{self, Column, Line, Table};
use super::{Controls, dialogs, processes};
use crate::act::Target;
use crate::model::Key;
use crate::model::text;
use crate::read::holder::{self, Found, Holder};
use crate::read::worker::View;

pub const HEADS: [Column; 4] = [
    Column::new("App đang giữ", 220, false),
    Column::new("File của app", 150, false),
    Column::new("PID", 70, true),
    Column::new("Đường dẫn", 330, false),
];

const HINT: &str =
    "Kéo file hoặc thư mục vào cửa sổ này, hoặc bấm Chọn file, để biết app nào đang giữ nó.";

impl Line for Holder {
    type Key = Key;

    fn key(&self) -> Key {
        self.key
    }

    fn text(&self, column: usize) -> String {
        match column {
            0 => self.title.clone(),
            1 => self.name.to_string(),
            2 => self.key.pid.to_string(),
            _ => self.path.as_deref().unwrap_or("Không đọc được").to_owned(),
        }
    }

    fn compare(&self, other: &Self, column: usize) -> Ordering {
        match column {
            2 => self.key.pid.cmp(&other.key.pid),
            _ => table::by_text(self, other, column),
        }
    }
}

thread_local! {
    pub static TABLE: RefCell<Option<Table<Holder>>> = const { RefCell::new(None) };
    /// File và thư mục đang xem.
    static PLACES: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    /// Số thứ tự của lần tìm mới nhất, để bỏ kết quả của lần cũ.
    static ROUND: Cell<u32> = const { Cell::new(0) };
}

/// Tên để nói với người dùng về những gì đang xem.
fn title() -> String {
    PLACES.with_borrow(|places| match &places[..] {
        [] => String::new(),
        [place] => {
            let name = place.file_name().unwrap_or(place.as_os_str());
            name.to_string_lossy().into_owned()
        }
        places => format!("{} mục đã chọn", places.len()),
    })
}

/// Mở tab này và tìm app đang giữ `places`.
fn look(controls: Controls, places: Vec<PathBuf>) {
    if places.is_empty() {
        return;
    }
    PLACES.set(places);
    table::fill(&TABLE, Vec::new());
    super::open_tab(View::Files);
    processes::set_note(None);
    search(controls);
}

fn search(controls: Controls) {
    let places = PLACES.with_borrow(Vec::clone);
    if places.is_empty() {
        processes::set_status("Chưa chọn file nào".to_owned());
        return;
    }
    processes::set_status(format!("Đang tìm app giữ {}...", title()));
    let round = ROUND.get().wrapping_add(1);
    ROUND.set(round);
    actions::spawn(controls.window, move || {
        Done::Holders(round, holder::find(&places))
    });
}

pub fn on_found(round: u32, result: std::result::Result<Found, String>) {
    if round != ROUND.get() {
        return;
    }
    let found = match result {
        Ok(found) => found,
        Err(error) => {
            table::fill(&TABLE, Vec::new());
            return processes::set_status(format!("Không tìm được: {error}"));
        }
    };
    let name = title();
    let mut note = match found.holders.len() {
        0 => format!("Không thấy app nào đang giữ {name}"),
        count => format!("{count} app đang giữ {name}"),
    };
    if found.files != 1 {
        note += &format!(", đã xem {} file", text::whole(found.files as u64));
    }
    if found.is_cut {
        note += ", chưa xem được hết";
    }
    processes::set_status(note);
    table::fill(&TABLE, found.holders);
}

/// Đến lúc tìm lại: mở tab, bấm Làm mới, hoặc vừa đóng app.
pub fn on_tick() {
    if let Some(controls) = processes::controls() {
        search(controls);
    }
}

/// Người dùng thả file vào cửa sổ.
///
/// # Safety
/// `drop` phải đi kèm `WM_DROPFILES` đang xử lý.
pub unsafe fn on_drop(controls: Controls, drop: HDROP) {
    // SAFETY: theo điều kiện của hàm này; sau khi trả lại thì không dùng `drop` nữa.
    let places = unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        let places = (0..count).map(|index| {
            let length = DragQueryFileW(drop, index, None) as usize;
            let mut name = vec![0; length + 1];
            let length = DragQueryFileW(drop, index, Some(&mut name)) as usize;
            name.truncate(length);
            PathBuf::from(OsString::from_wide(&name))
        });
        let places = places.collect();
        DragFinish(drop);
        places
    };
    look(controls, places);
}

/// Hỏi người dùng chọn một file hoặc một thư mục.
pub fn choose(controls: Controls, is_folder: bool) {
    match pick(controls, is_folder) {
        Ok(Some(place)) => look(controls, vec![place]),
        Ok(None) => {}
        Err(error) => dialogs::error(
            controls.window,
            &format!("Không mở được hộp chọn file.\n\n{}", error.message()),
        ),
    }
}

/// `None` là người dùng bấm Hủy.
fn pick(controls: Controls, is_folder: bool) -> Result<Option<PathBuf>> {
    // SAFETY: luồng này giữ COM tới khi app đóng; chuỗi đường dẫn được trả lại sau khi chép.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
        if is_folder {
            options |= FOS_PICKFOLDERS;
        }
        dialog.SetOptions(options)?;
        dialog.SetTitle(match is_folder {
            true => w!("Chọn thư mục để xem app nào đang giữ"),
            false => w!("Chọn file để xem app nào đang giữ"),
        })?;
        if dialog.Show(Some(controls.window)).is_err() {
            return Ok(None);
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let place = PathBuf::from(OsString::from_wide(name.as_wide()));
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(place))
    }
}

/// App đang chọn, để dùng chung nút và thực đơn với tab Chi tiết.
pub fn selection() -> Option<Selection> {
    let line = table::selected_line(&TABLE)?;
    table::selected(&TABLE, |holder| Selection {
        name: holder.title.clone(),
        path: holder.path.clone(),
        targets: vec![Target {
            key: holder.key,
            name: holder.name.clone(),
            path: holder.path.clone(),
        }],
        line,
    })
}

/// Chưa chọn app nào thì nút dùng để chọn file. `None` là dùng nút Đóng app chung.
pub fn button() -> Option<Button> {
    let has_selection = table::selected(&TABLE, |_| ()).is_some();
    (!has_selection).then_some(Button {
        text: w!("Chọn file..."),
        is_enabled: true,
        note: None,
    })
}

/// Thực đơn khi chưa chọn app nào.
pub fn context_menu(controls: Controls, place: POINT) {
    let choices = [
        Choice::new(1, w!("Chọn &file..."), true),
        Choice::new(2, w!("Chọn &thư mục..."), true),
    ];
    match actions::popup(controls.window, place, &choices) {
        1 => choose(controls, false),
        2 => choose(controls, true),
        _ => {}
    }
}

/// # Safety
/// `lparam` phải là con trỏ mà danh sách gửi kèm `WM_NOTIFY`.
pub unsafe fn on_notify(lparam: LPARAM) -> LRESULT {
    // SAFETY: theo điều kiện của hàm này; với mã này `lparam` trỏ tới `NMLVEMPTYMARKUP`.
    unsafe {
        if (*(lparam.0 as *const NMHDR)).code == LVN_GETEMPTYMARKUP {
            let info = &mut *(lparam.0 as *mut NMLVEMPTYMARKUP);
            info.dwFlags = EMF_CENTERED;
            let text = HINT.encode_utf16().chain([0]);
            for (to, from) in info.szMarkup.iter_mut().zip(text) {
                *to = from;
            }
            return LRESULT(1);
        }
        table::on_own_notify(&TABLE, lparam)
    }
}

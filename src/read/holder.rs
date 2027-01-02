//! Tìm app đang giữ một file, bằng Restart Manager của Windows, phần mà bộ cài đặt dùng để biết phải đóng
//! app nào: <https://learn.microsoft.com/windows/win32/rstmgr/about-restart-manager>
//!
//! Chỉ hỏi, không bao giờ nhờ nó đóng app. Nó không thấy driver, và không nhận thư mục, nên với thư mục
//! thì hỏi các file bên trong.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::path::Finder;
use super::process::Reader;
use super::system;
use crate::model::Key;

const MAX_ATTEMPTS: u32 = 5;
/// Thư mục lớn hơn thế này thì chỉ xem phần đầu, và nói rõ.
const MAX_FILES: usize = 5000;
const MAX_TIME: Duration = Duration::from_secs(5);
/// Số file trong một lần hỏi.
const PART: usize = 250;

#[derive(Clone, Debug)]
pub struct Holder {
    pub key: Key,
    /// Tên mà Windows gọi app hoặc dịch vụ này.
    pub title: String,
    /// Tên file exe.
    pub name: Arc<str>,
    pub path: Option<Arc<str>>,
}

#[derive(Debug, Default)]
pub struct Found {
    pub holders: Vec<Holder>,
    /// Số file đã xem.
    pub files: usize,
    /// Còn file chưa xem, vì thư mục quá lớn hoặc không cho đọc.
    pub is_cut: bool,
}

pub fn find(places: &[PathBuf]) -> Result<Found, String> {
    let (files, is_cut) = files(places);
    let mut found = Found {
        files: files.len(),
        is_cut,
        ..Found::default()
    };
    if files.is_empty() {
        return Ok(found);
    }
    let started = Instant::now();
    let (mut list, mut error, mut seen) = (Vec::new(), None, 0);
    // Hỏi từng phần: một file lạ làm hỏng cả lần hỏi thì chỉ mất phần đó.
    for part in files.chunks(PART) {
        if started.elapsed() > MAX_TIME {
            break;
        }
        match ask(part) {
            Ok(holders) => {
                list.extend(holders);
                seen += part.len();
            }
            Err(new) => error = Some(new),
        }
    }
    if seen == 0
        && let Some(error) = error
    {
        return Err(error);
    }
    found.is_cut |= seen < files.len();
    found.files = seen;
    let finder = Finder::new();
    let running = Reader::new().read()?.processes.into_iter();
    let names: HashMap<Key, Arc<str>> = running.map(|one| (one.key, one.name)).collect();
    let mut by_key: HashMap<Key, Holder> = HashMap::new();
    for info in list {
        let key = Key {
            pid: info.Process.dwProcessId,
            created: system::ticks(info.Process.ProcessStartTime),
        };
        // App vừa đóng thì bỏ qua.
        let Some(name) = names.get(&key) else {
            continue;
        };
        let service = text(&info.strServiceShortName);
        let service = (!service.is_empty()).then_some(service);
        by_key.entry(key).or_insert_with(|| {
            let title = text(&info.strAppName);
            Holder {
                key,
                title: if title.is_empty() {
                    name.to_string()
                } else {
                    title
                },
                name: name.clone(),
                path: finder
                    .find(key.pid, service.as_deref())
                    .map(|(path, _)| path),
            }
        });
    }
    found.holders = by_key.into_values().collect();
    Ok(found)
}

fn ask(files: &[PathBuf]) -> Result<Vec<RM_PROCESS_INFO>, String> {
    let session = Session::new()?;
    session.add(files)?;
    session.list()
}

/// Các file cần hỏi. Không đi theo liên kết, để không lạc sang thư mục khác hay lặp mãi.
fn files(places: &[PathBuf]) -> (Vec<PathBuf>, bool) {
    let started = Instant::now();
    let mut files = Vec::new();
    let mut is_cut = false;
    let mut folders = Vec::new();
    for place in places {
        match place.is_dir() {
            true => folders.push(place.clone()),
            false => files.push(place.clone()),
        }
    }
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            is_cut = true;
            continue;
        };
        for entry in entries {
            if files.len() >= MAX_FILES || started.elapsed() > MAX_TIME {
                return (files, true);
            }
            let Ok((entry, kind)) = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?)))
            else {
                is_cut = true;
                continue;
            };
            if kind.is_dir() {
                folders.push(entry);
            } else if kind.is_file() {
                files.push(entry);
            }
        }
    }
    (files, is_cut)
}

/// Phiên làm việc với Restart Manager. Windows giữ nó trong một khóa registry tạm, nên phải đóng.
struct Session(u32);

impl Session {
    fn new() -> Result<Self, String> {
        let mut session = 0;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        // SAFETY: hai biến cục bộ; `key` đủ chỗ theo tài liệu.
        check(unsafe { RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr())) })?;
        Ok(Self(session))
    }

    fn add(&self, files: &[PathBuf]) -> Result<(), String> {
        let names: Vec<HSTRING> = files.iter().map(|file| name(file)).collect();
        let list: Vec<PCWSTR> = names.iter().map(|name| PCWSTR(name.as_ptr())).collect();
        // SAFETY: các chuỗi mà `list` trỏ tới nằm trong `names`, còn sống tới hết hàm.
        check(unsafe { RmRegisterResources(self.0, Some(&list), None, None) })
    }

    fn list(&self) -> Result<Vec<RM_PROCESS_INFO>, String> {
        let mut list: Vec<RM_PROCESS_INFO> = Vec::new();
        for _ in 0..MAX_ATTEMPTS {
            let (mut needed, mut count, mut reasons) = (0, list.len() as u32, 0);
            let target = (!list.is_empty()).then_some(list.as_mut_ptr());
            // SAFETY: vùng nhớ có đúng `count` dòng.
            let status =
                unsafe { RmGetList(self.0, &mut needed, &mut count, target, &mut reasons) };
            if status == ERROR_MORE_DATA {
                // App có thể mở thêm giữa hai lần gọi.
                list = vec![RM_PROCESS_INFO::default(); needed as usize + 8];
                continue;
            }
            check(status)?;
            list.truncate(count as usize);
            return Ok(list);
        }
        Err("Danh sách app đổi quá nhanh".to_owned())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: phiên được mở ở `new` và chỉ đóng một lần.
        let _ = unsafe { RmEndSession(self.0) };
    }
}

fn name(file: &Path) -> HSTRING {
    HSTRING::from(file.as_os_str())
}

fn check(status: WIN32_ERROR) -> Result<(), String> {
    match status {
        ERROR_SUCCESS => Ok(()),
        error => Err(windows::core::Error::from(error.to_hresult()).message()),
    }
}

fn text(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thay_chinh_minh_dang_giu_file() {
        // Dùng chính file exe của bài thử, vì Windows luôn giữ file exe đang chạy.
        let own = std::env::current_exe().unwrap();
        let is_own = |found: &Found| {
            let mut pids = found.holders.iter().map(|holder| holder.key.pid);
            pids.any(|pid| pid == std::process::id())
        };
        let found = find(std::slice::from_ref(&own)).unwrap();
        assert!(is_own(&found) && found.files == 1 && !found.is_cut);
        let holder = found
            .holders
            .iter()
            .find(|h| h.key.pid == std::process::id());
        assert!(holder.unwrap().path.is_some());
        // Thư mục thì hỏi các file bên trong.
        let found = find(&[own.parent().unwrap().to_owned()]).unwrap();
        assert!(is_own(&found) && found.files > 1);
    }

    /// Đo để biết thư mục lớn mất bao lâu.
    #[test]
    fn thu_muc_lon() {
        let windows = crate::win::windows_folder().unwrap();
        let started = Instant::now();
        let found = find(&[Path::new(&windows).join("System32")]).unwrap();
        let (files, holders) = (found.files, found.holders.len());
        println!("{files} file, {holders} app, {:?}", started.elapsed());
        assert!(found.is_cut && files > 0 && holders > 0);
        assert!(started.elapsed() < MAX_TIME * 4);
    }

    #[test]
    fn file_khong_ai_giu() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("LICENSE");
        let found = find(&[file]).unwrap();
        assert!(found.holders.is_empty() && found.files == 1);
        assert_eq!(find(&[]).unwrap().files, 0);
    }
}

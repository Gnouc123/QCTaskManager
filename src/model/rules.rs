//! Luật thuần chữ của các hành động: tên bị khóa và cách tách một dòng lệnh.

/// Đóng những tiến trình này làm Windows dừng, mất mạng, mất âm thanh hoặc mất lớp bảo vệ.
const LOCKED: [&str; 12] = [
    "registry",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "winlogon",
    "services",
    "lsass",
    "svchost",
    "dwm",
    "fontdrvhost",
    "msmpeng",
];

/// `name` là tên file, có hoặc không có `.exe`.
pub fn is_locked(name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    LOCKED.contains(&name)
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Bản QCfile đầu tiên nhận `--chon "<đường dẫn>"`. CHƯA XÁC MINH: cú pháp do chủ dự án dự kiến, QCfile
/// 1.10.0 chưa có. Bản cũ hơn gặp lệnh này thì mở nhầm thư mục khác, nên phải xem phiên bản trước.
const FIRST_CHOOSING: [u32; 3] = [1, 11, 0];

pub fn can_choose(version: [u32; 3]) -> bool {
    version >= FIRST_CHOOSING
}

/// Thư mục chứa file; file ở gốc ổ đĩa thì giữ dấu `\` cuối.
pub fn folder_of(path: &str) -> Option<&str> {
    let at = path.rfind('\\')?;
    match path[..at].ends_with(':') {
        true => path.get(..=at),
        false => path.get(..at),
    }
}

/// Tách dòng lệnh người dùng gõ thành chương trình và tham số. `exists` cho biết một đường dẫn có thật,
/// để nhận ra đường dẫn có dấu cách mà không đặt trong ngoặc kép.
pub fn split_command(line: &str, exists: impl Fn(&str) -> bool) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if let Some(rest) = line.strip_prefix('"') {
        let (program, arguments) = rest.split_once('"').unwrap_or((rest, ""));
        let program = program.trim();
        return (!program.is_empty()).then(|| (program.into(), arguments.trim().into()));
    }
    if exists(line) {
        return Some((line.into(), String::new()));
    }
    // Lấy phần đầu ngắn nhất là một file có thật; không có thì cắt ở dấu cách đầu tiên.
    let spaces = || line.match_indices(' ').map(|(at, _)| at);
    let at = spaces()
        .find(|&at| line[..at].contains('\\') && exists(&line[..at]))
        .or_else(|| spaces().next());
    Some(match at {
        Some(at) => (line[..at].into(), line[at..].trim().into()),
        None => (line.into(), String::new()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_bi_khoa() {
        for name in [
            "csrss.exe",
            "CSRSS.EXE",
            "svchost.exe",
            "MsMpEng.exe",
            "Registry",
        ] {
            assert!(is_locked(name), "{name}");
        }
        for name in ["notepad.exe", "csrss2.exe", "explorer.exe", ""] {
            assert!(!is_locked(name), "{name}");
        }
    }

    #[test]
    fn mo_vi_tri_file() {
        assert!(!can_choose([1, 10, 0]) && !can_choose([0, 99, 9]));
        assert!(can_choose([1, 11, 0]) && can_choose([2, 0, 0]));
        assert_eq!(folder_of(r"C:\Kho ảnh\a, b.exe"), Some(r"C:\Kho ảnh"));
        assert_eq!(folder_of(r"C:\a.exe"), Some(r"C:\"));
        assert_eq!(folder_of(r"\\may\kho\a.exe"), Some(r"\\may\kho"));
        assert_eq!(folder_of("a.exe"), None);
    }

    #[test]
    fn tach_dong_lenh() {
        let files = [r"C:\Program Files\A B\app.exe", r"C:\thu muc"];
        let split = |line: &str| {
            split_command(line, |path| files.contains(&path))
                .map(|(program, arguments)| format!("{program}|{arguments}"))
        };
        assert_eq!(split("  "), None);
        assert_eq!(split("\"\""), None);
        assert_eq!(split("notepad").unwrap(), "notepad|");
        assert_eq!(split("ping -t 127.0.0.1").unwrap(), "ping|-t 127.0.0.1");
        assert_eq!(split("\"C:\\a b.exe\" /x").unwrap(), r"C:\a b.exe|/x");
        assert_eq!(split(r"C:\thu muc").unwrap(), r"C:\thu muc|");
        assert_eq!(
            split(r"C:\Program Files\A B\app.exe /x y").unwrap(),
            r"C:\Program Files\A B\app.exe|/x y"
        );
    }
}

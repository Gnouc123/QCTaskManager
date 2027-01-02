//! Bộ đếm hiệu năng PDH.
//!
//! Mở lần đầu có thể mất vài trăm mili giây nên phải gọi ở luồng đọc, không gọi ở luồng giao diện.

use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE,
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhGetFormattedCounterValue, PdhOpenQueryW,
};
use windows::core::{HSTRING, PCWSTR};

/// Một nhóm bộ đếm, tự đóng khi hết dùng.
pub struct Query(PDH_HQUERY);

#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);

impl Query {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: `query` là biến cục bộ; nguồn dữ liệu rỗng nghĩa là máy đang chạy.
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        (status == 0).then_some(Self(query))
    }

    /// `path` là tên tiếng Anh, dùng được trên Windows mọi ngôn ngữ.
    pub fn add(&self, path: &str) -> Option<Counter> {
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: chuỗi và biến nhận kết quả còn sống trong lúc gọi.
        let status =
            unsafe { PdhAddEnglishCounterW(self.0, &HSTRING::from(path), 0, &mut counter) };
        (status == 0).then_some(Counter(counter))
    }

    /// Lần đầu chỉ làm mốc cho các bộ đếm cần hai lần đọc.
    pub fn collect(&self) -> bool {
        // SAFETY: nhóm bộ đếm còn mở.
        unsafe { PdhCollectQueryData(self.0) == 0 }
    }

    pub fn value(&self, counter: Counter) -> Option<f64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: bộ đếm thuộc nhóm đang mở; `value` là biến cục bộ.
        let status =
            unsafe { PdhGetFormattedCounterValue(counter.0, PDH_FMT_DOUBLE, None, &mut value) };
        (status == 0).then(|| number(&value))?
    }

    /// Giá trị của từng thành phần, như từng ổ đĩa. Bỏ thành phần không đọc được.
    pub fn values(&self, counter: Counter) -> Option<Vec<(String, f64)>> {
        let (mut size, mut count) = (0u32, 0u32);
        // Số thành phần có thể tăng giữa hai lần gọi, nên thử lại vài lần.
        for _ in 0..3 {
            let slots = (size as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
            let mut items = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); slots];
            size = size_of_val(items.as_slice()) as u32;
            // SAFETY: vùng nhớ đúng `size` byte. Tên thành phần nằm trong chính vùng nhớ này nên
            // chỉ được đọc khi `items` còn sống.
            unsafe {
                let target = (!items.is_empty()).then_some(items.as_mut_ptr());
                match PdhGetFormattedCounterArrayW(
                    counter.0,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    target,
                ) {
                    0 => {
                        let used = items.get(..count as usize)?;
                        return Some(
                            used.iter()
                                .filter_map(|item| {
                                    Some((crate::win::text(item.szName), number(&item.FmtValue)?))
                                })
                                .collect(),
                        );
                    }
                    PDH_MORE_DATA => {}
                    _ => return None,
                }
            }
        }
        None
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: nhóm bộ đếm chỉ đóng một lần; đóng nhóm là đóng mọi bộ đếm trong đó.
        unsafe { PdhCloseQuery(self.0) };
    }
}

fn number(value: &PDH_FMT_COUNTERVALUE) -> Option<f64> {
    let is_valid = matches!(value.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA);
    // SAFETY: mọi lần đọc đều yêu cầu PDH_FMT_DOUBLE, nên trường này là trường được ghi.
    let number = unsafe { value.Anonymous.doubleValue };
    (is_valid && number.is_finite()).then_some(number)
}

/// Bộ đếm ổ đĩa cho tab Tiến trình.
pub struct Counters {
    query: Query,
    idle: Counter,
}

impl Counters {
    pub fn new() -> Option<Self> {
        let query = Query::new()?;
        let idle = query.add(r"\PhysicalDisk(*)\% Idle Time")?;
        query.collect();
        Some(Self { query, idle })
    }

    /// % bận của từng ổ, kèm tên như `0 C: D:`. Số không đọc được là `None`, không bao giờ là 0.
    pub fn read(&self) -> Option<Vec<(String, f64)>> {
        let idle = self
            .query
            .collect()
            .then(|| self.query.values(self.idle))??;
        Some(busy(idle))
    }
}

/// Tách `0 C: D:` thành số ổ và các chữ ổ.
pub fn disk_name(name: &str) -> (Option<u32>, String) {
    let (number, letters) = name.split_once(' ').unwrap_or((name, ""));
    (number.parse().ok(), letters.to_owned())
}

/// Đổi % rảnh thành % bận. Bỏ dòng tổng.
fn busy(mut disks: Vec<(String, f64)>) -> Vec<(String, f64)> {
    disks.retain(|(name, _)| name != "_Total");
    for (_, value) in &mut disks {
        *value = (100.0 - *value).clamp(0.0, 100.0);
    }
    disks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doi_ro_thanh_ban() {
        let idle = vec![
            ("0 C: D:".to_owned(), 30.0),
            ("1".to_owned(), 104.0),
            ("_Total".to_owned(), 50.0),
        ];
        let expected = vec![("0 C: D:".to_owned(), 70.0), ("1".to_owned(), 0.0)];
        assert_eq!(busy(idle), expected);
        assert_eq!(disk_name("0 C: D:"), (Some(0), "C: D:".to_owned()));
        assert_eq!(disk_name("1"), (Some(1), String::new()));
    }

    #[test]
    fn doc_duoc_tren_may_nay() {
        let counters = Counters::new().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(!counters.read().unwrap().is_empty());
    }

    #[test]
    fn bo_dem_khong_co_thi_la_none() {
        let query = Query::new().unwrap();
        assert!(query.add(r"\Khong co\bo dem").is_none());
    }
}

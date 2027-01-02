//! Sức khỏe ổ đĩa: đổi số mà ổ tự ghi thành kết luận. Không gọi Windows nên thử được ở mọi hệ điều hành.

use super::text;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Good,
    /// Có dấu hiệu xấu nhưng ổ chưa báo sắp hỏng.
    Watch,
    Failing,
}

/// Số ổ không báo là `None`, không bao giờ là 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// Ổ tự báo sắp hỏng. `None` là ổ không trả lời.
    pub is_failing: Option<bool>,
    /// % tuổi thọ còn lại, theo cách tính của hãng.
    pub life_left: Option<u8>,
    /// % vùng dự phòng còn lại đã xuống dưới ngưỡng của hãng.
    pub is_spare_low: bool,
    /// Độ C.
    pub temperature: Option<i16>,
    pub is_too_hot: bool,
    pub hours: Option<u64>,
    /// Byte đã ghi từ lúc ổ còn mới.
    pub written: Option<u64>,
    /// Số lần ổ không đọc lại được dữ liệu, hoặc số ô nhớ hỏng.
    pub errors: Option<u64>,
}

/// Độ dài phần sức khỏe của ổ NVMe và ổ SATA.
pub const PAGE: usize = 512;

/// Dưới mức này thì nên chuẩn bị thay ổ.
const LOW_LIFE: u8 = 10;
/// Quá 50 năm là hãng ghi số theo cách khác.
const MOST_HOURS: u64 = 24 * 365 * 50;

impl Health {
    /// Trang "SMART / Health Information" của chuẩn NVMe, cùng bố cục với `NVME_HEALTH_INFO_LOG`:
    /// <https://learn.microsoft.com/windows/win32/api/nvme/ns-nvme-nvme_health_info_log>
    pub fn of_nvme(page: &[u8; PAGE]) -> Self {
        // Các số đếm dài 16 byte; phần trên chỉ khác 0 sau hàng nghìn năm.
        let count = |at: usize| {
            let bytes = std::array::from_fn(|index| page[at + index]);
            u128::from_le_bytes(bytes).min(u64::MAX.into()) as u64
        };
        let warning = page[0];
        let kelvin = u16::from_le_bytes([page[1], page[2]]);
        // Ổ dùng quá tuổi thọ ghi hơn 100%.
        let used = page[5].min(100);
        Self {
            // Bit 2: dữ liệu không còn tin cậy. Bit 3: ổ đã chuyển sang chỉ đọc.
            is_failing: Some(warning & 0b1100 != 0),
            life_left: Some(100 - used),
            is_spare_low: warning & 1 != 0 || page[3] < page[4],
            temperature: (kelvin > 0).then(|| (i32::from(kelvin) - 273) as i16),
            is_too_hot: warning & 0b10 != 0,
            hours: Some(count(128)),
            // Một đơn vị là 1000 khối 512 byte.
            written: Some(count(48).saturating_mul(512_000)),
            errors: Some(count(160)),
        }
    }

    /// Kết luận của ổ SATA kèm bảng thuộc tính SMART. `model` là tên ổ, vì mỗi hãng ghi tuổi thọ ở một
    /// thuộc tính riêng. Số và tên thuộc tính theo `drivedb.h` của smartmontools; Microsoft chỉ ghi
    /// phần này là "của hãng", nên bảng sai tổng kiểm tra thì bỏ hết, chỉ giữ kết luận.
    pub fn of_sata(is_failing: bool, page: &[u8; PAGE], model: &str) -> Self {
        let mut health = Self {
            is_failing: Some(is_failing),
            ..Self::default()
        };
        let sum = page.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        if sum != 0 || page.iter().all(|byte| *byte == 0) {
            return health;
        }
        // Mỗi thuộc tính 12 byte: mã, hai byte cờ, số đã quy đổi, số thấp nhất, sáu byte số gốc.
        let find = |id: u8| {
            let (list, _) = page[2..2 + 30 * 12].as_chunks::<12>();
            list.iter().find(|entry| entry[0] == id)
        };
        let raw = |id: u8| {
            let entry = find(id)?;
            Some(u32::from_le_bytes([entry[5], entry[6], entry[7], entry[8]]))
        };
        let model = model.to_lowercase();
        let life = [
            ("samsung", 177),
            ("intel", 233),
            ("crucial", 202),
            ("micron", 202),
            ("kingston", 231),
        ]
        .into_iter()
        .find(|(maker, _)| model.contains(maker))
        .and_then(|(_, id)| find(id));
        health.life_left = life.map(|entry| entry[3]).filter(|left| *left <= 100);
        // Byte thấp là nhiệt độ hiện tại, các byte sau là mức thấp nhất và cao nhất.
        health.temperature = raw(194)
            .or_else(|| raw(190))
            .map(|value| (value & 0xFF) as i16)
            .filter(|degrees| (1..=120).contains(degrees));
        health.hours = raw(9).map(u64::from).filter(|hours| *hours <= MOST_HOURS);
        // 5: ô hỏng đã thay. 197: ô đang chờ thay. 198: ô không đọc được.
        let bad: Vec<u64> = [5, 197, 198]
            .into_iter()
            .filter_map(raw)
            .map(u64::from)
            .collect();
        health.errors = bad.iter().copied().reduce(|a, b| a.max(b));
        health
    }

    /// `None` khi ổ không trả lời câu nào.
    pub fn verdict(&self) -> Option<Verdict> {
        let is_bad = self.is_spare_low
            || self.is_too_hot
            || self.life_left.is_some_and(|left| left <= LOW_LIFE)
            || self.errors.is_some_and(|errors| errors > 0);
        match (self.is_failing?, is_bad) {
            (true, _) => Some(Verdict::Failing),
            (false, true) => Some(Verdict::Watch),
            (false, false) => Some(Verdict::Good),
        }
    }

    /// Các dòng cho tab Hiệu năng. Số ổ không báo thì không có dòng.
    pub fn figures(&self) -> Vec<(&'static str, String)> {
        let verdict = match self.verdict() {
            None => "Ổ không cho đọc",
            Some(Verdict::Good) => "Tốt",
            Some(Verdict::Failing) => "Sắp hỏng",
            Some(Verdict::Watch) if self.is_too_hot => "Quá nóng",
            Some(Verdict::Watch) => "Nên theo dõi",
        };
        let size = |bytes: u64| format!("{} TB", text::decimal(bytes as f64 / 1e12));
        let mut figures = vec![("Sức khỏe ổ", verdict.to_owned())];
        let mut add =
            |name, value: Option<String>| figures.extend(value.map(|value| (name, value)));
        add(
            "Tuổi thọ còn lại",
            self.life_left.map(|left| format!("{left}%")),
        );
        add(
            "Nhiệt độ ổ",
            self.temperature.map(|degrees| format!("{degrees}°C")),
        );
        add(
            "Đã chạy",
            self.hours
                .map(|hours| format!("{} giờ", text::whole(hours))),
        );
        add("Đã ghi tổng cộng", self.written.map(size));
        add("Lỗi dữ liệu, ô hỏng", self.errors.map(text::whole));
        figures
    }

    /// Câu khuyên khi ổ có vấn đề.
    pub fn advice(&self) -> Option<&'static str> {
        match self.verdict()? {
            Verdict::Good => None,
            Verdict::Failing => {
                Some("Ổ tự báo sắp hỏng. Chép dữ liệu quan trọng ra nơi khác ngay.")
            }
            Verdict::Watch if self.is_too_hot => Some("Ổ đang quá nóng. Để máy thoáng hơn."),
            Verdict::Watch => {
                Some("Ổ có dấu hiệu cũ hoặc lỗi. Nên chép dữ liệu quan trọng ra nơi khác.")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nvme() -> [u8; PAGE] {
        let mut page = [0; PAGE];
        page[1..3].copy_from_slice(&(273u16 + 41).to_le_bytes());
        (page[3], page[4], page[5]) = (100, 10, 7);
        page[48..56].copy_from_slice(&20_000_000u64.to_le_bytes());
        page[128..136].copy_from_slice(&1234u64.to_le_bytes());
        page
    }

    #[test]
    fn doc_o_nvme() {
        let health = Health::of_nvme(&nvme());
        assert_eq!(health.verdict(), Some(Verdict::Good));
        let figures = health.figures();
        let texts: Vec<&str> = figures.iter().map(|(_, value)| value.as_str()).collect();
        assert_eq!(texts, ["Tốt", "93%", "41°C", "1.234 giờ", "10,2 TB", "0"]);
        assert!(health.advice().is_none());
        for (at, value, expected) in [
            (0, 0b100, Verdict::Failing),
            (0, 0b1000, Verdict::Failing),
            (0, 0b10, Verdict::Watch),
            (3, 9, Verdict::Watch),
            (5, 90, Verdict::Watch),
            (5, 255, Verdict::Watch),
            (160, 1, Verdict::Watch),
        ] {
            let mut page = nvme();
            page[at] = value;
            let health = Health::of_nvme(&page);
            assert_eq!(health.verdict(), Some(expected), "byte {at}");
            assert!(health.advice().is_some());
        }
    }

    fn sata(list: &[(u8, u8, u32)]) -> [u8; PAGE] {
        let mut page = [0; PAGE];
        page[0] = 1;
        for (index, (id, value, raw)) in list.iter().enumerate() {
            let at = 2 + index * 12;
            (page[at], page[at + 3]) = (*id, *value);
            page[at + 5..at + 9].copy_from_slice(&raw.to_le_bytes());
        }
        let sum = page.iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
        page[PAGE - 1] = 0u8.wrapping_sub(sum);
        page
    }

    #[test]
    fn doc_o_sata() {
        let good = sata(&[
            (5, 100, 0),
            (9, 95, 8760),
            (177, 96, 40),
            (194, 60, 0x0014_0022),
        ]);
        let health = Health::of_sata(false, &good, "Samsung SSD 860 EVO");
        assert_eq!((health.life_left, health.hours), (Some(96), Some(8760)));
        assert_eq!((health.temperature, health.errors), (Some(34), Some(0)));
        assert_eq!(health.verdict(), Some(Verdict::Good));
        // Hãng khác có thể dùng số 177 cho việc khác, nên không đoán.
        assert_eq!(Health::of_sata(false, &good, "ABC 240GB").life_left, None);
        let bad = sata(&[(5, 100, 0), (197, 100, 8)]);
        let health = Health::of_sata(false, &bad, "");
        assert_eq!(
            (health.errors, health.verdict()),
            (Some(8), Some(Verdict::Watch))
        );
        assert_eq!(
            Health::of_sata(true, &good, "").verdict(),
            Some(Verdict::Failing)
        );
    }

    #[test]
    fn bang_hong_thi_khong_hien_so() {
        let mut broken = sata(&[(9, 95, 8760)]);
        broken[20] ^= 1;
        for page in [broken, [0; PAGE]] {
            let health = Health::of_sata(false, &page, "samsung");
            assert_eq!(health.figures(), [("Sức khỏe ổ", "Tốt".to_owned())]);
        }
        let silent = Health::default();
        assert_eq!(
            silent.figures(),
            [("Sức khỏe ổ", "Ổ không cho đọc".to_owned())]
        );
    }
}

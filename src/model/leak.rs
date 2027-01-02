//! Tìm app giữ tài nguyên tăng mãi trong 60 phút. Không gọi Windows nên thử được ở mọi hệ điều hành.
//!
//! Chia 60 phút thành 12 khoảng 5 phút và chỉ giữ số thấp nhất của mỗi khoảng, nên lúc tăng vọt rồi trả
//! lại không bị tính. App mới mở dùng nhiều dần rồi dừng cũng không bị tính, vì nửa sau phải còn tăng.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use super::{Key, Snapshot, text};

/// Khoảng cách giữa hai lần lấy mẫu.
pub const EVERY: Duration = Duration::from_secs(60);
/// Số mẫu trong một khoảng, và số khoảng phải theo dõi.
const SAMPLES: u32 = 5;
const SPANS: usize = 12;
/// Trong 11 bước giữa các khoảng, từng này bước phải tăng.
const RISING: usize = 10;
/// PID của nhân Windows; số của nó là của mọi driver cộng lại.
const KERNEL: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Memory,
    Handles,
    Threads,
}

/// Mức tăng nhỏ nhất đáng báo, cùng thứ tự với `numbers`.
const KINDS: [(Kind, u64); 3] = [
    (Kind::Memory, 100 << 20),
    (Kind::Handles, 500),
    (Kind::Threads, 50),
];

type Numbers = [u64; KINDS.len()];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leak {
    pub key: Key,
    /// Tên file exe.
    pub name: Arc<str>,
    pub kind: Kind,
    pub from: u64,
    pub to: u64,
}

impl Leak {
    /// Câu cho dòng trạng thái.
    pub fn text(&self) -> String {
        let (what, from, to) = match self.kind {
            Kind::Memory => ("bộ nhớ", text::memory(self.from), text::memory(self.to)),
            Kind::Handles => (
                "số handle (file, khóa đang mở)",
                text::whole(self.from),
                text::whole(self.to),
            ),
            Kind::Threads => ("số luồng", text::whole(self.from), text::whole(self.to)),
        };
        format!(
            "{} có dấu hiệu rò rỉ: {what} tăng mãi trong 1 giờ, từ {from} lên {to}",
            self.name
        )
    }
}

#[derive(Default)]
pub struct Tracker {
    /// Số thấp nhất của từng khoảng, khoảng cuối có thể chưa xong. Nhiều nhất `SPANS` khoảng.
    lows: HashMap<Key, Vec<Numbers>>,
    samples: u32,
    last: Option<Duration>,
    found: Vec<Leak>,
}

impl Tracker {
    /// Thêm một mẫu; `pace` là khoảng cách bình thường giữa hai mẫu. Trả về danh sách mới khi nó đổi.
    pub fn add(&mut self, snapshot: &Snapshot, pace: Duration) -> Option<Vec<Leak>> {
        let gap = self.last.map(|last| snapshot.at.saturating_sub(last));
        if gap.is_some_and(|gap| gap > pace * 3) {
            // Máy vừa ngủ dậy.
            *self = Self::default();
            self.last = Some(snapshot.at);
            return Some(Vec::new());
        }
        self.last = Some(snapshot.at);
        let is_new_span = self.samples.is_multiple_of(SAMPLES);
        self.samples = self.samples.wrapping_add(1);
        let is_span_done = self.samples.is_multiple_of(SAMPLES);
        let mut old = std::mem::take(&mut self.lows);
        for process in &snapshot.processes {
            if process.key.pid <= KERNEL {
                continue;
            }
            let now = [
                process.commit,
                process.handles.into(),
                process.threads.into(),
            ];
            let lows = match old.remove(&process.key) {
                Some(mut lows) => {
                    match lows.last_mut() {
                        Some(low) if !is_new_span => {
                            *low = std::array::from_fn(|at| low[at].min(now[at]));
                        }
                        _ => {
                            if lows.len() == SPANS {
                                lows.remove(0);
                            }
                            lows.push(now);
                        }
                    }
                    lows
                }
                // App vừa mở chưa nạp xong, nên chờ tới đầu khoảng sau.
                None if !is_new_span => continue,
                None => {
                    let mut lows = Vec::with_capacity(SPANS);
                    lows.push(now);
                    lows
                }
            };
            self.lows.insert(process.key, lows);
        }
        let found = match is_span_done {
            true => {
                let found = snapshot.processes.iter().filter_map(|process| {
                    let (kind, from, to) = judge(self.lows.get(&process.key)?)?;
                    Some(Leak {
                        key: process.key,
                        name: process.name.clone(),
                        kind,
                        from,
                        to,
                    })
                });
                found.collect()
            }
            // App đã đóng thì thôi báo ngay.
            false => {
                let mut found = self.found.clone();
                found.retain(|leak| self.lows.contains_key(&leak.key));
                found
            }
        };
        (found != self.found).then(|| {
            self.found.clone_from(&found);
            found
        })
    }
}

/// Loại tài nguyên tăng mãi đầu tiên, cùng số đầu và số cuối.
fn judge(lows: &[Numbers]) -> Option<(Kind, u64, u64)> {
    if lows.len() < SPANS {
        return None;
    }
    KINDS.iter().enumerate().find_map(|(at, &(kind, least))| {
        let (first, last) = (lows[0][at], lows[SPANS - 1][at]);
        let growth = last.checked_sub(first)?;
        let rising = lows.windows(2).filter(|pair| pair[1][at] > pair[0][at]);
        // Nửa sau góp ít nhất ba phần mười mức tăng thì mới là còn tăng.
        let late = last.saturating_sub(lows[SPANS / 2 - 1][at]);
        let is_leak = growth >= least
            && growth >= first / 4
            && rising.count() >= RISING
            && late * 10 >= growth * 3;
        is_leak.then_some((kind, first, last))
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::process;
    use super::*;

    const MB: u64 = 1 << 20;

    /// Chạy `minutes` mẫu, mỗi phút một mẫu. Trả về danh sách sau cùng và phút báo lần đầu.
    fn run(minutes: u64, numbers: impl Fn(u64) -> Option<Numbers>) -> (Vec<Leak>, Option<u64>) {
        let mut tracker = Tracker::default();
        let (mut now, mut first) = (Vec::new(), None);
        for minute in 0..minutes {
            let processes = numbers(minute).map(|[commit, handles, threads]| {
                let mut process = process(100, 7, "a.exe", 0);
                process.commit = commit;
                process.handles = handles as u32;
                process.threads = threads as u32;
                process
            });
            let snapshot = Snapshot {
                at: EVERY * minute as u32,
                processes: processes.into_iter().collect(),
            };
            if let Some(found) = tracker.add(&snapshot, EVERY) {
                if !found.is_empty() && first.is_none() {
                    first = Some(minute);
                }
                now = found;
            }
        }
        (now, first)
    }

    #[test]
    fn tang_mai_thi_bao_sau_mot_gio() {
        let (found, first) = run(70, |minute| Some([50 * MB, 200 + minute * 20, 5]));
        assert_eq!(first, Some(59));
        assert_eq!((found[0].kind, found[0].key.pid), (Kind::Handles, 100));
        let (found, _) = run(60, |minute| Some([300 * MB + minute * 4 * MB, 200, 5]));
        assert_eq!(found[0].kind, Kind::Memory);
        assert_eq!(
            found[0].text(),
            "a.exe có dấu hiệu rò rỉ: bộ nhớ tăng mãi trong 1 giờ, từ 300 MB lên 520 MB"
        );
        let (found, _) = run(60, |minute| Some([MB, 200, 5 + minute * 2]));
        assert_eq!(found[0].kind, Kind::Threads);
    }

    #[test]
    fn khong_bao_nham() {
        // Đứng yên, chưa đủ một giờ, tăng quá ít, tăng ít so với mức đang dùng.
        assert!(run(70, |_| Some([500 * MB, 900, 50])).0.is_empty());
        assert!(run(59, |m| Some([MB, 200 + m * 50, 5])).0.is_empty());
        assert!(run(70, |m| Some([MB, 200 + m * 5, 5])).0.is_empty());
        assert!(
            run(70, |m| Some([4000 * MB + m * 3 * MB, 200, 5]))
                .0
                .is_empty()
        );
        // Tăng vọt rồi trả lại, lên xuống theo việc đang làm.
        assert!(run(120, |m| Some([m % 20 * 50 * MB, 200, 5])).0.is_empty());
        // Nạp dần lúc đầu rồi dừng.
        assert!(
            run(70, |m| Some([m.min(25) * 20 * MB, 200, 5]))
                .0
                .is_empty()
        );
    }

    #[test]
    fn het_tang_hoac_dong_app_thi_thoi_bao() {
        let handles = |minute: u64| 200 + minute.min(65) * 30;
        let (found, first) = run(100, |minute| Some([MB, handles(minute), 5]));
        assert!(first.is_some() && found.is_empty());
        let (found, first) = run(62, |m| (m < 61).then_some([MB, handles(m), 5]));
        assert!(first == Some(59) && found.is_empty());
    }

    #[test]
    fn may_ngu_day_thi_do_lai() {
        let mut tracker = Tracker::default();
        for step in 0..70u32 {
            let mut process = process(100, 7, "a.exe", 0);
            process.handles = 200 + step * 30;
            // Ngủ một tiếng sau mẫu thứ 40.
            let asleep = if step > 40 { 60 } else { 0 };
            let snapshot = Snapshot {
                at: EVERY * (step + asleep),
                processes: vec![process],
            };
            let found = tracker.add(&snapshot, EVERY).unwrap_or_default();
            assert!(found.is_empty(), "mẫu {step}");
        }
    }
}

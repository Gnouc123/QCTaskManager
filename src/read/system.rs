//! Số liệu của cả máy: CPU, RAM, bộ nhớ cam kết, dung lượng ổ C, loại ổ đĩa.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW,
    OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_PROPERTY_QUERY, StorageDeviceSeekPenaltyProperty,
};
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    ALL_PROCESSOR_GROUPS, GetActiveProcessorCount, GetSystemTimes,
};
use windows::core::{HSTRING, Result};

use crate::model::CpuTimes;
use crate::model::performance::Memory;
use crate::win::handle::Handle;

/// Số luồng CPU, không bao giờ là 0.
pub fn threads() -> u32 {
    // SAFETY: hàm chỉ nhận một số.
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}

pub fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

pub fn cpu_times() -> Result<CpuTimes> {
    let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
    // SAFETY: ba biến cục bộ còn sống trong lúc gọi.
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }?;
    Ok(CpuTimes {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

pub fn memory() -> Result<Memory> {
    let mut status = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info = PERFORMANCE_INFORMATION {
        cb: size,
        ..Default::default()
    };
    // SAFETY: hai cấu trúc đã khai báo đúng kích thước và còn sống trong lúc gọi.
    unsafe {
        GlobalMemoryStatusEx(&mut status)?;
        GetPerformanceInfo(&mut info, size)?;
    }
    Ok(Memory {
        total: status.ullTotalPhys,
        free: status.ullAvailPhys,
        commit: (info.CommitTotal * info.PageSize) as u64,
        commit_limit: (info.CommitLimit * info.PageSize) as u64,
        paged_pool: (info.KernelPaged * info.PageSize) as u64,
        nonpaged_pool: (info.KernelNonpaged * info.PageSize) as u64,
        processes: info.ProcessCount,
        threads: info.ThreadCount,
        handles: info.HandleCount,
        cached: None,
        modified: None,
    })
}

/// Tổng và phần còn trống của ổ chứa Windows, tính bằng byte.
pub fn system_drive() -> Result<(u64, u64)> {
    let folder = crate::win::windows_folder().unwrap_or_else(|| r"C:\Windows".to_owned());
    let root = HSTRING::from(folder.get(..3).unwrap_or(r"C:\"));
    let (mut total, mut free) = (0, 0);
    // SAFETY: các biến cục bộ và chuỗi còn sống trong lúc gọi.
    unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), Some(&mut free)) }?;
    Ok((total, free))
}

/// Một ổ đĩa, mở với quyền truy cập 0: chỉ hỏi được thông tin, không đọc hay ghi được dữ liệu. Cách này
/// không cần quyền quản trị.
pub struct Drive(Handle);

impl Drive {
    /// `disk` là số N trong `PhysicalDriveN`.
    pub fn open(disk: u32) -> Result<Self> {
        let name = HSTRING::from(format!(r"\\.\PhysicalDrive{disk}"));
        // SAFETY: chuỗi còn sống trong lúc gọi; handle trả về được `Handle` giữ và đóng.
        let device = unsafe {
            CreateFileW(
                &name,
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES::default(),
                None,
            )
        }?;
        Ok(Self(Handle::new(device)))
    }

    /// Hỏi một thuộc tính. Trả về số byte nhận được.
    ///
    /// # Safety
    /// `question` phải có bố cục của `STORAGE_PROPERTY_QUERY`; `answer` phải chỉ gồm số.
    pub unsafe fn ask<Q, A>(&self, question: &Q, answer: &mut A) -> Result<u32> {
        // SAFETY: theo điều kiện của hàm này.
        unsafe { self.control(IOCTL_STORAGE_QUERY_PROPERTY, Some(question), answer) }
    }

    /// # Safety
    /// `code` phải là lệnh chỉ đọc, nhận `question` và trả về cấu trúc chỉ gồm số `answer`.
    pub unsafe fn control<Q, A>(
        &self,
        code: u32,
        question: Option<&Q>,
        answer: &mut A,
    ) -> Result<u32> {
        let mut size = 0;
        // SAFETY: hai cấu trúc còn sống và được truyền kèm đúng kích thước.
        unsafe {
            DeviceIoControl(
                self.0.get(),
                code,
                question.map(|question| (&raw const *question).cast()),
                question.map_or(0, |question| size_of_val(question) as u32),
                Some((&raw mut *answer).cast()),
                size_of_val(answer) as u32,
                Some(&mut size),
                None,
            )
        }?;
        Ok(size)
    }
}

/// `true` là HDD, `false` là SSD. Lỗi nghĩa là ổ không trả lời.
pub fn is_spinning(disk: u32) -> Result<bool> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut answer = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    // SAFETY: đúng kiểu câu hỏi và kết quả của thuộc tính này.
    unsafe { Drive::open(disk)?.ask(&query, &mut answer) }?;
    Ok(answer.IncursSeekPenalty != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_cua_may_hop_ly() {
        let memory = memory().unwrap();
        assert!(memory.free > 0 && memory.free < memory.total);
        assert!(memory.commit > 0 && memory.commit <= memory.commit_limit);
        let (total, free) = system_drive().unwrap();
        assert!(free > 0 && free < total);
        let times = cpu_times().unwrap();
        assert!(times.kernel >= times.idle && times.idle > 0);
    }
}

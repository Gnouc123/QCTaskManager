//! Đọc sức khỏe ổ đĩa. Chỉ gửi câu hỏi, không ghi gì xuống ổ.

use windows::Win32::Storage::Nvme::NVME_LOG_PAGE_HEALTH_INFO;
use windows::Win32::System::Ioctl::{
    IOCTL_STORAGE_PREDICT_FAILURE, NVMeDataTypeLogPage, PropertyStandardQuery, ProtocolTypeNvme,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PREDICT_FAILURE, STORAGE_PROTOCOL_DATA_DESCRIPTOR,
    STORAGE_PROTOCOL_SPECIFIC_DATA, StorageDeviceProperty, StorageDeviceProtocolSpecificProperty,
};
use windows::core::Result;

use super::system::Drive;
use crate::model::health::{Health, PAGE};

/// `disk` là số N trong `PhysicalDriveN`. Ổ không trả lời thì mọi số là `None`.
pub fn read(disk: u32) -> Health {
    let Ok(drive) = Drive::open(disk) else {
        return Health::default();
    };
    if let Some(page) = nvme(&drive) {
        return Health::of_nvme(&page);
    }
    match sata(&drive) {
        Ok(answer) => Health::of_sata(
            answer.PredictFailure != 0,
            &answer.VendorSpecific,
            &model(&drive).unwrap_or_default(),
        ),
        Err(_) => Health::default(),
    }
}

/// Câu hỏi `STORAGE_PROPERTY_QUERY` mà phần thêm là `STORAGE_PROTOCOL_SPECIFIC_DATA`.
#[repr(C)]
struct Question {
    property: i32,
    kind: i32,
    data: STORAGE_PROTOCOL_SPECIFIC_DATA,
}

#[repr(C)]
struct Answer {
    head: STORAGE_PROTOCOL_DATA_DESCRIPTOR,
    page: [u8; PAGE],
}

/// <https://learn.microsoft.com/windows/win32/fileio/working-with-nvme-devices>
fn nvme(drive: &Drive) -> Option<[u8; PAGE]> {
    const HEAD: u32 = size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() as u32;
    let question = Question {
        property: StorageDeviceProtocolSpecificProperty.0,
        kind: PropertyStandardQuery.0,
        data: STORAGE_PROTOCOL_SPECIFIC_DATA {
            ProtocolType: ProtocolTypeNvme,
            DataType: NVMeDataTypeLogPage.0 as u32,
            ProtocolDataRequestValue: NVME_LOG_PAGE_HEALTH_INFO.0 as u32,
            ProtocolDataOffset: HEAD,
            ProtocolDataLength: PAGE as u32,
            ..Default::default()
        },
    };
    let mut answer = Answer {
        head: STORAGE_PROTOCOL_DATA_DESCRIPTOR::default(),
        page: [0; PAGE],
    };
    // SAFETY: hai cấu trúc chỉ gồm số, mọi giá trị đều hợp lệ.
    let size = unsafe { drive.ask(&question, &mut answer) }.ok()?;
    let data = &answer.head.ProtocolSpecificData;
    let is_whole = size as usize == size_of::<Answer>()
        && data.ProtocolDataOffset == HEAD
        && data.ProtocolDataLength as usize >= PAGE;
    // Ổ không có phần này có thể trả về toàn số 0; nhiệt độ 0 độ K là không thể.
    let has_data = answer.page.iter().any(|byte| *byte != 0);
    (is_whole && has_data).then_some(answer.page)
}

/// <https://learn.microsoft.com/windows-hardware/drivers/ddi/ntddstor/ni-ntddstor-ioctl_storage_predict_failure>
fn sata(drive: &Drive) -> Result<STORAGE_PREDICT_FAILURE> {
    let mut answer = STORAGE_PREDICT_FAILURE::default();
    // SAFETY: lệnh này không nhận gì; cấu trúc nhận kết quả chỉ gồm số.
    unsafe { drive.control(IOCTL_STORAGE_PREDICT_FAILURE, None::<&()>, &mut answer) }?;
    Ok(answer)
}

/// Tên ổ, như `Samsung SSD 860 EVO 250GB`.
fn model(drive: &Drive) -> Option<String> {
    #[repr(C)]
    struct Named {
        head: STORAGE_DEVICE_DESCRIPTOR,
        rest: [u8; 1024],
    }
    let question = [StorageDeviceProperty.0, PropertyStandardQuery.0, 0];
    let mut answer = Named {
        head: STORAGE_DEVICE_DESCRIPTOR::default(),
        rest: [0; 1024],
    };
    // SAFETY: câu hỏi cùng bố cục với STORAGE_PROPERTY_QUERY; kết quả chỉ gồm số.
    let size = unsafe { drive.ask(&question, &mut answer) }.ok()? as usize;
    // SAFETY: đọc lại chính biến cục bộ này như một dãy byte.
    let bytes =
        unsafe { std::slice::from_raw_parts((&raw const answer).cast::<u8>(), size_of::<Named>()) };
    let text = |at: u32| {
        let text = bytes.get(at as usize..size).filter(|_| at != 0)?;
        let end = text.iter().position(|byte| *byte == 0)?;
        Some(String::from_utf8_lossy(&text[..end]).trim().to_owned())
    };
    let maker = text(answer.head.VendorIdOffset).unwrap_or_default();
    let product = text(answer.head.ProductIdOffset)?;
    Some(format!("{maker} {product}").trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hoi_duoc_ma_khong_hong() {
        // Ổ của máy ảo thường không có số sức khỏe: phải ra "không đọc được", không phải số 0.
        let health = read(0);
        println!(
            "{:?} {health:?}",
            Drive::open(0).ok().and_then(|drive| model(&drive))
        );
        assert!(health.is_failing.is_some() || health == Health::default());
        assert_eq!(read(200), Health::default());
    }
}

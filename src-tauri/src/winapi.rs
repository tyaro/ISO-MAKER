use std::fs::OpenOptions;
use std::io::Seek;
use std::os::windows::fs::OpenOptionsExt;

use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

// GetDriveTypeW の戻り値: 5 = DRIVE_CDROM
const DRIVE_TYPE_CDROM: u32 = 5;

use crate::types::OpticalDrive;

const FILE_SHARE_READ: u32 = 0x00000001;
const FILE_SHARE_WRITE: u32 = 0x00000002;
const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x08000000;

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// ドライブレターのラベルを Win32 API で取得する。
/// ドライブが空・エラーの場合は None を返す。
pub(crate) fn get_volume_label_impl(drive_letter: &str) -> Option<String> {
    let root = format!("{}\\", drive_letter);
    let root_wide = to_wide_null(&root);
    let mut name_buf = vec![0u16; 256];

    let result = unsafe {
        GetVolumeInformationW(
            PCWSTR(root_wide.as_ptr()),
            Some(&mut name_buf),
            None,
            None,
            None,
            None,
        )
    };

    if result.is_err() {
        return None;
    }

    let end = name_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(name_buf.len());
    let name = String::from_utf16_lossy(&name_buf[..end]);
    if name.is_empty() { None } else { Some(name) }
}

/// ドライブが光学ドライブ (CD/DVD/BD) かどうかを返す。
pub(crate) fn is_optical_drive_impl(drive_letter: &str) -> bool {
    let root = format!("{}\\", drive_letter);
    let root_wide = to_wide_null(&root);
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(root_wide.as_ptr())) };
    drive_type == DRIVE_TYPE_CDROM
}

/// 光学ドライブのメディア容量をバイト単位で返す。
/// メディア未挿入やエラーの場合は None を返す。
pub(crate) fn optical_drive_size_bytes_impl(drive_letter: &str) -> Option<u64> {
    // まずは論理ボリュームサイズを優先（進捗表示の実感値に近い）
    let root = format!("{}\\", drive_letter);
    let root_wide = to_wide_null(&root);
    let mut total_number_of_bytes: u64 = 0;
    let free_space_query = unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(root_wide.as_ptr()),
            None,
            Some(&mut total_number_of_bytes),
            None,
        )
    };
    if free_space_query.is_ok() && total_number_of_bytes > 0 {
        return Some(total_number_of_bytes);
    }

    // フォールバック: 物理デバイスの終端位置
    let device_path = format!(r"\\.\{}", drive_letter);
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(&device_path)
        .ok()?;
    file.seek(std::io::SeekFrom::End(0)).ok()
}

/// システム上の全光学ドライブを列挙して返す。
pub(crate) fn list_optical_drives_impl() -> Result<Vec<OpticalDrive>, String> {
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();

    for i in 0u32..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_wide = to_wide_null(&root);

        let drive_type = unsafe { GetDriveTypeW(PCWSTR(root_wide.as_ptr())) };
        if drive_type != DRIVE_TYPE_CDROM {
            continue;
        }

        let drive_letter = format!("{}:", letter);
        let volume_name = get_volume_label_impl(&drive_letter);
        drives.push(OpticalDrive { drive_letter, volume_name });
    }

    Ok(drives)
}

/// 光学ドライブデバイスを読み取り専用で開く。
pub(crate) fn open_optical_device(drive_letter: &str) -> Result<std::fs::File, String> {
    let device_path = format!(r"\\.\{}", drive_letter);
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN)
        .open(&device_path)
        .map_err(|e| {
            format!(
                "光学ドライブを開けませんでした: {device_path} ({e})。他アプリが占有していないか確認してください。"
            )
        })
}

use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows::core::PCWSTR;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetHidGuid, HidD_GetPreparsedData,
    HidP_GetCaps, HIDD_ATTRIBUTES, HIDP_CAPS, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};

pub const SYNC_LIGHT_VID: u16 = 0x1A86;
pub const SYNC_LIGHT_PID: u16 = 0xFE07;

#[derive(Debug, Clone)]
pub struct HidDeviceCandidate {
    pub device_path: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub output_report_length: usize,
    pub input_report_length: usize,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn enumerate_sync_light_devices() -> Vec<HidDeviceCandidate> {
    let mut results = Vec::new();
    unsafe {
        let hid_guid = HidD_GetHidGuid();
        let Ok(info_set) = SetupDiGetClassDevsW(
            Some(&hid_guid),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) else {
            return results;
        };

        let mut index = 0u32;
        loop {
            let mut if_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };

            if SetupDiEnumDeviceInterfaces(info_set, None, &hid_guid, index, &mut if_data).is_err()
            {
                break;
            }
            index += 1;

            let mut required_size = 0u32;
            let _ = SetupDiGetDeviceInterfaceDetailW(
                info_set,
                &if_data,
                None,
                0,
                Some(&mut required_size),
                None,
            );
            if required_size == 0 {
                continue;
            }

            let mut detail_buf = vec![0u8; required_size as usize];
            let detail_ptr = detail_buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail_ptr).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

            if SetupDiGetDeviceInterfaceDetailW(
                info_set,
                &if_data,
                Some(detail_ptr),
                required_size,
                None,
                None,
            )
            .is_err()
            {
                continue;
            }

            // DevicePath starts at offset 4 (right after cbSize: u32)
            let path_ptr = detail_buf.as_ptr().add(4) as *const u16;
            let max_wchars = (required_size as usize).saturating_sub(4) / 2;
            let mut len = 0;
            while len < max_wchars && *path_ptr.add(len) != 0 {
                len += 1;
            }
            let path = String::from_utf16_lossy(std::slice::from_raw_parts(path_ptr, len));
            if path.is_empty() {
                continue;
            }

            let lower = path.to_ascii_lowercase();
            if !lower.contains("vid_1a86") || !lower.contains("pid_fe07") || lower.contains("mi_01")
            {
                continue;
            }

            let wide_path = to_wide_null(&path);
            let Ok(handle) = CreateFileW(
                PCWSTR(wide_path.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            ) else {
                continue;
            };
            if handle == INVALID_HANDLE_VALUE {
                continue;
            }

            let mut attrs = HIDD_ATTRIBUTES {
                Size: size_of::<HIDD_ATTRIBUTES>() as u32,
                ..Default::default()
            };
            let ok_attr = HidD_GetAttributes(handle, &mut attrs).as_bool();
            if ok_attr && attrs.VendorID == SYNC_LIGHT_VID && attrs.ProductID == SYNC_LIGHT_PID {
                let mut out_len = 65usize;
                let mut in_len = 65usize;
                let mut ppd = PHIDP_PREPARSED_DATA(0);
                if HidD_GetPreparsedData(handle, &mut ppd).as_bool() {
                    let mut caps = HIDP_CAPS::default();
                    if HidP_GetCaps(ppd, &mut caps).is_ok() {
                        if caps.OutputReportByteLength > 0 {
                            out_len = caps.OutputReportByteLength as usize;
                        }
                        if caps.InputReportByteLength > 0 {
                            in_len = caps.InputReportByteLength as usize;
                        }
                    }
                    let _ = HidD_FreePreparsedData(ppd);
                }

                results.push(HidDeviceCandidate {
                    device_path: path,
                    vendor_id: attrs.VendorID,
                    product_id: attrs.ProductID,
                    output_report_length: out_len,
                    input_report_length: in_len,
                });
            }

            let _ = CloseHandle(handle);
        }

        let _ = SetupDiDestroyDeviceInfoList(info_set);
    }
    let _ = null_mut::<u8>();
    results
}

pub fn open_device_overlapped(device_path: &str) -> Option<HANDLE> {
    let wide = to_wide_null(device_path);
    unsafe {
        let handle = CreateFileW(
            PCWSTR(wide.as_ptr()),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            None,
        )
        .ok()?;
        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            None
        } else {
            Some(handle)
        }
    }
}

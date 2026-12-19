use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

use crate::models::AppInfo;

const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const LEGACY_APP_NAME: &str = "SyncLightLite";

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn read_reg_string(hkey: HKEY, name: &str) -> Option<String> {
    let wide_name = to_wide_null(name);
    let mut data_len = 0u32;
    unsafe {
        if RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut data_len),
        )
        .is_err()
            || data_len == 0
        {
            return None;
        }
        let mut buf = vec![0u8; data_len as usize];
        if RegQueryValueExW(
            hkey,
            PCWSTR(wide_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut data_len),
        )
        .is_err()
        {
            return None;
        }
        let u16s: Vec<u16> = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .take_while(|&v| v != 0)
            .collect();
        let s = String::from_utf16_lossy(&u16s);
        if s.trim().is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

fn write_reg_string(hkey: HKEY, name: &str, value: &str) {
    let wide_name = to_wide_null(name);
    let wide_val = to_wide_null(value);
    let bytes =
        unsafe { std::slice::from_raw_parts(wide_val.as_ptr() as *const u8, wide_val.len() * 2) };
    unsafe {
        let _ = RegSetValueExW(hkey, PCWSTR(wide_name.as_ptr()), 0, REG_SZ, Some(bytes));
    }
}

fn delete_reg_value(hkey: HKEY, name: &str) {
    let wide_name = to_wide_null(name);
    unsafe {
        let _ = RegDeleteValueW(hkey, PCWSTR(wide_name.as_ptr()));
    }
}

pub fn is_enabled() -> bool {
    let wide_path = to_wide_null(RUN_KEY_PATH);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_path.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let has = read_reg_string(hkey, AppInfo::APP_NAME).is_some();
        let _ = RegCloseKey(hkey);
        has
    }
}

pub fn migrate_legacy_if_needed() {
    let wide_path = to_wide_null(RUN_KEY_PATH);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_path.as_ptr()),
            0,
            KEY_READ | KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }
        let has_current = read_reg_string(hkey, AppInfo::APP_NAME).is_some();
        let has_legacy = read_reg_string(hkey, LEGACY_APP_NAME).is_some();
        if !has_current && has_legacy {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --minimized", exe.display());
                write_reg_string(hkey, AppInfo::APP_NAME, &cmd);
                delete_reg_value(hkey, LEGACY_APP_NAME);
            }
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn set_enabled(enable: bool) {
    let wide_path = to_wide_null(RUN_KEY_PATH);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_path.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --minimized", exe.display());
                write_reg_string(hkey, AppInfo::APP_NAME, &cmd);
            }
        } else {
            delete_reg_value(hkey, AppInfo::APP_NAME);
        }
        delete_reg_value(hkey, LEGACY_APP_NAME);
        let _ = RegCloseKey(hkey);
    }
}

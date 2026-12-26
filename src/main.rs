#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod engine;
mod hardware;
mod ipc;
mod models;
mod system;
mod ui;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

use crate::engine::LightEngine;
use crate::models::{AppConfig, AppInfo};
use crate::system::{daemon_host, startup};

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn parse_ui_port(args: &[String]) -> Option<u16> {
    let idx = args.iter().position(|a| a.eq_ignore_ascii_case("--ui"))?;
    args.get(idx + 1)?.parse::<u16>().ok()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // On-demand egui UI child process (skips single-instance mutex)
    if let Some(port) = parse_ui_port(&args) {
        let _ = ui::run_ui(port);
        return;
    }

    let flag_minimized = args.iter().any(|a| a.eq_ignore_ascii_case("--minimized"));

    // Single-instance Mutex for daemon
    let mutex_name = to_wide_null("SyncRimLite_SingleInstance_Mutex");
    let mutex_handle = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr())).ok() };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !flag_minimized && ipc::notify_existing_instance_show_ui() {
            if let Some(h) = mutex_handle {
                unsafe {
                    let _ = CloseHandle(h);
                }
            }
            return;
        }
        if !flag_minimized {
            let msg = to_wide_null(&format!(
                "{} is already running in the system tray.",
                AppInfo::APP_NAME
            ));
            let title = to_wide_null(&AppInfo::name_with_version());
            unsafe {
                MessageBoxW(
                    None,
                    PCWSTR(msg.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
        }
        if let Some(h) = mutex_handle {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
        return;
    }

    startup::migrate_legacy_if_needed();

    let config = AppConfig::load();
    let start_minimized = config.start_minimized || flag_minimized;
    let enable_hotkeys = config.enable_hotkeys;

    let engine = LightEngine::new(config);
    engine.start();

    daemon_host::run_daemon(Arc::clone(&engine), enable_hotkeys, !start_minimized);

    engine.stop_and_turn_off();
    ipc::remove_port_file();
    if let Some(h) = mutex_handle {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

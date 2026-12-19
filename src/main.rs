#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod engine;
mod hardware;
mod ipc;
mod models;
mod system;
mod ui;

use std::ffi::OsStr;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::sync::Arc;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

use crate::capture::DxgiScreenCapturer;
use crate::engine::LightEngine;
use crate::hardware::{enumerate_sync_light_devices, SyncLightProtocol};
use crate::models::{AppConfig, AppInfo, RgbColor};
use crate::system::{daemon_host, startup};

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn attach_parent_console_if_available() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

fn current_ram_mb() -> f64 {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS {
            cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb).is_ok() {
            pmc.WorkingSetSize as f64 / (1024.0 * 1024.0)
        } else {
            0.0
        }
    }
}

fn run_self_test() {
    println!("APP={}", AppInfo::name_with_version());
    let devices = enumerate_sync_light_devices();
    println!("HID_COUNT={}", devices.len());
    for d in &devices {
        println!(
            "HID_DEV=VID:{:04X} PID:{:04X} OutLen:{} InLen:{} Path:{}",
            d.vendor_id, d.product_id, d.output_report_length, d.input_report_length, d.device_path
        );
    }

    let mut dxgi = DxgiScreenCapturer::new();
    dxgi.ensure_initialized(0);
    println!("DXGI_OK={}", dxgi.using_dxgi());

    let proto = SyncLightProtocol::new();
    let test_leds = [RgbColor::new(255, 150, 0); 65];
    let pkt = proto.build_sync_screen_frame(&test_leds, true);
    let hex: String = pkt.iter().map(|b| format!("{b:02X}")).collect();
    println!("PROTO_LEN={} HEX={}", pkt.len(), hex);
    println!("RAM_MB={:.1}", current_ram_mb());
}

fn parse_ui_port(args: &[String]) -> Option<u16> {
    let idx = args.iter().position(|a| a.eq_ignore_ascii_case("--ui"))?;
    args.get(idx + 1)?.parse::<u16>().ok()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--version") || a.eq_ignore_ascii_case("-v"))
    {
        attach_parent_console_if_available();
        println!("{}", AppInfo::name_with_version());
        return;
    }

    if args.iter().any(|a| a.eq_ignore_ascii_case("--self-test")) {
        attach_parent_console_if_available();
        run_self_test();
        return;
    }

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

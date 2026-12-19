use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, POWERBROADCAST_SETTING,
};
use windows::Win32::System::RemoteDesktop::{
    WTSRegisterSessionNotification, WTSUnRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    GetWindowLongPtrW, PostMessageW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetWindowLongPtrW, ShowWindow, TranslateMessage, CW_USEDEFAULT, GWLP_USERDATA, MSG,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE,
    REGISTER_NOTIFICATION_FLAGS, SW_RESTORE, SW_SHOW, WINDOW_EX_STYLE, WM_HOTKEY,
    WM_POWERBROADCAST, WM_USER, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED, WTS_SESSION_LOCK,
    WTS_SESSION_UNLOCK,
};

use crate::engine::LightEngine;
use crate::ipc::{self, IpcServer};
use crate::models::{AppInfo, LightMode};
use crate::ui::tray::create_icon_rgba;

const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6FE69556_704A_47A0_8F24_C28D936FDA47);

const ID_TOGGLE_POWER: i32 = 9001;
const ID_TOGGLE_SCREEN_SYNC: i32 = 9002;
const ID_TOGGLE_AUDIO: i32 = 9003;

const WM_APP_SET_HOTKEYS: u32 = WM_USER + 10;
const WM_APP_SHOW_UI: u32 = WM_USER + 11;
const WM_APP_TOGGLE_UI: u32 = WM_USER + 12;
const WM_APP_EXIT: u32 = WM_USER + 13;

struct DaemonState {
    engine: Arc<LightEngine>,
    hotkeys_registered: bool,
    session_locked: bool,
    display_off: bool,
    system_suspended: bool,
    ipc_port: u16,
    ui_child: Option<Child>,
    ui_close_requested: Arc<AtomicBool>,
}

impl DaemonState {
    fn emit_sleep(&self) {
        self.engine
            .set_sleeping(self.session_locked || self.display_off || self.system_suspended);
    }

    fn set_hotkeys(&mut self, hwnd: HWND, enabled: bool) {
        unsafe {
            if self.hotkeys_registered {
                let _ = UnregisterHotKey(hwnd, ID_TOGGLE_POWER);
                let _ = UnregisterHotKey(hwnd, ID_TOGGLE_SCREEN_SYNC);
                let _ = UnregisterHotKey(hwnd, ID_TOGGLE_AUDIO);
                self.hotkeys_registered = false;
            }
            if enabled {
                let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
                let _ = RegisterHotKey(hwnd, ID_TOGGLE_POWER, mods, b'L' as u32);
                let _ = RegisterHotKey(hwnd, ID_TOGGLE_SCREEN_SYNC, mods, b'S' as u32);
                let _ = RegisterHotKey(hwnd, ID_TOGGLE_AUDIO, mods, b'A' as u32);
                self.hotkeys_registered = true;
            }
        }
    }

    fn is_ui_alive(&mut self) -> bool {
        if let Some(child) = self.ui_child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                _ => {
                    self.ui_child = None;
                }
            }
        }
        false
    }

    fn show_or_focus_ui(&mut self) {
        if self.is_ui_alive() {
            self.ui_close_requested.store(false, Ordering::Release);
            let title = to_wide_null(&AppInfo::name_with_version());
            unsafe {
                if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
                    if !hwnd.is_invalid() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = ShowWindow(hwnd, SW_SHOW);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
            return;
        }

        if self.ipc_port == 0 {
            return;
        }
        self.ui_close_requested.store(false, Ordering::Release);
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(child) = Command::new(exe)
                .args(["--ui", &self.ipc_port.to_string()])
                .spawn()
            {
                self.ui_child = Some(child);
            }
        }
    }

    fn toggle_ui(&mut self) {
        if self.is_ui_alive() {
            self.ui_close_requested.store(true, Ordering::Release);
        } else {
            self.show_or_focus_ui();
        }
    }

    fn shutdown_ui(&mut self) {
        self.ui_close_requested.store(true, Ordering::Release);
        if let Some(mut child) = self.ui_child.take() {
            let start = Instant::now();
            while start.elapsed() < Duration::from_millis(250) {
                match child.try_wait() {
                    Ok(Some(_)) => return,
                    Ok(None) => thread::sleep(Duration::from_millis(20)),
                    Err(_) => return,
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn post_msg(hwnd_raw: isize, msg: u32, wparam: usize) {
    if hwnd_raw != 0 {
        unsafe {
            let _ = PostMessageW(HWND(hwnd_raw as *mut _), msg, WPARAM(wparam), LPARAM(0));
        }
    }
}

pub fn run_daemon(engine: Arc<LightEngine>, enable_hotkeys: bool, open_ui_on_start: bool) {
    unsafe {
        let class_name = to_wide_null("SyncRimLite_Daemon_Class");
        let hinstance = GetModuleHandleW(None).unwrap_or_default();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_OVERLAPPED,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        ) else {
            return;
        };

        let hwnd_raw = hwnd.0 as isize;
        let ui_close_requested = Arc::new(AtomicBool::new(false));

        let ipc_server = IpcServer::start(
            Arc::clone(&engine),
            move |enabled| post_msg(hwnd_raw, WM_APP_SET_HOTKEYS, usize::from(enabled)),
            move || post_msg(hwnd_raw, WM_APP_SHOW_UI, 0),
            Arc::clone(&ui_close_requested),
        )
        .ok();
        let ipc_port = ipc_server.as_ref().map(|s| s.port()).unwrap_or(0);

        let state = Box::new(DaemonState {
            engine: Arc::clone(&engine),
            hotkeys_registered: false,
            session_locked: false,
            display_off: false,
            system_suspended: false,
            ipc_port,
            ui_child: None,
            ui_close_requested,
        });
        let state_ptr = Box::into_raw(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);

        (*state_ptr).set_hotkeys(hwnd, enable_hotkeys);

        let power_notify = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_CONSOLE_DISPLAY_STATE,
            REGISTER_NOTIFICATION_FLAGS(0),
        )
        .ok();
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);

        // Keep tray icon alive on the main thread for the entire GetMessageW loop
        let _tray = create_tray_icon(hwnd_raw, Arc::clone(&engine));

        if open_ui_on_start {
            (*state_ptr).show_or_focus_ui();
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        (*state_ptr).shutdown_ui();
        drop(_tray);
        ipc::remove_port_file();

        let _ = WTSUnRegisterSessionNotification(hwnd);
        if let Some(h) = power_notify {
            let _ = UnregisterPowerSettingNotification(h);
        }
        (*state_ptr).set_hotkeys(hwnd, false);
        let _ = DestroyWindow(hwnd);
        drop(Box::from_raw(state_ptr));
    }
}

fn create_tray_icon(hwnd_raw: isize, engine: Arc<LightEngine>) -> Option<tray_icon::TrayIcon> {
    let menu = Menu::new();
    let item_toggle = MenuItem::new("Show / Hide SyncRimLite", true, None);
    let item_screen = MenuItem::new("Screen Sync", true, None);
    let item_static = MenuItem::new("Static Color", true, None);
    let item_effect = MenuItem::new("Effects", true, None);
    let item_audio = MenuItem::new("Audio Reactive", true, None);
    let item_off = MenuItem::new("Lights Off", true, None);
    let item_exit = MenuItem::new("Exit", true, None);

    let id_toggle: MenuId = item_toggle.id().clone();
    let id_screen: MenuId = item_screen.id().clone();
    let id_static: MenuId = item_static.id().clone();
    let id_effect: MenuId = item_effect.id().clone();
    let id_audio: MenuId = item_audio.id().clone();
    let id_off: MenuId = item_off.id().clone();
    let id_exit: MenuId = item_exit.id().clone();

    let _ = menu.append(&item_toggle);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_screen);
    let _ = menu.append(&item_static);
    let _ = menu.append(&item_effect);
    let _ = menu.append(&item_audio);
    let _ = menu.append(&item_off);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&item_exit);

    let (rgba, w, h) = create_icon_rgba();
    let icon = Icon::from_rgba(rgba, w, h).ok()?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(AppInfo::name_with_version())
        .with_icon(icon)
        .build()
        .ok()?;

    thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        while let Ok(ev) = menu_rx.recv() {
            if ev.id == id_toggle {
                post_msg(hwnd_raw, WM_APP_TOGGLE_UI, 0);
            } else if ev.id == id_screen {
                engine.update_config(|c| c.mode = LightMode::ScreenSync, true, false);
            } else if ev.id == id_static {
                engine.update_config(|c| c.mode = LightMode::StaticColor, true, false);
            } else if ev.id == id_effect {
                engine.update_config(|c| c.mode = LightMode::Effect, true, false);
            } else if ev.id == id_audio {
                engine.update_config(|c| c.mode = LightMode::AudioReactive, true, false);
            } else if ev.id == id_off {
                engine.update_config(|c| c.mode = LightMode::Off, true, false);
            } else if ev.id == id_exit {
                post_msg(hwnd_raw, WM_APP_EXIT, 0);
            }
        }
    });

    thread::spawn(move || {
        let icon_rx = TrayIconEvent::receiver();
        while let Ok(ev) = icon_rx.recv() {
            match ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => {
                    post_msg(hwnd_raw, WM_APP_TOGGLE_UI, 0);
                }
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    post_msg(hwnd_raw, WM_APP_SHOW_UI, 0);
                }
                _ => {}
            }
        }
    });

    Some(tray)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut DaemonState;
    if !ptr.is_null() {
        let state = &mut *ptr;
        match msg {
            WM_HOTKEY => {
                let id = wparam.0 as i32;
                if id == ID_TOGGLE_POWER {
                    state.engine.toggle_power();
                } else if id == ID_TOGGLE_SCREEN_SYNC {
                    state.engine.toggle_screen_sync();
                } else if id == ID_TOGGLE_AUDIO {
                    state.engine.toggle_audio_reactive();
                }
                return LRESULT(0);
            }
            WM_POWERBROADCAST => {
                let event = wparam.0 as u32;
                if event == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
                    let setting = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                    if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                        state.display_off = setting.Data[0] == 0;
                        state.emit_sleep();
                    }
                } else if event == PBT_APMSUSPEND {
                    state.system_suspended = true;
                    state.emit_sleep();
                } else if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
                    state.system_suspended = false;
                    state.display_off = false;
                    state.emit_sleep();
                }
                return LRESULT(1);
            }
            WM_WTSSESSION_CHANGE => {
                let reason = wparam.0 as u32;
                if reason == WTS_SESSION_LOCK {
                    state.session_locked = true;
                    state.emit_sleep();
                } else if reason == WTS_SESSION_UNLOCK {
                    state.session_locked = false;
                    state.emit_sleep();
                }
                return LRESULT(0);
            }
            WM_APP_SET_HOTKEYS => {
                state.set_hotkeys(hwnd, wparam.0 != 0);
                return LRESULT(0);
            }
            WM_APP_SHOW_UI => {
                state.show_or_focus_ui();
                return LRESULT(0);
            }
            WM_APP_TOGGLE_UI => {
                state.toggle_ui();
                return LRESULT(0);
            }
            WM_APP_EXIT => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::engine::LightEngine;
use crate::models::{AppConfig, AppInfo};
use crate::system::startup;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiStateSnapshot {
    pub config: AppConfig,
    pub connected: bool,
    pub firmware_version: Option<String>,
    pub preview_leds: Vec<[u8; 3]>,
    pub fps: f64,
    pub sleeping: bool,
    pub schedule_off: bool,
    pub using_dxgi: bool,
    pub run_at_startup: bool,
    pub should_close_ui: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum IpcRequest {
    GetState,
    UpdateConfig {
        config: AppConfig,
        reset_schedule_check: bool,
    },
    TogglePower,
    SetRunAtStartup(bool),
    ShowUi,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum IpcResponse {
    State(UiStateSnapshot),
    Ok,
}

fn port_file_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(AppInfo::APP_NAME).join(".ipc_port"))
}

pub fn write_port_file(port: u16) {
    if let Some(path) = port_file_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, port.to_string());
    }
}

pub fn read_port_file() -> Option<u16> {
    let path = port_file_path()?;
    fs::read_to_string(path).ok()?.trim().parse::<u16>().ok()
}

pub fn remove_port_file() {
    if let Some(path) = port_file_path() {
        let _ = fs::remove_file(path);
    }
}

pub fn notify_existing_instance_show_ui() -> bool {
    let Some(port) = read_port_file() else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    let Ok(mut line) = serde_json::to_string(&IpcRequest::ShowUi) else {
        return false;
    };
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let mut reader = BufReader::new(stream);
    let mut resp = String::new();
    reader.read_line(&mut resp).is_ok()
}

pub struct IpcServer {
    port: u16,
}

impl IpcServer {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn start<FH, FS>(
        engine: Arc<LightEngine>,
        on_hotkeys_changed: FH,
        on_show_ui: FS,
        ui_close_requested: Arc<AtomicBool>,
    ) -> std::io::Result<Self>
    where
        FH: Fn(bool) + Send + Sync + 'static,
        FS: Fn() + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        write_port_file(port);

        let on_hotkeys = Arc::new(on_hotkeys_changed);
        let on_show = Arc::new(on_show_ui);

        thread::spawn(move || {
            for incoming in listener.incoming() {
                let Ok(stream) = incoming else {
                    continue;
                };
                let eng = Arc::clone(&engine);
                let hk = Arc::clone(&on_hotkeys);
                let show = Arc::clone(&on_show);
                let close_flag = Arc::clone(&ui_close_requested);
                thread::spawn(move || {
                    handle_client(stream, eng, hk, show, close_flag);
                });
            }
        });

        Ok(Self { port })
    }
}

fn handle_client(
    stream: TcpStream,
    engine: Arc<LightEngine>,
    on_hotkeys_changed: Arc<dyn Fn(bool) + Send + Sync>,
    on_show_ui: Arc<dyn Fn() + Send + Sync>,
    ui_close_requested: Arc<AtomicBool>,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let Ok(writer_stream) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut writer = writer_stream;
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let Ok(req) = serde_json::from_str::<IpcRequest>(line.trim()) else {
                    continue;
                };
                let resp = match req {
                    IpcRequest::GetState => {
                        let preview_leds = engine
                            .copy_preview_colors()
                            .into_iter()
                            .map(|c| [c.r, c.g, c.b])
                            .collect();
                        let snap = UiStateSnapshot {
                            config: engine.get_config(),
                            connected: engine.is_connected(),
                            firmware_version: engine.device_info().map(|d| d.firmware_version),
                            preview_leds,
                            fps: engine.current_fps(),
                            sleeping: engine.is_sleeping(),
                            schedule_off: engine.is_schedule_off(),
                            using_dxgi: engine.using_dxgi(),
                            run_at_startup: startup::is_enabled(),
                            should_close_ui: ui_close_requested.load(Ordering::Acquire),
                        };
                        IpcResponse::State(snap)
                    }
                    IpcRequest::UpdateConfig {
                        config,
                        reset_schedule_check,
                    } => {
                        let hotkeys = config.enable_hotkeys;
                        engine.update_config(|c| *c = config.clone(), true, reset_schedule_check);
                        on_hotkeys_changed(hotkeys);
                        IpcResponse::Ok
                    }
                    IpcRequest::TogglePower => {
                        engine.toggle_power();
                        IpcResponse::Ok
                    }
                    IpcRequest::SetRunAtStartup(enable) => {
                        startup::set_enabled(enable);
                        engine.update_config(|c| c.run_at_startup = enable, true, false);
                        IpcResponse::Ok
                    }
                    IpcRequest::ShowUi => {
                        on_show_ui();
                        IpcResponse::Ok
                    }
                };

                let Ok(mut out) = serde_json::to_string(&resp) else {
                    break;
                };
                out.push('\n');
                if writer.write_all(out.as_bytes()).is_err() {
                    break;
                }
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
}

pub struct IpcClient {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl IpcClient {
    pub fn connect(port: u16) -> Option<Self> {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500)).ok()?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
        let writer = stream.try_clone().ok()?;
        let reader = BufReader::new(stream);
        Some(Self { reader, writer })
    }

    fn send(&mut self, req: &IpcRequest) -> Option<IpcResponse> {
        let mut line = serde_json::to_string(req).ok()?;
        line.push('\n');
        self.writer.write_all(line.as_bytes()).ok()?;

        let mut resp = String::new();
        let n = self.reader.read_line(&mut resp).ok()?;
        if n == 0 {
            return None;
        }
        serde_json::from_str::<IpcResponse>(resp.trim()).ok()
    }

    pub fn get_state(&mut self) -> Option<UiStateSnapshot> {
        match self.send(&IpcRequest::GetState)? {
            IpcResponse::State(snap) => Some(snap),
            IpcResponse::Ok => None,
        }
    }

    pub fn update_config(&mut self, config: &AppConfig, reset_schedule_check: bool) -> bool {
        matches!(
            self.send(&IpcRequest::UpdateConfig {
                config: config.clone(),
                reset_schedule_check,
            }),
            Some(IpcResponse::Ok)
        )
    }

    pub fn toggle_power(&mut self) -> bool {
        matches!(self.send(&IpcRequest::TogglePower), Some(IpcResponse::Ok))
    }

    pub fn set_run_at_startup(&mut self, enable: bool) -> bool {
        matches!(
            self.send(&IpcRequest::SetRunAtStartup(enable)),
            Some(IpcResponse::Ok)
        )
    }
}

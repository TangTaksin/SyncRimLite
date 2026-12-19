use std::mem::size_of;
use std::ptr::null_mut;

use windows::core::Interface;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput, IDXGIOutput1,
    IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT,
    DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EnumDisplayMonitors, GetDC, GetDIBits, GetMonitorInfoW, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HMONITOR, MONITORINFO, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFrameResult {
    NewFrame,
    NoChange,
    Failed,
}

#[derive(Debug, Clone)]
struct MonitorRect {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    primary: bool,
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorRect>);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmonitor, &mut info).as_bool() {
        let r = info.rcMonitor;
        list.push(MonitorRect {
            left: r.left,
            top: r.top,
            width: (r.right - r.left).max(1),
            height: (r.bottom - r.top).max(1),
            primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    BOOL(1)
}

fn enumerate_monitor_rects() -> Vec<MonitorRect> {
    let mut list: Vec<MonitorRect> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut list as *mut Vec<MonitorRect> as isize),
        );
    }
    if list.is_empty() {
        list.push(MonitorRect {
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            primary: true,
        });
    }
    list
}

pub fn list_monitors() -> Vec<String> {
    enumerate_monitor_rects()
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let primary = if m.primary { " [Primary]" } else { "" };
            format!("Display {}: {}x{}{}", i + 1, m.width, m.height, primary)
        })
        .collect()
}

pub struct DxgiScreenCapturer {
    device: Option<ID3D11Device>,
    context: Option<ID3D11DeviceContext>,
    duplication: Option<IDXGIOutputDuplication>,
    staging_texture: Option<ID3D11Texture2D>,
    width: usize,
    height: usize,
    active_monitor_index: i32,
    dxgi_available: bool,
    gdi_buffer: Vec<u8>,
}

impl Default for DxgiScreenCapturer {
    fn default() -> Self {
        Self::new()
    }
}

impl DxgiScreenCapturer {
    pub fn new() -> Self {
        Self {
            device: None,
            context: None,
            duplication: None,
            staging_texture: None,
            width: 0,
            height: 0,
            active_monitor_index: -1,
            dxgi_available: false,
            gdi_buffer: Vec::new(),
        }
    }

    pub fn using_dxgi(&self) -> bool {
        self.dxgi_available
    }

    pub fn ensure_initialized(&mut self, monitor_index: i32) {
        if self.dxgi_available
            && self.active_monitor_index == monitor_index
            && self.duplication.is_some()
            && self.staging_texture.is_some()
        {
            return;
        }

        self.release_dxgi();
        self.active_monitor_index = monitor_index;

        if !self.try_init_dxgi(monitor_index) && monitor_index != 0 {
            self.active_monitor_index = 0;
            let _ = self.try_init_dxgi(0);
        }
    }

    fn try_init_dxgi(&mut self, monitor_index: i32) -> bool {
        unsafe {
            let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
                return false;
            };

            let mut global_idx = 0i32;
            let mut chosen: Option<(IDXGIAdapter1, IDXGIOutput)> = None;

            let mut a = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(a) {
                let mut o = 0u32;
                while let Ok(output) = adapter.EnumOutputs(o) {
                    if global_idx == monitor_index {
                        chosen = Some((adapter.clone(), output));
                        break;
                    }
                    global_idx += 1;
                    o += 1;
                }
                if chosen.is_some() {
                    break;
                }
                a += 1;
            }

            let Some((adapter, output)) = chosen else {
                return false;
            };

            let Ok(desc) = output.GetDesc() else {
                return false;
            };
            let w = (desc.DesktopCoordinates.right - desc.DesktopCoordinates.left).max(1) as u32;
            let h = (desc.DesktopCoordinates.bottom - desc.DesktopCoordinates.top).max(1) as u32;

            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            if D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .is_err()
            {
                return false;
            }

            let (Some(device), Some(context)) = (device, context) else {
                return false;
            };

            let Ok(output1) = output.cast::<IDXGIOutput1>() else {
                return false;
            };
            let Ok(duplication) = output1.DuplicateOutput(&device) else {
                return false;
            };

            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };

            let mut staging: Option<ID3D11Texture2D> = None;
            if device
                .CreateTexture2D(&tex_desc, None, Some(&mut staging))
                .is_err()
            {
                return false;
            }
            let Some(staging) = staging else {
                return false;
            };

            self.device = Some(device);
            self.context = Some(context);
            self.duplication = Some(duplication);
            self.staging_texture = Some(staging);
            self.width = w as usize;
            self.height = h as usize;
            self.dxgi_available = true;
            true
        }
    }

    pub fn capture_and_process<F>(
        &mut self,
        monitor_index: i32,
        timeout_ms: u32,
        mut process: F,
    ) -> CaptureFrameResult
    where
        F: FnMut(*const u8, usize, usize, usize),
    {
        self.ensure_initialized(monitor_index);

        if self.dxgi_available {
            if let (Some(duplication), Some(context), Some(staging)) = (
                self.duplication.clone(),
                self.context.clone(),
                self.staging_texture.clone(),
            ) {
                unsafe {
                    let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
                    let mut resource = None;
                    let res =
                        duplication.AcquireNextFrame(timeout_ms, &mut frame_info, &mut resource);

                    match res {
                        Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                            return CaptureFrameResult::NoChange;
                        }
                        Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => {
                            self.release_dxgi();
                            return CaptureFrameResult::Failed;
                        }
                        Err(_) => {
                            self.release_dxgi();
                            return CaptureFrameResult::Failed;
                        }
                        Ok(()) => {}
                    }

                    let Some(desktop_res) = resource else {
                        let _ = duplication.ReleaseFrame();
                        self.release_dxgi();
                        return CaptureFrameResult::Failed;
                    };

                    let frame_ok = if let Ok(frame_tex) = desktop_res.cast::<ID3D11Texture2D>() {
                        context.CopyResource(&staging, &frame_tex);
                        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                        if context
                            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                            .is_ok()
                        {
                            if !mapped.pData.is_null() {
                                process(
                                    mapped.pData as *const u8,
                                    self.width,
                                    self.height,
                                    mapped.RowPitch as usize,
                                );
                            }
                            context.Unmap(&staging, 0);
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    let _ = duplication.ReleaseFrame();
                    if frame_ok {
                        return CaptureFrameResult::NewFrame;
                    } else {
                        self.release_dxgi();
                        return CaptureFrameResult::Failed;
                    }
                }
            }
        }

        // GDI Fallback
        self.capture_with_gdi(monitor_index, process)
    }

    fn capture_with_gdi<F>(&mut self, monitor_index: i32, mut process: F) -> CaptureFrameResult
    where
        F: FnMut(*const u8, usize, usize, usize),
    {
        let monitors = enumerate_monitor_rects();
        let idx = (monitor_index.max(0) as usize).min(monitors.len().saturating_sub(1));
        let mon = &monitors[idx];
        let w = mon.width as usize;
        let h = mon.height as usize;
        let row_pitch = w * 4;
        let needed = row_pitch * h;
        if self.gdi_buffer.len() != needed {
            self.gdi_buffer.resize(needed, 0);
        }

        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.is_invalid() {
                return CaptureFrameResult::Failed;
            }
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_invalid() {
                ReleaseDC(None, screen_dc);
                return CaptureFrameResult::Failed;
            }
            let bmp: HBITMAP = CreateCompatibleBitmap(screen_dc, mon.width, mon.height);
            if bmp.is_invalid() {
                let _ = DeleteDC(mem_dc);
                ReleaseDC(None, screen_dc);
                return CaptureFrameResult::Failed;
            }

            let old = SelectObject(mem_dc, bmp);
            let blt_ok = BitBlt(
                mem_dc, 0, 0, mon.width, mon.height, screen_dc, mon.left, mon.top, SRCCOPY,
            )
            .is_ok();

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: mon.width,
                    biHeight: -mon.height, // top-down BGRA
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let dib_ok = blt_ok
                && GetDIBits(
                    mem_dc,
                    bmp,
                    0,
                    mon.height as u32,
                    Some(self.gdi_buffer.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                ) != 0;

            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            let _ = null_mut::<u8>();

            if dib_ok {
                process(self.gdi_buffer.as_ptr(), w, h, row_pitch);
                CaptureFrameResult::NewFrame
            } else {
                CaptureFrameResult::Failed
            }
        }
    }

    pub fn release_dxgi(&mut self) {
        self.dxgi_available = false;
        self.staging_texture = None;
        self.duplication = None;
        self.context = None;
        self.device = None;
    }
}

impl Drop for DxgiScreenCapturer {
    fn drop(&mut self) {
        self.release_dxgi();
    }
}

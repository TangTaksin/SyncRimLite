use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

use crate::hardware::hid::{enumerate_sync_light_devices, open_device_overlapped};
use crate::hardware::protocol::{SyncLightProtocol, MAX_SYNC_SCREEN_PACKET_LENGTH};
use crate::models::RgbColor;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DeviceInfo {
    pub product_id_hex: String,
    pub uuid_hex: String,
    pub firmware_version: String,
    pub display_size: u8,
    pub lamps_amount: u8,
}

#[derive(Clone, Copy)]
struct SendHandle(HANDLE);
unsafe impl Send for SendHandle {}
unsafe impl Sync for SendHandle {}

struct ConnectionState {
    handle: Option<SendHandle>,
    output_report_len: usize,
    input_report_len: usize,
    chunk_buf: Vec<u8>,
    frame_packet_buf: Vec<u8>,
    device_path: Option<String>,
    info: Option<DeviceInfo>,
    read_thread: Option<JoinHandle<()>>,
}

impl ConnectionState {
    fn new() -> Self {
        Self {
            handle: None,
            output_report_len: 65,
            input_report_len: 65,
            chunk_buf: vec![0u8; 65],
            frame_packet_buf: vec![0u8; MAX_SYNC_SCREEN_PACKET_LENGTH],
            device_path: None,
            info: None,
            read_thread: None,
        }
    }
}

/// Physical buttons on ROBOBLOQ / YOOGOO inline USB HID controllers (`0xF1` report).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareButton {
    /// Inline controller 'M' (Mode) button
    Mode,
    /// Inline controller Power button
    Power,
    /// Inline controller Music note button
    Music,
    /// Fallback for other firmware versions that emit a generic `0xF1` button event
    Generic,
}

// Firmware 1.8.2 (`VID:1A86 PID:FE07`, Product `000501`) sends an 8-byte stack packet
// (`RB 08 00 F1 00 00 00`) inside a 64-byte HID report; bytes 24..28 contain the MCU
// caller return address (little-endian), which uniquely identifies each physical button.
const FW182_LR_POWER_PRIMARY: u32 = 0x0000_492C;
const FW182_LR_POWER_ALT: u32 = 0x0000_4954;
const FW182_LR_MUSIC: u32 = 0x0000_4D94;
const FW182_LR_MODE: u32 = 0x0000_4E60;

pub fn decode_hardware_button(payload: &[u8]) -> Option<HardwareButton> {
    if payload.len() <= 6 || payload[0] != b'R' || payload[1] != b'B' || payload[4] != 0xF1 {
        return None;
    }

    if payload.len() >= 28
        && payload[2] == 0x08
        && payload[5] == 0x00
        && payload[6] == 0x00
        && payload[7] == 0x00
    {
        let caller_lr = u32::from_le_bytes([payload[24], payload[25], payload[26], payload[27]]);
        return Some(match caller_lr {
            FW182_LR_MODE => HardwareButton::Mode,
            FW182_LR_POWER_PRIMARY | FW182_LR_POWER_ALT => HardwareButton::Power,
            FW182_LR_MUSIC => HardwareButton::Music,
            _ => HardwareButton::Generic,
        });
    }

    Some(HardwareButton::Generic)
}

type ConnCallback = Box<dyn Fn(bool) + Send + Sync>;
type ButtonCallback = Box<dyn Fn(HardwareButton) + Send + Sync>;

pub struct SyncLightDevice {
    protocol: SyncLightProtocol,
    state: Mutex<ConnectionState>,
    connected: Arc<AtomicBool>,
    pending_replies: Arc<Mutex<HashMap<u8, mpsc::Sender<Vec<u8>>>>>,
    on_connection_changed: Arc<Mutex<Option<ConnCallback>>>,
    on_button_pressed: Arc<Mutex<Option<ButtonCallback>>>,
}

impl Default for SyncLightDevice {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncLightDevice {
    pub fn new() -> Self {
        Self {
            protocol: SyncLightProtocol::new(),
            state: Mutex::new(ConnectionState::new()),
            connected: Arc::new(AtomicBool::new(false)),
            pending_replies: Arc::new(Mutex::new(HashMap::new())),
            on_connection_changed: Arc::new(Mutex::new(None)),
            on_button_pressed: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_on_connection_changed<F: Fn(bool) + Send + Sync + 'static>(&self, cb: F) {
        if let Ok(mut guard) = self.on_connection_changed.lock() {
            *guard = Some(Box::new(cb));
        }
    }

    pub fn set_on_button_pressed<F: Fn(HardwareButton) + Send + Sync + 'static>(&self, cb: F) {
        if let Ok(mut guard) = self.on_button_pressed.lock() {
            *guard = Some(Box::new(cb));
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    pub fn info(&self) -> Option<DeviceInfo> {
        self.state.lock().ok().and_then(|s| s.info.clone())
    }

    pub fn try_connect(&self) -> bool {
        if self.is_connected() {
            return true;
        }

        let candidates = enumerate_sync_light_devices();
        if candidates.is_empty() {
            return false;
        }

        for cand in candidates {
            let Some(raw_handle) = open_device_overlapped(&cand.device_path) else {
                continue;
            };
            let handle = SendHandle(raw_handle);

            {
                let mut st = self.state.lock().unwrap();
                st.handle = Some(handle);
                st.output_report_len = cand.output_report_length;
                st.input_report_len = cand.input_report_length;
                st.chunk_buf.resize(cand.output_report_length, 0);
                st.device_path = Some(cand.device_path.clone());
                st.info = None;
            }
            self.connected.store(true, Ordering::Release);

            // Spawn reader thread
            let connected_flag = Arc::clone(&self.connected);
            let pending = Arc::clone(&self.pending_replies);
            let on_btn = Arc::clone(&self.on_button_pressed);
            let in_len = cand.input_report_length;
            let read_handle = thread::spawn(move || {
                read_loop(handle, in_len, connected_flag, pending, on_btn);
            });
            {
                let mut st = self.state.lock().unwrap();
                st.read_thread = Some(read_handle);
            }

            // Query device info & disable auto-open URL
            let info = self.query_device_info();
            {
                let mut st = self.state.lock().unwrap();
                st.info = info;
            }

            let open_url_pkt = self.protocol.build_set_open_url(false);
            if self.send_raw(&open_url_pkt) {
                self.notify_connection_changed(true);
                return true;
            } else {
                self.disconnect();
            }
        }

        false
    }

    pub fn disconnect(&self) {
        let was_connected = self.connected.swap(false, Ordering::AcqRel);
        let (handle, read_thread) = {
            let mut st = self.state.lock().unwrap();
            st.device_path = None;
            st.info = None;
            (st.handle.take(), st.read_thread.take())
        };

        if let Some(h) = handle {
            unsafe {
                let _ = CancelIoEx(h.0, None);
            }
        }
        if let Some(jh) = read_thread {
            let _ = jh.join();
        }
        if let Some(h) = handle {
            unsafe {
                let _ = CloseHandle(h.0);
            }
        }

        if let Ok(mut pending) = self.pending_replies.lock() {
            pending.clear();
        }

        if was_connected {
            self.notify_connection_changed(false);
        }
    }

    fn notify_connection_changed(&self, connected: bool) {
        if let Ok(guard) = self.on_connection_changed.lock() {
            if let Some(cb) = guard.as_ref() {
                cb(connected);
            }
        }
    }

    fn query_device_info(&self) -> Option<DeviceInfo> {
        let req = self.protocol.build_read_device_info();
        let resp = self.send_and_wait_reply(&req, Duration::from_millis(350))?;
        if resp.len() < 24 {
            return None;
        }
        let product_id_hex = format!("{:02x}{:02x}{:02x}", resp[5], resp[6], resp[7]);
        let display_size = resp[8];
        let lamps_amount = resp[11];
        let uuid_hex = resp[12..20]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let firmware_version = format!("{}.{}.{}", resp[21], resp[22], resp[23]);
        Some(DeviceInfo {
            product_id_hex,
            uuid_hex,
            firmware_version,
            display_size,
            lamps_amount,
        })
    }

    fn send_and_wait_reply(&self, packet: &[u8], timeout: Duration) -> Option<Vec<u8>> {
        if !self.is_connected() || packet.len() < 5 {
            return None;
        }
        let seq = packet[3];
        let (tx, rx) = mpsc::channel();
        {
            let mut map = self.pending_replies.lock().unwrap();
            map.insert(seq, tx);
        }

        if !self.send_raw(packet) {
            let mut map = self.pending_replies.lock().unwrap();
            map.remove(&seq);
            return None;
        }

        let res = rx.recv_timeout(timeout).ok();
        let mut map = self.pending_replies.lock().unwrap();
        map.remove(&seq);
        res
    }

    fn write_packet_fields(
        handle: SendHandle,
        out_len: usize,
        chunk_buf: &mut [u8],
        packet: &[u8],
    ) -> bool {
        let max_payload = 64usize.min(out_len.saturating_sub(1));
        if max_payload == 0 {
            return false;
        }

        let mut offset = 0usize;
        while offset < packet.len() {
            let chunk_len = max_payload.min(packet.len() - offset);
            chunk_buf[0] = 0x00; // HID Report ID 0
            chunk_buf[1..1 + chunk_len].copy_from_slice(&packet[offset..offset + chunk_len]);
            if 1 + chunk_len < out_len {
                chunk_buf[1 + chunk_len..out_len].fill(0);
            }

            if !write_overlapped(handle.0, &chunk_buf[..out_len]) {
                return false;
            }
            offset += chunk_len;
        }
        true
    }

    fn write_packet_locked(st: &mut ConnectionState, packet: &[u8]) -> bool {
        let Some(handle) = st.handle else {
            return false;
        };
        let out_len = st.output_report_len;
        Self::write_packet_fields(handle, out_len, &mut st.chunk_buf, packet)
    }

    fn send_raw(&self, packet: &[u8]) -> bool {
        if !self.is_connected() {
            return false;
        }
        let ok = {
            let mut st = self.state.lock().unwrap();
            Self::write_packet_locked(&mut st, packet)
        };
        if !ok {
            self.disconnect();
        }
        ok
    }

    pub fn send_leds(&self, leds: &[RgbColor], clear_unused_tail: bool) {
        if !self.is_connected() {
            return;
        }
        let ok = {
            let mut st = self.state.lock().unwrap();
            let Some(handle) = st.handle else {
                return;
            };
            let out_len = st.output_report_len;
            let st_ref = &mut *st;
            let len = self.protocol.write_sync_screen_frame(
                leds,
                clear_unused_tail,
                &mut st_ref.frame_packet_buf,
            );
            Self::write_packet_fields(
                handle,
                out_len,
                &mut st_ref.chunk_buf,
                &st_ref.frame_packet_buf[..len],
            )
        };
        if !ok {
            self.disconnect();
        }
    }

    pub fn send_solid_color(&self, color: RgbColor, lamps_amount: usize) {
        if !self.is_connected() {
            return;
        }
        let pkt = self.protocol.build_solid_color_section(color, lamps_amount);
        let _ = self.send_raw(&pkt);
    }

    pub fn turn_off(&self, lamps_amount: usize) {
        if !self.is_connected() {
            return;
        }
        // Clear LEDs to black first (older fw compatibility), then send 0x97 (fw >= 1.8.0)
        // last so the controller remains in its hardware OFF state.
        let black_pkt = self
            .protocol
            .build_solid_color_section(RgbColor::BLACK, lamps_amount);
        let _ = self.send_raw(&black_pkt);
        let off_pkt = self.protocol.build_turn_off_light();
        let _ = self.send_raw(&off_pkt);
    }
}

impl Drop for SyncLightDevice {
    fn drop(&mut self) {
        self.disconnect();
    }
}

fn write_overlapped(handle: HANDLE, data: &[u8]) -> bool {
    unsafe {
        let Ok(event) = CreateEventW(None, true, false, None) else {
            return false;
        };
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut written = 0u32;
        let res = WriteFile(
            handle,
            Some(data),
            Some(&mut written),
            Some(&mut overlapped),
        );
        let ok = match res {
            Ok(()) => true,
            Err(_) => {
                if GetLastError() == ERROR_IO_PENDING {
                    let wait = WaitForSingleObject(event, 1500);
                    if wait == WAIT_OBJECT_0 {
                        GetOverlappedResult(handle, &overlapped, &mut written, false).is_ok()
                    } else {
                        let _ = CancelIoEx(handle, Some(&overlapped));
                        false
                    }
                } else {
                    false
                }
            }
        };
        let _ = CloseHandle(event);
        ok
    }
}

fn read_loop(
    handle: SendHandle,
    input_len: usize,
    connected: Arc<AtomicBool>,
    pending_replies: Arc<Mutex<HashMap<u8, mpsc::Sender<Vec<u8>>>>>,
    on_button: Arc<Mutex<Option<ButtonCallback>>>,
) {
    let mut buf = vec![0u8; input_len.max(65)];
    let Ok(event) = (unsafe { CreateEventW(None, true, false, None) }) else {
        connected.store(false, Ordering::Release);
        return;
    };

    while connected.load(Ordering::Acquire) {
        let mut overlapped = OVERLAPPED {
            hEvent: event,
            ..Default::default()
        };
        let mut read_bytes = 0u32;
        let read_ok = unsafe {
            match ReadFile(
                handle.0,
                Some(&mut buf),
                Some(&mut read_bytes),
                Some(&mut overlapped),
            ) {
                Ok(()) => true,
                Err(_) => {
                    if GetLastError() == ERROR_IO_PENDING {
                        GetOverlappedResult(handle.0, &overlapped, &mut read_bytes, true).is_ok()
                    } else {
                        false
                    }
                }
            }
        };

        if !read_ok {
            break;
        }
        let read = read_bytes as usize;
        if read <= 1 {
            continue;
        }

        let offset = if buf[0] == 0 { 1 } else { 0 };
        let payload_len = read - offset;
        if payload_len < 6 {
            continue;
        }

        let payload = &buf[offset..offset + payload_len];
        let is_rb = payload[0] == b'R' && payload[1] == b'B';
        let is_sc = payload[0] == b'S' && payload[1] == b'C';
        if !is_rb && !is_sc {
            continue;
        }

        // Hardware controller button event (0xF1 = 241)
        if let Some(button) = decode_hardware_button(payload) {
            if let Ok(guard) = on_button.lock() {
                if let Some(cb) = guard.as_ref() {
                    cb(button);
                }
            }
        }

        let seq = payload[3];
        if let Ok(mut map) = pending_replies.lock() {
            if let Some(tx) = map.remove(&seq) {
                let _ = tx.send(payload.to_vec());
            }
        }
    }

    unsafe {
        let _ = CloseHandle(event);
    }
    connected.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_fw182_button_payload(caller_lr: u32) -> Vec<u8> {
        let mut p = vec![0u8; 64];
        p[0] = b'R';
        p[1] = b'B';
        p[2] = 0x08;
        p[3] = 0x00;
        p[4] = 0xF1;
        p[24..28].copy_from_slice(&caller_lr.to_le_bytes());
        p
    }

    #[test]
    fn decodes_fw182_three_button_signatures() {
        assert_eq!(
            decode_hardware_button(&make_fw182_button_payload(0x0000_4E60)),
            Some(HardwareButton::Mode)
        );
        assert_eq!(
            decode_hardware_button(&make_fw182_button_payload(0x0000_492C)),
            Some(HardwareButton::Power)
        );
        assert_eq!(
            decode_hardware_button(&make_fw182_button_payload(0x0000_4954)),
            Some(HardwareButton::Power)
        );
        assert_eq!(
            decode_hardware_button(&make_fw182_button_payload(0x0000_4D94)),
            Some(HardwareButton::Music)
        );
    }

    #[test]
    fn falls_back_to_generic_for_other_f1_packets() {
        assert_eq!(
            decode_hardware_button(&make_fw182_button_payload(0x0000_1234)),
            Some(HardwareButton::Generic)
        );
        let short_f1 = [b'R', b'B', 0x08, 0x00, 0xF1, 0x00, 0x01, 0x00];
        assert_eq!(
            decode_hardware_button(&short_f1),
            Some(HardwareButton::Generic)
        );
    }

    #[test]
    fn ignores_non_button_packets() {
        let info_reply = [b'R', b'B', 0x19, 0x01, 0x82, 0x00, 0x05, 0x01];
        assert_eq!(decode_hardware_button(&info_reply), None);
    }
}

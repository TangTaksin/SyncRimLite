use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::Local;

use crate::capture::{
    AudioAnalysisSnapshot, CaptureFrameResult, DxgiScreenCapturer, ScreenColorProcessor,
    WasapiAudioCapturer,
};
use crate::engine::custom_effects::{render_audio, render_effect};
use crate::hardware::{DeviceInfo, HardwareButton, SyncLightDevice};
use crate::models::{AppConfig, AudioVisualizerKind, LightMode, RgbColor};

struct ScheduleState {
    is_schedule_off: bool,
    manual_override: bool,
    last_in_window: Option<bool>,
}

struct SharedState {
    config: Mutex<AppConfig>,
    schedule: Mutex<ScheduleState>,
    preview: Mutex<Vec<RgbColor>>,
    device: Arc<SyncLightDevice>,
    is_sleeping: AtomicBool,
    is_schedule_off: AtomicBool,
    dirty: AtomicBool,
    reset_smoothing: AtomicBool,
    tail_cleared: AtomicBool,
    using_dxgi: AtomicBool,
    fps_x10: AtomicU32,
    running: AtomicBool,
    wake_lock: Mutex<()>,
    wake_cv: Condvar,
}

impl SharedState {
    fn mark_dirty(&self) {
        let _guard = self.wake_lock.lock().unwrap();
        self.dirty.store(true, Ordering::Release);
        self.wake_cv.notify_all();
    }

    fn wait_until_dirty_or_timeout(&self, timeout: Duration) {
        let guard = self.wake_lock.lock().unwrap();
        if self.dirty.load(Ordering::Acquire) || !self.running.load(Ordering::Acquire) {
            return;
        }
        let _ = self.wake_cv.wait_timeout(guard, timeout);
    }
}

pub struct LightEngine {
    shared: Arc<SharedState>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl LightEngine {
    pub fn new(initial_config: AppConfig) -> Arc<Self> {
        let total = initial_config.total_leds();
        let device = Arc::new(SyncLightDevice::new());
        let shared = Arc::new(SharedState {
            config: Mutex::new(initial_config),
            schedule: Mutex::new(ScheduleState {
                is_schedule_off: false,
                manual_override: false,
                last_in_window: None,
            }),
            preview: Mutex::new(vec![RgbColor::BLACK; total]),
            device: Arc::clone(&device),
            is_sleeping: AtomicBool::new(false),
            is_schedule_off: AtomicBool::new(false),
            dirty: AtomicBool::new(true),
            reset_smoothing: AtomicBool::new(false),
            tail_cleared: AtomicBool::new(false),
            using_dxgi: AtomicBool::new(false),
            fps_x10: AtomicU32::new(0),
            running: AtomicBool::new(false),
            wake_lock: Mutex::new(()),
            wake_cv: Condvar::new(),
        });

        let engine = Arc::new(Self {
            shared: Arc::clone(&shared),
            worker: Mutex::new(None),
        });

        // Connection callback
        let shared_conn = Arc::clone(&shared);
        device.set_on_connection_changed(move |connected| {
            if connected {
                shared_conn.tail_cleared.store(false, Ordering::Release);
                shared_conn.mark_dirty();
            }
        });

        // Hardware controller physical button callback
        let engine_btn = Arc::downgrade(&engine);
        device.set_on_button_pressed(move |button| {
            if let Some(eng) = engine_btn.upgrade() {
                eng.handle_hardware_button(button);
            }
        });

        engine
    }

    pub fn is_connected(&self) -> bool {
        self.shared.device.is_connected()
    }

    pub fn device_info(&self) -> Option<DeviceInfo> {
        self.shared.device.info()
    }

    pub fn current_fps(&self) -> f64 {
        self.shared.fps_x10.load(Ordering::Relaxed) as f64 / 10.0
    }

    pub fn is_sleeping(&self) -> bool {
        self.shared.is_sleeping.load(Ordering::Acquire)
    }

    pub fn is_schedule_off(&self) -> bool {
        self.shared.is_schedule_off.load(Ordering::Acquire)
    }

    pub fn using_dxgi(&self) -> bool {
        self.shared.using_dxgi.load(Ordering::Acquire)
    }

    pub fn get_config(&self) -> AppConfig {
        self.shared.config.lock().unwrap().clone()
    }

    pub fn copy_preview_colors(&self) -> Vec<RgbColor> {
        self.shared.preview.lock().unwrap().clone()
    }

    pub fn update_config<F: FnOnce(&mut AppConfig)>(
        &self,
        mutator: F,
        save: bool,
        reset_schedule_check: bool,
    ) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let prev_mode = cfg.mode;
            mutator(&mut cfg);
            if cfg.mode != LightMode::Off {
                cfg.last_active_mode = cfg.mode;
            }
            if prev_mode != cfg.mode {
                self.shared.reset_smoothing.store(true, Ordering::Release);
                let mut sched = self.shared.schedule.lock().unwrap();
                if sched.is_schedule_off && cfg.mode != LightMode::Off {
                    sched.manual_override = true;
                    sched.is_schedule_off = false;
                    self.shared.is_schedule_off.store(false, Ordering::Release);
                }
            }
            if reset_schedule_check {
                let mut sched = self.shared.schedule.lock().unwrap();
                sched.manual_override = false;
                sched.last_in_window = None;
            }
            if save {
                cfg.save();
            }
        }
        self.shared.mark_dirty();
    }

    pub fn handle_hardware_button(&self, button: HardwareButton) {
        match button {
            HardwareButton::Power => self.toggle_power(),
            HardwareButton::Mode => self.cycle_hardware_mode(),
            HardwareButton::Music => self.press_hardware_music(),
            HardwareButton::Generic => self.toggle_screen_sync(),
        }
    }

    pub fn cycle_hardware_mode(&self) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let mut sched = self.shared.schedule.lock().unwrap();
            let was_schedule_off = sched.is_schedule_off;
            if was_schedule_off {
                sched.manual_override = true;
                sched.is_schedule_off = false;
                self.shared.is_schedule_off.store(false, Ordering::Release);
            }
            cfg.mode = next_hardware_mode(cfg.mode, was_schedule_off);
            cfg.last_active_mode = cfg.mode;
            cfg.save();
        }
        self.shared.reset_smoothing.store(true, Ordering::Release);
        self.shared.mark_dirty();
    }

    pub fn press_hardware_music(&self) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let mut sched = self.shared.schedule.lock().unwrap();
            let was_schedule_off = sched.is_schedule_off;
            if was_schedule_off {
                sched.manual_override = true;
                sched.is_schedule_off = false;
                self.shared.is_schedule_off.store(false, Ordering::Release);
            }
            if was_schedule_off || cfg.mode != LightMode::AudioReactive {
                cfg.mode = LightMode::AudioReactive;
                cfg.last_active_mode = LightMode::AudioReactive;
            } else {
                cfg.audio_kind = next_audio_visualizer(cfg.audio_kind);
            }
            cfg.save();
        }
        self.shared.reset_smoothing.store(true, Ordering::Release);
        self.shared.mark_dirty();
    }

    pub fn toggle_power(&self) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let mut sched = self.shared.schedule.lock().unwrap();
            let next = next_power_toggle_mode(cfg.mode, sched.is_schedule_off);
            if next != LightMode::Off {
                sched.manual_override = sched.is_schedule_off;
                sched.is_schedule_off = false;
                self.shared.is_schedule_off.store(false, Ordering::Release);
                cfg.mode = next;
                cfg.last_active_mode = next;
            } else {
                cfg.mode = LightMode::Off;
            }
            cfg.save();
        }
        self.shared.reset_smoothing.store(true, Ordering::Release);
        self.shared.mark_dirty();
    }

    pub fn toggle_screen_sync(&self) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let mut sched = self.shared.schedule.lock().unwrap();
            if sched.is_schedule_off {
                sched.manual_override = true;
                sched.is_schedule_off = false;
                self.shared.is_schedule_off.store(false, Ordering::Release);
            }
            cfg.mode = if cfg.mode == LightMode::ScreenSync {
                LightMode::StaticColor
            } else {
                LightMode::ScreenSync
            };
            cfg.last_active_mode = cfg.mode;
            cfg.save();
        }
        self.shared.reset_smoothing.store(true, Ordering::Release);
        self.shared.mark_dirty();
    }

    pub fn toggle_audio_reactive(&self) {
        {
            let mut cfg = self.shared.config.lock().unwrap();
            let mut sched = self.shared.schedule.lock().unwrap();
            if sched.is_schedule_off {
                sched.manual_override = true;
                sched.is_schedule_off = false;
                self.shared.is_schedule_off.store(false, Ordering::Release);
            }
            cfg.mode = if cfg.mode == LightMode::AudioReactive {
                LightMode::ScreenSync
            } else {
                LightMode::AudioReactive
            };
            cfg.last_active_mode = cfg.mode;
            cfg.save();
        }
        self.shared.reset_smoothing.store(true, Ordering::Release);
        self.shared.mark_dirty();
    }

    pub fn set_sleeping(&self, sleeping: bool) {
        let auto_sleep = self.shared.config.lock().unwrap().auto_sleep;
        if !auto_sleep && sleeping {
            return;
        }
        let prev = self.shared.is_sleeping.swap(sleeping, Ordering::AcqRel);
        if prev != sleeping {
            self.shared.mark_dirty();
            if sleeping && self.shared.device.is_connected() {
                let total = self.shared.config.lock().unwrap().total_leds();
                self.shared.device.turn_off(total);
            }
        }
    }

    pub fn start(&self) {
        let mut guard = self.worker.lock().unwrap();
        if guard.is_some() {
            return;
        }
        self.shared.running.store(true, Ordering::Release);
        let shared = Arc::clone(&self.shared);
        *guard = Some(thread::spawn(move || {
            run_loop(shared);
        }));
    }

    pub fn stop_and_turn_off(&self) {
        {
            let _guard = self.shared.wake_lock.lock().unwrap();
            self.shared.running.store(false, Ordering::Release);
            self.shared.wake_cv.notify_all();
        }
        let handle = self.worker.lock().unwrap().take();
        if let Some(jh) = handle {
            let _ = jh.join();
        }
        if self.shared.device.is_connected() {
            let total = self.shared.config.lock().unwrap().total_leds();
            self.shared.device.turn_off(total);
        }
        self.shared.device.disconnect();
    }
}

fn run_loop(shared: Arc<SharedState>) {
    let mut screen_capturer = DxgiScreenCapturer::new();
    let mut color_processor = ScreenColorProcessor::new();
    let mut audio_capturer = WasapiAudioCapturer::new();
    let mut audio_snap = AudioAnalysisSnapshot::default();

    let mut raw_screen_buf = [RgbColor::BLACK; 254];
    let mut preview_buf = [RgbColor::BLACK; 254];
    let mut wire_buf = [RgbColor::BLACK; 254];
    let mut last_sent_wire = [RgbColor::BLACK; 254];
    let mut last_sent_count: isize = -1;

    let clock = Instant::now();
    let mut fps_start = Instant::now();
    let mut fps_frames: u32 = 0;
    let mut last_connect_attempt = Instant::now() - Duration::from_secs(5);
    let mut last_schedule_check = Instant::now() - Duration::from_secs(5);
    let mut has_screen_frame = false;
    let mut screen_needs_pipeline = false;

    while shared.running.load(Ordering::Acquire) {
        if shared.reset_smoothing.swap(false, Ordering::AcqRel) {
            color_processor.reset_smoothing();
        }

        let mut cfg = shared.config.lock().unwrap().clone();
        let mut total_leds = cfg.total_leds();

        // Schedule evaluation
        let dirty_now = shared.dirty.load(Ordering::Acquire);
        if dirty_now
            || shared.schedule.lock().unwrap().last_in_window.is_none()
            || last_schedule_check.elapsed() >= Duration::from_secs(1)
        {
            last_schedule_check = Instant::now();
            evaluate_schedule(&shared, &cfg);
            cfg = shared.config.lock().unwrap().clone();
            total_leds = cfg.total_leds();
        }

        // Auto-connect / reconnect
        if !shared.device.is_connected() {
            last_sent_count = -1;
            if last_connect_attempt.elapsed() >= Duration::from_millis(1500) {
                last_connect_attempt = Instant::now();
                let _ = shared.device.try_connect();
            }
        }

        let lights_paused = shared.is_sleeping.load(Ordering::Acquire)
            || shared.is_schedule_off.load(Ordering::Acquire)
            || cfg.mode == LightMode::Off;

        if lights_paused || cfg.mode != LightMode::ScreenSync {
            if screen_capturer.using_dxgi() {
                screen_capturer.release_dxgi();
                shared.using_dxgi.store(false, Ordering::Release);
            }
            has_screen_frame = false;
            screen_needs_pipeline = false;
        }

        if (lights_paused || cfg.mode != LightMode::AudioReactive) && audio_capturer.is_running() {
            audio_capturer.stop();
        }

        // Sleep / Schedule Off / Off mode
        if lights_paused {
            if shared.dirty.swap(false, Ordering::AcqRel) {
                last_sent_count = -1;
                update_preview(&shared, &[], total_leds);
                if shared.device.is_connected() {
                    shared.device.turn_off(total_leds);
                }
            }
            shared.fps_x10.store(0, Ordering::Relaxed);
            shared.wait_until_dirty_or_timeout(Duration::from_millis(120));
            continue;
        }

        // Static Color mode (zero CPU when unchanged)
        if cfg.mode == LightMode::StaticColor {
            if shared.dirty.swap(false, Ordering::AcqRel) {
                last_sent_count = -1;
                let base_color = RgbColor::new(cfg.static_r, cfg.static_g, cfg.static_b)
                    .scale(cfg.brightness as f64 / 100.0);
                preview_buf[..total_leds].fill(base_color);
                update_preview(&shared, &preview_buf[..total_leds], total_leds);

                if shared.device.is_connected() {
                    let wire_color = base_color
                        .apply_light_compression(cfg.light_compression)
                        .reorder(&cfg.wire_map);
                    shared.device.send_solid_color(wire_color, total_leds);
                }
            }
            shared.fps_x10.store(0, Ordering::Relaxed);
            shared.wait_until_dirty_or_timeout(Duration::from_millis(80));
            continue;
        }

        let base_fps = cfg.target_fps.clamp(15, 60);
        let target_fps = if cfg.mode == LightMode::Effect {
            base_fps.min(30)
        } else {
            base_fps
        };
        let frame_budget_ms = 1000.0 / target_fps as f64;
        let frame_start = Instant::now();

        match cfg.mode {
            LightMode::ScreenSync => {
                let timeout_ms = ((frame_budget_ms * 0.75) as u32).max(4);
                let res = screen_capturer.capture_and_process(
                    cfg.monitor_index,
                    timeout_ms,
                    |data, w, h, pitch| unsafe {
                        color_processor.sample_screen_to_leds(
                            data,
                            w,
                            h,
                            pitch,
                            &cfg,
                            &mut raw_screen_buf[..total_leds],
                        );
                    },
                );
                shared
                    .using_dxgi
                    .store(screen_capturer.using_dxgi(), Ordering::Release);

                if res == CaptureFrameResult::NewFrame {
                    has_screen_frame = true;
                    screen_needs_pipeline = true;
                }

                let was_dirty = shared.dirty.swap(false, Ordering::AcqRel);
                if was_dirty {
                    screen_needs_pipeline = true;
                }

                if has_screen_frame && screen_needs_pipeline {
                    let still_active = color_processor.apply_color_pipeline(
                        &raw_screen_buf[..total_leds],
                        &cfg,
                        &mut preview_buf[..total_leds],
                        &mut wire_buf[..total_leds],
                    );
                    screen_needs_pipeline = still_active;

                    update_preview(&shared, &preview_buf[..total_leds], total_leds);
                    send_wire_if_changed(
                        &shared,
                        &wire_buf[..total_leds],
                        &mut last_sent_wire,
                        &mut last_sent_count,
                        was_dirty,
                    );
                }
            }
            LightMode::Effect => {
                render_effect(
                    cfg.effect_kind,
                    clock.elapsed().as_secs_f64(),
                    cfg.effect_speed,
                    &mut preview_buf[..total_leds],
                );
                scale_and_map_for_wire(
                    &mut preview_buf[..total_leds],
                    &mut wire_buf[..total_leds],
                    &cfg,
                );
                update_preview(&shared, &preview_buf[..total_leds], total_leds);
                let was_dirty = shared.dirty.swap(false, Ordering::AcqRel);
                send_wire_if_changed(
                    &shared,
                    &wire_buf[..total_leds],
                    &mut last_sent_wire,
                    &mut last_sent_count,
                    was_dirty,
                );
            }
            LightMode::AudioReactive => {
                if !audio_capturer.is_running() {
                    audio_capturer.start();
                }
                audio_capturer.read_snapshot(cfg.audio_sensitivity, &mut audio_snap);
                render_audio(
                    cfg.audio_kind,
                    &audio_snap,
                    clock.elapsed().as_secs_f64(),
                    &mut preview_buf[..total_leds],
                );
                scale_and_map_for_wire(
                    &mut preview_buf[..total_leds],
                    &mut wire_buf[..total_leds],
                    &cfg,
                );
                update_preview(&shared, &preview_buf[..total_leds], total_leds);
                let was_dirty = shared.dirty.swap(false, Ordering::AcqRel);
                send_wire_if_changed(
                    &shared,
                    &wire_buf[..total_leds],
                    &mut last_sent_wire,
                    &mut last_sent_count,
                    was_dirty,
                );
            }
            _ => {}
        }

        fps_frames += 1;
        let fps_elapsed = fps_start.elapsed().as_secs_f64();
        if fps_elapsed >= 1.0 {
            let fps = fps_frames as f64 / fps_elapsed;
            shared
                .fps_x10
                .store((fps * 10.0).round() as u32, Ordering::Relaxed);
            fps_frames = 0;
            fps_start = Instant::now();
        }

        let elapsed_ms = frame_start.elapsed().as_secs_f64() * 1000.0;
        let sleep_ms = (frame_budget_ms - elapsed_ms).round() as i64;
        if sleep_ms > 0 {
            shared.wait_until_dirty_or_timeout(Duration::from_millis(sleep_ms as u64));
        }
    }

    audio_capturer.stop();
    screen_capturer.release_dxgi();
}

fn send_wire_if_changed(
    shared: &SharedState,
    current: &[RgbColor],
    last_sent: &mut [RgbColor; 254],
    last_sent_count: &mut isize,
    force_send: bool,
) {
    if !shared.device.is_connected() {
        *last_sent_count = -1;
        return;
    }

    let total_leds = current.len();
    let clear_tail = !shared.tail_cleared.load(Ordering::Acquire);
    let changed = force_send
        || clear_tail
        || *last_sent_count != total_leds as isize
        || current != &last_sent[..total_leds];
    if !changed {
        return;
    }

    shared.tail_cleared.store(true, Ordering::Release);
    last_sent[..total_leds].copy_from_slice(current);
    *last_sent_count = total_leds as isize;
    shared.device.send_leds(current, clear_tail);
    if !shared.device.is_connected() {
        *last_sent_count = -1;
    }
}

fn evaluate_schedule(shared: &SharedState, cfg: &AppConfig) {
    if !cfg.schedule_enabled {
        let mut sched = shared.schedule.lock().unwrap();
        if sched.is_schedule_off {
            sched.is_schedule_off = false;
            shared.is_schedule_off.store(false, Ordering::Release);
            shared.dirty.store(true, Ordering::Release);
        }
        sched.manual_override = false;
        sched.last_in_window = None;
        return;
    }

    let in_window = cfg.is_within_schedule(Local::now());
    let mut sched = shared.schedule.lock().unwrap();

    if sched.last_in_window.is_none() {
        sched.last_in_window = Some(in_window);
        if !in_window && !sched.manual_override {
            sched.is_schedule_off = true;
            shared.is_schedule_off.store(true, Ordering::Release);
            shared.dirty.store(true, Ordering::Release);
        } else if in_window {
            sched.is_schedule_off = false;
            shared.is_schedule_off.store(false, Ordering::Release);
            shared.dirty.store(true, Ordering::Release);
        }
        return;
    }

    if Some(in_window) != sched.last_in_window {
        sched.last_in_window = Some(in_window);
        sched.manual_override = false;

        if in_window {
            sched.is_schedule_off = false;
            shared.is_schedule_off.store(false, Ordering::Release);
            let mut c = shared.config.lock().unwrap();
            if c.mode == LightMode::Off {
                c.mode = if c.last_active_mode == LightMode::Off {
                    LightMode::ScreenSync
                } else {
                    c.last_active_mode
                };
            }
            shared.dirty.store(true, Ordering::Release);
        } else {
            sched.is_schedule_off = true;
            shared.is_schedule_off.store(true, Ordering::Release);
            shared.dirty.store(true, Ordering::Release);
        }
    }
}

fn scale_and_map_for_wire(preview: &mut [RgbColor], wire: &mut [RgbColor], cfg: &AppConfig) {
    let bright = (cfg.brightness as f64 / 100.0).clamp(0.0, 1.0);
    for (p, w) in preview.iter_mut().zip(wire.iter_mut()) {
        let scaled = p.scale(bright);
        *p = scaled;
        *w = scaled
            .apply_light_compression(cfg.light_compression)
            .reorder(&cfg.wire_map);
    }
}

fn update_preview(shared: &SharedState, colors: &[RgbColor], total_leds: usize) {
    if let Ok(mut guard) = shared.preview.lock() {
        if guard.len() != total_leds {
            guard.resize(total_leds, RgbColor::BLACK);
        }
        if colors.is_empty() {
            guard.fill(RgbColor::BLACK);
        } else {
            let n = colors.len().min(guard.len());
            guard[..n].copy_from_slice(&colors[..n]);
        }
    }
}

fn next_power_toggle_mode(current: LightMode, is_schedule_off: bool) -> LightMode {
    if is_schedule_off || current == LightMode::Off {
        LightMode::StaticColor
    } else {
        LightMode::Off
    }
}

fn next_hardware_mode(current: LightMode, was_schedule_off: bool) -> LightMode {
    if was_schedule_off {
        return LightMode::ScreenSync;
    }
    match current {
        LightMode::ScreenSync => LightMode::StaticColor,
        LightMode::StaticColor => LightMode::Effect,
        LightMode::Effect | LightMode::AudioReactive | LightMode::Off => LightMode::ScreenSync,
    }
}

fn next_audio_visualizer(current: AudioVisualizerKind) -> AudioVisualizerKind {
    match current {
        AudioVisualizerKind::SpectrumEdge => AudioVisualizerKind::BassPulse,
        AudioVisualizerKind::BassPulse => AudioVisualizerKind::SymmetricVu,
        AudioVisualizerKind::SymmetricVu => AudioVisualizerKind::SpectrumEdge,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_toggle_turns_off_and_restores_to_static_color() {
        assert_eq!(
            next_power_toggle_mode(LightMode::ScreenSync, false),
            LightMode::Off
        );
        assert_eq!(
            next_power_toggle_mode(LightMode::StaticColor, false),
            LightMode::Off
        );
        assert_eq!(
            next_power_toggle_mode(LightMode::Off, false),
            LightMode::StaticColor
        );
        assert_eq!(
            next_power_toggle_mode(LightMode::ScreenSync, true),
            LightMode::StaticColor
        );
    }

    #[test]
    fn hardware_mode_button_cycles_three_main_modes() {
        assert_eq!(
            next_hardware_mode(LightMode::ScreenSync, false),
            LightMode::StaticColor
        );
        assert_eq!(
            next_hardware_mode(LightMode::StaticColor, false),
            LightMode::Effect
        );
        assert_eq!(
            next_hardware_mode(LightMode::Effect, false),
            LightMode::ScreenSync
        );
        assert_eq!(
            next_hardware_mode(LightMode::AudioReactive, false),
            LightMode::ScreenSync
        );
        assert_eq!(
            next_hardware_mode(LightMode::Off, false),
            LightMode::ScreenSync
        );
        assert_eq!(
            next_hardware_mode(LightMode::StaticColor, true),
            LightMode::ScreenSync
        );
    }

    #[test]
    fn hardware_music_button_cycles_visualizers() {
        assert_eq!(
            next_audio_visualizer(AudioVisualizerKind::SpectrumEdge),
            AudioVisualizerKind::BassPulse
        );
        assert_eq!(
            next_audio_visualizer(AudioVisualizerKind::BassPulse),
            AudioVisualizerKind::SymmetricVu
        );
        assert_eq!(
            next_audio_visualizer(AudioVisualizerKind::SymmetricVu),
            AudioVisualizerKind::SpectrumEdge
        );
    }
}

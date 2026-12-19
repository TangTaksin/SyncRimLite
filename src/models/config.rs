use std::fs;
use std::path::PathBuf;

use chrono::{DateTime, Local, Timelike};
use serde::{Deserialize, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};

use super::AppInfo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum LightMode {
    Off = 0,
    ScreenSync = 1,
    StaticColor = 2,
    Effect = 3,
    AudioReactive = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum CustomEffectKind {
    RainbowWave = 0,
    Breathing = 1,
    SunsetGlow = 2,
    CyberNeon = 3,
    WarmFire = 4,
    OceanPulse = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[repr(u8)]
pub enum AudioVisualizerKind {
    SpectrumEdge = 0,
    BassPulse = 1,
    SymmetricVu = 2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppConfig {
    pub mode: LightMode,
    pub last_active_mode: LightMode,

    // Hardware geometry (pre-configured for 27" 3-side 65-LED strip, CCW)
    pub left_leds: i32,
    pub top_leds: i32,
    pub right_leds: i32,
    pub bottom_leds: i32,
    pub counter_clockwise: bool,
    pub wire_map: String,
    pub monitor_index: i32,
    pub light_compression: bool,

    // Global brightness & color tuning
    pub brightness: i32,
    pub saturation: f64,
    pub gamma: f64,
    pub smoothing: f64,
    pub target_fps: i32,
    pub black_bar_detection: bool,
    pub black_threshold: i32,
    pub sample_depth_percent: f64,

    // Static color
    pub static_r: u8,
    pub static_g: u8,
    pub static_b: u8,

    // Custom effects
    pub effect_kind: CustomEffectKind,
    pub effect_speed: i32,

    // Audio reactive
    pub audio_kind: AudioVisualizerKind,
    pub audio_sensitivity: f64,

    // Auto Schedule (default 19:00 - 06:00)
    pub schedule_enabled: bool,
    pub schedule_start_hour: i32,
    pub schedule_start_minute: i32,
    pub schedule_end_hour: i32,
    pub schedule_end_minute: i32,

    // System integration
    pub auto_sleep: bool,
    pub start_minimized: bool,
    pub run_at_startup: bool,
    pub enable_hotkeys: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            mode: LightMode::ScreenSync,
            last_active_mode: LightMode::ScreenSync,
            left_leds: 17,
            top_leds: 31,
            right_leds: 17,
            bottom_leds: 0,
            counter_clockwise: true,
            wire_map: "RGB".to_string(),
            monitor_index: 0,
            light_compression: true,
            brightness: 100,
            saturation: 1.45,
            gamma: 1.8,
            smoothing: 0.35,
            target_fps: 60,
            black_bar_detection: true,
            black_threshold: 14,
            sample_depth_percent: 12.0,
            static_r: 255,
            static_g: 150,
            static_b: 0,
            effect_kind: CustomEffectKind::RainbowWave,
            effect_speed: 50,
            audio_kind: AudioVisualizerKind::SpectrumEdge,
            audio_sensitivity: 1.8,
            schedule_enabled: false,
            schedule_start_hour: 19,
            schedule_start_minute: 0,
            schedule_end_hour: 6,
            schedule_end_minute: 0,
            auto_sleep: true,
            start_minimized: false,
            run_at_startup: true,
            enable_hotkeys: true,
        }
    }
}

impl AppConfig {
    pub fn total_leds(&self) -> usize {
        (self.left_leds + self.top_leds + self.right_leds + self.bottom_leds).clamp(1, 254) as usize
    }

    pub fn is_within_schedule(&self, now: DateTime<Local>) -> bool {
        let now_min = (now.hour() as i32) * 60 + (now.minute() as i32);
        let start_min =
            self.schedule_start_hour.clamp(0, 23) * 60 + self.schedule_start_minute.clamp(0, 59);
        let end_min =
            self.schedule_end_hour.clamp(0, 23) * 60 + self.schedule_end_minute.clamp(0, 59);
        if start_min == end_min {
            return true;
        }
        if start_min < end_min {
            now_min >= start_min && now_min < end_min
        } else {
            now_min >= start_min || now_min < end_min
        }
    }

    fn app_data_dir() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(PathBuf::from)
    }

    fn config_dir() -> Option<PathBuf> {
        Self::app_data_dir().map(|p| p.join(AppInfo::APP_NAME))
    }

    fn config_path() -> Option<PathBuf> {
        Self::config_dir().map(|p| p.join("config.json"))
    }

    fn legacy_config_path() -> Option<PathBuf> {
        Self::app_data_dir().map(|p| p.join("SyncLightLite").join("config.json"))
    }

    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if let Ok(json) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&json) {
                    return cfg;
                }
            }
        }
        if let Some(legacy_path) = Self::legacy_config_path() {
            if let Ok(json) = fs::read_to_string(&legacy_path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&json) {
                    cfg.save();
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        if let (Some(dir), Some(path)) = (Self::config_dir(), Self::config_path()) {
            let _ = fs::create_dir_all(dir);
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = fs::write(path, json);
            }
        }
    }
}

use std::f64::consts::PI;

use crate::capture::AudioAnalysisSnapshot;
use crate::models::{AudioVisualizerKind, CustomEffectKind, RgbColor};

pub fn render_effect(kind: CustomEffectKind, time_sec: f64, speed: i32, leds: &mut [RgbColor]) {
    let n = leds.len();
    if n == 0 {
        return;
    }
    let rate = 0.25 + (speed as f64 / 100.0) * 2.25;
    let t = time_sec * rate;

    match kind {
        CustomEffectKind::RainbowWave => {
            for (i, led) in leds.iter_mut().enumerate() {
                let hue = (i as f64 * 360.0 / n as f64 + t * 90.0) % 360.0;
                *led = RgbColor::from_hsv(hue, 1.0, 1.0);
            }
        }
        CustomEffectKind::Breathing => {
            let wave = 0.5 - 0.5 * (t * 2.2).cos();
            let hue = (time_sec * 14.0) % 360.0;
            let v = 0.08 + 0.92 * wave.powf(1.6);
            let c = RgbColor::from_hsv(hue, 0.92, v);
            leds.fill(c);
        }
        CustomEffectKind::SunsetGlow => {
            let denom = n.saturating_sub(1).max(1) as f64;
            for (i, led) in leds.iter_mut().enumerate() {
                let pos = i as f64 / denom;
                let shift = 0.5 + 0.5 * (pos * PI * 2.0 + t * 1.1).sin();
                let hue = if shift < 0.5 {
                    18.0 + (shift * 2.0) * 25.0
                } else {
                    360.0 - ((shift - 0.5) * 2.0) * 45.0
                };
                *led = RgbColor::from_hsv(hue, 0.95, 0.95);
            }
        }
        CustomEffectKind::CyberNeon => {
            for (i, led) in leds.iter_mut().enumerate() {
                let phase = (i as f64 * 0.22 - t * 2.6).sin();
                let blend = 0.5 + 0.5 * phase;
                let hue = 185.0 + blend * 125.0;
                let val = 0.55 + 0.45 * phase.abs();
                *led = RgbColor::from_hsv(hue, 1.0, val);
            }
        }
        CustomEffectKind::WarmFire => {
            for (i, led) in leds.iter_mut().enumerate() {
                let n1 = (i as f64 * 0.7 + t * 4.7).sin();
                let n2 = (i as f64 * 1.3 - t * 6.3).sin();
                let n3 = (i as f64 * 0.35 + t * 2.9).cos();
                let flicker = (0.55 + 0.22 * n1 + 0.15 * n2 + 0.12 * n3).clamp(0.15, 1.0);
                let hue = 8.0 + flicker * 28.0;
                *led = RgbColor::from_hsv(hue, 0.98, flicker);
            }
        }
        CustomEffectKind::OceanPulse => {
            for (i, led) in leds.iter_mut().enumerate() {
                let wave = 0.5 + 0.5 * (i as f64 * 0.18 + t * 1.7).sin();
                let wave2 = 0.5 + 0.5 * (i as f64 * 0.11 - t * 1.1).cos();
                let hue = 175.0 + wave * 55.0;
                let val = 0.30 + 0.70 * (wave * 0.6 + wave2 * 0.4);
                *led = RgbColor::from_hsv(hue, 0.92, val);
            }
        }
    }
}

pub fn render_audio(
    kind: AudioVisualizerKind,
    audio: &AudioAnalysisSnapshot,
    time_sec: f64,
    leds: &mut [RgbColor],
) {
    let n = leds.len();
    if n == 0 {
        return;
    }

    match kind {
        AudioVisualizerKind::SpectrumEdge => {
            let half = (n as f64 / 2.0).max(1.0);
            for (i, led) in leds.iter_mut().enumerate() {
                let dist = (i as f64 - half).abs() / half;
                let band = ((dist * 31.0) as usize).min(31);
                let energy = audio.bands[band];
                let hue = (210.0 + dist * 165.0 + time_sec * 20.0) % 360.0;
                let val = if energy < 0.04 {
                    0.0
                } else {
                    energy.powf(1.15)
                };
                *led = RgbColor::from_hsv(hue, 0.95, val);
            }
        }
        AudioVisualizerKind::BassPulse => {
            let energy = (audio.bass * 0.75 + audio.level * 0.45).clamp(0.0, 1.0);
            let base_hue = (time_sec * 25.0 + audio.treble * 120.0) % 360.0;
            for (i, led) in leds.iter_mut().enumerate() {
                let hue = (base_hue + (i as f64 * 45.0 / n as f64)) % 360.0;
                let val = if energy < 0.03 {
                    0.02
                } else {
                    energy.powf(1.1)
                };
                *led = RgbColor::from_hsv(hue, 0.96, val);
            }
        }
        AudioVisualizerKind::SymmetricVu => {
            let half = n.div_ceil(2);
            let lit_count = (audio.level * 1.15).clamp(0.0, 1.0) * half as f64;
            let denom = half.saturating_sub(1).max(1) as f64;
            for (i, led) in leds.iter_mut().enumerate() {
                let dist_from_end = i.min(n - 1 - i);
                let frac = dist_from_end as f64 / denom;
                let intensity = (lit_count - dist_from_end as f64).clamp(0.0, 1.0);
                let hue = if frac < 0.65 {
                    135.0 - (frac / 0.65) * 90.0
                } else {
                    45.0 - ((frac - 0.65) / 0.35) * 55.0
                };
                *led = if intensity <= 0.01 {
                    RgbColor::BLACK
                } else {
                    RgbColor::from_hsv(hue, 1.0, intensity)
                };
            }
        }
    }
}

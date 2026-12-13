# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.0.1] - 2026-12-13

### Added
- Initial release of **SyncRimLite** (`v0.0.1`).
- Native Windows ambient monitor backlight controller for ROBOBLOQ SyncLight USB HID strips (`VID: 1A86`, `PID: FE07`).
- **Screen Sync** mode with DXGI Desktop Duplication (GDI fallback), Black Bar Detection, multi-monitor support, and smoothing/saturation/gamma tuning.
- **Static Color** mode with RGB sliders, color wheel, and 10 ambient presets.
- **Effects** mode with 6 procedural animations (*Rainbow Wave*, *Breathing*, *Sunset Glow*, *Cyber Neon*, *Warm Fire*, *Ocean Pulse*).
- **Audio Reactive** mode via WASAPI loopback (*Spectrum Edge*, *Bass Pulse Glow*, *Symmetric VU Meter*).
- System Tray integration, Auto Sleep, optional daily Auto Schedule, Global Hotkeys (`Ctrl+Alt+L/S/A`), and Run at Windows Startup.
- CLI flags (`--minimized`, `--version` / `-v`, `--self-test`).
- Automatic migration from legacy `SyncLightLite` configuration and Startup registry entry.

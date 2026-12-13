# SyncRimLite

A lightweight, native Windows ambient monitor backlight controller for **ROBOBLOQ SyncLight** USB LED strips (`VID: 1A86`, `PID: FE07`).

Built with C# (.NET 10) and WinForms using direct DXGI Desktop Duplication, WASAPI audio loopback, and Win32 overlapped USB HID communication — designed to stay minimal in RAM/CPU usage while running quietly in the System Tray.

---

## Features

- **Screen Sync**
  - Fast GPU-backed capture via **DXGI Desktop Duplication** (with automatic GDI fallback).
  - Configurable target frame rate (`15–60 fps`) and multi-monitor selection.
  - Smooth **Black Bar Detection** for ultrawide / letterboxed movies.
  - Real-time tuning for **Smoothing**, **Saturation**, **Gamma**, **Brightness**, and edge **Sample Depth**.
- **Static Color**
  - RGB sliders, hex display, native Windows color wheel, and **10 curated ambient presets** (*Warm Lamp*, *Sunset*, *Cyber Cyan*, *Sakura*, *Neon Violet*, *Gaming Red*, *Emerald*, *Ocean*, *Soft Gold*, *Daylight*).
- **Built-in Effects**
  - 6 procedural animations with adjustable speed: *Rainbow Wave*, *Breathing*, *Sunset Glow*, *Cyber Neon*, *Warm Fire*, and *Ocean Pulse*.
- **Audio Reactive**
  - System audio visualization via **WASAPI loopback** with adjustable sensitivity: *Spectrum Edge (32-Band FFT)*, *Bass Pulse Glow*, and *Symmetric VU Meter*.
- **Lightweight & Hardware-Friendly**
  - Zero-allocation Run-Length Encoded (`SC` / `RB`) HID frame packing to minimize USB traffic.
  - Dirty-frame skipping (`Static Color` and `Off` modes consume ~0% CPU when idle).
  - Optional **USB 500mA Power Limiter** (caps `R + G + B` sum to `255` to protect standard USB 2.0 ports).
  - Supports **1–254 LEDs**, configurable per-edge LED counts, **CW / CCW** strip direction, and **RGB wire order** (`RGB`, `RBG`, `GRB`, `GBR`, `BRG`, `BGR`).
  - Supports the physical sync button on the hardware controller.
- **Windows Integration**
  - System Tray icon with quick mode switching and live LED monitor preview when open.
  - **Auto Sleep** turns LEDs off automatically when the display powers down, session locks, or PC suspends.
  - Optional **Auto Schedule** (daily ON/OFF timer, e.g. `19:00–06:00`) with manual override.
  - **Global Hotkeys** and optional **Run at Windows Startup** (`--minimized`).

---

## Supported Hardware

- **ROBOBLOQ SyncLight** USB HID LED controllers (`VID: 1A86`, `PID: FE07`, Interface `MI_00`), supporting 1–254 addressable LEDs.
- **Default LED Layout:** Configured out of the box for a typical 27" 3-sided 65-LED strip (`Left: 17`, `Top: 31`, `Right: 17`, `Bottom: 0`, Counter-Clockwise `Right → Top → Left`, `RGB`). Adjust your layout anytime in **Settings & Schedule**.

> **Note:** Close the official SyncLight app or any other controller software before launching SyncRimLite so nothing competes for the USB HID device.

---

## Global Hotkeys

| Shortcut | Action |
|---|---|
| `Ctrl + Alt + L` | Toggle Lights ON / OFF |
| `Ctrl + Alt + S` | Toggle Screen Sync / Static Color |
| `Ctrl + Alt + A` | Toggle Audio Reactive / Screen Sync |

Global hotkeys can be enabled or disabled in **Settings & Schedule**.

---

## CLI Options

```powershell
SyncRimLite.exe --minimized   # Launch hidden in the System Tray
SyncRimLite.exe --version     # Print application name and version (-v also supported)
SyncRimLite.exe --self-test   # Probe HID device, DXGI availability, protocol packet, and RAM usage
```

---

## Requirements & Building from Source

- **OS:** Windows 10 / Windows 11 (x64)
- **SDK:** [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0) (for building from source)

### Build & Run

```powershell
dotnet build -c Release SyncRimLite.csproj
dotnet run -c Release --project SyncRimLite.csproj
```

### Publish Standalone Single-File Executable

```powershell
dotnet publish SyncRimLite.csproj -c Release -r win-x64 --self-contained true `
  -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true `
  -p:DebugType=none -p:DebugSymbols=false -o publish/standalone
```

---

## Configuration

Settings are automatically saved to:

```text
%AppData%\SyncRimLite\config.json
```

If an earlier `%AppData%\SyncLightLite\config.json` configuration or Windows Startup entry exists, SyncRimLite automatically migrates it on first launch.

---

## Disclaimer

SyncRimLite is an independent, unofficial open-source controller and is not affiliated with or endorsed by ROBOBLOQ.

## License

Licensed under the [MIT License](LICENSE).

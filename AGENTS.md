# AGENTS.md — Bluetooth-Sound-Keep

## Project Overview

`Bluetooth-Sound-Keep` is a lightweight **Windows-only** desktop application built with **Rust + GPUI** and **CPAL (WASAPI)** that prevents Bluetooth speakers (such as the JBL Authentics 200) from automatically sleeping or disconnecting when idle.

It sends an inaudible, non-zero PCM audio heartbeat to either the system default output device or a specifically locked audio output device (e.g., `扬声器 (JBL Authentics 200)`), allowing users to switch headphones or other outputs without losing keep-alive on their Bluetooth speaker.

## Supported Platform

- **Windows only** (Windows 10 / 11). macOS and Linux are currently not supported; platform-specific integrations (single-instance mutex, window show/hide, registry autostart) rely directly on Win32 APIs.

## Tech Stack

- **Language**: Rust (Edition 2021)
- **UI Framework**: `gpui` (`0.3.0`) — GPU-accelerated native desktop UI
- **Audio Engine**: `cpal` (`0.18.2`) — Windows WASAPI output streams
- **System Tray**: `tray-icon` (`0.28.0`) — Windows system tray icon & context menu
- **Windows Integration**: `windows-sys` (`0.59`) — Single-instance mutex (`CreateMutexW`), HKCU startup registry (`RegOpenKeyExW` / `RegSetValueExW`), window show/hide helpers
- **Configuration**: `serde` + `toml` + `dirs` — stored at `%APPDATA%\Bluetooth-Sound-Keep\config.toml`

## Repository Layout

```text
D:\WS\Bluetooth-Sound-Keep\
├── Cargo.toml                 # Crate manifest & release profile
├── AGENTS.md                  # Agent & contributor guide (this file)
├── README.md                  # User documentation
└── src/
    ├── main.rs                # Entry point: single-instance mutex, tray thread, GPUI app boot
    ├── config.rs              # Persistent AppConfig (target device, signal mode, gain dB, autostart)
    ├── audio/
    │   ├── mod.rs             # Background AudioEngine worker thread, command channel, auto-reconnect
    │   ├── generator.rs       # Lock-free PCM signal synthesizer (16Hz sine / dither noise / pulse)
    │   └── device.rs          # WASAPI output device enumeration & matching
    ├── platform/
    │   ├── mod.rs             # Platform abstractions
    │   ├── autostart.rs       # Windows HKCU\Software\Microsoft\Windows\CurrentVersion\Run helper
    │   └── tray.rs            # Windows system tray icon + menu event pump
    └── ui/
        ├── mod.rs             # GPUI AppView (modern dark utility layout, state polling, actions)
        └── theme.rs           # Centralized color palette & spacing tokens
```

## Build & Run Commands

```powershell
# Type-check without full codegen
cargo check

# Debug build & run
cargo run

# Optimized release build
cargo build --release
# Output: target\release\Bluetooth-Sound-Keep.exe
```

## Architecture & Engineering Rules

1. **Strict UI / Audio Thread Separation**
   - `cpal::Stream` is not `Send` on all configurations and audio callbacks run on high-priority real-time WASAPI threads.
   - All `cpal` stream creation, device enumeration, and auto-reconnect loops live on a dedicated background worker thread in `src/audio/mod.rs`.
   - The GPUI UI thread communicates with the audio worker exclusively via non-blocking channels (`std::sync::mpsc`) and shared atomic/snapshot state (`Arc<Mutex<EngineSnapshot>>`). Never block the GPUI render thread on WASAPI calls.

2. **Zero-Click / Inaudible Signal Safety**
   - The real-time audio callback in `src/audio/generator.rs` must be allocation-free and lock-free (uses `f32`/`f64` phase accumulators and atomic parameters).
   - Gain is clamped strictly to `[-70.0, -30.0]` dBFS (default `-54.0` dBFS) so the keep-alive heartbeat never causes audible discomfort or speaker damage.

3. **Windows Single-Instance & Background Lifecycle**
   - `main.rs` acquires a named Windows mutex (`Local\Bluetooth-Sound-Keep-SingleInstance`) before launching GPUI.
   - Closing the main window hides it rather than terminating the process when "minimize to tray" is enabled; exiting via the tray menu performs a clean shutdown of the audio stream and tray icon.

4. **GPUI Styling Conventions**
   - Keep all colors and visual tokens centralized in `src/ui/theme.rs`.
   - Maintain a modern, high-contrast dark utility aesthetic: clear status indicators (emerald = active, amber = reconnecting/offline, zinc = paused), crisp 1px borders, rounded cards, and responsive hover states.
   - Prefer explicit `gpui` element IDs (`id(...)`) on interactive controls to ensure reliable click/hover state handling.

5. **Configuration Persistence**
   - Any user setting change (target device, mode, gain dB, autostart, minimize-to-tray) must persist immediately to `%APPDATA%\Bluetooth-Sound-Keep\config.toml` and never panic on I/O error (log/surface gracefully in the status footer).

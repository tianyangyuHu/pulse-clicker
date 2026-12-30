# PulseClicker

[![CI](https://github.com/tianyangyuHu/pulse-clicker/actions/workflows/ci.yml/badge.svg)](https://github.com/tianyangyuHu/pulse-clicker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/tianyangyuHu/pulse-clicker)](https://github.com/tianyangyuHu/pulse-clicker/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20x86__64-0078D6.svg)](https://www.microsoft.com/windows)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[简体中文](README.zh-CN.md)

**PulseClicker** is a lightweight, high-precision native Windows auto clicker built with **Rust**, **Win32 `SendInput`**, and **egui**. It ships as a single standalone executable with zero runtime dependencies.

## Features

- **Mouse 5 Buttons (Repeat / Pulse / Hold)**: Supports Left, Right, Middle, X1, and X2 across three trigger modes — high-speed **Repeat** (CPS + adjustable hold ms), **Pulse** (independent press/release ms with presets like `60/60 ms` for 20 TPS games & live Hz readout), and continuous **Hold** (stays pressed until stopped).
- **Mouse Wheel Scrolling**: Standard Windows vertical scroll direction (Up / Down).
- **Keyboard & Scan Code Injection (Repeat / Pulse / Hold)**: Supports arbitrary keys (with quick Space / Enter / LShift presets), DirectInput hardware scan codes with `E0` extended-key flags, adjustable hold duration (`0–200 ms`), **Pulse** cycling (`60/60 ms`, etc.), and continuous **Hold**.
- **Independent High-Precision Speed (1–2000 ops/sec)**: Uses `timeBeginPeriod(1)` with a hybrid sleep/spin loop for accurate intervals across actions.
- **Multi-Profile & TOML/JSON Portability**: Create, duplicate, rename, delete, import, and export profiles in both TOML and JSON formats.
- **AppData & Portable Mode**: Stores configuration in `%APPDATA%` by default, or switches automatically to portable mode when `config.toml` or `.portable` exists next to the executable.
- **Reliable Global Hotkeys & Self-Window Auto-Pause**: Dedicated `WH_KEYBOARD_LL` hook (defaults `F6` / `F7`) with lock-free VK filtering, `LLKHF_INJECTED` immunity, and automatic pause/release whenever PulseClicker itself is focused or hovered by the cursor.
- **Single-Instance Mutex**: Prevents accidental duplicate windows and brings the existing window back into focus.
- **One-Click Admin Restart**: Built-in **Restart as Administrator** UAC elevation to interact with elevated apps and games.

## Download

Grab the latest standalone `pulse-clicker-*-windows-x86_64.exe` and its `.sha256` checksum from the [Releases](../../releases) page.

## Build from Source

### Prerequisites

- Windows 10 / 11 (x86_64)
- [Rust toolchain](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`)

### Build with Cargo

```powershell
cargo build --release
```

The compiled binary will be at `target\release\pulse-clicker.exe`.

### Build with the Helper Script

```powershell
.\scripts\build-release.ps1
```

Optional parameters:

```powershell
# Skip tests and copy the built binary to a target path
.\scripts\build-release.ps1 -SkipTests -CopyTo "C:\Tools\pulse-clicker.exe"
```

## Project Structure

```text
pulse-clicker/
├── .github/workflows/   # CI and Release GitHub Actions workflows
├── assets/              # Application icon resources
├── scripts/             # Build and asset helper scripts
├── src/                 # Rust application, config, UI, and Win32 modules
├── build.rs             # Windows resource embedding
├── Cargo.toml           # Crate manifest and release profile
├── CHANGELOG.md         # Release history
└── LICENSE              # MIT License
```

## License

Licensed under the [MIT License](LICENSE).

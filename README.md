# PulseClicker

[![Platform](https://img.shields.io/badge/platform-Windows%20x86__64-0078D6.svg)](https://www.microsoft.com/windows)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[简体中文](README.zh-CN.md)

**PulseClicker** is a lightweight, high-precision native Windows auto clicker built with **Rust**, **Win32 `SendInput`**, and **egui**. It ships as a single standalone executable with zero runtime dependencies.

## Features

- **Mouse Click & Hold (5 Buttons)**: Supports Left, Right, Middle, X1, and X2 mouse buttons in either repeated single-click or hold-and-release mode.
- **Mouse Wheel Scrolling**: Standard Windows vertical scroll direction (Up / Down).
- **Keyboard & Scan Code Injection**: Supports arbitrary virtual keys with DirectInput hardware scan codes and `E0` extended-key flags for high game compatibility.
- **Independent High-Precision Speed (1–2000 ops/sec)**: Uses `timeBeginPeriod(1)` with a hybrid sleep/spin loop for accurate intervals across actions.
- **Multi-Profile & TOML/JSON Portability**: Create, duplicate, rename, delete, import, and export profiles in both TOML and JSON formats.
- **AppData & Portable Mode**: Stores configuration in `%APPDATA%` by default, or switches automatically to portable mode when `config.toml` or `.portable` exists next to the executable.
- **Reliable Global Hotkeys**: Dedicated `WH_KEYBOARD_LL` hook (defaults `F6` / `F7`) with `LLKHF_INJECTED` filtering and anti-repeat debounce so injected keys never trigger your own hotkeys.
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

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-31

### Added
- **Native Windows `SendInput` Engine**:
  - 5-button mouse support (Left, Right, Middle, X1, X2) with unified **Repeat / Pulse / Hold** modes (adjustable hold ms, `60/60 ms` game-tick pulse presets with live Hz readout, and continuous hold lock).
  - Standard Windows mouse wheel scrolling (up/down direction).
  - Arbitrary keyboard key injection (with Space / Enter / LShift presets) supporting **Repeat / Pulse / Hold**, adjustable repeat hold duration (`0–200 ms`), DirectInput hardware scan codes, and `KEYEVENTF_EXTENDEDKEY` (`E0`) flags.
- **Global Hotkey Hook (`WH_KEYBOARD_LL`)**:
  - Dedicated low-level keyboard hook filtering self-injected events via `LLKHF_INJECTED` and preventing key-repeat misfires with anti-repeat debounce.
- **High-Precision Timing**:
  - `timeBeginPeriod(1)` multimedia timer resolution paired with hybrid sleep/spin waiting, supporting 1–2000 operations per second.
- **Configuration & Multi-Profile Management**:
  - Create, duplicate, rename, delete, import, and export profiles in both TOML and JSON formats.
  - Automatic `%APPDATA%` storage with portable mode support (`config.toml` or `.portable` alongside the executable).
- **Single-Instance Guard**:
  - Named Windows mutex preventing duplicate instances and restoring focus to the existing window on relaunch.
- **On-Demand UAC Elevation**:
  - Built-in "Restart as Administrator" action for automating elevated applications and games.
- **Native Desktop UI**:
  - Lightweight Win32 + `eframe`/`egui` interface bundled into a single standalone Windows executable.

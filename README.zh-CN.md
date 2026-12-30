# PulseClicker

[![CI](https://github.com/tianyangyuHu/pulse-clicker/actions/workflows/ci.yml/badge.svg)](https://github.com/tianyangyuHu/pulse-clicker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/tianyangyuHu/pulse-clicker)](https://github.com/tianyangyuHu/pulse-clicker/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20x86__64-0078D6.svg)](https://www.microsoft.com/windows)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

[English](README.md)

**PulseClicker** 是一款基于 **Rust**、**Win32 `SendInput`** 与 **egui** 构建的轻量级高精度 Windows 原生连点器，编译为单个独立可执行文件，无需额外运行时依赖。

## 核心特性

- **鼠标五键三态触发（连点 / 脉冲 / 按住）**：支持左键、右键、中键、侧键 1/2，提供高频**连点**（CPS + 可调按住时长）、**脉冲**循环（独立配置按下/松开 ms，内置 `60/60 ms` 蹲起等快捷档位并实时显示等效速率）以及真·**持续按住**（按下不松直到停止）。
- **标准滚轮滚动**：遵循 Windows 标准滚轮方向（向上 / 向下）连续触发。
- **键盘按键三态触发与扫描码**：支持任意键（内置空格 / 回车 / `LShift` 预设）、DirectInput 硬件扫描码及 `E0` 扩展键，且连按支持自定义按住时长（`0–200 ms`），同样支持**脉冲**与**持续按住**。
- **独立高精度速率（1–2000 次/秒）**：结合 `timeBeginPeriod(1)` 与混合休眠/自旋等待机制，为不同动作提供独立、稳定的触发速率。
- **多配置档与 TOML/JSON 导入导出**：支持新建、复制、重命名、删除配置档，以及 TOML 与 JSON 格式的导入导出。
- **AppData 与绿色便携双模式**：默认将配置保存在 `%APPDATA%`；当程序同级目录存在 `config.toml` 或 `.portable` 文件时自动切换为便携模式。
- **全局热键防抖与本窗自动暂停**：独立 `WH_KEYBOARD_LL` 低级键盘钩子（默认 `F6` / `F7`），无锁热键过滤并免疫 `LLKHF_INJECTED` 自身注入；当连点器位于活动前台或鼠标悬停于本窗口时自动暂停并松键，切回目标窗口即时恢复。
- **单实例互斥保护**：防止重复多开，再次启动时自动唤醒并置顶已有窗口。
- **一键管理员重启**：内置 UAC 提权重启按钮（「以管理员重启」），轻松应对以管理员权限运行的游戏或窗口。

## 下载使用

前往 [Releases](../../releases) 页面下载最新的独立可执行文件 `pulse-clicker-*-windows-x86_64.exe` 及对应的 `.sha256` 校验文件即可直接运行。

## 从源码构建

### 环境要求

- Windows 10 / 11 (x86_64)
- [Rust 工具链](https://rustup.rs/)（`stable-x86_64-pc-windows-msvc`）

### 使用 Cargo 构建

```powershell
cargo build --release
```

编译产物位于 `target\release\pulse-clicker.exe`。

### 使用构建脚本

```powershell
.\scripts\build-release.ps1
```

可选参数示例：

```powershell
# 跳过测试并将构建产物复制到指定路径
.\scripts\build-release.ps1 -SkipTests -CopyTo "C:\Tools\pulse-clicker.exe"
```

## 项目结构

```text
pulse-clicker/
├── .github/workflows/   # GitHub Actions CI 与发布工作流
├── assets/              # 应用图标资源
├── scripts/             # 本地构建与资源生成脚本
├── src/                 # Rust 主程序、配置管理、界面与 Win32 引擎模块
├── build.rs             # Windows 资源嵌入脚本
├── Cargo.toml           # Crate 清单与 Release 编译优化配置
├── CHANGELOG.md         # 版本变更记录
└── LICENSE              # MIT 开源许可证
```

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。

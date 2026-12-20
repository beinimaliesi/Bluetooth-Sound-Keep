# Bluetooth-Sound-Keep

基于 **Rust + GPUI + CPAL (WASAPI / CoreAudio)** 开发的现代化跨平台（**Windows & macOS**）蓝牙音响防休眠工具。

通过向系统默认音频输出或指定的蓝牙音响（例如 `JBL Authentics 200`）发送人耳不可闻的微弱 PCM 音频心跳，防止蓝牙音响在电脑空闲时自动休眠断连。

## 核心特性

- **跨平台支持**：原生支持 **Windows 10/11 (WASAPI)** 与 **macOS 12+ (CoreAudio，Apple Silicon + Intel 通用)**。
- **定向设备锁定**：直接绑定指定蓝牙音响，即使电脑切换耳机播放声音，蓝牙音响依然保持在线不休眠。
- **三种保活波形**：
  - `16Hz 低频`：默认超低频正弦波，低于人耳和音响发声下限。
  - `微弱底噪`：18Hz + 极低电平白噪，适配严格静音检测芯片。
  - `间歇脉冲`：每 60 秒发送 1 秒微弱心跳，其余时间静音待机。
- **增益微调**：支持 `-70 dBFS` 到 `-30 dBFS` 区间调节。
- **Google Material 3 控制台界面 & 双语 i18n**：横向双栏一屏控制、实时电平可视化、右上角一键切换简体中文 / English。
- **后台静默驻留**：系统托盘 / macOS 菜单栏图标、单实例保护、断线自动重连、开机静默自启（Windows 注册表 / macOS LaunchAgent）。

## 安装与下载

前往 [Releases](https://github.com/beinimaliesi/Bluetooth-Sound-Keep/releases) 下载对应平台安装包：

- **Windows**：`Bluetooth-Sound-Keep-vX.Y.Z-windows-x86_64-setup.exe`（安装包）或 `-portable.zip`（便携版）
- **macOS**：`Bluetooth-Sound-Keep-vX.Y.Z-macos-universal.dmg`（拖拽到 Applications 即可；首次打开若提示未签名开发者，请在“系统设置 → 隐私与安全性”中点击“仍要打开”）

## 本地构建

```bash
# 开发检查
cargo check

# 编译 Release 可执行文件
cargo build --release
```

配置文件位置：
- **Windows**：`%APPDATA%\Bluetooth-Sound-Keep\config.toml`
- **macOS**：`~/Library/Application Support/Bluetooth-Sound-Keep/config.toml`

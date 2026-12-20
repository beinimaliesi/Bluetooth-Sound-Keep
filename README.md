# Bluetooth-Sound-Keep

基于 **Rust + GPUI + CPAL (WASAPI)** 开发的现代化 Windows 蓝牙音响防休眠工具。

通过向系统默认音频输出或指定的蓝牙音响（例如 `扬声器 (JBL Authentics 200)`）发送人耳不可闻的微弱 PCM 音频心跳，防止蓝牙音响在电脑空闲时自动休眠断连。

## 核心特性

- **定向设备锁定**：通过 WASAPI 直接绑定指定蓝牙音响，即使电脑切换耳机播放声音，蓝牙音响依然保持在线不休眠。
- **三种保活波形**：
  - `16Hz 低频`：默认超低频正弦波，低于人耳和音响发声下限。
  - `微弱底噪`：18Hz + 极低电平白噪，适配严格静音检测芯片。
  - `间歇脉冲`：每 60 秒发送 1 秒微弱心跳。
- **增益微调**：支持 `-70 dBFS` 到 `-30 dBFS` 区间调节。
- **现代化 GPUI 界面**：暗色卡片布局、自定义无边框标题栏、状态指示灯、连续保活计时。
- **系统托盘与开机静默自启**：支持关闭窗口最小化到托盘、单实例保护、断线自动重连。

## 构建与运行

```powershell
# 开发检查
cargo check

# 编译 Release 可执行文件
cargo build --release

# 启动
.\target\release\Bluetooth-Sound-Keep.exe
```

配置文件保存在：`%APPDATA%\Bluetooth-Sound-Keep\config.toml`。

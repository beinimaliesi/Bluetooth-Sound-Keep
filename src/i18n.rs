use crate::audio::{EngineEvent, EngineStatus};
use crate::config::SignalMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    ZhCn,
    En,
}

impl Language {
    pub fn toggle(self) -> Self {
        match self {
            Language::ZhCn => Language::En,
            Language::En => Language::ZhCn,
        }
    }

    pub fn switch_label(self) -> &'static str {
        match self {
            Language::ZhCn => "EN",
            Language::En => "中文",
        }
    }
}

pub struct Strings {
    pub lang: Language,
}

impl Strings {
    pub fn new(lang: Language) -> Self {
        Self { lang }
    }

    pub fn is_en(&self) -> bool {
        self.lang == Language::En
    }

    pub fn status_tag(&self, status: EngineStatus) -> &'static str {
        match status {
            EngineStatus::Running => "ACTIVE",
            EngineStatus::WaitingForDevice => "WAITING",
            EngineStatus::Paused => "PAUSED",
            EngineStatus::Error => "ERROR",
        }
    }

    pub fn status_label(&self, status: EngineStatus) -> &'static str {
        match (self.lang, status) {
            (Language::ZhCn, EngineStatus::Running) => "保活运行中",
            (Language::ZhCn, EngineStatus::WaitingForDevice) => "等待音响连接",
            (Language::ZhCn, EngineStatus::Paused) => "已暂停保活",
            (Language::ZhCn, EngineStatus::Error) => "音频通道异常",
            (Language::En, EngineStatus::Running) => "Keep-Alive Active",
            (Language::En, EngineStatus::WaitingForDevice) => "Waiting for Device",
            (Language::En, EngineStatus::Paused) => "Paused",
            (Language::En, EngineStatus::Error) => "Audio Error",
        }
    }

    pub fn uptime_subtitle(&self, status: EngineStatus) -> String {
        let label = self.status_label(status);
        if self.is_en() {
            format!("{label} · Uptime")
        } else {
            format!("{label} · 连续保活")
        }
    }

    pub fn power_button(&self, status: EngineStatus) -> &'static str {
        match (self.lang, status) {
            (Language::ZhCn, EngineStatus::Running | EngineStatus::WaitingForDevice) => "暂停",
            (Language::ZhCn, EngineStatus::Paused) => "启动",
            (Language::ZhCn, EngineStatus::Error) => "重试",
            (Language::En, EngineStatus::Running | EngineStatus::WaitingForDevice) => "Pause",
            (Language::En, EngineStatus::Paused) => "Start",
            (Language::En, EngineStatus::Error) => "Retry",
        }
    }

    pub fn autostart_title(&self) -> &'static str {
        if self.is_en() { "Launch at Login" } else { "开机静默自启" }
    }

    pub fn autostart_desc(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if self.is_en() { "Start minimized in menu bar" } else { "登录后自动驻留菜单栏" }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.is_en() { "Start minimized in system tray" } else { "登录后自动驻留托盘" }
        }
    }

    pub fn autostart_notice(&self, enabled: bool) -> &'static str {
        match (self.lang, enabled) {
            (Language::ZhCn, true) => "已开启开机静默自启",
            (Language::ZhCn, false) => "已关闭开机自启",
            (Language::En, true) => "Launch at login enabled",
            (Language::En, false) => "Launch at login disabled",
        }
    }

    pub fn close_to_tray_title(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if self.is_en() { "Hide to Menu Bar" } else { "关闭隐藏到菜单栏" }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.is_en() { "Close to Tray" } else { "关闭最小化托盘" }
        }
    }

    pub fn close_to_tray_desc(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if self.is_en() { "Keep active in menu bar; quit from menu" } else { "关闭窗口保持保活，菜单栏退出" }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.is_en() { "Keep active in tray; quit from menu" } else { "点 × 后台保活，托盘退出" }
        }
    }

    pub fn device_section_title(&self) -> &'static str {
        if self.is_en() { "Output Device Lock" } else { "输出设备锁定" }
    }

    pub fn device_count(&self, count: usize) -> String {
        if self.is_en() {
            if count == 1 {
                "1 device".to_string()
            } else {
                format!("{count} devices")
            }
        } else {
            format!("{count} 台")
        }
    }

    pub fn refresh_devices(&self) -> &'static str {
        if self.is_en() { "Refresh" } else { "刷新设备" }
    }

    pub fn follow_default(&self) -> &'static str {
        if self.is_en() { "Follow System Default Output" } else { "跟随系统默认输出设备" }
    }

    pub fn badge_selected(&self) -> &'static str {
        if self.is_en() { "Active" } else { "已选中" }
    }

    pub fn badge_auto(&self) -> &'static str {
        if self.is_en() { "Auto" } else { "自动" }
    }

    pub fn badge_locked(&self) -> &'static str {
        if self.is_en() { "Locked" } else { "已锁定" }
    }

    pub fn badge_bluetooth(&self) -> &'static str {
        if self.is_en() { "BT" } else { "蓝牙" }
    }

    pub fn badge_default(&self) -> &'static str {
        if self.is_en() { "Default" } else { "默认" }
    }

    pub fn badge_audio(&self) -> &'static str {
        if self.is_en() { "Audio" } else { "音频" }
    }

    pub fn signal_section_title(&self) -> &'static str {
        if self.is_en() { "Keep-Alive Signal" } else { "保活信号策略" }
    }

    pub fn mode_label(&self, mode: SignalMode) -> &'static str {
        match (self.lang, mode) {
            (Language::ZhCn, SignalMode::SubBassSine) => "16Hz 低频",
            (Language::ZhCn, SignalMode::EnhancedNoise) => "微弱底噪",
            (Language::ZhCn, SignalMode::IntermittentPulse) => "间歇脉冲",
            (Language::En, SignalMode::SubBassSine) => "16Hz Sub-Bass",
            (Language::En, SignalMode::EnhancedNoise) => "Faint Dither",
            (Language::En, SignalMode::IntermittentPulse) => "60s Pulse",
        }
    }

    pub fn mode_desc(&self, mode: SignalMode) -> &'static str {
        match (self.lang, mode) {
            (Language::ZhCn, SignalMode::SubBassSine) => {
                "16Hz 超低频正弦波，低于人耳与音响发声下限"
            }
            (Language::ZhCn, SignalMode::EnhancedNoise) => {
                "18Hz 低频 + 极微弱白噪，适配严格静音检测芯片"
            }
            (Language::ZhCn, SignalMode::IntermittentPulse) => {
                "每 60 秒发送 1 秒微弱心跳，其余时间静音待机"
            }
            (Language::En, SignalMode::SubBassSine) => {
                "Inaudible 16Hz sub-bass sine below hearing & speaker roll-off"
            }
            (Language::En, SignalMode::EnhancedNoise) => {
                "18Hz sine + ultra-low dither noise for strict speaker DSPs"
            }
            (Language::En, SignalMode::IntermittentPulse) => {
                "1-second gentle heartbeat every 60 seconds, silent in between"
            }
        }
    }

    pub fn tray_show(&self) -> &'static str {
        if self.is_en() { "Open Panel" } else { "打开主面板" }
    }

    pub fn tray_pause(&self) -> &'static str {
        if self.is_en() { "Pause Keep-Alive" } else { "暂停保活" }
    }

    pub fn tray_resume(&self) -> &'static str {
        if self.is_en() { "Resume Keep-Alive" } else { "恢复保活" }
    }

    pub fn tray_exit(&self) -> &'static str {
        if self.is_en() { "Quit" } else { "退出" }
    }

    pub fn tray_tooltip(&self, status: EngineStatus, device_name: Option<&str>) -> String {
        let dev = device_name.unwrap_or(if self.is_en() {
            "Default Output"
        } else {
            "默认输出"
        });
        match (self.lang, status) {
            (Language::ZhCn, EngineStatus::Running) => {
                format!("Bluetooth-Sound-Keep — 保活中 ({dev})")
            }
            (Language::ZhCn, EngineStatus::WaitingForDevice) => {
                format!("Bluetooth-Sound-Keep — 等待重连 ({dev})")
            }
            (Language::ZhCn, EngineStatus::Paused) => "Bluetooth-Sound-Keep — 已暂停".to_string(),
            (Language::ZhCn, EngineStatus::Error) => "Bluetooth-Sound-Keep — 音频异常".to_string(),
            (Language::En, EngineStatus::Running) => {
                format!("Bluetooth-Sound-Keep — Active ({dev})")
            }
            (Language::En, EngineStatus::WaitingForDevice) => {
                format!("Bluetooth-Sound-Keep — Waiting ({dev})")
            }
            (Language::En, EngineStatus::Paused) => "Bluetooth-Sound-Keep — Paused".to_string(),
            (Language::En, EngineStatus::Error) => "Bluetooth-Sound-Keep — Audio Error".to_string(),
        }
    }

    pub fn format_event(&self, event: &EngineEvent) -> String {
        let text = match (self.lang, event) {
            (Language::ZhCn, EngineEvent::Initializing) => "正在初始化音频引擎...".to_string(),
            (Language::En, EngineEvent::Initializing) => "Initializing audio engine...".to_string(),
            (Language::ZhCn, EngineEvent::Paused) => "已暂停音频保活".to_string(),
            (Language::En, EngineEvent::Paused) => "Audio keep-alive paused".to_string(),
            (Language::ZhCn, EngineEvent::ModeChanged(m)) => {
                format!("已切换模式：{}", self.mode_label(*m))
            }
            (Language::En, EngineEvent::ModeChanged(m)) => {
                format!("Signal mode: {}", self.mode_label(*m))
            }
            (Language::ZhCn, EngineEvent::DevicesRefreshed) => "已刷新音频输出设备列表".to_string(),
            (Language::En, EngineEvent::DevicesRefreshed) => "Output device list refreshed".to_string(),
            (Language::ZhCn, EngineEvent::DeviceOffline) => "目标设备离线，等待重连...".to_string(),
            (Language::En, EngineEvent::DeviceOffline) => {
                "Target device offline, waiting to reconnect...".to_string()
            }
            (Language::ZhCn, EngineEvent::ConfigReadFailed(dev)) => {
                format!("无法读取设备配置：{dev}")
            }
            (Language::En, EngineEvent::ConfigReadFailed(dev)) => {
                format!("Failed to read device config: {dev}")
            }
            (Language::ZhCn, EngineEvent::UnsupportedFormat) => "不支持的音频采样格式".to_string(),
            (Language::En, EngineEvent::UnsupportedFormat) => {
                "Unsupported audio sample format".to_string()
            }
            (Language::ZhCn, EngineEvent::BoundDevice(dev)) => format!("已绑定 {dev}"),
            (Language::En, EngineEvent::BoundDevice(dev)) => format!("Bound to {dev}"),
            (Language::ZhCn, EngineEvent::StreamStartFailed) => {
                "启动音频流失败，等待重试...".to_string()
            }
            (Language::En, EngineEvent::StreamStartFailed) => {
                "Failed to start audio stream, retrying...".to_string()
            }
            (Language::ZhCn, EngineEvent::DeviceBusy) => "设备正忙或已断开，等待重连...".to_string(),
            (Language::En, EngineEvent::DeviceBusy) => {
                "Device busy or disconnected, reconnecting...".to_string()
            }
        };
        text
    }
}

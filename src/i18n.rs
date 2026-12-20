use crate::audio::{EngineEvent, EngineStatus};
use crate::config::{SignalWaveform, TriggerPolicy};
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
            EngineStatus::SmartIdleBackoff => "SMART IDLE",
            EngineStatus::WaitingForDevice => "WAITING",
            EngineStatus::Paused => "PAUSED",
            EngineStatus::Error => "ERROR",
        }
    }

    pub fn status_label(&self, status: EngineStatus) -> &'static str {
        match (self.lang, status) {
            (Language::ZhCn, EngineStatus::Running) => "保活运行中",
            (Language::ZhCn, EngineStatus::SmartIdleBackoff) => "检测到系统有声",
            (Language::ZhCn, EngineStatus::WaitingForDevice) => "等待音响连接",
            (Language::ZhCn, EngineStatus::Paused) => "已暂停保活",
            (Language::ZhCn, EngineStatus::Error) => "音频通道异常",
            (Language::En, EngineStatus::Running) => "Keep-Alive Active",
            (Language::En, EngineStatus::SmartIdleBackoff) => "Audio Detected",
            (Language::En, EngineStatus::WaitingForDevice) => "Waiting for Device",
            (Language::En, EngineStatus::Paused) => "Paused",
            (Language::En, EngineStatus::Error) => "Audio Error",
        }
    }

    pub fn uptime_subtitle(&self, status: EngineStatus) -> String {
        let label = self.status_label(status);
        match (self.lang, status) {
            (Language::ZhCn, EngineStatus::SmartIdleBackoff) => format!("{label} · 自动退避"),
            (Language::En, EngineStatus::SmartIdleBackoff) => format!("{label} · Backoff"),
            (Language::En, _) => format!("{label} · Uptime"),
            (Language::ZhCn, _) => format!("{label} · 连续保活"),
        }
    }

    pub fn power_button(&self, status: EngineStatus) -> &'static str {
        match (self.lang, status) {
            (
                Language::ZhCn,
                EngineStatus::Running | EngineStatus::SmartIdleBackoff | EngineStatus::WaitingForDevice,
            ) => "暂停",
            (Language::ZhCn, EngineStatus::Paused) => "启动",
            (Language::ZhCn, EngineStatus::Error) => "重试",
            (
                Language::En,
                EngineStatus::Running | EngineStatus::SmartIdleBackoff | EngineStatus::WaitingForDevice,
            ) => "Pause",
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

    pub fn start_minimized_title(&self) -> &'static str {
        if self.is_en() { "Start Minimized" } else { "启动时最小化" }
    }

    pub fn start_minimized_desc(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if self.is_en() { "Hide directly to menu bar on launch" } else { "打开应用直接隐藏到菜单栏" }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if self.is_en() { "Hide directly to tray on launch" } else { "打开应用直接隐藏到托盘" }
        }
    }

    pub fn tab_devices(&self) -> &'static str {
        if self.is_en() { "Output Devices" } else { "输出设备" }
    }

    pub fn tab_strategy(&self) -> &'static str {
        if self.is_en() { "Strategy & Params" } else { "策略与参数" }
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

    pub fn current_strategy_label(&self) -> &'static str {
        if self.is_en() { "Active Keep-Alive Strategy" } else { "当前保活策略" }
    }

    pub fn adjust_params_cta(&self) -> &'static str {
        if self.is_en() { "Tune →" } else { "调整参数 →" }
    }

    pub fn trigger_section_title(&self) -> &'static str {
        if self.is_en() { "1. Trigger Policy" } else { "1. 触发策略" }
    }

    pub fn waveform_section_title(&self) -> &'static str {
        if self.is_en() { "2. Signal Waveform" } else { "2. 信号波形" }
    }

    pub fn gain_section_title(&self) -> &'static str {
        if self.is_en() { "3. Output Gain" } else { "3. 输出增益" }
    }

    pub fn trigger_label(&self, policy: TriggerPolicy) -> &'static str {
        match (self.lang, policy) {
            (Language::ZhCn, TriggerPolicy::Continuous) => "持续",
            (Language::ZhCn, TriggerPolicy::Intermittent) => "定时脉冲",
            (Language::ZhCn, TriggerPolicy::SmartIdle) => "智能静音",
            (Language::ZhCn, TriggerPolicy::StreamOnly) => "纯通道",
            (Language::En, TriggerPolicy::Continuous) => "Continuous",
            (Language::En, TriggerPolicy::Intermittent) => "Pulse",
            (Language::En, TriggerPolicy::SmartIdle) => "Smart Idle",
            (Language::En, TriggerPolicy::StreamOnly) => "Stream Only",
        }
    }

    pub fn trigger_badge(&self, policy: TriggerPolicy) -> &'static str {
        match (self.lang, policy) {
            (Language::ZhCn, TriggerPolicy::Continuous) => "全时输出",
            (Language::ZhCn, TriggerPolicy::Intermittent) => "低功耗",
            (Language::ZhCn, TriggerPolicy::SmartIdle) => "有声自动退避",
            (Language::ZhCn, TriggerPolicy::StreamOnly) => "零能量静音流",
            (Language::En, TriggerPolicy::Continuous) => "Always On",
            (Language::En, TriggerPolicy::Intermittent) => "Low Power",
            (Language::En, TriggerPolicy::SmartIdle) => "Auto Backoff",
            (Language::En, TriggerPolicy::StreamOnly) => "Zero PCM",
        }
    }

    pub fn trigger_desc(&self, policy: TriggerPolicy) -> &'static str {
        match (self.lang, policy) {
            (Language::ZhCn, TriggerPolicy::Continuous) => {
                "音频流持续输出保活信号，适合防断要求极高的音箱"
            }
            (Language::ZhCn, TriggerPolicy::Intermittent) => {
                "按固定周期发送短暂心跳脉冲，其余时间输出静音"
            }
            (Language::ZhCn, TriggerPolicy::SmartIdle) => {
                "监测目标设备电平，仅在连续静音超时后才发送保活信号"
            }
            (Language::ZhCn, TriggerPolicy::StreamOnly) => {
                "仅维持 WASAPI/A2DP 音频通道打开，发送全 0 样本"
            }
            (Language::En, TriggerPolicy::Continuous) => {
                "Continuously emit keep-alive signal for strict sleep timers"
            }
            (Language::En, TriggerPolicy::Intermittent) => {
                "Send short periodic heartbeats and stay silent in between"
            }
            (Language::En, TriggerPolicy::SmartIdle) => {
                "Back off while system audio plays; resume after silence threshold"
            }
            (Language::En, TriggerPolicy::StreamOnly) => {
                "Keep the audio stream open with zero-energy silent PCM frames"
            }
        }
    }

    pub fn waveform_label(&self, wf: SignalWaveform) -> &'static str {
        match (self.lang, wf) {
            (Language::ZhCn, SignalWaveform::SubBassSine) => "次低频",
            (Language::ZhCn, SignalWaveform::PinkNoise) => "粉红噪声",
            (Language::ZhCn, SignalWaveform::DitheredSine) => "正弦+抖动",
            (Language::ZhCn, SignalWaveform::Ultrasonic) => "超声波",
            (Language::En, SignalWaveform::SubBassSine) => "Sub-Bass",
            (Language::En, SignalWaveform::PinkNoise) => "Pink Noise",
            (Language::En, SignalWaveform::DitheredSine) => "Dither Sine",
            (Language::En, SignalWaveform::Ultrasonic) => "Ultrasonic",
        }
    }

    pub fn waveform_tip(&self, wf: SignalWaveform) -> &'static str {
        match (self.lang, wf) {
            (Language::ZhCn, SignalWaveform::SubBassSine) => "低于人耳与扬声器发声下限",
            (Language::ZhCn, SignalWaveform::PinkNoise) => {
                "宽带 1/f 粉红噪声，穿透音箱高通/低通滤波，兼容性最佳"
            }
            (Language::ZhCn, SignalWaveform::DitheredSine) => "低频叠加白噪，适配严格 DSP",
            (Language::ZhCn, SignalWaveform::Ultrasonic) => "需采样率 ≥ 48kHz，避免低频共振",
            (Language::En, SignalWaveform::SubBassSine) => "Below hearing & speaker roll-off",
            (Language::En, SignalWaveform::PinkNoise) => {
                "Broadband 1/f noise bypasses high/low-pass speaker DSP filters"
            }
            (Language::En, SignalWaveform::DitheredSine) => "Low sine + dither for strict DSPs",
            (Language::En, SignalWaveform::Ultrasonic) => "Best at ≥48kHz, avoids bass hum",
        }
    }

    pub fn stream_only_hint(&self) -> &'static str {
        if self.is_en() { "Silent stream (no waveform)" } else { "纯静音流无需波形" }
    }

    pub fn param_idle_threshold(&self) -> &'static str {
        if self.is_en() { "Idle" } else { "静音阈值" }
    }

    pub fn param_period(&self) -> &'static str {
        if self.is_en() { "Period" } else { "周期" }
    }

    pub fn param_duration(&self) -> &'static str {
        if self.is_en() { "Pulse" } else { "脉宽" }
    }

    pub fn param_fade(&self) -> &'static str {
        if self.is_en() { "Fade" } else { "淡入淡出" }
    }

    pub fn param_freq(&self) -> &'static str {
        if self.is_en() { "Freq" } else { "频率" }
    }

    pub fn param_noise_ratio(&self) -> &'static str {
        if self.is_en() { "Noise" } else { "噪声比" }
    }

    pub fn scope_label(&self, status: EngineStatus, policy: TriggerPolicy, wf: SignalWaveform) -> String {
        let prefix = if self.is_en() { "Live" } else { "实时波形" };
        match status {
            EngineStatus::Paused => {
                if self.is_en() { format!("{prefix} · Paused") } else { format!("{prefix} · 已暂停") }
            }
            EngineStatus::WaitingForDevice => {
                if self.is_en() { format!("{prefix} · Waiting") } else { format!("{prefix} · 等待设备") }
            }
            EngineStatus::Error => {
                if self.is_en() { format!("{prefix} · Error") } else { format!("{prefix} · 通道异常") }
            }
            EngineStatus::SmartIdleBackoff => {
                if self.is_en() { format!("{prefix} · Backoff") } else { format!("{prefix} · 系统有声退避") }
            }
            EngineStatus::Running => {
                if policy == TriggerPolicy::StreamOnly {
                    if self.is_en() { format!("{prefix} · Silent Stream") } else { format!("{prefix} · 纯静音通道") }
                } else {
                    format!("{prefix} · {}", self.waveform_label(wf))
                }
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

    pub fn about_platform_label(&self) -> &'static str {
        if self.is_en() { "Platform" } else { "运行平台" }
    }

    pub fn about_close(&self) -> &'static str {
        if self.is_en() { "Close" } else { "关闭" }
    }

    pub fn update_check_btn(&self) -> &'static str {
        if self.is_en() { "Check for Updates" } else { "检查更新" }
    }

    pub fn update_checking(&self) -> &'static str {
        if self.is_en() { "Checking..." } else { "正在检查..." }
    }

    pub fn update_up_to_date(&self, ver: &str) -> String {
        if self.is_en() {
            format!("Already up to date (v{ver})")
        } else {
            format!("当前已是最新版本 (v{ver})")
        }
    }

    pub fn update_check_failed(&self) -> &'static str {
        if self.is_en() {
            "Update check failed — please check network"
        } else {
            "检查更新失败，请检查网络连接"
        }
    }

    pub fn update_modal_title(&self) -> &'static str {
        if self.is_en() { "Update Available" } else { "发现新版本" }
    }

    pub fn update_modal_desc(&self) -> &'static str {
        if self.is_en() {
            "A new version is ready on GitHub Releases. Open your browser to download the latest installer or portable package."
        } else {
            "GitHub Releases 已发布新版本，点击下方按钮可在浏览器中前往下载最新版安装包或便携版。"
        }
    }

    pub fn update_current_label(&self) -> &'static str {
        if self.is_en() { "Current" } else { "当前版本" }
    }

    pub fn update_latest_label(&self) -> &'static str {
        if self.is_en() { "Latest" } else { "最新版本" }
    }

    pub fn update_download_btn(&self) -> &'static str {
        if self.is_en() { "Download on GitHub ↗" } else { "前往 GitHub 下载 ↗" }
    }

    pub fn update_skip_btn(&self) -> &'static str {
        if self.is_en() { "Skip Version" } else { "忽略此版本" }
    }

    pub fn update_later_btn(&self) -> &'static str {
        if self.is_en() { "Later" } else { "稍后提醒" }
    }

    pub fn update_skipped_notice(&self, ver: &str) -> String {
        if self.is_en() {
            format!("Skipped update v{ver}")
        } else {
            format!("已忽略版本 v{ver}")
        }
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
            (Language::ZhCn, EngineStatus::SmartIdleBackoff) => {
                format!("Bluetooth-Sound-Keep — 检测到播放 · 自动退避 ({dev})")
            }
            (Language::ZhCn, EngineStatus::WaitingForDevice) => {
                format!("Bluetooth-Sound-Keep — 等待重连 ({dev})")
            }
            (Language::ZhCn, EngineStatus::Paused) => "Bluetooth-Sound-Keep — 已暂停".to_string(),
            (Language::ZhCn, EngineStatus::Error) => "Bluetooth-Sound-Keep — 音频异常".to_string(),
            (Language::En, EngineStatus::Running) => {
                format!("Bluetooth-Sound-Keep — Active ({dev})")
            }
            (Language::En, EngineStatus::SmartIdleBackoff) => {
                format!("Bluetooth-Sound-Keep — Smart Idle Backoff ({dev})")
            }
            (Language::En, EngineStatus::WaitingForDevice) => {
                format!("Bluetooth-Sound-Keep — Waiting ({dev})")
            }
            (Language::En, EngineStatus::Paused) => "Bluetooth-Sound-Keep — Paused".to_string(),
            (Language::En, EngineStatus::Error) => "Bluetooth-Sound-Keep — Audio Error".to_string(),
        }
    }

    pub fn format_event(&self, event: &EngineEvent) -> String {
        match (self.lang, event) {
            (Language::ZhCn, EngineEvent::Initializing) => "正在初始化音频引擎...".to_string(),
            (Language::En, EngineEvent::Initializing) => "Initializing audio engine...".to_string(),
            (Language::ZhCn, EngineEvent::Paused) => "已暂停音频保活".to_string(),
            (Language::En, EngineEvent::Paused) => "Audio keep-alive paused".to_string(),
            (Language::ZhCn, EngineEvent::TriggerPolicyChanged(p)) => {
                format!("触发策略：{}", self.trigger_label(*p))
            }
            (Language::En, EngineEvent::TriggerPolicyChanged(p)) => {
                format!("Trigger policy: {}", self.trigger_label(*p))
            }
            (Language::ZhCn, EngineEvent::WaveformChanged(w)) => {
                format!("信号波形：{}", self.waveform_label(*w))
            }
            (Language::En, EngineEvent::WaveformChanged(w)) => {
                format!("Waveform: {}", self.waveform_label(*w))
            }
            (Language::ZhCn, EngineEvent::SmartIdleBackoff) => {
                "检测到系统音频播放，保活已自动退避".to_string()
            }
            (Language::En, EngineEvent::SmartIdleBackoff) => {
                "System audio detected, keep-alive backed off".to_string()
            }
            (Language::ZhCn, EngineEvent::SmartIdleResumed) => {
                "系统持续静音，已恢复保活输出".to_string()
            }
            (Language::En, EngineEvent::SmartIdleResumed) => {
                "Silence threshold reached, keep-alive resumed".to_string()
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
        }
    }
}

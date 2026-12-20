use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignalMode {
    /// 16Hz inaudible sub-bass sine wave (default)
    SubBassSine,
    /// 18Hz sine wave + faint dither noise for strict speaker DSPs
    EnhancedNoise,
    /// 1 second gentle pulse every 60 seconds
    IntermittentPulse,
}

impl SignalMode {
    pub fn label(self) -> &'static str {
        match self {
            SignalMode::SubBassSine => "16Hz 低频",
            SignalMode::EnhancedNoise => "微弱底噪",
            SignalMode::IntermittentPulse => "间歇脉冲",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SignalMode::SubBassSine => "16Hz 超低频正弦波，低于人耳与音响发声下限",
            SignalMode::EnhancedNoise => "18Hz 低频 + 极微弱白噪，适配严格静音检测芯片",
            SignalMode::IntermittentPulse => "每 60 秒发送 1 秒微弱心跳，其余时间静音待机",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// None = follow Windows default output device; Some(name) = lock to specific device
    pub target_device: Option<String>,
    pub signal_mode: SignalMode,
    /// Gain in dBFS, clamped to [-70.0, -30.0]
    pub gain_db: f32,
    pub autostart: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            target_device: None,
            signal_mode: SignalMode::SubBassSine,
            gain_db: -54.0,
            autostart: false,
            start_minimized: false,
            close_to_tray: true,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("Bluetooth-Sound-Keep").join("config.toml"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&content).unwrap_or_default();
        cfg.gain_db = cfg.gain_db.clamp(-70.0, -30.0);
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let Some(path) = Self::config_path() else {
            return Err("无法定位配置目录".to_string());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败: {e}"))?;
        }
        let body = toml::to_string_pretty(self).map_err(|e| format!("序列化配置失败: {e}"))?;
        fs::write(path, body).map_err(|e| format!("保存配置失败: {e}"))
    }
}

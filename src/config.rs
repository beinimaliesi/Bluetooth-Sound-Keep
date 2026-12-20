use crate::i18n::Language;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TriggerPolicy {
    /// Continuously emit keep-alive signal
    Continuous,
    /// Emit periodic short heartbeat pulses with fade in/out
    Intermittent,
    /// Monitor endpoint audio level; back off when external audio is playing
    #[default]
    SmartIdle,
    /// Keep WASAPI/A2DP stream open with all-zero PCM samples
    StreamOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SignalWaveform {
    /// Sub-bass sine wave (12-25 Hz)
    SubBassSine,
    /// Broadband 1/f pink noise to bypass speaker high/low-pass filters
    #[default]
    PinkNoise,
    /// Low-frequency sine mixed with faint dither noise
    DitheredSine,
    /// Near-ultrasonic sine carrier (19-22 kHz)
    Ultrasonic,
}

fn default_gain_db() -> f32 {
    -54.0
}
fn default_idle_threshold_secs() -> u32 {
    30
}
fn default_pulse_period_secs() -> u32 {
    60
}
fn default_pulse_duration_secs() -> f32 {
    1.0
}
fn default_fade_ms() -> u32 {
    50
}
fn default_sub_bass_freq_hz() -> f32 {
    16.0
}
fn default_dither_freq_hz() -> f32 {
    18.0
}
fn default_noise_ratio_pct() -> u32 {
    25
}
fn default_ultrasonic_freq_khz() -> f32 {
    20.0
}
fn default_close_to_tray() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    /// None = follow OS default output device; Some(name) = lock to specific device
    pub target_device: Option<String>,
    #[serde(default)]
    pub trigger_policy: TriggerPolicy,
    #[serde(default)]
    pub waveform: SignalWaveform,
    /// Gain in dBFS, clamped to [-70.0, -30.0]
    #[serde(default = "default_gain_db")]
    pub gain_db: f32,

    // Trigger policy parameters
    #[serde(default = "default_idle_threshold_secs")]
    pub idle_threshold_secs: u32,
    #[serde(default = "default_pulse_period_secs")]
    pub pulse_period_secs: u32,
    #[serde(default = "default_pulse_duration_secs")]
    pub pulse_duration_secs: f32,
    #[serde(default = "default_fade_ms")]
    pub fade_ms: u32,

    // Waveform parameters
    #[serde(default = "default_sub_bass_freq_hz")]
    pub sub_bass_freq_hz: f32,
    #[serde(default = "default_dither_freq_hz")]
    pub dither_freq_hz: f32,
    #[serde(default = "default_noise_ratio_pct")]
    pub noise_ratio_pct: u32,
    #[serde(default = "default_ultrasonic_freq_khz")]
    pub ultrasonic_freq_khz: f32,

    // System behavior
    #[serde(default)]
    pub autostart: bool,
    #[serde(default)]
    pub start_minimized: bool,
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub ignored_update_version: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            target_device: None,
            trigger_policy: TriggerPolicy::SmartIdle,
            waveform: SignalWaveform::PinkNoise,
            gain_db: default_gain_db(),
            idle_threshold_secs: default_idle_threshold_secs(),
            pulse_period_secs: default_pulse_period_secs(),
            pulse_duration_secs: default_pulse_duration_secs(),
            fade_ms: default_fade_ms(),
            sub_bass_freq_hz: default_sub_bass_freq_hz(),
            dither_freq_hz: default_dither_freq_hz(),
            noise_ratio_pct: default_noise_ratio_pct(),
            ultrasonic_freq_khz: default_ultrasonic_freq_khz(),
            autostart: false,
            start_minimized: false,
            close_to_tray: default_close_to_tray(),
            language: Language::ZhCn,
            ignored_update_version: None,
        }
    }
}

impl AppConfig {
    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("Bluetooth-Sound-Keep").join("config.toml"))
    }

    pub fn sanitize(&mut self) {
        self.gain_db = self.gain_db.clamp(-70.0, -30.0);
        self.idle_threshold_secs = self.idle_threshold_secs.clamp(5, 180);
        self.pulse_period_secs = self.pulse_period_secs.clamp(15, 300);
        self.pulse_duration_secs = self.pulse_duration_secs.clamp(0.5, 5.0);
        self.fade_ms = self.fade_ms.clamp(10, 200);
        self.sub_bass_freq_hz = self.sub_bass_freq_hz.clamp(12.0, 25.0);
        self.dither_freq_hz = self.dither_freq_hz.clamp(14.0, 24.0);
        self.noise_ratio_pct = self.noise_ratio_pct.clamp(5, 60);
        self.ultrasonic_freq_khz = self.ultrasonic_freq_khz.clamp(19.0, 22.0);
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut cfg: Self = toml::from_str(&content).unwrap_or_default();
        cfg.sanitize();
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

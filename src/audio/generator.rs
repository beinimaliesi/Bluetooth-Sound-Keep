use crate::config::{AppConfig, SignalWaveform, TriggerPolicy};
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

/// Lock-free shared parameters read on the real-time audio callback thread.
pub struct SignalParams {
    trigger_policy: AtomicU8,
    waveform: AtomicU8,
    amplitude_bits: AtomicU32,
    pulse_period_secs: AtomicU32,
    pulse_duration_ms: AtomicU32,
    fade_ms: AtomicU32,
    sub_bass_freq_bits: AtomicU32,
    dither_freq_bits: AtomicU32,
    noise_ratio_bits: AtomicU32,
    ultrasonic_freq_hz_bits: AtomicU32,
    smart_muted: AtomicBool,
    live_envelope_bits: AtomicU32,
}

impl SignalParams {
    pub fn from_config(cfg: &AppConfig) -> Self {
        let params = Self {
            trigger_policy: AtomicU8::new(Self::encode_trigger(cfg.trigger_policy)),
            waveform: AtomicU8::new(Self::encode_waveform(cfg.waveform)),
            amplitude_bits: AtomicU32::new(Self::db_to_amplitude(cfg.gain_db).to_bits()),
            pulse_period_secs: AtomicU32::new(cfg.pulse_period_secs.clamp(15, 300)),
            pulse_duration_ms: AtomicU32::new(
                (cfg.pulse_duration_secs.clamp(0.5, 5.0) * 1000.0).round() as u32,
            ),
            fade_ms: AtomicU32::new(cfg.fade_ms.clamp(10, 200)),
            sub_bass_freq_bits: AtomicU32::new(cfg.sub_bass_freq_hz.clamp(12.0, 25.0).to_bits()),
            dither_freq_bits: AtomicU32::new(cfg.dither_freq_hz.clamp(14.0, 24.0).to_bits()),
            noise_ratio_bits: AtomicU32::new(
                ((cfg.noise_ratio_pct.clamp(5, 60) as f32) / 100.0).to_bits(),
            ),
            ultrasonic_freq_hz_bits: AtomicU32::new(
                (cfg.ultrasonic_freq_khz.clamp(19.0, 22.0) * 1000.0).to_bits(),
            ),
            smart_muted: AtomicBool::new(false),
            live_envelope_bits: AtomicU32::new(1.0_f32.to_bits()),
        };
        params
    }

    pub fn apply_config(&self, cfg: &AppConfig) {
        self.set_trigger_policy(cfg.trigger_policy);
        self.set_waveform(cfg.waveform);
        self.set_gain_db(cfg.gain_db);
        self.pulse_period_secs
            .store(cfg.pulse_period_secs.clamp(15, 300), Ordering::Relaxed);
        self.pulse_duration_ms.store(
            (cfg.pulse_duration_secs.clamp(0.5, 5.0) * 1000.0).round() as u32,
            Ordering::Relaxed,
        );
        self.fade_ms
            .store(cfg.fade_ms.clamp(10, 200), Ordering::Relaxed);
        self.sub_bass_freq_bits.store(
            cfg.sub_bass_freq_hz.clamp(12.0, 25.0).to_bits(),
            Ordering::Relaxed,
        );
        self.dither_freq_bits.store(
            cfg.dither_freq_hz.clamp(14.0, 24.0).to_bits(),
            Ordering::Relaxed,
        );
        self.noise_ratio_bits.store(
            ((cfg.noise_ratio_pct.clamp(5, 60) as f32) / 100.0).to_bits(),
            Ordering::Relaxed,
        );
        self.ultrasonic_freq_hz_bits.store(
            (cfg.ultrasonic_freq_khz.clamp(19.0, 22.0) * 1000.0).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub fn set_trigger_policy(&self, policy: TriggerPolicy) {
        self.trigger_policy
            .store(Self::encode_trigger(policy), Ordering::Relaxed);
    }

    pub fn set_waveform(&self, waveform: SignalWaveform) {
        self.waveform
            .store(Self::encode_waveform(waveform), Ordering::Relaxed);
    }

    pub fn set_gain_db(&self, gain_db: f32) {
        self.amplitude_bits.store(
            Self::db_to_amplitude(gain_db).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub fn set_smart_muted(&self, muted: bool) {
        self.smart_muted.store(muted, Ordering::Relaxed);
    }

    #[inline]
    pub fn smart_muted(&self) -> bool {
        self.smart_muted.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn set_live_envelope(&self, env: f32) {
        self.live_envelope_bits
            .store(env.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    #[inline]
    pub fn live_envelope(&self) -> f32 {
        f32::from_bits(self.live_envelope_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn trigger_policy(&self) -> TriggerPolicy {
        match self.trigger_policy.load(Ordering::Relaxed) {
            0 => TriggerPolicy::Continuous,
            1 => TriggerPolicy::Intermittent,
            3 => TriggerPolicy::StreamOnly,
            _ => TriggerPolicy::SmartIdle,
        }
    }

    #[inline]
    pub fn waveform(&self) -> SignalWaveform {
        match self.waveform.load(Ordering::Relaxed) {
            0 => SignalWaveform::SubBassSine,
            2 => SignalWaveform::DitheredSine,
            3 => SignalWaveform::Ultrasonic,
            _ => SignalWaveform::PinkNoise,
        }
    }

    #[inline]
    pub fn amplitude(&self) -> f32 {
        f32::from_bits(self.amplitude_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn pulse_period_secs(&self) -> u32 {
        self.pulse_period_secs.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn pulse_duration_ms(&self) -> u32 {
        self.pulse_duration_ms.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn fade_ms(&self) -> u32 {
        self.fade_ms.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn sub_bass_freq_hz(&self) -> f32 {
        f32::from_bits(self.sub_bass_freq_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn dither_freq_hz(&self) -> f32 {
        f32::from_bits(self.dither_freq_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn noise_ratio(&self) -> f32 {
        f32::from_bits(self.noise_ratio_bits.load(Ordering::Relaxed))
    }

    #[inline]
    pub fn ultrasonic_freq_hz(&self) -> f32 {
        f32::from_bits(self.ultrasonic_freq_hz_bits.load(Ordering::Relaxed))
    }

    fn db_to_amplitude(gain_db: f32) -> f32 {
        let clamped = gain_db.clamp(-70.0, -30.0);
        10.0_f32.powf(clamped / 20.0)
    }

    fn encode_trigger(policy: TriggerPolicy) -> u8 {
        match policy {
            TriggerPolicy::Continuous => 0,
            TriggerPolicy::Intermittent => 1,
            TriggerPolicy::SmartIdle => 2,
            TriggerPolicy::StreamOnly => 3,
        }
    }

    fn encode_waveform(waveform: SignalWaveform) -> u8 {
        match waveform {
            SignalWaveform::SubBassSine => 0,
            SignalWaveform::PinkNoise => 1,
            SignalWaveform::DitheredSine => 2,
            SignalWaveform::Ultrasonic => 3,
        }
    }
}

pub struct SignalGenerator {
    sample_rate: f64,
    phase: f64,
    frame_counter: u64,
    rng_state: u32,
    // Paul Kellet pink noise filter state (allocation-free)
    pink_b: [f32; 7],
    // Smooth click-free envelope for SmartIdle & mode transitions
    smooth_env: f32,
    params: Arc<SignalParams>,
}

impl SignalGenerator {
    pub fn new(sample_rate: u32, params: Arc<SignalParams>) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f64,
            phase: 0.0,
            frame_counter: 0,
            rng_state: 0x1234_5678,
            pink_b: [0.0; 7],
            smooth_env: 0.0,
            params,
        }
    }

    #[inline]
    fn next_white_noise(&mut self) -> f32 {
        // Fast xorshift32 PRNG, allocation-free
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    }

    #[inline]
    fn next_pink_noise(&mut self) -> f32 {
        // Paul Kellet's refined 1/f pink noise filter
        let white = self.next_white_noise();
        let b = &mut self.pink_b;
        b[0] = 0.99886 * b[0] + white * 0.0555179;
        b[1] = 0.99332 * b[1] + white * 0.0750759;
        b[2] = 0.96900 * b[2] + white * 0.1538520;
        b[3] = 0.86650 * b[3] + white * 0.3104856;
        b[4] = 0.55000 * b[4] + white * 0.5329522;
        b[5] = -0.7616 * b[5] - white * 0.0168980;
        let pink = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + white * 0.5362;
        b[6] = white * 0.115926;
        // Normalize to approximately [-1.0, 1.0]
        (pink * 0.14).clamp(-1.0, 1.0)
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        let policy = self.params.trigger_policy();
        let fade_ms = self.params.fade_ms().max(10) as f64;
        let fade_step = (1.0 / (self.sample_rate * (fade_ms / 1000.0)).max(1.0)) as f32;

        let frame = self.frame_counter;
        self.frame_counter = self.frame_counter.wrapping_add(1);

        let target_env = match policy {
            TriggerPolicy::StreamOnly => 0.0,
            TriggerPolicy::Continuous => 1.0,
            TriggerPolicy::SmartIdle => {
                if self.params.smart_muted() {
                    0.0
                } else {
                    1.0
                }
            }
            TriggerPolicy::Intermittent => {
                let period_frames =
                    (self.sample_rate * (self.params.pulse_period_secs().max(5) as f64)) as u64;
                let active_frames = (self.sample_rate
                    * (self.params.pulse_duration_ms().max(100) as f64 / 1000.0))
                    as u64;
                let pos = frame % period_frames.max(1);
                if pos < active_frames {
                    1.0
                } else {
                    0.0
                }
            }
        };

        // Smooth linear ramp to guarantee zero audible clicks on any state transition
        if self.smooth_env < target_env {
            self.smooth_env = (self.smooth_env + fade_step).min(target_env);
        } else if self.smooth_env > target_env {
            self.smooth_env = (self.smooth_env - fade_step).max(target_env);
        }

        if (frame & 0xFF) == 0 {
            self.params.set_live_envelope(self.smooth_env);
        }

        if self.smooth_env <= 1e-6 {
            return 0.0;
        }

        let waveform = self.params.waveform();
        let amp = self.params.amplitude();

        let freq_hz = match waveform {
            SignalWaveform::SubBassSine => self.params.sub_bass_freq_hz() as f64,
            SignalWaveform::DitheredSine => self.params.dither_freq_hz() as f64,
            SignalWaveform::Ultrasonic => {
                // Clamp strictly below Nyquist so 44.1 kHz devices never alias
                (self.params.ultrasonic_freq_hz() as f64).min(self.sample_rate * 0.45)
            }
            SignalWaveform::PinkNoise => 0.0,
        };

        if freq_hz > 0.0 {
            self.phase += TAU * freq_hz / self.sample_rate;
            if self.phase >= TAU {
                self.phase -= TAU;
            }
        }

        let raw = match waveform {
            SignalWaveform::SubBassSine | SignalWaveform::Ultrasonic => self.phase.sin() as f32,
            SignalWaveform::PinkNoise => self.next_pink_noise(),
            SignalWaveform::DitheredSine => {
                let ratio = self.params.noise_ratio();
                let sine = self.phase.sin() as f32;
                let noise = self.next_white_noise() * ratio;
                (sine + noise).clamp(-1.0, 1.0)
            }
        };

        (raw * amp * self.smooth_env).clamp(-0.05, 0.05)
    }
}

use crate::config::SignalMode;
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

/// Lock-free shared parameters read on the real-time WASAPI audio callback thread.
pub struct SignalParams {
    mode: AtomicU8,
    amplitude_bits: AtomicU32,
}

impl SignalParams {
    pub fn new(mode: SignalMode, gain_db: f32) -> Self {
        Self {
            mode: AtomicU8::new(Self::encode_mode(mode)),
            amplitude_bits: AtomicU32::new(Self::db_to_amplitude(gain_db).to_bits()),
        }
    }

    pub fn set_mode(&self, mode: SignalMode) {
        self.mode.store(Self::encode_mode(mode), Ordering::Relaxed);
    }

    pub fn set_gain_db(&self, gain_db: f32) {
        self.amplitude_bits.store(
            Self::db_to_amplitude(gain_db).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub fn mode(&self) -> SignalMode {
        match self.mode.load(Ordering::Relaxed) {
            1 => SignalMode::EnhancedNoise,
            2 => SignalMode::IntermittentPulse,
            _ => SignalMode::SubBassSine,
        }
    }

    #[inline]
    pub fn amplitude(&self) -> f32 {
        f32::from_bits(self.amplitude_bits.load(Ordering::Relaxed))
    }

    fn db_to_amplitude(gain_db: f32) -> f32 {
        let clamped = gain_db.clamp(-70.0, -30.0);
        10.0_f32.powf(clamped / 20.0)
    }

    fn encode_mode(mode: SignalMode) -> u8 {
        match mode {
            SignalMode::SubBassSine => 0,
            SignalMode::EnhancedNoise => 1,
            SignalMode::IntermittentPulse => 2,
        }
    }
}

pub struct SignalGenerator {
    sample_rate: f64,
    phase: f64,
    frame_counter: u64,
    rng_state: u32,
    params: Arc<SignalParams>,
}

impl SignalGenerator {
    pub fn new(sample_rate: u32, params: Arc<SignalParams>) -> Self {
        Self {
            sample_rate: sample_rate.max(8000) as f64,
            phase: 0.0,
            frame_counter: 0,
            rng_state: 0x1234_5678,
            params,
        }
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        // Fast xorshift32 PRNG, allocation-free
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng_state = x;
        // Map to [-1.0, 1.0]
        ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0
    }

    #[inline]
    pub fn next_sample(&mut self) -> f32 {
        let mode = self.params.mode();
        let amp = self.params.amplitude();

        let freq = match mode {
            SignalMode::SubBassSine => 16.0,
            SignalMode::EnhancedNoise => 18.0,
            SignalMode::IntermittentPulse => 18.0,
        };

        self.phase += TAU * freq / self.sample_rate;
        if self.phase >= TAU {
            self.phase -= TAU;
        }

        let frame = self.frame_counter;
        self.frame_counter = self.frame_counter.wrapping_add(1);

        match mode {
            SignalMode::SubBassSine => (self.phase.sin() as f32) * amp,
            SignalMode::EnhancedNoise => {
                let sine = (self.phase.sin() as f32) * amp;
                let noise = self.next_noise() * (amp * 0.25);
                (sine + noise).clamp(-0.05, 0.05)
            }
            SignalMode::IntermittentPulse => {
                // 1 second active pulse every 60 seconds, with smooth 50ms fade in/out
                let period_frames = (self.sample_rate * 60.0) as u64;
                let active_frames = self.sample_rate as u64;
                let fade_frames = (self.sample_rate * 0.05) as u64;
                let pos = frame % period_frames;
                if pos >= active_frames {
                    return 0.0;
                }
                let env = if pos < fade_frames {
                    pos as f32 / fade_frames as f32
                } else if pos > active_frames - fade_frames {
                    (active_frames - pos) as f32 / fade_frames as f32
                } else {
                    1.0
                };
                (self.phase.sin() as f32) * amp * env
            }
        }
    }
}

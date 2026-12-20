pub mod device;
pub mod generator;

use crate::audio::device::{find_output_device, list_output_devices, AudioDeviceInfo};
use crate::audio::generator::{SignalGenerator, SignalParams};
use crate::config::{AppConfig, SignalMode};
use chrono::Local;
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineStatus {
    Running,
    WaitingForDevice,
    Paused,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    Initializing,
    Paused,
    ModeChanged(SignalMode),
    DevicesRefreshed,
    DeviceOffline,
    ConfigReadFailed(String),
    UnsupportedFormat,
    BoundDevice(String),
    StreamStartFailed,
    DeviceBusy,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineSnapshot {
    pub status: EngineStatus,
    pub active_device_name: Option<String>,
    pub devices: Vec<AudioDeviceInfo>,
    pub started_at: Option<Instant>,
    pub last_event: EngineEvent,
    pub last_event_time: Option<String>,
}

impl Default for EngineSnapshot {
    fn default() -> Self {
        Self {
            status: EngineStatus::Paused,
            active_device_name: None,
            devices: Vec::new(),
            started_at: None,
            last_event: EngineEvent::Initializing,
            last_event_time: None,
        }
    }
}

pub enum AudioCommand {
    Start,
    Pause,
    SetTargetDevice(Option<String>),
    SetMode(SignalMode),
    SetGainDb(f32),
    RefreshDevices,
    Reconnect,
    Shutdown,
}

pub struct AudioEngineHandle {
    tx: Sender<AudioCommand>,
    snapshot: Arc<Mutex<EngineSnapshot>>,
}

impl AudioEngineHandle {
    pub fn spawn(initial_config: &AppConfig) -> Self {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(EngineSnapshot::default()));
        let snapshot_bg = Arc::clone(&snapshot);
        let cfg = initial_config.clone();

        thread::Builder::new()
            .name("audio-keepalive-worker".to_string())
            .spawn(move || run_worker(rx, snapshot_bg, cfg))
            .expect("failed to spawn audio worker thread");

        Self { tx, snapshot }
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> EngineSnapshot {
        self.snapshot
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }
}

fn set_event(s: &mut EngineSnapshot, event: EngineEvent) {
    s.last_event = event;
    s.last_event_time = Some(Local::now().format("%H:%M:%S").to_string());
}

fn run_worker(
    rx: Receiver<AudioCommand>,
    snapshot: Arc<Mutex<EngineSnapshot>>,
    initial_config: AppConfig,
) {
    let params = Arc::new(SignalParams::new(
        initial_config.signal_mode,
        initial_config.gain_db,
    ));
    let mut target_device = initial_config.target_device;
    let mut enabled = true;
    let mut active_stream: Option<cpal::Stream> = None;
    let mut stream_failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut last_reconnect_attempt = Instant::now() - Duration::from_secs(10);

    // Populate initial device list
    {
        let devs = list_output_devices();
        if let Ok(mut s) = snapshot.lock() {
            s.devices = devs;
        }
    }

    // Attempt initial start
    try_start_stream(
        &target_device,
        &params,
        &snapshot,
        &mut active_stream,
        &mut stream_failed,
    );

    loop {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(AudioCommand::Start) => {
                enabled = true;
                try_start_stream(
                    &target_device,
                    &params,
                    &snapshot,
                    &mut active_stream,
                    &mut stream_failed,
                );
            }
            Ok(AudioCommand::Pause) => {
                enabled = false;
                active_stream = None;
                if let Ok(mut s) = snapshot.lock() {
                    s.status = EngineStatus::Paused;
                    s.started_at = None;
                    set_event(&mut s, EngineEvent::Paused);
                }
            }
            Ok(AudioCommand::SetTargetDevice(dev)) => {
                target_device = dev;
                active_stream = None;
                if enabled {
                    try_start_stream(
                        &target_device,
                        &params,
                        &snapshot,
                        &mut active_stream,
                        &mut stream_failed,
                    );
                }
            }
            Ok(AudioCommand::SetMode(mode)) => {
                params.set_mode(mode);
                if let Ok(mut s) = snapshot.lock() {
                    set_event(&mut s, EngineEvent::ModeChanged(mode));
                }
            }
            Ok(AudioCommand::SetGainDb(db)) => {
                params.set_gain_db(db);
            }
            Ok(AudioCommand::RefreshDevices) => {
                let devs = list_output_devices();
                if let Ok(mut s) = snapshot.lock() {
                    s.devices = devs;
                    set_event(&mut s, EngineEvent::DevicesRefreshed);
                }
            }
            Ok(AudioCommand::Reconnect) => {
                active_stream = None;
                if enabled {
                    try_start_stream(
                        &target_device,
                        &params,
                        &snapshot,
                        &mut active_stream,
                        &mut stream_failed,
                    );
                }
            }
            Ok(AudioCommand::Shutdown) => {
                drop(active_stream);
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Watchdog: if enabled and stream dropped, waiting for device,
                // or system default output changed while in follow-default mode, retry periodically.
                if enabled {
                    let failed = stream_failed.load(std::sync::atomic::Ordering::Relaxed);
                    let default_changed = if target_device.is_none() && active_stream.is_some() && !failed {
                        let current_active = snapshot
                            .lock()
                            .ok()
                            .and_then(|s| s.active_device_name.clone());
                        let current_default = find_output_device(None).map(|(_, name)| name);
                        current_default.is_some() && current_default != current_active
                    } else {
                        false
                    };

                    if (active_stream.is_none() || failed || default_changed)
                        && last_reconnect_attempt.elapsed() >= Duration::from_secs(3)
                    {
                        last_reconnect_attempt = Instant::now();
                        active_stream = None;
                        let devs = list_output_devices();
                        if let Ok(mut s) = snapshot.lock() {
                            s.devices = devs;
                        }
                        try_start_stream(
                            &target_device,
                            &params,
                            &snapshot,
                            &mut active_stream,
                            &mut stream_failed,
                        );
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn try_start_stream(
    target_device: &Option<String>,
    params: &Arc<SignalParams>,
    snapshot: &Arc<Mutex<EngineSnapshot>>,
    active_stream: &mut Option<cpal::Stream>,
    stream_failed: &mut Arc<std::sync::atomic::AtomicBool>,
) {
    let Some((device, dev_name)) = find_output_device(target_device.as_deref()) else {
        *active_stream = None;
        if let Ok(mut s) = snapshot.lock() {
            s.status = EngineStatus::WaitingForDevice;
            s.active_device_name = target_device.clone();
            s.started_at = None;
            set_event(&mut s, EngineEvent::DeviceOffline);
        }
        return;
    };

    let Ok(config) = device.default_output_config() else {
        *active_stream = None;
        if let Ok(mut s) = snapshot.lock() {
            s.status = EngineStatus::Error;
            s.started_at = None;
            set_event(&mut s, EngineEvent::ConfigReadFailed(dev_name));
        }
        return;
    };

    let channels = config.channels() as usize;
    let sample_rate = config.sample_rate();
    let failed_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let failed_cb = Arc::clone(&failed_flag);
    let err_fn = move |_err| {
        failed_cb.store(true, std::sync::atomic::Ordering::Relaxed);
    };

    let stream_res = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let mut gen = SignalGenerator::new(sample_rate, Arc::clone(params));
            device.build_output_stream(
                config.into(),
                move |data: &mut [f32], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = gen.next_sample();
                        for out in frame.iter_mut() {
                            *out = s;
                        }
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let mut gen = SignalGenerator::new(sample_rate, Arc::clone(params));
            device.build_output_stream(
                config.into(),
                move |data: &mut [i16], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = (gen.next_sample() * i16::MAX as f32) as i16;
                        for out in frame.iter_mut() {
                            *out = s;
                        }
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let mut gen = SignalGenerator::new(sample_rate, Arc::clone(params));
            device.build_output_stream(
                config.into(),
                move |data: &mut [u16], _| {
                    for frame in data.chunks_mut(channels) {
                        let s = ((gen.next_sample() * 0.5 + 0.5) * u16::MAX as f32) as u16;
                        for out in frame.iter_mut() {
                            *out = s;
                        }
                    }
                },
                err_fn,
                None,
            )
        }
        _ => {
            if let Ok(mut s) = snapshot.lock() {
                s.status = EngineStatus::Error;
                set_event(&mut s, EngineEvent::UnsupportedFormat);
            }
            return;
        }
    };

    match stream_res {
        Ok(stream) => {
            if stream.play().is_ok() {
                *stream_failed = failed_flag;
                *active_stream = Some(stream);
                if let Ok(mut s) = snapshot.lock() {
                    s.status = EngineStatus::Running;
                    s.active_device_name = Some(dev_name.clone());
                    if s.started_at.is_none() {
                        s.started_at = Some(Instant::now());
                    }
                    set_event(&mut s, EngineEvent::BoundDevice(dev_name));
                }
            } else {
                *active_stream = None;
                if let Ok(mut s) = snapshot.lock() {
                    s.status = EngineStatus::WaitingForDevice;
                    s.started_at = None;
                    set_event(&mut s, EngineEvent::StreamStartFailed);
                }
            }
        }
        Err(_) => {
            *active_stream = None;
            if let Ok(mut s) = snapshot.lock() {
                s.status = EngineStatus::WaitingForDevice;
                s.started_at = None;
                set_event(&mut s, EngineEvent::DeviceBusy);
            }
        }
    }
}

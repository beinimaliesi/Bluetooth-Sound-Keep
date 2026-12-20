pub mod theme;

use crate::audio::{AudioCommand, AudioEngineHandle, EngineSnapshot, EngineStatus};
use crate::config::{AppConfig, SignalWaveform, TriggerPolicy};
use crate::i18n::Strings;
use crate::platform;
use crate::platform::autostart;
use crate::platform::tray::{TrayAction, TrayController};
use crate::ui::theme::Theme;
use crate::updater::{self, UpdateCheckOutcome, UpdateInfo};
use gpui::prelude::*;
use gpui::{
    canvas, div, point, px, Context, FontWeight, IntoElement, PathBuilder, Rgba, SharedString,
    Window, WindowControlArea,
};
use std::f32::consts::TAU;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const GAIN_PRESETS: [f32; 6] = [-70.0, -62.0, -54.0, -46.0, -38.0, -30.0];
const NOTICE_TTL: Duration = Duration::from_secs(4);
const SCOPE_POINTS: usize = 72;
const GITHUB_REPO_URL: &str = "https://github.com/beinimaliesi/Bluetooth-Sound-Keep";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RightTab {
    Devices,
    Strategy,
}

pub struct AppView {
    config: AppConfig,
    engine: AudioEngineHandle,
    snapshot: EngineSnapshot,
    tray: Option<TrayController>,
    start_minimized_pending: bool,
    window_icon_applied: bool,
    #[cfg(not(windows))]
    window_visible: bool,
    status_notice: Option<(String, Instant)>,
    last_uptime_secs: Option<u64>,
    active_tab: RightTab,
    show_about: bool,
    // GitHub Release update checker (background thread -> UI channel)
    update_tx: mpsc::Sender<(bool, UpdateCheckOutcome)>,
    update_rx: mpsc::Receiver<(bool, UpdateCheckOutcome)>,
    checking_update: bool,
    available_update: Option<UpdateInfo>,
    show_update_modal: bool,
    // Oscilloscope animation state (UI thread only, paused when hidden to tray)
    tick_counter: u64,
    wave_phase: f32,
    scope_rng: u32,
    pink_buf: [f32; SCOPE_POINTS],
}

impl AppView {
    pub fn new(
        mut config: AppConfig,
        start_minimized: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        config.autostart = autostart::is_autostart_enabled();

        let engine = AudioEngineHandle::spawn(&config);
        let snapshot = engine.snapshot();
        let tray = TrayController::new(config.language).ok();

        let weak_self = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_window, cx| {
            let Some(entity) = weak_self.upgrade() else {
                return true;
            };
            let should_hide = entity.read(cx).config.close_to_tray;
            if should_hide {
                #[cfg(windows)]
                platform::hide_main_window();
                #[cfg(not(windows))]
                {
                    entity.update(cx, |view, _| {
                        view.window_visible = false;
                    });
                    cx.hide();
                }
                false
            } else {
                entity.read(cx).engine.send(AudioCommand::Shutdown);
                cx.quit();
                true
            }
        });

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let keep_going = this.update(cx, |view, cx| {
                    view.tick(cx);
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        let (update_tx, update_rx) = mpsc::channel();
        {
            let tx = update_tx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(2));
                let outcome = updater::check_latest_release();
                let _ = tx.send((false, outcome));
            });
        }

        let mut view = Self {
            config,
            engine,
            snapshot,
            tray,
            start_minimized_pending: start_minimized,
            window_icon_applied: false,
            #[cfg(not(windows))]
            window_visible: !start_minimized,
            status_notice: None,
            last_uptime_secs: None,
            active_tab: RightTab::Devices,
            show_about: false,
            update_tx,
            update_rx,
            checking_update: true,
            available_update: None,
            show_update_modal: false,
            tick_counter: 0,
            wave_phase: 0.0,
            scope_rng: 0x9E37_79B9,
            pink_buf: [0.0; SCOPE_POINTS],
        };
        for _ in 0..SCOPE_POINTS {
            view.step_scope_pink();
        }
        view
    }

    fn strings(&self) -> Strings {
        Strings::new(self.config.language)
    }

    fn set_notice(&mut self, msg: impl Into<String>) {
        self.status_notice = Some((msg.into(), Instant::now()));
    }

    fn step_scope_pink(&mut self) {
        let mut x = self.scope_rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.scope_rng = x;
        let white = ((x as f32) / (u32::MAX as f32)) * 2.0 - 1.0;
        let prev = self.pink_buf[SCOPE_POINTS - 1];
        let next = (prev * 0.58 + white * 0.65).clamp(-1.0, 1.0);
        self.pink_buf.copy_within(1.., 0);
        self.pink_buf[SCOPE_POINTS - 1] = next;
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.tick_counter = self.tick_counter.wrapping_add(1);
        let mut should_notify = false;

        if !self.window_icon_applied {
            #[cfg(windows)]
            {
                self.window_icon_applied = platform::apply_window_icon();
            }
        }

        if self.start_minimized_pending {
            self.start_minimized_pending = false;
            #[cfg(windows)]
            platform::hide_main_window();
            #[cfg(not(windows))]
            {
                self.window_visible = false;
                cx.hide();
            }
        }

        #[cfg(windows)]
        let is_visible = platform::is_main_window_visible();
        #[cfg(not(windows))]
        let is_visible = self.window_visible;

        // Poll engine snapshot & tray every 250ms (every 5th 50ms tick)
        if self.tick_counter % 5 == 0 {
            if let Some((_, created_at)) = &self.status_notice {
                if created_at.elapsed() >= NOTICE_TTL {
                    self.status_notice = None;
                    should_notify = true;
                }
            }

            while let Ok((is_manual, outcome)) = self.update_rx.try_recv() {
                self.checking_update = false;
                should_notify = true;
                match outcome {
                    UpdateCheckOutcome::UpdateAvailable(info) => {
                        let ignored = self.config.ignored_update_version.as_deref()
                            == Some(info.latest_version.as_str());
                        self.available_update = Some(info);
                        if is_manual || !ignored {
                            self.show_about = false;
                            self.show_update_modal = true;
                        }
                    }
                    UpdateCheckOutcome::UpToDate => {
                        self.available_update = None;
                        if is_manual {
                            let msg = self.strings().update_up_to_date(updater::CURRENT_VERSION);
                            self.set_notice(msg);
                        }
                    }
                    UpdateCheckOutcome::Failed(_) => {
                        if is_manual {
                            let msg = self.strings().update_check_failed();
                            self.set_notice(msg);
                        }
                    }
                }
            }

            let new_snapshot = self.engine.snapshot();
            if new_snapshot != self.snapshot {
                self.snapshot = new_snapshot;
                should_notify = true;
            }

            let mut pending_actions = Vec::new();
            if let Some(tray) = self.tray.as_mut() {
                tray.update_status(
                    self.snapshot.status,
                    self.snapshot.active_device_name.as_deref(),
                    self.config.language,
                );
                pending_actions = tray.poll_actions();
            }

            for action in pending_actions {
                should_notify = true;
                match action {
                    TrayAction::ToggleWindow => {
                        #[cfg(windows)]
                        platform::toggle_main_window();
                        #[cfg(not(windows))]
                        {
                            if self.window_visible {
                                self.window_visible = false;
                                cx.hide();
                            } else {
                                self.window_visible = true;
                                cx.activate(true);
                            }
                        }
                    }
                    TrayAction::ShowWindow => {
                        #[cfg(windows)]
                        platform::show_main_window();
                        #[cfg(not(windows))]
                        {
                            self.window_visible = true;
                            cx.activate(true);
                        }
                    }
                    TrayAction::TogglePause => {
                        self.toggle_running();
                    }
                    TrayAction::Exit => {
                        self.engine.send(AudioCommand::Shutdown);
                        cx.quit();
                    }
                }
            }
        }

        if is_visible {
            let uptime_secs = self.snapshot.started_at.map(|s| s.elapsed().as_secs());
            if uptime_secs != self.last_uptime_secs {
                self.last_uptime_secs = uptime_secs;
                should_notify = true;
            }

            // Animate live oscilloscope smoothly only while visible and active/waiting/backoff
            match self.snapshot.status {
                EngineStatus::Running => {
                    if self.config.trigger_policy != TriggerPolicy::StreamOnly {
                        self.wave_phase = (self.wave_phase + 0.16) % TAU;
                        self.step_scope_pink();
                        should_notify = true;
                    }
                }
                EngineStatus::SmartIdleBackoff => {
                    self.wave_phase = (self.wave_phase + 0.06) % TAU;
                    should_notify = true;
                }
                EngineStatus::WaitingForDevice => {
                    self.wave_phase = (self.wave_phase + 0.10) % TAU;
                    should_notify = true;
                }
                EngineStatus::Paused | EngineStatus::Error => {}
            }

            if should_notify {
                cx.notify();
            }
        }
    }

    fn toggle_running(&mut self) {
        match self.snapshot.status {
            EngineStatus::Paused => self.engine.send(AudioCommand::Start),
            EngineStatus::Error => self.engine.send(AudioCommand::Reconnect),
            EngineStatus::Running
            | EngineStatus::SmartIdleBackoff
            | EngineStatus::WaitingForDevice => {
                self.engine.send(AudioCommand::Pause);
            }
        }
    }

    fn toggle_language(&mut self, cx: &mut Context<Self>) {
        self.config.language = self.config.language.toggle();
        if let Some(tray) = self.tray.as_mut() {
            tray.update_status(
                self.snapshot.status,
                self.snapshot.active_device_name.as_deref(),
                self.config.language,
            );
        }
        self.persist_config();
        cx.notify();
    }

    fn trigger_update_check(&mut self, is_manual: bool, cx: &mut Context<Self>) {
        if self.checking_update {
            return;
        }
        self.checking_update = true;
        if is_manual {
            let msg = self.strings().update_checking();
            self.set_notice(msg);
        }
        let tx = self.update_tx.clone();
        std::thread::spawn(move || {
            let outcome = updater::check_latest_release();
            let _ = tx.send((is_manual, outcome));
        });
        cx.notify();
    }

    fn skip_available_update(&mut self, cx: &mut Context<Self>) {
        if let Some(info) = &self.available_update {
            let ver = info.latest_version.clone();
            self.config.ignored_update_version = Some(ver.clone());
            self.persist_config();
            let msg = self.strings().update_skipped_notice(&ver);
            self.set_notice(msg);
        }
        self.show_update_modal = false;
        cx.notify();
    }

    fn select_device(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        self.config.target_device = target.clone();
        self.engine.send(AudioCommand::SetTargetDevice(target));
        self.persist_config();
        cx.notify();
    }

    fn select_trigger_policy(&mut self, policy: TriggerPolicy, cx: &mut Context<Self>) {
        self.config.trigger_policy = policy;
        self.engine.send(AudioCommand::SetTriggerPolicy(policy));
        self.persist_config();
        cx.notify();
    }

    fn select_waveform(&mut self, waveform: SignalWaveform, cx: &mut Context<Self>) {
        self.config.waveform = waveform;
        self.engine.send(AudioCommand::SetWaveform(waveform));
        self.persist_config();
        cx.notify();
    }

    fn set_gain_db(&mut self, db: f32, cx: &mut Context<Self>) {
        let clamped = db.clamp(-70.0, -30.0);
        self.config.gain_db = clamped;
        self.engine.send(AudioCommand::SetGainDb(clamped));
        self.persist_config();
        cx.notify();
    }

    fn apply_tuned_params(&mut self, cx: &mut Context<Self>) {
        self.config.sanitize();
        self.engine
            .send(AudioCommand::UpdateParams(Box::new(self.config.clone())));
        self.persist_config();
        cx.notify();
    }

    fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        let target = !self.config.autostart;
        match autostart::set_autostart(target) {
            Ok(()) => {
                self.config.autostart = target;
                let msg = self.strings().autostart_notice(target);
                self.set_notice(msg);
                self.persist_config();
            }
            Err(err) => {
                self.set_notice(err);
            }
        }
        cx.notify();
    }

    fn toggle_close_to_tray(&mut self, cx: &mut Context<Self>) {
        self.config.close_to_tray = !self.config.close_to_tray;
        self.persist_config();
        cx.notify();
    }

    fn toggle_start_minimized(&mut self, cx: &mut Context<Self>) {
        self.config.start_minimized = !self.config.start_minimized;
        self.persist_config();
        cx.notify();
    }

    fn persist_config(&mut self) {
        if let Err(err) = self.config.save() {
            self.set_notice(err);
        }
    }

    fn format_uptime(&self) -> String {
        let Some(started) = self.snapshot.started_at else {
            return "--:--:--".to_string();
        };
        let secs = started.elapsed().as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        format!("{h:02}:{m:02}:{s:02}")
    }

    /// Returns (dot_color, badge_bg, badge_text, card_border)
    fn status_palette(&self) -> (Rgba, Rgba, Rgba, Rgba) {
        match self.snapshot.status {
            EngineStatus::Running => (
                Theme::green_bright(),
                Theme::green_soft(),
                Theme::green_text(),
                Theme::green_border(),
            ),
            EngineStatus::SmartIdleBackoff => (
                Theme::blue(),
                Theme::blue_soft(),
                Theme::blue_text(),
                Theme::blue_border(),
            ),
            EngineStatus::WaitingForDevice => (
                Theme::yellow(),
                Theme::yellow_soft(),
                Theme::yellow_text(),
                Theme::yellow_border(),
            ),
            EngineStatus::Paused => (
                Theme::neutral(),
                Theme::neutral_soft(),
                Theme::text_secondary(),
                Theme::border(),
            ),
            EngineStatus::Error => (
                Theme::red(),
                Theme::red_soft(),
                Theme::red(),
                Theme::red_border(),
            ),
        }
    }

    fn render_waveform_oscilloscope(&self) -> impl IntoElement {
        let status = self.snapshot.status;
        let policy = self.config.trigger_policy;
        let waveform = self.config.waveform;
        let gain_db = self.config.gain_db;
        let live_env = self.engine.live_envelope();
        let phase = self.wave_phase;
        let pink_buf = self.pink_buf;
        let sub_bass_hz = self.config.sub_bass_freq_hz;
        let dither_hz = self.config.dither_freq_hz;
        let noise_ratio = (self.config.noise_ratio_pct as f32) / 100.0;
        let ultra_khz = self.config.ultrasonic_freq_khz;

        let (stroke_color, fill_color) = match status {
            EngineStatus::Running => (
                Theme::green(),
                Rgba {
                    r: 0.204,
                    g: 0.659,
                    b: 0.325,
                    a: 0.14,
                },
            ),
            EngineStatus::SmartIdleBackoff => (
                Theme::blue(),
                Rgba {
                    r: 0.102,
                    g: 0.451,
                    b: 0.910,
                    a: 0.12,
                },
            ),
            EngineStatus::WaitingForDevice => (
                Theme::yellow(),
                Rgba {
                    r: 0.976,
                    g: 0.671,
                    b: 0.0,
                    a: 0.14,
                },
            ),
            EngineStatus::Paused => (
                Theme::border_strong(),
                Rgba {
                    r: 0.74,
                    g: 0.76,
                    b: 0.78,
                    a: 0.08,
                },
            ),
            EngineStatus::Error => (
                Theme::red(),
                Rgba {
                    r: 0.851,
                    g: 0.188,
                    b: 0.145,
                    a: 0.12,
                },
            ),
        };

        div()
            .w_full()
            .h(px(44.0))
            .rounded(px(10.0))
            .bg(Theme::bg_canvas())
            .border_1()
            .border_color(Theme::border())
            .overflow_hidden()
            .child(
                canvas(
                    move |_bounds, _window, _cx| (),
                    move |bounds, _, window, _cx| {
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w <= 2.0 || h <= 2.0 {
                            return;
                        }
                        let x0 = f32::from(bounds.origin.x);
                        let y0 = f32::from(bounds.origin.y);
                        let mid_y = y0 + h * 0.5;

                        // Subtle center baseline
                        let mut base = PathBuilder::stroke(px(1.0));
                        base.move_to(point(px(x0), px(mid_y)));
                        base.line_to(point(px(x0 + w), px(mid_y)));
                        if let Ok(path) = base.build() {
                            window.paint_path(path, Theme::border());
                        }

                        let gain_ratio = ((gain_db + 70.0) / 40.0).clamp(0.0, 1.0);
                        let max_amp = (h * 0.36) * (0.35 + 0.65 * gain_ratio);

                        let mut stroke_builder = PathBuilder::stroke(px(1.75));
                        let mut fill_builder = PathBuilder::fill();

                        for i in 0..SCOPE_POINTS {
                            let t = i as f32 / (SCOPE_POINTS - 1) as f32;
                            let x = x0 + t * w;
                            let y = match status {
                                EngineStatus::Paused | EngineStatus::Error => mid_y,
                                EngineStatus::WaitingForDevice => {
                                    mid_y + ((t * TAU * 2.0 - phase).sin()) * 2.5
                                }
                                EngineStatus::SmartIdleBackoff => {
                                    mid_y + ((t * TAU * 1.4 - phase).sin()) * 2.0
                                }
                                EngineStatus::Running => {
                                    if policy == TriggerPolicy::StreamOnly {
                                        mid_y
                                    } else {
                                        // Use live audio envelope so pulses & fades visibly flatten
                                        let env = live_env.max(0.03);
                                        let sample = match waveform {
                                            SignalWaveform::SubBassSine => {
                                                let cycles =
                                                    1.6 + ((sub_bass_hz - 12.0) / 13.0) * 1.8;
                                                (t * TAU * cycles - phase).sin()
                                            }
                                            SignalWaveform::PinkNoise => pink_buf[i],
                                            SignalWaveform::DitheredSine => {
                                                let cycles =
                                                    2.0 + ((dither_hz - 14.0) / 10.0) * 1.5;
                                                let sine = (t * TAU * cycles - phase).sin();
                                                (sine * (1.0 - noise_ratio * 0.4)
                                                    + pink_buf[i] * noise_ratio * 0.9)
                                                    .clamp(-1.0, 1.0)
                                            }
                                            SignalWaveform::Ultrasonic => {
                                                let cycles = 11.0 + (ultra_khz - 19.0) * 3.0;
                                                let carrier =
                                                    (t * TAU * cycles - phase * 2.4).sin();
                                                let env_mod = 0.78
                                                    + 0.22 * (t * TAU - phase * 0.5).sin();
                                                carrier * env_mod
                                            }
                                        };
                                        mid_y - sample * max_amp * env
                                    }
                                }
                            };

                            let pt = point(px(x), px(y));
                            if i == 0 {
                                stroke_builder.move_to(pt);
                                fill_builder.move_to(point(px(x), px(mid_y)));
                                fill_builder.line_to(pt);
                            } else {
                                stroke_builder.line_to(pt);
                                fill_builder.line_to(pt);
                            }
                        }

                        fill_builder.line_to(point(px(x0 + w), px(mid_y)));
                        fill_builder.close();

                        if let Ok(path) = fill_builder.build() {
                            window.paint_path(path, fill_color);
                        }
                        if let Ok(path) = stroke_builder.build() {
                            window.paint_path(path, stroke_color);
                        }
                    },
                )
                .size_full(),
            )
    }

    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close_to_tray = self.config.close_to_tray;
        let lang_label = self.config.language.switch_label();
        let is_macos = cfg!(target_os = "macos");

        let mut right_controls = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(
                div()
                    .id("btn-about-open")
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_full()
                    .bg(Theme::bg_tonal())
                    .border_1()
                    .border_color(Theme::border())
                    .font_family(Theme::mono_font())
                    .text_size(px(11.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_secondary())
                    .hover(|s| {
                        s.bg(Theme::blue_soft())
                            .border_color(Theme::blue_border())
                            .text_color(Theme::blue_text())
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_about = true;
                        cx.notify();
                    }))
                    .child("i"),
            )
            .child(
                div()
                    .id("btn-lang-toggle")
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(9.0))
                    .h(px(24.0))
                    .rounded_full()
                    .bg(Theme::bg_tonal())
                    .border_1()
                    .border_color(Theme::border())
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(Theme::text_secondary())
                    .hover(|s| {
                        s.bg(Theme::blue_soft())
                            .border_color(Theme::blue_border())
                            .text_color(Theme::blue_text())
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_language(cx);
                    }))
                    .child(lang_label),
            );

        if !is_macos {
            right_controls = right_controls
                .child(
                    div()
                        .id("btn-minimize-tray")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(26.0))
                        .rounded_full()
                        .text_size(px(13.0))
                        .text_color(Theme::text_secondary())
                        .hover(|s| s.bg(Theme::bg_hover()).text_color(Theme::text_primary()))
                        .cursor_pointer()
                        .on_click(|_, _, _| {
                            #[cfg(windows)]
                            platform::hide_main_window();
                        })
                        .child("—"),
                )
                .child(
                    div()
                        .id("btn-close")
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(28.0))
                        .h(px(26.0))
                        .rounded_full()
                        .text_size(px(14.0))
                        .text_color(Theme::text_secondary())
                        .hover(|s| s.bg(Theme::red_soft()).text_color(Theme::red()))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if close_to_tray {
                                #[cfg(windows)]
                                platform::hide_main_window();
                            } else {
                                this.engine.send(AudioCommand::Shutdown);
                                cx.quit();
                            }
                        }))
                        .child("×"),
                );
        }

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(40.0))
            .pl(if is_macos { px(78.0) } else { px(14.0) })
            .pr(px(14.0))
            .bg(Theme::bg_card())
            .border_b_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(Theme::blue()))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(Theme::red()))
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(Theme::yellow()),
                            )
                            .child(
                                div()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded_full()
                                    .bg(Theme::green_bright()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child("Bluetooth-Sound-Keep"),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(Theme::blue_soft())
                            .font_family(Theme::mono_font())
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::blue_text())
                            .child(Theme::audio_backend_badge()),
                    ),
            )
            .child(right_controls)
    }

    /// Left column: unified status & live waveform card + system switches
    fn render_left_console(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let (dot_color, badge_bg, badge_text, card_border) = self.status_palette();
        let status_tag = s.status_tag(self.snapshot.status);
        let subtitle = s.uptime_subtitle(self.snapshot.status);
        let btn_label = s.power_button(self.snapshot.status);
        let uptime = self.format_uptime();

        let is_primary_cta = matches!(
            self.snapshot.status,
            EngineStatus::Paused | EngineStatus::Error
        );

        let policy_chip = if self.config.trigger_policy == TriggerPolicy::StreamOnly {
            format!(
                "{} · {}",
                s.trigger_label(self.config.trigger_policy),
                s.trigger_badge(self.config.trigger_policy)
            )
        } else {
            format!(
                "{} · {}",
                s.trigger_label(self.config.trigger_policy),
                s.waveform_label(self.config.waveform)
            )
        };

        let gain_readout = if self.config.trigger_policy == TriggerPolicy::StreamOnly {
            "0 dBFS".to_string()
        } else {
            format!("{:.0} dBFS", self.config.gain_db)
        };

        let scope_label = s.scope_label(
            self.snapshot.status,
            self.config.trigger_policy,
            self.config.waveform,
        );

        let status_card = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(12.0))
            .rounded(px(16.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(card_border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(9.0))
                            .py(px(4.0))
                            .rounded_full()
                            .bg(badge_bg)
                            .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot_color))
                            .child(
                                div()
                                    .font_family(Theme::mono_font())
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(badge_text)
                                    .child(status_tag),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-hero-toggle")
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(px(14.0))
                            .py(px(4.5))
                            .rounded_full()
                            .bg(if is_primary_cta {
                                Theme::blue()
                            } else {
                                Theme::bg_tonal()
                            })
                            .border_1()
                            .border_color(if is_primary_cta {
                                Theme::blue()
                            } else {
                                Theme::border()
                            })
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_primary_cta {
                                Theme::on_solid()
                            } else {
                                Theme::text_primary()
                            })
                            .hover(|st| {
                                if is_primary_cta {
                                    st.bg(Theme::blue_hover())
                                } else {
                                    st.bg(Theme::bg_hover())
                                }
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_running();
                                cx.notify();
                            }))
                            .child(btn_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .font_family(Theme::mono_font())
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(uptime)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(subtitle)),
                    )
                    .child(
                        div().pt(px(2.0)).flex().child(
                            div()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded_full()
                                .bg(Theme::blue_soft())
                                .text_size(px(10.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(Theme::blue_text())
                                .child(SharedString::from(policy_chip)),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(scope_label)),
                            )
                            .child(
                                div()
                                    .font_family(Theme::mono_font())
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(match self.snapshot.status {
                                        EngineStatus::Running => Theme::green_text(),
                                        EngineStatus::SmartIdleBackoff => Theme::blue_text(),
                                        _ => Theme::text_muted(),
                                    })
                                    .child(SharedString::from(gain_readout)),
                            ),
                    )
                    .child(self.render_waveform_oscilloscope()),
            );

        let system_card = div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(7.0))
            .px(px(13.0))
            .py(px(10.0))
            .rounded(px(16.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .id("row-autostart")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_autostart(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .child(s.autostart_title()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(s.autostart_desc()),
                            ),
                    )
                    .child(self.render_switch(self.config.autostart)),
            )
            .child(div().h(px(1.0)).w_full().bg(Theme::border()))
            .child(
                div()
                    .id("row-close-to-tray")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_close_to_tray(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .child(s.close_to_tray_title()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(s.close_to_tray_desc()),
                            ),
                    )
                    .child(self.render_switch(self.config.close_to_tray)),
            )
            .child(div().h(px(1.0)).w_full().bg(Theme::border()))
            .child(
                div()
                    .id("row-start-minimized")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_start_minimized(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .child(s.start_minimized_title()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(s.start_minimized_desc()),
                            ),
                    )
                    .child(self.render_switch(self.config.start_minimized)),
            );

        div()
            .w(px(244.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(status_card)
            .child(system_card)
    }

    /// Right column: top tab bar + either Devices panel or Strategy & Params panel
    fn render_right_deck(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let on_devices = self.active_tab == RightTab::Devices;
        let on_strategy = self.active_tab == RightTab::Strategy;

        let tab_bar = div()
            .flex()
            .items_center()
            .p(px(3.0))
            .rounded_full()
            .bg(Theme::bg_tonal())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .id("tab-devices")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(4.5))
                    .rounded_full()
                    .bg(if on_devices {
                        Theme::bg_card()
                    } else {
                        Theme::bg_tonal()
                    })
                    .border_1()
                    .border_color(if on_devices {
                        Theme::border()
                    } else {
                        Theme::bg_tonal()
                    })
                    .text_size(px(12.0))
                    .font_weight(if on_devices {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if on_devices {
                        Theme::blue_text()
                    } else {
                        Theme::text_secondary()
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_tab = RightTab::Devices;
                        cx.notify();
                    }))
                    .child(s.tab_devices())
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(0.5))
                            .rounded_full()
                            .bg(Theme::blue_soft())
                            .font_family(Theme::mono_font())
                            .text_size(px(10.0))
                            .text_color(Theme::blue_text())
                            .child(format!("{}", self.snapshot.devices.len())),
                    ),
            )
            .child(
                div()
                    .id("tab-strategy")
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(4.5))
                    .rounded_full()
                    .bg(if on_strategy {
                        Theme::bg_card()
                    } else {
                        Theme::bg_tonal()
                    })
                    .border_1()
                    .border_color(if on_strategy {
                        Theme::border()
                    } else {
                        Theme::bg_tonal()
                    })
                    .text_size(px(12.0))
                    .font_weight(if on_strategy {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(if on_strategy {
                        Theme::blue_text()
                    } else {
                        Theme::text_secondary()
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_tab = RightTab::Strategy;
                        cx.notify();
                    }))
                    .child(s.tab_strategy())
                    .child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(if on_strategy {
                                Theme::blue()
                            } else {
                                Theme::border_strong()
                            }),
                    ),
            );

        let mut col = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(tab_bar);

        if on_devices {
            col = col.child(self.render_devices_tab(cx));
        } else {
            col = col.child(self.render_strategy_tab(cx));
        }

        col
    }

    fn render_devices_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let follow_default_selected = self.config.target_device.is_none();
        let dev_count_text = s.device_count(self.snapshot.devices.len());

        let mut list = div()
            .id("device-list-scroll")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .overflow_y_scroll();

        list = list.child(
            div()
                .id("dev-follow-default")
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(7.0))
                .rounded(px(10.0))
                .bg(if follow_default_selected {
                    Theme::blue_soft()
                } else {
                    Theme::bg_tonal()
                })
                .border_1()
                .border_color(if follow_default_selected {
                    Theme::blue_border()
                } else {
                    Theme::bg_tonal()
                })
                .hover(|st| {
                    if follow_default_selected {
                        st.bg(Theme::blue_soft())
                    } else {
                        st.bg(Theme::bg_hover())
                    }
                })
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_device(None, cx);
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(7.0))
                                .h(px(7.0))
                                .rounded_full()
                                .bg(if follow_default_selected {
                                    Theme::blue()
                                } else {
                                    Theme::border_strong()
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(if follow_default_selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if follow_default_selected {
                                    Theme::blue_text()
                                } else {
                                    Theme::text_primary()
                                })
                                .child(s.follow_default()),
                        ),
                )
                .child(
                    div()
                        .px(px(7.0))
                        .py(px(1.5))
                        .rounded_full()
                        .bg(if follow_default_selected {
                            Theme::blue()
                        } else {
                            Theme::bg_card()
                        })
                        .text_size(px(10.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if follow_default_selected {
                            Theme::on_solid()
                        } else {
                            Theme::text_muted()
                        })
                        .child(if follow_default_selected {
                            s.badge_selected()
                        } else {
                            s.badge_auto()
                        }),
                ),
        );

        for (idx, dev) in self.snapshot.devices.iter().enumerate() {
            let selected = self.config.target_device.as_deref() == Some(dev.name.as_str());
            let dev_name_for_click = dev.name.clone();
            let badge = if dev.is_likely_bluetooth {
                s.badge_bluetooth()
            } else if dev.is_default {
                s.badge_default()
            } else {
                s.badge_audio()
            };

            list = list.child(
                div()
                    .id(("dev-item", idx))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(10.0))
                    .bg(if selected {
                        Theme::green_soft()
                    } else {
                        Theme::bg_tonal()
                    })
                    .border_1()
                    .border_color(if selected {
                        Theme::green_border()
                    } else {
                        Theme::bg_tonal()
                    })
                    .hover(|st| {
                        if selected {
                            st.bg(Theme::green_soft())
                        } else {
                            st.bg(Theme::bg_hover())
                        }
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_device(Some(dev_name_for_click.clone()), cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(7.0))
                                    .h(px(7.0))
                                    .rounded_full()
                                    .bg(if selected {
                                        Theme::green_bright()
                                    } else {
                                        Theme::border_strong()
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_hidden()
                                    .text_size(px(12.0))
                                    .font_weight(if selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if selected {
                                        Theme::green_text()
                                    } else {
                                        Theme::text_primary()
                                    })
                                    .child(SharedString::from(dev.name.clone())),
                            ),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(if selected {
                                Theme::green()
                            } else {
                                Theme::bg_card()
                            })
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if selected {
                                Theme::on_solid()
                            } else {
                                Theme::text_secondary()
                            })
                            .child(if selected { s.badge_locked() } else { badge }),
                    ),
            );
        }

        let summary_extra = match self.config.trigger_policy {
            TriggerPolicy::SmartIdle => format!(" ({}s)", self.config.idle_threshold_secs),
            TriggerPolicy::Intermittent => format!(" ({}s)", self.config.pulse_period_secs),
            _ => String::new(),
        };
        let summary_text = if self.config.trigger_policy == TriggerPolicy::StreamOnly {
            format!(
                "{} · {}",
                s.trigger_label(self.config.trigger_policy),
                s.trigger_badge(self.config.trigger_policy)
            )
        } else {
            format!(
                "{}{} · {} · {:.0} dBFS",
                s.trigger_label(self.config.trigger_policy),
                summary_extra,
                s.waveform_label(self.config.waveform),
                self.config.gain_db
            )
        };

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(12.0))
                    .rounded(px(16.0))
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(Theme::text_primary())
                                            .child(s.device_section_title()),
                                    )
                                    .child(
                                        div()
                                            .font_family(Theme::mono_font())
                                            .text_size(px(10.5))
                                            .text_color(Theme::text_muted())
                                            .child(SharedString::from(dev_count_text)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("btn-refresh-devices")
                                    .px(px(10.0))
                                    .py(px(3.0))
                                    .rounded_full()
                                    .bg(Theme::blue_soft())
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::blue_text())
                                    .hover(|st| {
                                        st.bg(Theme::blue()).text_color(Theme::on_solid())
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.engine.send(AudioCommand::RefreshDevices);
                                        this.engine.send(AudioCommand::Reconnect);
                                        cx.notify();
                                    }))
                                    .child(s.refresh_devices()),
                            ),
                    )
                    .child(list),
            )
            .child(
                div()
                    .id("btn-jump-strategy")
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(14.0))
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .hover(|st| st.border_color(Theme::blue_border()))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.active_tab = RightTab::Strategy;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(Theme::text_muted())
                                    .child(s.current_strategy_label()),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(summary_text)),
                            ),
                    )
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(3.5))
                            .rounded_full()
                            .bg(Theme::blue_soft())
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Theme::blue_text())
                            .child(s.adjust_params_cta()),
                    ),
            )
    }

    fn render_stepper(
        &self,
        id_prefix: &'static str,
        label: &'static str,
        value: String,
        on_dec: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        on_inc: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(Theme::text_secondary())
                    .child(label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(4.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(Theme::bg_tonal())
                    .child(
                        div()
                            .id((id_prefix, 0usize))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .bg(Theme::bg_card())
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .hover(|st| st.bg(Theme::blue_soft()).text_color(Theme::blue_text()))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_dec(this, cx);
                            }))
                            .child("−"),
                    )
                    .child(
                        div()
                            .px(px(3.0))
                            .font_family(Theme::mono_font())
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::blue_text())
                            .child(SharedString::from(value)),
                    )
                    .child(
                        div()
                            .id((id_prefix, 1usize))
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .bg(Theme::bg_card())
                            .text_size(px(11.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .hover(|st| st.bg(Theme::blue_soft()).text_color(Theme::blue_text()))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_inc(this, cx);
                            }))
                            .child("+"),
                    ),
            )
    }

    fn render_strategy_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let stream_only = self.config.trigger_policy == TriggerPolicy::StreamOnly;

        // 1. Trigger Policy Card
        let policies = [
            TriggerPolicy::Continuous,
            TriggerPolicy::Intermittent,
            TriggerPolicy::SmartIdle,
            TriggerPolicy::StreamOnly,
        ];
        let mut trigger_seg = div()
            .flex()
            .gap(px(4.0))
            .p(px(3.0))
            .rounded_full()
            .bg(Theme::bg_tonal());
        for (i, policy) in policies.into_iter().enumerate() {
            let active = self.config.trigger_policy == policy;
            trigger_seg = trigger_seg.child(
                div()
                    .id(("trigger-seg", i))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(if active {
                        Theme::bg_card()
                    } else {
                        Theme::bg_tonal()
                    })
                    .border_1()
                    .border_color(if active {
                        Theme::blue_border()
                    } else {
                        Theme::bg_tonal()
                    })
                    .text_size(px(11.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        Theme::blue_text()
                    } else {
                        Theme::text_secondary()
                    })
                    .hover(|st| st.text_color(Theme::text_primary()))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_trigger_policy(policy, cx);
                    }))
                    .child(
                        div()
                            .w(px(5.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(if active {
                                Theme::blue()
                            } else {
                                Theme::border_strong()
                            }),
                    )
                    .child(s.trigger_label(policy)),
            );
        }

        let mut trigger_card = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(s.trigger_section_title()),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(Theme::green_soft())
                            .text_size(px(10.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Theme::green_text())
                            .child(s.trigger_badge(self.config.trigger_policy)),
                    ),
            )
            .child(trigger_seg)
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(Theme::text_muted())
                    .child(s.trigger_desc(self.config.trigger_policy)),
            );

        if self.config.trigger_policy == TriggerPolicy::SmartIdle {
            trigger_card = trigger_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pt(px(5.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(self.render_stepper(
                        "step-idle",
                        s.param_idle_threshold(),
                        format!("{}s", self.config.idle_threshold_secs),
                        |this, cx| {
                            this.config.idle_threshold_secs =
                                this.config.idle_threshold_secs.saturating_sub(5).max(5);
                            this.apply_tuned_params(cx);
                        },
                        |this, cx| {
                            this.config.idle_threshold_secs =
                                (this.config.idle_threshold_secs + 5).min(180);
                            this.apply_tuned_params(cx);
                        },
                        cx,
                    ))
                    .child(self.render_stepper(
                        "step-fade-smart",
                        s.param_fade(),
                        format!("{}ms", self.config.fade_ms),
                        |this, cx| {
                            this.config.fade_ms = this.config.fade_ms.saturating_sub(10).max(10);
                            this.apply_tuned_params(cx);
                        },
                        |this, cx| {
                            this.config.fade_ms = (this.config.fade_ms + 10).min(200);
                            this.apply_tuned_params(cx);
                        },
                        cx,
                    )),
            );
        } else if self.config.trigger_policy == TriggerPolicy::Intermittent {
            trigger_card = trigger_card.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(5.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(self.render_stepper(
                        "step-period",
                        s.param_period(),
                        format!("{}s", self.config.pulse_period_secs),
                        |this, cx| {
                            this.config.pulse_period_secs =
                                this.config.pulse_period_secs.saturating_sub(15).max(15);
                            this.apply_tuned_params(cx);
                        },
                        |this, cx| {
                            this.config.pulse_period_secs =
                                (this.config.pulse_period_secs + 15).min(300);
                            this.apply_tuned_params(cx);
                        },
                        cx,
                    ))
                    .child(self.render_stepper(
                        "step-dur",
                        s.param_duration(),
                        format!("{:.1}s", self.config.pulse_duration_secs),
                        |this, cx| {
                            this.config.pulse_duration_secs =
                                (this.config.pulse_duration_secs - 0.5).max(0.5);
                            this.apply_tuned_params(cx);
                        },
                        |this, cx| {
                            this.config.pulse_duration_secs =
                                (this.config.pulse_duration_secs + 0.5).min(5.0);
                            this.apply_tuned_params(cx);
                        },
                        cx,
                    ))
                    .child(self.render_stepper(
                        "step-fade-pulse",
                        s.param_fade(),
                        format!("{}ms", self.config.fade_ms),
                        |this, cx| {
                            this.config.fade_ms = this.config.fade_ms.saturating_sub(10).max(10);
                            this.apply_tuned_params(cx);
                        },
                        |this, cx| {
                            this.config.fade_ms = (this.config.fade_ms + 10).min(200);
                            this.apply_tuned_params(cx);
                        },
                        cx,
                    )),
            );
        }

        // 2. Signal Waveform Card
        let waveforms = [
            SignalWaveform::SubBassSine,
            SignalWaveform::PinkNoise,
            SignalWaveform::DitheredSine,
            SignalWaveform::Ultrasonic,
        ];
        let mut wave_seg = div()
            .flex()
            .gap(px(4.0))
            .p(px(3.0))
            .rounded_full()
            .bg(Theme::bg_tonal());
        for (i, wf) in waveforms.into_iter().enumerate() {
            let active = self.config.waveform == wf;
            wave_seg = wave_seg.child(
                div()
                    .id(("wave-seg", i))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(if active && !stream_only {
                        Theme::bg_card()
                    } else {
                        Theme::bg_tonal()
                    })
                    .border_1()
                    .border_color(if active && !stream_only {
                        Theme::blue_border()
                    } else {
                        Theme::bg_tonal()
                    })
                    .text_size(px(11.0))
                    .font_weight(if active && !stream_only {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if stream_only {
                        Theme::text_muted()
                    } else if active {
                        Theme::blue_text()
                    } else {
                        Theme::text_secondary()
                    })
                    .when(!stream_only, |d| {
                        d.cursor_pointer()
                            .hover(|st| st.text_color(Theme::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select_waveform(wf, cx);
                            }))
                    })
                    .child(
                        div()
                            .w(px(5.0))
                            .h(px(5.0))
                            .rounded_full()
                            .bg(if active && !stream_only {
                                Theme::blue()
                            } else {
                                Theme::border_strong()
                            }),
                    )
                    .child(s.waveform_label(wf)),
            );
        }

        let wave_hint = if stream_only {
            s.stream_only_hint().to_string()
        } else {
            match self.config.waveform {
                SignalWaveform::SubBassSine => format!("{:.0} Hz", self.config.sub_bass_freq_hz),
                SignalWaveform::PinkNoise => "1/f Pink".to_string(),
                SignalWaveform::DitheredSine => format!(
                    "{:.0} Hz + {}%",
                    self.config.dither_freq_hz, self.config.noise_ratio_pct
                ),
                SignalWaveform::Ultrasonic => format!("{:.1} kHz", self.config.ultrasonic_freq_khz),
            }
        };

        let mut wave_params_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0));

        if !stream_only {
            match self.config.waveform {
                SignalWaveform::SubBassSine => {
                    wave_params_row = wave_params_row
                        .child(self.render_stepper(
                            "step-sub-freq",
                            s.param_freq(),
                            format!("{:.0}Hz", self.config.sub_bass_freq_hz),
                            |this, cx| {
                                this.config.sub_bass_freq_hz =
                                    (this.config.sub_bass_freq_hz - 1.0).max(12.0);
                                this.apply_tuned_params(cx);
                            },
                            |this, cx| {
                                this.config.sub_bass_freq_hz =
                                    (this.config.sub_bass_freq_hz + 1.0).min(25.0);
                                this.apply_tuned_params(cx);
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(Theme::text_muted())
                                .child(s.waveform_tip(SignalWaveform::SubBassSine)),
                        );
                }
                SignalWaveform::PinkNoise => {
                    wave_params_row = wave_params_row.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(Theme::text_muted())
                            .child(s.waveform_tip(SignalWaveform::PinkNoise)),
                    );
                }
                SignalWaveform::DitheredSine => {
                    wave_params_row = wave_params_row
                        .child(self.render_stepper(
                            "step-dither-freq",
                            s.param_freq(),
                            format!("{:.0}Hz", self.config.dither_freq_hz),
                            |this, cx| {
                                this.config.dither_freq_hz =
                                    (this.config.dither_freq_hz - 1.0).max(14.0);
                                this.apply_tuned_params(cx);
                            },
                            |this, cx| {
                                this.config.dither_freq_hz =
                                    (this.config.dither_freq_hz + 1.0).min(24.0);
                                this.apply_tuned_params(cx);
                            },
                            cx,
                        ))
                        .child(self.render_stepper(
                            "step-noise-ratio",
                            s.param_noise_ratio(),
                            format!("{}%", self.config.noise_ratio_pct),
                            |this, cx| {
                                this.config.noise_ratio_pct =
                                    this.config.noise_ratio_pct.saturating_sub(5).max(5);
                                this.apply_tuned_params(cx);
                            },
                            |this, cx| {
                                this.config.noise_ratio_pct =
                                    (this.config.noise_ratio_pct + 5).min(60);
                                this.apply_tuned_params(cx);
                            },
                            cx,
                        ));
                }
                SignalWaveform::Ultrasonic => {
                    wave_params_row = wave_params_row
                        .child(self.render_stepper(
                            "step-ultra-freq",
                            s.param_freq(),
                            format!("{:.1}kHz", self.config.ultrasonic_freq_khz),
                            |this, cx| {
                                this.config.ultrasonic_freq_khz =
                                    (this.config.ultrasonic_freq_khz - 0.5).max(19.0);
                                this.apply_tuned_params(cx);
                            },
                            |this, cx| {
                                this.config.ultrasonic_freq_khz =
                                    (this.config.ultrasonic_freq_khz + 0.5).min(22.0);
                                this.apply_tuned_params(cx);
                            },
                            cx,
                        ))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(Theme::text_muted())
                                .child(s.waveform_tip(SignalWaveform::Ultrasonic)),
                        );
                }
            }
        } else {
            wave_params_row = wave_params_row.child(
                div()
                    .text_size(px(10.5))
                    .text_color(Theme::text_muted())
                    .child(s.stream_only_hint()),
            );
        }

        let wave_card = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if stream_only {
                                Theme::text_muted()
                            } else {
                                Theme::text_primary()
                            })
                            .child(s.waveform_section_title()),
                    )
                    .child(
                        div()
                            .font_family(Theme::mono_font())
                            .text_size(px(10.5))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(wave_hint)),
                    ),
            )
            .child(wave_seg)
            .child(wave_params_row);

        // 3. Output Gain Card
        let mut gain_bar = div().flex().items_center().gap(px(5.0));
        for (idx, preset_db) in GAIN_PRESETS.into_iter().enumerate() {
            let filled = !stream_only && self.config.gain_db >= preset_db - 0.1;
            let exact = !stream_only && (self.config.gain_db - preset_db).abs() < 4.0;
            gain_bar = gain_bar.child(
                div()
                    .id(("gain-step", idx))
                    .flex_1()
                    .h(px(16.0))
                    .flex()
                    .items_center()
                    .when(!stream_only, |d| {
                        d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                            this.set_gain_db(preset_db, cx);
                        }))
                    })
                    .child(
                        div()
                            .w_full()
                            .h(if exact { px(8.0) } else { px(5.0) })
                            .rounded_full()
                            .bg(if filled {
                                Theme::blue()
                            } else {
                                Theme::bg_hover()
                            }),
                    ),
            );
        }

        let gain_card = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .px(px(12.0))
            .py(px(9.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if stream_only {
                                Theme::text_muted()
                            } else {
                                Theme::text_primary()
                            })
                            .child(s.gain_section_title()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .id("btn-gain-minus")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(22.0))
                                    .h(px(20.0))
                                    .rounded_full()
                                    .bg(Theme::bg_tonal())
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if stream_only {
                                        Theme::text_muted()
                                    } else {
                                        Theme::text_primary()
                                    })
                                    .when(!stream_only, |d| {
                                        d.cursor_pointer()
                                            .hover(|st| {
                                                st.bg(Theme::blue_soft())
                                                    .text_color(Theme::blue_text())
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_gain_db(this.config.gain_db - 1.0, cx);
                                            }))
                                    })
                                    .child("−"),
                            )
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(1.5))
                                    .rounded_full()
                                    .bg(if stream_only {
                                        Theme::bg_tonal()
                                    } else {
                                        Theme::blue_soft()
                                    })
                                    .font_family(Theme::mono_font())
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if stream_only {
                                        Theme::text_muted()
                                    } else {
                                        Theme::blue_text()
                                    })
                                    .child(format!("{:.0} dBFS", self.config.gain_db)),
                            )
                            .child(
                                div()
                                    .id("btn-gain-plus")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(22.0))
                                    .h(px(20.0))
                                    .rounded_full()
                                    .bg(Theme::bg_tonal())
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if stream_only {
                                        Theme::text_muted()
                                    } else {
                                        Theme::text_primary()
                                    })
                                    .when(!stream_only, |d| {
                                        d.cursor_pointer()
                                            .hover(|st| {
                                                st.bg(Theme::blue_soft())
                                                    .text_color(Theme::blue_text())
                                            })
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.set_gain_db(this.config.gain_db + 1.0, cx);
                                            }))
                                    })
                                    .child("+"),
                            ),
                    ),
            )
            .child(gain_bar)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_family(Theme::mono_font())
                    .text_size(px(9.5))
                    .text_color(Theme::text_muted())
                    .child("-70 dB")
                    .child("-54 dB")
                    .child("-30 dB"),
            );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(8.0))
            .child(trigger_card)
            .child(wave_card)
            .child(gain_card)
    }

    fn render_switch(&self, on: bool) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .w(px(34.0))
            .h(px(19.0))
            .px(px(3.0))
            .rounded_full()
            .bg(if on { Theme::blue() } else { Theme::bg_hover() })
            .border_1()
            .border_color(if on {
                Theme::blue()
            } else {
                Theme::border_strong()
            })
            .justify_end()
            .when(!on, |d| d.justify_start())
            .child(
                div()
                    .w(px(11.0))
                    .h(px(11.0))
                    .rounded_full()
                    .bg(if on {
                        Theme::on_solid()
                    } else {
                        Theme::text_secondary()
                    }),
            )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let footer_msg = self
            .status_notice
            .as_ref()
            .map(|(msg, _)| msg.clone())
            .unwrap_or_else(|| {
                let text = s.format_event(&self.snapshot.last_event);
                match &self.snapshot.last_event_time {
                    Some(ts) => format!("{ts} {text}"),
                    None => text,
                }
            });

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(28.0))
            .px(px(14.0))
            .bg(Theme::bg_card())
            .border_t_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_size(px(11.0))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(footer_msg)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .when_some(self.available_update.clone(), |row, info| {
                        let label = format!("↑ v{}", info.latest_version);
                        row.child(
                            div()
                                .id("btn-footer-update")
                                .px(px(7.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(Theme::blue_soft())
                                .border_1()
                                .border_color(Theme::blue_border())
                                .font_family(Theme::mono_font())
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(Theme::blue_text())
                                .hover(|st| st.bg(Theme::blue()).text_color(Theme::on_solid()))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_about = false;
                                    this.show_update_modal = true;
                                    cx.notify();
                                }))
                                .child(label),
                        )
                    })
                    .child(
                        div()
                            .id("btn-footer-version")
                            .px(px(6.0))
                            .py(px(1.0))
                            .rounded_full()
                            .font_family(Theme::mono_font())
                            .text_size(px(10.5))
                            .text_color(Theme::text_muted())
                            .hover(|st| st.bg(Theme::blue_soft()).text_color(Theme::blue_text()))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_about = true;
                                cx.notify();
                            }))
                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                    ),
            )
    }

    fn render_about_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let backdrop = Rgba {
            r: 0.125,
            g: 0.129,
            b: 0.141,
            a: 0.36,
        };

        div()
            .id("about-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(backdrop)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_about = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("about-card")
                    .w(px(320.0))
                    .p(px(18.0))
                    .rounded(px(18.0))
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        // Top icon + title + version + close X
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        // App brand sound-bar icon badge
                                        div()
                                            .w(px(40.0))
                                            .h(px(40.0))
                                            .rounded(px(12.0))
                                            .bg(Theme::blue_soft())
                                            .border_1()
                                            .border_color(Theme::blue_border())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .w(px(4.0))
                                                    .h(px(10.0))
                                                    .rounded_full()
                                                    .bg(Theme::blue()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(4.0))
                                                    .h(px(20.0))
                                                    .rounded_full()
                                                    .bg(Theme::green_bright()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(4.0))
                                                    .h(px(14.0))
                                                    .rounded_full()
                                                    .bg(Theme::yellow()),
                                            )
                                            .child(
                                                div()
                                                    .w(px(4.0))
                                                    .h(px(8.0))
                                                    .rounded_full()
                                                    .bg(Theme::red()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(Theme::text_primary())
                                                    .child("Bluetooth-Sound-Keep"),
                                            )
                                            .child(
                                                div().flex().child(
                                                    div()
                                                        .px(px(7.0))
                                                        .py(px(1.0))
                                                        .rounded_full()
                                                        .bg(Theme::blue_soft())
                                                        .font_family(Theme::mono_font())
                                                        .text_size(px(10.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(Theme::blue_text())
                                                        .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                                                ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("btn-about-x")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_full()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_secondary())
                                    .hover(|st| {
                                        st.bg(Theme::bg_hover()).text_color(Theme::text_primary())
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_about = false;
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    )
                    .child(
                        // Platform + GitHub info block
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .p(px(11.0))
                            .rounded(px(12.0))
                            .bg(Theme::bg_canvas())
                            .border_1()
                            .border_color(Theme::border())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(Theme::text_secondary())
                                            .child(s.about_platform_label()),
                                    )
                                    .child(
                                        div()
                                            .font_family(Theme::mono_font())
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(Theme::text_primary())
                                            .child(platform::platform_label()),
                                    ),
                            )
                            .child(div().h(px(1.0)).w_full().bg(Theme::border()))
                            .child(
                                div()
                                    .id("btn-about-github")
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .px(px(8.0))
                                    .py(px(5.0))
                                    .rounded(px(8.0))
                                    .bg(Theme::blue_soft())
                                    .hover(|st| st.bg(Theme::blue()).text_color(Theme::on_solid()))
                                    .text_color(Theme::blue_text())
                                    .cursor_pointer()
                                    .on_click(|_, _, _| {
                                        platform::open_url(GITHUB_REPO_URL);
                                    })
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child("GitHub · Bluetooth-Sound-Keep"),
                                    )
                                    .child(
                                        div()
                                            .font_family(Theme::mono_font())
                                            .text_size(px(11.5))
                                            .child("↗"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .id("btn-about-check-update")
                                    .px(px(12.0))
                                    .py(px(5.5))
                                    .rounded_full()
                                    .bg(Theme::bg_tonal())
                                    .border_1()
                                    .border_color(Theme::border())
                                    .hover(|st| {
                                        st.bg(Theme::blue_soft())
                                            .border_color(Theme::blue_border())
                                            .text_color(Theme::blue_text())
                                    })
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_update_check(true, cx);
                                    }))
                                    .child(if self.checking_update {
                                        s.update_checking()
                                    } else {
                                        s.update_check_btn()
                                    }),
                            )
                            .child(
                                div()
                                    .id("btn-about-close")
                                    .px(px(16.0))
                                    .py(px(5.5))
                                    .rounded_full()
                                    .bg(Theme::blue())
                                    .hover(|st| st.bg(Theme::blue_hover()))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(Theme::on_solid())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_about = false;
                                        cx.notify();
                                    }))
                                    .child(s.about_close()),
                            ),
                    ),
            )
    }

    fn render_update_modal(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let Some(info) = self.available_update.clone() else {
            return div().id("update-modal-empty");
        };
        let release_url = info.release_url.clone();
        let latest_badge = format!("v{}", info.latest_version);
        let backdrop = Rgba {
            r: 0.125,
            g: 0.129,
            b: 0.141,
            a: 0.36,
        };

        div()
            .id("update-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(backdrop)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_update_modal = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("update-card")
                    .w(px(360.0))
                    .p(px(18.0))
                    .rounded(px(18.0))
                    .bg(Theme::bg_card())
                    .border_1()
                    .border_color(Theme::border())
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .w(px(28.0))
                                            .h(px(28.0))
                                            .rounded(px(9.0))
                                            .bg(Theme::blue_soft())
                                            .border_1()
                                            .border_color(Theme::blue_border())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(13.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(Theme::blue_text())
                                            .child("↑"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(Theme::text_primary())
                                            .child(s.update_modal_title()),
                                    ),
                            )
                            .child(
                                div()
                                    .id("btn-update-x")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(26.0))
                                    .h(px(26.0))
                                    .rounded_full()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_secondary())
                                    .hover(|st| {
                                        st.bg(Theme::bg_hover()).text_color(Theme::text_primary())
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_update_modal = false;
                                        cx.notify();
                                    }))
                                    .child("×"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(14.0))
                            .py(px(11.0))
                            .rounded(px(12.0))
                            .bg(Theme::bg_canvas())
                            .border_1()
                            .border_color(Theme::border())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(Theme::text_muted())
                                            .child(s.update_current_label()),
                                    )
                                    .child(
                                        div()
                                            .font_family(Theme::mono_font())
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(Theme::text_secondary())
                                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_muted())
                                    .child("→"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(Theme::blue_text())
                                            .child(s.update_latest_label()),
                                    )
                                    .child(
                                        div()
                                            .px(px(8.0))
                                            .py(px(1.5))
                                            .rounded_full()
                                            .bg(Theme::blue_soft())
                                            .border_1()
                                            .border_color(Theme::blue_border())
                                            .font_family(Theme::mono_font())
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(Theme::blue_text())
                                            .child(latest_badge),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(s.update_modal_desc()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .pt(px(2.0))
                            .child(
                                div()
                                    .id("btn-update-skip")
                                    .px(px(10.0))
                                    .py(px(5.5))
                                    .rounded_full()
                                    .text_size(px(11.5))
                                    .text_color(Theme::text_muted())
                                    .hover(|st| {
                                        st.bg(Theme::bg_hover()).text_color(Theme::text_primary())
                                    })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.skip_available_update(cx);
                                    }))
                                    .child(s.update_skip_btn()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .id("btn-update-later")
                                            .px(px(12.0))
                                            .py(px(5.5))
                                            .rounded_full()
                                            .bg(Theme::bg_tonal())
                                            .hover(|st| st.bg(Theme::bg_hover()))
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(Theme::text_primary())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.show_update_modal = false;
                                                cx.notify();
                                            }))
                                            .child(s.update_later_btn()),
                                    )
                                    .child(
                                        div()
                                            .id("btn-update-download")
                                            .px(px(14.0))
                                            .py(px(5.5))
                                            .rounded_full()
                                            .bg(Theme::blue())
                                            .hover(|st| st.bg(Theme::blue_hover()))
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(Theme::on_solid())
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                platform::open_url(&release_url);
                                                this.show_update_modal = false;
                                                cx.notify();
                                            }))
                                            .child(s.update_download_btn()),
                                    ),
                            ),
                    ),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(Theme::bg_canvas())
            .text_color(Theme::text_primary())
            .font_family(Theme::ui_font())
            .child(self.render_titlebar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .flex()
                    .flex_row()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .child(self.render_left_console(cx))
                    .child(self.render_right_deck(cx)),
            )
            .child(self.render_footer(cx))
            .when(self.show_about, |root| {
                root.child(self.render_about_modal(cx))
            })
            .when(self.show_update_modal, |root| {
                root.child(self.render_update_modal(cx))
            })
    }
}

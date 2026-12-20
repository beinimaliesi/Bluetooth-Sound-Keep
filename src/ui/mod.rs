pub mod theme;

use crate::audio::{AudioCommand, AudioEngineHandle, EngineSnapshot, EngineStatus};
use crate::config::{AppConfig, SignalMode};
use crate::i18n::Strings;
use crate::platform;
use crate::platform::autostart;
use crate::platform::tray::{TrayAction, TrayController};
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{
    div, px, Context, FontWeight, IntoElement, Rgba, SharedString, Window, WindowControlArea,
};
use std::time::{Duration, Instant};

const GAIN_PRESETS: [f32; 6] = [-70.0, -62.0, -54.0, -46.0, -38.0, -30.0];
const NOTICE_TTL: Duration = Duration::from_secs(4);
const METER_HEIGHTS: [f32; 12] = [
    6.0, 10.0, 14.0, 18.0, 22.0, 24.0, 22.0, 18.0, 15.0, 11.0, 8.0, 5.0,
];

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
}

impl AppView {
    pub fn new(
        mut config: AppConfig,
        start_minimized: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Sync autostart state with OS startup registration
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
                    .timer(Duration::from_millis(250))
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

        Self {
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
        }
    }

    fn strings(&self) -> Strings {
        Strings::new(self.config.language)
    }

    fn set_notice(&mut self, msg: impl Into<String>) {
        self.status_notice = Some((msg.into(), Instant::now()));
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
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

        if let Some((_, created_at)) = &self.status_notice {
            if created_at.elapsed() >= NOTICE_TTL {
                self.status_notice = None;
                should_notify = true;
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

        #[cfg(windows)]
        let is_visible = platform::is_main_window_visible();
        #[cfg(not(windows))]
        let is_visible = self.window_visible;

        if is_visible {
            let uptime_secs = self.snapshot.started_at.map(|s| s.elapsed().as_secs());
            if uptime_secs != self.last_uptime_secs {
                self.last_uptime_secs = uptime_secs;
                should_notify = true;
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
            EngineStatus::Running | EngineStatus::WaitingForDevice => {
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

    fn select_device(&mut self, target: Option<String>, cx: &mut Context<Self>) {
        self.config.target_device = target.clone();
        self.engine.send(AudioCommand::SetTargetDevice(target));
        self.persist_config();
        cx.notify();
    }

    fn select_mode(&mut self, mode: SignalMode, cx: &mut Context<Self>) {
        self.config.signal_mode = mode;
        self.engine.send(AudioCommand::SetMode(mode));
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

    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close_to_tray = self.config.close_to_tray;
        let lang_label = self.config.language.switch_label();
        let is_macos = cfg!(target_os = "macos");

        let mut right_controls = div().flex().items_center().gap(px(6.0)).child(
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
                    // Subtle Google 4-color brand dots
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(Theme::blue()))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(Theme::red()))
                            .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(Theme::yellow()))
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

    /// Left column: unified status & power card + system switches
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

        // Vibrant Google-style level meter
        let gain_ratio = ((self.config.gain_db - (-70.0)) / 40.0).clamp(0.0, 1.0);
        let lit_bars = match self.snapshot.status {
            EngineStatus::Running => ((gain_ratio * 10.0).round() as usize + 2).min(12),
            EngineStatus::WaitingForDevice => 3,
            EngineStatus::Paused | EngineStatus::Error => 0,
        };

        let mut meter = div().flex().items_end().gap(px(3.0)).h(px(24.0));
        for (idx, h) in METER_HEIGHTS.into_iter().enumerate() {
            let active = idx < lit_bars;
            let bar_color = if !active {
                Theme::bg_hover()
            } else if self.snapshot.status == EngineStatus::WaitingForDevice {
                Theme::yellow()
            } else if idx >= 9 {
                Theme::yellow()
            } else if idx >= 6 {
                Theme::blue()
            } else {
                Theme::green_bright()
            };
            meter = meter.child(div().w(px(5.0)).h(px(h)).rounded_full().bg(bar_color));
        }

        let status_card = div()
            .flex_1()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(14.0))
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
                            .py(px(5.0))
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
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_family(Theme::mono_font())
                            .text_size(px(30.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(uptime)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(subtitle)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(meter)
                    .child(
                        div()
                            .font_family(Theme::mono_font())
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if self.snapshot.status == EngineStatus::Running {
                                Theme::green_text()
                            } else {
                                Theme::text_muted()
                            })
                            .child(format!("{:.0} dBFS", self.config.gain_db)),
                    ),
            );

        let system_card = div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(12.0))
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
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .child(s.autostart_title()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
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
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(Theme::text_primary())
                                    .child(s.close_to_tray_title()),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(Theme::text_muted())
                                    .child(s.close_to_tray_desc()),
                            ),
                    )
                    .child(self.render_switch(self.config.close_to_tray)),
            );

        div()
            .w(px(248.0))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(status_card)
            .child(system_card)
    }

    /// Right column: scrollable device lock list + signal & gain card
    fn render_right_deck(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(self.render_device_card(cx))
            .child(self.render_signal_card(cx))
    }

    fn render_device_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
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

        // Option 0: Follow system default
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

        // All enumerated WASAPI devices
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
                            .hover(|st| st.bg(Theme::blue()).text_color(Theme::on_solid()))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine.send(AudioCommand::RefreshDevices);
                                this.engine.send(AudioCommand::Reconnect);
                                cx.notify();
                            }))
                            .child(s.refresh_devices()),
                    ),
            )
            .child(list)
    }

    fn render_signal_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.strings();
        let modes = [
            SignalMode::SubBassSine,
            SignalMode::EnhancedNoise,
            SignalMode::IntermittentPulse,
        ];

        let mut seg = div()
            .flex()
            .gap(px(4.0))
            .p(px(4.0))
            .rounded_full()
            .bg(Theme::bg_tonal());

        for (i, mode) in modes.into_iter().enumerate() {
            let active = self.config.signal_mode == mode;
            seg = seg.child(
                div()
                    .id(("mode-seg", i))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.0))
                    .py(px(5.5))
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
                    .text_size(px(11.5))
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
                        this.select_mode(mode, cx);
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
                    .child(s.mode_label(mode)),
            );
        }

        let mut gain_bar = div().flex().items_center().gap(px(5.0));
        for (idx, preset_db) in GAIN_PRESETS.into_iter().enumerate() {
            let filled = self.config.gain_db >= preset_db - 0.1;
            let exact = (self.config.gain_db - preset_db).abs() < 4.0;
            gain_bar = gain_bar.child(
                div()
                    .id(("gain-step", idx))
                    .flex_1()
                    .h(px(18.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_gain_db(preset_db, cx);
                    }))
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

        div()
            .flex()
            .flex_col()
            .gap(px(7.0))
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
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child(s.signal_section_title()),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(Theme::blue_soft())
                            .font_family(Theme::mono_font())
                            .text_size(px(11.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::blue_text())
                            .child(format!("{:.0} dBFS", self.config.gain_db)),
                    ),
            )
            .child(seg)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(s.mode_desc(self.config.signal_mode)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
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
                    ),
            )
    }

    fn render_switch(&self, on: bool) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .w(px(36.0))
            .h(px(20.0))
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
                    .w(px(12.0))
                    .h(px(12.0))
                    .rounded_full()
                    .bg(if on {
                        Theme::on_solid()
                    } else {
                        Theme::text_secondary()
                    }),
            )
    }

    fn render_footer(&self) -> impl IntoElement {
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
                    .font_family(Theme::mono_font())
                    .text_size(px(10.5))
                    .text_color(Theme::text_muted())
                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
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
                    .flex()
                    .flex_row()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .child(self.render_left_console(cx))
                    .child(self.render_right_deck(cx)),
            )
            .child(self.render_footer())
    }
}

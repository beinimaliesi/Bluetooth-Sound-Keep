pub mod theme;

use crate::audio::{AudioCommand, AudioEngineHandle, EngineSnapshot, EngineStatus};
use crate::config::{AppConfig, SignalMode};
use crate::platform;
use crate::platform::autostart;
use crate::platform::tray::{TrayAction, TrayController};
use crate::ui::theme::Theme;
use gpui::prelude::*;
use gpui::{
    div, px, Context, FontWeight, IntoElement, SharedString, Window, WindowControlArea,
};
use std::time::{Duration, Instant};

const GAIN_PRESETS: [f32; 6] = [-70.0, -62.0, -54.0, -46.0, -38.0, -30.0];
const NOTICE_TTL: Duration = Duration::from_secs(4);

pub struct AppView {
    config: AppConfig,
    engine: AudioEngineHandle,
    snapshot: EngineSnapshot,
    tray: Option<TrayController>,
    start_minimized_pending: bool,
    window_icon_applied: bool,
    status_notice: Option<(String, Instant)>,
    last_uptime_secs: Option<u64>,
}

impl AppView {
    pub fn new(
        mut config: AppConfig,
        start_minimized: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        // Sync autostart state with actual Windows registry
        config.autostart = autostart::is_autostart_enabled();

        let engine = AudioEngineHandle::spawn(&config);
        let snapshot = engine.snapshot();
        let tray = TrayController::new().ok();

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
            status_notice: None,
            last_uptime_secs: None,
        }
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
            );
            pending_actions = tray.poll_actions();
        }

        for action in pending_actions {
            should_notify = true;
            match action {
                TrayAction::ToggleWindow => {
                    #[cfg(windows)]
                    platform::toggle_main_window();
                }
                TrayAction::ShowWindow => {
                    #[cfg(windows)]
                    platform::show_main_window();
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
        let is_visible = true;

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
                self.set_notice(if target {
                    "已开启开机静默自启"
                } else {
                    "已关闭开机自启"
                });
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

    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let close_to_tray = self.config.close_to_tray;

        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(44.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(Theme::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .w(px(10.0))
                            .h(px(10.0))
                            .rounded_full()
                            .bg(Theme::emerald()),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Theme::text_primary())
                            .child("Bluetooth-Sound-Keep"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("btn-minimize-tray")
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(28.0))
                            .h(px(28.0))
                            .rounded(px(6.0))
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
                            .h(px(28.0))
                            .rounded(px(6.0))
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
                    ),
            )
    }

    fn render_hero_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (dot_color, badge_bg, status_text, btn_label, is_paused) = match self.snapshot.status {
            EngineStatus::Running => (
                Theme::emerald(),
                Theme::emerald_soft(),
                "保活运行中",
                "暂停",
                false,
            ),
            EngineStatus::WaitingForDevice => (
                Theme::amber(),
                Theme::amber_soft(),
                "等待音响连接",
                "暂停",
                false,
            ),
            EngineStatus::Paused => (
                Theme::zinc(),
                Theme::zinc_soft(),
                "已暂停保活",
                "启动",
                true,
            ),
            EngineStatus::Error => (
                Theme::red(),
                Theme::red_soft(),
                "音频通道异常",
                "重试",
                true,
            ),
        };

        let active_name = self
            .snapshot
            .active_device_name
            .clone()
            .unwrap_or_else(|| "系统默认音频输出".to_string());
        let uptime = self.format_uptime();
        let signal_summary = format!(
            "{} · {:.0} dBFS",
            self.config.signal_mode.label(),
            self.config.gain_db
        );

        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(16.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(if self.snapshot.status == EngineStatus::Running {
                Theme::emerald_border()
            } else {
                Theme::border()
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
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .w(px(36.0))
                                    .h(px(36.0))
                                    .rounded_full()
                                    .bg(badge_bg)
                                    .child(
                                        div()
                                            .w(px(12.0))
                                            .h(px(12.0))
                                            .rounded_full()
                                            .bg(dot_color),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(16.0))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(Theme::text_primary())
                                            .child(status_text),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(Theme::text_secondary())
                                            .child(format!("连续保活 {uptime}")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("btn-hero-toggle")
                            .px(px(16.0))
                            .py(px(8.0))
                            .rounded(px(10.0))
                            .bg(if is_paused {
                                Theme::emerald()
                            } else {
                                Theme::bg_elevated()
                            })
                            .border_1()
                            .border_color(if is_paused {
                                Theme::emerald()
                            } else {
                                Theme::border_strong()
                            })
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if is_paused {
                                Theme::bg_canvas()
                            } else {
                                Theme::text_primary()
                            })
                            .hover(|s| {
                                if is_paused {
                                    s.opacity(0.9)
                                } else {
                                    s.bg(Theme::bg_hover())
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
                    .items_center()
                    .justify_between()
                    .pt(px(10.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .overflow_hidden()
                            .child(SharedString::from(active_name)),
                    )
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(Theme::bg_elevated())
                            .text_size(px(11.0))
                            .text_color(Theme::accent())
                            .child(SharedString::from(signal_summary)),
                    ),
            )
    }

    fn render_device_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let follow_default_selected = self.config.target_device.is_none();

        let mut list = div()
            .id("device-list-scroll")
            .flex()
            .flex_col()
            .gap(px(6.0))
            .max_h(px(176.0))
            .overflow_y_scroll();

        // Option 0: Follow system default
        list = list.child(
            div()
                .id("dev-follow-default")
                .flex()
                .items_center()
                .justify_between()
                .px(px(12.0))
                .py(px(9.0))
                .rounded(px(9.0))
                .bg(if follow_default_selected {
                    Theme::accent_soft()
                } else {
                    Theme::bg_elevated()
                })
                .border_1()
                .border_color(if follow_default_selected {
                    Theme::accent()
                } else {
                    Theme::border()
                })
                .hover(|s| s.bg(Theme::bg_hover()))
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.select_device(None, cx);
                }))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(if follow_default_selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(Theme::text_primary())
                        .child("跟随系统默认输出设备"),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(if follow_default_selected {
                            Theme::accent()
                        } else {
                            Theme::text_muted()
                        })
                        .child(if follow_default_selected { "已选中" } else { "自动" }),
                ),
        );

        // Specific WASAPI devices (scrollable so all output endpoints are accessible)
        for (idx, dev) in self.snapshot.devices.iter().enumerate() {
            let selected = self.config.target_device.as_deref() == Some(dev.name.as_str());
            let dev_name_for_click = dev.name.clone();
            let badge = if dev.is_likely_bluetooth {
                "蓝牙"
            } else if dev.is_default {
                "默认"
            } else {
                "音频"
            };

            list = list.child(
                div()
                    .id(("dev-item", idx))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(9.0))
                    .rounded(px(9.0))
                    .bg(if selected {
                        Theme::emerald_soft()
                    } else {
                        Theme::bg_elevated()
                    })
                    .border_1()
                    .border_color(if selected {
                        Theme::emerald_border()
                    } else {
                        Theme::border()
                    })
                    .hover(|s| s.bg(Theme::bg_hover()))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_device(Some(dev_name_for_click.clone()), cx);
                    }))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .text_size(px(12.5))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(dev.name.clone())),
                    )
                    .child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(if selected {
                                Theme::emerald()
                            } else {
                                Theme::bg_card()
                            })
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if selected {
                                Theme::bg_canvas()
                            } else {
                                Theme::text_secondary()
                            })
                            .child(if selected { "已锁定" } else { badge }),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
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
                            .text_color(Theme::text_secondary())
                            .child("输出设备锁定"),
                    )
                    .child(
                        div()
                            .id("btn-refresh-devices")
                            .px(px(9.0))
                            .py(px(3.0))
                            .rounded(px(6.0))
                            .bg(Theme::bg_elevated())
                            .text_size(px(11.0))
                            .text_color(Theme::text_secondary())
                            .hover(|s| s.bg(Theme::bg_hover()).text_color(Theme::text_primary()))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.engine.send(AudioCommand::RefreshDevices);
                                this.engine.send(AudioCommand::Reconnect);
                                cx.notify();
                            }))
                            .child("刷新设备"),
                    ),
            )
            .child(list)
    }

    fn render_signal_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = [
            SignalMode::SubBassSine,
            SignalMode::EnhancedNoise,
            SignalMode::IntermittentPulse,
        ];

        let mut seg = div()
            .flex()
            .gap(px(4.0))
            .p(px(4.0))
            .rounded(px(10.0))
            .bg(Theme::bg_canvas())
            .border_1()
            .border_color(Theme::border());

        for (i, mode) in modes.into_iter().enumerate() {
            let active = self.config.signal_mode == mode;
            seg = seg.child(
                div()
                    .id(("mode-seg", i))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py(px(7.0))
                    .rounded(px(7.0))
                    .bg(if active {
                        Theme::bg_elevated()
                    } else {
                        Theme::bg_canvas()
                    })
                    .border_1()
                    .border_color(if active {
                        Theme::border_strong()
                    } else {
                        Theme::bg_canvas()
                    })
                    .text_size(px(12.0))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        Theme::text_primary()
                    } else {
                        Theme::text_secondary()
                    })
                    .hover(|s| s.text_color(Theme::text_primary()))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_mode(mode, cx);
                    }))
                    .child(mode.label()),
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
                    .h(px(22.0))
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
                                Theme::emerald()
                            } else {
                                Theme::bg_elevated()
                            }),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(14.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_secondary())
                    .child("保活信号策略"),
            )
            .child(seg)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(Theme::text_muted())
                    .child(self.config.signal_mode.description()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .pt(px(6.0))
                    .border_t_1()
                    .border_color(Theme::border())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_secondary())
                                    .child("信号增益 (人耳不可闻区间)"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(Theme::emerald())
                                    .child(format!("{:.0} dBFS", self.config.gain_db)),
                            ),
                    )
                    .child(gain_bar),
            )
    }

    fn render_switch(&self, on: bool) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .w(px(38.0))
            .h(px(22.0))
            .px(px(3.0))
            .rounded_full()
            .bg(if on {
                Theme::emerald()
            } else {
                Theme::bg_elevated()
            })
            .border_1()
            .border_color(if on {
                Theme::emerald()
            } else {
                Theme::border_strong()
            })
            .justify_end()
            .when(!on, |d| d.justify_start())
            .child(
                div()
                    .w(px(14.0))
                    .h(px(14.0))
                    .rounded_full()
                    .bg(Theme::text_primary()),
            )
    }

    fn render_system_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
            .rounded(px(14.0))
            .bg(Theme::bg_card())
            .border_1()
            .border_color(Theme::border())
            .child(
                div()
                    .id("row-autostart")
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_autostart(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(Theme::text_primary())
                                    .child("开机静默自启"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_muted())
                                    .child("登录 Windows 后自动在托盘运行"),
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
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_close_to_tray(cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(Theme::text_primary())
                                    .child("关闭窗口最小化到托盘"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_muted())
                                    .child("点击 × 保持后台保活，托盘右键可退出"),
                            ),
                    )
                    .child(self.render_switch(self.config.close_to_tray)),
            )
    }

    fn render_footer(&self) -> impl IntoElement {
        let footer_msg = self
            .status_notice
            .as_ref()
            .map(|(msg, _)| msg.clone())
            .unwrap_or_else(|| self.snapshot.last_event.clone());

        div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(16.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(Theme::border())
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .overflow_hidden()
                    .child(SharedString::from(footer_msg)),
            )
            .child(
                div()
                    .text_size(px(11.0))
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
            .font_family("Microsoft YaHei UI")
            .child(self.render_titlebar(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(14.0))
                    .overflow_hidden()
                    .child(self.render_hero_card(cx))
                    .child(self.render_device_card(cx))
                    .child(self.render_signal_card(cx))
                    .child(self.render_system_card(cx)),
            )
            .child(self.render_footer())
    }
}

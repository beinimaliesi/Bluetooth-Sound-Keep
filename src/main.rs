#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod i18n;
mod platform;
mod ui;

use crate::config::AppConfig;
use crate::ui::AppView;
use gpui::{px, size, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions};

fn main() {
    #[cfg(windows)]
    let _single_instance = match platform::SingleInstanceGuard::acquire() {
        Some(guard) => guard,
        None => return,
    };

    let config = AppConfig::load();
    let start_minimized =
        config.start_minimized || std::env::args().any(|arg| arg == "--minimized");

    gpui_platform::application().run(move |cx| {
        let bounds = Bounds::centered(None, size(px(640.0), px(390.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Bluetooth-Sound-Keep".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            is_resizable: false,
            is_minimizable: true,
            ..Default::default()
        };

        let cfg = config.clone();
        cx.open_window(options, move |_, cx| {
            cx.new(|cx| AppView::new(cfg, start_minimized, cx))
        })
        .detach();
    });
}

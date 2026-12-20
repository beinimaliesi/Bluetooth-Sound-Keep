#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod i18n;
mod platform;
mod ui;
mod updater;

use crate::config::AppConfig;
use crate::ui::AppView;
use gpui::{px, size, AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions};

fn main() {
    let _single_instance = match platform::SingleInstanceGuard::acquire() {
        Some(guard) => guard,
        None => return,
    };

    let config = AppConfig::load();
    let start_minimized =
        config.start_minimized || std::env::args().any(|arg| arg == "--minimized");

    gpui_platform::application().run(move |cx| {
        let bounds = Bounds::centered(None, size(px(700.0), px(500.0)), cx);
        #[cfg(target_os = "macos")]
        let traffic_light_position = Some(gpui::point(px(14.0), px(14.0)));
        #[cfg(not(target_os = "macos"))]
        let traffic_light_position = None;

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Bluetooth-Sound-Keep".into()),
                appears_transparent: true,
                traffic_light_position,
            }),
            is_resizable: false,
            is_minimizable: true,
            ..Default::default()
        };

        let cfg = config.clone();
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| AppView::new(cfg, start_minimized, window, cx))
        })
        .detach();
    });
}

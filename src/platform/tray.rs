use crate::audio::EngineStatus;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayAction {
    ToggleWindow,
    ShowWindow,
    TogglePause,
    Exit,
}

pub struct TrayController {
    tray_icon: TrayIcon,
    show_item_id: String,
    toggle_item: MenuItem,
    exit_item_id: String,
    last_status: Option<EngineStatus>,
    last_device_name: Option<String>,
}

impl TrayController {
    pub fn new() -> Result<Self, String> {
        let menu = Menu::new();
        let show_item = MenuItem::new("打开主面板", true, None);
        let toggle_item = MenuItem::new("暂停保活", true, None);
        let exit_item = MenuItem::new("退出", true, None);

        let show_item_id = show_item.id().0.clone();
        let exit_item_id = exit_item.id().0.clone();

        menu.append(&show_item).map_err(|e| e.to_string())?;
        menu.append(&toggle_item).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&exit_item).map_err(|e| e.to_string())?;

        let icon = build_tray_icon(EngineStatus::Running)?;
        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Bluetooth-Sound-Keep — 运行中")
            .with_icon(icon)
            .build()
            .map_err(|e| format!("创建托盘图标失败: {e}"))?;

        Ok(Self {
            tray_icon,
            show_item_id,
            toggle_item,
            exit_item_id,
            last_status: Some(EngineStatus::Running),
            last_device_name: None,
        })
    }

    pub fn update_status(&mut self, status: EngineStatus, device_name: Option<&str>) {
        let status_changed = self.last_status != Some(status);
        let device_changed = self.last_device_name.as_deref() != device_name;
        if !status_changed && !device_changed {
            return;
        }
        self.last_status = Some(status);
        self.last_device_name = device_name.map(|s| s.to_string());

        if status_changed {
            if let Ok(icon) = build_tray_icon(status) {
                let _ = self.tray_icon.set_icon(Some(icon));
            }
            let toggle_text = match status {
                EngineStatus::Paused => "恢复保活",
                _ => "暂停保活",
            };
            self.toggle_item.set_text(toggle_text);
        }

        let dev = device_name.unwrap_or("默认输出");
        let tooltip = match status {
            EngineStatus::Running => format!("Bluetooth-Sound-Keep — 保活中 ({dev})"),
            EngineStatus::WaitingForDevice => format!("Bluetooth-Sound-Keep — 等待重连 ({dev})"),
            EngineStatus::Paused => "Bluetooth-Sound-Keep — 已暂停".to_string(),
            EngineStatus::Error => "Bluetooth-Sound-Keep — 音频异常".to_string(),
        };
        let _ = self.tray_icon.set_tooltip(Some(tooltip));
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                actions.push(TrayAction::ToggleWindow);
            }
        }

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id.0 == self.show_item_id {
                actions.push(TrayAction::ShowWindow);
            } else if ev.id == *self.toggle_item.id() {
                actions.push(TrayAction::TogglePause);
            } else if ev.id.0 == self.exit_item_id {
                actions.push(TrayAction::Exit);
            }
        }

        actions
    }
}

const BASE_TRAY_RGBA: &[u8] = include_bytes!("../../assets/tray_32.rgba");

fn build_tray_icon(status: EngineStatus) -> Result<Icon, String> {
    const SIZE: usize = 32;
    let mut rgba = BASE_TRAY_RGBA.to_vec();

    // Slightly dim/desaturate when paused so state is clear at a glance
    if status == EngineStatus::Paused {
        for chunk in rgba.chunks_exact_mut(4) {
            let luma = (0.299 * chunk[0] as f32 + 0.587 * chunk[1] as f32 + 0.114 * chunk[2] as f32)
                * 0.72;
            chunk[0] = luma as u8;
            chunk[1] = luma as u8;
            chunk[2] = luma as u8;
        }
    }

    // Crisp status badge dot in bottom-right corner
    let (dr, dg, db) = match status {
        EngineStatus::Running => (16u8, 215u8, 148u8),          // Emerald
        EngineStatus::WaitingForDevice => (245u8, 158u8, 11u8), // Amber
        EngineStatus::Paused => (148u8, 163u8, 184u8),          // Slate
        EngineStatus::Error => (239u8, 68u8, 68u8),             // Red
    };

    let cx = 25.5_f32;
    let cy = 25.5_f32;
    for y in 18..SIZE {
        for x in 18..SIZE {
            let dist = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let idx = (y * SIZE + x) * 4;
            if dist <= 4.3 {
                rgba[idx] = dr;
                rgba[idx + 1] = dg;
                rgba[idx + 2] = db;
                rgba[idx + 3] = 255;
            } else if dist <= 5.8 {
                // Dark halo ring separating badge from icon
                rgba[idx] = 13;
                rgba[idx + 1] = 16;
                rgba[idx + 2] = 22;
                rgba[idx + 3] = 255;
            }
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).map_err(|e| e.to_string())
}

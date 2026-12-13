use super::{Event, Sender};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub struct Tray {
    icon: TrayIcon,
    record: MenuItem,
    _manager: Option<GlobalHotKeyManager>,
    shortcut: String,
}

fn icon() -> Icon {
    let mut pixels = Vec::new();
    for y in 0..36 {
        for x in 0..36 {
            let r = (x * 2 - 35_i32).pow(2) + (y * 2 - 35_i32).pow(2);
            let solid = (24 * 24..=33 * 33).contains(&r) || r < 12 * 12;
            pixels.extend([0, 0, 0, if solid { 255 } else { 0 }]);
        }
    }
    Icon::from_rgba(pixels, 36, 36).unwrap()
}

impl Tray {
    pub fn new(tx: Sender) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let manager = GlobalHotKeyManager::new().ok();
        let mut bindings = Vec::new();
        let mut register = |action: &'static str, key: &str| {
            let spec = std::env::var(format!("SENSEI_HOTKEY_{}", action.to_uppercase()))
                .unwrap_or_else(|_| format!("CmdOrCtrl+Alt+{key}"));
            if let Ok(hotkey) = spec.parse::<HotKey>()
                && let Some(m) = &manager
                && m.register(hotkey).is_ok()
            {
                bindings.push((hotkey.id(), action));
                spec.replace(
                    "CmdOrCtrl",
                    if cfg!(target_os = "macos") {
                        "Cmd"
                    } else {
                        "Ctrl"
                    },
                )
            } else {
                "shortcut unavailable".into()
            }
        };
        let menu = Menu::new();
        for (action, name, key) in [("note", "Quick Note", "N"), ("memory", "Add Memory", "M")] {
            menu.append(&MenuItem::with_id(
                action,
                format!("{name}     {}", register(action, key)),
                true,
                None,
            ))?;
        }
        let record = MenuItem::with_id("record", "Checking recording…", false, None);
        let mut shortcut = String::new();
        if cfg!(target_os = "macos") {
            shortcut = register("record", "R");
            menu.append(&record)?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id(
            "quit",
            "Quit Sensei Companion",
            true,
            None,
        ))?;
        let icon = TrayIconBuilder::new()
            .with_icon_templated(icon())
            .with_tooltip("Sensei")
            .with_menu(Box::new(menu))
            .build()?;
        let keys = tx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed
                && let Some((_, action)) = bindings.iter().find(|(id, _)| *id == event.id)
            {
                keys.send(Event::Action(action.to_string()));
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            tx.send(Event::Action(event.id.0))
        })));
        Ok(Self {
            icon,
            record,
            _manager: manager,
            shortcut,
        })
    }

    pub fn status(&self, label: &str, timer: &str, enabled: bool) {
        self.record
            .set_text(format!("{label}     {}", self.shortcut));
        self.record.set_enabled(enabled);
        self.icon.set_title(Some(timer));
    }
}

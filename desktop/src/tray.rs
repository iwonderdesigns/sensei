use super::{Event, Sender};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub struct Tray {
    icon: TrayIcon,
    record: MenuItem,
    system: MenuItem,
    menu: Menu,
    diagnostic: Option<MenuItem>,
    server: MenuItem,
    _manager: Option<GlobalHotKeyManager>,
    shortcut: String,
}

fn icon() -> Icon {
    #[cfg(target_os = "macos")]
    let bytes = include_bytes!("../icons/template.png");
    #[cfg(not(target_os = "macos"))]
    let bytes = include_bytes!("../icons/window.png");
    let image = eframe::icon_data::from_png_bytes(bytes).expect("valid Sensei tray icon");
    Icon::from_rgba(image.rgba, image.width, image.height).expect("valid icon dimensions")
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
        menu.append(&MenuItem::with_id(
            "library",
            "Browse Recordings…",
            true,
            None,
        ))?;
        menu.append(&PredefinedMenuItem::separator())?;
        let record = MenuItem::with_id("record", "Checking recording…", false, None);
        let system = MenuItem::with_id("system", "Record System Audio Only", false, None);
        let shortcut = register("record", "R");
        menu.append(&record)?;
        menu.append(&system)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id(
            "quit",
            "Quit Sensei Companion",
            true,
            None,
        ))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::new(
            format!("Sensei Companion {}", super::VERSION),
            false,
            None,
        ))?;
        let server = MenuItem::new("Server version checking…", false, None);
        menu.append(&server)?;
        #[cfg(target_os = "macos")]
        let builder = TrayIconBuilder::new().with_icon_templated(icon());
        #[cfg(not(target_os = "macos"))]
        let builder = TrayIconBuilder::new().with_icon(icon());
        #[cfg(target_os = "linux")]
        let builder = builder
            .with_id("com.iwonderdesigns.sensei")
            .with_title("Sensei");
        let icon = builder
            .with_tooltip("Sensei")
            .with_menu(Box::new(menu.clone()))
            .build()?;
        let keys = tx.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.state == HotKeyState::Pressed
                && let Some((_, action)) = bindings.iter().find(|(id, _)| *id == event.id)
            {
                keys.send(Event::Action(action.to_string()));
            }
        }));
        // Refresh the server version as the pointer reaches the tray, before the menu opens.
        let hover = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if matches!(
                event,
                TrayIconEvent::Enter { .. } | TrayIconEvent::Click { .. }
            ) {
                hover.send(Event::Action("server-version".into()));
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            tx.send(Event::Action(event.id.0))
        })));
        Ok(Self {
            icon,
            record,
            system,
            menu,
            diagnostic: None,
            server,
            _manager: manager,
            shortcut,
        })
    }

    pub fn server_version(&self, text: &str) {
        self.server.set_text(text);
    }

    pub fn status(
        &mut self,
        label: &str,
        timer: &str,
        enabled: bool,
        idle: bool,
        error: Option<&str>,
    ) {
        self.system.set_enabled(idle);
        if let Some(item) = self.diagnostic.take() {
            let _ = self.menu.remove(&item);
        }
        if let Some(reason) = error {
            let item = MenuItem::new(reason, false, None);
            if self.menu.insert(&item, 4).is_ok() {
                self.diagnostic = Some(item);
            }
        }
        self.record
            .set_text(format!("{label}     {}", self.shortcut));
        self.record.set_enabled(enabled);
        let title = if cfg!(target_os = "linux") && timer.is_empty() {
            "Sensei"
        } else {
            timer
        };
        self.icon.set_title(Some(title));
    }
}

use super::{Event, Sender};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub struct Tray {
    icon: TrayIcon,
    /// Shows or hides the window; its label says which.
    window: MenuItem,
    record: MenuItem,
    menu: Menu,
    diagnostic: Option<MenuItem>,
    version: MenuItem,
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

fn window_label(shown: bool) -> &'static str {
    if shown {
        "Hide Companion"
    } else {
        "Show Companion"
    }
}

/// The menu's last line: "Sensei Companion v1.2.3 (Server v1.2.3)".
fn about(server: &str) -> String {
    let version = super::VERSION;
    let v = if version.starts_with('v') { "" } else { "v" };
    format!("Sensei Companion {v}{version} ({server})")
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
        let window = MenuItem::with_id("toggle", window_label(false), true, None);
        menu.append(&window)?;
        let record = MenuItem::with_id("record", "Checking recording…", false, None);
        let shortcut = register("record", "R");
        menu.append(&record)?;
        for (action, name, key) in [("memory", "Add Memory", "M"), ("note", "Add Note", "N")] {
            menu.append(&MenuItem::with_id(
                action,
                format!("{name}     {}", register(action, key)),
                true,
                None,
            ))?;
        }
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id(
            "quit",
            "Quit Sensei Companion",
            true,
            None,
        ))?;
        menu.append(&PredefinedMenuItem::separator())?;
        let version = MenuItem::new(about("checking…"), false, None);
        menu.append(&version)?;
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
        // Refresh the server version as the pointer reaches the tray, before the
        // menu opens. A click also brings an open window to the front.
        let hover = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
            TrayIconEvent::Enter { .. } => hover.send(Event::Action("server-version".into())),
            TrayIconEvent::Click { .. } => {
                hover.send(Event::Action("server-version".into()));
                hover.send(Event::Action("raise".into()));
            }
            _ => {}
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            tx.send(Event::Action(event.id.0))
        })));
        Ok(Self {
            icon,
            window,
            record,
            menu,
            diagnostic: None,
            version,
            _manager: manager,
            shortcut,
        })
    }

    /// Name the menu's window item for what it will do: hide a shown window,
    /// or show a hidden one.
    pub fn window_shown(&self, shown: bool) {
        self.window.set_text(window_label(shown));
    }

    /// Show the server's state beside the companion's version.
    pub fn server_version(&self, server: &str) {
        self.version.set_text(about(server));
    }

    pub fn status(&mut self, label: &str, timer: &str, enabled: bool, error: Option<&str>) {
        if let Some(item) = self.diagnostic.take() {
            let _ = self.menu.remove(&item);
        }
        if let Some(reason) = error {
            let item = MenuItem::new(reason, false, None);
            if self.menu.insert(&item, 2).is_ok() {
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

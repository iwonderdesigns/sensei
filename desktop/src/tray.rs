use super::{Event, Sender};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use std::sync::Arc;
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, accelerator::Accelerator},
};

pub(super) fn optional(tx: Sender) -> Option<Tray> {
    if std::env::var_os("SENSEI_COMPANION_TRAY").is_some_and(|v| v == "0") {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        let host = std::process::Command::new("busctl")
            .args([
                "--user",
                "--timeout=1s",
                "get-property",
                "org.kde.StatusNotifierWatcher",
                "/StatusNotifierWatcher",
                "org.kde.StatusNotifierWatcher",
                "IsStatusNotifierHostRegistered",
            ])
            .output()
            .is_ok_and(|p| p.status.success() && p.stdout.trim_ascii() == b"b true");
        if !host {
            return None;
        }
    }
    Tray::new(tx).ok()
}

pub struct Tray {
    icon: TrayIcon,
    /// Shows or hides the window; its label says which.
    window: MenuItem,
    /// Brings the shown window in front of other apps.
    raise: MenuItem,
    record: MenuItem,
    menu: Menu,
    diagnostic: Option<MenuItem>,
    version: MenuItem,
    _manager: Option<GlobalHotKeyManager>,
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
        // Register the global shortcut, and return it as the menu item's
        // accelerator, which the menu shows right-aligned in the platform's own
        // style (⌥⌘R on macOS). A shortcut that failed to register shows none.
        let mut register = |action: &'static str, key: &str| -> Option<Accelerator> {
            let spec = std::env::var(format!("SENSEI_HOTKEY_{}", action.to_uppercase()))
                .unwrap_or_else(|_| format!("CmdOrCtrl+Alt+{key}"));
            let hotkey = spec.parse::<HotKey>().ok()?;
            manager.as_ref()?.register(hotkey).ok()?;
            bindings.push((hotkey.id(), action));
            spec.parse().ok()
        };
        let menu = Menu::new();
        let window = MenuItem::with_id("toggle", window_label(false), true, None);
        menu.append(&window)?;
        let raise = MenuItem::with_id("raise", "Bring to Front", false, None);
        menu.append(&raise)?;
        let record = MenuItem::with_id(
            "record",
            "Checking recording…",
            false,
            register("record", "R"),
        );
        menu.append(&record)?;
        for (action, name, key) in [("memory", "Add Memory", "M"), ("note", "Add Note", "N")] {
            menu.append(&MenuItem::with_id(
                action,
                name,
                true,
                register(action, key),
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
        // menu opens. A click only opens the menu; Bring to Front raises the window.
        let hover = tx.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
            TrayIconEvent::Enter { .. } | TrayIconEvent::Click { .. } => {
                hover.send(Event::Action("server-version".into()))
            }
            _ => {}
        }));
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            tx.send(Event::Action(event.id.0))
        })));
        Ok(Self {
            icon,
            window,
            raise,
            record,
            menu,
            diagnostic: None,
            version,
            _manager: manager,
        })
    }

    /// Name the menu's window item for what it will do: hide a shown window,
    /// or show a hidden one. Only a shown window can be brought to the front.
    pub fn window_shown(&self, shown: bool) {
        self.window.set_text(window_label(shown));
        self.raise.set_enabled(shown);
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
            // Below the record item, which it explains.
            if self.menu.insert(&item, 3).is_ok() {
                self.diagnostic = Some(item);
            }
        }
        self.record.set_text(label);
        self.record.set_enabled(enabled);
        let title = if cfg!(target_os = "linux") && timer.is_empty() {
            "Sensei"
        } else {
            timer
        };
        self.icon.set_title(Some(title));
    }
}

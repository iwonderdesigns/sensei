use super::{Mapping, Overlay};
use eframe::egui::{self, Event, Key, Modifiers as EguiModifiers};
use smithay_client_toolkit::{
    delegate_keyboard, delegate_pointer, delegate_seat,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{PointerEvent, PointerEventKind, PointerHandler, ThemeSpec},
    },
};
use std::time::Instant;
use wayland_client::{
    Connection, QueueHandle,
    protocol::{wl_keyboard, wl_pointer, wl_seat, wl_surface},
};

impl Overlay {
    fn key(&mut self, event: KeyEvent, pressed: bool, repeat: bool) {
        if !self.app.visible || !self.input.focused {
            return;
        }
        let modifiers = self.input.modifiers;
        if let Some(key) = key(event.keysym) {
            if pressed && modifiers.command && !modifiers.alt {
                let clipboard_event = match key {
                    Key::C => Some(Event::Copy),
                    Key::X => Some(Event::Cut),
                    Key::V => self
                        .clipboard
                        .as_mut()
                        .and_then(|c| c.get_text().ok())
                        .map(Event::Paste),
                    _ => None,
                };
                if let Some(event) = clipboard_event {
                    self.input.events.push(event);
                    self.repaint = Instant::now();
                    return;
                }
            }
            self.input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat,
                modifiers,
            });
        }
        if pressed
            && !modifiers.ctrl
            && !modifiers.mac_cmd
            && let Some(text) = event.utf8
            && !text.is_empty()
            && !text.chars().any(char::is_control)
        {
            self.input.events.push(Event::Text(text));
        }
        self.repaint = Instant::now();
    }
}

fn key(sym: Keysym) -> Option<Key> {
    Some(match sym {
        Keysym::Escape => Key::Escape,
        Keysym::Return | Keysym::KP_Enter => Key::Enter,
        Keysym::Tab | Keysym::ISO_Left_Tab => Key::Tab,
        Keysym::BackSpace => Key::Backspace,
        Keysym::Delete | Keysym::KP_Delete => Key::Delete,
        Keysym::Insert | Keysym::KP_Insert => Key::Insert,
        Keysym::Home | Keysym::KP_Home => Key::Home,
        Keysym::End | Keysym::KP_End => Key::End,
        Keysym::Page_Up | Keysym::KP_Page_Up => Key::PageUp,
        Keysym::Page_Down | Keysym::KP_Page_Down => Key::PageDown,
        Keysym::Left | Keysym::KP_Left => Key::ArrowLeft,
        Keysym::Right | Keysym::KP_Right => Key::ArrowRight,
        Keysym::Up | Keysym::KP_Up => Key::ArrowUp,
        Keysym::Down | Keysym::KP_Down => Key::ArrowDown,
        Keysym::space | Keysym::KP_Space => Key::Space,
        _ => {
            let ch = sym.key_char()?;
            Key::from_name(&ch.to_uppercase().to_string())?
        }
    })
}

pub(super) fn cursor(icon: egui::CursorIcon) -> cursor_icon::CursorIcon {
    use cursor_icon::CursorIcon as C;
    match icon {
        egui::CursorIcon::Text => C::Text,
        egui::CursorIcon::VerticalText => C::VerticalText,
        egui::CursorIcon::PointingHand => C::Pointer,
        egui::CursorIcon::Grab => C::Grab,
        egui::CursorIcon::Grabbing => C::Grabbing,
        egui::CursorIcon::Crosshair => C::Crosshair,
        egui::CursorIcon::NotAllowed => C::NotAllowed,
        egui::CursorIcon::Wait => C::Wait,
        egui::CursorIcon::Progress => C::Progress,
        egui::CursorIcon::ResizeHorizontal => C::EwResize,
        egui::CursorIcon::ResizeVertical => C::NsResize,
        egui::CursorIcon::ResizeNeSw => C::NeswResize,
        egui::CursorIcon::ResizeNwSe => C::NwseResize,
        _ => C::Default,
    }
}

impl SeatHandler for Overlay {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                self.keyboard = self
                    .seats
                    .get_keyboard_with_repeat(
                        qh,
                        &seat,
                        None,
                        self.handle.clone(),
                        Box::new(|state, _, event| state.key(event, true, true)),
                    )
                    .ok();
            }
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self
                    .seats
                    .get_pointer_with_theme(
                        qh,
                        &seat,
                        self.shm.wl_shm(),
                        self.compositor.create_surface(qh),
                        ThemeSpec::default(),
                    )
                    .ok();
            }
            _ => {}
        }
    }
    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => {
                if let Some(keyboard) = self.keyboard.take() {
                    keyboard.release();
                }
                self.input.focused = false;
                self.input.modifiers = EguiModifiers::NONE;
            }
            Capability::Pointer => {
                self.pointer.take();
            }
            _ => {}
        }
        self.repaint = Instant::now();
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl KeyboardHandler for Overlay {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        if self.is_surface(surface) {
            self.input.focused = true;
            self.input.events.push(Event::WindowFocused(true));
            self.repaint = Instant::now();
        }
    }
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if self.is_surface(surface) {
            self.input.focused = false;
            self.input.modifiers = EguiModifiers::NONE;
            self.input.events.push(Event::WindowFocused(false));
            self.repaint = Instant::now();
        }
    }
    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event, true, false);
    }
    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event, true, true);
    }
    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        self.key(event, false, false);
    }
    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.input.modifiers = EguiModifiers {
            alt: modifiers.alt,
            ctrl: modifiers.ctrl,
            shift: modifiers.shift,
            mac_cmd: false,
            command: modifiers.ctrl,
        };
        self.repaint = Instant::now();
    }
}

fn button(code: u32) -> Option<egui::PointerButton> {
    match code {
        0x110 => Some(egui::PointerButton::Primary),
        0x111 => Some(egui::PointerButton::Secondary),
        0x112 => Some(egui::PointerButton::Middle),
        0x113 => Some(egui::PointerButton::Extra1),
        0x114 => Some(egui::PointerButton::Extra2),
        _ => None,
    }
}

impl PointerHandler for Overlay {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        if !self.app.visible
            || !self
                .window
                .as_ref()
                .is_some_and(|w| w.mapping == Mapping::Ready)
        {
            return;
        }
        for event in events {
            if !self.is_surface(&event.surface) {
                continue;
            }
            let zoom = self.ctx.zoom_factor();
            let pos = egui::pos2(
                event.position.0 as f32 / zoom,
                event.position.1 as f32 / zoom,
            );
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    if let Some(pointer) = &self.pointer {
                        let _ = pointer.set_cursor(conn, cursor(self.cursor));
                    }
                    self.input.events.push(Event::PointerMoved(pos));
                }
                PointerEventKind::Motion { .. } => {
                    self.input.events.push(Event::PointerMoved(pos));
                }
                PointerEventKind::Leave { .. } => self.input.events.push(Event::PointerGone),
                PointerEventKind::Press { button: code, .. }
                | PointerEventKind::Release { button: code, .. } => {
                    if let Some(button) = button(code) {
                        self.input.events.push(Event::PointerButton {
                            pos,
                            button,
                            pressed: matches!(event.kind, PointerEventKind::Press { .. }),
                            modifiers: self.input.modifiers,
                        });
                    }
                }
                PointerEventKind::Axis {
                    horizontal,
                    vertical,
                    ..
                } => {
                    self.input.events.push(Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: -egui::vec2(horizontal.absolute as f32, vertical.absolute as f32)
                            / zoom,
                        modifiers: self.input.modifiers,
                    });
                }
            }
            self.repaint = Instant::now();
        }
    }
}

delegate_seat!(Overlay);
delegate_keyboard!(Overlay);
delegate_pointer!(Overlay);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_keys_cover_navigation_and_shortcuts() {
        assert_eq!(key(Keysym::Return), Some(Key::Enter));
        assert_eq!(key(Keysym::ISO_Left_Tab), Some(Key::Tab));
        assert_eq!(key(Keysym::Left), Some(Key::ArrowLeft));
        assert_eq!(key(Keysym::a), Some(Key::A));
        assert_eq!(key(Keysym::A), Some(Key::A));
        assert_eq!(key(Keysym::Control_L), None);
    }
    #[test]
    fn mouse_buttons_preserve_context_menus() {
        assert_eq!(button(0x110), Some(egui::PointerButton::Primary));
        assert_eq!(button(0x111), Some(egui::PointerButton::Secondary));
        assert_eq!(button(0x999), None);
    }
}

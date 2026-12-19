//! A Wayland layer surface, independent of winit's normal-window lifecycle.
mod input;

use super::{App, Event, SIZE, style};
use eframe::egui;
use egui_wgpu::{RenderState, RendererOptions, ScreenDescriptor};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState},
    delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
    output::{OutputHandler, OutputState},
    reexports::{calloop, calloop_wayland_source::WaylandSource},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{SeatState, pointer::ThemedPointer},
    shell::{
        WaylandSurface,
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
    },
    shm::{Shm, ShmHandler},
};
use std::{
    error::Error,
    ptr::NonNull,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use wayland_client::{
    Connection, Proxy, QueueHandle,
    globals::{BindError, registry_queue_init},
    protocol::{wl_keyboard, wl_output, wl_surface},
};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;
const NAMESPACE: &str = "sensei-companion";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mapping {
    Hidden,
    Configuring,
    Ready,
}

struct Window {
    // The GPU surface must be dropped before its Wayland surface.
    gpu: Gpu,
    layer: LayerSurface,
    mapping: Mapping,
    size: [u32; 2],
    scale: i32,
    frame_pending: bool,
}

struct Overlay {
    app: App,
    ctx: egui::Context,
    registry: RegistryState,
    seats: SeatState,
    outputs: OutputState,
    compositor: CompositorState,
    shell: LayerShell,
    shm: Shm,
    window: Option<Window>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<ThemedPointer>,
    clipboard: Option<arboard::Clipboard>,
    input: egui::RawInput,
    cursor: egui::CursorIcon,
    started: Instant,
    repaint: Instant,
    handle: calloop::LoopHandle<'static, Self>,
}

/// Return false only when this desktop cannot provide layer-shell.
pub(super) fn run() -> Result<bool> {
    if std::env::var_os("SENSEI_COMPANION_WINDOW").is_some_and(|v| v == "1") {
        return Ok(false);
    }
    let Ok(conn) = Connection::connect_to_env() else {
        return Ok(false);
    };
    let (globals, queue) = registry_queue_init::<Overlay>(&conn)?;
    let qh = queue.handle();
    let shell = match LayerShell::bind(&globals, &qh) {
        Ok(shell) => shell,
        Err(BindError::NotPresent | BindError::UnsupportedVersion) => return Ok(false),
    };
    let mut event_loop = calloop::EventLoop::<Overlay>::try_new()?;
    let handle = event_loop.handle();
    WaylandSource::new(conn.clone(), queue)
        .insert(handle.clone())
        .map_err(|e| e.error)?;
    let (wake, source) = calloop::channel::channel::<Instant>();
    handle
        .insert_source(source, |event, _, state| {
            if let calloop::channel::Event::Msg(when) = event {
                state.repaint = state.repaint.min(when);
            }
        })
        .map_err(|e| e.error)?;
    let ctx = egui::Context::default();
    ctx.set_request_repaint_callback(move |info| {
        if let Some(when) = Instant::now().checked_add(info.delay) {
            let _ = wake.send(when);
        }
    });
    style::install_fonts(&ctx);
    let mut app = App::new(ctx.clone())?;
    app.overlay = true;
    // egui only reports a repaint request once per pass, and a hidden overlay
    // runs no passes, so tray and CLI events must wake the loop themselves.
    let events = std::mem::replace(&mut app.rx, mpsc::channel().1);
    let (forward, source) = calloop::channel::channel::<Event>();
    thread::spawn(move || {
        while let Ok(event) = events.recv() {
            if forward.send(event).is_err() {
                break;
            }
        }
    });
    handle
        .insert_source(source, |event, _, state| {
            if let calloop::channel::Event::Msg(event) = event {
                state.app.handle(&state.ctx, event);
                state.repaint = Instant::now();
            }
        })
        .map_err(|e| e.error)?;
    let mut state = Overlay {
        app,
        ctx,
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &qh),
        outputs: OutputState::new(&globals, &qh),
        compositor: CompositorState::bind(&globals, &qh)?,
        shell,
        shm: Shm::bind(&globals, &qh)?,
        window: None,
        keyboard: None,
        pointer: None,
        clipboard: arboard::Clipboard::new().ok(),
        input: egui::RawInput::default(),
        cursor: egui::CursorIcon::Default,
        started: Instant::now(),
        repaint: Instant::now(),
        handle,
    };
    while !state.app.quitting {
        state.tick(&conn, &qh)?;
        if state.app.quitting {
            break;
        }
        let now = Instant::now();
        let drawable = state
            .window
            .as_ref()
            .is_some_and(|w| w.mapping == Mapping::Ready && !w.frame_pending);
        let repaint = drawable.then_some(state.repaint);
        let next = state.app.poll.into_iter().chain(repaint).min();
        event_loop.dispatch(next.map(|t| t.saturating_duration_since(now)), &mut state)?;
    }
    state.window.take();
    conn.flush()?;
    Ok(true)
}

impl Overlay {
    fn is_surface(&self, surface: &wl_surface::WlSurface) -> bool {
        self.window
            .as_ref()
            .is_some_and(|w| w.layer.wl_surface() == surface)
    }

    fn sync_visibility(&mut self, conn: &Connection, qh: &QueueHandle<Self>) -> Result<()> {
        if !self.app.visible || self.app.quitting {
            if let Some(w) = &mut self.window
                && w.mapping != Mapping::Hidden
            {
                w.layer.wl_surface().attach(None, 0, 0);
                w.layer.commit();
                w.mapping = Mapping::Hidden;
                w.frame_pending = false;
                self.input.events.clear();
                self.input.modifiers = egui::Modifiers::NONE;
                self.input.focused = false;
            }
            return Ok(());
        }
        if self.window.is_none() {
            let surface = self.compositor.create_surface(qh);
            let layer =
                self.shell
                    .create_layer_surface(qh, surface, Layer::Overlay, Some(NAMESPACE), None);
            let gpu = Gpu::new(conn, layer.wl_surface())?;
            self.window = Some(Window {
                gpu,
                layer,
                mapping: Mapping::Hidden,
                size: SIZE.map(|v| v as u32),
                scale: 1,
                frame_pending: false,
            });
        }
        let w = self.window.as_mut().unwrap();
        if w.mapping == Mapping::Hidden {
            w.layer.set_size(w.size[0], w.size[1]);
            w.layer.set_anchor(Anchor::empty());
            w.layer.set_exclusive_zone(0);
            w.layer
                .set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            w.layer.commit();
            w.mapping = Mapping::Configuring;
            self.repaint = Instant::now();
        }
        Ok(())
    }

    fn tick(&mut self, conn: &Connection, qh: &QueueHandle<Self>) -> Result<()> {
        if self.app.poll.is_some_and(|t| t <= Instant::now()) {
            self.app.poll_status();
        }
        self.sync_visibility(conn, qh)?;
        if !self.app.visible || self.app.quitting {
            return Ok(());
        }
        let w = self.window.as_ref().unwrap();
        if w.mapping != Mapping::Ready || w.frame_pending || self.repaint > Instant::now() {
            return Ok(());
        }
        let zoom = self.ctx.zoom_factor();
        self.input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(w.size[0] as f32 / zoom, w.size[1] as f32 / zoom),
        ));
        self.input.time = Some(self.started.elapsed().as_secs_f64());
        self.input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(w.scale as f32);
        let output = self
            .ctx
            .run(self.input.take(), |ctx| self.app.update_ui(ctx));
        self.repaint = Instant::now()
            .checked_add(output.viewport_output[&egui::ViewportId::ROOT].repaint_delay)
            .unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        self.platform_output(conn, &output.platform_output);
        self.sync_visibility(conn, qh)?;
        let w = self.window.as_mut().unwrap();
        // Saving or Escape can hide during the UI pass. Upload font deltas even
        // then, since egui will not send those deltas again on the next show.
        w.gpu.update_textures(&output.textures_delta);
        if w.mapping == Mapping::Ready && self.app.visible && !self.app.quitting {
            if w.gpu
                .paint(&self.ctx, &output, w.size, w.scale, &w.layer, qh)?
            {
                w.frame_pending = true;
            } else {
                self.repaint = Instant::now() + Duration::from_millis(16);
            }
        }
        w.gpu.free_textures(&output.textures_delta);
        Ok(())
    }

    fn platform_output(&mut self, conn: &Connection, output: &egui::PlatformOutput) {
        self.cursor = output.cursor_icon;
        if let Some(pointer) = &self.pointer {
            let _ = pointer.set_cursor(conn, input::cursor(self.cursor));
        }
        for command in &output.commands {
            if let egui::OutputCommand::CopyText(text) = command
                && let Some(clipboard) = &mut self.clipboard
            {
                let _ = clipboard.set_text(text.clone());
            }
        }
    }
}

struct Gpu {
    surface: wgpu::Surface<'static>,
    render: RenderState,
}

impl Gpu {
    fn new(conn: &Connection, surface: &wl_surface::WlSurface) -> Result<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let display =
            NonNull::new(conn.backend().display_ptr().cast()).ok_or("Missing Wayland display")?;
        let surface_ptr =
            NonNull::new(surface.id().as_ptr().cast()).ok_or("Missing Wayland surface")?;
        // SAFETY: Overlay retains the connection and Window retains the layer.
        // Both outlive this GPU surface, including on initialization failure.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display)),
                raw_window_handle: RawWindowHandle::Wayland(WaylandWindowHandle::new(surface_ptr)),
            })?
        };
        let render = pollster::block_on(RenderState::create(
            &egui_wgpu::WgpuConfiguration::default(),
            &instance,
            Some(&surface),
            RendererOptions::default(),
        ))?;
        Ok(Self { surface, render })
    }

    fn configure(&self, size: [u32; 2], scale: i32) {
        let mut config = self
            .surface
            .get_default_config(
                &self.render.adapter,
                size[0] * scale as u32,
                size[1] * scale as u32,
            )
            .expect("adapter supports its own surface");
        config.format = self.render.target_format;
        // Do not block the tray/event loop waiting for an occluded surface.
        config.present_mode = wgpu::PresentMode::AutoNoVsync;
        self.surface.configure(&self.render.device, &config);
    }

    fn update_textures(&self, delta: &egui::TexturesDelta) {
        let mut renderer = self.render.renderer.write();
        for (id, image) in &delta.set {
            renderer.update_texture(&self.render.device, &self.render.queue, *id, image);
        }
    }

    fn free_textures(&self, delta: &egui::TexturesDelta) {
        let mut renderer = self.render.renderer.write();
        for id in &delta.free {
            renderer.free_texture(id);
        }
    }

    fn paint(
        &self,
        ctx: &egui::Context,
        output: &egui::FullOutput,
        size: [u32; 2],
        scale: i32,
        layer: &LayerSurface,
        qh: &QueueHandle<Overlay>,
    ) -> Result<bool> {
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.configure(size, scale);
                return Ok(false);
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let jobs = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
        let screen = ScreenDescriptor {
            size_in_pixels: size.map(|v| v * scale as u32),
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = self
            .render
            .device
            .create_command_encoder(&Default::default());
        let mut renderer = self.render.renderer.write();
        let buffers = renderer.update_buffers(
            &self.render.device,
            &self.render.queue,
            &mut encoder,
            &jobs,
            &screen,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &screen);
        }
        self.render
            .queue
            .submit(buffers.into_iter().chain(Some(encoder.finish())));
        layer.wl_surface().frame(qh, layer.wl_surface().clone());
        frame.present();
        Ok(true)
    }
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if self.window.as_ref().is_some_and(|w| &w.layer == layer) {
            self.app.hide(&self.ctx);
            self.window.take();
        }
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if let Some(w) = &mut self.window
            && &w.layer == layer
            && w.mapping != Mapping::Hidden
        {
            w.size = [
                if configure.new_size.0 == 0 {
                    SIZE[0] as u32
                } else {
                    configure.new_size.0
                },
                if configure.new_size.1 == 0 {
                    SIZE[1] as u32
                } else {
                    configure.new_size.1
                },
            ];
            w.layer.wl_surface().set_buffer_scale(w.scale);
            w.gpu.configure(w.size, w.scale);
            w.mapping = Mapping::Ready;
            self.repaint = Instant::now();
        }
    }
}

impl CompositorHandler for Overlay {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        factor: i32,
    ) {
        if let Some(w) = &mut self.window
            && w.layer.wl_surface() == surface
        {
            w.scale = factor.max(1);
            surface.set_buffer_scale(w.scale);
            if w.mapping == Mapping::Ready {
                w.gpu.configure(w.size, w.scale);
            }
            self.repaint = Instant::now();
        }
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if let Some(w) = &mut self.window
            && w.layer.wl_surface() == surface
        {
            w.frame_pending = false;
        }
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}
impl ShmHandler for Overlay {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

delegate_compositor!(Overlay);
delegate_layer!(Overlay);
delegate_output!(Overlay);
delegate_shm!(Overlay);
delegate_registry!(Overlay);

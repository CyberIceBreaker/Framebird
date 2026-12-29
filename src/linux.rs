//! Handle CloseRequested before the default software backend exits the event loop.
//! Keep one software surface and sleep between input, worker and timer events.
use super::*;
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
use std::{num::NonZeroU32, rc::Rc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, OwnedDisplayHandle},
    window::{Window, WindowId},
};

struct Desktop {
    builder: ViewportBuilder,
    ctx: Context,
    display: softbuffer::Context<OwnedDisplayHandle>,
    session: Option<Session>,
    next: Option<Instant>,
    error: Option<String>,
}

struct Session {
    app: App,
    window: Rc<Window>,
    surface: softbuffer::Surface<OwnedDisplayHandle, Rc<Window>>,
    input: egui_winit::State,
    renderer: EguiSoftwareRender,
    close_image: bool,
}

impl Session {
    fn new(host: &Desktop, events: &ActiveEventLoop) -> Result<Self, String> {
        let ctx = &host.ctx;
        let window = Rc::new(
            egui_winit::create_window(ctx, events, &host.builder).map_err(|e| e.to_string())?,
        );
        let surface =
            softbuffer::Surface::new(&host.display, window.clone()).map_err(|e| e.to_string())?;
        let input = egui_winit::State::new(
            ctx.clone(),
            ViewportId::ROOT,
            events,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );
        let app = App::new(ctx).map_err(|e| e.to_string())?;
        window.request_redraw();
        Ok(Self {
            app,
            window,
            surface,
            input,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(true),
            close_image: false,
        })
    }

    fn draw(&mut self, ctx: &Context, events: &ActiveEventLoop) -> Result<(), String> {
        let size = self.window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        self.surface.resize(w, h).map_err(|e| e.to_string())?;
        let mut raw = self.input.take_egui_input(&self.window);
        let info = raw.viewports.entry(ViewportId::ROOT).or_default();
        egui_winit::update_viewport_info(info, ctx, &self.window, false);
        #[cfg(target_env = "gnu")]
        let had_search = self.app.tabs.iter().any(|t| t.generation != 0);
        let out = ctx.run_ui(raw, |ui| {
            if std::mem::take(&mut self.close_image) {
                self.app.dismiss_image(ctx);
            }
            self.app.update(ui);
        });
        self.input
            .handle_platform_output(&self.window, out.platform_output);
        if let Some(root) = out.viewport_output.get(&ViewportId::ROOT) {
            if root.commands.contains(&ViewportCommand::Close) {
                events.exit();
                return Ok(());
            }
            egui_winit::process_viewport_commands(
                ctx,
                self.input
                    .egui_input_mut()
                    .viewports
                    .entry(ViewportId::ROOT)
                    .or_default(),
                root.commands.iter().cloned(),
                &self.window,
                &mut Vec::new(),
            );
        }
        let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut pixels = self.surface.buffer_mut().map_err(|e| e.to_string())?;
        pixels.fill(0);
        self.renderer.render(
            &mut BufferMutRef::new(
                bytemuck::cast_slice_mut(&mut pixels),
                size.width as usize,
                size.height as usize,
            ),
            &shapes,
            &out.textures_delta,
            out.pixels_per_point,
        );
        self.window.pre_present_notify();
        pixels.present().map_err(|e| e.to_string())?;
        #[cfg(target_env = "gnu")]
        if had_search && self.app.tabs.len() == 1 && self.app.tabs[0].generation == 0 {
            // The last search was closed. Return unused glibc pages only after
            // the renderer consumed texture frees, never during scrolling.
            drop(shapes);
            drop(out.textures_delta);
            // SAFETY: malloc_trim takes no pointers and glibc synchronizes its arenas.
            unsafe {
                libc::malloc_trim(0);
            }
        }
        Ok(())
    }
}

impl ApplicationHandler<Instant> for Desktop {
    fn exiting(&mut self, _: &ActiveEventLoop) {
        // Release the clipboard and presentation surface while the Wayland display is alive.
        self.session = None;
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.session.is_none() {
            match Session::new(self, events) {
                Ok(s) => self.session = Some(s),
                Err(e) => {
                    self.error = Some(e);
                    events.exit();
                }
            }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, deadline: Instant) {
        self.next = Some(self.next.map_or(deadline, |old| old.min(deadline)));
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.next.is_some_and(|deadline| deadline <= Instant::now())
            && let Some(s) = &self.session
        {
            self.next = None;
            s.window.request_redraw();
        }
        events.set_control_flow(self.next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = &mut self.session else {
            return;
        };
        match event {
            WindowEvent::CloseRequested if s.app.image_open() => {
                s.close_image = true;
                s.window.request_redraw();
            }
            WindowEvent::CloseRequested | WindowEvent::Destroyed => events.exit(),
            WindowEvent::RedrawRequested => {
                if let Err(e) = s.draw(&self.ctx, events) {
                    self.error = Some(e);
                    events.exit();
                }
            }
            _ => {
                if s.input.on_window_event(&s.window, &event).repaint {
                    s.window.request_redraw();
                }
            }
        }
    }
}

pub fn run(builder: ViewportBuilder) -> Result<(), String> {
    let events = EventLoop::<Instant>::with_user_event()
        .build()
        .map_err(|e| e.to_string())?;
    let proxy = events.create_proxy();
    let ctx = Context::default();
    ctx.set_request_repaint_callback(move |info| {
        if let Some(at) = Instant::now().checked_add(info.delay) {
            let _ = proxy.send_event(at);
        }
    });
    let display =
        softbuffer::Context::new(events.owned_display_handle()).map_err(|e| e.to_string())?;
    let mut host = Desktop {
        builder,
        ctx,
        display,
        session: None,
        next: None,
        error: None,
    };
    events.run_app(&mut host).map_err(|e| e.to_string())?;
    host.error.map_or(Ok(()), Err)
}

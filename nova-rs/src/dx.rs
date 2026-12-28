//! Windows renderer for the existing egui desktop. A single D3D11 device
//! serves the player and the optional island. No device on cold tray startup.
use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{cell::RefCell, ffi::c_void, rc::Rc};
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::windows::WindowAttributesExtWindows,
    window::{Window, WindowId},
};

type Ptr = *mut c_void;
unsafe extern "C" {
    fn dx_new() -> Ptr;
    fn dx_free(device: Ptr);
    fn dx_detach(device: Ptr, hwnd: Ptr);
    fn dx_texture(
        device: Ptr,
        id: u64,
        rgba: *const u8,
        w: i32,
        h: i32,
        x: i32,
        y: i32,
        linear: i32,
    ) -> i32;
    fn dx_release(device: Ptr, id: u64);
    fn dx_begin(device: Ptr, hwnd: Ptr, w: i32, h: i32, ppp: f32) -> i32;
    fn dx_draw(
        device: Ptr,
        id: u64,
        v: *const c_void,
        nv: i32,
        idx: *const u32,
        ni: i32,
        l: i32,
        t: i32,
        r: i32,
        b: i32,
    ) -> i32;
    fn dx_end(device: Ptr, rgba: *mut u8) -> i32;
}
struct Device(std::cell::Cell<Ptr>);
impl Device {
    fn suspend(&self) {
        let ptr = self.0.replace(std::ptr::null_mut());
        unsafe { dx_free(ptr) }
    }
    fn create(&self) -> Result<(), ()> {
        let ptr = unsafe { dx_new() };
        if ptr.is_null() {
            return Err(());
        }
        self.0.set(ptr);
        Ok(())
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        self.suspend()
    }
}
fn hwnd(window: &Window) -> Ptr {
    let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    handle.hwnd.get() as Ptr
}
fn texture(t: TextureId) -> u64 {
    match t {
        TextureId::Managed(n) => n,
        TextureId::User(n) => n | (1 << 63),
    }
}
struct View {
    window: Window,
    state: egui_winit::State,
    id: ViewportId,
    info: ViewportInfo,
    builder: ViewportBuilder,
    device: Rc<Device>,
    shown: bool,
    started: Instant,
}
impl Drop for View {
    fn drop(&mut self) {
        unsafe { dx_detach(self.device.0.get(), hwnd(&self.window)) }
    }
}
impl View {
    fn create(
        ctx: &Context,
        ev: &ActiveEventLoop,
        id: ViewportId,
        builder: ViewportBuilder,
        device: Rc<Device>,
        started: Instant,
    ) -> Result<Self, ()> {
        let attrs = egui_winit::create_winit_window_attributes(ctx, builder.clone())
            .with_visible(false)
            .with_no_redirection_bitmap(true);
        let window = ev.create_window(attrs).map_err(|_| ())?;
        egui_winit::apply_viewport_builder_to_window(ctx, &window, &builder);
        desktop::strip_chrome(hwnd(&window));
        let state = egui_winit::State::new(
            ctx.clone(),
            id,
            ev,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(2048),
        );
        Ok(Self {
            window,
            state,
            id,
            info: Default::default(),
            builder,
            device,
            shown: false,
            started,
        })
    }
    fn input(&mut self, ctx: &Context) -> RawInput {
        egui_winit::update_viewport_info(&mut self.info, ctx, &self.window, !self.shown);
        let mut input = self.state.take_egui_input(&self.window);
        input.viewports.insert(self.id, self.info.clone());
        input.time = Some(self.started.elapsed().as_secs_f64());
        self.info.events.clear();
        input
    }
    fn finish(&mut self, ctx: &Context, mut out: FullOutput) -> Result<(), ()> {
        let mut actions = vec![];
        self.state
            .handle_platform_output(&self.window, out.platform_output);
        if let Some(v) = out.viewport_output.remove(&self.id) {
            egui_winit::process_viewport_commands(
                ctx,
                &mut self.info,
                v.commands,
                &self.window,
                &mut actions,
            );
        }
        let dev = self.device.0.get();
        let size = self.window.inner_size();
        let ppp = out.pixels_per_point;
        let mut capture = None;
        for action in actions {
            if let egui_winit::ActionRequested::Screenshot(data) = action {
                capture = Some(data)
            }
        }
        // All buffers below borrow tightly packed repr(C) egui vertices and
        // premultiplied RGBA pixels for the duration of a synchronous upload.
        for (id, delta) in out.textures_delta.set {
            let [x, y] = delta.pos.map_or([-1, -1], |p| [p[0] as i32, p[1] as i32]);
            let ImageData::Color(img) = delta.image;
            let smooth = delta.options.magnification == TextureFilter::Linear;
            if unsafe {
                dx_texture(
                    dev,
                    texture(id),
                    img.pixels.as_ptr().cast(),
                    img.width() as i32,
                    img.height() as i32,
                    x,
                    y,
                    smooth as i32,
                )
            } == 0
            {
                return Err(());
            }
        }
        if size.width > 0 && size.height > 0 {
            let w = size.width as i32;
            let h = size.height as i32;
            if unsafe { dx_begin(dev, hwnd(&self.window), w, h, ppp) } == 0 {
                return Err(());
            }
            const _: () = assert!(size_of::<epaint::Vertex>() == 20);
            for job in ctx.tessellate(out.shapes, ppp) {
                let epaint::Primitive::Mesh(mesh) = job.primitive else {
                    continue;
                };
                let r = job.clip_rect;
                let [x, y, right, bottom] =
                    [r.min.x, r.min.y, r.max.x, r.max.y].map(|n| (n * ppp).round().max(0.) as i32);
                if mesh.indices.is_empty() || x >= right.min(w) || y >= bottom.min(h) {
                    continue;
                }
                if unsafe {
                    dx_draw(
                        dev,
                        texture(mesh.texture_id),
                        mesh.vertices.as_ptr().cast(),
                        mesh.vertices.len() as i32,
                        mesh.indices.as_ptr(),
                        mesh.indices.len() as i32,
                        x,
                        y,
                        right.min(w),
                        bottom.min(h),
                    )
                } == 0
                {
                    return Err(());
                }
            }
            let mut pixels = if capture.is_some() {
                vec![0u8; w as usize * h as usize * 4]
            } else {
                Vec::new()
            };
            let ptr = if capture.is_some() {
                pixels.as_mut_ptr()
            } else {
                std::ptr::null_mut()
            };
            if unsafe { dx_end(dev, ptr) } == 0 {
                return Err(());
            }
            if let Some(user_data) = capture {
                let image = ColorImage::from_rgba_premultiplied([w as usize, h as usize], &pixels);
                self.state.egui_input_mut().events.push(Event::Screenshot {
                    viewport_id: self.id,
                    user_data,
                    image: image.into(),
                });
                ctx.request_repaint();
            }
            if !self.shown {
                self.window.set_visible(true);
                desktop::strip_chrome(hwnd(&self.window));
                self.shown = true
            }
        }
        for id in out.textures_delta.free {
            unsafe { dx_release(dev, texture(id)) }
        }
        Ok(())
    }
}
#[derive(Default)]
struct Island {
    view: Option<View>,
    used: bool,
    failed: bool,
}
impl Island {
    fn paint(&mut self, ctx: &Context, mut viewport: ImmediateViewport<'_>) {
        let Some(v) = self.view.as_mut() else { return };
        self.used = true;
        let (commands, _) = v.builder.patch(viewport.builder);
        egui_winit::process_viewport_commands(ctx, &mut v.info, commands, &v.window, &mut vec![]);
        let input = v.input(ctx);
        let output = ctx.run(input, |child| (viewport.viewport_ui_cb)(child));
        self.failed |= v.finish(ctx, output).is_err();
    }
}

struct Runtime {
    ctx: Context,
    app: Nova,
    builder: ViewportBuilder,
    root: Option<View>,
    island: Rc<RefCell<Island>>,
    next: Instant,
    hidden_since: Option<Instant>,
    started: Instant,
    failed: bool,
}
impl Runtime {
    fn paint(&mut self, ev: &ActiveEventLoop) -> Result<(), ()> {
        let n = &mut self.app;
        let c = &self.ctx;
        if self
            .root
            .as_ref()
            .is_none_or(|v| v.device.0.get().is_null())
            && n.hidden
            && !n.p.island
        {
            n.tick(c);
            if n.updates.tick(n.p.updates) {
                n.note(n.updates.label.clone())
            }
            if n.quit || n.hidden && !n.p.island {
                self.next = Instant::now() + Duration::from_millis(200);
                return Ok(());
            }
        }
        if self.root.is_none() {
            let device = unsafe { dx_new() };
            if device.is_null() {
                return Err(());
            }
            self.root = Some(View::create(
                c,
                ev,
                ViewportId::ROOT,
                self.builder.clone(),
                Rc::new(Device(std::cell::Cell::new(device))),
                self.started,
            )?);
        }
        let root = self.root.as_mut().unwrap();
        if root.device.0.get().is_null() {
            root.device.create()?;
            // egui sends only incremental patches after the first frame.
            // Recreate the existing atlas before accepting further deltas.
            let atlas = c.fonts(|f| f.image());
            if unsafe {
                dx_texture(
                    root.device.0.get(),
                    0,
                    atlas.pixels.as_ptr().cast(),
                    atlas.width() as i32,
                    atlas.height() as i32,
                    -1,
                    -1,
                    1,
                )
            } == 0
            {
                return Err(());
            }
        }
        {
            let mut child = self.island.borrow_mut();
            child.used = false;
            if n.p.island
                && !n.preview
                && (n.game.is_none() || !n.p.hide_in_games)
                && child.view.is_none()
            {
                let builder = ViewportBuilder::default()
                    .with_title("NOVA · Островок")
                    .with_inner_size([380., 44.])
                    .with_position([-9200., -9200.])
                    .with_transparent(true)
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_active(false)
                    .with_resizable(false);
                child.view = Some(View::create(
                    c,
                    ev,
                    ViewportId::from_hash_of("nova.island"),
                    builder,
                    root.device.clone(),
                    self.started,
                )?);
            }
            c.set_embed_viewports(child.view.is_none());
        }
        let input = root.input(c);
        let out = c.run(input, |ctx| n.frame(ctx, &root.window));
        let mut child = self.island.borrow_mut();
        if child.failed {
            return Err(());
        }
        if !child.used {
            child.view = None;
        }
        let delay = out
            .viewport_output
            .values()
            .map(|v| v.repaint_delay)
            .min()
            .unwrap_or(Duration::MAX);
        root.finish(c, out)?;
        if n.hidden && !n.p.island && n.host.as_ref().is_none_or(native::Host::can_sleep) {
            // Short hides should be instant. On a longer stay in the tray,
            // keep all settings, timers and media sessions, not GPU buffers.
            if self.hidden_since.get_or_insert_with(Instant::now).elapsed()
                >= Duration::from_secs(3)
            {
                n.icons.clear();
                island::release_art(c);
                gpu_player::landscape(c, None);
                c.data_mut(|m| m.remove::<TextureHandle>(Id::new("nova-game-scene")));
                // Never drop a user-provided texture. The logo is only used
                // by the classic GL view, which never enters this loop.
                if c.tex_manager()
                    .read()
                    .allocated()
                    .all(|(k, _)| *k == TextureId::default() || *k == n.logo.id())
                {
                    root.device.suspend();
                }
            }
        } else {
            self.hidden_since = None
        }
        self.next = Instant::now() + delay.min(Duration::from_millis(500));
        Ok(())
    }
}
impl ApplicationHandler<Instant> for Runtime {
    fn resumed(&mut self, _: &ActiveEventLoop) {
        self.next = Instant::now()
    }
    fn user_event(&mut self, _: &ActiveEventLoop, t: Instant) {
        self.next = self.next.min(t)
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let mut child = self.island.borrow_mut();
        let Some(view) = self
            .root
            .as_mut()
            .filter(|v| v.window.id() == id)
            .or_else(|| child.view.as_mut().filter(|v| v.window.id() == id))
        else {
            return;
        };
        if matches!(event, WindowEvent::CloseRequested) {
            view.info.events.push(ViewportEvent::Close);
        }
        if view.state.on_window_event(&view.window, &event).repaint
            || matches!(
                event,
                WindowEvent::RedrawRequested | WindowEvent::CloseRequested
            )
        {
            self.next = Instant::now()
        }
    }
    fn about_to_wait(&mut self, ev: &ActiveEventLoop) {
        if Instant::now() >= self.next && self.paint(ev).is_err() {
            self.failed = true;
        }
        if self.failed || self.app.quit {
            ev.exit();
            return;
        }
        ev.set_control_flow(ControlFlow::WaitUntil(self.next))
    }
}
pub fn run(
    builder: ViewportBuilder,
    p: Prefs,
    preview: bool,
    check: bool,
    hidden: bool,
) -> Result<(), ()> {
    let ev = EventLoop::<Instant>::with_user_event()
        .build()
        .map_err(|_| ())?;
    let proxy = ev.create_proxy();
    let ctx = Context::default();
    let island = Rc::new(RefCell::new(Island::default()));
    let node = Rc::downgrade(&island);
    Context::set_immediate_viewport_renderer(move |c, v| {
        if let Some(child) = node.upgrade() {
            child.borrow_mut().paint(c, v)
        }
    });
    ctx.set_request_repaint_callback(move |r| {
        if let Some(t) = Instant::now().checked_add(r.delay) {
            let _ = proxy.send_event(t);
        }
    });
    let started = Instant::now();
    let mut rt = Runtime {
        app: Nova::new(&ctx, p, preview, check, hidden),
        ctx,
        builder,
        root: None,
        island,
        next: started,
        hidden_since: None,
        started,
        failed: false,
    };
    let res = ev.run_app(&mut rt);
    rt.app.shutdown();
    if rt.failed || res.is_err() {
        Err(())
    } else {
        Ok(())
    }
}

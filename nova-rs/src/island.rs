//! A separate, transparent player. Old NOVA positions store the center
//! as fractions of a monitor's work area, independent of resolution.
use crate::{
    audio::Audio,
    media::{Command, Snapshot},
    prefs::{Prefs, Spot},
};
use eframe::egui::{self, *};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::*,
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        EnumThreadWindows, GetCursorPos, GetWindowTextW, GetWindowThreadProcessId,
    },
};

const SIZE: Vec2 = vec2(276., 44.);
const EXPANDED: Vec2 = vec2(380., 44.);
const TITLE: &str = "NOVA · Островок";
const PAPER: Color32 = Color32::from_rgb(248, 247, 241);
const BLUE: Color32 = Color32::from_rgb(136, 204, 255);
const GRAPHITE: Color32 = Color32::from_rgb(25, 28, 32);

struct Display {
    name: String,
    work: Rect,
}
impl Display {
    fn fullscreen(&self) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let fg = GetForegroundWindow();
            if fg.is_null()
                || fg == GetDesktopWindow()
                || fg == GetShellWindow()
                || IsIconic(fg) != 0
            {
                return false;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(fg, class.as_mut_ptr(), 64).max(0) as usize;
            if matches!(
                String::from_utf16_lossy(&class[..n]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd"
            ) {
                return false;
            }
            let mut win = RECT::default();
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let handle = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
            if GetWindowRect(fg, &mut win) == 0
                || GetMonitorInfoW(handle, &mut info.monitorInfo) == 0
            {
                return false;
            }
            let len = info
                .szDevice
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(info.szDevice.len());
            let r = info.monitorInfo.rcMonitor;
            self.name == String::from_utf16_lossy(&info.szDevice[..len])
                && win.left <= r.left
                && win.right >= r.right
                && win.top <= r.top
                && win.bottom >= r.bottom
        }
    }
    fn read(handle: HMONITOR) -> Option<Self> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) } == 0 {
            return None;
        }
        let r = info.monitorInfo.rcWork;
        let n = info
            .szDevice
            .iter()
            .position(|v| *v == 0)
            .unwrap_or(info.szDevice.len());
        let work = Rect::from_min_max(
            pos2(r.left as f32, r.top as f32),
            pos2(r.right as f32, r.bottom as f32),
        );
        work.is_positive().then(|| Self {
            name: String::from_utf16_lossy(&info.szDevice[..n]),
            work,
        })
    }
    fn at(point: Pos2) -> Option<Self> {
        let p = POINT {
            x: point.x.round() as i32,
            y: point.y.round() as i32,
        };
        Self::read(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) })
    }
    fn target(anchor: Pos2, pinned: Option<&Spot>) -> Option<Self> {
        let panel = Self::at(anchor);
        let Some(pin) = pinned else { return panel };
        if panel.as_ref().is_some_and(|s| s.name == pin.display) {
            return panel;
        }
        struct Search<'a> {
            name: &'a str,
            found: Option<Display>,
        }
        unsafe extern "system" fn visit(h: HMONITOR, _: HDC, _: *mut RECT, arg: LPARAM) -> i32 {
            // EnumDisplayMonitors invokes this synchronously, on this thread.
            let search = unsafe { &mut *(arg as *mut Search<'_>) };
            if let Some(d) = Display::read(h)
                && d.name == search.name
            {
                search.found = Some(d);
                return 0;
            }
            1
        }
        let mut search = Search {
            name: &pin.display,
            found: None,
        };
        unsafe {
            EnumDisplayMonitors(
                std::ptr::null_mut(),
                std::ptr::null(),
                Some(visit),
                &mut search as *mut _ as LPARAM,
            );
        }
        search.found.or(panel)
    }
    fn pin(&self, center: Pos2) -> Spot {
        let frac = (center - self.work.min) / self.work.size();
        Spot {
            display: self.name.clone(),
            x: frac.x.clamp(0., 1.),
            y: frac.y.clamp(0., 1.),
        }
    }
    fn position(&self, pin: Option<&Spot>, scale: f32) -> Pos2 {
        self.place(pin, scale, SIZE)
    }
    fn place(&self, pin: Option<&Spot>, scale: f32, logical: Vec2) -> Pos2 {
        let r = self.work;
        let size = logical * scale;
        let pt = if let Some(s) =
            pin.filter(|s| s.display == self.name && s.x.is_finite() && s.y.is_finite())
        {
            r.min + r.size() * vec2(s.x, s.y) - size * 0.5
        } else {
            pos2(r.center().x - size.x * 0.5, r.top() + 10. * scale)
        };
        pt.max(r.min).min((r.max - size).max(r.min)).round() / scale
    }
}

// An immediate glow viewport is a rectangular native window even on
// machines where OpenGL alpha isn't composited. Clip its HWND, not just
// the drawing. A fixed-size surface also avoids reallocating a swapchain
// and moving the transport buttons for every frame of the hover animation.
#[derive(Clone, Default)]
struct Silhouette {
    window: isize,
    applied: Option<[i32; 4]>,
}

fn island_hwnd() -> HWND {
    unsafe extern "system" fn visit(hwnd: HWND, slot: LPARAM) -> i32 {
        let mut name = [0u16; 64];
        let n = unsafe { GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        if n > 0 && name[..n as usize].iter().copied().eq(TITLE.encode_utf16()) {
            // EnumThreadWindows is synchronous and the output lives on our stack.
            unsafe {
                *(slot as *mut HWND) = hwnd;
            }
            return 0;
        }
        1
    }
    let mut found: HWND = std::ptr::null_mut();
    unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(visit),
            &mut found as *mut HWND as LPARAM,
        );
    }
    found
}

impl Silhouette {
    fn apply(&mut self, rect: Rect, dpi: f32) -> bool {
        let mut hwnd = self.window as HWND;
        // Never discover a similarly named window of a running older NOVA.
        if hwnd.is_null()
            || unsafe {
                GetWindowThreadProcessId(hwnd, std::ptr::null_mut()) != GetCurrentThreadId()
            }
        {
            hwnd = island_hwnd();
            self.window = hwnd as isize;
            self.applied = None;
        }
        if hwnd.is_null() {
            return false;
        }
        let [left, top, right, bottom] = [rect.left(), rect.top(), rect.right(), rect.bottom()]
            .map(|n| (n * dpi).round() as i32);
        let bounds = [left, top, right, bottom];
        if self.applied == Some(bounds) {
            return true;
        }
        let diameter = (bottom - top).min(right - left);
        if diameter <= 0 {
            return false;
        }
        unsafe {
            // Rounded GDI regions exclude the last row and column.
            let region = CreateRoundRectRgn(left, top, right + 1, bottom + 1, diameter, diameter);
            if region.is_null() {
                return false;
            }
            // Windows takes ownership only on success.
            if SetWindowRgn(hwnd, region, 1) == 0 {
                DeleteObject(region);
                return false;
            }
        }
        self.applied = Some(bounds);
        true
    }
}

fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
fn phase(start: Option<Instant>, seconds: f32) -> f32 {
    start.map_or(1., |t| ease(t.elapsed().as_secs_f32() / seconds))
}

#[derive(Clone, Default)]
struct Hover {
    from: f32,
    expanded: bool,
    started: Option<Instant>,
}
impl Hover {
    fn amount(&self) -> f32 {
        lerp(
            self.from..=if self.expanded { 1. } else { 0. },
            phase(self.started, 0.210),
        )
    }
    fn update(&mut self, expand: bool, motion: bool) -> f32 {
        if self.expanded != expand {
            self.from = self.amount();
            self.expanded = expand;
            self.started = Some(Instant::now());
        }
        if !motion {
            self.started = None
        }
        self.amount()
    }
}

#[derive(Clone)]
struct Track {
    title: String,
    artist: String,
    source: String,
    art: Option<TextureHandle>,
}
impl Track {
    fn matches(&self, m: &Snapshot, art: Option<&TextureHandle>) -> bool {
        self.title == m.title
            && self.artist == m.artist
            && self.source == m.source
            && self.art.as_ref().map(TextureHandle::id) == art.map(TextureHandle::id)
    }
}
#[derive(Clone, Default)]
struct State {
    offset: Option<Vec2>,
    preview: Option<Spot>,
    scale: Option<f32>,
    volume: Option<(Instant, f32)>,
    clip: Silhouette,
    hover: Hover,
    last_frame: Option<u64>,
    entered: Option<Instant>,
    track: Option<Track>,
    previous: Option<Track>,
    changed: Option<Instant>,
}

impl State {
    fn transition(&mut self, m: &Snapshot, cover: Option<&TextureHandle>, motion: bool) -> f32 {
        if self.track.as_ref().is_none_or(|t| !t.matches(m, cover)) {
            self.previous = self.track.replace(Track {
                title: m.title.clone(),
                artist: m.artist.clone(),
                source: m.source.clone(),
                art: cover.cloned(),
            });
            self.changed = self.previous.as_ref().map(|_| Instant::now());
        }
        if !motion {
            self.changed = None
        }
        let mix = phase(self.changed, 0.225);
        if mix >= 1. {
            self.previous = None;
        }
        mix
    }
}

fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

fn line(painter: &Painter, text: &str, at: Pos2, width: f32, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap.max_width = width.max(1.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    painter.galley(at - vec2(0., galley.size().y * 0.5), galley, color);
}

fn draw_track(ui: &Ui, t: &Track, origin: Pos2, width: f32, alpha: f32, volume: bool) {
    if alpha <= 0. {
        return;
    }
    let mut painter = ui.painter().clone();
    painter.set_opacity(alpha);
    let art = Rect::from_min_size(origin + vec2(7., 7.), Vec2::splat(30.));
    if let Some(texture) = &t.art {
        Image::new(texture)
            .corner_radius(10)
            .tint(Color32::WHITE.gamma_multiply(alpha))
            .paint_at(ui, art);
    } else {
        painter.rect_filled(art, 10, Color32::from_rgb(38, 51, 63));
        painter.text(
            art.center(),
            Align2::CENTER_CENTER,
            "\u{E8D6}",
            icon(16.),
            BLUE,
        );
    }
    if volume {
        return;
    }
    let title = if t.title.is_empty() {
        "NOVA"
    } else {
        t.title.as_str()
    };
    let subtitle = if !t.artist.is_empty() {
        t.artist.as_str()
    } else if !t.source.is_empty() {
        t.source.as_str()
    } else {
        "Открыть панель"
    };
    line(&painter, title, origin + vec2(46., 14.), width, 13., PAPER);
    line(
        &painter,
        subtitle,
        origin + vec2(46., 30.),
        width,
        11.,
        Color32::from_gray(175),
    );
}

fn button(
    ui: &Ui,
    id: &str,
    x: f32,
    glyph: &str,
    enabled: bool,
    primary: bool,
    alpha: f32,
) -> bool {
    if alpha <= 0. {
        return false;
    }
    let center = pos2(x, 22.);
    let r = Rect::from_center_size(center, Vec2::splat(32.));
    let resp = ui.interact(
        r,
        ui.id().with(id),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hover = enabled && resp.hovered();
    if hover {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let mut painter = ui.painter().clone();
    painter.set_opacity(alpha);
    let ink = if !enabled {
        Color32::from_gray(106)
    } else if primary {
        painter.circle_filled(center, 14., if hover { PAPER } else { BLUE });
        GRAPHITE
    } else if hover {
        BLUE
    } else {
        PAPER
    };
    painter.text(center, Align2::CENTER_CENTER, glyph, icon(14.), ink);
    enabled && resp.clicked()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn release_art(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<State>(Id::new("nova.island.state")));
}
pub fn show(
    ctx: &egui::Context,
    p: &mut Prefs,
    send: impl Fn(Command),
    m: &Snapshot,
    a: &Audio,
    vol: f32,
    cover: Option<&TextureHandle>,
    visible: bool,
    replacement: Option<&crate::mod_ui::View>,
    manager: &mut crate::mods::Manager,
) -> bool {
    let id = ViewportId::from_hash_of("nova.island");
    let key = Id::new("nova.island.state");
    // Immediate viewports retire automatically when no longer submitted.
    if !visible {
        ctx.data_mut(|d| d.remove::<State>(key));
        return false;
    }
    let mut state = ctx.data(|d| d.get_temp::<State>(key)).unwrap_or_default();
    let frame = ctx.cumulative_frame_nr();
    if state
        .last_frame
        .is_none_or(|last| frame.saturating_sub(last) > 1)
    {
        state = State::default();
        state.entered = Some(Instant::now());
    }
    state.last_frame = Some(frame);
    if !p.motion {
        state.entered = None;
    }
    let enter = phase(state.entered, 0.265);
    let mix = state.transition(m, cover, p.motion);
    let scale = state.scale.unwrap_or(ctx.pixels_per_point());
    // The main panel is parked off-screen while running in the tray.
    // Keep its last physical monitor even across a game hiding the island.
    let panel_key = key.with("panel");
    let root_dpi = ctx.pixels_per_point();
    let anchor = if let Some(rect) = ctx
        .input(|i| i.viewport().outer_rect)
        .filter(|r| r.min.x > -8000. || r.min.y > -8000.)
    {
        let center = rect.center() * root_dpi;
        ctx.data_mut(|d| d.insert_temp(panel_key, center));
        center
    } else {
        ctx.data(|d| d.get_temp::<Pos2>(panel_key))
            .unwrap_or_else(|| Pos2::from(p.desk_pos.or(p.pos).unwrap_or_default()) * root_dpi)
    };
    let pin = state.preview.as_ref().or(p.island_position.as_ref());
    let Some(display) = Display::target(anchor, pin) else {
        return false;
    };
    if p.hide_in_games && display.fullscreen() {
        ctx.data_mut(|d| d.remove::<State>(key));
        return false;
    }
    let mut pos = display.place(pin, scale, EXPANDED);
    let compact_left = (display.position(pin, scale).x - pos.x).clamp(0., EXPANDED.x - SIZE.x);
    pos.y = (pos.y - 10. * (1. - enter)).max(display.work.top() / scale);
    let builder = ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size(EXPANDED)
        .with_position(pos)
        .with_transparent(true)
        .with_decorations(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false);
    let mut open = false;
    ctx.show_viewport_immediate(id, builder, |child, class| {
        if class == ViewportClass::Embedded {
            return;
        }
        if child.input(|i| i.viewport().close_requested()) {
            p.island = false;
            return;
        }
        let dpi = child.pixels_per_point();
        state.scale = Some(dpi);
        if dpi != scale {
            child.request_repaint();
        }
        CentralPanel::default()
            .frame(Frame::NONE)
            .show(child, |ui| {
                let compact = Rect::from_min_size(pos2(compact_left, 0.), SIZE);
                let wide = Rect::from_min_size(Pos2::ZERO, EXPANDED);
                let current = compact.lerp_towards(&wide, state.hover.amount());
                let expand = child.input(|i| {
                    if i.pointer.any_down() {
                        state.hover.expanded
                    } else {
                        i.pointer.hover_pos().is_some_and(|pt| current.contains(pt))
                    }
                });
                let hover = state.hover.update(expand, p.motion);
                let rect = compact.lerp_towards(&wide, hover);
                let clipped = state.clip.apply(rect, dpi);
                if enter < 1. || mix < 1. || hover != if expand { 1. } else { 0. } {
                    child.request_repaint_of(ViewportId::ROOT);
                }
                let painter = ui.painter();
                // Fill beneath the antialiased edge too: no zero-alpha fringe
                // for a driver that presents the OpenGL surface as opaque.
                if clipped {
                    painter.rect_filled(rect.expand(1.), 0, GRAPHITE);
                }
                painter.rect_filled(rect, 22, GRAPHITE);
                painter.rect_stroke(
                    rect,
                    22,
                    Stroke::new(1_f32, Color32::from_gray((55. + hover * 17.) as u8)),
                    StrokeKind::Inside,
                );

                let play_x = compact.left() + 222.;
                let next_x = play_x + 33.;
                let prev_x = play_x - 33.;
                let clock_left = wide.right() - compact.right() < 52.;
                let label_end = play_x - 19. - hover * if clock_left { 85. } else { 33. };
                let label_width = label_end - rect.left() - 46.;
                let drag_end = if hover > 0. {
                    prev_x - 17.
                } else {
                    play_x - 17.
                };
                let drag_end = if replacement.is_some() {
                    rect.left() + 24.
                } else {
                    drag_end
                };
                let handle = ui.interact(
                    Rect::from_min_max(rect.min, pos2(drag_end, rect.bottom())),
                    ui.id().with("drag"),
                    Sense::click_and_drag(),
                );
                if handle.hovered() {
                    child.set_cursor_icon(CursorIcon::Grab);
                }
                if handle.clicked() {
                    open = true;
                }
                if handle.secondary_clicked() {
                    p.island_position = None;
                    child.request_repaint();
                }
                if handle.drag_started() {
                    state.offset = child
                        .input(|i| i.pointer.press_origin())
                        .map(|pt| pt - rect.center());
                }
                if handle.dragged() {
                    child.set_cursor_icon(CursorIcon::Grabbing);
                    let mut pt = POINT::default();
                    if unsafe { GetCursorPos(&mut pt) } != 0 {
                        let cursor = pos2(pt.x as f32, pt.y as f32);
                        if let Some(screen) = Display::at(cursor) {
                            let spot = screen.pin(cursor - state.offset.unwrap_or_default() * dpi);
                            child.send_viewport_cmd(ViewportCommand::OuterPosition(screen.place(
                                Some(&spot),
                                dpi,
                                EXPANDED,
                            )));
                            state.preview = Some(spot);
                        }
                    }
                } else if handle.drag_stopped() {
                    state.offset = None;
                    if let Some(spot) = state.preview.take() {
                        p.island_position = Some(spot);
                    }
                } else if !child.input(|i| i.pointer.primary_down()) {
                    state.offset = None;
                    state.preview = None;
                }
                let wheel = child.input(|i| i.raw_scroll_delta.y);
                if p.island_wheel && wheel != 0. && ui.rect_contains_pointer(rect) {
                    let base = state
                        .volume
                        .filter(|v| v.0.elapsed() < Duration::from_millis(300))
                        .map_or(vol, |v| v.1);
                    let next = (base + 0.02 * wheel.signum()).clamp(0., 1.);
                    a.set_volume("", next);
                    state.volume = Some((Instant::now(), next));
                    child.request_repaint_after(Duration::from_secs(1));
                }
                if let Some(view) = replacement {
                    crate::mod_ui::strip(
                        ui,
                        Rect::from_min_max(rect.min + vec2(23., 2.), rect.max - vec2(12., 2.)),
                        view,
                        manager,
                        m.playing,
                    );
                    return;
                }
                let volume = state
                    .volume
                    .filter(|t| t.0.elapsed() < Duration::from_secs(1));
                if let Some(old) = state.previous.as_ref() {
                    draw_track(
                        ui,
                        old,
                        rect.min - vec2(0., 4. * mix),
                        label_width,
                        enter * (1. - mix),
                        volume.is_some(),
                    );
                }
                if let Some(track) = state.track.as_ref() {
                    draw_track(
                        ui,
                        track,
                        rect.min + vec2(0., 5. * (1. - mix)),
                        label_width,
                        enter * mix,
                        volume.is_some(),
                    );
                }
                if let Some((_, v)) = volume {
                    line(
                        painter,
                        &format!("Громкость  {:.0}%", 100. * v),
                        rect.min + vec2(46., 15.),
                        label_width,
                        12.5,
                        PAPER,
                    );
                    let bar =
                        Rect::from_min_size(rect.min + vec2(46., 29.), vec2(label_width - 4., 3.));
                    painter.rect_filled(bar, 2, Color32::from_gray(62));
                    painter.rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * v, 3.)),
                        2,
                        BLUE,
                    );
                }
                let extra = enter * ((hover - 0.55) / 0.45).clamp(0., 1.);
                if extra > 0. {
                    let x = if clock_left {
                        prev_x - 42.
                    } else {
                        next_x + 42.
                    };
                    let text = if m.duration > 0. {
                        crate::media::time(m.position)
                    } else {
                        format!("{:.0}%", vol * 100.)
                    };
                    painter.text(
                        pos2(x, 22.),
                        Align2::CENTER_CENTER,
                        &text,
                        FontId::proportional(if text.len() > 5 { 10. } else { 12. }),
                        BLUE.gamma_multiply(extra),
                    );
                }
                if button(ui, "prev", prev_x, "\u{E892}", m.can_prev, false, extra) {
                    send(Command::Prev);
                }
                if button(
                    ui,
                    "play",
                    play_x,
                    if m.playing { "\u{E769}" } else { "\u{E768}" },
                    m.can_toggle,
                    true,
                    enter,
                ) {
                    send(Command::Toggle);
                }
                if button(ui, "next", next_x, "\u{E893}", m.can_next, false, enter) {
                    send(Command::Next);
                }
            });
    });
    ctx.data_mut(|d| d.insert_temp(key, state));
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_mask_removes_corners_and_releases_collapsed_margins() {
        use std::ptr::{null, null_mut};
        use windows_sys::{
            Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_POPUP},
            core::w,
        };
        // This thread owns just one hidden window. No NOVA process is needed.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                w!("STATIC"),
                w!("NOVA · Островок"),
                WS_POPUP,
                0,
                0,
                760,
                88,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            let mut mask = Silhouette::default();
            let query = CreateRectRgn(0, 0, 0, 0);
            for (x, width, dpi) in [
                (52., 276., 1.),
                (0., 380., 1.),
                (52., 276., 1.5),
                (104., 276., 2.),
            ] {
                let rect = Rect::from_min_size(pos2(x, 0.), vec2(width, 44.));
                assert!(mask.apply(rect, dpi));
                assert_eq!(hwnd, mask.window as HWND);
                assert_eq!(GetWindowRgn(hwnd, query), COMPLEXREGION);
                let (l, r, h) = (
                    (x * dpi) as i32,
                    ((x + width) * dpi) as i32,
                    (44. * dpi) as i32,
                );
                let mut b = RECT::default();
                GetRgnBox(query, &mut b);
                assert_eq!([b.left, b.top, b.right, b.bottom], [l, 0, r, h]);
                for (u, v) in [
                    (l, 0),
                    (r - 1, 0),
                    (l, h - 1),
                    (r - 1, h - 1),
                    (l - 1, h / 2),
                    (r, h / 2),
                ] {
                    assert_eq!(PtInRegion(query, u, v), 0);
                }
                assert_ne!(PtInRegion(query, (l + r) / 2, h / 2), 0);
            }
            DeleteObject(query);
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn disabled_motion_changes_immediately() {
        let mut hover = Hover::default();
        assert_eq!(hover.update(true, false), 1.);
        assert_eq!(hover.update(false, false), 0.);
    }
    #[test]
    fn follows_panel_if_display_disconnected() {
        let display = Display {
            name: "right".into(),
            work: Rect::from_min_max(pos2(1920., 0.), pos2(3840., 1040.)),
        };
        let missing = Spot {
            display: "left".into(),
            x: 0.,
            y: 1.,
        };
        assert_eq!(display.position(Some(&missing), 1.5), pos2(1782., 10.));
    }
    #[test]
    fn restores_on_left_monitor_and_clamps_to_work_area() {
        let display = Display {
            name: "left".into(),
            work: Rect::from_min_max(pos2(-1920., 0.), pos2(0., 1040.)),
        };
        let pin = display.pin(pos2(-1440., 520.));
        assert_eq!(display.position(Some(&pin), 1.), pos2(-1578., 498.));
        assert_eq!(
            display.position(Some(&display.pin(pos2(0., 1040.))), 1.),
            pos2(-276., 996.)
        );
    }
}

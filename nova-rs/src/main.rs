#![windows_subsystem = "windows"]
mod artwork;
mod audio;
mod board;
mod desktop;
mod dx;
mod favicon;
mod games;
mod gpu_demo;
mod gpu_layout;
mod gpu_local;
mod gpu_panels;
mod gpu_player;
mod gpu_tiles;
mod island;
mod library;
mod media;
mod metrics;
mod mod_package;
mod mod_ui;
mod mods;
mod native;
mod pilot;
mod prefs;
mod sound;
mod startup;
mod storage;
mod test_profile;
mod tray;
mod ui;
mod update;
mod widget_check;
mod widget_kit;
mod widget_lua;
mod widget_spec;
mod widget_view;
use eframe::egui::{self, *};
use games::Entry;
use media::Command as Cmd;
use prefs::{Prefs, Session};
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
use ui::*;

const W: f32 = 376.;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Page {
    Home,
    Sound,
    Games,
    Profiles,
    Settings,
    Search,
    Game,
    Devices,
    Duck,
    Player,
    Profile,
    Metrics,
}
use Page::*;
fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--check-widgets") {
        std::process::exit(widget_check::run(&args[2..]));
    }
    let arg = |k: &str| args.iter().any(|a| a == k);
    let check = arg("--check");
    let demo = arg("--gpu-demo");
    let mut preview = check || demo || arg("--preview");
    if !preview {
        if test_profile::enabled() && test_profile::old_running() {
            return;
        }
        if tray::existing() {
            return;
        }
        unsafe {
            use windows_sys::{
                Win32::{Foundation::CloseHandle, System::Threading::OpenMutexW},
                core::w,
            };
            let h = OpenMutexW(0x100000, 0, w!("Local\\Nova.Workstation.1"));
            if !h.is_null() {
                CloseHandle(h);
                if arg("--startup") {
                    return;
                }
                preview = true;
            }
        }
    }
    let desktop = !check && !arg("--classic");
    let hidden = arg("--startup") && !preview;
    if !preview && test_profile::enabled() && !test_profile::seed() {
        return;
    }
    let mut p = if demo {
        Prefs::default()
    } else {
        Prefs::read()
    };
    if check {
        p.small = false;
    }
    if preview {
        p.top = false;
    }
    let icon = ::image::load_from_memory(include_bytes!("../assets/nova.ico"))
        .unwrap()
        .into_rgba8();
    let mut vp = ViewportBuilder::default()
        .with_title(if preview {
            "NOVA · Просмотр"
        } else {
            "NOVA"
        })
        .with_inner_size([W, p.ideal()])
        .with_active(!hidden && !check && !preview)
        .with_taskbar(false)
        .with_transparent(true)
        .with_decorations(false)
        .with_resizable(false)
        .with_icon(IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_raw(),
        });
    if desktop {
        let size = if demo {
            [1440., 900.]
        } else if hidden {
            [8., 8.]
        } else {
            [640., 480.]
        };
        vp = vp
            .with_inner_size(size)
            .with_min_inner_size([8., 8.])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false);
    }
    if p.top {
        vp = vp.with_always_on_top()
    }
    if check || hidden || demo {
        vp = vp.with_position([-9200., -9200.])
    } else if let Some(pos) = (if desktop { p.desk_pos } else { p.pos }).filter(|xy| valid(*xy)) {
        vp = vp.with_position(pos);
    }
    if desktop && !arg("--opengl") {
        if dx::run(vp, p, preview, check, hidden).is_err() {
            // Windows can lose the composition device (driver restart, remote
            // desktop). Use the established GL path only once, in a fresh loop.
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe)
                    .args(args.iter().skip(1))
                    .arg("--opengl")
                    .spawn();
            }
        }
        return;
    }
    let opt = eframe::NativeOptions {
        viewport: vp,
        centered: desktop && !hidden && !demo && !p.desk_pos.is_some_and(valid),
        vsync: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "NOVA",
        opt,
        Box::new(move |cc| Ok(Box::new(Nova::new(&cc.egui_ctx, p, preview, check, hidden)))),
    ) {
        let _ = std::fs::write(std::env::temp_dir().join("nova-start.log"), e.to_string());
    }
}
fn valid(pos: [f32; 2]) -> bool {
    use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};
    unsafe {
        !MonitorFromPoint(
            POINT {
                x: pos[0] as i32 + 140,
                y: pos[1] as i32 + 16,
            },
            MONITOR_DEFAULTTONULL,
        )
        .is_null()
    }
}
struct Nova {
    mods: mods::Manager,
    mod_ui: mod_ui::UiState,
    host: Option<native::Host>,
    library_dirty: bool,
    desktop: bool,
    updates: update::Updater,
    reveal: bool,
    p: Prefs,
    old: Vec<u8>,
    save_at: Option<Instant>,
    page: Page,
    history: Vec<Page>,
    preview: bool,
    check: bool,
    hidden: bool,
    quit: bool,
    cmd: Receiver<u32>,
    audio: audio::Audio,
    s: audio::Snapshot,
    media: media::Media,
    m: media::Snapshot,
    cover: Option<TextureHandle>,
    artwork: artwork::Artwork,
    cover_id: u64,
    cover_tint: Option<Color32>,
    backdrop: Option<TextureHandle>,
    logo: TextureHandle,
    icons: HashMap<String, Option<TextureHandle>>,
    itx: mpsc::Sender<String>,
    irx: Receiver<(String, Option<Vec<u8>>)>,
    stats: Receiver<[i32; 3]>,
    series: Vec<[i32; 3]>,
    items: Vec<Entry>,
    rx: Receiver<Vec<Entry>>,
    tracker: games::Tracker,
    last: Instant,
    game: Option<(String, Instant)>,
    game_watch: library::Watch,
    session: Session,
    undo: Session,
    game_edit: Entry,
    q: String,
    focus: bool,
    name: String,
    profile: String,
    toast: Option<(String, Instant)>,
    timer: Option<Instant>,
    desk: board::Desk,
    boot: bool,
    qa: usize,
    waiting: bool,
    start: Instant,
    seek: Option<f64>,
    vol: Option<(String, f32, Instant)>,
    height: f32,
    base_pos: Option<[f32; 2]>,
}
fn scan(p: &Prefs) -> Receiver<Vec<Entry>> {
    let extra: Vec<_> = p.games.iter().chain(&p.shortcuts).cloned().collect();
    let custom = p.games.clone();
    let rules = p.game_rules.clone();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut items = games::discover(&extra);
        for e in &mut items {
            if e.key.starts_with("app:") {
                e.game = custom.contains(&e.path)
                    || custom.contains(&e.id)
                    || rules.contains_key(&e.key);
            }
        }
        let _ = tx.send(items);
    });
    rx
}

impl Nova {
    fn new(c: &Context, p: Prefs, preview: bool, check: bool, hidden: bool) -> Self {
        setup(c);
        let (tx, stats) = mpsc::channel();
        thread::spawn(move || {
            let mut stats = metrics::Metrics::new();
            while tx.send(stats.read()).is_ok() {
                thread::sleep(Duration::from_secs(1))
            }
        });
        let (itx, rx) = mpsc::channel::<String>();
        let (tx, irx) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(k) = rx.recv() {
                let ic = games::icon(&k);
                if tx.send((k, ic)).is_err() {
                    break;
                }
            }
        });
        let audio = audio::Audio::new();
        let cmd = if preview {
            mpsc::channel().1
        } else {
            p.duck(&audio);
            tray::start(c.clone(), p.hotkey)
        };
        let now = Instant::now();
        Self {
            mods: mods::Manager::new(
                if preview {
                    std::env::temp_dir().join(format!("nova-demo-{}", std::process::id()))
                } else {
                    native::folder().join("Workshop")
                },
                preview || std::env::args().any(|s| s == "--safe-mode" || s == "--classic"),
            ),
            mod_ui: mod_ui::UiState::new(!preview && std::env::args().any(|s| s == "--workshop")),
            host: None,
            updates: Default::default(),
            reveal: false,
            library_dirty: true,
            desktop: !check && !std::env::args().any(|a| a == "--classic"),
            rx: scan(&p),
            // First tick also seeds a backup on upgrade or repairs a missing primary.
            old: Vec::new(),
            height: p.ideal(),
            base_pos: if check || std::env::args().any(|a| a == "--classic") {
                p.pos
            } else {
                p.desk_pos
            },
            p,
            save_at: None,
            page: Home,
            history: vec![],
            preview,
            check,
            hidden,
            quit: false,
            cmd,
            audio,
            s: Default::default(),
            media: media::Media::new(),
            m: Default::default(),
            cover: None,
            artwork: Default::default(),
            cover_id: 0,
            cover_tint: None,
            backdrop: None,
            logo: load(c, "logo", include_bytes!("../assets/nova.ico"))
                .unwrap()
                .0,
            icons: HashMap::new(),
            itx,
            irx,
            stats,
            series: vec![],
            items: vec![],
            tracker: Default::default(),
            last: now,
            game: None,
            game_watch: Default::default(),
            session: Default::default(),
            undo: Default::default(),
            game_edit: Default::default(),
            q: String::new(),
            focus: false,
            name: String::new(),
            profile: String::new(),
            toast: None,
            timer: None,
            desk: Default::default(),
            boot: startup::enabled(),
            qa: 0,
            waiting: false,
            start: now,
            seek: None,
            vol: None,
        }
    }
    fn note(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), Instant::now()))
    }
    fn live(&mut self) -> bool {
        if self.preview {
            self.note("Просмотр · управление отключено");
            false
        } else {
            true
        }
    }
    fn send(&mut self, cmd: Cmd) {
        if self.live() {
            self.media.send(cmd)
        }
    }
    fn go(&mut self, k: Page) {
        if k == self.page {
            return;
        }
        if matches!(k, Home | Sound | Games | Profiles) {
            self.history.clear()
        } else {
            self.history.push(self.page)
        }
        self.page = k;
        self.q.clear();
        self.focus = k == Search;
        self.desk.reset();
    }
    fn back(&mut self) {
        self.page = self.history.pop().unwrap_or(Home);
        self.q.clear();
        self.focus = false;
    }
    fn display(&mut self, c: &Context, on: bool) {
        if !on && self.preview {
            self.quit = true;
            return;
        }
        if !on && !self.hidden {
            self.remember(c)
        }
        if !on {
            self.desk.reset()
        }
        self.hidden = !on;
        if self.desktop && (!on || c.input(|i| i.viewport().minimized.unwrap_or(false))) {
            c.send_viewport_cmd(ViewportCommand::Minimized(false));
            c.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        if on && self.desktop {
            c.send_viewport_cmd(ViewportCommand::Focus)
        } else if on {
            let pos = self.base_pos.filter(|p| valid(*p)).unwrap_or([72., 72.]);
            c.send_viewport_cmd(ViewportCommand::OuterPosition(pos.into()));
            c.send_viewport_cmd(ViewportCommand::Focus)
        } else {
            c.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(-9200., -9200.)))
        }
    }
    fn remember(&mut self, c: &Context) {
        if let Some(r) = c.input(|i| i.viewport().outer_rect) {
            let pos = [r.min.x, r.min.y];
            if valid(pos)
                && !c.input(|i| {
                    i.viewport().maximized.unwrap_or(false)
                        || i.viewport().minimized.unwrap_or(false)
                })
            {
                self.base_pos = Some(pos);
                if self.desktop {
                    self.p.desk_pos = Some(pos);
                    if !c.input(|i| i.viewport().maximized.unwrap_or(false)) {
                        if let Some(rect) = c.input(|i| i.viewport().inner_rect) {
                            if rect.width() >= 360. && rect.height() >= 430. {
                                self.p.desk_size = Some([rect.width(), rect.height()]);
                            }
                        }
                    }
                } else {
                    self.p.pos = Some(pos);
                }
            }
        }
    }
    fn tick(&mut self, c: &Context) {
        self.audio.snapshot_into(&mut self.s);
        self.m = self.media.snapshot();
        if self.p.hd_art && (!self.hidden || self.p.island) {
            self.artwork.update(&mut self.m);
        }
        if self.hidden && !self.p.island {
            self.cover = None;
            self.backdrop = None;
            self.cover_id = 0;
            self.cover_tint = None;
            self.artwork = Default::default();
        } else if self.cover_id != self.m.cover_id || self.cover.is_none() && self.m.cover.is_some()
        {
            self.cover_id = self.m.cover_id;
            (self.cover, self.backdrop, self.cover_tint) = self
                .m
                .cover
                .as_ref()
                .and_then(|b| load(c, "cover", b))
                .map(|(t, k, tint)| (Some(t), Some(k), Some(tint)))
                .unwrap_or_default();
        }
        if let Ok(items) = self.rx.try_recv() {
            self.library_dirty = true;
            self.items = items
        }
        while let Ok((k, ic)) = self.irx.try_recv() {
            if !self.icons.contains_key(&k) {
                continue;
            }
            if let Some(v) = &ic {
                gpu_tiles::remember_tint(c, &k, v);
            }
            self.icons.insert(
                k,
                ic.filter(|v| v.len() == 64 * 64 * 4).map(|v| {
                    c.load_texture(
                        "app",
                        ColorImage::from_rgba_unmultiplied([64, 64], &v),
                        TextureOptions::LINEAR,
                    )
                }),
            );
        }
        while let Ok(stats) = self.stats.try_recv() {
            self.series.push(stats);
            if self.series.len() > 60 {
                self.series.remove(0);
            }
        }
        while let Ok(msg) = self.cmd.try_recv() {
            match msg {
                1 => self.display(c, self.hidden),
                2 => self.p.island = !self.p.island,
                3 | 6 | 7 => {
                    self.go(match msg {
                        3 => Search,
                        6 => Sound,
                        _ => Settings,
                    });
                    self.display(c, true)
                }
                9 => self.display(c, true),
                11 => {
                    self.mod_ui.pending = Some("workshop");
                    self.display(c, true)
                }
                12 => {
                    self.restore_mods();
                    self.display(c, true)
                }
                10 => {
                    if let Some(host) = self.host.as_mut() {
                        host.reveal_toolbar = true;
                    } else {
                        self.reveal = true;
                    }
                    self.display(c, true);
                }
                4 => self.toggle_game(),
                5 => self.quit = true,
                8 => self.note("Сочетание клавиш занято"),
                _ => {}
            }
        }
        if self.timer.is_some_and(|t| t <= Instant::now()) {
            self.timer = None;
            self.display(c, true);
            self.note("Время вышло · пора отдохнуть")
        }
        if self.last.elapsed().as_millis() > 950 && !self.preview {
            self.last = Instant::now();
            self.track()
        }
        if self.game.is_some() && !self.preview {
            self.session.apply_new(&self.audio, &self.s);
        }
        if !self.hidden {
            self.remember(c)
        }
        self.tick_mods(c);
        let local = self.host.as_ref().filter(|h| h.local.is_some());
        let show = (self.game.is_none() || !self.p.hide_in_games) && !self.mod_ui.has("shell");
        if self.p.island
            && !self.check
            && !self.preview
            && island::show(
                c,
                &mut self.p,
                |cmd| {
                    if let Some(h) = local {
                        h.control(cmd)
                    } else {
                        self.media.send(cmd)
                    }
                },
                local.and_then(|h| h.local.as_ref()).unwrap_or(&self.m),
                &self.audio,
                self.s.master,
                if let Some(h) = local {
                    h.art.as_ref()
                } else {
                    self.cover.as_ref()
                },
                show,
                self.mod_ui.views.get("island"),
                &mut self.mods,
            )
        {
            self.display(c, true)
        }
        if !self.preview {
            let now = serde_json::to_vec(&self.p).unwrap();
            if now != self.old {
                self.old = now;
                self.save_at = Some(Instant::now())
            }
            if self.save_at.is_some_and(|t| t.elapsed().as_millis() > 450) {
                self.save_at = None;
                if self.p.save().is_err() {
                    self.note("Не удалось сохранить настройки")
                }
            }
        }
    }
    fn qa(&mut self, c: &Context) {
        let steps = [
            ("home", Home),
            ("mini", Home),
            ("sound", Sound),
            ("games", Games),
            ("profiles", Profiles),
            ("settings", Settings),
            ("edit", Home),
            ("sizes", Home),
            ("player", Player),
            ("devices", Devices),
            ("pilot", Duck),
            ("game", Game),
            ("search", Search),
            ("stats", Metrics),
            ("profile", Profile),
        ];
        if self.qa >= steps.len() {
            self.quit = true;
            return;
        }
        if self.waiting
            && let Some(img) = c.input(|i| {
                i.events.iter().find_map(|e| {
                    if let Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            })
        {
            let bytes: Vec<_> = img
                .pixels
                .iter()
                .flat_map(|p| p.to_srgba_unmultiplied())
                .collect();
            let _ = ::image::save_buffer(
                format!("{}.png", steps[self.qa].0),
                &bytes,
                img.width() as u32,
                img.height() as u32,
                ::image::ColorType::Rgba8,
            );
            self.waiting = false;
            self.qa += 1;
            if self.qa == steps.len() {
                self.quit = true;
                return;
            }
            self.p.small = self.qa == 1;
            self.go(steps[self.qa].1);
            self.desk.reset();
            match steps[self.qa].0 {
                "edit" => self.desk.menu = Some(board::Menu::All),
                "sizes" => self.desk.menu = Some(board::Menu::One("music".into(), 75.)),
                _ => {}
            }
            if self.page == Profile {
                self.profile = self
                    .profiles()
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "Игры".into());
            }
            if self.page == Game {
                self.game_edit = self.items.first().cloned().unwrap_or_default()
            }
            self.start = Instant::now()
        } else if !self.waiting
            && self.start.elapsed().as_millis() > if self.qa == 0 { 3000 } else { 380 }
        {
            self.waiting = true;
            c.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        }
    }
}
impl eframe::App for Nova {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(4096).min(2048));
    }
    fn update(&mut self, c: &Context, frame: &mut eframe::Frame) {
        self.frame(c, frame)
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.shutdown()
    }
}
impl Nova {
    fn frame(&mut self, c: &Context, frame: &impl raw_window_handle::HasWindowHandle) {
        if self.desktop && self.host.is_none() && !self.hidden {
            match native::Host::new(frame, c.clone(), self.preview) {
                Ok(host) => self.host = Some(host),
                Err(e) => {
                    self.desktop = false;
                    self.note(format!("Ошибка отрисовки {e}"));
                    c.send_viewport_cmd(ViewportCommand::InnerSize(vec2(W, self.p.ideal())));
                }
            }
        }
        if !self.host.as_ref().is_some_and(|h| h.demo) {
            self.tick(c);
        }
        if !test_profile::enabled()
            && !self.preview
            && self.updates.tick(self.p.updates && !self.check)
        {
            self.note(self.updates.label.clone());
        }
        if let Some(mut host) = self.host.take() {
            host.reveal_toolbar |= std::mem::take(&mut self.reveal);
            host.pump(self, c);
            self.host = Some(host);
        }
        if c.input(|i| i.viewport().close_requested()) && !self.quit && !self.preview {
            c.send_viewport_cmd(ViewportCommand::CancelClose);
            self.display(c, false)
        }
        if !self.hidden && !self.desktop {
            if c.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
                self.go(Search)
            }
            if c.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                if self.desk.active() {
                    self.desk.reset()
                } else if self.page == Home {
                    self.display(c, false)
                } else {
                    self.back()
                }
            }
            let h = if self.page == Home {
                self.home_height()
            } else {
                510.
            };
            if self.height != h {
                self.height = h;
                c.send_viewport_cmd(ViewportCommand::InnerSize(vec2(W, h)))
            }
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(c, |ui| self.panel(ui));
            if self.check {
                self.qa(c)
            }
        }
        if self.quit {
            c.send_viewport_cmd(ViewportCommand::Close)
        }
        c.request_repaint_after(Duration::from_millis(if self.hidden && !self.p.island {
            500
        } else if self.desktop && !self.hidden && self.s.peak > 0.0001 {
            38
        } else if self.check {
            50
        } else {
            125
        }));
    }
    fn shutdown(&mut self) {
        if !self.preview {
            self.session.restore(&self.audio);
            let _ = self.p.save();
            tray::stop();
            if self.updates.restart || (self.quit && self.p.updates) {
                self.updates.install()
            }
        }
    }
}

#[cfg(test)]
mod interaction {
    use super::*;
    fn frame(n: &mut Nova, c: &Context, events: Vec<Event>) {
        let _ = c.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(W, 510.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default()
                    .frame(Frame::NONE)
                    .show(ctx, |ui| n.panel(ui));
            },
        );
    }
    fn gesture(n: &mut Nova, c: &Context, start: Pos2, end: Pos2) {
        let action = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(n, c, vec![Event::PointerMoved(start)]);
        frame(n, c, vec![action(start, true)]);
        if end != start {
            frame(n, c, vec![Event::PointerMoved(end)])
        }
        frame(n, c, vec![action(end, false)]);
        frame(n, c, vec![]);
    }

    fn panel() -> (Nova, Context) {
        let c = Context::default();
        let mut app = Nova::new(&c, Prefs::default(), true, false, false);
        frame(&mut app, &c, vec![]);
        (app, c)
    }
    #[test]
    fn direct_drag_and_undo() {
        let (mut app, c) = panel();
        gesture(&mut app, &c, pos2(8., 105.), pos2(8., 223.));
        assert_eq!(&app.p.board[..2], ["pilot", "music"]);
        assert_eq!(app.page, Home);
        assert!(!app.desk.active());
        let p = pos2(106., 21.);
        gesture(&mut app, &c, p, p);
        assert_eq!(&app.p.board[..2], ["music", "pilot"]);
    }
    #[test]
    fn direct_resize_in_both_modes() {
        let (mut app, c) = panel();
        gesture(&mut app, &c, pos2(363., 161.), pos2(363., 194.));
        assert_eq!(app.p.level("music"), 2);
        app.p.small = true;
        frame(&mut app, &c, vec![]);
        gesture(&mut app, &c, pos2(363., 119.), pos2(363., 161.));
        assert_eq!(app.p.level("music"), 1);
        app.p.small = false;
        assert_eq!(app.p.level("music"), 2);
    }
    #[test]
    fn quick_menu_does_not_change_scroll_or_require_done() {
        let (mut app, c) = panel();
        let p = pos2(9., 105.);
        gesture(&mut app, &c, p, p);
        assert!(app.desk.menu.is_some());
        let hide = pos2(228., 151.);
        gesture(&mut app, &c, hide, hide);
        assert!(!app.p.board.iter().any(|k| k == "music"));
        assert!(!app.desk.active());
        let open = pos2(158., 23.);
        gesture(&mut app, &c, open, open);
        assert!(app.desk.menu.is_some());
        let add = pos2(110., 99.);
        gesture(&mut app, &c, add, add);
        assert_eq!(app.p.board.last().unwrap(), "music");
        assert_eq!(app.page, Home);
    }
    #[test]
    fn pilot_direct_toggle_and_multiselect() {
        let (mut app, c) = panel();
        let on = pos2(338., 201.);
        gesture(&mut app, &c, on, on);
        assert!(app.p.sound.enabled);
        assert_eq!(app.page, Home);
        let ctl = pos2(111., 201.);
        gesture(&mut app, &c, ctl, ctl);
        assert_eq!(app.page, Duck);
        let extra = pos2(224., 347.);
        gesture(&mut app, &c, extra, extra);
        assert_eq!(app.p.sound.sources().len(), 2);
        let below = pos2(313., 385.);
        gesture(&mut app, &c, below, below);
        assert_eq!(app.p.sound.targets().len(), 2);
        let move_role = pos2(313., 347.);
        gesture(&mut app, &c, move_role, move_role);
        assert_eq!(app.p.sound.sources().len(), 1);
        assert_eq!(app.p.sound.targets().len(), 3);
        let next: Prefs = serde_json::from_slice(&serde_json::to_vec(&app.p).unwrap()).unwrap();
        assert_eq!(next.sound.targets(), app.p.sound.targets());
    }
    #[test]
    fn player_and_volume_gestures_keep_layout() {
        let (mut app, c) = panel();
        let old = app.p.board.clone();
        app.m.duration = 125.;
        app.m.can_seek = true;
        app.s.device_id = "headset".into();
        frame(&mut app, &c, vec![]);
        gesture(&mut app, &c, pos2(115., 153.), pos2(290., 155.));
        assert!(app.toast.is_some());
        app.toast = None;
        gesture(&mut app, &c, pos2(120., 283.), pos2(248., 284.));
        assert!(app.toast.is_some());
        assert_eq!(old, app.p.board);
        assert_eq!(app.page, Home)
    }
}

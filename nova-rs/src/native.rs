//! GPU workspace. Input and drawing are local. Only the native Win32 region receives clicks.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpu_layout::{Gesture, Layout as BoardLayout};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
fn string<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

pub(crate) fn dispatch(n: &mut Nova, c: &Context, cmd: &str, v: &Value) {
    let k = string(v, "key");
    let b = v["on"] == true;
    let val = v["value"].as_u64().unwrap_or_default();
    let app = n.items.iter().find(|e| e.id == k).cloned();
    match cmd {
        "play" => n.send(Cmd::Toggle),
        "next" => n.send(Cmd::Next),
        "prev" => n.send(Cmd::Prev),
        "seek" => {
            if let Some(sec) = v["value"].as_f64() {
                n.send(Cmd::Seek(sec.clamp(0., n.m.duration.max(0.))))
            }
        }
        "source" => n.send(Cmd::Select(v["value"].as_u64().map(|j| j as usize))),
        "shuffle" => n.send(Cmd::Shuffle),
        "repeat" => n.send(Cmd::Repeat),
        "sleep" => n.send(Cmd::Sleep(val.min(1440) as u32)),
        "hide" => n.display(c, false),
        "mini" => {
            n.p.island = true;
            n.display(c, false);
        }
        "volume" => n.audio.set_volume(k, val.min(100) as f32 / 100.),
        "mute" => n.audio.set_mute(k, b),
        "output" => n.audio.switch(k),
        "mixpin" => {
            if n.p.mix_pins.iter().any(|a| a == k) {
                n.p.mix_pins.retain(|a| a != k);
            } else {
                n.p.mix_pins.insert(0, k.into());
            }
        }
        "test" => {
            if n.p.sound.enabled
                && n.s
                    .apps
                    .iter()
                    .any(|a| n.p.sound.target(&a.app) && !a.muted && a.volume > 0.)
            {
                n.audio.test();
                n.note("Проверка · через 2 секунды звук вернётся, если нет разговора");
            } else {
                n.note("Выбери активное приложение для приглушения")
            }
        }
        "duck" => {
            let d = &mut n.p.sound;
            match k {
                "enabled" => d.enabled = b,
                "hold" => d.delay = val.clamp(10, 50) as u8,
                "release" => d.release_ms = val.clamp(100, 3000) as u32,
                "amount" => d.percent = val.min(100) as u8,
                "sources" | "targets" => {
                    let id = string(v, "app");
                    if !id.is_empty() {
                        d.select(id, k == "sources");
                    }
                }
                "pick" => {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Программа", &["exe"])
                        .pick_file()
                    {
                        if let Some(id) = path.file_stem() {
                            n.p.pilot_apps.insert(
                                id.to_string_lossy().to_lowercase(),
                                path.to_string_lossy().to_string(),
                            );
                        }
                    }
                }
                _ => {}
            }
            n.p.duck(&n.audio);
        }
        "profile" => n.apply_profile(k),
        "undo" => n.undo.restore(&n.audio),
        "save" => {
            if !k.trim().is_empty() && k.len() <= 1024 && k != "off" {
                if let Ok(mut mix) = serde_json::from_value::<prefs::Mix>(v["mix"].clone()) {
                    mix.retain(|id, x| {
                        x.volume.is_finite()
                            && (id.is_empty()
                                || n.s.apps.iter().any(|a| a.key == *id)
                                || n.p
                                    .sound
                                    .profiles
                                    .get(k)
                                    .is_some_and(|p| p.contains_key(id)))
                    });
                    for level in mix.values_mut() {
                        level.volume = level.volume.clamp(0., 1.);
                    }
                    if !mix.is_empty() {
                        n.p.sound.profiles.insert(k.to_owned(), mix);
                        n.note("Профиль сохранён");
                    }
                }
            }
        }
        "delete" => {
            n.p.sound.profiles.remove(k);
            for r in n.p.game_rules.values_mut() {
                if r.profile == k {
                    r.profile = "off".into();
                }
            }
        }
        "run" => {
            if let Some(e) = app {
                n.launch_app(&e)
            } else if let Some((_, _, target)) = TOOLS.iter().find(|t| t.0 == k) {
                if !open_target(target) {
                    n.note("Не удалось открыть приложение")
                }
            } else if let Some(url) = n.p.sites.get(k) {
                if !open_site(url) {
                    n.note("Не удалось открыть ссылку")
                }
            }
        }
        "order" => {
            let target = string(v, "target");
            let index = |id: &str| {
                n.p.pins.iter().position(|p| {
                    p == id
                        || n.items
                            .iter()
                            .any(|e| e.id == id && e.path.eq_ignore_ascii_case(p))
                })
            };
            if let (Some(i), Some(j)) = (index(k), index(target)) {
                let pin = n.p.pins.remove(i);
                n.p.pins.insert(j, pin);
            }
        }
        "pin" => {
            if let Some(e) = app {
                if library::contains(&n.p.pins, &e) {
                    n.p.pins.retain(|p| {
                        !n.items.iter().any(|alias| {
                            alias.identity == e.identity
                                && (alias.id.eq_ignore_ascii_case(p)
                                    || alias.path.eq_ignore_ascii_case(p))
                        })
                    });
                    n.note("Убрано из быстрого запуска");
                } else {
                    n.pin_app(&e)
                }
            } else if n.p.sites.contains_key(k) || TOOLS.iter().any(|t| t.0 == k) {
                if n.p.pins.iter().any(|a| a == k) {
                    n.p.pins.retain(|a| a != k)
                } else {
                    n.p.pins.insert(0, k.into())
                }
            }
        }
        "addsite" => {
            let url = string(v, "url");
            if valid_site(url) && !k.trim().is_empty() {
                let id = format!("site:{}", k.trim());
                n.p.sites.insert(id.clone(), url.into());
                n.p.pins.retain(|a| a != &id);
                n.p.pins.insert(0, id);
            } else {
                n.note("Укажи название и адрес https://…")
            }
        }
        "removeSite" => {
            n.p.sites.remove(k);
            n.p.pins.retain(|a| a != k);
        }
        "pick" => n.pick_app(b),
        "rescan" => {
            n.rx = scan(&n.p);
            n.note("Обновляем библиотеку");
        }
        "manual" => n.toggle_game(),
        "rule" => {
            if let Some(e) = app {
                if !library::contains(&n.p.games, &e) {
                    n.p.games.push(e.id);
                }
                let rule = n.p.game_rules.entry(e.key).or_default();
                if let Some(enabled) = v["on"].as_bool() {
                    rule.enabled = enabled;
                }
                if let Some(p) = v["profile"].as_str() {
                    rule.profile = p.into();
                }
                if let Some(proc_name) = v["process"].as_str() {
                    rule.process_name = proc_name.trim().into();
                }
            }
        }
        "taskmgr" => {
            let _ = std::process::Command::new("taskmgr.exe").spawn();
        }
        "checkUpdate" => n.updates.check(),
        "installUpdate" if n.updates.ready() => {
            n.updates.restart = true;
            n.quit = true;
        }
        "setting" => match k {
            "island" => n.p.island = b,
            "follow" => n.p.island_position = None,
            "wheel" => n.p.island_wheel = b,
            "hide" => n.p.hide_in_games = b,
            "art" => n.p.hd_art = b,
            "motion" => n.p.motion = b,
            "updates" => n.p.updates = b,
            "auto" => n.p.auto_games = b,
            "mix" => n.p.game_mix = b,
            "hotkey" => {
                n.p.hotkey = val.min(2) as u8;
                n.note("Сочетание изменится при следующем запуске");
            }
            "startup" => {
                if let Err(e) = startup::set(b) {
                    n.note(e)
                }
                n.boot = startup::enabled();
            }
            "top" => {
                n.p.top = b;
                c.send_viewport_cmd(ViewportCommand::WindowLevel(if b {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                }))
            }
            _ => {}
        },
        "quit" => n.quit = true,
        _ => {}
    }
}
pub(crate) const TOOLS: [(&str, &str, &str); 5] = [
    ("explorer", "Проводник", "explorer.exe"),
    ("calc", "Калькулятор", "calc.exe"),
    ("screen", "Фрагмент экрана", "ms-screenclip:"),
    ("notes", "Блокнот", "notepad.exe"),
    ("bluetooth", "Bluetooth", "ms-settings:bluetooth"),
];
pub(crate) fn valid_site(url: &str) -> bool {
    url.len() < 2048
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
        && url
            .parse::<url::Url>()
            .ok()
            .and_then(|u| u.host_str().map(|h| !h.is_empty()))
            == Some(true)
}
fn open_site(url: &str) -> bool {
    if !valid_site(url) {
        return false;
    }
    open_target(url)
}
pub(crate) fn open_target(url: &str) -> bool {
    use windows_sys::{Win32::UI::Shell::ShellExecuteW, core::w};
    let url: Vec<_> = url.encode_utf16().chain([0]).collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("open"),
            url.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) as usize
            > 32
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn only_web_links() {
        assert!(super::valid_site("https://example.com/q?a=1"));
        for u in [
            "file:///C:/x",
            "shell:AppsFolder",
            "https://",
            "javascript:alert(1)",
            "https://a.com\" x",
        ] {
            assert!(!super::valid_site(u))
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Deck {
    pub toolbar: bool,
    pub grid: bool,
    pub lock: bool,
    pub snap: bool,
    pub step: i32,
    pub game: String,
    pub theme: i32,
    pub fold: bool,
    pub layout: BoardLayout,
    pub narrow: BoardLayout,
    #[serde(skip)]
    pub kit: widget_kit::Kit,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub widget_values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, i32>>,
    pub panel_pos: Option<[f32; 2]>,
    #[serde(skip)]
    pub forms: gpu_panels::Forms,
    #[serde(skip)]
    pub ac: Color32,
    #[serde(skip)]
    pub plate: Color32,
    #[serde(skip)]
    pub ink: Color32,
    #[serde(skip)]
    pub base: Color32,
    #[serde(skip)]
    pub edit: bool,
    #[serde(skip)]
    pub joined: bool,
    #[serde(skip)]
    pub wave: Vec<f32>,
    #[serde(skip)]
    pub page: String,
    #[serde(skip)]
    pub files: Vec<PathBuf>,
    #[serde(skip)]
    pub current: Option<usize>,
    #[serde(skip)]
    pub shortcut: Option<String>,
    #[serde(skip)]
    pub stack: Vec<String>,
    #[serde(skip)]
    pub undo: Vec<BoardLayout>,
    #[serde(skip)]
    pub redo: Vec<BoardLayout>,
    #[serde(skip)]
    pub gesture: Option<Gesture>,
    #[serde(skip)]
    pub focus: String,
    #[serde(skip)]
    pub menu: Option<(Pos2, String)>,
    #[serde(skip)]
    pub screen: Vec2,
    #[serde(skip)]
    pub compact: bool,
    #[serde(skip)]
    pub focus_panel: bool,
    #[serde(skip)]
    pub offset: f32,
    #[serde(skip)]
    pub panel_h: f32,
    #[serde(skip)]
    pub anchor: Option<Rect>,
    #[serde(skip)]
    monitor: bool,
    #[serde(skip)]
    album: Option<u64>,
    #[serde(skip)]
    tint: Option<Color32>,
    #[serde(skip)]
    overrides: Option<(u64, TextureHandle, TextureHandle, Color32)>,
    #[serde(skip)]
    sites: favicon::Cache,
    #[serde(skip)]
    pub player: gpu_local::Player,
}
pub(crate) fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(
        if test_profile::enabled() {
            "NOVA-10-Test"
        } else {
            "NOVA"
        },
    )
}
fn config() -> PathBuf {
    folder().join("desktop-v9.json")
}
fn rgb24(v: u32) -> Color32 {
    rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let c = |i: usize| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8;
    rgb(c(0), c(1), c(2))
}
pub(super) fn dominant(original: &::image::DynamicImage) -> Color32 {
    let im = original.thumbnail_exact(44, 44).into_rgba8();
    let mut bins = [[0f32; 4]; 24];
    for p in im.pixels() {
        let [r, g, b, a] = p.0.map(|x| x as f32);
        let v = r.max(g).max(b);
        let s = v - r.min(g).min(b);
        if s < 20. || v < 42. || a < 120. {
            continue;
        }
        let idx = (((1.732 * (g - b)).atan2(2. * r - g - b) / std::f32::consts::PI + 1.) * 12.)
            as usize
            % 24;
        let w = s * s;
        for (acc, n) in bins[idx].iter_mut().zip([1., r, g, b]) {
            *acc += w * n
        }
    }
    let [w, r, g, b] = *bins.iter().max_by_key(|x| x[0] as u64).unwrap();
    if w > 0. {
        rgb((r / w) as u8, (g / w) as u8, (b / w) as u8)
    } else {
        rgb24(0xacbed1)
    }
}
impl Deck {
    pub fn open(&mut self, key: &str) {
        if self.page != key {
            if !self.page.is_empty() {
                if self.stack.len() >= 12 {
                    self.stack.remove(0);
                }
                self.stack.push(std::mem::take(&mut self.page))
            }
            self.page = key.into();
            self.focus_panel = true;
        }
        self.menu = None;
    }
    pub fn close(&mut self) {
        self.stack.clear();
        self.page.clear();
        self.menu = None;
    }
    pub fn back(&mut self) {
        self.page = self.stack.pop().unwrap_or_default();
        self.focus_panel = true;
    }
    pub fn icon(&mut self, n: &mut Nova, key: &str) -> Option<TextureHandle> {
        if let Some(url) = n.p.sites.get(key) {
            self.sites.request(url);
            if !n.icons.contains_key(key) {
                if let Some(s) = self.sites.get(url) {
                    let ctx = self.player.context.as_ref()?;
                    let texture = STANDARD
                        .decode(s)
                        .ok()
                        .and_then(|b| ::image::load_from_memory(&b).ok())
                        .map(|im| {
                            let im = im.to_rgba8();
                            ctx.load_texture(
                                "site",
                                ColorImage::from_rgba_unmultiplied(
                                    [im.width() as _, im.height() as _],
                                    &im,
                                ),
                                TextureOptions::LINEAR,
                            )
                        });
                    n.icons.insert(key.into(), texture);
                }
            }
            return n.icons.get(key).cloned().flatten();
        }
        let path = n
            .items
            .iter()
            .find(|e| e.id == key)
            .map(|e| e.path.as_str())
            .unwrap_or(key);
        if !n.icons.contains_key(path) && !TOOLS.iter().any(|t| t.0 == key) {
            n.icons.insert(path.to_owned(), None);
            let _ = n.itx.send(path.to_owned());
        }
        n.icons.get(path).cloned().flatten()
    }
    fn palette(&mut self, m: &media::Snapshot, tint: Option<Color32>) {
        if self.album != Some(m.cover_id) {
            self.album = Some(m.cover_id);
            self.tint = tint;
            self.overrides = None;
        }
        let pick = self.overrides.as_ref().map(|x| x.3).or(self.tint);
        let (ac, d, k) = if let Some(hue) = pick.filter(|_| self.theme < 0) {
            (
                mix(hue, Color32::WHITE, 0.54),
                mix(hue, rgb24(0x0c0d11), 0.91),
                mix(hue, rgb24(0x17151e), 0.69),
            )
        } else {
            let (_, a, d, k, _) = gpu_panels::PALETTES[self.theme.clamp(0, 11) as usize];
            (rgb24(a), rgb24(d), rgb24(k))
        };
        self.ac = ac;
        self.ink = d;
        self.base = mix(d, rgb24(0x0e0e12), 0.42);
        self.plate = mix(d, k, 0.42)
    }
    pub fn cmd(&mut self, n: &mut Nova, ui: &Ui, cmd: &str, v: Value) {
        if cmd == "monitor" {
            self.monitor = true;
            return;
        }
        if cmd == "photo" {
            if let Some(file) = rfd::FileDialog::new()
                .add_filter("Обложка", &["png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                if let Some((a, b, col)) = std::fs::File::open(file).ok().and_then(|file| {
                    use std::io::Read;
                    let len = file.metadata().ok()?.len();
                    if len >= 32 * 1024 * 1024 {
                        return None;
                    }
                    let mut data = Vec::with_capacity(len as usize);
                    file.take(len).read_to_end(&mut data).ok()?;
                    load(ui.ctx(), "photo", &data)
                }) {
                    self.overrides = Some((n.m.cover_id, a, b, col));
                    self.theme = -1;
                    self.close()
                } else {
                    n.note("Не удалось открыть обложку")
                }
            }
            return;
        }
        if n.preview && !matches!(cmd, "pin" | "order" | "removeSite" | "rule" | "mixpin") {
            if cmd == "hide" || cmd == "quit" {
                n.quit = true
            } else {
                n.note("Просмотр · системные изменения отключены")
            }
            return;
        }
        if self.local_command(n, cmd, &v) {
            return;
        }
        if cmd == "addsite" {
            n.icons
                .remove(&format!("site:{}", string(&v, "key").trim()));
        }
        if cmd == "hide" || cmd == "mini" {
            self.close()
        }
        dispatch(n, ui.ctx(), cmd, &v)
    }
}
pub struct Host {
    pub demo: bool,
    demo_set: bool,
    surface: desktop::Surface,
    pub reveal_toolbar: bool,
    pub local: Option<media::Snapshot>,
    pub art: Option<TextureHandle>,
    d: Deck,
    shape: Value,
    last: Vec<u8>,
    save_at: Option<Instant>,
    preview: bool,
    tx: mpsc::Sender<Cmd>,
    rx: Receiver<Cmd>,
}
impl Host {
    pub fn new(
        f: &impl raw_window_handle::HasWindowHandle,
        c: Context,
        preview: bool,
    ) -> Result<Self, String> {
        let demo = preview && std::env::args().any(|a| a == "--gpu-demo");
        let mut d = if demo {
            Deck::default()
        } else {
            storage::read::<Deck>(&config()).unwrap_or_else(|| gpu_layout::migrate(&folder()))
        };
        d.kit = widget_kit::Kit::builtins();
        if !demo && !std::env::args().any(|s| s == "--safe-mode") {
            d.kit.reload(&widget_kit::dir());
        }
        d.player.context = Some(c);
        let (tx, rx) = mpsc::channel();
        Ok(Self {
            demo,
            demo_set: false,
            surface: desktop::Surface::new(f),
            reveal_toolbar: false,
            local: None,
            art: None,
            d,
            shape: Value::Null,
            last: vec![],
            save_at: None,
            preview,
            tx,
            rx,
        })
    }
    pub fn control(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }
    fn save(&mut self) {
        if self.preview || self.last.is_empty() {
            return;
        }
        if storage::save::<Deck>(&config(), &self.last).is_ok() {
            self.save_at = None
        } else {
            self.save_at = Some(Instant::now());
        }
    }
    pub(super) fn can_sleep(&self) -> bool {
        self.d.overrides.is_none() && self.d.current.is_none()
    }
    pub fn pump(&mut self, n: &mut Nova, c: &Context) {
        if !self.demo {
            self.surface.fit(!n.hidden, n.p.screen, false);
        }
        let d = &mut self.d;
        while let Ok(cmd) = self.rx.try_recv() {
            d.local_control(n, cmd)
        }
        if !self.demo {
            self.local = d.local_tick(n);
        } else if !self.demo_set {
            gpu_demo::setup(n, d);
            self.demo_set = true;
        }
        if self.reveal_toolbar {
            d.toolbar = true;
            self.reveal_toolbar = false;
        }
        if n.hidden {
            d.menu = None;
            d.shortcut = None;
            if self.can_sleep() {
                self.art = None;
            }
            self.surface.trim(8, 8);
            self.surface.draw_grid(false);
            self.shape = Value::Null;
            if self.save_at.is_some() {
                self.save()
            }
            return;
        }
        if n.page != Home {
            d.open(match n.page {
                Search => "launch",
                Sound | Devices => "audio",
                Profiles | Profile => "profiles",
                Games | Game => "games",
                Duck => "duck",
                Player => "queue",
                Metrics => "system",
                _ => "settings",
            });
            n.page = Home;
        }
        if let Some(page) = n.mod_ui.pending.take() {
            d.close();
            if !page.is_empty() {
                d.open(page);
            }
        }
        if let Some(local) = &self.local {
            n.m = local.clone();
        }
        // Keep only used launchers after scrolling a large app library.
        if d.page.is_empty() && n.icons.len() > 64 {
            let pinned = gpu_tiles::launchers(n);
            n.icons.retain(|key, _| {
                pinned.iter().any(|(id, _)| {
                    id == key
                        || n.items
                            .iter()
                            .any(|entry| entry.id == *id && entry.path == *key)
                }) || n.items.iter().any(|e| e.path == *key && e.key == d.game)
            });
        }
        d.sites.poll(|v| STANDARD.encode(v));
        d.palette(
            &n.m,
            if self.local.is_some() {
                None
            } else {
                n.cover_tint
            },
        );
        let saved = (n.cover.take(), n.backdrop.take());
        if let Some((_, a, b, _)) = d.overrides.as_ref() {
            n.cover = Some(a.clone());
            n.backdrop = Some(b.clone())
        } else if d.current.is_none() {
            n.cover = saved.0.clone();
            n.backdrop = saved.1.clone();
        }
        self.art = if d.current.is_some() {
            n.cover
                .clone()
                .or_else(|| gpu_player::landscape(c, d.current))
        } else {
            None
        };
        let mut rects = vec![];
        CentralPanel::default().frame(Frame::NONE).show(c, |ui| {
            if self.demo {
                gpu_demo::frame(n, d, c);
            }
            let bounds = if self.demo {
                ui.max_rect()
            } else {
                Rect::from_min_size(Pos2::ZERO, self.surface.bounds(c.pixels_per_point()).into())
            };
            if d.menu.is_some() && !self.demo {
                if self.surface.outside_press() {
                    d.menu = None;
                    d.shortcut = None;
                } else {
                    c.request_repaint_after(Duration::from_millis(16));
                }
            }
            d.frame(ui, n, bounds, &mut rects);
        });
        (n.cover, n.backdrop) = saved;
        if self.demo {
            return;
        }
        if d.monitor {
            d.monitor = false;
            n.p.screen = (n.p.screen + 1) % self.surface.count.max(1);
            self.surface.fit(true, n.p.screen, true);
            n.note(format!(
                "Монитор {} из {}",
                n.p.screen + 1,
                self.surface.count
            ));
        }
        let scale = c.pixels_per_point();
        if (!d.toolbar || n.mod_ui.has("shell"))
            && d.page.is_empty()
            && d.menu.is_none()
            && n.toast.is_none()
        {
            let (w, h) = rects.iter().fold((8_f32, 8_f32), |(w, h), r: &[f32; 5]| {
                (w.max(r[2]), h.max(r[3]))
            });
            self.surface
                .trim((w * scale).ceil() as i32 + 1, (h * scale).ceil() as i32 + 1)
        } else {
            self.surface.trim(i32::MAX, i32::MAX)
        }
        let grid = if !n.mod_ui.has("shell") && d.toolbar && d.grid {
            d.step
        } else {
            0
        };
        let shape = json!({"scale":scale,"grid":grid,"rects":rects});
        if self.shape != shape {
            self.surface.shape(&shape);
            self.shape = shape;
        }
        self.surface.draw_grid(!n.hidden);
        if !self.preview && d.gesture.is_none() && !c.input(|i| i.pointer.any_down()) {
            let bytes = serde_json::to_vec(d).unwrap_or_default();
            if bytes != self.last {
                self.last = bytes;
                self.save_at = Some(Instant::now())
            }
            if self.save_at.is_some_and(|t| t.elapsed().as_millis() > 400) {
                self.save()
            }
        }
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        if self.save_at.is_some() {
            self.save()
        }
    }
}

//! The only document with access to IPC is the embedded NOVA workspace.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::borrow::Cow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, ICoreWebView2_19,
};
use windows::core::{HSTRING, Interface};
use wry::WebViewExtWindows;
use wry::{WebContext, WebView, WebViewBuilder};
const URL: &str = "http://nova.localhost/";
const CSP: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; media-src 'self' data: blob:; font-src data:; base-uri 'none'; form-action 'none'; frame-src 'none'";
pub struct Host {
    view: WebView,
    surface: desktop::Surface,
    _context: WebContext,
    rx: Receiver<String>,
    ready: bool,
    pub reveal_toolbar: bool,
    last: Instant,
    meter_at: Instant,
    last_state: Value,
    audible: bool,
    sites: favicon::Cache,
    cover: Option<u64>,
    library: String,
    icons: HashMap<String, String>,
    icons_sent: usize,
    pub local: Option<media::Snapshot>,
    pub art: Option<TextureHandle>,
}
fn document() -> Vec<u8> {
    include_str!("../web/index.html")
        .replace(
            "/*STYLES*/",
            concat!(
                include_str!("../web/base.css"),
                "\n",
                include_str!("../web/native.css")
            ),
        )
        .replace(
            "/*CODE*/",
            concat!(
                include_str!("../web/assets.js"),
                "\n",
                include_str!("../web/shared.js"),
                "\n",
                include_str!("../web/native.js"),
                "\n",
                include_str!("../web/panels.js"),
                "\n",
                include_str!("../web/grid.js"),
                "\n",
                include_str!("../web/layout.js"),
                "\n",
                include_str!("../web/desktop.js"),
                "\npost('ready');"
            ),
        )
        .into_bytes()
}
fn data(bytes: &[u8]) -> String {
    format!(
        "data:image/{};base64,{}",
        if bytes.starts_with(b"\x89PNG") {
            "png"
        } else if bytes.starts_with(b"RIFF") {
            "webp"
        } else {
            "jpeg"
        },
        STANDARD.encode(bytes)
    )
}
impl Host {
    pub fn new(f: &eframe::Frame, c: Context, preview: bool) -> wry::Result<Self> {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
            .join("NOVA")
            .join(if preview { "Preview8" } else { "WebView8" });

        let mut ctx = WebContext::new(Some(dir));
        let (tx, rx) = mpsc::channel();
        let view = WebViewBuilder::new_with_web_context(&mut ctx)
            .with_custom_protocol("nova".into(), |_, req| {
                let wav: Option<&'static [u8]> = match req.uri().path() {
                    "/0.wav" => Some(include_bytes!("../web/0.wav")),
                    "/1.wav" => Some(include_bytes!("../web/1.wav")),
                    "/2.wav" => Some(include_bytes!("../web/2.wav")),
                    "/3.wav" => Some(include_bytes!("../web/3.wav")),
                    _ => None,
                };
                if let Some(bytes) = wav {
                    return wry::http::Response::builder()
                        .header("Content-Type", "audio/wav")
                        .header("Content-Length", bytes.len())
                        .body(Cow::Borrowed(bytes))
                        .unwrap();
                }
                let ok = req.uri().path() == "/";
                wry::http::Response::builder()
                    .status(if ok { 200 } else { 404 })
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Content-Security-Policy", CSP)
                    .header("Cache-Control", "no-store")
                    .body(Cow::Owned(if ok { document() } else { vec![] }))
                    .unwrap()
            })
            .with_navigation_handler(|s| s == URL)
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_devtools(false)
            .with_transparent(true)
            .with_ipc_handler(move |req| {
                if req.body().len() < 524288 {
                    let _ = tx.send(req.into_body());
                    c.request_repaint();
                }
            })
            .with_url(URL)
            .build(f)?;
        if let Ok(core) = view.webview().cast::<ICoreWebView2_19>() {
            unsafe {
                let _ = core.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
        }
        Ok(Self {
            view,
            surface: desktop::Surface::new(f),
            _context: ctx,
            rx,
            ready: false,
            reveal_toolbar: false,
            last: Instant::now(),
            meter_at: Instant::now(),
            last_state: Value::Null,
            audible: false,
            sites: Default::default(),
            cover: None,
            library: String::new(),
            icons: HashMap::new(),
            icons_sent: 0,
            local: None,
            art: None,
        })
    }
    fn emit(&self, kind: &str, obj: Value) {
        let message = serde_json::to_string(&(kind, obj)).unwrap();
        unsafe {
            let _ = self
                .view
                .webview()
                .PostWebMessageAsJson(&HSTRING::from(message));
        }
    }
    pub fn control(&self, cmd: Cmd) {
        self.emit(
            "control",
            json!(match cmd {
                Cmd::Next => "next",
                Cmd::Prev => "prev",
                _ => "play",
            }),
        );
    }
    pub fn icon(&mut self, path: &str, pixels: Option<Vec<u8>>) {
        let Some(img) = pixels.and_then(|v| ::image::RgbaImage::from_raw(64, 64, v)) else {
            return;
        };
        let mut dst = std::io::Cursor::new(Vec::new());
        if img.write_to(&mut dst, ::image::ImageFormat::Png).is_ok() {
            self.icons.insert(path.into(), data(dst.get_ref()));
        }
    }
    fn publish_library(&mut self, n: &mut Nova) {
        let mut preferred = HashMap::new();
        let rank = |e: &Entry| {
            (
                n.p.pins
                    .iter()
                    .position(|k| k.eq_ignore_ascii_case(&e.id) || k.eq_ignore_ascii_case(&e.path))
                    .unwrap_or(usize::MAX),
                !e.game,
                !n.p.game_rules.contains_key(&e.key),
            )
        };
        for e in &n.items {
            let best = preferred.entry(&e.identity).or_insert(e);
            if rank(e) < rank(best) {
                *best = e;
            }
        }
        let mut items:Vec<_>=n.items.iter().filter(|e|preferred[&e.identity].id==e.id).map(|e|{
            let pin=n.p.pins.iter().position(|k|k.eq_ignore_ascii_case(&e.id)||k.eq_ignore_ascii_case(&e.path));
            if (pin.is_some()||e.game||library::contains(&n.p.games,e)||n.items.iter().take(6).any(|a|a.id==e.id)) && !n.icons.contains_key(&e.path){
                n.icons.insert(e.path.clone(),None); let _=n.itx.send(e.path.clone());
            }
            let r=n.p.game_rules.get(&e.key).cloned().unwrap_or_default();
            json!({"id":e.id,"key":e.key,"name":e.name,"game":e.game||library::contains(&n.p.games,e),"pin":pin,"profile":r.profile,"enabled":r.enabled,"process":if r.process_name.is_empty(){&e.process}else{&r.process_name},"steam":!e.steam_id.is_empty()})
        }).collect();
        for (id, name, _) in TOOLS {
            items.push(
                json!({"id":id,"name":name,"tool":true,"pin":n.p.pins.iter().position(|v|v==id)}),
            );
        }
        if !n.preview {
            for url in n.p.sites.values() {
                self.sites.request(url)
            }
        }
        let state = json!({"items":items,"sites":n.p.sites,"pins":n.p.pins});
        let s = state.to_string();
        if self.library != s {
            self.library = s;
            self.emit("library", state);
            self.icons_sent = usize::MAX;
        }
        if self.icons_sent != self.icons.len() {
            self.icons_sent = self.icons.len();
            let mut map: HashMap<_, _> = n
                .items
                .iter()
                .filter_map(|e| Some((&e.id, self.icons.get(&e.path)?)))
                .collect();
            for (id, url) in &n.p.sites {
                if let Some(pic) = self.sites.get(url) {
                    map.insert(id, pic);
                }
            }
            self.emit("icons", json!(map));
        }
    }
    pub fn pump(&mut self, n: &mut Nova, c: &Context) {
        self.surface.fit(!n.hidden, n.p.screen, false);
        let mut region = None;
        let mut immediate = false;
        while let Ok(raw) = self.rx.try_recv() {
            let Ok(v) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let cmd = v["cmd"].as_str().unwrap_or("");
            if cmd == "hide" && n.preview {
                n.quit = true;
                continue;
            }
            if cmd == "icons" {
                if let Some(ids) = v["ids"].as_array() {
                    for id in ids.iter().take(48).filter_map(Value::as_str) {
                        if let Some(e) = n.items.iter().find(|e| e.id == id) {
                            if !n.icons.contains_key(&e.path) {
                                n.icons.insert(e.path.clone(), None);
                                let _ = n.itx.send(e.path.clone());
                            }
                        }
                    }
                }
                continue;
            }
            if cmd == "shape" {
                region = Some(v);
                continue;
            }
            if cmd == "monitor" {
                n.p.screen = (n.p.screen + 1) % self.surface.count.max(1);
                self.surface.fit(!n.hidden, n.p.screen, true);
                n.note(format!(
                    "Монитор {} из {}",
                    n.p.screen + 1,
                    self.surface.count
                ));
                continue;
            }
            if cmd == "ready" {
                self.ready = true;
                self.library.clear();
                self.cover = None;
                self.local = None;
                self.art = None;
            } else if cmd == "local" {
                if v["title"].is_null() {
                    self.local = None;
                    self.art = None;
                } else {
                    self.local = Some(media::Snapshot {
                        title: string(&v, "title").into(),
                        artist: string(&v, "artist").into(),
                        source: "NOVA".into(),
                        playing: v["playing"] == true,
                        can_toggle: true,
                        can_prev: true,
                        can_next: true,
                        position: v["time"].as_f64().unwrap_or(0.),
                        duration: v["duration"].as_f64().unwrap_or(0.),
                        ..Default::default()
                    });
                    if let Some(b) = v["art"].as_str().and_then(|b| STANDARD.decode(b).ok()) {
                        self.art = load(c, "local-cover", &b).map(|p| p.0);
                    }
                }
                continue;
            } else if !n.preview {
                if matches!(
                    cmd,
                    "order" | "pin" | "addsite" | "removeSite" | "rule" | "pick" | "delete"
                ) {
                    n.library_dirty = true;
                }
                dispatch(n, c, cmd, &v);
            } else {
                n.note("Просмотр · системные изменения отключены");
            }
            immediate = true;
        }
        if let Some(v) = region {
            self.surface.shape(&v)
        }
        self.surface.draw_grid(!n.hidden);
        if !self.ready {
            return;
        }
        if self.sites.poll(data) {
            self.icons_sent = usize::MAX;
        }
        let signal = n.s.peak > 0. || n.s.apps.iter().any(|a| a.peak > 0. && !a.muted);
        if !n.hidden
            && (signal || self.audible || immediate)
            && self.meter_at.elapsed().as_millis() >= 35
        {
            self.audible = signal;
            self.meter_at = Instant::now();
            let channels: HashMap<_, _> =
                n.s.apps
                    .iter()
                    .map(|a| {
                        (
                            &a.key,
                            if a.muted || a.volume <= 0. {
                                0.
                            } else {
                                a.peak
                            },
                        )
                    })
                    .collect();
            self.emit("meter",json!({"master":if n.s.muted || n.s.master<=0. {0.}else{n.s.peak},"channels":channels}));
        }
        if std::mem::take(&mut self.reveal_toolbar) {
            self.emit("toolbar", json!(true));
        }
        if !immediate
            && self.last.elapsed().as_millis() < if n.hidden { 950 } else { 160 }
            && n.page == Home
            && n.toast.is_none()
        {
            return;
        }
        self.last = Instant::now();
        if self.library.is_empty() || n.library_dirty || self.icons_sent != self.icons.len() {
            n.library_dirty = false;
            self.publish_library(n);
        }
        let m = &n.m;
        let artwork_changed = self.cover != Some(m.cover_id);
        let state = snapshot(n);
        if immediate || artwork_changed || state != self.last_state {
            self.last_state = state;
            let mut payload = self.last_state.clone();
            if artwork_changed {
                self.cover = Some(m.cover_id);
                payload["artwork"] = json!(m.cover.as_ref().map(|v| data(v)));
            }
            self.emit("state", payload);
        }
        if let Some((note, _)) = n.toast.take() {
            self.emit("tip", json!(note));
        }
        if n.page != Home {
            self.emit(
                "page",
                json!(match n.page {
                    Search => "launch",
                    Sound => "audio",
                    Game | Games => "games",
                    _ => "settings",
                }),
            );
            n.page = Home;
            n.history.clear();
        }
    }
}
fn snapshot(n: &Nova) -> Value {
    let s = &n.s;
    let p = &n.p;
    let d = &p.sound;
    let m = &n.m;
    let channels:Vec<_>=s.apps.iter().map(|a|json!({"key":a.key,"app":a.app,"name":a.name,"device":a.device,"volume":a.volume,"muted":a.muted,"peak":if a.peak>0.002{1}else{0}})).collect();
    let outputs: Vec<_> = s.outputs.iter().map(|a| json!([a.id, a.name])).collect();
    let duck = json!({"on":d.enabled,"sources":d.sources(),"targets":d.targets(),"amount":d.percent,"hold":d.delay,"release":d.release_ms,"active":s.ducking,"gain":s.gain,"extra":p.pilot_apps.keys().collect::<Vec<_>>()});
    let media = json!({"title":m.title,"artist":m.artist,"source":m.source,"playing":m.playing,"play":m.can_toggle,"next":m.can_next,"prev":m.can_prev,"seek":m.can_seek,"position":m.position,"duration":m.duration,"sources":m.sources,"selected":m.selected,"shuffle":m.can_shuffle,"repeat":m.can_repeat,"shuffled":m.shuffled,"loop":m.repeat,"sleep":m.sleep_seconds,"error":m.error});
    let settings = json!({"monitor":p.screen,"art":p.hd_art,"startup":n.boot,"island":p.island,"follow":p.island_position.is_none(),"wheel":p.island_wheel,"hide":p.hide_in_games,"auto":p.auto_games,"mix":p.game_mix,"hotkey":p.hotkey,"top":p.top,"motion":p.motion,"updates":p.updates,"version":env!("CARGO_PKG_VERSION"),"update":n.updates.label,"busy":n.updates.busy(),"ready":n.updates.ready()});
    json!({"apps":channels,"master":s.master,"muted":s.muted,"device":s.device_id,"output":s.device,"outputs":outputs,"error":s.error,"duck":duck,"media":media,"settings":settings,"profiles":d.profiles,"pinned":p.mix_pins,"undo":!n.undo.before.is_empty(),"stats":n.series,"game":n.game.as_ref().map(|(k,t)|json!({"key":k,"seconds":t.elapsed().as_secs()}))})
}
fn string<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn dispatch(n: &mut Nova, c: &Context, cmd: &str, v: &Value) {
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
const TOOLS: [(&str, &str, &str); 5] = [
    ("explorer", "Проводник", "explorer.exe"),
    ("calc", "Калькулятор", "calc.exe"),
    ("screen", "Фрагмент экрана", "ms-screenclip:"),
    ("notes", "Блокнот", "notepad.exe"),
    ("bluetooth", "Bluetooth", "ms-settings:bluetooth"),
];
fn valid_site(url: &str) -> bool {
    url.len() < 2048
        && (url.starts_with("https://") || url.starts_with("http://"))
        && !url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '\\'))
        && url
            .parse::<wry::http::Uri>()
            .ok()
            .and_then(|u| u.host().map(|h| !h.is_empty()))
            == Some(true)
}
fn open_site(url: &str) -> bool {
    if !valid_site(url) {
        return false;
    }
    open_target(url)
}
fn open_target(url: &str) -> bool {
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

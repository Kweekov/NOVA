//! UI and events for explicitly trusted, out-of-process Workshop extensions.
use super::*;
use native::Deck;
use serde_json::{Value, json};
use std::sync::Arc;

pub struct View {
    id: String,
    hash: String,
    title: String,
    accent: Option<Color32>,
    rows: Vec<Value>,
}
fn string<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn percent(v: &Value) -> f32 {
    v["value"].as_f64().unwrap_or_default().clamp(0., 100.) as f32 / 100.
}
impl View {
    fn parse(id: &str, hash: &str, msg: &Value) -> Option<Self> {
        if msg["layout"] == "external" {
            return Some(Self {
                id: id.into(),
                hash: hash.into(),
                title: String::new(),
                accent: None,
                rows: vec![],
            });
        }
        let rows = msg["rows"].as_array()?;
        if !(1..=12).contains(&rows.len()) {
            return None;
        }
        for v in rows {
            let ok = match string(v, "type") {
                "buttons" => v["items"].as_array().is_some_and(|items| {
                    (1..=4).contains(&items.len())
                        && items
                            .iter()
                            .all(|i| !string(i, "key").is_empty() && !string(i, "label").is_empty())
                }),
                "text" | "clock" | "heading" => v["text"].is_string(),
                "slider" => !string(v, "key").is_empty() && v["value"].is_number(),
                "progress" => v["value"].is_number(),
                _ => false,
            };
            if !ok {
                return None;
            }
        }
        let accent = string(msg, "accent")
            .strip_prefix('#')
            .filter(|s| s.len() == 6)
            .and_then(|s| u32::from_str_radix(s, 16).ok())
            .map(|v| rgb((v >> 16) as u8, (v >> 8) as u8, v as u8));
        Some(Self {
            id: id.into(),
            hash: hash.into(),
            title: string(msg, "title").chars().take(80).collect(),
            accent,
            rows: rows.clone(),
        })
    }
}

#[derive(Default)]
pub struct UiState {
    pub pending: Option<&'static str>,
    pub views: HashMap<String, View>,
    last: Option<Instant>,
    game: Option<(String, String, Instant, u64)>,
    trial: Option<Instant>,
    armed: Option<(String, Instant)>,
    last_event: Option<Instant>,
    refresh_widgets: bool,
    last_media: Option<(u64, bool, i32, bool)>,
}
impl UiState {
    pub fn new(open: bool) -> Self {
        Self {
            pending: open.then_some("workshop"),
            ..Default::default()
        }
    }
    pub fn example(&mut self, slot: &str, data: &str) {
        if let Ok(v) = serde_json::from_str(data)
            && let Some(view) = View::parse("example", "demo", &v)
        {
            self.views.insert(slot.to_owned(), view);
            self.refresh_widgets = true;
        }
    }
    pub fn has(&self, kind: &str) -> bool {
        self.views.contains_key(kind)
    }
}
fn slot(kind: &str, id: &str) -> String {
    if kind == "widget" {
        format!("ext:{id}")
    } else {
        kind.into()
    }
}

impl Nova {
    fn approved_shell(&self) -> std::path::PathBuf {
        self.mods.root.join("shell.confirmed")
    }
    pub fn restore_mods(&mut self) {
        if self.preview {
            return;
        }
        self.mods.stop_all();
        self.mod_ui = UiState {
            pending: Some(""),
            refresh_widgets: true,
            ..Default::default()
        };
        self.note("Моды отключены · Стандартный интерфейс");
    }
    pub fn enable_mod(&mut self, id: &str, hash: &str) -> Result<(), String> {
        if self.preview {
            return Err("Режим просмотра".into());
        }
        let entry = self
            .mods
            .entries
            .iter()
            .find(|e| e.id == id && e.hash == hash)
            .ok_or("Файл изменился. Обнови каталог")?;
        let kind = entry.kind.clone();
        let old = self
            .mods
            .entries
            .iter()
            .filter(|e| {
                e.enabled
                    && e.id != id
                    && e.kind == kind
                    && !matches!(kind.as_str(), "widget" | "service")
            })
            .map(|e| e.id.clone())
            .collect::<Vec<_>>();
        if kind == "shell" {
            let p = self.approved_shell();
            if p.exists() {
                std::fs::remove_file(p).map_err(|e| e.to_string())?;
            }
        }
        self.mods.enable(id, hash)?;
        for key in old {
            if let Err(e) = self.mods.disable(&key) {
                let _ = self.mods.disable(id);
                return Err(e);
            }
        }
        self.mod_ui.last = None;
        if kind == "shell" {
            self.mod_ui.armed = Some((id.into(), Instant::now()));
        }
        Ok(())
    }
    fn reject_shell(&mut self) {
        let id = self
            .mod_ui
            .views
            .remove("shell")
            .map(|v| v.id)
            .or_else(|| self.mod_ui.armed.take().map(|p| p.0));
        if let Some(id) = id {
            if self.mods.disable(&id).is_err() {
                self.mods.stop_all()
            }
        }
        self.mod_ui.trial = None;
        self.mod_ui.armed = None;
        self.note("Возвращён стандартный интерфейс");
    }
    fn mod_command(&mut self, c: &Context, msg: &Value) {
        let name = string(msg, "name");
        let value = &msg["value"];
        let page = match name {
            "workshop" => Some("workshop"),
            "settings" => Some("settings"),
            "mixer" => Some("audio"),
            "games" => Some("games"),
            "launch" => Some("launch"),
            "profiles" => Some("profiles"),
            "widgets" => Some("manage"),
            "queue" => Some("queue"),
            "duck" => Some("duck"),
            "theme" => Some("theme"),
            _ => None,
        };
        if let Some(page) = page {
            self.mod_ui.pending = Some(page);
            self.display(c, true);
            return;
        }
        match name {
            "play" | "prev" | "next" | "seek" => {
                if let Some(h) = self.host.as_ref().filter(|h| h.local.is_some()) {
                    let cmd = match name {
                        "play" => Cmd::Toggle,
                        "prev" => Cmd::Prev,
                        "next" => Cmd::Next,
                        _ => {
                            let Some(t) = value.as_f64() else { return };
                            Cmd::Seek(t.clamp(0., h.local.as_ref().unwrap().duration.max(0.)))
                        }
                    };
                    h.control(cmd);
                } else {
                    native::dispatch(self, c, name, &json!({"value":value}));
                }
            }
            "volume" => {
                if let Some(val) = value.as_f64() {
                    self.audio
                        .set_volume(string(msg, "key"), (val.clamp(0., 100.) / 100.) as f32)
                }
            }
            "mute" => {
                if let Some(val) = value.as_bool() {
                    self.audio.set_mute(string(msg, "key"), val)
                }
            }
            "run" | "profile" => {
                if let Some(k) = value.as_str() {
                    native::dispatch(self, c, name, &json!({"key":k}));
                }
            }
            "game_mode" => self.toggle_game(),
            "open" => self.display(c, true),
            "hide" => self.display(c, false),
            "restore" => self.restore_mods(),
            "restore_shell" => self.reject_shell(),
            _ => {}
        }
    }
    pub fn tick_mods(&mut self, c: &Context) {
        if self.preview || self.mods.safe {
            return;
        }
        let now = Instant::now();
        if self.mod_ui.trial.is_some_and(|t| t <= now)
            || self
                .mod_ui
                .armed
                .as_ref()
                .is_some_and(|(_, t)| t.elapsed().as_secs() >= 12)
        {
            self.reject_shell();
        }
        let messages = self.mods.tick();
        let before = self.mod_ui.views.len();
        self.mod_ui.views.retain(|_, v| {
            self.mods
                .entries
                .iter()
                .any(|e| e.running && e.enabled && e.id == v.id && e.hash == v.hash)
        });
        if before != self.mod_ui.views.len() {
            self.mod_ui.refresh_widgets = true;
            if !self.mod_ui.has("shell") {
                self.mod_ui.trial = None;
            }
        }
        if messages.is_empty() && !self.mods.entries.iter().any(|e| e.enabled) {
            self.mod_ui.game = None;
            return;
        }
        for (id, msg) in messages {
            let Some(e) = self
                .mods
                .entries
                .iter()
                .find(|e| e.id == id && e.enabled && e.running)
            else {
                continue;
            };
            match string(&msg, "type") {
                "ready" => {
                    self.mod_ui.last = None;
                }
                "view" if e.kind != "service" => {
                    let key = slot(&e.kind, &id);
                    let Some(view) = View::parse(&id, &e.hash, &msg) else {
                        continue;
                    };
                    if view.rows.is_empty() && key != "shell" {
                        continue;
                    }
                    if !self.mod_ui.has(&key) {
                        if key == "shell" {
                            self.mod_ui.armed = None;
                            if std::fs::read_to_string(self.approved_shell())
                                .ok()
                                .as_deref()
                                != Some(e.hash.as_str())
                            {
                                self.mod_ui.trial = Some(now + Duration::from_secs(20));
                                self.mod_ui.pending = Some("");
                            }
                        }
                        if e.kind == "widget" {
                            self.mod_ui.refresh_widgets = true;
                        }
                    }
                    self.mod_ui.views.insert(key, view);
                    c.request_repaint();
                }
                "command" => self.mod_command(c, &msg),
                "notify" => self.note(&string(&msg, "text").chars().take(110).collect::<String>()),
                "publish"
                    if !string(&msg, "topic").is_empty()
                        && self
                            .mod_ui
                            .last_event
                            .is_none_or(|t| t.elapsed().as_millis() >= 30) =>
                {
                    self.mod_ui.last_event = Some(now);
                    let event =
                        json!({"type":"event","from":id,"topic":msg["topic"],"data":msg["data"]});
                    let others: Vec<_> = self
                        .mods
                        .entries
                        .iter()
                        .filter(|e| e.running && e.id != id)
                        .map(|e| e.id.clone())
                        .collect();
                    for other in others {
                        self.mods.send(&other, &event);
                    }
                }
                _ => {}
            }
        }
        let current = self.game.as_ref().map(|x| x.0.as_str());
        if self.mod_ui.game.as_ref().map(|g| g.0.as_str()) != current {
            if let Some((_, name, start, session)) = self.mod_ui.game.take() {
                self.mods.broadcast(&json!({"type":"game.ended","game":name,"seconds":start.elapsed().as_secs(),"session":session}));
            }
            if let Some(key) = current {
                let name = self
                    .items
                    .iter()
                    .find(|g| g.key == key)
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| "Игровой режим".to_string());
                let session = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64;
                let start = self.game.as_ref().map(|x| x.1).unwrap_or(now);
                self.mods.broadcast(&json!({"type":"game.started","game":name,"seconds":start.elapsed().as_secs(),"session":session}));
                self.mod_ui.game = Some((key.to_string(), name, start, session));
            }
            self.mod_ui.last = None;
        }
        let media = self
            .host
            .as_ref()
            .and_then(|h| h.local.as_ref())
            .unwrap_or(&self.m);
        let flags = (
            media.cover_id,
            media.playing,
            (self.s.master * 100.).round() as i32,
            self.hidden,
        );
        if self
            .mod_ui
            .last
            .is_none_or(|t| t.elapsed().as_millis() >= 980)
            || self.mod_ui.last_media != Some(flags)
        {
            let p = widget_view::inputs(Some(self), 0);
            let game = self.mod_ui.game.as_ref().map_or("", |g| &g.1);
            self.mods.broadcast(&json!({"type":"state","track":media.title,"artist":media.artist,"playing":media.playing,
                "position":media.position as u64,"duration":media.duration as u64,"volume":p.volume,"cpu":p.cpu,"gpu":p.gpu,"ram":p.ram,
                "time":p.time,"date":p.date,"game":game,"visible":!self.hidden,"muted":self.s.muted}));
            self.mod_ui.last = Some(now);
            self.mod_ui.last_media = Some(flags);
        }
    }
}

pub fn sync_widgets(n: &mut Nova, d: &mut Deck) {
    if !n.mod_ui.refresh_widgets {
        return;
    }
    n.mod_ui.refresh_widgets = false;
    d.kit.external.retain(|m| n.mod_ui.has(&m.id));
    for (slot, v) in &n.mod_ui.views {
        if !slot.starts_with("ext:") || d.kit.get(slot).is_some() {
            continue;
        }
        let spec = widget_spec::Widget {
            version: 1,
            id: slot.clone(),
            title: v.title.clone(),
            icon: "grid".into(),
            width: 288,
            height: 228,
            components: vec![],
        };
        d.kit.external.push(Arc::new(widget_kit::Mod {
            source: String::new(),
            initial: spec,
        }));
        if d.widget_slot(slot).is_none() {
            if let Err(err) = d.toggle_widget(slot) {
                n.note(&err);
                break;
            }
        }
    }
}

fn click(manager: &mut mods::Manager, v: &View, key: &str, value: u64) {
    manager.send(&v.id, &json!({"type":"click","key":key,"value":value}));
}
fn buttons(
    ui: &Ui,
    r: Rect,
    v: &View,
    items: &[Value],
    manager: &mut mods::Manager,
    playing: bool,
    ac: Color32,
) {
    let transport = items.len() == 3
        && items
            .iter()
            .map(|i| string(i, "key"))
            .eq(["prev", "play", "next"]);
    let h = r.height().min(44.);
    let spacing = if transport {
        (r.width() / 3.).min(76.)
    } else {
        r.width() / items.len() as f32
    };
    let base = r.center().x - spacing * items.len() as f32 / 2.;
    for (i, b) in items.iter().enumerate() {
        let key = string(b, "key");
        let label = string(b, "label");
        let w = (spacing - 4.).max(1.);
        let rect = Rect::from_center_size(
            pos2(base + spacing * (i as f32 + 0.5), r.center().y),
            vec2(w, h),
        );
        let res = hit(ui, rect, key).on_hover_text(label);
        if transport {
            let primary = key == "play";
            let icon = match key {
                "prev" => "\u{e892}",
                "next" => "\u{e893}",
                _ if playing => "\u{e769}",
                _ => PLAY,
            };
            if primary || res.hovered() {
                ui.painter().circle_filled(
                    rect.center(),
                    (h.min(w) - 1.) / 2.,
                    if primary { ac } else { HOVER },
                );
            }
            glyph(
                ui,
                rect,
                icon,
                (h * 0.43).min(18.),
                if primary { BG } else { INK },
            );
        } else {
            fill(
                ui,
                rect,
                9,
                if res.hovered() {
                    ac.gamma_multiply(0.25)
                } else {
                    Color32::from_white_alpha(14)
                },
            );
            let clip = ui
                .painter()
                .with_clip_rect(rect.shrink(2.).intersect(ui.clip_rect()));
            let font = FontId::new(
                if w < 78. { 11. } else { 12.5 },
                FontFamily::Name("boss".into()),
            );
            let mut job = egui::text::LayoutJob::simple_singleline(label.into(), font, INK);
            job.wrap.max_rows = 1;
            job.wrap.max_width = (w - 7.).max(1.);
            job.wrap.break_anywhere = true;
            let g = clip.layout_job(job);
            clip.galley(rect.center() - g.size() * 0.5, g, INK);
        }
        if res.clicked() {
            click(manager, v, key, 1);
        }
    }
}
pub fn strip(ui: &Ui, r: Rect, v: &View, manager: &mut mods::Manager, playing: bool) {
    let ac = v.accent.unwrap_or(BLUE);
    let mut name = v.title.as_str();
    if let Some(t) = v.rows.iter().find(|v| v["text"].is_string()) {
        name = string(t, "text");
    }
    let mut left = r;
    if let Some(items) = v.rows.iter().find_map(|v| v["items"].as_array()) {
        let w = (r.width() * 0.6).min(265.);
        left.max.x = r.right() - w - 4.;
        buttons(
            ui,
            Rect::from_min_max(pos2(r.right() - w, r.top()), r.max),
            v,
            items,
            manager,
            playing,
            ac,
        );
    }
    txt(ui, left, name, 13., true, ac);
}
fn height(row: &Value, small: bool) -> f32 {
    match string(row, "type") {
        "clock" => {
            if small {
                40.
            } else {
                70.
            }
        }
        "heading" => {
            if small {
                29.
            } else {
                39.
            }
        }
        "buttons" if row["items"][1]["key"] == "play" => {
            if small {
                40.
            } else {
                52.
            }
        }
        "buttons" => 34.,
        "slider" | "progress" => 32.,
        _ => 22.,
    }
}
fn draw(
    ui: &mut Ui,
    r: Rect,
    v: &View,
    manager: &mut mods::Manager,
    playing: bool,
    accent: Color32,
    art: Option<&TextureHandle>,
) {
    if r.width() < 26. || r.height() < 24. {
        return;
    }
    let ac = v.accent.unwrap_or(accent);
    if r.height() <= 66. {
        strip(ui, r.shrink2(vec2(12., 5.)), v, manager, playing);
        return;
    }
    let small = r.width() < 310. || r.height() < 224.;
    let pad = if small { 12. } else { 20. };
    let title = at(r, pad, 8., r.width() - 2. * pad, 25.);
    let has_media = v.rows.iter().any(|i| i["key"] == "seek");
    let mark = if has_media { "\u{e8d6}" } else { "\u{e80a}" };
    glyph(ui, at(title, 0., 0., 16., 25.), mark, 14., ac);
    txt(
        ui,
        at(title, 23., 0., title.width() - 23., 25.),
        &v.title,
        14.,
        true,
        INK,
    );
    let body = Rect::from_min_max(r.min + vec2(pad, 39.), r.max - vec2(pad, pad));
    let mut card = ui.new_child(
        UiBuilder::new()
            .id_salt(("mod-body", &v.id))
            .max_rect(body)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    card.set_clip_rect(body.intersect(ui.clip_rect()));
    let sum = v.rows.iter().map(|v| height(v, small)).sum::<f32>();
    let gap =
        ((body.height() - sum) / (v.rows.len().saturating_sub(1).max(1) as f32)).clamp(4., 12.);
    let total = sum + gap * (v.rows.len() - 1) as f32;
    let mut paint = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if total < body.height() {
            ui.add_space((body.height() - total) * 0.5);
        }
        let mut beside = 0usize;
        for (idx, item) in v.rows.iter().enumerate() {
            if idx > 0 {
                ui.add_space(gap)
            }
            let mut a = row(ui, height(item, small));
            if has_media
                && a.width() > 200.
                && item["type"] == "heading"
                && v.rows.get(idx + 1).is_some_and(|x| x["type"] == "text")
                && let Some(texture) = art
            {
                let size = a.height() + gap + 22.;
                let tile = Rect::from_min_size(pos2(a.right() - size, a.top()), Vec2::splat(size));
                let dims = texture.size_vec2();
                let half = Vec2::splat(dims.min_elem() * 0.5) / dims;
                let uv = Rect::from_center_size(pos2(0.5, 0.5), half * 2.);
                Image::new((texture.id(), tile.size()))
                    .uv(uv)
                    .corner_radius(11)
                    .paint_at(ui, tile);
                beside = idx + 2;
            }
            if idx < beside {
                a.max.x -= if small { 80. } else { 90. };
            }
            if !a.intersects(ui.clip_rect()) {
                continue;
            }
            let t = string(item, "text");
            let sub = &ui.new_child(UiBuilder::new().id_salt(idx).max_rect(a));
            match string(item, "type") {
                "clock" => txt(sub, a, t, if small { 28. } else { 50. }, true, ac),
                "heading" => txt(sub, a, t, if small { 21. } else { 27. }, true, INK),
                "buttons" => buttons(
                    sub,
                    a,
                    v,
                    item["items"].as_array().unwrap(),
                    manager,
                    playing,
                    ac,
                ),
                "slider" | "progress" => {
                    let label = string(item, "label");
                    let width = if label.is_empty() {
                        0.
                    } else {
                        (a.width() * 0.42).min(114.)
                    };
                    if width > 0. {
                        txt(
                            sub,
                            at(a, 0., 0., width - 3., a.height()),
                            label,
                            12.,
                            false,
                            INK,
                        );
                    }
                    let rail = at(a, width, 6., a.width() - width, 20.);
                    if item["type"] == "slider" && item["key"] == "seek" {
                        let response = sub
                            .interact(rail, sub.id().with("seek"), Sense::click_and_drag())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        let mut amount = percent(item);
                        if (response.clicked()
                            || response.dragged()
                            || response.is_pointer_button_down_on())
                            && let Some(p) = response.interact_pointer_pos()
                        {
                            amount = ((p.x - rail.left()) / rail.width().max(1.)).clamp(0., 1.);
                            if response.clicked() || response.drag_stopped() || response.dragged() {
                                click(manager, v, "seek", (amount * 100.).round() as u64);
                            }
                        }
                        let bar = rail.shrink2(vec2(0., 8.));
                        fill(sub, bar, 2, Color32::from_white_alpha(40));
                        if amount > 0. {
                            fill(sub, at(bar, 0., 0., bar.width() * amount, 4.), 2, ac);
                        }
                        sub.painter().circle_filled(
                            pos2(bar.left() + amount * bar.width(), bar.center().y),
                            if response.hovered() { 6. } else { 4. },
                            ac,
                        );
                    } else if item["type"] == "slider" {
                        let key = string(item, "key");
                        if let Some(x) = gpu_player::fader(sub, rail, ac, key, percent(item), 0.) {
                            click(manager, v, key, x);
                        }
                    } else {
                        let bar = rail.shrink2(vec2(0., 7.));
                        fill(sub, bar, 3, Color32::from_white_alpha(30));
                        if percent(item) > 0. {
                            fill(
                                sub,
                                at(bar, 0., 0., bar.width() * percent(item), bar.height()),
                                3,
                                ac,
                            );
                        }
                    }
                }
                _ => txt(sub, a, t, 13., false, Color32::from_gray(199)),
            }
        }
    };
    if total > body.height() {
        ScrollArea::vertical()
            .id_salt("mod-scroll")
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: false,
                ..Default::default()
            })
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .max_height(body.height())
            .show(&mut card, paint);
    } else {
        paint(&mut card);
    }
}
pub fn show(ui: &mut Ui, r: Rect, n: &mut Nova, d: &Deck, slot: &str) -> bool {
    if let Some(view) = n.mod_ui.views.get(slot) {
        let scene = if matches!(slot, "player" | "shell") && n.cover.is_none() {
            gpu_player::landscape(ui.ctx(), d.current)
        } else {
            None
        };
        draw(
            ui,
            r,
            view,
            &mut n.mods,
            n.m.playing,
            d.ac,
            n.cover.as_ref().or(scene.as_ref()),
        );
        true
    } else {
        false
    }
}
fn region(rects: &mut Vec<[f32; 5]>, r: Rect, radius: f32) {
    rects.push([r.left(), r.top(), r.right(), r.bottom(), radius])
}

pub fn shell(
    ui: &mut Ui,
    bounds: Rect,
    n: &mut Nova,
    d: &mut Deck,
    rects: &mut Vec<[f32; 5]>,
) -> Rect {
    let card = Rect::from_center_size(
        bounds.center() - vec2(0., 27.),
        vec2(
            440f32.min(bounds.width() - 16.),
            480f32.min(bounds.height() - 80.),
        ),
    );
    if n.toast
        .as_ref()
        .is_some_and(|(_, t)| t.elapsed().as_secs_f32() > 2.6)
    {
        n.toast = None;
    }
    if let Some((text, _)) = &n.toast {
        let notice = at(card, 0., -42., card.width(), 34.);
        fill(ui, notice, 12, d.plate);
        txt(ui, notice.shrink2(vec2(14., 0.)), text, 12., false, INK);
        region(rects, notice, 12.);
    }
    if !n.mod_ui.views["shell"].rows.is_empty() {
        fill(ui, card, 24, d.base);
        ui.painter().rect_stroke(
            card,
            24,
            (1., Color32::from_white_alpha(24)),
            StrokeKind::Inside,
        );
        region(rects, card, 24.);
        show(ui, card, n, d, "shell");
    }
    if let Some(deadline) = n.mod_ui.trial {
        let r = at(card, 0., card.height() + 8., card.width(), 46.);
        fill(ui, r, 15, d.plate);
        region(rects, r, 15.);
        let remaining = deadline.saturating_duration_since(Instant::now()).as_secs() + 1;
        txt(
            ui,
            at(r, 12., 0., (r.width() - 213.).max(18.), 46.),
            &format!("Новый вид · {remaining} с"),
            13.,
            true,
            INK,
        );
        let yes = at(r, r.width() - 193., 7., 94., 32.);
        let no = at(r, r.width() - 94., 7., 86., 32.);
        fill(ui, yes, 9, d.ac);
        center(ui, yes, "Оставить", 12., d.ink);
        fill(ui, no, 9, HOVER);
        center(ui, no, "Отменить", 12., INK);
        if tap(ui, yes, "confirm-shell") {
            if let Some(v) = n.mod_ui.views.get("shell")
                && std::fs::write(n.approved_shell(), &v.hash).is_ok()
            {
                n.mod_ui.trial = None;
            } else {
                n.reject_shell();
            }
        } else if tap(ui, no, "reject-shell") || ui.input(|i| i.key_pressed(Key::Escape)) {
            n.reject_shell();
        }
    }
    card
}

pub fn custom_menu(
    ui: &mut Ui,
    n: &mut Nova,
    d: &mut Deck,
    bounds: Rect,
    regions: &mut Vec<[f32; 5]>,
) -> bool {
    let Some(view) = n.mod_ui.views.get("menu") else {
        return false;
    };
    let pos = d.menu.as_ref().unwrap().0;
    let size = vec2(
        290.,
        (view.rows.iter().map(|v| height(v, true) + 6.).sum::<f32>() + 54.).min(380.),
    )
    .min(bounds.size() - vec2(14., 14.));
    let p = pos.clamp(bounds.min + vec2(7., 7.), bounds.max - size - vec2(7., 7.));
    let rect = Rect::from_min_size(p, size);
    Area::new(Id::new("nova-menu"))
        .fixed_pos(p)
        .movable(false)
        .constrain(false)
        .fade_in(false)
        .order(Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.set_min_size(size);
            fill(ui, rect, 15, d.base);
            show(ui, rect, n, d, "menu");
        });
    if ui.input(|i| i.pointer.primary_released()) {
        d.menu = None;
    }
    if d.menu.is_some() {
        region(regions, rect, 15.);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_incomplete_views_and_bounds_draw_lists() {
        for v in [
            json!({"rows":[]}),
            json!({"rows":[{"type":"buttons","items":[]}]}),
            json!({"rows":[{"type":"slider","value":2}]}),
            json!({"rows":vec![json!({"type":"text","text":"!"});13]}),
        ] {
            assert!(View::parse("a", "hash", &v).is_none());
        }
        let v = View::parse("shell", "a", &json!({"layout":"external"})).unwrap();
        assert!(v.rows.is_empty());
        assert_eq!(percent(&json!({"value":300})), 1.);
    }
    #[test]
    fn workshop_fixtures_render_at_three_scales_and_minimum_size() {
        let ctx = Context::default();
        setup(&ctx);
        let mut manager = mods::Manager::new(
            std::env::temp_dir().join(format!("nova-render-{}", std::process::id())),
            true,
        );
        for data in [
            include_str!("../../qa/fixtures/pulse.json"),
            include_str!("../../qa/fixtures/series.json"),
            include_str!("../../qa/fixtures/atelier.json"),
        ] {
            let value = serde_json::from_str(data).unwrap();
            let view = View::parse("fixture", "test", &value).unwrap();
            for scale in [1., 1.25, 1.5] {
                for size in [vec2(128., 128.), vec2(296., 296.), vec2(440., 480.)] {
                    let r = Rect::from_min_size(Pos2::ZERO, size);
                    let mut input = RawInput {
                        screen_rect: Some(r),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&ViewportId::ROOT)
                        .unwrap()
                        .native_pixels_per_point = Some(scale);
                    let out = ctx.run(input, |c| {
                        CentralPanel::default().frame(Frame::NONE).show(c, |ui| {
                            draw(ui, r, &view, &mut manager, true, BLUE, None);
                        });
                    });
                    let jobs = ctx.tessellate(out.shapes, scale);
                    assert!(!jobs.is_empty());
                    assert!(jobs.iter().all(
                        |j| j.clip_rect.is_finite() && r.expand(1.).contains_rect(j.clip_rect)
                    ));
                }
            }
        }
    }
}

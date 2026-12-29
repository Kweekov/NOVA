//! Widget placement in logical desktop points. Always reserve room for the dock.
use super::*;
use native::Deck;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
const CARDS: [&str; 4] = ["launch", "game", "profiles", "system"];
const KEYS: [&str; 7] = [
    "player", "mix", "auto", "launch", "game", "profiles", "system",
];
#[derive(Copy, Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Pose {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bypass: Option<i32>,
}
impl Pose {
    fn rect(self) -> Rect {
        Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, self.h))
    }
    fn from(r: Rect) -> Self {
        Self {
            x: r.left(),
            y: r.top(),
            w: r.width(),
            h: r.height(),
            bypass: None,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Layout {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    widgets: BTreeMap<String, String>,
    poses: BTreeMap<String, Pose>,
    apart: Vec<String>,
    hidden: Vec<String>,
    squares: bool,
    spread: bool,
    restore: BTreeMap<String, Pose>,
    previous: Option<Box<Layout>>,
}
pub struct Gesture {
    prior: Layout,
    key: String,
    start: Pos2,
    r: Rect,
    edge: u8,
}
fn toggle(v: &mut Vec<String>, k: &str) {
    if v.iter().any(|a| a == k) {
        v.retain(|a| a != k)
    } else {
        v.push(k.into())
    }
}
fn settings(v: &Value, p: &Value, desk: &Value) -> Deck {
    let mut d = Deck::default();
    d.theme = p["theme"].as_i64().unwrap_or(-1).clamp(-1, 11) as i32;
    d.fold = p["fold"] == true;
    d.game = p["game"].as_str().unwrap_or_default().into();
    d.grid = v["grid"] == true;
    d.snap = v["snap"] == true;
    d.lock = v["lock"] == true;
    d.step = v["step"].as_i64().unwrap_or(24).clamp(8, 64) as i32;
    d.toolbar = v["hideToolbar"] != true;
    for (name, l) in [("wide", &mut d.layout), ("narrow", &mut d.narrow)] {
        *l = serde_json::from_value(v[name].clone()).unwrap_or_default();
        l.hidden = serde_json::from_value(desk["hidden"].clone()).unwrap_or_default();
        if let Ok(back) = serde_json::from_value(v[name]["returnTo"]["layout"].clone()) {
            l.previous = Some(Box::new(back))
        }
    }
    d
}
// Never open or write to the live WebView profile. Only copy NOVA's local
// storage for one read of the three known preferences during the upgrade.
fn legacy(root: &std::path::Path) -> Option<Deck> {
    let dir = root.join("WebView8/EBWebView/Default/Local Storage/leveldb");
    let files = std::fs::read_dir(dir).ok()?;
    let tmp = root.join(format!(
        "import-v8-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos()
    ));
    std::fs::create_dir(&tmp).ok()?;
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(tmp.clone());
    for file in files.flatten() {
        let name = file.file_name();
        let k = name.to_string_lossy();
        if file.file_type().ok()?.is_file()
            && (k == "CURRENT"
                || k.starts_with("MANIFEST-")
                || k.ends_with(".ldb")
                || k.ends_with(".log"))
        {
            std::fs::copy(file.path(), tmp.join(&name)).ok()?;
        }
    }
    let mut db = rusty_leveldb::DB::open(
        tmp,
        rusty_leveldb::Options {
            create_if_missing: false,
            ..Default::default()
        },
    )
    .ok()?;
    let mut read = |k: &str| -> Value {
        let key = format!("_http://nova.localhost\0\u{1}{k}");
        let Some(v) = db.get(key.as_bytes()) else {
            return Value::Null;
        };
        match v.first() {
            Some(1) => serde_json::from_slice(&v[1..]).unwrap_or_default(),
            Some(0) => serde_json::from_str(&String::from_utf16_lossy(
                &v[1..]
                    .chunks_exact(2)
                    .map(|p| u16::from_le_bytes([p[0], p[1]]))
                    .collect::<Vec<_>>(),
            ))
            .unwrap_or_default(),
            _ => Value::Null,
        }
    };
    let l = read("nova-layout-free-v1");
    let p = read("player");
    let desk = read("desk");
    if !l.is_object() && !p.is_object() && !desk.is_object() {
        return None;
    }
    Some(settings(&l, &p, &desk))
}
pub fn migrate(root: &std::path::Path) -> Deck {
    std::panic::catch_unwind(|| legacy(root))
        .ok()
        .flatten()
        .unwrap_or_else(|| settings(&Value::Null, &Value::Null, &Value::Null))
}
fn clean(r: Rect, sz: Vec2, unit: f32, low: f32) -> Rect {
    let v = |x: f32| (x / unit).round() * unit;
    let w = v(r.width()).max((128. / unit).ceil() * unit).min(sz.x);
    let h = v(r.height()).max((low / unit).ceil() * unit).min(sz.y);
    Rect::from_min_size(
        pos2(
            v(r.left()).clamp(0., sz.x - w),
            v(r.top()).clamp(0., sz.y - h),
        ),
        vec2(w, h),
    )
}
fn clear(r: Rect, others: &[Rect]) -> bool {
    !others.iter().any(|o| r.expand(7.99).intersects(*o))
}
fn nearest(goal: Rect, others: &[Rect], sz: Vec2, u: f32) -> Option<Rect> {
    if clear(goal, others) {
        return Some(goal);
    }
    let (w, h) = (goal.width(), goal.height());
    let up = |x: f32| (x / u).ceil() * u;
    let down = |x: f32| (x / u).floor() * u;
    let mut xs = vec![goal.left(), 0., down(sz.x - w)];
    let mut ys = vec![goal.top(), 0., down(sz.y - h)];
    for r in others {
        xs.extend([up(r.right() + 8.), down(r.left() - 8. - w)]);
        ys.extend([up(r.bottom() + 8.), down(r.top() - 8. - h)]);
    }
    let mut best = None;
    let mut cost = f32::MAX;
    for x in xs {
        for &y in &ys {
            if x < 0. || y < 0. || x + w > sz.x || y + h > sz.y {
                continue;
            }
            let r = Rect::from_min_size(pos2(x, y), goal.size());
            let c = r.min.distance_sq(goal.min);
            if c < cost && clear(r, others) {
                best = Some(r);
                cost = c
            }
        }
    }
    best
}
type Boxes = Vec<(&'static str, Rect)>;
impl Deck {
    fn board(&self) -> &Layout {
        if self.compact {
            &self.narrow
        } else {
            &self.layout
        }
    }
    fn board_mut(&mut self) -> &mut Layout {
        if self.compact {
            &mut self.narrow
        } else {
            &mut self.layout
        }
    }
    pub fn shown(&self, k: &str) -> bool {
        !self.board().hidden.iter().any(|x| x == k)
    }
    pub fn widget_slot(&self, id: &str) -> Option<&'static str> {
        widget_kit::SLOTS
            .into_iter()
            .find(|k| self.board().widgets.get(*k).is_some_and(|v| v == id))
    }
    pub fn missing_widgets(&self) -> Vec<String> {
        self.board()
            .widgets
            .values()
            .filter(|v| self.kit.get(v).is_none())
            .cloned()
            .collect()
    }
    pub fn toggle_widget(&mut self, id: &str) -> Result<(), String> {
        let old = self.board().clone();
        if let Some(slot) = self.widget_slot(id) {
            let l = self.board_mut();
            l.widgets.remove(slot);
            l.poses.remove(slot);
            l.restore.remove(slot);
        } else {
            if self.kit.get(id).is_none() {
                return Err("Нет такого виджета".into());
            }
            let slot = widget_kit::SLOTS
                .into_iter()
                .find(|k| !self.board().widgets.contains_key(*k))
                .ok_or("На столе уже восемь своих виджетов. Сначала убери один.")?;
            self.board_mut().widgets.insert(slot.into(), id.to_owned());
            self.focus = slot.into();
            self.kit.reveal = Some(slot.into());
        }
        self.commit(old);
        Ok(())
    }
    fn addon(&self, k: &str) -> Option<std::sync::Arc<widget_kit::Mod>> {
        self.kit.get(self.board().widgets.get(k)?)
    }
    pub fn separate(&self, k: &str) -> bool {
        self.board().apart.iter().any(|x| x == k)
    }
    fn unit(&self) -> f32 {
        if self.snap {
            self.step.clamp(8, 64) as f32
        } else {
            1.
        }
    }
    fn commit(&mut self, old: Layout) {
        if self.board() == &old {
            return;
        }
        if self.undo.len() >= 50 {
            self.undo.remove(0);
        }
        self.undo.push(old);
        self.redo.clear()
    }
    fn replay(&mut self, back: bool) {
        if self.lock {
            return;
        }
        let current = self.board().clone();
        if let Some(b) = if back {
            self.undo.pop()
        } else {
            self.redo.pop()
        } {
            *self.board_mut() = b;
            if back {
                self.redo.push(current)
            } else {
                self.undo.push(current)
            }
        }
    }
    pub fn layout_action(&mut self, what: &str, k: &str) {
        if self.lock {
            return;
        }
        let old = self.board().clone();
        let step = self.step;
        let l = self.board_mut();
        match what {
            "squares" | "spread" => {
                if (what == "squares" && l.squares) || (what == "spread" && l.spread) {
                    *l = l.previous.take().map(|b| *b).unwrap_or_default();
                    for slot in widget_kit::SLOTS {
                        if l.widgets.get(slot) != old.widgets.get(slot) {
                            l.poses.remove(slot);
                            l.restore.remove(slot);
                        }
                    }
                    l.widgets = old.widgets.clone();
                } else {
                    let mut save = old.clone();
                    save.previous = None;
                    *l = Layout {
                        widgets: old.widgets.clone(),
                        squares: what == "squares",
                        spread: what == "spread",
                        apart: vec!["mix".into(), "auto".into()],
                        previous: Some(Box::new(save)),
                        ..Default::default()
                    };
                    self.fold = false;
                }
            }
            "toggle" => toggle(&mut l.hidden, k),
            "detach" => {
                toggle(&mut l.apart, k);
                l.squares = false;
                l.spread = false;
                l.poses.remove(k);
                if let Some(r) = l.poses.get_mut("player") {
                    let adding = !l.apart.iter().any(|x| x == k);
                    r.h = if adding {
                        (r.h + 128.).max(440.)
                    } else {
                        (r.h - 128.).max(200.)
                    };
                }
            }
            "reset" => {
                *l = Layout {
                    widgets: old.widgets.clone(),
                    ..Layout::default()
                }
            }
            "align" => {
                for p in l.poses.values_mut() {
                    p.bypass = None
                }
                self.snap = true;
                self.step = step.clamp(8, 64);
            }
            _ => return,
        }
        self.offset = 0.;
        self.commit(old)
    }
    fn defaults(&self) -> Boxes {
        let sz = self.screen;
        let u = self.unit();
        let round = |n: f32| (n / u).round() * u;
        let min = (128. / u).ceil() * u;
        let gap = round(16.).max(u).max(8.);
        let ids = CARDS
            .into_iter()
            .filter(|k| self.shown(k))
            .collect::<Vec<_>>();
        let audio = ["mix", "auto"]
            .into_iter()
            .filter(|k| self.separate(k))
            .collect::<Vec<_>>();
        let mut out = vec![];
        let mut put = |k, x, y, w, h| out.push((k, Rect::from_min_size(pos2(x, y), vec2(w, h))));
        let center = |m: f32, x: f32| round((m - x) * 0.5).max(0.);
        if self.board().squares {
            let keys = KEYS
                .into_iter()
                .filter(|k| self.shown(k) && (!matches!(*k, "mix" | "auto") || self.separate(k)))
                .chain(
                    widget_kit::SLOTS
                        .into_iter()
                        .filter(|k| self.addon(k).is_some()),
                )
                .collect::<Vec<_>>();
            let cols = (((sz.x + gap) / (min + gap)) as usize)
                .max(1)
                .min(keys.len());
            let y = center(sz.y, keys.len().div_ceil(cols) as f32 * (min + gap) - gap);
            for (i, k) in keys.iter().enumerate() {
                let row = i / cols;
                let count = cols.min(keys.len() - row * cols);
                put(
                    *k,
                    center(sz.x, count as f32 * (min + gap) - gap)
                        + (i % cols) as f32 * (min + gap),
                    y + row as f32 * (min + gap),
                    min,
                    min,
                )
            }
        } else if self.board().spread && sz.x >= 1080. && ids.len() == 4 && audio.len() == 2 {
            let w = round((sz.x - 32.).min(1330.));
            let a = round((w - 2. * gap) * 0.295);
            let b = w - 2. * gap - 2. * a;
            let x = center(sz.x, w);
            let full = round(528.).max(3. * min + 2. * gap);
            let y = center(sz.y, full);
            let top = round(144.).max(min);
            let bot = round(128.).max(min);
            put("launch", x, y, a, top);
            put("game", x, y + top + gap, a, full - top - bot - 2. * gap);
            put("profiles", x, y + full - bot, a, bot);
            let side = x + a + b + 2. * gap;
            let tail = round(136.).max(min);
            put("player", x + a + gap, y, b, full - tail - gap);
            put("mix", x + a + gap, y + full - tail, b, tail);
            put("system", side, y, a, full - tail - gap);
            put("auto", side, y + full - tail, a, tail);
        } else {
            let single = self.compact || ids.is_empty();
            let width = round((sz.x - 20.).min(if single { 526. } else { 945. }));
            let a = if single {
                width
            } else {
                round((width - gap) * 0.56)
            };
            let (x, b) = (center(sz.x, width), width - a - gap);
            let full = round(591.).max(ids.len() as f32 * (min + gap) - gap);
            let y = if single && !ids.is_empty() {
                gap
            } else {
                center(sz.y, full)
            };
            let extra = round(135.).max(min);
            let hero = if single {
                round((a * 0.68).min(343.) + (2 - audio.len()) as f32 * 123.)
            } else {
                full - audio.len() as f32 * (extra + gap)
            };
            put("player", x, y, a, hero);
            let mut next = y + hero + gap;
            for k in audio {
                put(k, x, next, a, extra);
                next += extra + gap
            }
            if !ids.is_empty() {
                let mut sizes = ids
                    .iter()
                    .map(|k| {
                        round(match *k {
                            "game" => 157.,
                            "profiles" => 128.,
                            _ => 139.,
                        })
                        .max(min)
                    })
                    .collect::<Vec<_>>();
                if !single {
                    let target = full - gap * (ids.len() - 1) as f32;
                    let orig = sizes.clone();
                    let mut delta = target - sizes.iter().sum::<f32>();
                    while delta.abs() > 0.5 {
                        let d = delta.signum();
                        let Some(i) = (0..sizes.len())
                            .filter(|&i| sizes[i] + u * d >= min)
                            .min_by_key(|&i| ((sizes[i] - orig[i]) * d) as i32)
                        else {
                            break;
                        };
                        sizes[i] += u * d;
                        delta -= u * d;
                    }
                    next = y;
                }
                for (k, h) in ids.into_iter().zip(sizes) {
                    put(
                        k,
                        if single { x } else { x + a + gap },
                        next,
                        if single { a } else { b },
                        h,
                    );
                    next += h + gap
                }
            }
        }
        out
    }
    fn boxes(&self) -> Boxes {
        let mut default = self.defaults();
        if !self.board().squares {
            for slot in widget_kit::SLOTS {
                if let Some(w) = self.addon(slot) {
                    default.push((
                        slot,
                        Rect::from_min_size(pos2(8., 8.), vec2(w.width as f32, w.height as f32)),
                    ));
                }
            }
        }
        default.sort_by_key(|(k, _)| !self.board().poses.contains_key(*k));
        let mut others = vec![];
        let u = self.unit();
        let mut size = self.screen;
        size.x = (size.x / u).floor() * u;
        size.y = (size.y / u).floor() * u;
        for (k, r) in &mut default {
            let pose = self.board().poses.get(*k);
            let unit = if pose.is_some_and(|p| p.bypass == Some(self.step)) {
                1.
            } else {
                u
            };
            let mut want = pose.map(|p| p.rect()).unwrap_or(*r);
            let low = if self.fold && *k == "mix" {
                want.set_height(64.);
                64.
            } else {
                128.
            };
            let goal = clean(want, size, unit, low);
            *r = nearest(goal, &others, size, unit).unwrap_or_else(|| {
                let bottom = others.iter().map(Rect::bottom).fold(0., f32::max);
                Rect::from_min_size(
                    pos2(goal.left(), ((bottom + 8.) / unit).ceil() * unit),
                    goal.size(),
                )
            });
            others.push(*r)
        }
        default
    }
}

fn stroke(ui: &Ui, r: Rect, rad: u8, color: Color32) {
    ui.painter()
        .rect_stroke(r, rad, Stroke::new(1f32, color), StrokeKind::Inside);
}
fn region(rects: &mut Vec<[f32; 5]>, r: Rect, radius: u8) {
    if r.is_positive() {
        rects.push([r.left(), r.top(), r.right(), r.bottom(), radius as f32])
    }
}
fn size_label(r: Rect, scale: f32) -> String {
    // Match the rounded edges used by Surface::shape on fractional DPI.
    let size = (r.max.to_vec2() * scale).round() - (r.min.to_vec2() * scale).round();
    format!("{} × {} px", size.x as i32, size.y as i32)
}
fn child(ui: &mut Ui, r: Rect, key: &str) -> Ui {
    let mut sub = ui.new_child(
        UiBuilder::new()
            .id_salt(key)
            .max_rect(r)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    sub.set_clip_rect(r.intersect(ui.clip_rect()));
    sub
}
impl Deck {
    fn square(&mut self, k: &str, r: Rect) {
        let prior = self.board().clone();
        let u = self.unit();
        let min = (128. / u).ceil() * u;
        let l = self.board_mut();
        if (r.width() - min).abs() < 1. && (r.height() - min).abs() < 1. {
            if let Some(old) = l.restore.remove(k) {
                l.poses.insert(k.into(), old);
            } else if l.squares {
                let mut p = Pose::from(r);
                (p.w, p.h) = if k == "player" {
                    (500., 430.)
                } else {
                    (402., 144.)
                };
                l.poses.insert(k.into(), p);
            } else {
                l.poses.remove(k);
            }
        } else {
            l.restore.insert(k.into(), Pose::from(r));
            l.poses.insert(
                k.into(),
                Pose::from(Rect::from_min_size(r.min, Vec2::splat(min))),
            );
        }
        if k == "mix" {
            self.fold = false
        }
        self.commit(prior);
    }
    fn position(&mut self, k: &str, mut goal: Rect, all: &Boxes, free: bool) {
        let u = if free { 1. } else { self.unit() };
        let sz = (self.screen / u).floor() * u;
        let other: Vec<_> = all.iter().filter(|(id, _)| *id != k).map(|p| p.1).collect();
        goal = clean(
            goal,
            sz,
            u,
            if self.fold && k == "mix" { 64. } else { 128. },
        );
        if let Some(r) = nearest(goal, &other, sz, u) {
            let mut p = Pose::from(r);
            p.bypass = (free && self.snap).then_some(self.step);
            self.board_mut().poses.insert(k.into(), p);
        }
    }
    fn move_tiles(&mut self, ui: &Ui, all: &Boxes) {
        let Some(g) = self.gesture.take() else { return };
        if !self.edit || ui.input(|i| i.key_pressed(Key::Escape)) {
            *self.board_mut() = g.prior;
            return;
        }
        let (pos, down, alt) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.modifiers.alt,
            )
        });
        if let Some(p) = pos {
            let v = p - g.start;
            let mut r = g.r;
            let min = if alt {
                128.
            } else {
                (128. / self.unit()).ceil() * self.unit()
            };
            if g.edge == 0 {
                r = r.translate(v)
            } else {
                if g.edge & 1 != 0 {
                    r.min.x = (r.min.x + v.x).clamp(0., (r.max.x - min).max(0.))
                }
                if g.edge & 2 != 0 {
                    r.max.x = (r.max.x + v.x).max(r.min.x + min).min(self.screen.x)
                }
                if g.edge & 4 != 0 {
                    r.min.y = (r.min.y + v.y).clamp(0., (r.max.y - min).max(0.))
                }
                if g.edge & 8 != 0 {
                    r.max.y = (r.max.y + v.y).max(r.min.y + min).min(self.screen.y)
                }
                // Stop the moving edges at the nearest neighbour, keeping the opposite edge fixed.
                for (k, o) in all {
                    if *k == g.key || clear(r, &[*o]) {
                        continue;
                    }
                    if g.r.right() + 8. <= o.left() && g.edge & 2 != 0 {
                        r.max.x = r.right().min(o.left() - 8.)
                    }
                    if g.r.bottom() + 8. <= o.top() && g.edge & 8 != 0 {
                        r.max.y = r.bottom().min(o.top() - 8.)
                    }
                    if g.r.left() >= o.right() + 8. && g.edge & 1 != 0 {
                        r.min.x = r.left().max(o.right() + 8.)
                    }
                    if g.r.top() >= o.bottom() + 8. && g.edge & 4 != 0 {
                        r.min.y = r.top().max(o.bottom() + 8.)
                    }
                }
            }
            self.position(&g.key, r, all, alt);
        }
        if down {
            self.gesture = Some(g)
        } else {
            self.commit(g.prior)
        }
    }
    fn start_drag(&mut self, ui: &Ui, res: Response, k: &str, r: Rect, e: u8) {
        if res.drag_started() {
            self.focus = k.into();
            let start = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            self.gesture = Some(Gesture {
                prior: self.board().clone(),
                r,
                start,
                key: k.into(),
                edge: e,
            });
        }
        if e == 10 && res.double_clicked() {
            self.square(k, r)
        }
    }
    fn handles(&mut self, ui: &Ui, k: &str, r: Rect, local: Rect) {
        let (w, h) = (local.width(), local.height());
        for (edge, x, y, a, b, cursor) in [
            (1, 0., 15., 5., h - 30., CursorIcon::ResizeHorizontal),
            (2, w - 5., 15., 5., h - 30., CursorIcon::ResizeHorizontal),
            (4, 15., 0., w - 30., 5., CursorIcon::ResizeVertical),
            (8, 15., h - 5., w - 30., 5., CursorIcon::ResizeVertical),
            (5, 0., 0., 14., 14., CursorIcon::ResizeNwSe),
            (6, w - 14., 0., 14., 14., CursorIcon::ResizeNeSw),
            (9, 0., h - 14., 14., 14., CursorIcon::ResizeNeSw),
            (10, w - 18., h - 18., 18., 18., CursorIcon::ResizeNwSe),
        ] {
            let res = ui
                .interact(
                    at(local, x, y, a, b),
                    Id::new(("edge", k, edge)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(cursor);
            self.start_drag(ui, res, k, r, edge);
        }
        for len in [8., 13.] {
            let end = local.max - vec2(6., 6.);
            ui.painter().line_segment(
                [end - vec2(len, 0.), end - vec2(0., len)],
                Stroke::new(1f32, self.ac.gamma_multiply(0.65)),
            );
        }
    }
    fn draw_player(&mut self, ui: &mut Ui, r: Rect, n: &mut Nova) {
        let mix = !self.separate("mix");
        let auto = !self.separate("auto");
        let small = r.width() < 300.;
        let hm = if !mix {
            0.
        } else if self.fold {
            58.
        } else if small {
            132.
        } else {
            125.
        };
        let ha = if !auto {
            0.
        } else if small {
            124.
        } else {
            109.
        };
        self.joined = hm + ha > 0. && r.height() >= if mix && auto { 420. } else { 330. };
        let h = r.height() - if self.joined { hm + ha } else { 0. };
        let hero = at(r, 0., 0., r.width(), h);
        if !mod_ui::show(ui, hero, n, self, "player") {
            gpu_player::player(&mut child(ui, hero, "music"), hero, n, self);
        }
        if self.joined {
            for (key, y, ht) in [("mix", h, hm), ("auto", h + hm, ha)] {
                if ht < 1. {
                    continue;
                }
                let section = at(r, 0., y, r.width(), ht);
                let sub = &mut child(ui, section, key);
                let pad = if key == "auto" && mix { 22. } else { 0. };
                sub.painter().hline(
                    section.left() + pad..=section.right() - pad,
                    section.top(),
                    Stroke::new(1f32, Color32::from_white_alpha(26)),
                );
                if mod_ui::show(sub, section, n, self, key) {
                    continue;
                }
                if key == "mix" {
                    gpu_player::mixer(sub, section, n, self)
                } else {
                    gpu_player::duck(sub, section, n, self)
                }
            }
        }
    }
    fn shortcuts(&mut self, ui: &Ui, n: &mut Nova) {
        let c = ui.ctx();
        if c.input(|i| i.key_pressed(Key::Escape)) {
            if self.menu.take().is_none() && self.gesture.is_none() {
                if !self.page.is_empty() {
                    self.close()
                } else {
                    n.display(c, false)
                }
            }
            return;
        }
        if c.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::K)) {
            self.open("launch");
            return;
        }
        if !self.page.is_empty() || self.menu.is_some() {
            return;
        }
        for (key, cmd) in [
            (Key::T, "toolbar"),
            (Key::G, "grid"),
            (Key::S, "snap"),
            (Key::Space, "play"),
        ] {
            if c.input(|i| {
                i.modifiers.is_none()
                    && i.key_pressed(key)
                    && !i
                        .events
                        .iter()
                        .any(|e| matches!(e,Event::Key{key:k,repeat:true,..} if *k==key))
            }) && (key != Key::Space || c.memory(|m| m.focused().is_none()))
            {
                match cmd {
                    "toolbar" => self.toolbar = !self.toolbar,
                    "play" => self.cmd(n, ui, "play", json!({})),
                    "grid" if self.toolbar => self.grid = !self.grid,
                    "snap" if self.toolbar => self.snap = !self.snap,
                    _ => {}
                }
            }
        }
        if !self.toolbar || self.lock || c.memory(|m| m.focused().is_some()) {
            return;
        }
        if c.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z)) {
            self.replay(true)
        }
        if c.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Y)) {
            self.replay(false)
        }
        for (key, x, y) in [
            (Key::ArrowUp, 0., -1.),
            (Key::ArrowDown, 0., 1.),
            (Key::ArrowRight, 1., 0.),
            (Key::ArrowLeft, -1., 0.),
        ] {
            if c.input(|i| i.key_pressed(key)) {
                let list = self.boxes();
                if let Some(&(k, mut r)) = list.iter().find(|(k, _)| *k == self.focus) {
                    let old = self.board().clone();
                    let mods = c.input(|i| i.modifiers);
                    let delta = vec2(x, y)
                        * if mods.alt {
                            1.
                        } else if self.snap {
                            self.unit()
                        } else {
                            8.
                        };
                    if mods.shift {
                        r.max += delta
                    } else {
                        r = r.translate(delta)
                    }
                    self.position(k, r, &list, mods.alt);
                    self.commit(old)
                }
            }
        }
    }
    pub(crate) fn frame(
        &mut self,
        ui: &mut Ui,
        n: &mut Nova,
        bounds: Rect,
        rects: &mut Vec<[f32; 5]>,
    ) {
        let compact = bounds.width() < 796.;
        if compact != self.compact {
            self.compact = compact;
            self.undo.clear();
            self.redo.clear();
            self.gesture = None;
            self.offset = 0.;
        }
        self.screen = vec2(bounds.width().max(180.), (bounds.height() - 68.).max(180.));
        self.step = self.step.clamp(8, 64);
        if self.menu.is_some()
            && ui.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, Event::WindowFocused(false)))
            })
        {
            self.menu = None;
            self.shortcut = None;
        }
        self.shortcuts(ui, n);
        if n.mod_ui.has("shell") {
            let card = mod_ui::shell(ui, bounds, n, self, rects);
            if !self.page.is_empty() {
                self.dialog(ui, n, bounds, &vec![("player", card)], rects)
            }
            return;
        }
        mod_ui::sync_widgets(n, self);
        self.edit = self.toolbar && !self.lock;
        let mut boxes = self.boxes();
        if self.gesture.is_some() {
            self.move_tiles(ui, &boxes);
            boxes = self.boxes()
        }
        let scroll = boxes.iter().map(|(_, r)| r.bottom()).fold(0., f32::max) - self.screen.y;
        if self.page.is_empty() && self.menu.is_none() {
            let inside_scroll = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| {
                boxes.iter().any(|(key, r)| {
                    let local = r.translate(vec2(0., -self.offset));
                    local.contains(p)
                        && self.addon(key).is_some_and(|w| self.kit.scrolls(&w, local))
                })
            });
            let wheel = if inside_scroll {
                0.
            } else {
                ui.input(|i| i.smooth_scroll_delta.y)
            };
            self.offset = (self.offset - wheel).clamp(0., scroll.max(0.));
            if let Some(slot) = self.kit.reveal.take()
                && let Some((_, r)) = boxes.iter().find(|(k, _)| *k == slot)
            {
                self.offset = self
                    .offset
                    .clamp((r.bottom() - self.screen.y).max(0.).min(r.top()), r.top())
                    .min(scroll.max(0.));
            } else if let Some((_k, r)) = boxes.iter().find(|(k, _)| *k == self.focus) {
                if self.focus_panel && scroll > 0. {
                    self.offset = r.top().clamp(0., scroll);
                }
            }
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let right = ui.input(|i| i.pointer.secondary_clicked());
        let mut anchor = None;
        for &(k, r) in &boxes {
            let local = r.translate(vec2(0., -self.offset));
            if !bounds.intersects(local) {
                continue;
            }
            let radius = if k == "player" && r.width() >= 250. {
                26
            } else {
                20
            };
            region(rects, local, radius);
            let tile = &mut child(ui, local, k);
            let hover = tile.rect_contains_pointer(local);
            if hover {
                anchor = Some(local);
                if ui.input(|i| i.pointer.primary_pressed()) {
                    self.focus = k.into()
                }
                if right {
                    self.shortcut = None;
                    self.menu = Some((pointer.unwrap_or_default(), k.into()))
                }
            }
            if self.edit {
                let res = tile
                    .interact(local, Id::new(("move", k)), Sense::drag())
                    .on_hover_cursor(CursorIcon::Grab);
                self.start_drag(tile, res, k, r, 0);
            }
            fill(tile, local, radius, self.plate);
            match k {
                _ if k != "player" && mod_ui::show(tile, local, n, self, k) => (),
                "player" => self.draw_player(tile, local.shrink(1.), n),
                "mix" => gpu_player::mixer(tile, local, n, self),
                "auto" => gpu_player::duck(tile, local, n, self),
                _ => {
                    if let Some(spec) = self.addon(k) {
                        if !mod_ui::show(tile, local, n, self, &spec.id) {
                            widget_kit::draw(tile, local, Some(n), self, &spec);
                        }
                    } else {
                        gpu_tiles::tile(tile, local, n, self, k)
                    }
                }
            }
            stroke(
                tile,
                local,
                radius,
                if self.edit && self.focus == k {
                    self.ac.gamma_multiply(0.65)
                } else {
                    Color32::from_white_alpha(20)
                },
            );
            if self.edit {
                self.handles(tile, k, r, local)
            }
        }
        if let Some(g) = self.gesture.as_ref().filter(|g| g.edge != 0)
            && let Some((_, r)) = boxes.iter().find(|(k, _)| *k == g.key)
        {
            let card = r.translate(vec2(0., -self.offset)).intersect(bounds);
            let painter = ui
                .ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::new("size")));
            let label = painter.layout_no_wrap(
                size_label(*r, ui.ctx().pixels_per_point()),
                FontId::proportional(13.),
                INK,
            );
            let badge = Rect::from_center_size(card.center(), label.size() + vec2(22., 12.));
            painter.rect_filled(badge, 10, rgb(24, 23, 28));
            painter.rect_stroke(badge, 10, Stroke::new(1_f32, self.ac), StrokeKind::Inside);
            painter.galley(badge.min + vec2(11., 6.), label, INK);
        }
        if self.toolbar && n.mod_ui.has("dock") {
            let r = Rect::from_center_size(
                pos2(bounds.center().x, bounds.bottom() - 38.),
                vec2(520f32.min(bounds.width() - 16.), 56.),
            );
            fill(ui, r, 16, self.base);
            region(rects, r, 16);
            mod_ui::show(ui, r, n, self, "dock");
        } else if self.toolbar {
            self.dock(ui, n, bounds, rects)
        }
        if self.focus_panel && self.page.len() > 0 {
            self.anchor = anchor
        }
        if !self.page.is_empty() {
            self.dialog(ui, n, bounds, &boxes, rects)
        }
        if self.menu.is_some() {
            if !mod_ui::custom_menu(ui, n, self, bounds, rects) {
                self.context(ui, n, bounds, rects)
            }
        }
        if n.toast
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_secs_f32() > 2.6)
        {
            n.toast = None
        }
        if let Some((note, _)) = &n.toast {
            let a = Rect::from_center_size(
                pos2(bounds.center().x, self.screen.y - 26.),
                vec2(
                    (note.chars().count() as f32 * 7.8 + 42.).min(bounds.width() - 12.),
                    38.,
                ),
            );
            ui.ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::new("notice")))
                .rect_filled(a, 13, self.base);
            ui.ctx()
                .layer_painter(LayerId::new(Order::Tooltip, Id::new("notice")))
                .text(
                    a.center(),
                    Align2::CENTER_CENTER,
                    note,
                    FontId::proportional(13.),
                    INK,
                );
            region(rects, a, 13);
        }
        ui.ctx().memory(|m| {
            for layer in m.areas().visible_layer_ids() {
                if matches!(layer.order, Order::Tooltip | Order::Foreground)
                    && layer.id != Id::new("nova-menu")
                {
                    if let Some(r) = m.area_rect(layer.id) {
                        if bounds.contains_rect(r) && rects.len() < 32 {
                            region(rects, r, 6)
                        }
                    }
                }
            }
        });
    }
}

use std::path::PathBuf;
fn header(key: &str) -> (&'static str, &'static str) {
    match key {
        "launch" => ("Быстрый запуск", "\u{e80a}"),
        "games" => ("Игровой режим", PAD),
        "profiles" => ("Профили звука", "\u{e7f6}"),
        "system" => ("Система", "\u{e9d9}"),
        "audio" => ("Микшер Windows", MIX),
        "duck" => ("Автоприглушение", "\u{e9d9}"),
        "queue" => ("Музыка", "\u{e8d6}"),
        "edit" => ("Профиль звука", MIX),
        "settings" => ("Настройки NOVA", GEAR),
        "theme" => ("Оформление", "\u{e790}"),
        "manage" => ("Виджеты", "\u{e80a}"),
        "workshop" => ("Workshop", "\u{e719}"),
        "workshop-detail" => ("О моде", "\u{e719}"),
        "kit" => ("Моды", "\u{e80a}"),
        "kit-detail" => ("Настройки мода", GEAR),
        "site" => ("Добавить сайт", "\u{e774}"),
        "help" => ("Как пользоваться NOVA", "\u{e897}"),
        "step" => ("Шаг сетки", "\u{e80a}"),
        _ => ("Другие действия", MORE),
    }
}
fn tip_button(
    ui: &Ui,
    r: Rect,
    name: &str,
    g: &str,
    label: &str,
    active: bool,
    disabled: bool,
    d: &Deck,
) -> bool {
    let res = ui
        .interact(r, ui.id().with(("dock", name)), Sense::click())
        .on_hover_text(name);
    let done = name == "Готово";
    let color = if disabled {
        Color32::from_white_alpha(85)
    } else if done {
        d.ink
    } else if active {
        d.ac
    } else {
        Color32::from_white_alpha(212)
    };
    if done {
        fill(ui, r, 10, d.ac)
    } else if active || res.hovered() && !disabled {
        fill(
            ui,
            r,
            9,
            if active {
                d.ac.gamma_multiply(0.13)
            } else {
                HOVER
            },
        )
    }
    if !g.is_empty() {
        glyph(
            ui,
            if label.is_empty() {
                r
            } else {
                at(r, 7., 0., 22., r.height())
            },
            g,
            15.,
            color,
        )
    }
    if !label.is_empty() {
        let x = if g.is_empty() { 7. } else { 32. };
        txt(
            ui,
            at(r, x, 0., r.width() - x - 2., r.height()),
            label,
            13.,
            done,
            color,
        )
    }
    if disabled {
        return false;
    }
    res.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
impl Deck {
    fn tool(&mut self, ui: &Ui, n: &mut Nova, key: &str) {
        match key {
            "done" => {
                self.close();
                self.toolbar = false
            }
            "grid" => self.grid = !self.grid,
            "snap" => self.snap = !self.snap,
            "lock" => self.lock = !self.lock,
            "squares" | "spread" => self.layout_action(key, ""),
            "undo" => self.replay(true),
            "redo" => self.replay(false),
            "monitor" | "hide" | "mini" | "manual" => {
                self.close();
                self.cmd(n, ui, key, json!({}));
            }
            _ => {
                if self.page == key {
                    self.close()
                } else {
                    self.open(key)
                }
            }
        }
    }
    fn dock(&mut self, ui: &mut Ui, n: &mut Nova, bounds: Rect, regions: &mut Vec<[f32; 5]>) {
        let w = bounds.width();
        let full = w >= 820.;
        let small = w < 390.;
        let mut tools = vec![
            (
                "manage",
                "Виджеты",
                "\u{e8a9}",
                if full { "Виджеты" } else { "" },
                false,
                false,
            ),
            (
                "queue",
                "Музыка",
                "\u{e8d6}",
                if full { "Музыка" } else { "" },
                false,
                false,
            ),
            ("theme", "Оформление", "\u{e790}", "", false, false),
        ];
        if w >= 600. {
            tools.extend([
                (
                    "squares",
                    if self.board().squares {
                        "Вернуть раскладку"
                    } else {
                        "Квадраты"
                    },
                    "\u{e80a}",
                    "",
                    self.board().squares,
                    self.lock,
                ),
                (
                    "spread",
                    "Разнести виджеты",
                    "\u{e740}",
                    "",
                    self.board().spread,
                    self.lock,
                ),
            ])
        }
        tools.extend([
            ("grid", "Сетка · G", "\u{e80a}", "", self.grid, false),
            ("snap", "Привязка · S", "\u{e71b}", "", self.snap, false),
        ]);
        let step = format!("{} px  ˅", self.step);
        if w >= 465. {
            tools.push(("step", "Шаг сетки", "", step.as_str(), false, false));
        }
        if w >= 535. {
            tools.extend([
                (
                    "undo",
                    "Отменить · Ctrl Z",
                    "\u{e7a7}",
                    "",
                    false,
                    self.lock || self.undo.is_empty(),
                ),
                (
                    "redo",
                    "Повторить · Ctrl Y",
                    "\u{e7a6}",
                    "",
                    false,
                    self.lock || self.redo.is_empty(),
                ),
            ]);
        }
        if w >= 337. {
            tools.push((
                "lock",
                if self.lock {
                    "Разблокировать"
                } else {
                    "Закрепить расположение"
                },
                if self.lock { "\u{e72e}" } else { "\u{e785}" },
                "",
                self.lock,
                false,
            ));
        }
        if !self.shown("game") && n.game.is_some() {
            tools.push(("manual", "Завершить сеанс", "\u{e71a}", "", false, false))
        }
        tools.extend([
            ("settings", "Настройки", GEAR, "", false, false),
            ("more", "Другие действия", MORE, "", false, false),
            (
                "done",
                "Готово",
                OK,
                if full { "Готово" } else { "" },
                false,
                false,
            ),
        ]);
        let width = |k: &str| match k {
            "manage" if full => 104.,
            "queue" if full => 94.,
            "done" if full => 89.,
            "step" => 63.,
            _ => {
                if small {
                    29.
                } else {
                    34.
                }
            }
        };
        let sep = |k: &str| matches!(k, "settings" | "undo" | "squares") || k == "grid" && w < 600.;
        let total = tools
            .iter()
            .map(|t| width(t.0) + if sep(t.0) { 14. } else { 2. })
            .sum::<f32>()
            + 10.;
        let r = Rect::from_center_size(
            pos2(bounds.center().x, bounds.bottom() - 37.),
            vec2(total, 46.),
        );
        region(regions, r, 16);
        fill(ui, r, 16, self.plate);
        stroke(ui, r, 16, Color32::from_white_alpha(30));
        let mut x = r.left() + 6.;
        for (k, name, g, label, active, disabled) in tools {
            if sep(k) {
                x += 5.;
                ui.painter().vline(
                    x,
                    r.top() + 10. ..=r.bottom() - 10.,
                    Stroke::new(1f32, Color32::from_white_alpha(30)),
                );
                x += 7.;
            }
            let a = Rect::from_min_size(pos2(x, r.top() + 6.), vec2(width(k), 34.));
            if tip_button(
                ui,
                a,
                name,
                g,
                label,
                active || self.page == k,
                disabled,
                self,
            ) {
                self.tool(ui, n, k)
            }
            x += width(k) + 2.;
        }
    }
    fn more(&mut self, ui: &mut Ui, n: &mut Nova) {
        if self.page == "step" {
            for v in [8, 16, 24, 32, 48, 64] {
                let a = row(ui, 36.);
                if tip_button(
                    ui,
                    a,
                    &format!("{v} px"),
                    if self.step == v { OK } else { "" },
                    &format!("{v} px"),
                    self.step == v,
                    false,
                    self,
                ) {
                    self.step = v;
                    self.back();
                    break;
                }
            }
            return;
        }
        for (k, t, g) in [
            ("workshop", "Workshop", "\u{e719}"),
            ("mini", "Свернуть в островок", "\u{e73f}"),
            ("monitor", "Перенести на другой монитор", "\u{e7f4}"),
            ("hide", "Скрыть NOVA", "\u{e70d}"),
            ("help", "Справка и клавиши", "\u{e897}"),
            ("squares", "Квадраты", "\u{e80a}"),
            ("spread", "Разнести виджеты", "\u{e740}"),
            ("undo", "Отменить", "\u{e7a7}"),
            ("redo", "Повторить", "\u{e7a6}"),
            ("step", "Шаг сетки", MIX),
            ("lock", "Блокировка", "\u{e72e}"),
        ] {
            if match k {
                "squares" | "spread" => self.screen.x >= 600.,
                "undo" | "redo" => self.screen.x >= 535.,
                "step" => self.screen.x >= 465.,
                "lock" => self.screen.x >= 337.,
                _ => false,
            } {
                continue;
            }
            let r = row(ui, 38.);
            fill(ui, r, 9, Color32::from_white_alpha(9));
            if tip_button(ui, r, t, g, t, false, false, self) {
                self.tool(ui, n, k);
                break;
            }
        }
    }
    fn dialog(
        &mut self,
        ui: &Ui,
        n: &mut Nova,
        bounds: Rect,
        tiles: &Boxes,
        regions: &mut Vec<[f32; 5]>,
    ) {
        let (title, ic) = header(&self.page);
        let maxh = 528f32
            .min(bounds.height() - if self.toolbar { 84. } else { 16. })
            .max(112.);
        let w = 376f32.min(bounds.width() - 16.).max(260.);
        let h = if self.focus_panel || self.panel_h < 100. {
            maxh
        } else {
            self.panel_h.min(maxh)
        };
        let max = pos2(
            (bounds.right() - w - 8.).max(8.),
            (bounds.bottom() - h - if self.toolbar { 74. } else { 8. }).max(8.),
        );
        let constrain = |p: Pos2| p.clamp(pos2(8., 8.), max);
        let mut pos = self.panel_pos.map(Pos2::from).unwrap_or_else(|| {
            let a = self.anchor.unwrap_or(tiles[0].1);
            let mut candidates = vec![
                a.right_top() + vec2(12., 0.),
                a.left_top() - vec2(w + 12., 0.),
                bounds.center() - vec2(w, h) * 0.5,
                max,
            ];
            for (_, r) in tiles {
                candidates.extend([
                    r.right_top() + vec2(12., 0.),
                    r.left_bottom() + vec2(0., 12.),
                ])
            }
            candidates
                .into_iter()
                .map(constrain)
                .min_by_key(|p| {
                    let r = Rect::from_min_size(*p, vec2(w, h));
                    (tiles
                        .iter()
                        .map(|(_, b)| {
                            let i = r.intersect(*b);
                            i.width().max(0.) * i.height().max(0.)
                        })
                        .sum::<f32>()
                        + p.distance(a.min) * 0.1) as i32
                })
                .unwrap()
        });
        pos = constrain(pos);
        let last_page = self.page.clone();
        let area = egui::Area::new(Id::new("nova-dialog"))
            .order(Order::Middle)
            .fixed_pos(pos)
            .movable(false)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |u| {
                let r = Rect::from_min_size(u.min_rect().min, vec2(w, h));
                u.set_min_size(r.size());
                u.set_max_size(r.size());
                let rich = Color32::from_rgb(
                    ((self.plate.r() as u16 + self.base.r() as u16) / 2) as _,
                    ((self.plate.g() as u16 + self.base.g() as u16) / 2) as _,
                    ((self.plate.b() as u16 + self.base.b() as u16) / 2) as _,
                );
                fill(u, r, 18, rich);
                stroke(u, r, 18, Color32::from_white_alpha(29));
                let head = at(r, 0., 0., w, 48.);
                let drag = u
                    .interact(head, Id::new("dialog-handle"), Sense::click_and_drag())
                    .on_hover_cursor(CursorIcon::Grab);
                if drag.dragged() {
                    self.panel_pos = Some(constrain(pos + drag.drag_delta()).into())
                }
                if drag.double_clicked() {
                    self.panel_pos = None
                }
                let back = !self.stack.is_empty();
                if back && icon(u, at(r, 6., 8., 30., 32.), "\u{e72b}", "Назад", INK) {
                    self.back()
                }
                let x = if back { 36. } else { 13. };
                glyph(u, at(r, x, 1., 19., 46.), ic, 15., self.ac);
                txt(
                    u,
                    at(r, x + 26., 0., w - x - 86., 48.),
                    title,
                    16.,
                    true,
                    INK,
                );
                for x in [w - 61., w - 56.] {
                    for y in [19., 24., 29.] {
                        u.painter().circle_filled(
                            r.min + vec2(x, y),
                            1.25,
                            Color32::from_white_alpha(98),
                        );
                    }
                }
                let close = at(r, w - 42., 9., 30., 30.);
                fill(u, close, 10, HOVER);
                if icon(u, close, X, "Закрыть", INK) {
                    self.close();
                    return;
                }
                u.painter().hline(
                    r.left()..=r.right(),
                    r.top() + 48.,
                    Stroke::new(1f32, Color32::from_white_alpha(22)),
                );
                let mut body = child(u, at(r, 15., 60., w - 30., h - 74.), "contents");
                body.spacing_mut().item_spacing = vec2(6., 6.);
                let sc = ScrollArea::vertical()
                    .id_salt(("desk-scroll", &last_page))
                    .auto_shrink([false, true])
                    .max_height(h - 74.);
                let sc = if self.focus_panel {
                    sc.vertical_scroll_offset(0.)
                } else {
                    sc
                };
                let out = sc.show(&mut body, |ui| {
                    ui.set_min_width(ui.available_width());
                    if matches!(self.page.as_str(), "more" | "step") {
                        self.more(ui, n)
                    } else {
                        gpu_panels::panel(ui, n, self)
                    }
                });
                if last_page == self.page {
                    self.panel_h = (out.content_size.y + 74.).clamp(112., maxh);
                    self.focus_panel = false;
                    if (self.panel_h - h).abs() > 1. {
                        ui.ctx().request_repaint()
                    }
                }
            });
        region(regions, area.response.rect, 18);
    }
    fn context(&mut self, ui: &Ui, n: &mut Nova, bounds: Rect, regions: &mut Vec<[f32; 5]>) {
        let (pos, k) = self.menu.clone().unwrap();
        let addon = self.addon(&k);
        let specific = match k.as_str() {
            _ if addon.as_ref().is_some_and(|w| w.id.starts_with("ext:")) => "workshop",
            _ if addon.is_some() => "kit-detail",
            "player" => "queue",
            "auto" => "duck",
            "mix" => "audio",
            "game" => "games",
            k => k,
        };
        let mut items = vec![];
        let mut neighbors = [None, None];
        if let Some(id) = &self.shortcut {
            let apps = gpu_tiles::launchers(n);
            if let Some(i) = apps.iter().position(|(key, _)| key == id) {
                if i > 0 {
                    neighbors[0] = Some(apps[i - 1].0.clone());
                    items.push(("prev", "Переместить назад", "\u{e70e}"))
                }
                if i + 1 < apps.len() {
                    neighbors[1] = Some(apps[i + 1].0.clone());
                    items.push(("next", "Переместить вперёд", "\u{e70d}"))
                }
                items.push(("pin", "Открепить", X));
            }
        }
        let (title, g) = header(specific);
        items.push((specific, title, g));
        if addon.is_some() {
            items.push(("kit-remove", "Убрать со стола", X));
        }
        if k == "player" {
            items.push(("mini", "В островок", "\u{e73f}"))
        }
        if self.lock || !self.toolbar {
            items.push(("arrange", "Изменить расположение", "\u{e785}"))
        }
        items.extend([
            (
                "toggle",
                if self.toolbar {
                    "Скрыть панель"
                } else {
                    "Показать панель"
                },
                "\u{e80a}",
            ),
            ("manage", "Виджеты", "\u{e8a9}"),
            ("workshop", "Workshop", "\u{e719}"),
            ("settings", "Настройки", GEAR),
            ("more", "Другие действия", MORE),
        ]);
        let size = vec2(218., items.len() as f32 * 32. + 12.);
        let lower = bounds.min + vec2(4., 4.);
        let pos = pos.clamp(lower, (bounds.max - size - vec2(4., 4.)).max(lower));
        let area = egui::Area::new(Id::new("nova-menu"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .constrain(false)
            .fade_in(false)
            .show(ui.ctx(), |u| {
                u.set_min_size(size);
                let r = Rect::from_min_size(u.min_rect().min, size);
                fill(u, r, 16, self.plate);
                stroke(u, r, 16, Color32::from_white_alpha(30));
                for (i, (key, label, ic)) in items.into_iter().enumerate() {
                    let a = at(r, 6., 6. + i as f32 * 32., 206., 32.);
                    if !tip_button(u, a, label, ic, label, false, false, self) {
                        continue;
                    }
                    self.menu = None;
                    match key {
                        "kit-detail" | "kit-remove" => {
                            if let Some(w) = &addon {
                                self.kit.selected = w.id.clone();
                                if key == "kit-detail" {
                                    self.open(key)
                                } else {
                                    let _ = self.toggle_widget(&w.id);
                                }
                            }
                        }
                        "toggle" => self.toolbar = !self.toolbar,
                        "arrange" => {
                            self.toolbar = true;
                            self.lock = false;
                        }
                        "manage" => {
                            self.toolbar = true;
                            self.open(key);
                        }
                        "pin" => self.cmd(n, u, "pin", json!({"key":self.shortcut})),
                        "prev" | "next" => {
                            let target = &neighbors[(key == "next") as usize];
                            self.cmd(n, u, "order", json!({"key":self.shortcut,"target":target}))
                        }
                        _ => self.tool(u, n, key),
                    }
                    break;
                }
            });
        if ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. }
                        if !area.response.rect.contains(*pos)
                )
            })
        }) {
            self.menu = None
        }
        if self.menu.is_some() {
            region(regions, area.response.rect, 16)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn desktop() -> Deck {
        let mut d = settings(&json!({}), &Value::Null, &Value::Null);
        d.screen = vec2(1920., 964.);
        d
    }
    fn verify(boxes: &Boxes, width: f32) {
        for (i, (k, r)) in boxes.iter().enumerate() {
            assert!(
                r.left() >= 0. && r.right() <= width && r.top() >= 0.,
                "{k}: {r:?}"
            );
            assert!(r.width() >= 128. && r.height() >= 128.);
            for (_, b) in &boxes[..i] {
                assert!(clear(*r, &[*b]), "{k} intersects {b:?}");
            }
        }
    }
    #[test]
    fn widget_slots_preserve_positions_across_layouts_and_restart() {
        let mut d = desktop();
        d.kit = widget_kit::Kit::builtins();
        d.snap = true;
        d.step = 8;
        let initial = d.boxes();
        d.toggle_widget("nova-match").unwrap();
        let list = d.boxes();
        assert_eq!(&list[..initial.len()], initial.as_slice());
        let key = d.widget_slot("nova-match").unwrap();
        d.position(
            key,
            Rect::from_min_size(pos2(8., 8.), vec2(304., 256.)),
            &list,
            false,
        );
        let before = d.boxes();
        assert!(d.board().poses.contains_key(key));
        d.layout_action("squares", "");
        d.toggle_widget("nova-local-time").unwrap();
        d.layout_action("squares", "");
        assert_eq!(
            d.boxes().iter().find(|(k, _)| *k == key),
            before.iter().find(|(k, _)| *k == key)
        );
        d.layout_action("spread", "");
        d.toggle_widget("nova-match").unwrap();
        d.toggle_widget("nova-practice").unwrap();
        d.layout_action("spread", "");
        assert!(d.widget_slot("nova-match").is_none());
        assert!(!d.board().poses.contains_key(key));
        d.widget_values
            .entry("nova-practice".into())
            .or_default()
            .insert("rounds".into(), 7);
        let data = serde_json::to_string(&d).unwrap();
        assert!(!data.contains("on_tick"));
        let mut restored: Deck = serde_json::from_str(&data).unwrap();
        restored.kit = widget_kit::Kit::builtins();
        restored.screen = d.screen;
        assert_eq!(restored.boxes(), d.boxes());
        assert_eq!(restored.widget_values["nova-practice"]["rounds"], 7);
        for id in ["nova-performance", "nova-now-playing", "nova-match"] {
            restored.toggle_widget(id).unwrap();
        }
        for width in [360., 820., 1440., 1920.] {
            restored.screen = vec2(width, 800.);
            for step in [8, 24, 64] {
                restored.step = step;
                for mode in ["reset", "squares", "spread"] {
                    restored.layout_action(mode, "");
                    let boxes = restored.boxes();
                    verify(&boxes, width);
                    assert_eq!(
                        boxes.iter().filter(|(k, _)| k.starts_with("kit")).count(),
                        5
                    );
                }
            }
        }
    }
    #[test]
    fn no_collisions_and_consistent_grid() {
        for w in [360., 768., 800., 1100., 1440., 1920., 2560.] {
            for step in [8, 16, 24, 32, 48, 64] {
                let mut d = desktop();
                d.screen = vec2(w, 732.);
                d.compact = w < 796.;
                d.snap = true;
                d.step = step;
                for action in ["reset", "squares", "spread", "reset", "detach", "toggle"] {
                    d.layout_action(action, if action == "detach" { "auto" } else { "game" });
                    let list = d.boxes();
                    verify(&list, w);
                    for (_, b) in list {
                        for n in [b.left(), b.top(), b.width(), b.height()] {
                            assert_eq!(n % step as f32, 0.)
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn desktop_roundtrip_and_square_undo() {
        let mut d = desktop();
        d.theme = 3;
        d.layout_action("detach", "auto");
        let start = d.boxes();
        let pos = start[0].1.translate(vec2(120., 10.));
        d.position("player", pos, &start, false);
        let custom = d.boxes();
        verify(&custom, 1920.);
        d.layout_action("squares", "");
        assert!(d.boxes().iter().all(|(_, r)| r.size() == vec2(128., 128.)));
        d.replay(true);
        assert_eq!(custom, d.boxes());
        d.replay(false);
        let mut restored: Deck = serde_json::from_slice(&serde_json::to_vec(&d).unwrap()).unwrap();
        restored.screen = d.screen;
        restored.layout_action("squares", "");
        assert_eq!(custom, restored.boxes());
        assert_eq!(3, restored.theme);
    }
    #[test]
    fn native_pointer_drag_and_hidden_toolbar() {
        let c = Context::default();
        let mut d = desktop();
        let mut n = Nova::new(&c, Prefs::default(), true, false, false);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1032.));
        let mut now = 0f64;
        let mut run = |d: &mut Deck, events| {
            now += 0.03;
            let _ = c.run(
                RawInput {
                    time: Some(now),
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| d.frame(ui, &mut n, bounds, &mut vec![]));
                },
            );
        };
        let pointer = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let orig = d.boxes()[0].1;
        let p = orig.min + vec2(100., 50.);
        let q = p - vec2(100., 10.);
        for visible in [false, true] {
            d.toolbar = visible;
            run(&mut d, vec![]);
            run(&mut d, vec![Event::PointerMoved(p)]);
            run(&mut d, vec![pointer(p, true)]);
            run(&mut d, vec![Event::PointerMoved(q)]);
            run(&mut d, vec![pointer(q, false)]);
            run(&mut d, vec![]);
            let player = d
                .boxes()
                .into_iter()
                .find(|(k, _)| *k == "player")
                .unwrap()
                .1;
            assert_eq!(player, if visible { orig.translate(q - p) } else { orig });
        }
    }
}

#[cfg(test)]
mod gestures {
    use super::*;
    #[test]
    fn fractional_scale_size_matches_native_edges() {
        let r = Rect::from_min_size(pos2(2., 4.), vec2(145., 144.));
        assert_eq!(size_label(r, 1.25), "181 × 180 px");
        assert_eq!(size_label(r, 1.5), "218 × 216 px");
    }
    #[test]
    fn native_title_context_settings_and_resize() {
        let ctx = Context::default();
        let mut d = settings(&Value::Null, &Value::Null, &Value::Null);
        let mut n = Nova::new(&ctx, Prefs::default(), true, false, false);
        let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1440., 900.));
        let mut t = 0.;
        let mut frame = |d: &mut Deck, events: Vec<Event>| {
            t += 0.08;
            let mut regions = vec![];
            let output = ctx.run(
                RawInput {
                    time: Some(t),
                    screen_rect: Some(bounds),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| d.frame(ui, &mut n, bounds, &mut regions));
                },
            );
            let label = output.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t)
                    if t.galley.text().ends_with(" px") && t.galley.text().contains('×') =>
                {
                    Some(t.galley.text())
                }
                _ => None,
            });
            if let Some(g) = d.gesture.as_ref().filter(|g| g.edge != 0) {
                let r = d.boxes().into_iter().find(|(k, _)| *k == g.key).unwrap().1;
                assert_eq!(label, Some(size_label(r, 1.).as_str()));
            } else {
                assert!(label.is_none());
            }
            regions
        };
        let mut gesture = |d: &mut Deck, p, q, button| {
            frame(d, vec![]);
            frame(d, vec![Event::PointerMoved(p)]);
            frame(
                d,
                vec![Event::PointerButton {
                    pos: p,
                    button,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                }],
            );
            if p != q {
                frame(d, vec![Event::PointerMoved(q)]);
            }
            frame(
                d,
                vec![Event::PointerButton {
                    pos: q,
                    button,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            frame(d, vec![])
        };
        use PointerButton::{Primary, Secondary};
        let settings = pos2(955., 863.);
        gesture(&mut d, settings, settings, Primary);
        assert_eq!(d.page, "settings");
        let pos = ctx
            .memory(|m| m.area_rect(Id::new("nova-dialog")))
            .unwrap()
            .min;
        gesture(&mut d, pos + vec2(120., 22.), pos + vec2(80., 75.), Primary);
        assert!(d.panel_pos.is_some());
        d.close();
        let before = d.boxes()[0].1;
        let p = before.left_top() + vec2(9., 9.);
        gesture(&mut d, p, p - vec2(64., 32.), Primary);
        let r = d.boxes()[0].1;
        assert_eq!(r.size(), before.size() + vec2(64., 32.));
        verify_boxes(&d);
        let t = r.left_top() + vec2(140., 280.);
        gesture(&mut d, t, t, Primary);
        assert_eq!(d.page, "queue");
        d.close();
        d.toolbar = false;
        let q = r.left_top() + vec2(44., 50.);
        let regions = gesture(&mut d, q, q, Secondary);
        assert!(d.menu.is_some());
        assert!(regions.len() >= 6);
        let menu = q + vec2(98., 85.);
        gesture(&mut d, menu, menu, Primary);
        assert!(d.toolbar && d.menu.is_none());
        gesture(&mut d, q, q, Secondary);
        assert!(d.menu.is_some());
        frame(&mut d, vec![Event::WindowFocused(false)]);
        assert!(d.menu.is_none());
        d.menu = Some((q, "player".into()));
        frame(
            &mut d,
            vec![
                Event::PointerButton {
                    pos: q - vec2(20., 20.),
                    button: Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::PointerGone,
            ],
        );
        assert!(d.menu.is_none());
    }
    fn verify_boxes(d: &Deck) {
        let list = d.boxes();
        for (i, (_, r)) in list.iter().enumerate() {
            for (_, b) in &list[..i] {
                assert!(clear(*r, &[*b]))
            }
        }
    }
}

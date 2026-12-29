//! Mod lifecycle. Lua returns render trees, never window handles or imperative system calls.
use super::*;
use crate::{
    native::Deck,
    widget_lua::{self, State},
    widget_spec::Widget,
};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub const SLOTS: [&str; 8] = [
    "kit0", "kit1", "kit2", "kit3", "kit4", "kit5", "kit6", "kit7",
];

#[derive(Debug)]
pub struct Mod {
    pub source: String,
    pub initial: Widget,
}

impl Mod {
    pub fn parse(source: String) -> Result<Self, String> {
        let initial = widget_lua::run(
            &source,
            &widget_view::inputs(None, 0),
            &mut State::new(),
            None,
        )?;
        Ok(Self { source, initial })
    }
}
impl std::ops::Deref for Mod {
    type Target = Widget;
    fn deref(&self) -> &Widget {
        &self.initial
    }
}

struct Runtime {
    tick: i32,
    last: Instant,
    view: Widget,
    fault: Option<String>,
}
#[derive(Default)]
pub struct Kit {
    pub catalog: Vec<Arc<Mod>>,
    pub external: Vec<Arc<Mod>>,
    pub errors: Vec<String>,
    pub selected: String,
    pub feedback: String,
    pub preview: Option<Box<Deck>>,
    pub event: Option<(String, i32)>,
    pub reveal: Option<String>,
    live: BTreeMap<String, Runtime>,
}

pub fn dir() -> PathBuf {
    crate::native::folder().join("widgets")
}
fn file(p: &Path) -> bool {
    p.file_name()
        .and_then(|v| v.to_str())
        .is_some_and(|s| s.to_ascii_lowercase().ends_with(".nova.lua"))
}
fn read(path: &Path) -> Result<Mod, String> {
    if !file(path) || !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err("Нужен обычный файл *.nova.lua".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(32769).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > 32768 {
        return Err("Файл больше 32 КиБ".into());
    }
    Mod::parse(
        String::from_utf8(
            bytes
                .strip_prefix(&[239, 187, 191])
                .unwrap_or(&bytes)
                .to_vec(),
        )
        .map_err(|_| "Нужна кодировка UTF-8")?,
    )
}

fn entries(root: &Path) -> Result<Vec<PathBuf>, String> {
    if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Нужна обычная папка без ссылок".into());
    }
    let mut paths = Vec::new();
    for (i, p) in fs::read_dir(root).map_err(|e| e.to_string())?.enumerate() {
        if i >= 512 {
            return Err("В папке больше 512 записей".into());
        }
        let p = p.map_err(|e| e.to_string())?.path();
        if file(&p) {
            paths.push(p)
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

pub fn load(path: &Path) -> (Vec<Arc<Mod>>, Vec<String>) {
    let mut mods: Vec<Arc<Mod>> = vec![];
    let mut errors = vec![];
    let files = if path.is_dir() {
        match entries(path) {
            Ok(v) => v,
            Err(e) => return (vec![], vec![e]),
        }
    } else {
        vec![path.to_owned()]
    };
    if files.len() > 32 {
        errors.push("Будут загружены только первые 32 файла *.nova.lua".into())
    }
    for path in files.into_iter().take(32) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match read(&path) {
            Ok(m) if mods.iter().any(|w| w.id == m.id) => {
                errors.push(format!("{name} — id {} уже занят", m.id))
            }
            Ok(m) => mods.push(Arc::new(m)),
            Err(e) => errors.push(format!("{name} — {e}")),
        }
    }
    (mods, errors)
}

pub fn export(spec: &Mod, path: &Path) -> Result<(), String> {
    if !file(path) {
        return Err("Используй расширение .nova.lua".into());
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "Файл уже есть. Выбери новое имя.".into()
            } else {
                e.to_string()
            }
        })?;
    f.write_all(spec.source.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}

impl Kit {
    pub fn builtins() -> Self {
        let mut kit = Self::default();
        for src in [
            include_str!("../../widgets/examples/local-time.nova.lua"),
            include_str!("../../widgets/examples/match.nova.lua"),
            include_str!("../../widgets/examples/performance.nova.lua"),
            include_str!("../../widgets/examples/practice.nova.lua"),
            include_str!("../../widgets/examples/now-playing.nova.lua"),
        ] {
            let mut item = Mod::parse(src.into()).expect("validated bundled mod");
            item.initial.id.insert_str(0, "nova-");
            kit.catalog.push(Arc::new(item));
        }
        kit
    }
    pub fn get(&self, id: &str) -> Option<Arc<Mod>> {
        self.catalog
            .iter()
            .chain(&self.external)
            .find(|spec| spec.id == id)
            .cloned()
    }
    pub fn fault(&self, id: &str) -> Option<&str> {
        self.live.get(id)?.fault.as_deref()
    }
    pub fn reset(&mut self, id: &str) {
        self.live.remove(id);
    }
    pub fn scrolls(&self, item: &Mod, r: Rect) -> bool {
        let view = self
            .live
            .get(&item.id)
            .map(|rt| &rt.view)
            .unwrap_or(&item.initial);
        widget_view::scrolls(view, r)
    }
    pub fn reload(&mut self, root: &Path) {
        let (files, mut errors) = if root.try_exists().unwrap_or(true) {
            load(root)
        } else {
            (vec![], vec![])
        };
        self.catalog.retain(|v| v.id.starts_with("nova-"));
        for item in files {
            let mut problems = vec![];
            widget_check::exercise(&item, &mut problems);
            if problems.is_empty() {
                self.catalog.push(item)
            } else {
                errors.push(problems.remove(0))
            }
        }
        self.errors = errors;
        self.feedback.clear();
        self.live.clear();
        self.preview = None;
    }
    pub fn install(&mut self, root: &Path, path: &Path) -> Result<(), String> {
        let item = Arc::new(read(path)?);
        widget_check::verify(std::slice::from_ref(&item)).map_err(|e| e.join("\n"))?;
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        if entries(root)?.len() >= 32 {
            return Err("В папке уже 32 мода".into());
        }
        if load(root).0.iter().any(|v| v.id == item.id) {
            return Err(
                "Этот id уже занят. Измени id в коде или обнови файл в папке модов.".into(),
            );
        }
        export(&item, &root.join(format!("mod-{}.nova.lua", item.id)))?;
        self.reload(root);
        self.selected = item.id.clone();
        Ok(())
    }
}

fn evaluate(
    item: &Mod,
    n: Option<&Nova>,
    runtime: &mut Runtime,
    state: &mut State,
    event: Option<(&str, i32)>,
) -> Result<(), String> {
    let inputs = widget_view::inputs(n, runtime.tick);
    let mut next = state.clone();
    let mut view = widget_lua::run(&item.source, &inputs, &mut next, event)?;
    if item.id.strip_prefix("nova-").unwrap_or(&item.id) != view.id {
        return Err("id мода должен быть постоянным".into());
    }
    view.id.clone_from(&item.id);
    runtime.view = view;
    *state = next;
    Ok(())
}
pub fn draw(ui: &mut Ui, r: Rect, mut n: Option<&mut Nova>, d: &mut Deck, item: &Mod) {
    let id = &item.id;
    let mut runtime = d.kit.live.remove_entry(id);
    let first = runtime.is_none();
    let (cache_key, mut runtime) = runtime.take().unwrap_or_else(|| {
        (
            id.clone(),
            Runtime {
                tick: 0,
                last: Instant::now(),
                view: item.initial.clone(),
                fault: None,
            },
        )
    });
    if runtime.fault.is_none() && (first || runtime.last.elapsed() >= Duration::from_secs(1)) {
        runtime.last = if first || runtime.last.elapsed() >= Duration::from_secs(2) {
            Instant::now()
        } else {
            runtime.last + Duration::from_secs(1)
        };
        if !first {
            runtime.tick = runtime.tick.saturating_add(1)
        }
        let state = d.widget_values.entry(id.clone()).or_default();
        runtime.fault = evaluate(
            item,
            n.as_deref(),
            &mut runtime,
            state,
            (!first).then_some(("tick", 1)),
        )
        .err();
    }
    if runtime.fault.is_none() {
        let before = ui
            .input(|i| i.pointer.any_down() || !i.events.is_empty())
            .then(|| d.widget_values.get(id).cloned().unwrap_or_default());
        d.kit.event = None;
        widget_view::draw(ui, r, n.as_deref_mut(), d, &runtime.view);
        if let Some((key, value)) = d.kit.event.take() {
            let state = d.widget_values.entry(id.clone()).or_default();
            if let Err(e) = evaluate(item, n.as_deref(), &mut runtime, state, Some((&key, value))) {
                if let Some(before) = before {
                    *state = before;
                }
                runtime.fault = Some(e);
            }
            ui.ctx().request_repaint();
        }
    } else {
        let body = r.shrink(12.);
        txt(
            ui,
            at(body, 0., 0., body.width(), 24.),
            &item.title,
            13.,
            true,
            INK,
        );
        txt(
            ui,
            at(body, 0., 28., body.width(), 24.),
            "Ошибка мода",
            12.,
            false,
            d.ac,
        );
        let b = at(body, 0., 60., body.width(), 32.);
        fill(ui, b, 8, HOVER);
        if tap(ui, b, id) {
            d.kit.selected = id.clone();
            d.open("kit-detail")
        }
        center(ui, b, "Подробнее", 12., INK);
    }
    d.kit.live.insert(cache_key, runtime);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widget_install_check_update_and_recovery() {
        let root = std::env::temp_dir().join(format!(
            "nova-mod-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let mods = root.join("installed");
        let external = root.join("Тест с пробелами.nova.lua");
        let sample = include_str!("../../widgets/examples/match.nova.lua");
        fs::write(&external, format!("\u{feff}{sample}")).unwrap();
        let mut kit = Kit::builtins();
        kit.install(&mods, &external).unwrap();
        assert!(kit.install(&mods, &external).is_err());
        assert_eq!(kit.get("match").unwrap().source, sample);
        assert!(kit.get("nova-match").is_some());
        let path = mods.join("mod-match.nova.lua");
        fs::write(&path, sample.replace("Счёт матча", "Турнир")).unwrap();
        fs::write(mods.join("bad.nova.lua"), "while true do end").unwrap();
        fs::write(
            mods.join("c.nova.lua"),
            sample
                .replace("id = \"match\"", "id = \"failed\"")
                .replace("assert(score(ctx) == \"Ничья\")", "assert(false)"),
        )
        .unwrap();
        kit.reload(&mods);
        assert_eq!(kit.get("match").unwrap().title, "Турнир");
        assert!(kit.get("failed").is_none());
        assert_eq!(kit.errors.len(), 2);
        fs::write(&external, "return os.time()").unwrap();
        assert!(kit.install(&mods, &external).is_err());
        assert_eq!(entries(&mods).unwrap().len(), 3);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn widget_real_click_runs_lua_and_failed_events_keep_previous_state() {
        let ctx = Context::default();
        setup(&ctx);
        let mut deck = Deck::default();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(280., 160.));
        let p = r.center() + vec2(0., 13.);
        let item = Mod::parse(
            r#"return {api=1,id="click",title="Test",
            on_event=function(ctx,key,value)
                ctx.state.n=(ctx.state.n or 0)+value
                assert(ctx.state.n<2)
            end,
            render=function(ctx) return {ui.button("Round","add")} end}"#
                .to_owned(),
        )
        .unwrap();
        let frame = |d: &mut Deck, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(r),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default()
                        .frame(Frame::NONE)
                        .show(ctx, |ui| draw(ui, r, None, d, &item));
                },
            );
        };
        frame(&mut deck, vec![]);
        for fail in [false, true] {
            frame(&mut deck, vec![Event::PointerMoved(p)]);
            for pressed in [true, false] {
                frame(
                    &mut deck,
                    vec![Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            assert_eq!(deck.widget_values["click"]["n"], 1);
            assert_eq!(deck.kit.fault("click").is_some(), fail);
            assert!(deck.kit.event.is_none());
        }
    }
}

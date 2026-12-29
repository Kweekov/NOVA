//! Native floating panel contents. All selection lists expand inside the window
//! region so their hit rectangles never leak out onto the Windows desktop.
use super::*;
use crate::{gpu_player::fader, gpu_tiles, native::Deck};
use serde_json::json;
use std::collections::HashSet;
#[path = "widget_panels.rs"]
mod widget_panels;
#[path = "workshop.rs"]
pub(crate) mod workshop;

// name, accent, ink, plate, glow, in sRGB
pub const PALETTES: [(&str, u32, u32, u32, u32); 12] = [
    ("Коралл", 0xff9971, 0x130f14, 0x46232c, 0xbe473b),
    ("Лагуна", 0xa2eed8, 0x0e2028, 0x163e4b, 0x428a91),
    ("Лёд", 0x94d4ff, 0x101820, 0x1c3455, 0x4579b8),
    ("Ирис", 0xc2aaff, 0x171327, 0x302556, 0x785cce),
    ("Сакура", 0xffb3cf, 0x23141d, 0x562945, 0xbd5f8a),
    ("Янтарь", 0xffcb75, 0x20170e, 0x553019, 0xac613e),
    ("Хвоя", 0xb6e895, 0x111e1a, 0x163e34, 0x50866a),
    ("Неон", 0x7cf6ef, 0x0e1427, 0x272050, 0x6d47b1),
    ("Графит", 0xececeb, 0x141519, 0x32353c, 0x656c76),
    ("Пульсар", 0xff826e, 0x1e101a, 0x53172d, 0xab2743),
    ("Полночь", 0x93aaff, 0x10132c, 0x1e2555, 0x394f9c),
    ("Песок", 0xe8d5b9, 0x201c19, 0x51433c, 0x998373),
];

#[derive(Default)]
pub struct Forms {
    tab: usize,
    page: String,
    expanded: &'static str,
    site_name: String,
    site_url: String,
    query: String,
    last_local: usize,
    open_devices: HashSet<String>,
    editing: String,
    name: String,
    draft: Vec<ChannelEdit>,
    confirm: bool,
    process_for: String,
    process: String,
    show_process: bool,
}
struct ChannelEdit {
    key: String,
    name: String,
    device: String,
    level: prefs::Level,
    enabled: bool,
}

const HEAD: &str = "\u{e7f6}";
const AUDIO: &str = "\u{e995}";
const SILENT: &str = "\u{e74f}";
const EXPAND: &str = "\u{e740}";
const FOLD: &str = "\u{e70e}";
const DOWN: &str = "\u{e70d}";
const REFRESH: &str = "\u{e72c}";
const SITE: &str = "\u{e774}";
const EDIT: &str = "\u{e70f}";
const SLIDERS: &str = "\u{e9e9}";
fn sub() -> Color32 {
    Color32::from_white_alpha(180)
}
fn thin() -> Color32 {
    Color32::from_white_alpha(22)
}
fn border(ui: &Ui, r: Rect, rad: u8, color: Color32) {
    ui.painter()
        .rect_stroke(r, rad, Stroke::new(1_f32, color), StrokeKind::Inside);
}
fn line(ui: &Ui, r: Rect) {
    ui.painter()
        .hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1_f32, thin()));
}
fn info(ui: &mut Ui, msg: &str) {
    if msg.is_empty() {
        return;
    }
    ui.add_space(5.);
    ui.add(
        egui::Label::new(
            RichText::new(msg)
                .size(12.)
                .color(sub())
                .line_height(Some(17.)),
        )
        .wrap()
        .selectable(false),
    );
    ui.add_space(5.);
}
fn section(ui: &mut Ui, name: &str) {
    let r = row(ui, 32.);
    txt(ui, r.translate(vec2(0., 2.)), name, 13., true, INK);
}
fn field_panel(
    ui: &mut Ui,
    id: &str,
    value: &mut String,
    ph: &str,
    focus: bool,
    limit: usize,
    ac: Color32,
) -> Response {
    let r = row(ui, 41.).shrink2(vec2(0., 3.));
    fill(ui, r, 9, Color32::from_white_alpha(10));
    let res = ui.place(
        r.shrink2(vec2(10., 7.)),
        TextEdit::singleline(value)
            .id(ui.id().with(id))
            .char_limit(limit)
            .font(FontId::proportional(13.))
            .hint_text(ph)
            .frame(false)
            .desired_width(r.width() - 20.),
    );
    if focus {
        res.request_focus()
    }
    border(ui, r, 9, if res.has_focus() { ac } else { thin() });
    res
}
fn action(ui: &Ui, r: Rect, s: &str, ic: &str, main: Option<(Color32, Color32)>) -> bool {
    let (bg, fg) = main.unwrap_or((Color32::from_white_alpha(9), INK));
    fill(ui, r, 9, bg);
    if main.is_none() {
        border(ui, r, 9, thin())
    }
    let click = tap(ui, r, s);
    let sz = if main.is_some() { 13. } else { 12. };
    let label = ui.painter().layout_no_wrap(
        s.to_owned(),
        FontId::new(sz, FontFamily::Name("boss".into())),
        fg,
    );
    let off = if ic.is_empty() { 0. } else { 20. };
    let w = (label.size().x + off).min(r.width() - 6.);
    let start = r.center().x - w * 0.5;
    if off > 0. {
        glyph(
            ui,
            Rect::from_center_size(pos2(start + 7., r.center().y), vec2(16., 16.)),
            ic,
            14.,
            fg,
        );
    }
    txt(
        ui,
        Rect::from_min_size(
            pos2(start + off, r.top()),
            vec2((w - off + 1.).max(1.), r.height()),
        ),
        s,
        sz,
        true,
        fg,
    );
    click
}
fn button(ui: &mut Ui, label: &str, ic: &str) -> bool {
    ui.add_space(6.);
    let r = row(ui, 32.);
    action(ui, r, label, ic, None)
}
fn primary(ui: &mut Ui, d: &Deck, label: &str, ic: &str) -> bool {
    ui.add_space(6.);
    let r = row(ui, 36.);
    action(ui, r, label, ic, Some((d.ac, d.ink)))
}
fn group(ui: &mut Ui, items: &[(&str, &str)]) -> Option<usize> {
    ui.add_space(6.);
    let r = row(ui, 32.);
    let w = (r.width() + 5.) / items.len() as f32;
    let mut choice = None;
    for (i, (title, ic)) in items.iter().enumerate() {
        if action(ui, at(r, i as f32 * w, 0., w - 5., 32.), title, ic, None) {
            choice = Some(i)
        }
    }
    choice
}
fn switch(ui: &Ui, d: &Deck, r: Rect, enabled: bool) {
    let b = at(r, r.width() - 34., (r.height() - 20.) / 2., 34., 20.);
    fill(
        ui,
        b,
        10,
        if enabled {
            d.ac
        } else {
            Color32::from_white_alpha(65)
        },
    );
    ui.painter().circle_filled(
        b.center() + vec2(if enabled { 7. } else { -7. }, 0.),
        7.5,
        if enabled { d.ink } else { INK },
    );
}
fn onoff(ui: &mut Ui, d: &Deck, label: &str, enabled: bool) -> bool {
    let r = row(ui, 35.);
    let resp = hit(ui, r, label);
    txt(
        ui,
        at(r, 0., 0., r.width() - 41., 35.),
        label,
        13.,
        true,
        if resp.hovered() { d.ac } else { INK },
    );
    switch(ui, d, r, enabled);
    line(ui, r);
    resp.clicked()
}
fn setting(ui: &mut Ui, n: &mut Nova, d: &mut Deck, label: &str, key: &str, v: bool) {
    if onoff(ui, d, label, v) {
        d.cmd(n, ui, "setting", json!({"key":key,"on":!v}));
    }
}
fn choose(
    ui: &mut Ui,
    d: &mut Deck,
    id: &'static str,
    caption: &str,
    values: &[String],
    index: usize,
) -> Option<usize> {
    let b = row(ui, 41.).shrink2(vec2(0., 3.));
    let r = if caption.is_empty() {
        b
    } else {
        txt(ui, b, caption, 13., true, INK);
        at(b, b.width() * 0.49, 0., b.width() * 0.51, b.height())
    };
    let active = d.forms.expanded == id;
    fill(ui, r, 9, Color32::from_white_alpha(11));
    border(ui, r, 9, if active { d.ac } else { thin() });
    txt(
        ui,
        at(r, 10., 0., r.width() - 37., 35.),
        values
            .get(index)
            .map(String::as_str)
            .unwrap_or("Не выбрано"),
        13.,
        false,
        INK,
    );
    glyph(
        ui,
        at(r, r.width() - 27., 0., 25., 35.),
        if active { FOLD } else { DOWN },
        11.,
        INK,
    );
    if tap(ui, r, id) {
        d.forms.expanded = if active { "" } else { id }
    }
    if !active {
        return None;
    }
    let mut picked = None;
    ScrollArea::vertical()
        .id_salt(("choices", id))
        .auto_shrink([false, true])
        .max_height(155.)
        .show_rows(ui, 30., values.len(), |ui, range| {
            for i in range {
                let r = row(ui, 30.);
                if index == i {
                    fill(ui, r, 7, d.ac.gamma_multiply(0.13));
                    glyph(ui, at(r, r.width() - 27., 0., 27., 30.), OK, 14., d.ac)
                }
                txt(
                    ui,
                    at(r, 10., 0., r.width() - 39., 30.),
                    &values[i],
                    12.5,
                    true,
                    if index == i { d.ac } else { INK },
                );
                if tap(ui, r, &values[i]) {
                    picked = Some(i)
                }
            }
        });
    if picked.is_some() {
        d.forms.expanded = ""
    }
    picked
}
pub fn panel(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    ui.visuals_mut().text_cursor.stroke.color = d.ac;
    ui.visuals_mut().selection.bg_fill = d.ac.gamma_multiply(0.3);
    let first = d.forms.page != d.page || d.focus_panel;
    if first {
        d.forms.expanded = "";
        if d.page == "launch" && d.forms.page != "site" {
            d.forms.query.clear()
        }
        d.forms.page.clone_from(&d.page);
    }
    match d.page.as_str() {
        "kit" | "kit-detail" => widget_panels::show(ui, n, d, first),
        "workshop" | "workshop-detail" => workshop::show(ui, n, d),
        "settings" if n.mod_ui.has("settings") => {
            let r = row(ui, 352.);
            mod_ui::show(ui, r, n, d, "settings");
        }
        "settings" => settings(ui, n, d),
        "launch" => launch(ui, n, d, first),
        "site" => site(ui, n, d, first),
        "queue" => music(ui, n, d),
        "audio" => mixer(ui, n, d),
        "duck" => duck(ui, n, d),
        "profiles" => profiles(ui, n, d),
        "edit" => editor(ui, n, d, first),
        "games" => games_panel(ui, n, d),
        "system" | "stats" => stats(ui, n, d),
        "theme" => palette(ui, n, d),
        "manage" => manage(ui, d),
        "help" => help(ui, d),
        _ => {}
    }
}
fn settings(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    let r = row(ui, 35.);
    fill(ui, r, 11, Color32::from_black_alpha(62));
    let w = (r.width() - 3.) / 4.;
    for (i, s) in ["Общие", "Островок", "Клавиши", "Версия"]
        .iter()
        .enumerate()
    {
        let cell = at(r, 3. + i as f32 * w, 3., w - 3., 29.);
        let active = d.forms.tab == i;
        if active {
            fill(ui, cell, 8, d.plate);
            border(ui, cell, 8, thin())
        }
        center(ui, cell, s, 12., if active { d.ac } else { sub() });
        if tap(ui, cell, s) {
            d.forms.tab = i;
            d.forms.expanded = ""
        }
    }
    ui.add_space(6.);
    match d.forms.tab {
        0 => {
            if onoff(ui, d, "Панель виджетов · T", d.toolbar) {
                d.toolbar = !d.toolbar
            }
            setting(ui, n, d, "Автозапуск в трее с Windows", "startup", n.boot);
            setting(ui, n, d, "Поверх других окон", "top", n.p.top);
            setting(ui, n, d, "Плавные анимации", "motion", n.p.motion);
            setting(
                ui,
                n,
                d,
                "HD-обложки из кэша Яндекс Музыки",
                "art",
                n.p.hd_art,
            );
            if button(ui, "Перенести на другой монитор", EXPAND) {
                d.cmd(n, ui, "monitor", json!({}));
            }
            if let Some(i) = group(ui, &[("Микшер", HEAD), ("Игры", PAD)]) {
                d.open(["audio", "games"][i])
            }
        }
        1 => {
            setting(ui, n, d, "Показывать островок", "island", n.p.island);
            setting(ui, n, d, "Громкость колёсиком", "wheel", n.p.island_wheel);
            setting(ui, n, d, "Скрывать в играх", "hide", n.p.hide_in_games);
            info(ui, "Перетаскивай островок мышью между мониторами.");
            if button(
                ui,
                if n.p.island_position.is_some() {
                    "Вернуть на монитор NOVA"
                } else {
                    "Следует за окном NOVA"
                },
                EXPAND,
            ) {
                d.cmd(n, ui, "setting", json!({"key":"follow"}));
            }
        }
        2 => {
            section(ui, "Открыть NOVA");
            if let Some(i) = choose(
                ui,
                d,
                "hotkey",
                "",
                &[
                    "Ctrl + Alt + Space".into(),
                    "Ctrl + Alt + N".into(),
                    "Ctrl + Shift + Space".into(),
                ],
                n.p.hotkey as usize,
            ) {
                d.cmd(n, ui, "setting", json!({"key":"hotkey","value":i}));
            }
            for (s, key) in [
                ("Островок", "Ctrl + Alt + I"),
                ("Запуск", "Ctrl + Alt + K"),
                ("Игровой режим", "Ctrl + Alt + G"),
                ("Панель виджетов", "T"),
                ("Сетка", "G"),
                ("Привязка", "S"),
            ] {
                let b = row(ui, 35.);
                txt(ui, b, s, 13., true, INK);
                ui.painter().text(
                    b.right_center(),
                    Align2::RIGHT_CENTER,
                    key,
                    FontId::proportional(12.),
                    d.ac,
                );
                line(ui, b)
            }
        }
        _ => {
            setting(
                ui,
                n,
                d,
                "Автоматические обновления",
                "updates",
                n.p.updates,
            );
            info(
                ui,
                if n.updates.label.is_empty() {
                    "Обновления из GitHub Releases"
                } else {
                    &n.updates.label
                },
            );
            let ready = n.updates.ready();
            let busy = n.updates.busy();
            if primary(
                ui,
                d,
                if ready {
                    "Установить и перезапустить"
                } else if busy {
                    "Проверяю…"
                } else {
                    "Проверить обновления"
                },
                REFRESH,
            ) && !busy
            {
                d.cmd(
                    n,
                    ui,
                    if ready {
                        "installUpdate"
                    } else {
                        "checkUpdate"
                    },
                    json!({}),
                );
            }
            info(
                ui,
                "После загрузки NOVA проверит подпись обновления. Установка произойдёт при выходе из программы.",
            );
        }
    }
    ui.add_space(12.);
    let b = row(ui, 1.);
    line(ui, b);
    ui.add_space(8.);
    let b = row(ui, 27.);
    txt(
        ui,
        b,
        concat!("NOVA ", env!("CARGO_PKG_VERSION")),
        11.,
        true,
        sub(),
    );
    let exit = at(b, b.width() - 124., 0., 124., 27.);
    glyph(ui, at(exit, 0., 0., 24., 27.), X, 12., sub());
    txt(
        ui,
        at(exit, 26., 0., 98., 27.),
        "Выйти из NOVA",
        12.,
        true,
        sub(),
    );
    if tap(ui, exit, "quit") {
        d.cmd(n, ui, "quit", json!({}));
    }
}

fn launch(ui: &mut Ui, n: &mut Nova, d: &mut Deck, first: bool) {
    let search = field_panel(
        ui,
        "search",
        &mut d.forms.query,
        "Поиск программ и игр",
        first,
        180,
        d.ac,
    );
    if let Some(i) = group(
        ui,
        &[("Программа", ADD), ("Сайт", SITE), ("Обновить", REFRESH)],
    ) {
        match i {
            0 => {
                d.cmd(n, ui, "pick", json!({}));
            }
            1 => {
                d.forms.site_name.clear();
                d.forms.site_url.clear();
                d.open("site");
                return;
            }
            _ => {
                d.cmd(n, ui, "rescan", json!({}));
            }
        }
    }
    ui.add_space(8.);
    let q = d.forms.query.trim().to_lowercase();
    let mut list = Vec::new();
    let pinned = gpu_tiles::launchers(n);
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    // Pinned entries win over aliases from the desktop and Start menu.
    for (id, name) in &pinned {
        if let Some(e) = n.items.iter().find(|e| e.id == *id) {
            names.insert(if e.identity.is_empty() {
                e.id.as_str()
            } else {
                e.identity.as_str()
            });
        }
        if ids.insert(id.as_str()) && name.to_lowercase().contains(&q) {
            list.push((id.clone(), name.clone(), true))
        }
    }
    for e in &n.items {
        if ids.insert(e.id.as_str())
            && names.insert(if e.identity.is_empty() {
                e.id.as_str()
            } else {
                e.identity.as_str()
            })
            && e.name.to_lowercase().contains(&q)
        {
            list.push((e.id.clone(), e.name.clone(), false))
        }
    }
    for (id, name, _) in native::TOOLS {
        if ids.insert(id) && name.to_lowercase().contains(&q) {
            list.push((id.into(), name.into(), false))
        }
    }
    for id in n.p.sites.keys() {
        let name = id.trim_start_matches("site:");
        if ids.insert(id) && name.to_lowercase().contains(&q) {
            list.push((id.clone(), name.into(), false))
        }
    }
    if list.is_empty() {
        info(ui, "Нет совпадений");
        return;
    }
    if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
        run(n, ui, d, &list[0].0);
        return;
    }
    let mut scroll = ScrollArea::vertical()
        .id_salt("programs")
        .auto_shrink([false, true])
        .max_height(359.);
    if search.changed() || first {
        scroll = scroll.vertical_scroll_offset(0.)
    }
    scroll.show_rows(ui, 40., list.len(), |ui, range| {
        for i in range {
            let (id, name, pin) = &list[i];
            let r = row(ui, 40.);
            let w = r.width();
            line(ui, r);
            let website = id.starts_with("site:");
            let main = at(r, 0., 2., w - if website { 66. } else { 33. }, 36.);
            if tap(ui, main, id) {
                run(n, ui, d, id);
                break;
            }
            gpu_tiles::badge(ui, at(r, 2., 5., 29., 29.), n, d, id, name);
            txt(
                ui,
                at(r, 40., 0., main.width() - 43., 40.),
                name,
                13.,
                true,
                INK,
            );
            if website && icon(ui, at(r, w - 61., 5., 28., 30.), X, "Удалить ссылку", sub())
            {
                d.cmd(n, ui, "removeSite", json!({"key":id}));
            }
            if icon(
                ui,
                at(r, w - 31., 5., 28., 30.),
                if *pin { OK } else { ADD },
                if *pin {
                    "Открепить"
                } else {
                    "Закрепить"
                },
                if *pin { d.ac } else { INK },
            ) {
                d.cmd(n, ui, "pin", json!({"key":id}));
            }
        }
    });
}
fn run(n: &mut Nova, ui: &Ui, d: &mut Deck, id: &str) {
    d.cmd(n, ui, "run", json!({"key":id}));
    d.close()
}
fn site(ui: &mut Ui, n: &mut Nova, d: &mut Deck, first: bool) {
    field_panel(
        ui,
        "site-name",
        &mut d.forms.site_name,
        "Название",
        first,
        45,
        d.ac,
    );
    let url_input = field_panel(
        ui,
        "site-url",
        &mut d.forms.site_url,
        "https://",
        false,
        2047,
        d.ac,
    );
    if primary(ui, d, "Закрепить", ADD)
        || (url_input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
    {
        let url = d.forms.site_url.trim();
        let name = d.forms.site_name.trim();
        if name.is_empty() || !native::valid_site(url) {
            n.note("Укажи название и адрес сайта с https:// или http://");
            return;
        }
        let v = json!({"key":name,"url":url});
        d.cmd(n, ui, "addsite", v);
        d.forms.query.clear();
        d.back()
    }
}
fn transport(ui: &Ui, r: Rect, ic: &str, tip: &str, can: bool, main: bool, d: &Deck) -> bool {
    if main {
        fill(ui, r, 15, d.ac)
    }
    let color = if main { d.ink } else { INK };
    let clicked = can && tap(ui, r, tip);
    glyph(
        ui,
        r,
        ic,
        14.,
        if can {
            color
        } else {
            color.gamma_multiply(0.35)
        },
    );
    clicked
}
fn music(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    let mut sources = vec!["Автоматически".into()];
    sources.extend(n.m.sources.iter().cloned());
    let local = d.current.is_some();
    let local_index = sources.len();
    if !d.files.is_empty() {
        sources.push(format!("Мои файлы · {}", d.files.len()))
    }
    let current = if local {
        local_index
    } else {
        n.m.selected.map_or(0, |i| i + 1)
    };
    if let Some(i) = choose(ui, d, "source", "", &sources, current) {
        if i == local_index {
            if !local {
                let i = d.forms.last_local.min(d.files.len().saturating_sub(1));
                d.cmd(n, ui, "track", json!({"value":i}));
            }
        } else {
            if let Some(previous) = d.current {
                d.forms.last_local = previous;
            }
            d.cmd(n, ui, "source", json!({"value":i.checked_sub(1)}));
        }
    }
    let m = &n.m;
    let active = local || !m.source.is_empty() || !m.title.is_empty();
    if active {
        ui.add_space(9.);
        let r = row(ui, 46.);
        let thumb = at(r, 0., 0., 46., 46.);
        if let Some(t) = n
            .cover
            .clone()
            .or_else(|| gpu_player::landscape(ui.ctx(), d.current))
        {
            tex(ui, thumb, &t, 10)
        } else {
            fill(ui, thumb, 10, HOVER);
            glyph(ui, thumb, "\u{e8d6}", 18., d.ac)
        }
        let description = if local {
            "На этом устройстве".into()
        } else if m.artist.is_empty() || m.artist == m.source {
            m.source.clone()
        } else {
            format!("{} · {}", m.artist, m.source)
        };
        let name = if m.title.is_empty() {
            &m.source
        } else {
            &m.title
        };
        txt(
            ui,
            at(r, 55., 3., r.width() - 157., 21.),
            name,
            14.,
            true,
            INK,
        );
        txt(
            ui,
            at(r, 55., 25., r.width() - 157., 17.),
            &description,
            12.,
            false,
            sub(),
        );
        let keys = [
            ("prev", "\u{e892}", "Предыдущий трек", m.can_prev),
            (
                "play",
                if m.playing { "\u{e769}" } else { PLAY },
                if m.playing {
                    "Пауза"
                } else {
                    "Воспроизвести"
                },
                m.can_toggle,
            ),
            ("next", "\u{e893}", "Следующий трек", m.can_next),
        ];
        for (i, (key, ic, label, can)) in keys.iter().enumerate() {
            if transport(
                ui,
                at(r, r.width() - 96. + 33. * i as f32, 8., 30., 30.),
                ic,
                label,
                *can,
                i == 1,
                d,
            ) {
                d.cmd(n, ui, key, json!({}));
            }
        }
        ui.add_space(8.);
    }
    if local {
        let selected = d.current.unwrap_or_default();
        info(
            ui,
            &format!(
                "Мои файлы · {} из {} · до выхода из NOVA",
                selected + 1,
                d.files.len()
            ),
        );
        ScrollArea::vertical()
            .max_height(174.)
            .auto_shrink([false, true])
            .id_salt("song-list")
            .show_rows(ui, 36., d.files.len(), |ui, range| {
                for i in range {
                    let b = row(ui, 36.);
                    let active = i == selected;
                    let title = d.files[i].file_stem().unwrap_or_default().to_string_lossy();
                    if active {
                        fill(ui, b, 8, HOVER)
                    }
                    let color = if active { d.ac } else { INK };
                    txt(
                        ui,
                        at(b, 8., 0., b.width() - 44., 36.),
                        &title,
                        13.,
                        true,
                        color,
                    );
                    glyph(
                        ui,
                        at(b, b.width() - 31., 0., 29., 36.),
                        if active && n.m.playing {
                            "\u{e769}"
                        } else {
                            PLAY
                        },
                        14.,
                        color,
                    );
                    if tap(ui, b, &title) {
                        if active {
                            d.cmd(n, ui, "play", json!({}));
                        } else {
                            d.cmd(n, ui, "track", json!({"value":i}));
                        }
                    }
                }
            });
    } else if active {
        let canonical = |value: &str| {
            let norm = value
                .to_lowercase()
                .trim_end_matches(".exe")
                .replace([' ', '.', '_', '-'], "");
            if norm == "яндексмузыка" {
                "yandexmusic".to_owned()
            } else {
                norm
            }
        };
        let source = canonical(&n.m.source);
        if !source.is_empty()
            && let Some(app) = n.items.iter().find(|e| canonical(&e.name) == source)
        {
            let label = if source == "yandexmusic" {
                "Открыть Яндекс Музыку".to_string()
            } else {
                format!("Открыть {}", app.name)
            };
            if button(ui, &label, EXPAND) {
                let id = app.id.clone();
                run(n, ui, d, &id);
                return;
            }
        }
        if n.m.can_shuffle
            && button(
                ui,
                if n.m.shuffled {
                    "Вперемешку ✓"
                } else {
                    "Вперемешку"
                },
                "",
            )
        {
            d.cmd(n, ui, "shuffle", json!({}));
        }
        if n.m.can_repeat
            && button(
                ui,
                ["Без повтора", "Повтор списка", "Один трек"][n.m.repeat.min(2) as usize],
                "",
            )
        {
            d.cmd(n, ui, "repeat", json!({}));
        }
        ui.add_space(8.);
        let timer = if n.m.sleep_seconds > 0 {
            format!("Отключить · {}", media::time(n.m.sleep_seconds as f64))
        } else {
            "Выключен".to_string()
        };
        if let Some(i) = choose(
            ui,
            d,
            "sleep",
            "Таймер сна",
            &[timer, "15 мин".into(), "30 мин".into(), "1 час".into()],
            0,
        ) {
            let minutes = [0, 15, 30, 60][i];
            d.cmd(n, ui, "sleep", json!({"value":minutes}));
        }
        info(
            ui,
            if !n.m.error.is_empty() {
                &n.m.error
            } else if source == "yandexmusic" {
                "Очередь треков открывается в плеере Яндекс Музыки."
            } else {
                "Следующие треки доступны в самом плеере."
            },
        );
    } else {
        info(
            ui,
            if n.m.error.is_empty() {
                "Включи музыку в приложении или добавь свои файлы."
            } else {
                &n.m.error
            },
        );
    }
    if button(ui, "Добавить аудиофайлы", ADD) {
        d.cmd(n, ui, "files", json!({}));
    }
}

fn mixer(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    section(ui, "Устройство вывода");
    let list =
        n.s.outputs
            .iter()
            .map(|o| o.name.clone())
            .collect::<Vec<_>>();
    let current =
        n.s.outputs
            .iter()
            .position(|o| o.id == n.s.device_id)
            .unwrap_or(0);
    if let Some(i) = choose(ui, d, "device", "", &list, current) {
        let key = n.s.outputs[i].id.clone();
        d.cmd(n, ui, "output", json!({"key":key}));
    }
    info(ui, "Клик по имени выключает звук. Звезда закрепляет канал.");
    let mut groups = Vec::<(String, Vec<usize>)>::new();
    for (i, c) in n.s.apps.iter().enumerate() {
        let key = c.key.split('|').next().unwrap_or_default();
        if let Some((_, entries)) = groups.iter_mut().find(|(k, _)| k == key) {
            entries.push(i);
        } else {
            groups.push((key.to_owned(), vec![i]));
        }
    }
    groups.sort_by_key(|(key, _)| key != &n.s.device_id);
    if groups.is_empty() {
        info(ui, "Запусти музыку или игру, чтобы увидеть каналы.")
    }
    for (key, entries) in groups {
        if !n.s.device_id.is_empty() && key != n.s.device_id {
            let r = row(ui, 32.);
            let open = d.forms.open_devices.contains(&key);
            glyph(
                ui,
                at(r, 0., 0., 20., 32.),
                if open { DOWN } else { GO },
                11.,
                sub(),
            );
            txt(
                ui,
                at(r, 23., 0., r.width() - 26., 32.),
                &format!("{} · {}", n.s.apps[entries[0]].device, entries.len()),
                12.,
                true,
                sub(),
            );
            if tap(ui, r, &key) {
                if open {
                    d.forms.open_devices.remove(&key);
                } else {
                    d.forms.open_devices.insert(key);
                }
            }
            if !open {
                continue;
            }
        }
        for i in entries {
            let r = row(ui, 59.);
            if !ui.is_rect_visible(r) {
                continue;
            }
            let c = &n.s.apps[i];
            let pin = n.p.mix_pins.contains(&c.key);
            let name = at(r, 0., 3., r.width() - 36., 24.);
            let silent = c.muted;
            let duck = n.s.ducking && n.p.sound.target(&c.app);
            let level = if silent {
                0.
            } else if duck {
                c.volume * n.s.gain
            } else {
                c.volume
            };
            let colour = if silent {
                sub()
            } else if duck {
                d.ac
            } else {
                INK
            };
            let muting = tap(ui, name, &c.key);
            glyph(
                ui,
                at(name, 0., 0., 18., 24.),
                if silent { SILENT } else { AUDIO },
                14.,
                colour,
            );
            txt(
                ui,
                at(name, 23., 0., name.width() - 25., 24.),
                &c.name,
                13.,
                true,
                colour,
            );
            let adjust = fader(
                ui,
                at(r, 0., 30., r.width() - 38., 21.),
                d.ac,
                &c.key,
                level,
                if silent || level <= 0. { 0. } else { c.peak },
            );
            let pinning = icon(
                ui,
                at(r, r.width() - 29., 15., 29., 29.),
                if pin { STARRED } else { STAR },
                if pin {
                    "Открепить канал"
                } else {
                    "Закрепить канал"
                },
                if pin { d.ac } else { sub() },
            );
            line(ui, r);
            if muting || pinning || adjust.is_some() {
                let key = c.key.clone();
                if muting {
                    d.cmd(n, ui, "mute", json!({"key":key,"on":!silent}));
                }
                if pinning {
                    d.cmd(n, ui, "mixpin", json!({"key":key}));
                }
                if let Some(percent) = adjust {
                    d.cmd(n, ui, "volume", json!({"key":key,"value":percent}));
                }
            }
        }
    }
    info(ui, &n.s.error);
    if button(ui, "Автоприглушение", SLIDERS) {
        d.open("duck")
    }
}
fn name_for(snapshot: &audio::Snapshot, id: &str) -> String {
    if let Some(app) = snapshot.apps.iter().find(|a| a.app == id) {
        return app.name.clone();
    }
    match id {
        "discord" => "Discord",
        "teamspeak" => "TeamSpeak",
        "steam" => "Steam",
        "яндекс музыка" => "Яндекс Музыка",
        "spotify" => "Spotify",
        "system" => "Система",
        _ => id,
    }
    .to_owned()
}
fn duck_apps(n: &Nova) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    n.s.apps
        .iter()
        .map(|a| a.app.clone())
        .chain(n.p.pilot_apps.keys().cloned())
        .chain(n.p.sound.sources())
        .chain(n.p.sound.targets())
        .chain(["discord", "teamspeak", "steam", "яндекс музыка", "spotify"].map(str::to_owned))
        .filter(|id| !id.is_empty() && seen.insert(id.clone()))
        .map(|id| {
            let title = name_for(&n.s, &id);
            (id, title)
        })
        .collect()
}
fn choices(ui: &mut Ui, n: &mut Nova, d: &mut Deck, source: bool, apps: &[(String, String)]) {
    let columns = if ui.available_width() < 299. { 2 } else { 3 };
    let w = (ui.available_width() + 5.) / columns as f32 - 5.;
    let key = if source { "sources" } else { "targets" };
    for (j, chunk) in apps.chunks(columns).enumerate() {
        if j > 0 {
            ui.add_space(5.)
        }
        let r = row(ui, 32.);
        for (i, (id, name)) in chunk.iter().enumerate() {
            let selected = if source {
                n.p.sound.source(id)
            } else {
                n.p.sound.target(id)
            };
            let b = at(r, i as f32 * (w + 5.), 0., w, 32.);
            if selected {
                fill(ui, b, 9, d.ac.gamma_multiply(0.10));
                ui.painter()
                    .rect_stroke(b, 9, Stroke::new(1.5_f32, d.ac), StrokeKind::Inside);
            } else {
                fill(ui, b, 9, Color32::from_white_alpha(9));
                border(ui, b, 9, thin());
            }
            let colour = if selected { d.ac } else { INK };
            let text_width = ui
                .painter()
                .layout_no_wrap(
                    name.clone(),
                    FontId::new(12., FontFamily::Name("boss".into())),
                    INK,
                )
                .size()
                .x;
            let inset = if selected { 17. } else { 0. };
            let left = ((w - inset - text_width) * 0.5).max(5.);
            if selected {
                glyph(ui, at(b, left, 0., 13., 32.), OK, 12., colour)
            }
            txt(
                ui,
                at(b, left + inset, 0., w - left - inset - 3., 32.),
                name,
                12.,
                true,
                colour,
            );
            let response = hit(ui, b, id);
            if response.hovered() {
                fill(ui, b, 9, HOVER)
            }
            if response.on_hover_text(name).clicked() {
                d.cmd(n, ui, "duck", json!({"key":key,"app":id}));
            }
        }
    }
}
fn duck(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    if onoff(ui, d, "Включить", n.p.sound.enabled) {
        let on = !n.p.sound.enabled;
        d.cmd(n, ui, "duck", json!({"key":"enabled","on":on}));
    }
    info(
        ui,
        "Реагирует на звук приложений, включая уведомления. Микрофон не используется.",
    );
    let apps = duck_apps(n);
    section(ui, "Где говорят");
    choices(ui, n, d, true, &apps);
    section(ui, "Что приглушить");
    choices(ui, n, d, false, &apps);
    if button(ui, "Добавить программу", ADD) {
        d.cmd(n, ui, "duck", json!({"key":"pick"}));
    }
    ui.add_space(8.);
    let b = row(ui, 150.);
    fill(ui, b, 10, Color32::from_black_alpha(34));
    let params = [
        (
            "amount",
            "Оставить от громкости",
            n.p.sound.percent as u32,
            0,
            100,
            1,
            format!("{}%", n.p.sound.percent),
        ),
        (
            "hold",
            "Ждать после речи",
            n.p.sound.delay as u32,
            10,
            50,
            1,
            format!("{} с", n.p.sound.delay as f32 / 10.),
        ),
        (
            "release",
            "Плавно вернуть за",
            n.p.sound.release_ms,
            100,
            3000,
            50,
            format!("{} с", n.p.sound.release_ms as f32 / 1000.),
        ),
    ];
    for (i, (key, label, val, lo, hi, step, display)) in params.into_iter().enumerate() {
        let r = at(b, 10., 7. + 46. * i as f32, b.width() - 20., 22.);
        txt(ui, r, label, 12., true, INK);
        ui.painter().text(
            r.right_center(),
            Align2::RIGHT_CENTER,
            display.replace('.', ","),
            FontId::proportional(12.),
            d.ac,
        );
        let slider = r.translate(vec2(0., 20.));
        let res = ui
            .interact(slider, ui.id().with(("duck", key)), Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::PointingHand);
        let mut v = val;
        let track = slider.shrink2(vec2(6., 9.));
        if (res.clicked() || res.dragged() || res.is_pointer_button_down_on())
            && let Some(p) = res.interact_pointer_pos()
        {
            let t = ((p.x - track.left()) / track.width()).clamp(0., 1.);
            v = lo + (t * ((hi - lo) / step) as f32).round() as u32 * step;
            if v != val {
                d.cmd(n, ui, "duck", json!({"key":key,"value":v}));
            }
        }
        let x = track.width() * (v.clamp(lo, hi) - lo) as f32 / (hi - lo) as f32;
        fill(ui, track, 2, Color32::from_white_alpha(60));
        fill(ui, at(track, 0., 0., x, 4.), 2, d.ac);
        ui.painter()
            .circle_filled(track.left_center() + vec2(x, 0.), 5.5, d.ac);
    }
    if let Some(c) = n.s.apps.iter().find(|c| n.p.sound.target(&c.app)) {
        info(
            ui,
            &format!(
                "{}  ·  {:.0}% → {:.0}%",
                c.name,
                c.volume * 100.,
                c.volume * n.p.sound.percent as f32
            ),
        );
    } else {
        info(
            ui,
            "Запусти звук в одном из выбранных приложений для проверки.",
        )
    }
    if primary(ui, d, "Проверить на 2 секунды", PLAY) {
        if !n.p.sound.enabled {
            d.cmd(n, ui, "duck", json!({"key":"enabled","on":true}));
        }
        d.cmd(n, ui, "test", json!({}));
        d.close();
    }
}

fn profiles(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    info(
        ui,
        "Сохрани уровни и отключённые каналы. Клик по профилю применяет микс, карандаш открывает редактор.",
    );
    for name in n.profiles() {
        let r = row(ui, 40.);
        line(ui, r);
        let left = at(r, 0., 0., r.width() - 35., 40.);
        glyph(ui, at(left, 0., 0., 29., 40.), HEAD, 16., d.ac);
        txt(
            ui,
            at(left, 34., 0., left.width() - 40., 40.),
            &name,
            13.,
            true,
            INK,
        );
        if tap(ui, left, &name) {
            d.cmd(n, ui, "profile", json!({"key":name}));
            d.close();
            return;
        }
        if icon(
            ui,
            at(r, r.width() - 29., 6., 28., 28.),
            EDIT,
            "Редактировать",
            sub(),
        ) {
            edit(n, d, &name);
            return;
        }
    }
    if primary(ui, d, "Сохранить текущий микс", ADD) {
        edit(n, d, "")
    }
    if !n.undo.before.is_empty() && button(ui, "Вернуть предыдущий микс", "\u{e7a7}")
    {
        d.cmd(n, ui, "undo", json!({}));
        d.close()
    }
    if button(ui, "Привязать к игре", PAD) {
        d.open("games")
    }
}
fn draft_channels(source: &audio::Snapshot, old: Option<&prefs::Mix>) -> Vec<ChannelEdit> {
    let mut snapshot = prefs::capture(source);
    if let Some(old) = old {
        snapshot.extend(old.clone())
    }
    let mut draft = Vec::new();
    let mut add = |id: &str, name: &str, device: &str| {
        if let Some(level) = snapshot.remove(id) {
            draft.push(ChannelEdit {
                key: id.into(),
                name: name.into(),
                device: device.into(),
                level,
                enabled: old.is_none_or(|mix| mix.contains_key(id)),
            });
        }
    };
    add("", "Общая громкость", &source.device);
    for c in &source.apps {
        add(&c.key, &c.name, &c.device)
    }
    for (id, level) in snapshot {
        let name = name_for(source, id.rsplit('|').next().unwrap_or(&id));
        draft.push(ChannelEdit {
            key: id,
            name,
            level,
            enabled: true,
            device: "Сейчас не запущено".into(),
        });
    }
    draft
}
pub fn edit(n: &Nova, d: &mut Deck, key: &str) {
    d.forms.draft = draft_channels(&n.s, n.p.sound.profiles.get(key));
    d.forms.editing = key.to_owned();
    d.forms.name = key.to_owned();
    d.forms.confirm = false;
    d.open("edit");
}
fn editor(ui: &mut Ui, n: &mut Nova, d: &mut Deck, first: bool) {
    let personal = d.forms.editing.starts_with("game/");
    let old = n.p.sound.profiles.contains_key(&d.forms.editing);
    if !personal {
        if old {
            section(ui, &d.forms.name)
        } else {
            field_panel(
                ui,
                "profile-name",
                &mut d.forms.name,
                "Название профиля",
                first,
                40,
                d.ac,
            );
        }
    }
    info(
        ui,
        "Отметь нужные каналы. Остальные останутся без изменений.",
    );
    for entry in &mut d.forms.draft {
        let r = row(ui, 77.);
        if !ui.is_rect_visible(r) {
            continue;
        }
        let left = at(r, 0., 0., r.width() - 34., 30.);
        if tap(ui, left, &entry.name) {
            entry.enabled = !entry.enabled;
        }
        let mark = at(r, 2., 7., 16., 16.);
        if entry.enabled {
            fill(ui, mark, 5, d.ac);
            glyph(ui, mark, OK, 11., d.ink)
        } else {
            border(ui, mark, 5, sub())
        }
        txt(
            ui,
            at(left, 26., 0., left.width() - 28., 30.),
            &entry.name,
            13.,
            true,
            INK,
        );
        if icon(
            ui,
            at(r, r.width() - 28., 0., 28., 28.),
            if entry.level.muted { SILENT } else { AUDIO },
            "Включить или выключить звук",
            if entry.level.muted { d.ac } else { INK },
        ) {
            entry.level.muted = !entry.level.muted;
            entry.enabled = true;
        }
        txt(
            ui,
            at(r, 0., 26., r.width(), 17.),
            &entry.device,
            11.5,
            false,
            sub(),
        );
        let key = format!("edit-{}", entry.key);
        if let Some(value) = fader(
            ui,
            at(r, 0., 47., r.width(), 21.),
            d.ac,
            &key,
            entry.level.volume,
            0.,
        ) {
            entry.level.volume = value as f32 / 100.;
            entry.enabled = true;
        }
        line(ui, r);
    }
    if primary(ui, d, "Сохранить", "\u{e74e}") {
        let name = d.forms.name.trim().to_owned();
        if name.is_empty()
            || (!personal && name.starts_with("game/"))
            || matches!(name.as_str(), "off" | "__proto__" | "constructor")
        {
            n.note("Укажи другое название");
            return;
        }
        if !old && n.p.sound.profiles.contains_key(&name) {
            n.note("Этот профиль уже существует");
            return;
        }
        let mix: prefs::Mix = d
            .forms
            .draft
            .iter()
            .filter(|v| v.enabled)
            .map(|v| (v.key.clone(), v.level.clone()))
            .collect();
        if mix.is_empty() {
            n.note("Выбери хотя бы один канал");
            return;
        }
        d.cmd(n, ui, "save", json!({"key":name,"mix":mix}));
        if let Some(key) = name.strip_prefix("game/")
            && let Some(game) = n.items.iter().find(|e| e.key == key)
        {
            let id = game.id.clone();
            d.cmd(n, ui, "rule", json!({"key":id,"profile":""}));
        }
        d.close();
        return;
    }
    if old
        && button(
            ui,
            if d.forms.confirm {
                "Подтвердить удаление"
            } else {
                "Удалить профиль"
            },
            "\u{e74d}",
        )
    {
        if d.forms.confirm {
            let key = d.forms.editing.clone();
            d.cmd(n, ui, "delete", json!({"key":key}));
            d.close();
        } else {
            d.forms.confirm = true
        }
    }
}
fn games_panel(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    setting(ui, n, d, "Включать при запуске игр", "auto", n.p.auto_games);
    setting(
        ui,
        n,
        d,
        "Профиль «Игры» в ручном режиме",
        "mix",
        n.p.game_mix,
    );
    info(ui, "После выхода из игры громкость восстановится.");
    let mut unique = HashSet::new();
    let mut games = n
        .items
        .iter()
        .filter(|e| e.game || library::contains(&n.p.games, e))
        .collect::<Vec<_>>();
    games.sort_by_key(|e| !library::contains(&n.p.pins, e));
    games.retain(|e| unique.insert(&e.key));
    let index = games
        .iter()
        .position(|g| g.key == d.game)
        .or_else(|| {
            let selected = gpu_tiles::selected(n, d)?;
            games.iter().position(|g| g.key == selected.key)
        })
        .unwrap_or(0);
    if !games.is_empty() {
        section(ui, "Игра");
        let labels = games.iter().map(|g| g.name.clone()).collect::<Vec<_>>();
        let next = choose(ui, d, "game", "", &labels, index);
        let game = games[next.unwrap_or(index)].clone();
        if next.is_some() || d.game.is_empty() {
            d.game.clone_from(&game.key);
        }
        let rule = n.p.game_rules.get(&game.key).cloned().unwrap_or_default();
        if d.forms.process_for != game.key {
            d.forms.process_for.clone_from(&game.key);
            d.forms.process.clone_from(&rule.process_name);
            d.forms.show_process = false;
        }
        if onoff(ui, d, "Отслеживать эту игру", rule.enabled) {
            d.cmd(n, ui, "rule", json!({"key":game.id,"on":!rule.enabled}));
        }
        section(ui, "Профиль звука");
        let personal = format!("game/{}", game.key);
        let mut keys = vec!["off".to_string(), String::new()];
        keys.extend(n.profiles());
        let mut labels = keys.clone();
        labels[0] = "Не менять звук".into();
        labels[1] = if n.p.sound.profiles.contains_key(&personal) {
            "Личный профиль"
        } else {
            "Личный · ещё не настроен"
        }
        .into();
        let current = keys.iter().position(|k| k == &rule.profile).unwrap_or(0);
        if let Some(i) = choose(ui, d, "gprofile", "", &labels, current) {
            d.cmd(n, ui, "rule", json!({"key":game.id,"profile":keys[i]}));
        }
        if button(ui, "Настроить личный микс", SLIDERS) {
            edit(n, d, &personal);
            return;
        }
        let r = row(ui, 35.);
        glyph(
            ui,
            at(r, 0., 0., 18., 35.),
            if d.forms.show_process { DOWN } else { GO },
            10.,
            sub(),
        );
        txt(
            ui,
            at(r, 22., 0., r.width() - 24., 35.),
            "Процесс игры",
            12.,
            true,
            sub(),
        );
        if tap(ui, r, "process") {
            d.forms.show_process = !d.forms.show_process
        }
        if d.forms.show_process {
            info(
                ui,
                "Для игры с лаунчером укажи имя игрового процесса. Пустое поле вернёт автоматический выбор.",
            );
            field_panel(
                ui,
                "process-name",
                &mut d.forms.process,
                if game.process.is_empty() {
                    "Автоматически"
                } else {
                    &game.process
                },
                false,
                255,
                d.ac,
            );
            if button(ui, "Сохранить процесс", OK) {
                let process = d.forms.process.trim().to_owned();
                d.cmd(n, ui, "rule", json!({"key":game.id,"process":process}));
                d.forms.show_process = false;
            }
        }
        if primary(ui, d, "Запустить", PLAY) {
            run(n, ui, d, &game.id);
            return;
        }
    } else {
        info(ui, "Добавь исполняемый файл или ярлык игры.")
    }
    if button(ui, "Добавить игру", ADD) {
        d.cmd(n, ui, "pick", json!({"on":true}));
        // A rescan completes asynchronously. Keep the newly selected game key until it is visible.
        if n.page == Game && !n.game_edit.key.is_empty() {
            d.game.clone_from(&n.game_edit.key);
        }
    }
}

fn stats(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    info(
        ui,
        "Показания Windows за последние 38 секунд. Если счётчик недоступен, появится прочерк.",
    );
    for (i, name) in ["Процессор · CPU", "Видеокарта · GPU", "Память · RAM"]
        .iter()
        .enumerate()
    {
        let r = row(ui, 100.);
        txt(
            ui,
            at(r, 0., 0., r.width() - 65., 28.),
            name,
            13.,
            true,
            INK,
        );
        let value = n
            .series
            .last()
            .map(|sample| sample[i])
            .filter(|v| *v >= 0)
            .map(|v| format!("{v}%"))
            .unwrap_or_else(|| "—".into());
        ui.painter().text(
            r.right_top() + vec2(0., 14.),
            Align2::RIGHT_CENTER,
            value,
            FontId::new(15., FontFamily::Name("boss".into())),
            INK,
        );
        gpu_tiles::chart(ui, at(r, 0., 31., r.width(), 60.), &n.series, i, d.ac);
    }
    if primary(ui, d, "Диспетчер задач", "\u{e9d9}") {
        d.cmd(n, ui, "taskmgr", json!({}));
    }
}
fn palette(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    fn color(v: u32) -> Color32 {
        rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
    let top = row(ui, 41.);
    fill(
        ui,
        top,
        10,
        if d.theme < 0 {
            d.ac.gamma_multiply(0.1)
        } else {
            Color32::from_white_alpha(9)
        },
    );
    border(ui, top, 10, if d.theme < 0 { d.ac } else { thin() });
    let ink = if d.theme < 0 { d.ac } else { INK };
    glyph(ui, at(top, 8., 0., 24., 41.), "\u{e790}", 15., ink);
    txt(
        ui,
        at(top, 42., 0., top.width() - 78., 41.),
        "Цвета обложки",
        13.,
        true,
        ink,
    );
    if d.theme < 0 {
        glyph(ui, at(top, top.width() - 31., 0., 24., 41.), OK, 15., ink)
    }
    if tap(ui, top, "adaptive") {
        d.theme = -1;
    }
    ui.add_space(6.);
    info(
        ui,
        "В этом режиме палитра меняется вместе с треком. Выбери цвет ниже, чтобы закрепить его.",
    );
    ui.add_space(6.);
    let columns = if ui.available_width() < 300. { 2 } else { 3 };
    for (j, chunk) in PALETTES.chunks(columns).enumerate() {
        let r = row(ui, 48.);
        let w = (r.width() + 7.) / columns as f32 - 7.;
        for (i, &(name, accent, _, plate, glow)) in chunk.iter().enumerate() {
            let k = (columns * j + i) as i32;
            let b = at(r, (w + 7.) * i as f32, 0., w, 41.);
            let active = d.theme == k;
            fill(
                ui,
                b,
                10,
                if active {
                    d.ac.gamma_multiply(0.1)
                } else {
                    Color32::from_white_alpha(9)
                },
            );
            border(ui, b, 10, if active { d.ac } else { thin() });
            let t = ui
                .painter()
                .layout_no_wrap(name.to_owned(), FontId::proportional(13.), INK)
                .size()
                .x;
            let centre = b.center() - vec2((t + 8.) / 2., 0.);
            // Three clipped bands inside the circular palette preview.
            for (lo, hi, col) in [(-10., -3., plate), (-3., 3., glow), (3., 10., accent)] {
                let band = Rect::from_min_max(centre + vec2(lo, -10.), centre + vec2(hi, 10.));
                ui.painter()
                    .with_clip_rect(band)
                    .circle_filled(centre, 10., color(col));
            }
            txt(
                ui,
                at(b, (w - t + 28.) * 0.5, 0., t + 2., 41.),
                name,
                13.,
                false,
                if active { d.ac } else { INK },
            );
            if tap(ui, b, name) {
                d.theme = k
            }
        }
    }
    if primary(ui, d, "Своя обложка", ADD) {
        d.cmd(n, ui, "photo", json!({}));
    }
    info(ui, "Только для текущего трека до закрытия NOVA.");
}
fn manage(ui: &mut Ui, d: &mut Deck) {
    if primary(ui, d, "Workshop", "\u{e719}") {
        d.open("workshop");
    }
    if button(ui, "Моды на Lua", "\u{e80a}") {
        d.open("kit");
    }
    for m in d.kit.external.clone() {
        let active = d.widget_slot(&m.id).is_some();
        if button(
            ui,
            &format!(
                "{} · {}",
                m.title,
                if active {
                    "Убрать со стола"
                } else {
                    "На рабочий стол"
                }
            ),
            if active { X } else { ADD },
        ) {
            if let Err(e) = d.toggle_widget(&m.id) {
                d.kit.feedback = e;
            }
        }
    }
    info(ui, "Тяни за фон виджета, меняй размер за край.");
    if d.lock && button(ui, "Разблокировать расположение", "\u{e785}") {
        d.lock = false;
    }
    for (key, title) in [
        ("player", "Плеер"),
        ("mix", "Микшер"),
        ("auto", "Автоприглушение"),
        ("launch", "Быстрый запуск"),
        ("game", "Игровой режим"),
        ("profiles", "Профили звука"),
        ("system", "Система"),
    ] {
        let r = row(ui, 40.);
        let dock = matches!(key, "mix" | "auto");
        let visible = dock || key == "player" || d.shown(key);
        let left = at(r, 0., 1., r.width() - 95., 38.);
        txt(
            ui,
            left,
            title,
            13.,
            true,
            if visible { INK } else { sub() },
        );
        if visible && tap(ui, left, title) {
            d.focus = if dock && !d.separate(key) {
                "player"
            } else {
                key
            }
            .into();
            d.close();
            return;
        }
        let right = at(r, r.width() - 90., 5., 90., 30.);
        if key == "player" {
            center(ui, right, "Основной", 11., sub())
        } else if dock {
            let label = if d.separate(key) {
                "В плеер"
            } else {
                "Отделить"
            };
            if d.lock {
                center(ui, right, label, 12., Color32::from_white_alpha(85))
            } else if action(ui, right, label, "", None) {
                d.layout_action("detach", key);
            }
        } else {
            switch(ui, d, r, visible);
            if d.lock {
                fill(ui, right, 9, d.plate.gamma_multiply(0.6))
            } else if tap(ui, right, key) {
                d.layout_action("toggle", key);
            }
        }
        line(ui, r);
    }
    if !d.lock
        && let Some(i) = group(ui, &[("По сетке", ""), ("Сбросить раскладку", "")])
    {
        d.layout_action(["align", "reset"][i], "");
        d.close();
        return;
    }
    if primary(ui, d, "Готово", "") {
        d.close()
    }
}
fn help(ui: &mut Ui, d: &mut Deck) {
    section(ui, "Музыка");
    info(
        ui,
        "Нажми на название трека или открой «Музыку» на нижней панели. Наведи курсор на шкалу для просмотра волны и времени. Нажми для перемотки, если её поддерживает приложение.",
    );
    section(ui, "Микшер");
    info(
        ui,
        "Наушники открывают устройства и все каналы. Клик по приложению отключает его звук.",
    );
    section(ui, "Раскладка");
    info(
        ui,
        "Пока панель видна, тяни за фон или точки. Меняй размер за край, дважды нажми на нижний правый угол для квадрата. В «Виджетах» можно отделить микшер и автоприглушение.",
    );
    info(
        ui,
        "T · Скрыть или вернуть панель виджетов\nG · Сетка\nS · Привязка\nAlt · Без привязки\nCtrl + Z · Отменить\nCtrl + K · Запуск\nПробел · Пауза",
    );
    if button(ui, "Настройки", GEAR) {
        d.open("settings")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing_saved_profile_preserves_offline_and_skips_new_channels() {
        let mut current = audio::Snapshot {
            master: 0.65,
            ..Default::default()
        };
        current.apps.push(audio::Channel {
            key: "desk|music".into(),
            app: "music".into(),
            name: "Music".into(),
            volume: 0.1,
            ..Default::default()
        });
        current.apps.push(audio::Channel {
            key: "desk|game".into(),
            app: "game".into(),
            name: "Game".into(),
            volume: 0.9,
            ..Default::default()
        });
        let saved = prefs::Mix::from([
            (
                "desk|music".into(),
                prefs::Level {
                    volume: 0.7,
                    muted: false,
                },
            ),
            (
                "headphones|discord".into(),
                prefs::Level {
                    volume: 0.2,
                    muted: true,
                },
            ),
        ]);
        let previous = draft_channels(&current, Some(&saved));
        assert_eq!(previous.len(), 4);
        let round_trip: prefs::Mix = previous
            .into_iter()
            .filter(|row| row.enabled)
            .map(|row| (row.key, row.level))
            .collect();
        assert_eq!(round_trip, saved);
        let fresh = draft_channels(&current, None);
        assert!(fresh.iter().all(|row| row.enabled));
        assert_eq!(fresh[0].level.volume, 0.65);
        assert_eq!(fresh[1].level.volume, 0.1);
        assert_eq!(fresh.len(), 3);
    }
    #[test]
    fn dropdown_keeps_choice_interactive_inside_pane() {
        let ctx = Context::default();
        setup(&ctx);
        let mut deck = Deck::default();
        let data = vec!["Автоматически".into(), "Плеер".into(), "Музыка".into()];
        let mut selected = None;
        let mut frame = |events: Vec<Event>| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(344., 230.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        if let Some(i) = choose(ui, &mut deck, "source", "", &data, 0) {
                            selected = Some(i)
                        }
                        assert!(ui.min_rect().height() <= 230.);
                    });
                },
            );
        };
        frame(vec![]);
        for y in [20., 86.] {
            let pos = pos2(45., y);
            frame(vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }]);
            }
            frame(vec![]);
        }
        assert_eq!(selected, Some(1));
        assert!(deck.forms.expanded.is_empty());
    }
}

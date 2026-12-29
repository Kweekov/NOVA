//! Local mod manager with isolated sample data and explicit installation.
use super::*;
use crate::{
    widget_kit::{self as kit, Mod},
    widget_view as view,
};
use std::sync::Arc;

fn pin(d: &mut Deck, n: &mut Nova, id: &str) {
    let enable = d.widget_slot(id).is_none();
    match d.toggle_widget(id) {
        Ok(()) => {
            d.kit.feedback.clear();
            n.note(if enable {
                "Виджет на столе"
            } else {
                "Убрано со стола"
            });
        }
        Err(e) => d.kit.feedback = e,
    }
}
fn preview(ui: &mut Ui, d: &mut Deck, w: &Mod) {
    ui.add_space(5.);
    let r = row(ui, (w.height as f32).min(248.));
    let r = Rect::from_center_size(
        r.center(),
        vec2((w.width as f32).min(r.width()), r.height()),
    );
    fill(ui, r, 18, d.base);
    border(ui, r, 18, thin());
    let live = d.kit.preview.get_or_insert_with(Default::default);
    live.ac = d.ac;
    live.ink = d.ink;
    live.plate = d.plate;
    live.base = d.base;
    kit::draw(ui, r, None, live, w);
    if let Some(e) = live.kit.fault(&w.id) {
        info(ui, e)
    }
    ui.add_space(4.);
}
fn entry(ui: &mut Ui, d: &mut Deck, n: &mut Nova, w: &Arc<Mod>) {
    let r = row(ui, 54.);
    let active = d.widget_slot(&w.id).is_some();
    let left = at(r, 0., 1., r.width() - 41., 52.);
    if tap(ui, left, &w.id) {
        d.kit.selected = w.id.clone();
        d.kit.feedback.clear();
        d.kit.preview = None;
        d.open("kit-detail");
    }
    let mark = at(r, 2., 10., 34., 34.);
    fill(
        ui,
        mark,
        10,
        d.ac.gamma_multiply(if active { 0.20 } else { 0.09 }),
    );
    glyph(ui, mark, view::icon(&w.icon), 16., d.ac);
    txt(
        ui,
        at(left, 46., 4., left.width() - 49., 24.),
        &w.title,
        13.,
        true,
        INK,
    );
    let caption = if active {
        "На столе".to_owned()
    } else {
        format!(
            "{} × {}  ·  {} элем.",
            w.width,
            w.height,
            w.components.len()
        )
    };
    txt(
        ui,
        at(left, 46., 25., left.width() - 49., 21.),
        &caption,
        11.5,
        false,
        if active { d.ac } else { sub() },
    );
    let action = at(r, r.width() - 34., 11., 32., 32.);
    let resp = hit(ui, action, "pin-widget");
    fill(
        ui,
        action,
        10,
        if resp.hovered() {
            HOVER
        } else {
            Color32::from_white_alpha(10)
        },
    );
    glyph(
        ui,
        action,
        if active { OK } else { ADD },
        14.,
        if active { d.ac } else { INK },
    );
    if resp
        .on_hover_text(if active {
            "Убрать со стола"
        } else {
            "На рабочий стол"
        })
        .clicked()
    {
        pin(d, n, &w.id)
    }
    line(ui, r);
}
fn library(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    let root = kit::dir();
    let r = row(ui, 36.);
    let third = (r.width() - 12.) / 3.;
    if action(
        ui,
        at(r, 0., 0., third, 36.),
        "Установить",
        ADD,
        Some((d.ac, d.ink)),
    ) && let Some(p) = rfd::FileDialog::new()
        .add_filter("Мод NOVA", &["lua"])
        .pick_file()
    {
        match d.kit.install(&root, &p) {
            Ok(()) => {
                d.kit.preview = None;
                d.open("kit-detail");
            }
            Err(e) => d.kit.feedback = e,
        }
    }
    if action(
        ui,
        at(r, third + 6., 0., third, 36.),
        "Папка",
        "\u{e8b7}",
        None,
    ) && (std::fs::create_dir_all(&root).is_err()
        || !native::open_target(&root.to_string_lossy()))
    {
        d.kit.feedback = "Не удалось открыть папку модов".into()
    }
    if action(
        ui,
        at(r, (third + 6.) * 2., 0., third, 36.),
        "Обновить",
        "\u{e72c}",
        None,
    ) {
        d.kit.reload(&root);
        if d.kit.errors.is_empty() {
            n.note("Моды обновлены")
        }
    }
    info(
        ui,
        "Нажми +, чтобы добавить мод на стол. Нажми название для просмотра и проверки.",
    );
    info(ui, &d.kit.feedback);
    for e in &d.kit.errors {
        info(ui, e)
    }
    for id in d.missing_widgets() {
        if button(ui, &format!("Убрать отсутствующий · {id}"), X) {
            pin(d, n, &id)
        }
    }
    let all = d.kit.catalog.clone();
    for builtin in [false, true] {
        let mut items = all
            .iter()
            .filter(|w| w.id.starts_with("nova-") == builtin)
            .peekable();
        if items.peek().is_none() {
            continue;
        }
        section(
            ui,
            if builtin {
                "Примеры SDK"
            } else {
                "Установленные"
            },
        );
        for w in items {
            entry(ui, d, n, w)
        }
    }
    if button(ui, "Написать мод · Lua SDK", "\u{e943}")
        && !native::open_target("https://github.com/Kweekov/NOVA/tree/main/docs/widgets")
    {
        d.kit.feedback = "Не удалось открыть руководство".into();
    }
}
fn details(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    let Some(w) = d.kit.get(&d.kit.selected) else {
        info(ui, "Виджет недоступен. Обнови библиотеку.");
        return;
    };
    let active = d.widget_slot(&w.id).is_some();
    preview(ui, d, &w);
    let id = w.id.strip_prefix("nova-").unwrap_or(&w.id);
    info(ui, &format!("ID  ·  {id}     Lua 5.4  ·  API 1"));
    info(
        ui,
        "В предпросмотре тестовые данные. Команды Windows отключены.",
    );
    if let Some(e) = d.kit.fault(&w.id) {
        info(ui, e);
    }
    if primary(
        ui,
        d,
        if active {
            "Убрать со стола"
        } else {
            "На рабочий стол"
        },
        if active { X } else { ADD },
    ) {
        pin(d, n, &w.id);
    }
    match group(ui, &[("Проверить", OK), ("Исходник", "\u{e898}")]) {
        Some(0) => {
            d.kit.feedback = match Mod::parse(w.source.clone())
                .map_err(|e| vec![e])
                .and_then(|item| widget_check::verify(&[Arc::new(item)]))
            {
                Ok(frames) => format!("Готово · события и тесты пройдены, отрисовок — {frames}"),
                Err(e) => e.join("\n"),
            };
        }
        Some(1) => {
            if let Some(p) = rfd::FileDialog::new()
                .set_file_name(format!("{id}.nova.lua"))
                .save_file()
            {
                match kit::export(&w, &p) {
                    Ok(()) => {
                        d.kit.feedback =
                            "Исходник сохранён. Личные значения не экспортируются.".into()
                    }
                    Err(e) => d.kit.feedback = e,
                }
            }
        }
        _ => {}
    }
    info(ui, &d.kit.feedback);
    if (d.widget_values.get(&w.id).is_some_and(|s| !s.is_empty()) || d.kit.fault(&w.id).is_some())
        && button(ui, "Сбросить значения", "\u{e72c}")
    {
        d.kit.preview = None;
        d.kit.reset(&w.id);
        d.widget_values.remove(&w.id);
        d.kit.feedback = "Значения сброшены".into();
    }
}
pub(super) fn show(ui: &mut Ui, n: &mut Nova, d: &mut Deck, first: bool) {
    if first {
        d.kit.feedback.clear();
        d.kit.preview = None;
    }
    if d.page == "kit" {
        library(ui, n, d)
    } else {
        details(ui, n, d)
    }
}

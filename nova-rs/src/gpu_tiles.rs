//! Native launch, game, sound-profile and system widgets.
use super::*;
use crate::native::{Deck, TOOLS};
use serde_json::json;

const SECONDARY: Color32 = Color32::from_rgba_premultiplied(186, 184, 184, 191);
const OUTLINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

pub fn tile(ui: &mut Ui, r: Rect, n: &mut Nova, d: &mut Deck, k: &str) {
    match k {
        "launch" => launch(ui, r, n, d),
        "game" => game(ui, r, n, d),
        "profiles" => profiles(ui, r, n, d),
        "system" => system(ui, r, n, d),
        _ => {}
    }
}

fn pinned(e: &Entry, key: &str) -> bool {
    e.id.eq_ignore_ascii_case(key) || e.path.eq_ignore_ascii_case(key)
}

fn games_only<'a>(n: &'a Nova) -> impl Iterator<Item = &'a Entry> {
    n.items
        .iter()
        .filter(|e| e.game || library::contains(&n.p.games, e))
}

pub fn selected(n: &Nova, d: &Deck) -> Option<Entry> {
    let key = n
        .game
        .as_ref()
        .map(|g| g.0.as_str())
        .filter(|k| !k.is_empty())
        .unwrap_or(d.game.as_str());
    games_only(n)
        .min_by_key(|e| (e.key != key, !library::contains(&n.p.pins, e)))
        .cloned()
}

pub fn launchers(n: &Nova) -> Vec<(String, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(n.p.pins.len());
    for id in &n.p.pins {
        let (key, name, identity) = if let Some(e) = n.items.iter().find(|e| pinned(e, id)) {
            (
                &e.id,
                e.name.as_str(),
                if e.identity.is_empty() {
                    e.id.as_str()
                } else {
                    &e.identity
                },
            )
        } else if let Some((_, name, _)) = TOOLS.iter().find(|(k, _, _)| *k == id) {
            (id, *name, id.as_str())
        } else if n.p.sites.contains_key(id) {
            (id, id.trim_start_matches("site:"), id.as_str())
        } else {
            continue;
        };
        if seen.insert(identity) {
            out.push((key.clone(), name.into()))
        }
    }
    out
}

fn centered(ui: &Ui, r: Rect, s: &str, size: f32, bold: bool, k: Color32) {
    let font = FontId::new(
        size,
        if bold {
            FontFamily::Name("boss".into())
        } else {
            FontFamily::Proportional
        },
    );
    let mut job = text::LayoutJob::simple_singleline(s.into(), font, k);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = r.center() - galley.size() * 0.5;
    ui.painter().galley(at, galley, k)
}
fn stroke_box(ui: &Ui, r: Rect, rad: u8, color: Color32) {
    ui.painter()
        .rect_stroke(r, rad, Stroke::new(1_f32, color), StrokeKind::Inside);
}

fn tool_icon(ui: &Ui, r: Rect, id: &str, k: Color32) {
    let p = ui.painter();
    let size = r.width();
    let q = |x: f32, y: f32| r.min + vec2(x, y) * (size / 24.);
    let stroke = Stroke::new((size / 14.).max(1.05), k);
    let draw = |pts: &[(f32, f32)]| {
        p.add(Shape::line(
            pts.iter().map(|&(x, y)| q(x, y)).collect(),
            stroke,
        ));
    };
    match id {
        "explorer" => {
            draw(&[
                (2., 7.),
                (2., 5.),
                (9., 5.),
                (12., 8.),
                (22., 8.),
                (22., 20.),
                (2., 20.),
                (2., 7.),
            ]);
            draw(&[(2., 11.), (22., 11.)])
        }
        "calc" => {
            draw(&[(5., 2.), (19., 2.), (19., 22.), (5., 22.), (5., 2.)]);
            draw(&[(8., 6.), (16., 6.)]);
            for y in [11., 15., 18.] {
                for x in [8., 12., 16.] {
                    draw(&[(x, y), (x + 0.6, y)])
                }
            }
            draw(&[(12., 18.), (16., 18.)])
        }
        "screen" => {
            draw(&[
                (2., 7.),
                (7., 7.),
                (9., 4.),
                (15., 4.),
                (17., 7.),
                (22., 7.),
                (22., 20.),
                (2., 20.),
                (2., 7.),
            ]);
            p.circle_stroke(q(12., 13.), size / 6., stroke);
        }
        "notes" => {
            draw(&[
                (4., 3.),
                (20., 3.),
                (20., 15.),
                (14., 21.),
                (4., 21.),
                (4., 3.),
            ]);
            draw(&[(14., 21.), (14., 15.), (20., 15.)]);
            draw(&[(8., 8.), (16., 8.)]);
            draw(&[(8., 12.), (13., 12.)])
        }
        "bluetooth" => draw(&[
            (6., 6.),
            (18., 18.),
            (12., 22.),
            (12., 2.),
            (18., 6.),
            (6., 18.),
        ]),
        "grid" => {
            for x in [3., 14.] {
                for y in [3., 14.] {
                    p.rect_stroke(
                        Rect::from_min_max(q(x, y), q(x + 7., y + 7.)),
                        1,
                        stroke,
                        StrokeKind::Middle,
                    );
                }
            }
        }
        "mixer" => {
            for (x, y) in [(4., 8.), (12., 16.), (20., 10.)] {
                draw(&[(x, 3.), (x, y - 2.)]);
                draw(&[(x, y + 2.), (x, 21.)]);
                draw(&[(x - 2., y), (x + 2., y)])
            }
        }
        "head" => {
            draw(&[
                (3., 17.),
                (3., 11.),
                (4., 7.),
                (7., 4.),
                (11., 3.),
                (13., 3.),
                (17., 4.),
                (20., 7.),
                (21., 11.),
                (21., 17.),
            ]);
            for x in [3., 17.] {
                p.rect_stroke(
                    Rect::from_min_max(q(x, 12.), q(x + 4., 20.)),
                    1,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        "game" => {
            draw(&[
                (3., 20.),
                (2., 18.),
                (4., 7.),
                (6., 5.),
                (18., 5.),
                (20., 7.),
                (22., 18.),
                (21., 20.),
                (19., 20.),
                (16., 15.),
                (8., 15.),
                (5., 20.),
                (3., 20.),
            ]);
            draw(&[(6., 10.), (10., 10.)]);
            draw(&[(8., 8.), (8., 12.)]);
            for (x, y) in [(15., 11.), (17., 9.)] {
                p.circle_filled(q(x, y), size / 18., k);
            }
        }
        "system" => draw(&[
            (2., 13.),
            (7., 13.),
            (10., 4.),
            (14., 20.),
            (17., 10.),
            (19., 13.),
            (22., 13.),
        ]),
        "music" => {
            draw(&[(9., 17.), (9., 6.), (20., 3.), (20., 15.)]);
            draw(&[(9., 10.), (20., 7.)]);
            for (x, y) in [(6., 18.), (17., 16.)] {
                p.circle_stroke(q(x, y), size / 8., stroke);
            }
        }
        "play" => {
            p.add(Shape::convex_polygon(
                vec![q(5., 2.), q(21., 12.), q(5., 22.)],
                k,
                Stroke::NONE,
            ));
        }
        "stop" => {
            p.rect_stroke(r.shrink(3.), 0, Stroke::new(1_f32, k), StrokeKind::Inside);
        }
        "add" => {
            draw(&[(4., 12.), (20., 12.)]);
            draw(&[(12., 4.), (12., 20.)])
        }
        "down" => draw(&[(5., 9.), (12., 16.), (19., 9.)]),
        "right" => draw(&[(9., 5.), (16., 12.), (9., 19.)]),
        "gear" => glyph(ui, r, GEAR, size * 0.91, k),
        _ => glyph(ui, r, "\u{e774}", size, k),
    }
}

fn square(c: Pos2, s: f32) -> Rect {
    Rect::from_center_size(c, Vec2::splat(s))
}
pub fn badge(ui: &Ui, r: Rect, n: &mut Nova, d: &mut Deck, id: &str, name: &str) {
    let side = r.width().min(r.height());
    let rad = (side * 0.26).round() as u8;
    let t = if id.is_empty() { None } else { d.icon(n, id) };
    let web = id.starts_with("site:") && t.is_none();
    fill(
        ui,
        r,
        rad,
        if web {
            rgb(34, 124, 224)
        } else {
            Color32::from_white_alpha(17)
        },
    );
    stroke_box(ui, r, rad, OUTLINE);
    if let Some(t) = t {
        tex(ui, square(r.center(), side * 0.8), &t, (side * 0.1) as u8)
    } else if TOOLS.iter().any(|e| e.0 == id) || web || id.is_empty() {
        tool_icon(
            ui,
            square(r.center(), side * 0.62),
            if id.is_empty() { "add" } else { id },
            if web { INK } else { d.ac },
        )
    } else {
        center(
            ui,
            r,
            &name.chars().take(1).collect::<String>().to_uppercase(),
            side * 0.44,
            INK,
        )
    }
}

// Return the content bounds below the title and tool buttons.
fn header(
    ui: &Ui,
    r: Rect,
    d: &mut Deck,
    key: &str,
    title: &str,
    short: &str,
    tool: &str,
    tip: &str,
) -> Rect {
    let w = r.width();
    let small = w <= 300.;
    let game = key == "game";
    let pad = if w < 200. {
        11.
    } else if small {
        12.
    } else if w <= 390. {
        14.
    } else {
        19.
    };
    let py = if w < 200. {
        9.
    } else if small {
        10.
    } else if r.height() < 144. {
        9.
    } else if w <= 390. {
        12.
    } else {
        14.
    };
    let y = if game && r.height() <= 156. { 8. } else { py };
    let h = if small { 25. } else { 31. };
    let name = if w < 200. { short } else { title };
    let fs = if w <= 245. {
        13.
    } else if w <= 338. {
        14.
    } else if w <= 390. {
        15.
    } else {
        16.
    };
    let x = if game {
        if small { 43. } else { 52. }
    } else {
        0.
    };
    let button = at(
        r,
        w - pad + 4. - x - if small { 24. } else { 31. },
        y,
        if small { 24. } else { 31. },
        h,
    );
    let dots = d.edit && !small;
    let title_box = at(
        r,
        pad,
        y,
        (button.left() - r.left() - pad - if dots { 32. } else { 0. }).max(0.),
        h,
    );
    let response = ui
        .interact(
            title_box,
            ui.id().with(("widget_head", key)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        d.open(if game { "games" } else { key })
    }
    let mut text = title_box;
    if w > 338. {
        tool_icon(
            ui,
            square(title_box.left_center() + vec2(9., 0.), 18.),
            match key {
                "launch" => "grid",
                "profiles" => "head",
                _ => key,
            },
            d.ac,
        );
        text.min.x += if w > 390. { 27. } else { 24. };
    }
    txt(
        ui,
        text.translate(vec2(0., -1.)),
        name,
        fs,
        true,
        if response.hovered() { d.ac } else { INK },
    );
    if dots {
        let c = button.center() - vec2(35., 0.);
        for dx in [-3., 3.] {
            for dy in [-5., 0., 5.] {
                ui.painter()
                    .circle_filled(c + vec2(dx, dy), 1.25, Color32::from_white_alpha(100));
            }
        }
    }
    let b = hit(ui, button, tip).on_hover_text(tip);
    if b.hovered() {
        fill(ui, button, 8, HOVER)
    }
    if b.clicked() {
        d.open(if game { "games" } else { key })
    }
    tool_icon(
        ui,
        square(button.center(), if small { 16. } else { 19. }),
        tool,
        if b.hovered() { d.ac } else { INK },
    );
    Rect::from_min_max(
        pos2(r.left() + pad, r.top() + y + h),
        pos2(
            r.right() - pad,
            r.bottom() - if game && r.height() <= 156. { 10. } else { py },
        ),
    )
}

#[derive(Clone)]
struct DragShortcut(String);
fn shortcut(ui: &Ui, cell: Rect, key: &str, pinned: bool) -> (Response, Option<String>) {
    let movable = pinned && !key.is_empty();
    let action = ui
        .interact(
            cell,
            ui.id().with(("launch_icon", key)),
            if movable {
                Sense::click_and_drag()
            } else {
                Sense::click()
            },
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if !movable {
        return (action, None);
    }
    if action.drag_started_by(PointerButton::Primary) {
        action.dnd_set_drag_payload(DragShortcut(key.to_owned()));
    }
    let source = action
        .dnd_release_payload::<DragShortcut>()
        .filter(|item| item.0 != key)
        .map(|item| item.0.clone());
    (action, source)
}

fn launch(ui: &Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let mut area = header(
        ui,
        r,
        d,
        "launch",
        "Быстрый запуск",
        "Запуск",
        "add",
        "Библиотека и ссылки",
    );
    let mut apps = launchers(n);
    let pinned = !apps.is_empty();
    if !pinned {
        let mut unique = std::collections::HashSet::new();
        apps = games_only(n)
            .chain(n.items.iter())
            .filter(|e| {
                unique.insert(if e.identity.is_empty() {
                    &e.id
                } else {
                    &e.identity
                })
            })
            .take(4)
            .map(|e| (e.id.clone(), e.name.clone()))
            .collect();
    }
    if apps.len() < 5 {
        apps.push((String::new(), "Добавить".into()))
    }
    let w = r.width();
    let compact = w <= 245.;
    if compact {
        area.min.y += 1.
    } else if w <= 300. {
        area.min.y += 2.
    } else {
        area = area.expand2(vec2(6., 0.));
        area.min.y += if r.height() < 144. { 0. } else { 4. };
        area.max.y += 3.;
    }
    let cols = if compact { 3 } else { 5 };
    let rows = if compact { 3 } else { 1 };
    let gap = if compact { 2. } else { 4. };
    let dx = (area.width() + gap) / cols as f32;
    let dy = (area.height() + gap) / rows as f32;
    let count = if compact {
        apps.len().div_ceil(cols)
    } else {
        apps.len()
    };
    let max = count.saturating_sub(if compact { rows } else { cols });
    let scroll_id = ui.id().with("launch_scroll");
    let mut start = ui
        .data(|m| m.get_temp::<usize>(scroll_id))
        .unwrap_or(0)
        .min(max);
    if max > 0 && ui.rect_contains_pointer(area) {
        let wheel = ui.input(|i| i.raw_scroll_delta);
        let mut delta = if wheel.y != 0. { wheel.y } else { wheel.x };
        if DragAndDrop::has_payload_of_type::<DragShortcut>(ui.ctx()) {
            let now = ui.input(|i| i.time);
            let last = ui
                .data(|m| m.get_temp::<f64>(scroll_id.with("time")))
                .unwrap_or_default();
            if now - last > 0.29
                && let Some(p) = ui.input(|i| i.pointer.hover_pos())
            {
                let edge = if compact {
                    (p.y - area.top(), area.bottom() - p.y)
                } else {
                    (p.x - area.left(), area.right() - p.x)
                };
                let border = if compact { 6. } else { 12. };
                if edge.0 < border {
                    delta = 1.
                } else if edge.1 < border {
                    delta = -1.
                }
                if delta != 0. {
                    ui.data_mut(|m| m.insert_temp(scroll_id.with("time"), now))
                }
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if delta != 0. {
            start = if delta > 0. {
                start.saturating_sub(1)
            } else {
                (start + 1).min(max)
            }
        }
    }
    ui.data_mut(|m| m.insert_temp(scroll_id, start));
    let offset = if compact { start * cols } else { start };
    let drag = DragAndDrop::payload::<DragShortcut>(ui.ctx());
    for (i, (key, name)) in apps.iter().skip(offset).take(rows * cols).enumerate() {
        let cell = at(
            area,
            (i % cols) as f32 * dx,
            (i / cols) as f32 * dy,
            dx - gap,
            dy - gap,
        );
        let (action, reordered) = shortcut(ui, cell, key, pinned);
        let hover = action.hovered();
        let held = drag.as_ref().is_some_and(|s| &s.0 == key);
        let target = !held && action.contains_pointer() && drag.is_some() && !key.is_empty();
        if action.secondary_clicked() && pinned && !key.is_empty() {
            d.shortcut = Some(key.clone())
        }
        if action.clicked() {
            if key.is_empty() {
                d.open("launch")
            } else {
                d.cmd(n, ui, "run", json!({"key":key}))
            }
        }
        if let Some(source) = reordered {
            d.cmd(n, ui, "order", json!({"key":source,"target":key}))
        }
        if drag.is_none() {
            action.on_hover_text(name);
        }
        let label = w > 300.;
        let fs = if w >= 555. {
            14.
        } else if w > 390. {
            12.
        } else if w > 338. {
            11.
        } else {
            10.
        };
        let side = if compact {
            (w * 0.21).min(r.height() * 0.19).min(38.)
        } else if !label {
            (w * 0.15).clamp(28., 40.)
        } else if r.height() >= 200. {
            (w * 0.14).min(76.)
        } else {
            (w * 0.115).min(if r.height() < 144. { 43. } else { 65. })
        }
        .min(cell.width())
        .min(cell.height() - if label { fs + 9. } else { 0. });
        let center = cell.center() - vec2(0., if label { (fs + 9.) / 2. } else { 0. });
        let icon = square(
            center,
            side * if target {
                0.88
            } else if hover {
                0.94
            } else {
                1.
            },
        );
        badge(ui, icon, n, d, key, name);
        if held {
            fill(
                ui,
                icon,
                (side * 0.26) as u8,
                Color32::from_black_alpha(130),
            )
        }
        if target {
            ui.painter()
                .rect_stroke(icon, 8, Stroke::new(2_f32, d.ac), StrokeKind::Inside);
        }
        if label {
            centered(
                ui,
                Rect::from_center_size(
                    pos2(center.x, center.y + side / 2. + 7. + fs / 2.),
                    vec2(cell.width(), fs + 3.),
                ),
                name,
                fs,
                false,
                if hover { d.ac } else { INK },
            )
        }
    }
}

// Reduce each decoded icon to a single accent at upload time. No CPU copy of
// the image or off-screen blur pass is needed by the game card.
pub fn remember_tint(c: &Context, path: &str, pixels: &[u8]) {
    let mut sum = [0_u64; 3];
    let mut weights = 0_u64;
    for p in pixels.chunks_exact(4) {
        let spread = p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]);
        let weight = p[3] as u64 * (spread as u64 + 10);
        for i in 0..3 {
            sum[i] += weight * p[i] as u64
        }
        weights += weight;
    }
    if weights > 0 {
        let [red, green, blue] = sum.map(|v| (v / weights) as u8);
        c.data_mut(|m| m.insert_temp(Id::new(("game-accent", path)), rgb(red, green, blue)));
    }
}

fn game_scene(ui: &Ui, r: Rect) {
    // Load the bundled scene only for titles with no usable Windows icon.
    let id = Id::new("nova-game-scene");
    let texture = ui.data(|m| m.get_temp::<TextureHandle>(id)).or_else(|| {
        let pixels = ::image::load_from_memory(include_bytes!("../assets/game.webp"))
            .ok()?
            .to_rgba8();
        let image = ColorImage::from_rgba_unmultiplied(
            [pixels.width() as _, pixels.height() as _],
            &pixels,
        );
        let texture = ui
            .ctx()
            .load_texture("game-scene", image, TextureOptions::LINEAR);
        ui.data_mut(|m| m.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(t) = texture {
        let cover = r.width() <= 300. || r.height() >= 215.;
        let w = if cover {
            r.width()
        } else {
            (r.width() * 0.66).max(230.)
        };
        let draw = Rect::from_min_max(pos2(r.right() - w, r.top()), r.max);
        let size = t.size_vec2();
        let factor = (w / size.x).max(draw.height() / size.y);
        let uv = draw.size() / (size * factor);
        let start = (Vec2::splat(1.) - uv) * vec2(0.5, 0.68);
        Image::new((t.id(), draw.size()))
            .uv(Rect::from_min_size(start.to_pos2(), uv))
            .corner_radius(20)
            .paint_at(ui, draw);
    }
}

fn game(ui: &Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let w = r.width();
    let compact = w <= 245.;
    let small = w <= 300.;
    let tall = r.height() >= 215.;
    let active = n.game.is_some();
    let manual = n.game.as_ref().is_some_and(|(key, _)| key.is_empty());
    let e = if manual { None } else { selected(n, d) };
    let title = if manual {
        "Вручную"
    } else {
        e.as_ref().map_or("Добавить игру", |e| e.name.as_str())
    };
    let icon = e.as_ref().and_then(|e| d.icon(n, &e.id));
    let valorant = title.eq_ignore_ascii_case("valorant");
    let cs = title.eq_ignore_ascii_case("cs2") || title.eq_ignore_ascii_case("counter-strike 2");
    let scene = !manual && icon.is_none() && !valorant && !cs;
    let tint = e
        .as_ref()
        .and_then(|e| ui.data(|m| m.get_temp::<Color32>(Id::new(("game-accent", e.path.as_str())))))
        .unwrap_or(if valorant {
            rgb(255, 64, 88)
        } else if cs {
            rgb(246, 145, 36)
        } else {
            d.ac
        });
    if !manual {
        if scene {
            game_scene(ui, r)
        }
        // Keep the tint inside the rounded card even when a floating menu
        // expands the native region beyond the corner during a drag.
        let mut mesh = Mesh::default();
        let rad = 20_f32;
        let p = r.shrink(rad);
        mesh.colored_vertex(
            r.center(),
            if scene {
                d.base.gamma_multiply(0.65)
            } else {
                d.base
                    .lerp_to_gamma(tint, if compact { 0.05 } else { 0.18 })
            },
        );
        for (i, c) in [
            p.left_top(),
            p.right_top(),
            p.right_bottom(),
            p.left_bottom(),
        ]
        .iter()
        .enumerate()
        {
            for j in 0..=7 {
                let angle = std::f32::consts::FRAC_PI_2 * (i as f32 - 2. + j as f32 / 7.);
                let pt = *c + Vec2::angled(angle) * rad;
                let edge = (pt.x - r.left()) / w;
                let v = (pt.y - r.top()) / r.height();
                let strength = if compact {
                    0.055 + 0.07 * (1. - v)
                } else {
                    0.27 + 0.13 * v
                };
                let shade = if scene {
                    d.base.gamma_multiply(1. - edge * (0.39 + v * 0.36))
                } else {
                    d.base.lerp_to_gamma(tint, edge * strength)
                };
                mesh.colored_vertex(pt, shade);
            }
        }
        let end = mesh.vertices.len() as u32 - 1;
        for i in 1..=end {
            mesh.add_triangle(0, i, i % end + 1)
        }
        ui.painter().add(Shape::mesh(mesh));
        if !compact && icon.is_none() {
            let size = 104_f32.min(w * 0.29);
            let mark = Rect::from_min_size(
                pos2(r.right() - size - 26., r.bottom() - size * 0.86 - 13.),
                vec2(size, size * 0.86),
            );
            if valorant {
                let p = |x, y| mark.min + mark.size() * vec2(x, y);
                for pts in [
                    vec![p(0., 0.), p(0., 0.53), p(0.34, 1.), p(0.74, 1.)],
                    vec![p(0.34, 0.48), p(0.64, 0.48), p(0.85, 0.72), p(0.54, 0.72)],
                    vec![p(0.64, 0.48), p(1., 0.), p(1., 0.53), p(0.85, 0.72)],
                ] {
                    ui.painter()
                        .add(Shape::convex_polygon(pts, tint, Stroke::NONE));
                }
            } else if cs {
                center(ui, mark, "CS2", size * 0.44, rgb(255, 237, 196));
            }
        }
    }
    let body = header(
        ui,
        r,
        d,
        "game",
        "Игровой режим",
        "Игра",
        "gear",
        "Профили для игр",
    );
    let sw = if small {
        vec2(33., 20.)
    } else {
        vec2(39., 23.)
    };
    let toggle = Rect::from_center_size(
        pos2(
            body.right() - sw.x / 2.,
            body.top() - if small { 12.5 } else { 15.5 },
        ),
        sw,
    );
    let response = hit(ui, toggle, "Игровой режим").on_hover_text("Игровой режим");
    if response.clicked() {
        d.cmd(n, ui, "manual", json!({}))
    }
    fill(
        ui,
        toggle,
        20,
        if active {
            d.ac
        } else {
            Color32::from_white_alpha(if response.hovered() { 90 } else { 63 })
        },
    );
    stroke_box(ui, toggle, 20, OUTLINE);
    let progress = if n.p.motion {
        ui.ctx().animate_bool_with_time(response.id, active, 0.12)
    } else {
        u8::from(active) as f32
    };
    ui.painter().circle_filled(
        toggle.left_center() + vec2(sw.y / 2. + progress * (sw.x - sw.y), 0.),
        sw.y / 2. - 3.,
        if active { d.ink } else { Color32::WHITE },
    );
    let bh = if small {
        if r.height() < 140. { 28. } else { 29. }
    } else if r.height() < 144. {
        28.
    } else if tall {
        39.
    } else {
        32.
    };
    let bw = if compact {
        body.width()
    } else if small {
        112.
    } else if tall {
        130.
    } else {
        117.
    };
    let action = at(body, 0., body.height() - bh, bw, bh);
    let mut info = Rect::from_min_max(body.min, pos2(body.right(), action.top() - 3.));
    if let Some(t) = icon {
        if compact {
            let s = if w <= 135. { 24. } else { 29. };
            tex(ui, square(info.left_center() + vec2(s / 2., 0.), s), &t, 7);
            info.min.x += s + if w <= 135. { 5. } else { 7. };
        } else {
            let s = (r.height() * 0.57).min(w * 0.34).min(body.height() * 0.88);
            let area = square(
                pos2(body.right() - s / 2., r.center().y + r.height() * 0.06),
                s,
            );
            tex(ui, area, &t, (s * 0.12) as u8);
            info.max.x = info.max.x.min(area.left() - 8.);
        }
    }
    let profile = library::profile_key(&n.p, e.as_ref().map_or("", |e| e.key.as_str()))
        .filter(|key| n.p.sound.profiles.contains_key(key))
        .map(|key| {
            format!(
                "Профиль «{}»",
                if key.starts_with("game/") {
                    "Личный"
                } else {
                    &key
                }
            )
        });
    let sub = if let Some((_, started)) = &n.game {
        let t = started.elapsed().as_secs();
        let clock = format!("{}:{:02}", t / 60, t % 60);
        if w < 200. {
            clock
        } else {
            profile.map_or_else(|| clock.clone(), |p| format!("{clock} · {p}"))
        }
    } else if e.is_some() {
        profile.unwrap_or_default()
    } else {
        String::new()
    };
    let tip = if sub.is_empty() {
        title.to_owned()
    } else {
        format!("{title}\n{sub}")
    };
    let choice = hit(ui, info, "Игра").on_hover_text(tip);
    if choice.clicked() {
        d.open("games")
    }
    let size = if w <= 135. {
        12.
    } else if compact {
        12.5
    } else if small || r.height() <= 156. {
        17.
    } else if tall {
        (w * 0.06).clamp(23., 35.)
    } else {
        20.
    };
    let fs = if compact {
        10.
    } else if small {
        11.
    } else if tall {
        15.
    } else {
        12.5
    };
    let mut row = info.translate(vec2(0., if sub.is_empty() { 0. } else { -(fs + 5.) / 2. }));
    if w >= 200. && info.width() > 95. {
        row.max.x -= 18.;
        let text = ui.painter().layout_no_wrap(
            title.into(),
            FontId::new(size, FontFamily::Name("boss".into())),
            INK,
        );
        tool_icon(
            ui,
            square(
                row.left_center() + vec2(text.size().x.min(row.width()) + 10., 0.),
                14.,
            ),
            "down",
            INK,
        );
    }
    txt(
        ui,
        row,
        title,
        size,
        true,
        if choice.hovered() { d.ac } else { INK },
    );
    if !sub.is_empty() {
        txt(
            ui,
            info.translate(vec2(0., (size + 5.) / 2.)),
            &sub,
            fs,
            false,
            SECONDARY,
        )
    }
    let label = if active {
        "Завершить"
    } else if e.is_some() {
        "Запустить"
    } else {
        "Выбрать"
    };
    fill(ui, action, if compact { 9 } else { 11 }, d.ac);
    if tap(ui, action, label) {
        if active {
            d.cmd(n, ui, "manual", json!({}))
        } else if let Some(e) = e {
            d.cmd(n, ui, "run", json!({"key":e.id}))
        } else {
            d.open("games")
        }
    }
    let fs = if small { 12. } else { 13. };
    let g = ui.painter().layout_no_wrap(
        label.into(),
        FontId::new(fs, FontFamily::Name("boss".into())),
        d.ink,
    );
    tool_icon(
        ui,
        square(action.center() - vec2(g.size().x / 2. + 3., 0.), 14.),
        if active { "stop" } else { "play" },
        d.ink,
    );
    center(ui, action.translate(vec2(9., 0.)), label, fs, d.ink)
}

fn matches_profile(s: &audio::Snapshot, mix: &prefs::Mix) -> bool {
    mix.iter().all(|(id, level)| {
        let (volume, muted) = if id.is_empty() {
            (s.master, s.muted)
        } else if let Some(a) = s.apps.iter().find(|a| a.key == *id) {
            (a.volume, a.muted)
        } else {
            return false;
        };
        (level.volume - volume).abs() < 0.006 && level.muted == muted
    })
}
fn profiles(ui: &Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let mut body = header(
        ui,
        r,
        d,
        "profiles",
        "Профили звука",
        "Профили",
        "mixer",
        "Настроить и сохранить профили",
    );
    let w = r.width();
    let compact = w <= 245.;
    body.min.y += if compact { 4. } else { 6. };
    let mut names =
        n.p.sound
            .profiles
            .iter()
            .filter(|(k, _)| !k.starts_with("game/"));
    let active = names
        .clone()
        .find(|(_, mix)| matches_profile(&n.s, mix))
        .map(|(k, _)| k.clone());
    let mut list = names
        .by_ref()
        .take(3)
        .map(|(k, _)| k.clone())
        .collect::<Vec<_>>();
    if let Some(name) = &active
        && !list.contains(name)
    {
        list[2] = name.clone()
    }
    let count = list.len();
    let add_width = if count == 0 {
        body.width()
    } else if w <= 390. {
        30.
    } else {
        37.
    };
    let dx = (body.width() - add_width) / count.max(1) as f32;
    let dy = ((body.height() - 8.) / 3.).min(42.) + 4.;
    let h = (body.height() * 0.72).clamp(32., 55.);
    for i in 0..=count {
        let key = list.get(i);
        let add = key.is_none();
        if compact && add && count == 3 {
            break;
        }
        let b = if compact {
            at(body, 0., dy * i as f32, body.width(), dy - 4.)
        } else {
            at(
                body,
                i as f32 * dx,
                (body.height() - h) / 2.,
                if add { add_width } else { dx - 6. },
                h,
            )
        };
        let current = key.is_some() && key == active.as_ref();
        let label = key.map_or(
            if compact {
                "Сохранить"
            } else if count == 0 {
                "Сохранить микс"
            } else {
                ""
            },
            String::as_str,
        );
        let res = hit(ui, b, label).on_hover_text(if add {
            "Сохранить текущий микс"
        } else {
            label
        });
        if res.clicked() {
            if let Some(k) = key {
                d.cmd(n, ui, "profile", json!({"key":k}))
            } else {
                gpu_panels::edit(n, d, "")
            }
        }
        let k = if current || add && compact { d.ac } else { INK };
        fill(
            ui,
            b,
            if compact { 8 } else { 10 },
            if current {
                d.ac.gamma_multiply(0.15)
            } else if add && compact {
                Color32::TRANSPARENT
            } else {
                Color32::from_white_alpha(12)
            },
        );
        stroke_box(
            ui,
            b,
            if compact { 8 } else { 10 },
            if res.hovered() { d.ac } else { OUTLINE },
        );
        let fs = if w < 200. {
            11.
        } else if compact {
            12.
        } else if w <= 338. {
            11.
        } else if w <= 390. {
            12.
        } else if w >= 555. {
            15.
        } else {
            13.
        };
        let lower = label.to_lowercase();
        let icon = if add {
            "add"
        } else if lower.contains("игр") {
            "game"
        } else if lower.contains("муз") {
            "music"
        } else {
            "head"
        };
        let mut text = b.shrink2(vec2(4., 0.)).translate(vec2(0., -0.5));
        if compact || add || w > 338. {
            let width = ui
                .painter()
                .layout_no_wrap(label.into(), FontId::proportional(fs), k)
                .size()
                .x;
            let x = if label.is_empty() {
                b.center().x
            } else {
                (b.center().x - width / 2. - 3.).max(b.left() + 11.)
            };
            tool_icon(
                ui,
                square(pos2(x, b.center().y), if compact { 14. } else { 16. }),
                icon,
                k,
            );
            text.min.x += if compact { 17. } else { 19. };
        }
        if !label.is_empty() {
            centered(ui, text, label, fs, false, k)
        }
    }
}

pub fn chart(ui: &Ui, r: Rect, series: &[[i32; 3]], i: usize, color: Color32) {
    let values = &series[series.len().saturating_sub(38)..];
    let count = values.iter().filter(|v| v[i] >= 0).count();
    if count < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    let mut line = Vec::with_capacity(count);
    for (j, v) in values.iter().filter(|v| v[i] >= 0).enumerate() {
        let x = r.left() + r.width() * j as f32 / (count - 1) as f32;
        let y = r.bottom() - 1. - (r.height() - 2.) * (v[i].min(100) as f32 * 0.01).powf(0.76);
        let at = pos2(x, y);
        line.push(at);
        mesh.colored_vertex(at, color.gamma_multiply(0.23));
        mesh.colored_vertex(pos2(x, r.bottom()), Color32::TRANSPARENT);
        if j > 0 {
            let q = j as u32 * 2;
            mesh.add_triangle(q - 2, q - 1, q);
            mesh.add_triangle(q - 1, q + 1, q)
        }
    }
    ui.painter().add(Shape::mesh(mesh));
    ui.painter().add(Shape::line(
        line,
        Stroke::new(if r.height() <= 25. { 1_f32 } else { 1.6_f32 }, color),
    ));
}
fn system(ui: &Ui, r: Rect, n: &mut Nova, d: &mut Deck) {
    let mut body = header(
        ui,
        r,
        d,
        "system",
        "Система",
        "Система",
        "right",
        "Подробнее",
    );
    let w = r.width();
    let small = w <= 300.;
    let tall = !small && r.height() >= 200.;
    let rows = small || tall;
    body.min.y += if small { 3. } else { 7. };
    let gap = if small {
        2.
    } else if tall {
        12.
    } else if w <= 338. {
        9.
    } else if w <= 390. {
        12.
    } else {
        20.
    };
    let dx = (body.width() + gap) / 3.;
    let dy = (body.height() + gap) / 3.;
    for (i, label) in ["CPU", "GPU", "RAM"].iter().enumerate() {
        let cell = if rows {
            at(body, 0., i as f32 * dy, body.width(), dy - gap)
        } else {
            at(body, i as f32 * dx, 0., dx - gap, body.height())
        };
        let res = hit(ui, cell, label);
        if res.clicked() {
            d.open("system")
        }
        let value = n
            .series
            .last()
            .map(|s| s[i])
            .filter(|v| *v >= 0)
            .map_or_else(|| "—".into(), |v| format!("{v}%"));
        let fs = if w < 200. {
            12.
        } else if small {
            14.
        } else if tall {
            21.
        } else if w <= 338. {
            14.
        } else if w <= 390. {
            16.
        } else if w >= 555. {
            24.
        } else {
            18.
        };
        let color = if res.hovered() || i == 0 {
            d.ac
        } else if i == 1 {
            d.ac.lerp_to_gamma(INK, 0.48)
        } else {
            INK
        };
        let mut graph = cell;
        if tall {
            txt(
                ui,
                cell.translate(vec2(0., -13.)),
                label,
                12.,
                false,
                SECONDARY,
            );
            txt(ui, cell.translate(vec2(0., 8.)), &value, fs, true, INK);
            graph.min.x += 68.;
        } else {
            let width = if w < 200. {
                61.
            } else if w <= 245. {
                66.
            } else if small {
                74.
            } else {
                cell.width()
            };
            let head = at(
                cell,
                0.,
                0.,
                width,
                if small { cell.height() } else { fs + 5. },
            );
            txt(
                ui,
                head,
                label,
                if w <= 338. { 11. } else { 12. },
                small,
                SECONDARY,
            );
            ui.painter().text(
                head.right_center(),
                Align2::RIGHT_CENTER,
                &value,
                // Reserve the graph's x position even at 100% on a square tile.
                FontId::new(
                    if w <= 245. && value == "100%" {
                        fs - 1.
                    } else {
                        fs
                    },
                    FontFamily::Name("boss".into()),
                ),
                INK,
            );
            if small {
                graph.min.x += width + 6.;
                graph = graph.shrink2(vec2(0., graph.height() * 0.1))
            } else {
                graph.min.y += head.height() + 3.
            }
        }
        chart(ui, graph, &n.series, i, color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_orders_shortcuts_without_launching_or_moving_tile() {
        let c = Context::default();
        let pointer = |x: f32, pressed: bool| Event::PointerButton {
            pos: pos2(x, 45.),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let frame = |events: Vec<Event>| {
            let mut out = Vec::new();
            let _ = c.run(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(180., 128.))),
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        if ui
                            .interact(ui.max_rect(), Id::new("tile"), Sense::drag())
                            .dragged()
                        {
                            out.push("tile".to_owned())
                        }
                        for (i, key) in ["one", "two"].iter().enumerate() {
                            let (res, order) = shortcut(
                                ui,
                                square(pos2(40. + i as f32 * 40., 45.), 36.),
                                key,
                                true,
                            );
                            if res.clicked() {
                                out.push(format!("run {key}"))
                            }
                            if let Some(src) = order {
                                out.push(format!("move {src} to {key}"))
                            }
                        }
                    });
                },
            );
            out
        };
        frame(vec![]);
        frame(vec![
            Event::PointerMoved(pos2(40., 45.)),
            pointer(40., true),
        ]);
        assert_eq!(frame(vec![pointer(40., false)]), ["run one"]);
        frame(vec![pointer(40., true)]);
        assert!(frame(vec![Event::PointerMoved(pos2(80., 45.))]).is_empty());
        assert_eq!(frame(vec![pointer(80., false)]), ["move one to two"]);
        frame(vec![pointer(80., true)]);
        assert!(frame(vec![Event::PointerMoved(pos2(126., 45.))]).is_empty());
        assert!(frame(vec![pointer(126., false)]).is_empty());
    }
    #[test]
    fn active_profile_requires_every_saved_channel() {
        let mix = prefs::Mix::from([
            (
                String::new(),
                prefs::Level {
                    volume: 0.6,
                    muted: false,
                },
            ),
            (
                "game".into(),
                prefs::Level {
                    volume: 0.4,
                    muted: true,
                },
            ),
        ]);
        let mut s = audio::Snapshot {
            master: 0.6,
            ..Default::default()
        };
        assert!(!matches_profile(&s, &mix));
        s.apps.push(audio::Channel {
            key: "game".into(),
            volume: 0.4,
            muted: true,
            ..Default::default()
        });
        assert!(matches_profile(&s, &mix));
        s.apps[0].muted = false;
        assert!(!matches_profile(&s, &mix));
    }
}

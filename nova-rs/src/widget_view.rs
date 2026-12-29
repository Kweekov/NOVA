//! Native widget controls. Local events also run in preview, OS commands require a live host.
use super::*;
use crate::native::Deck;
use crate::widget_spec::{Component, Widget};
use egui::scroll_area::ScrollSource;
use std::fmt::Write as _;
use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};

const SUB: Color32 = Color32::from_rgba_premultiplied(186, 184, 184, 191);
const GAP: f32 = 4.;
const DEMO: [[i32; 3]; 9] = [
    [18, 30, 40],
    [24, 24, 40],
    [36, 58, 41],
    [30, 52, 41],
    [27, 44, 42],
    [33, 54, 43],
    [18, 48, 42],
    [26, 30, 42],
    [22, 38, 42],
];

pub fn icon(name: &str) -> &'static str {
    match name {
        "clock" => "\u{e823}",
        "game" => PAD,
        "sound" => "\u{e767}",
        "star" => STAR,
        "heart" => "\u{eb51}",
        "system" => "\u{e9d9}",
        "music" => "\u{e8d6}",
        _ => "\u{e80a}",
    }
}

pub fn component_height(c: &Component) -> f32 {
    use Component::*;
    match c {
        Text { .. } => 24.,
        Clock { .. } | Slider { .. } => 48.,
        Toggle { .. } | Metric { .. } => 32.,
        Progress { .. } => 38.,
        Button { .. } => 36.,
        Counter { .. } => 54.,
    }
}

fn body(r: Rect) -> Rect {
    let (side, top, bottom) = if r.width() <= 300. {
        (12., 38., 12.)
    } else {
        (16., 46., 14.)
    };
    Rect::from_min_max(r.min + vec2(side, top), r.max - vec2(side, bottom))
}

fn content_height(spec: &Widget) -> f32 {
    spec.components.iter().map(component_height).sum::<f32>()
        + GAP * spec.components.len().saturating_sub(1) as f32
}

pub fn scrolls(spec: &Widget, r: Rect) -> bool {
    content_height(spec) > body(r).height()
}

fn now() -> SYSTEMTIME {
    let mut time = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut time) };
    time
}

fn clock(t: &SYSTEMTIME, seconds: bool) -> String {
    if seconds {
        format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
    } else {
        format!("{:02}:{:02}", t.wHour, t.wMinute)
    }
}

fn read(d: &Deck, spec: &Widget, key: &str, default: i32) -> i32 {
    d.widget_values
        .get(&spec.id)
        .and_then(|values| values.get(key))
        .copied()
        .unwrap_or(default)
}

fn write(d: &mut Deck, spec: &Widget, key: &str, value: i32) {
    d.widget_values
        .entry(spec.id.clone())
        .or_default()
        .insert(key.into(), value);
    d.kit.event = Some((key.into(), value));
}

fn column(source: &str) -> Option<usize> {
    ["cpu", "gpu", "ram"].iter().position(|k| *k == source)
}

fn series(n: Option<&Nova>) -> &[[i32; 3]] {
    n.map_or(&DEMO[..], |n| n.series.as_slice())
}

fn system_signal(n: Option<&Nova>, name: &str) -> Option<i32> {
    if let Some(i) = column(name) {
        return series(n)
            .last()
            .map(|s| s[i])
            .filter(|v| *v >= 0)
            .map(|v| v.min(100));
    }
    if n.is_some_and(|n| n.s.device.is_empty() && n.s.device_id.is_empty()) {
        return None;
    }
    let x = match name {
        "volume" => n.map_or(0.72, |n| n.s.master),
        "peak" => n.map_or(0.46, |n| if n.s.muted { 0. } else { n.s.peak }),
        _ => return None,
    };
    (x.is_finite() && x >= 0.).then(|| (x.clamp(0., 1.) * 100.).round() as i32)
}

fn signal(n: Option<&Nova>, d: &Deck, spec: &Widget, name: &str) -> Option<i32> {
    system_signal(n, name).or_else(|| {
        spec.components.iter().find_map(|c| match c {
            Component::Slider { key, default, .. } if key == name => {
                Some(read(d, spec, key, i32::from(*default)).clamp(0, 100))
            }
            _ => None,
        })
    })
}

pub fn inputs(n: Option<&Nova>, tick: i32) -> crate::widget_lua::Inputs {
    let t = now();
    let level = |name| system_signal(n, name).unwrap_or(-1);
    crate::widget_lua::Inputs {
        cpu: level("cpu"),
        gpu: level("gpu"),
        ram: level("ram"),
        volume: level("volume"),
        peak: level("peak"),
        time: clock(&t, true),
        date: format!("{:02}.{:02}.{:04}", t.wDay, t.wMonth, t.wYear),
        track: n
            .map_or("Orbit", |n| n.m.title.as_str())
            .chars()
            .take(200)
            .collect(),
        artist: n
            .map_or("Pulse District", |n| n.m.artist.as_str())
            .chars()
            .take(200)
            .collect(),
        playing: n.is_none_or(|n| n.m.playing),
        tick,
    }
}

fn percent(v: Option<i32>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{v}%"))
}

fn template(text: &str, n: Option<&Nova>, d: &Deck, spec: &Widget, t: &SYSTEMTIME) -> String {
    // Expand only the original placeholders. Media metadata is literal, even with braces.
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((prefix, tail)) = rest.split_once('{')
        && let Some((name, suffix)) = tail.split_once('}')
    {
        out.push_str(prefix);
        rest = suffix;
        match name {
            "time" => out.push_str(&clock(t, false)),
            "date" => {
                let _ = write!(out, "{:02}.{:02}.{:04}", t.wDay, t.wMonth, t.wYear);
            }
            "track" | "artist" => {
                let value = if name == "track" {
                    n.map_or("Orbit", |n| n.m.title.as_str())
                } else {
                    n.map_or("Pulse District", |n| n.m.artist.as_str())
                };
                if value.is_empty() {
                    out.push('—')
                } else {
                    out.extend(value.chars().take(200));
                }
            }
            _ => {
                let local = spec.components.iter().find_map(|c| match c {
                    Component::Counter { key, default, .. } if key == name => Some(
                        read(d, spec, key, *default)
                            .clamp(-999999, 999999)
                            .to_string(),
                    ),
                    Component::Toggle { key, default, .. } if key == name => {
                        let on = read(d, spec, key, i32::from(*default)) != 0;
                        Some(if on { "Вкл" } else { "Выкл" }.into())
                    }
                    _ => None,
                });
                out.push_str(&local.unwrap_or_else(|| percent(signal(n, d, spec, name))));
            }
        }
    }
    out.push_str(rest);
    out
}

fn header(ui: &Ui, r: Rect, d: &mut Deck, spec: &Widget, live: bool) {
    let compact = r.width() <= 300.;
    let body = body(r);
    let h = if compact { 25. } else { 30. };
    let y = if compact { 22. } else { 26. };
    let button = Rect::from_center_size(pos2(body.right() + 4. - h * 0.5, r.top() + y), vec2(h, h));
    let show_icon = r.width() >= 180.;
    let right = if live {
        button.left() - 5.
    } else {
        body.right()
    };
    let mut title = Rect::from_min_max(
        pos2(body.left(), button.top()),
        pos2(right, button.bottom()),
    );
    if live && d.edit && !compact {
        let c = button.center() - vec2(33., 0.);
        for dx in [-3., 3.] {
            for dy in [-5., 0., 5.] {
                ui.painter()
                    .circle_filled(c + vec2(dx, dy), 1.25, Color32::from_white_alpha(100));
            }
        }
        title.max.x -= 27.;
    }
    if show_icon {
        glyph(
            ui,
            at(title, 0., 0., 18., h),
            icon(&spec.icon),
            if compact { 14. } else { 16. },
            d.ac,
        );
        title.min.x += 23.;
    }
    txt(
        ui,
        title,
        &spec.title,
        if compact { 13.5 } else { 16. },
        true,
        INK,
    );
    if !live {
        return;
    }
    let settings = ui
        .interact(
            button,
            ui.id().with(("kit-settings", &spec.id)),
            Sense::click(),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("Настроить · {}", spec.title));
    if settings.hovered() || settings.has_focus() {
        fill(ui, button, 8, HOVER);
    }
    glyph(
        ui,
        button,
        GEAR,
        if compact { 14. } else { 16. },
        if settings.hovered() { d.ac } else { INK },
    );
    if settings.clicked() {
        d.kit.selected = spec.id.clone();
        d.open("kit-detail")
    }
}

fn clicked(ui: &Ui, r: Rect, key: &str, tip: &str) -> bool {
    let res = ui
        .interact(r, ui.id().with(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip);
    if res.hovered() || res.has_focus() {
        fill(ui, r, 8, HOVER);
    }
    res.clicked()
}

fn command(action: &str, ui: &Ui, n: &mut Nova, d: &mut Deck) {
    match action {
        "play_pause" => d.cmd(n, ui, "play", serde_json::Value::Null),
        "previous" => d.cmd(n, ui, "prev", serde_json::Value::Null),
        "next" => d.cmd(n, ui, "next", serde_json::Value::Null),
        "mute" => d.cmd(n, ui, "mute", serde_json::json!({"key":"","on":!n.s.muted})),
        "open_mixer" => d.open("audio"),
        "open_music" => d.open("queue"),
        "open_games" => d.open("games"),
        _ => {}
    }
}

fn component(
    ui: &Ui,
    r: Rect,
    n: Option<&mut Nova>,
    d: &mut Deck,
    spec: &Widget,
    c: &Component,
    t: &SYSTEMTIME,
) {
    use Component::*;
    let w = r.width();
    let fs = if w <= 150. { 12. } else { 13. };
    match c {
        Text { text } => {
            let s = template(text, n.as_deref(), d, spec, t);
            txt(ui, r, &s, fs, false, SUB);
            if ui.rect_contains_pointer(r) {
                ui.interact(r, ui.id().with("text"), Sense::hover())
                    .on_hover_text(s);
            }
        }
        Clock { seconds } => {
            let scale = if *seconds { 4.7 } else { 3. };
            txt(
                ui,
                r,
                &clock(t, *seconds),
                (w / scale).min((r.height() - 3.) * 0.85).min(68.),
                true,
                INK,
            );
        }
        Metric { label, source } | Progress { label, source } => {
            let progress = matches!(c, Progress { .. });
            let value = signal(n.as_deref(), d, spec, source);
            let row = if progress { at(r, 0., 0., w, 22.) } else { r };
            let number = if w < 160. { 39. } else { 55. };
            let graph = !progress && w >= 205. && column(source).is_some();
            let span = if graph { (w * 0.35).min(192.) } else { 0. };
            txt(
                ui,
                at(row, 0., 0., w - number - span - 4., row.height()),
                label,
                fs,
                false,
                SUB,
            );
            if graph && let Some(i) = column(source) {
                gpu_tiles::chart(
                    ui,
                    at(
                        row,
                        w - number - span,
                        row.height() / 2. - 10.,
                        span - 8.,
                        20.,
                    ),
                    series(n.as_deref()),
                    i,
                    d.ac,
                );
            }
            let nr = at(row, w - number, 0., number, row.height());
            ui.painter().text(
                nr.right_center(),
                Align2::RIGHT_CENTER,
                percent(value),
                FontId::new(
                    if w < 160. || progress { 12. } else { 16. },
                    FontFamily::Name("boss".into()),
                ),
                if progress { d.ac } else { INK },
            );
            if progress {
                let track = at(r, 0., 26., w, 6.);
                fill(ui, track, 3, Color32::from_white_alpha(36));
                if let Some(v) = value.filter(|v| *v > 0) {
                    fill(ui, at(track, 0., 0., w * v as f32 / 100., 6.), 3, d.ac);
                }
            }
        }
        Toggle {
            key,
            label,
            default,
        } => {
            let mut on = read(d, spec, key, i32::from(*default)) != 0;
            if clicked(ui, r, "toggle", label) {
                on = !on;
                write(d, spec, key, i32::from(on));
            }
            txt(
                ui,
                at(r, 0., 0., w - 43., r.height()),
                label,
                fs,
                false,
                INK,
            );
            let track = at(r, w - 36., 5., 36., 22.);
            fill(
                ui,
                track,
                11,
                if on {
                    d.ac
                } else {
                    Color32::from_white_alpha(66)
                },
            );
            ui.painter().circle_filled(
                track.left_center() + vec2(if on { 25. } else { 11. }, 0.),
                8.,
                if on { d.ink } else { INK },
            );
        }
        Counter {
            key,
            label,
            default,
            step,
        } => {
            let mut v = read(d, spec, key, *default).clamp(-999999, 999999);
            let horizontal = w >= 228.;
            let span = if horizontal { 130. } else { w.min(178.) };
            let x = if horizontal { w - span } else { 0. };
            let y = if horizontal { 12. } else { 22. };
            let area = if horizontal {
                at(r, 0., 0., x - 8., r.height())
            } else {
                at(r, 0., 0., w, 20.)
            };
            txt(ui, area, label, fs, false, SUB);
            let side = if w < 118. { 24. } else { 30. };
            for (sign, offset, symbol, tip) in [
                (-1, x, "−", "Уменьшить"),
                (1, x + span - side, "+", "Увеличить"),
            ] {
                let control = at(r, offset, y, side, 30.);
                fill(ui, control, 8, d.ac.gamma_multiply(0.13));
                if clicked(ui, control, symbol, tip) {
                    let next = v.saturating_add(sign * *step).clamp(-999999, 999999);
                    if next != v {
                        v = next;
                        write(d, spec, key, v);
                    }
                }
                center(ui, control, symbol, 17., d.ac);
            }
            let value = at(r, x + side, y, span - 2. * side, 30.);
            center(
                ui,
                value,
                &v.to_string(),
                (value.width() / 4.9).min(16.),
                INK,
            );
        }
        Slider {
            key,
            label,
            default,
        } => {
            txt(ui, at(r, 0., 0., w, 20.), label, fs, false, SUB);
            let level = read(d, spec, key, i32::from(*default)).clamp(0, 100);
            if let Some(value) = gpu_player::fader(
                ui,
                at(r, 0., 22., w, 24.),
                d.ac,
                key,
                level as f32 / 100.,
                0.,
            ) && value as i32 != level
            {
                write(d, spec, key, value as i32);
            }
        }
        Button { label, action } => {
            let button = r.shrink2(vec2(0., 2.));
            fill(ui, button, 9, d.ac.gamma_multiply(0.14));
            let event = action.strip_prefix("event:").filter(|key| !key.is_empty());
            let tip = if n.is_some() || event.is_some() {
                label.as_str()
            } else {
                "Действие доступно на рабочем столе"
            };
            if clicked(ui, button, "action", tip) {
                if let Some(key) = event {
                    d.kit.event = Some((key.into(), 1));
                } else if let Some(n) = n {
                    command(action, ui, n, d);
                }
            }
            let mut job = text::LayoutJob::simple_singleline(
                label.clone(),
                FontId::new(fs, FontFamily::Name("boss".into())),
                d.ac,
            );
            job.wrap.max_rows = 1;
            job.wrap.break_anywhere = true;
            job.wrap.max_width = w - 10.;
            let text = ui.painter().layout_job(job);
            ui.painter()
                .galley(button.center() - text.size() * 0.5, text, d.ac);
        }
    }
}

pub fn draw(ui: &mut Ui, r: Rect, mut n: Option<&mut Nova>, d: &mut Deck, spec: &Widget) {
    header(ui, r, d, spec, n.is_some());
    let viewport = body(r);
    let mut content = ui.new_child(
        UiBuilder::new()
            .id_salt(("kit", &spec.id))
            .max_rect(viewport)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    content.set_clip_rect(viewport.intersect(ui.clip_rect()));
    content.spacing_mut().item_spacing = vec2(0., GAP);
    let height = content_height(spec);
    let extra = (viewport.height() - height).max(0.);
    let clock = spec
        .components
        .iter()
        .position(|c| matches!(c, Component::Clock { .. }));
    let expand = if clock.is_some() { extra.min(40.) } else { 0. };
    let t = now();
    let mut paint = |ui: &mut Ui| {
        let center = spec.components.len() == 1 || clock.is_some();
        if center && extra > expand {
            ui.add_space((extra - expand) * 0.5);
        }
        for (i, c) in spec.components.iter().enumerate() {
            let add = if Some(i) == clock { expand } else { 0. };
            let line = row(ui, component_height(c) + add);
            if line.intersects(ui.clip_rect()) {
                let row_ui = ui.new_child(UiBuilder::new().id_salt(i).max_rect(line));
                component(&row_ui, line, n.as_deref_mut(), d, spec, c, &t);
            }
        }
    };
    if scrolls(spec, r) {
        ScrollArea::vertical()
            .id_salt("components")
            .scroll_source(ScrollSource {
                drag: false,
                ..Default::default()
            })
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .max_height(viewport.height())
            .show(&mut content, paint);
    } else {
        paint(&mut content);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Widget {
        crate::widget_spec::parse(
            r#"{
          "version":1,"id":"example","title":"Match",
          "components":[
            {"type":"toggle","key":"on","label":"Ready"},
            {"type":"counter","key":"wins","label":"Win","step":3,"default":999998},
            {"type":"slider","key":"target","label":"Target","default":25},
            {"type":"button","label":"Mixer","action":"open_mixer"}
          ]
        }"#
            .as_bytes(),
        )
        .unwrap()
    }

    #[test]
    fn template_reads_defaults_without_touching_saved_state() {
        let d = Deck::default();
        let spec = fixture();
        let t = SYSTEMTIME {
            wDay: 3,
            wMonth: 7,
            wYear: 2026,
            wHour: 1,
            wMinute: 9,
            wSecond: 8,
            ..Default::default()
        };
        assert_eq!(clock(&t, true), "01:09:08");
        assert_eq!(
            template(
                "{time} {date} {on} {wins} {target} {track} {artist} {cpu} {volume}",
                None,
                &d,
                &spec,
                &t
            ),
            "01:09 03.07.2026 Выкл 999998 25% Orbit Pulse District 22% 72%"
        );
        assert!(d.widget_values.is_empty());
        assert!(scrolls(
            &spec,
            Rect::from_min_size(Pos2::ZERO, vec2(128., 128.))
        ));
    }

    #[test]
    fn preview_inputs_are_bounded_and_do_not_need_system_services() {
        let sample = inputs(None, 42);
        assert_eq!((sample.cpu, sample.gpu, sample.ram), (22, 38, 42));
        assert_eq!((sample.volume, sample.peak), (72, 46));
        assert_eq!(sample.tick, 42);
        assert_eq!((sample.time.len(), sample.date.len()), (8, 10));
        assert_eq!(
            (sample.track.as_str(), sample.artist.as_str()),
            ("Orbit", "Pulse District")
        );
        assert!(sample.playing);
    }

    #[test]
    fn changes_emit_once_and_preview_disables_host_commands() {
        let c = Context::default();
        setup(&c);
        let mut d = Deck::default();
        let mut spec = fixture();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(280., 260.));
        assert!(!scrolls(&spec, r));
        let frame = |d: &mut Deck, spec: &Widget, events: Vec<Event>| {
            let _ = c.run(
                RawInput {
                    screen_rect: Some(r),
                    events,
                    ..Default::default()
                },
                |c| {
                    CentralPanel::default().frame(Frame::NONE).show(c, |ui| {
                        draw(ui, r, None, d, spec);
                    });
                },
            );
        };
        frame(&mut d, &spec, vec![]);
        let click = |d: &mut Deck, spec: &Widget, p, button| {
            let mut observed = vec![];
            frame(d, spec, vec![Event::PointerMoved(p)]);
            assert!(d.kit.event.is_none());
            for pressed in [true, false] {
                frame(
                    d,
                    spec,
                    vec![Event::PointerButton {
                        pos: p,
                        button,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
                if let Some(e) = d.kit.event.take() {
                    observed.push(e);
                }
            }
            observed
        };
        use PointerButton::{Primary, Secondary};
        for (p, key, value) in [
            (pos2(238., 55.), "on", 1),
            (pos2(252., 99.), "wins", 999999),
            (pos2(204., 165.), "target", 75),
        ] {
            assert_eq!(click(&mut d, &spec, p, Primary), vec![(key.into(), value)]);
        }
        // A counter already at its ceiling must not generate a second change.
        assert!(click(&mut d, &spec, pos2(252., 99.), Primary).is_empty());
        let button = pos2(140., 202.);
        assert!(click(&mut d, &spec, button, Primary).is_empty());
        spec.components[3] = Component::Button {
            label: "Start".into(),
            action: "event:start".into(),
        };
        assert!(click(&mut d, &spec, button, Secondary).is_empty());
        assert_eq!(
            click(&mut d, &spec, button, Primary),
            vec![("start".into(), 1)]
        );
        assert!(!d.widget_values[&spec.id].contains_key("start"));
        assert_eq!(read(&d, &spec, "on", 0), 1);
        assert_eq!(read(&d, &spec, "wins", 0), 999999);
        assert_eq!(signal(None, &d, &spec, "target"), Some(75));
        assert!(d.page.is_empty());
        spec.id = "different".into();
        assert_eq!(signal(None, &d, &spec, "target"), Some(25));
    }
}

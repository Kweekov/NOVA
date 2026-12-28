use super::*;
use std::collections::BTreeMap;

fn label(app: &str) -> String {
    match app {
        "telegram" => "Telegram".into(),
        "msedge" => "Edge".into(),
        "chrome" => "Chrome".into(),
        "firefox" => "Firefox".into(),
        "browser" => "Яндекс Браузер".into(),
        "steam" => "Steam".into(),
        _ => sound::short_name(app),
    }
}
fn names(items: Vec<String>) -> String {
    match items.as_slice() {
        [] => "Выбрать".into(),
        [k] => label(k),
        [k, rest @ ..] => format!("{} +{}", label(k), rest.len()),
    }
}
fn wave(ui: &Ui, r: Rect, k: Color32) {
    for (i, h) in [6., 14., 21., 11., 6.].into_iter().enumerate() {
        fill(
            ui,
            Rect::from_center_size(r.center() + vec2((i as f32 - 2.) * 4., 0.), vec2(2.4, h)),
            2,
            k,
        )
    }
}
fn switch(ui: &Ui, r: Rect, on: bool) -> bool {
    let a = hit(ui, r, "Вкл/выкл автоприглушение");
    let center = r.center();
    let body = Rect::from_center_size(center, vec2(36., 20.));
    fill(ui, body, 10, if on { BLUE } else { rgb(77, 82, 92) });
    ui.painter().circle_filled(
        center + vec2(if on { 8. } else { -8. }, 0.),
        if a.hovered() { 7.8 } else { 7. },
        if on { BG } else { INK },
    );
    a.on_hover_text(if on {
        "Отключить автоприглушение"
    } else {
        "Включить автоприглушение"
    })
    .clicked()
}
impl Nova {
    fn sync_pilot(&self) {
        if !self.preview {
            self.p.duck(&self.audio)
        }
    }
    fn flip_pilot(&mut self) {
        let d = &mut self.p.sound;
        if !d.enabled && (d.sources().is_empty() || d.targets().is_empty()) {
            self.go(Duck);
            self.note("Отметьте приложения в обеих колонках");
            return;
        }
        d.enabled = !d.enabled;
        self.sync_pilot()
    }
    pub fn pilot_bar(&mut self, ui: &mut Ui, r: Rect) {
        let h = r.height();
        let base = h.min(54.);
        let compact = h < 50.;
        let d = &self.p.sound;
        let on = d.enabled;
        let active = on && self.s.ducking;
        let k = if on { BLUE } else { DIM };
        let text = if !on {
            "Выкл".to_owned()
        } else if d.trigger.is_empty() || d.target.is_empty() {
            "Выбрать".into()
        } else if active {
            format!("Сейчас {}%", d.percent)
        } else {
            format!("До {}%", d.percent)
        };
        let desc = format!("{}  →  {}", names(d.sources()), names(d.targets()));
        fill(ui, r, 13, if on { rgb(29, 43, 56) } else { CARD });
        let a = hit(ui, at(r, 0., 0., 292., base), "pilot-open");
        if a.hovered() {
            fill(ui, r, 13, HOVER)
        }
        wave(ui, at(r, 6., 0., 34., base), k);
        txt(
            ui,
            at(
                r,
                44.,
                if compact { 0. } else { 6. },
                149.,
                if compact { base } else { 21. },
            ),
            "Автоприглушение",
            13.,
            true,
            INK,
        );
        if !compact {
            txt(ui, at(r, 44., 26., 236., 21.), &desc, 11.5, false, DIM)
        }
        txt(
            ui,
            at(
                r,
                194.,
                if compact { 0. } else { 6. },
                85.,
                if compact { base } else { 21. },
            ),
            &text,
            11.5,
            true,
            k,
        );
        glyph(ui, at(r, 265., 0., 25., base), GO, 10., DIM);
        let open = a
            .on_hover_text(format!("AudioPilot\n{desc}\nВыбрать приложения"))
            .clicked();
        let flip = switch(ui, at(r, 292., 0., 56., base), on);
        if h >= 70. {
            let v = slider(
                ui,
                at(r, 16., 48., 318., 23.),
                self.p.sound.percent as f32 / 100.,
                "pilot-fast",
                true,
                false,
            );
            if let Some(v) = v {
                self.p.sound.percent = (v * 100.).round() as u8;
                self.sync_pilot()
            }
        }
        if h >= 90. {
            txt(
                ui,
                at(r, 16., 69., 305., 21.),
                &format!(
                    "Вернуть громкость через {:.1} с",
                    self.p.sound.delay as f32 / 10.
                )
                .replace('.', ","),
                11.,
                false,
                DIM,
            )
        }
        if open {
            self.go(Duck)
        }
        if flip {
            self.flip_pilot()
        }
    }
    pub fn duck_settings(&mut self, ui: &mut Ui) {
        let r = row(ui, 46.);
        fill(
            ui,
            r,
            12,
            if self.p.sound.enabled {
                rgb(29, 43, 56)
            } else {
                CARD
            },
        );
        let active = self.p.sound.enabled;
        wave(ui, at(r, 7., 0., 35., 46.), if active { BLUE } else { DIM });
        txt(
            ui,
            at(r, 45., 0., 218., 46.),
            "Автоприглушение",
            14.,
            true,
            INK,
        );
        let clicked = tap(ui, at(r, 0., 0., 288., 46.), "pilot-toggle");
        if switch(ui, at(r, 292., 0., 56., 46.), active) || clicked {
            self.flip_pilot()
        }
        ui.add_space(5.);
        let mut changed = false;
        for i in 0..2 {
            let d = &mut self.p.sound;
            let a = row(ui, 31.);
            let (name, value, v) = if i == 0 {
                (
                    "Оставить звука",
                    &format!("{}%", d.percent),
                    d.percent as f32 / 100.,
                )
            } else {
                (
                    "Вернуть через",
                    &format!("{:.1} с", d.delay as f32 / 10.).replace('.', ","),
                    (d.delay as f32 - 10.) / 40.,
                )
            };
            txt(ui, at(a, 3., 0., 107., 31.), name, 12., false, DIM);
            center(ui, at(a, 294., 0., 55., 31.), value, 12., INK);
            if let Some(v) = slider(ui, at(a, 112., 0., 178., 31.), v, name, true, false) {
                if i == 0 {
                    d.percent = (v * 100.).round() as u8
                } else {
                    d.delay = 10 + (v * 40.).round() as u8
                }
                changed = true
            }
        }
        if changed {
            self.sync_pilot()
        }
        let d = &self.p.sound;
        let details = if d.trigger.is_empty() || d.target.is_empty() {
            "Выберите приложения в обеих колонках."
        } else if active && self.s.ducking {
            "Звук снижен до паузы во всех источниках."
        } else {
            "Любой сигнал приглушает все отмеченные справа."
        };
        hint(ui, details);
        ui.add_space(4.);
        let r = row(ui, 34.);
        field(
            ui,
            at(r, 0., 0., 272., 34.),
            &mut self.q,
            "Найти приложение",
            false,
        );
        if pill(ui, at(r, 278., 0., 72., 34.), "+ EXE", false)
            && let Some(path) = rfd::FileDialog::new()
                .set_title("Добавить приложение в AudioPilot")
                .add_filter("Программа", &["exe"])
                .pick_file()
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            let id = stem.to_lowercase();
            self.p
                .pilot_apps
                .insert(id.clone(), path.to_string_lossy().to_string());
            self.q = id;
        }
        let mut apps = BTreeMap::new();
        for id in [
            "discord",
            "telegram",
            "яндекс музыка",
            "spotify",
            "chrome",
            "msedge",
            "browser",
            "firefox",
        ] {
            apps.insert(id.to_string(), (label(id), String::new()));
        }
        for id in self
            .p
            .sound
            .sources()
            .into_iter()
            .chain(self.p.sound.targets())
            .chain(
                self.p
                    .sound
                    .profiles
                    .values()
                    .flat_map(|m| m.keys())
                    .filter_map(|s| s.rsplit_once('|').map(|(_, a)| a.to_string())),
            )
        {
            apps.insert(id.clone(), (label(&id), String::new()));
        }
        for (id, path) in &self.p.pilot_apps {
            apps.insert(id.clone(), (label(id), path.clone()));
        }
        for app in &self.s.apps {
            apps.insert(app.app.clone(), (app.name.clone(), app.path.clone()));
        }
        let d = &self.p.sound;
        let header = row(ui, 34.);
        for (x, w, text) in [
            (3., 153., "Приложение".to_string()),
            (170., 78., format!("Сигнал · {}", d.sources().len())),
            (249., 101., format!("Тише · {}", d.targets().len())),
        ] {
            let a = at(header, x, 0., w, 34.);
            if x == 3. {
                txt(ui, a, &text, 12., true, DIM)
            } else {
                center(ui, a, &text, 11.5, DIM)
            }
        }
        let mut items: Vec<_> = apps.into_iter().collect();
        // Keep the entire list stable while the user is ticking multiple rows.
        let order = ui.id().with("app-order");
        let mut pinned = ui
            .data(|d| d.get_temp::<Vec<String>>(order))
            .unwrap_or_default();
        let mut new: Vec<_> = items
            .iter()
            .filter(|(k, _)| !pinned.contains(k))
            .map(|(k, _)| k.clone())
            .collect();
        new.sort_by_key(|k| {
            (
                !d.source(k) && !d.target(k),
                !self.s.apps.iter().any(|a| &a.app == k),
            )
        });
        pinned.extend(new);
        items.sort_by_key(|(k, _)| pinned.iter().position(|v| v == k));
        ui.data_mut(|d| d.insert_temp(order, pinned));
        let q = self.q.trim().trim_end_matches(".exe").to_lowercase();
        ScrollArea::vertical()
            .id_salt(("pilot-list", &q))
            .max_height(207.)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(350.);
                let mut found = false;
                for (key, (name, path)) in items {
                    if !key.contains(&q) && !name.to_lowercase().contains(&q) {
                        continue;
                    }
                    found = true;
                    let r = row(ui, 39.).shrink2(vec2(0., 1.));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let d = &self.p.sound;
                    let (src, tgt) = (d.source(&key), d.target(&key));
                    fill(ui, r, 9, if src || tgt { rgb(32, 41, 51) } else { CARD });
                    self.app_icon(ui, at(r, 9., 8., 21., 21.), &path, &name);
                    txt(ui, at(r, 38., 0., 134., 37.), &name, 12.5, true, INK);
                    for (i, yes) in [src, tgt].into_iter().enumerate() {
                        let a = at(
                            r,
                            if i == 0 { 171. } else { 255. },
                            0.,
                            if i == 0 { 77. } else { 89. },
                            37.,
                        );
                        let resp = hit(ui, a, &format!("choose-{key}-{i}"));
                        if resp.hovered() {
                            fill(ui, a, 8, HOVER)
                        }
                        let boxx = Rect::from_center_size(a.center(), vec2(20., 20.));
                        if yes {
                            fill(ui, boxx, 6, BLUE);
                            glyph(ui, boxx, OK, 12., BG)
                        } else {
                            fill(ui, boxx, 6, rgb(87, 98, 109));
                            fill(ui, boxx.shrink(1.3), 5, CARD)
                        }
                        if resp
                            .on_hover_text(if i == 0 {
                                format!("{name} запускает приглушение")
                            } else {
                                format!("Снизить громкость · {name}")
                            })
                            .clicked()
                        {
                            self.p.sound.select(&key, i == 0);
                            self.sync_pilot()
                        }
                    }
                }
                if !found {
                    hint(ui, "Нет совпадений. Добавьте приложение через + EXE.")
                }
            });
    }
}

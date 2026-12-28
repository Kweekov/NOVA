use super::*;
use prefs::{Level, Mix};

const SPEAKER: &str = "\u{e767}";
const MUTE: &str = "\u{e74f}";
const HEADSET: &str = "\u{e7f6}";

const EDIT: &str = "\u{e70f}";

fn pct(v: f32) -> String {
    format!("{:.0}%", 100. * v.clamp(0., 1.))
}
fn speaker(muted: bool) -> &'static str {
    if muted { MUTE } else { SPEAKER }
}
pub fn short_name(app: &str) -> String {
    match app {
        "discord" => "Discord".into(),
        "spotify" => "Spotify".into(),
        "яндекс музыка" | "yandex music" => "Яндекс Музыка".into(),
        "system" => "Система".into(),
        _ => app.to_owned(),
    }
}
fn output_label(name: &str) -> &str {
    let Some((kind, model)) = name.split_once(" (") else {
        return name;
    };
    let model = model.trim_end_matches(')');
    if model.contains("Display Audio") || model.contains("High Definition Audio") {
        kind
    } else {
        model
    }
}
fn output_tag(name: &str) -> Option<&'static str> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .find_map(|s| {
            ["Game", "Chat", "HDMI", "Voice"]
                .into_iter()
                .find(|tag| s.eq_ignore_ascii_case(tag))
        })
}
fn channel_name(c: &audio::Channel) -> &str {
    match c.app.as_str() {
        "system" => "Система",
        "яндекс музыка" | "yandex music" => "Я. Музыка",
        _ => &c.name,
    }
}
fn volume_hint(on: bool) -> &'static str {
    if on {
        "Включить звук"
    } else {
        "Выключить звук"
    }
}
fn right_number(ui: &Ui, r: Rect, v: f32, muted: bool) {
    ui.painter().text(
        r.right_center(),
        Align2::RIGHT_CENTER,
        pct(v),
        FontId::proportional(11.5),
        if muted { DIM } else { INK },
    );
}
fn section(ui: &mut Ui, heading: &str, value: &str) {
    let r = row(ui, 32.);
    txt(ui, at(r, 2., 0., 242., 32.), heading, 13., true, DIM);
    ui.painter().text(
        r.right_center() - vec2(4., 0.),
        Align2::RIGHT_CENTER,
        value,
        FontId::proportional(11.5),
        DIM,
    );
}

impl Nova {
    fn channels(&self, quick: bool) -> Vec<audio::Channel> {
        let mut apps = self.s.apps.clone();
        if quick {
            apps.retain(|a| a.app != "system" || a.key.starts_with(&self.s.device_id));
        }
        // Do not reorder rows with every peak change while the user is moving the mouse.
        apps.sort_by_cached_key(|a| {
            let pin = self
                .p
                .mix_pins
                .iter()
                .position(|k| k == &a.key)
                .unwrap_or(usize::MAX);
            let priority = if self
                .items
                .iter()
                .any(|e| e.game && e.process.eq_ignore_ascii_case(&a.app))
            {
                0
            } else if self.p.sound.source(&a.app) {
                1
            } else if self.p.sound.target(&a.app) {
                2
            } else if a.app == "system" {
                4
            } else {
                3
            };
            (pin, priority, !a.key.starts_with(&self.s.device_id))
        });
        apps
    }
    fn volume_control(
        &mut self,
        ui: &Ui,
        bar: Rect,
        number: Rect,
        key: &str,
        v: f32,
        mute: bool,
        peak: f32,
    ) {
        let now = self
            .vol
            .as_ref()
            .filter(|(k, _, t)| k == key && t.elapsed().as_millis() < 180)
            .map_or(v, |(_, n, _)| *n);
        let change = slider(ui, bar, now, key, true, false);
        if !mute && peak > 0.008 {
            let mark = at(
                bar,
                0.,
                bar.height() * 0.5 + 5.,
                bar.width() * peak.min(1.),
                1.5,
            );
            fill(ui, mark, 1, BLUE.gamma_multiply(0.55));
        }
        if let Some(level) = change.filter(|v| (*v - now).abs() > 0.0001) {
            if self.live() {
                self.audio.set_volume(key, level);
                self.vol = Some((key.into(), level, Instant::now()));
            }
        }
        right_number(ui, number, change.unwrap_or(now), mute);
    }
    fn main_volume(&mut self, ui: &Ui, r: Rect, quick: bool) {
        let device = at(r, 6., 3., if quick { 247. } else { 338. }, 31.);
        if tap(ui, device, "device") {
            self.go(Devices)
        }
        glyph(ui, at(device, 1., 0., 29., 31.), HEADSET, 15., BLUE);
        txt(
            ui,
            at(device, 33., 0., device.width() - 55., 31.),
            if self.s.device.is_empty() {
                "Выбрать устройство"
            } else {
                &self.s.device
            },
            12.5,
            true,
            INK,
        );
        glyph(
            ui,
            at(device, device.width() - 22., 0., 20., 31.),
            "\u{e70d}",
            10.,
            DIM,
        );
        if quick {
            let a = at(r, 261., 6., 81., 26.);
            fill(ui, a, 8, DARK);
            txt(ui, at(a, 10., 0., 54., 26.), "Микшер", 12., true, BLUE);
            glyph(ui, at(a, 61., 0., 14., 26.), GO, 10., BLUE);
            if tap(ui, a, "full-mixer") {
                self.go(Sound)
            }
        }
        if !self.s.device_id.is_empty() {
            if icon(
                ui,
                at(r, 7., 34., 29., 27.),
                speaker(self.s.muted),
                volume_hint(self.s.muted),
                if self.s.muted { DIM } else { BLUE },
            ) && self.live()
            {
                self.audio.set_mute("", !self.s.muted);
            }
            self.volume_control(
                ui,
                at(r, 43., 34., 249., 27.),
                at(r, 297., 34., 40., 27.),
                "",
                self.s.master,
                self.s.muted,
                self.s.peak,
            );
        } else {
            txt(
                ui,
                at(r, 14., 33., 320., 26.),
                "Нет устройства по умолчанию",
                12.,
                false,
                DIM,
            );
        }
    }
    fn channel_row(&mut self, ui: &Ui, r: Rect, c: &audio::Channel, quick: bool) {
        let y = r.height() / 2.;
        let mute = at(r, 5., y - 14., 127., 28.);
        let resp = hit(ui, mute, &c.key);
        if resp.hovered() {
            fill(ui, mute, 8, HOVER)
        }
        let ic = at(r, 11., y - 10., 20., 20.);
        if c.muted || resp.hovered() {
            glyph(
                ui,
                ic,
                speaker(c.muted),
                15.,
                if c.muted { DIM } else { INK },
            )
        } else if c.app == "system" {
            glyph(ui, ic, SPEAKER, 15., DIM)
        } else {
            self.app_icon(ui, ic, &c.path, &c.name)
        }
        let label = if self.s.ducking && self.p.sound.target(&c.app) {
            BLUE
        } else if c.muted {
            DIM
        } else {
            INK
        };
        let primary = channel_name(c);
        let duplicate = self.s.apps.iter().any(|a| a.app == c.app && a.key != c.key);
        let tagged = quick && duplicate && c.app != "system";
        if tagged {
            let tag = output_tag(&c.device).filter(|tag| {
                !self.s.apps.iter().any(|a| {
                    a.app == c.app && a.key != c.key && output_tag(&a.device) == Some(*tag)
                })
            });
            let n = self
                .s
                .outputs
                .iter()
                .position(|o| c.key.starts_with(&o.id))
                .unwrap_or_default()
                + 1;
            let tag = tag.map(String::from).unwrap_or_else(|| format!("#{n}"));
            let badge = at(r, 94., y - 8., 37., 16.);
            fill(ui, badge, 5, DARK);
            center(ui, badge, &tag, 9.5, BLUE);
        }
        txt(
            ui,
            at(
                r,
                39.,
                if quick { 0. } else { y - 17. },
                if tagged { 53. } else { 92. },
                if quick { r.height() } else { 18. },
            ),
            primary,
            12.,
            true,
            label,
        );
        if !quick {
            let caption = if duplicate {
                output_label(&c.device)
            } else if self.s.ducking && self.p.sound.target(&c.app) {
                "Приглушено"
            } else if c.muted {
                "Без звука"
            } else {
                output_label(&c.device)
            };
            txt(ui, at(r, 39., y + 1., 92., 15.), caption, 10., false, DIM);
        }
        if resp
            .on_hover_text(format!(
                "{} · {}\n{}",
                c.name,
                c.device,
                volume_hint(c.muted)
            ))
            .clicked()
            && self.live()
        {
            self.audio.set_mute(&c.key, !c.muted);
        }
        self.volume_control(
            ui,
            at(r, 140., y - 13., 128., 26.),
            at(r, 273., y - 12., 39., 24.),
            &c.key,
            c.volume,
            c.muted,
            c.peak,
        );
        let on = self.p.mix_pins.contains(&c.key);
        if icon(
            ui,
            at(r, 316., y - 14., 28., 28.),
            if on { STARRED } else { STAR },
            if on {
                "Открепить"
            } else {
                "Закрепить в виджете"
            },
            if on { BLUE } else { DIM },
        ) {
            if on {
                self.p.mix_pins.retain(|k| k != &c.key)
            } else {
                self.p.mix_pins.insert(0, c.key.clone());
            }
        }
    }
    pub fn quick_mix(&mut self, ui: &mut Ui, r: Rect) {
        self.main_volume(ui, r, true);
        fill(ui, at(r, 12., 64., 326., 1.), 0, LINE);
        let channels = self.channels(true);
        let max = match r.height() as i32 {
            0..=120 => 1,
            121..=180 => 3,
            181..=220 => 4,
            _ => 5,
        };
        if channels.is_empty() {
            txt(
                ui,
                at(r, 13., 67., 316., 33.),
                "Запусти музыку или игру",
                12.,
                false,
                DIM,
            );
            return;
        }
        let h = ((r.height() - 71.) / max as f32).min(37.);
        for (i, c) in channels.iter().take(max).enumerate() {
            self.channel_row(ui, at(r, 0., 67. + h * i as f32, 350., h), c, true);
        }
    }
    pub fn audio_page(&mut self, ui: &mut Ui) {
        if !self.s.error.is_empty() {
            hint(ui, &self.s.error)
        }
        match self.page {
            Devices => {
                title(ui, "Устройство воспроизведения");
                for output in self.s.outputs.clone() {
                    let selected = output.id == self.s.device_id;
                    let r = row(ui, 49.).shrink2(vec2(0., 2.));
                    fill(ui, r, 10, if selected { DARK } else { CARD });
                    glyph(ui, at(r, 0., 0., 40., 45.), HEADSET, 17., BLUE);
                    txt(ui, at(r, 41., 0., 273., 45.), &output.name, 12.5, true, INK);
                    if selected {
                        glyph(ui, at(r, 314., 0., 31., 45.), OK, 14., BLUE)
                    }
                    if hit(ui, r, &output.id).on_hover_text(&output.name).clicked() {
                        if selected {
                            self.back()
                        } else if self.live() {
                            self.audio.switch(&output.id);
                            self.back();
                        }
                    }
                }
                if self.s.outputs.is_empty() {
                    hint(ui, "Нет подключённых устройств")
                }
                ui.add_space(6.);
                hint(ui, "Устройство для голосовой связи не изменится.");
            }
            Profiles => self.profile_list(ui),
            Profile => self.profile_editor(ui),
            Duck => self.duck_settings(ui),
            _ => {
                let r = row(ui, 68.);
                fill(ui, r, 13, CARD);
                self.main_volume(ui, r, false);
                ui.add_space(7.);
                let strip = row(ui, 54.);
                self.pilot_bar(ui, strip);
                let channels = self.channels(false);
                section(ui, "Приложения", &format!("Всего  {}", channels.len()));
                if channels.is_empty() {
                    hint(ui, "Появятся, когда приложение воспроизведёт звук.")
                }
                for c in channels {
                    let r = row(ui, 48.).shrink2(vec2(0., 1.5));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    fill(ui, r, 10, CARD);
                    self.channel_row(ui, r, &c, false);
                }
            }
        }
    }

    pub fn profiles(&self) -> Vec<String> {
        self.p
            .sound
            .profiles
            .keys()
            .filter(|k| !k.starts_with("game/"))
            .cloned()
            .collect()
    }
    pub fn apply_profile(&mut self, k: &str) {
        let Some(mix) = self.p.sound.profiles.get(k).cloned() else {
            return;
        };
        if !mix.contains_key("") && !self.s.apps.iter().any(|c| mix.contains_key(&c.key)) {
            self.note("Нет открытых приложений из профиля");
            return;
        }
        if self.live() {
            self.undo = Session::default();
            self.undo.change(&self.audio, &self.s, mix);
            self.note("Профиль применён");
        }
    }
    fn profile_list(&mut self, ui: &mut Ui) {
        let keys = self.profiles();
        title(ui, "Новый профиль");
        let r = row(ui, 36.);
        let resp = field(
            ui,
            at(r, 0., 0., 230., 36.),
            &mut self.name,
            "Название профиля",
            false,
        );
        if pill(ui, at(r, 236., 0., 114., 36.), "Создать", true)
            || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
        {
            let name = self.name.trim();
            if name == "off" || name.starts_with("game/") {
                self.note("Это имя зарезервировано для игр")
            } else if name.is_empty() || name.chars().count() > 48 {
                self.note("Введи короткое название")
            } else if keys.iter().any(|k| k.to_lowercase() == name.to_lowercase()) {
                self.note("Это имя уже занято")
            } else {
                self.profile = name.into();
                self.name.clear();
                self.go(Profile)
            }
        }
        ui.add_space(6.);
        hint(ui, "Выбери приложения и задай для них громкость.");
        if !self.undo.before.is_empty()
            && option(ui, "\u{e7a7}", "Вернуть уровни", "Отменить")
            && self.live()
        {
            self.undo.restore(&self.audio);
            self.note("Громкость восстановлена");
        }
        if keys.is_empty() {
            ui.add_space(8.);
            title(ui, "Быстрый старт");
            for (name, ic) in [
                ("Игры", PAD),
                ("Музыка", "\u{e8d6}"),
                ("Работа", "\u{e821}"),
                ("Вечер", "\u{e708}"),
            ] {
                if option(ui, ic, name, "Настроить") {
                    self.profile = name.into();
                    self.go(Profile)
                }
            }
        } else {
            title(ui, "Мои профили");
            for key in keys {
                let r = row(ui, 58.).shrink2(vec2(0., 2.));
                fill(ui, r, 10, CARD);
                let mix = &self.p.sound.profiles[&key];
                let n = self
                    .s
                    .apps
                    .iter()
                    .filter(|c| mix.contains_key(&c.key))
                    .count();
                txt(ui, at(r, 13., 6., 154., 22.), &key, 13., true, INK);
                txt(
                    ui,
                    at(r, 13., 29., 154., 18.),
                    &format!("Доступно  {n} из {}", mix.len()),
                    11.,
                    false,
                    DIM,
                );
                if tap(ui, at(r, 0., 0., 165., 54.), &key)
                    || icon(ui, at(r, 173., 10., 34., 34.), EDIT, "Редактировать", DIM)
                {
                    self.profile = key.clone();
                    self.go(Profile);
                }
                if pill(ui, at(r, 220., 11., 119., 32.), "Применить", true) {
                    self.apply_profile(&key)
                }
            }
        }
        ui.add_space(8.);
        if option(ui, PAD, "Профили игр", "Игры") {
            self.go(Games)
        }
    }
    fn profile_editor(&mut self, ui: &mut Ui) {
        let key = self.profile.clone();
        let personal = key.starts_with("game/");
        let id = ui.id().with(("draft", &key));
        let remove = id.with("delete");
        let existing = self.p.sound.profiles.get(&key);
        let mut draft = ui
            .data(|d| d.get_temp::<Mix>(id))
            .or_else(|| existing.cloned())
            .unwrap_or_else(|| prefs::capture(&self.s));
        let saved = existing.is_some();
        let r = row(ui, 43.);
        let heading = if personal { &self.game_edit.name } else { &key };
        txt(ui, at(r, 3., 0., 223., 43.), heading, 15., true, INK);
        if pill(ui, at(r, 233., 4., 117., 34.), "Сохранить", true) {
            if draft.is_empty() {
                self.note("Выбери хотя бы одно приложение")
            } else {
                self.p.sound.profiles.insert(key, draft);
                ui.data_mut(|d| {
                    d.remove::<Mix>(id);
                    d.remove::<Instant>(remove);
                });
                self.back();
                self.note("Профиль сохранён");
                return;
            }
        }
        hint(ui, "Изменения здесь не влияют на текущий звук.");
        let r = row(ui, 36.);
        if pill(ui, at(r, 0., 2., 222., 31.), "Взять текущие уровни", false) {
            draft.extend(prefs::capture(&self.s));
        }
        if pill(ui, at(r, 228., 2., 122., 31.), "Сбросить", false) {
            draft = self
                .p
                .sound
                .profiles
                .get(&key)
                .cloned()
                .unwrap_or_else(|| prefs::capture(&self.s));
        }
        section(ui, "Приложения", &format!("Выбрано  {}", draft.len()));
        let mut channels = self.channels(false);
        for k in draft.keys() {
            if !channels.iter().any(|c| &c.key == k) {
                let app = k.rsplit('|').next().unwrap_or(k);
                channels.push(audio::Channel {
                    key: k.clone(),
                    name: short_name(app),
                    device: "Сейчас закрыто".into(),
                    ..Default::default()
                });
            }
        }
        if channels.is_empty() {
            hint(ui, "Запусти приложение или игру, чтобы добавить их.")
        }
        for c in channels {
            let r = row(ui, 48.).shrink2(vec2(0., 2.));
            fill(ui, r, 10, CARD);
            let chosen = draft.contains_key(&c.key);
            let check = at(r, 8., 13., 18., 18.);
            fill(ui, check, 5, if chosen { BLUE } else { LINE });
            if chosen {
                glyph(ui, check, OK, 11., BG)
            }
            txt(
                ui,
                at(r, 34., 4., 100., 19.),
                channel_name(&c),
                12.,
                true,
                if chosen { INK } else { DIM },
            );
            txt(
                ui,
                at(r, 34., 22., 100., 16.),
                output_label(&c.device),
                10.,
                false,
                DIM,
            );
            if hit(ui, at(r, 0., 0., 136., 44.), &c.key)
                .on_hover_text(format!("{} · {}", c.name, c.device))
                .clicked()
            {
                if chosen {
                    draft.remove(&c.key);
                } else {
                    draft.insert(
                        c.key.clone(),
                        Level {
                            volume: c.volume,
                            muted: c.muted,
                        },
                    );
                }
            }
            if let Some(v) = draft.get_mut(&c.key) {
                if icon(
                    ui,
                    at(r, 137., 7., 30., 30.),
                    speaker(v.muted),
                    volume_hint(v.muted),
                    if v.muted { DIM } else { BLUE },
                ) {
                    v.muted = !v.muted
                }
                if let Some(next) = slider(
                    ui,
                    at(r, 174., 8., 115., 28.),
                    v.volume,
                    &c.key,
                    true,
                    false,
                ) {
                    v.volume = next
                }
                right_number(ui, at(r, 296., 7., 42., 30.), v.volume, v.muted);
            }
        }
        ui.data_mut(|d| d.insert_temp(id, draft));
        if saved {
            let confirm = ui
                .data(|d| d.get_temp::<Instant>(remove))
                .is_some_and(|t| t.elapsed().as_secs() < 4);
            ui.add_space(8.);
            if option(
                ui,
                "\u{e74d}",
                if confirm {
                    "Точно удалить?"
                } else {
                    "Удалить профиль"
                },
                "",
            ) {
                if confirm {
                    self.p.sound.profiles.remove(&key);
                    for rule in self.p.game_rules.values_mut().filter(|r| r.profile == key) {
                        // An empty rule activates a personal profile. Deleting a
                        // shared preset must not unexpectedly activate another.
                        rule.profile = "off".into()
                    }
                    if key == "Игры" {
                        self.p.game_mix = false;
                    }
                    ui.data_mut(|d| {
                        d.remove::<Mix>(id);
                        d.remove::<Instant>(remove);
                    });
                    self.back();
                    self.note("Профиль удалён");
                } else {
                    ui.data_mut(|d| d.insert_temp(remove, Instant::now()));
                }
            }
        }
    }
}

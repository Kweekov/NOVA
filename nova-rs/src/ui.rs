use super::*;
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}
pub const BG: Color32 = rgb(16, 18, 22);
pub const CARD: Color32 = rgb(29, 32, 38);
pub const INK: Color32 = rgb(245, 244, 240);
pub const DIM: Color32 = rgb(171, 181, 193);
pub const BLUE: Color32 = rgb(136, 204, 255);
pub const DARK: Color32 = rgb(34, 54, 71);
pub const LINE: Color32 = rgb(53, 57, 64);
pub const HOVER: Color32 = Color32::from_rgba_premultiplied(17, 17, 17, 17);
pub const X: &str = "\u{e8bb}";
pub const ADD: &str = "\u{e710}";
pub const OK: &str = "\u{e73e}";
pub const GO: &str = "\u{e76c}";
pub const PAD: &str = "\u{e7fc}";
pub const PIN: &str = "\u{e718}";
pub const MORE: &str = "\u{e712}";
pub const MIX: &str = "\u{e9e9}";
pub const GEAR: &str = "\u{e713}";
pub const PLAY: &str = "\u{e768}";
pub const SEARCH: &str = "\u{e721}";
pub const STAR: &str = "\u{e734}";
pub const STARRED: &str = "\u{e735}";
pub fn setup(c: &Context) {
    let mut f = FontDefinitions::default();
    let body = FontFamily::Proportional;
    f.font_data.insert(
        "reg".into(),
        FontData::from_static(include_bytes!("../assets/Inter_400Regular.ttf")).into(),
    );
    f.font_data.insert(
        "bold".into(),
        FontData::from_static(include_bytes!("../assets/Inter_600SemiBold.ttf")).into(),
    );
    let icons = std::fs::read(r"C:\Windows\Fonts\SegoeIcons.ttf")
        .or_else(|_| std::fs::read(r"C:\Windows\Fonts\segmdl2.ttf"))
        .unwrap_or_default();
    let mut big = f.families[&body].clone();
    big.insert(0, "bold".into());
    f.families
        .insert(FontFamily::Name("boss".into()), big.clone());
    if !icons.is_empty() {
        f.font_data
            .insert("ico".into(), FontData::from_owned(icons).into());
        big.insert(0, "ico".into());
    }
    f.families.insert(FontFamily::Name("icons".into()), big);
    f.families.get_mut(&body).unwrap().insert(0, "reg".into());
    c.set_fonts(f);
    c.style_mut(|s| {
        s.spacing.item_spacing = vec2(0., 0.);
        s.visuals = Visuals::dark();
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = DARK;
        s.visuals.text_cursor.stroke.color = BLUE;
        s.spacing.scroll = style::ScrollStyle::thin();
        s.animation_time = 0.14;
    });
}
pub fn load(c: &Context, k: &str, data: &[u8]) -> Option<(TextureHandle, TextureHandle, Color32)> {
    let original = ::image::load_from_memory(data).ok()?;
    let tint = native::dominant(&original);
    let img = original.thumbnail(720, 720).into_rgba8();
    drop(original);
    let main = c.load_texture(
        k,
        ColorImage::from_rgba_unmultiplied([img.width() as _, img.height() as _], &img),
        TextureOptions::LINEAR,
    );
    // A small light map from the album, softened further by texture filtering.
    let mut colors = Vec::with_capacity(24 * 10 * 4);
    for j in 0..10 {
        for i in 0..24 {
            let u = i as f32 / 23.;
            let v = j as f32 / 9.;
            let mut channels = [0.; 3];
            let mut sum = 0.;
            for y in -3i32..=3 {
                for x in -3i32..=3 {
                    let px =
                        ((u + x as f32 * 0.04).clamp(0., 1.) * (img.width() - 1) as f32) as u32;
                    let py = ((0.23 + v * 0.54 + y as f32 * 0.043).clamp(0., 1.)
                        * (img.height() - 1) as f32) as u32;
                    let p = img.get_pixel(px, py);
                    let weight = (4 - x.abs()) as f32 * (4 - y.abs()) as f32;
                    for k in 0..3 {
                        channels[k] += p[k] as f32 * weight;
                    }
                    sum += weight;
                }
            }
            let avg = channels.iter().sum::<f32>() / (3. * sum);
            for k in 0..3 {
                let n = channels[k] / sum;
                let sat = (n - avg) * 1.3 + avg;
                let level = (0.68 - 0.34 * v).max(0.15);
                colors.push((6. + sat * level).clamp(8., 185.) as u8)
            }
            colors.push(255);
        }
    }
    let backdrop = c.load_texture(
        "art-light",
        ColorImage::from_rgba_unmultiplied([24, 10], &colors),
        TextureOptions::LINEAR,
    );
    Some((main, backdrop, tint))
}
pub fn at(r: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(r.min + vec2(x, y), vec2(w, h))
}
pub fn row(ui: &mut Ui, h: f32) -> Rect {
    let w = ui.available_width();
    ui.allocate_exact_size(vec2(w, h), Sense::hover()).0
}
pub fn fill(ui: &Ui, r: Rect, rad: u8, color: Color32) {
    ui.painter().rect_filled(r, rad, color);
}
pub fn tex(ui: &Ui, r: Rect, t: &TextureHandle, rad: u8) {
    Image::new((t.id(), r.size()))
        .corner_radius(rad)
        .paint_at(ui, r)
}
pub fn txt(ui: &Ui, r: Rect, s: &str, size: f32, bold: bool, k: Color32) {
    let font = FontId::new(
        size,
        if bold {
            FontFamily::Name("boss".into())
        } else {
            FontFamily::Proportional
        },
    );
    let mut job = text::LayoutJob::simple_singleline(s.replace(['\r', '\n'], " "), font, k);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let g = ui.painter().layout_job(job);
    let y = r.center().y - g.size().y / 2.;
    ui.painter().galley(pos2(r.min.x, y), g, k);
}
pub fn center(ui: &Ui, r: Rect, s: &str, size: f32, k: Color32) {
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        s,
        FontId::new(size, FontFamily::Name("boss".into())),
        k,
    );
}
pub fn glyph(ui: &Ui, r: Rect, ic: &str, size: f32, k: Color32) {
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        ic,
        FontId::new(size, FontFamily::Name("icons".into())),
        k,
    );
}
pub fn hit(ui: &Ui, r: Rect, tag: &str) -> Response {
    ui.interact(
        r,
        ui.id().with((tag, r.min.x as i32, r.min.y as i32)),
        Sense::click(),
    )
    .on_hover_cursor(CursorIcon::PointingHand)
}
pub fn tap(ui: &Ui, r: Rect, tag: &str) -> bool {
    let res = hit(ui, r, tag);
    if res.hovered() {
        fill(ui, r, 8, HOVER)
    }
    res.clicked()
}
pub fn icon(ui: &Ui, r: Rect, ic: &str, tip: &str, k: Color32) -> bool {
    let res = hit(ui, r, tip);
    let h = res.hovered();
    if h {
        fill(ui, r, 8, HOVER)
    }
    glyph(ui, r, ic, 15., if h { INK } else { k });
    res.on_hover_text(tip).clicked()
}
pub fn pill(ui: &Ui, r: Rect, label: &str, active: bool) -> bool {
    fill(ui, r, 9, if active { BLUE } else { LINE });
    let a = tap(ui, r, label);
    center(ui, r, label, 12., if active { BG } else { INK });
    a
}
pub fn title(ui: &mut Ui, s: &str) {
    let r = row(ui, 32.);
    txt(ui, r, s, 13., true, DIM)
}
pub fn hint(ui: &mut Ui, s: &str) {
    let r = row(ui, 24.);
    txt(ui, r, s, 11.5, false, DIM)
}
pub fn option(ui: &mut Ui, ic: &str, label: &str, value: &str) -> bool {
    let r = row(ui, 41.).shrink2(vec2(0., 1.5));
    fill(ui, r, 9, CARD);
    let a = tap(ui, r, label);
    glyph(ui, at(r, 0., 0., 38., 38.), ic, 16., BLUE);
    txt(
        ui,
        at(r, 39., 0., if value.is_empty() { 270. } else { 170. }, 38.),
        label,
        13.,
        true,
        INK,
    );
    txt(ui, at(r, 214., 0., 104., 38.), value, 12., false, DIM);
    glyph(ui, at(r, 320., 0., 27., 38.), GO, 11., DIM);
    a
}
pub fn toggle(ui: &mut Ui, label: &str, b: &mut bool) -> bool {
    let r = row(ui, 39.).shrink2(vec2(0., 1.));
    let a = tap(ui, r, label);
    if a {
        *b = !*b
    }
    txt(ui, at(r, 5., 0., 298., 37.), label, 13., false, INK);
    let sw = at(r, 310., 9., 34., 19.);
    fill(ui, sw, 10, if *b { BLUE } else { LINE });
    ui.painter().circle_filled(
        sw.min + vec2(if *b { 24.5 } else { 9.5 }, 9.5),
        6.5,
        if *b { BG } else { INK },
    );
    a
}
pub fn field(ui: &mut Ui, r: Rect, s: &mut String, ph: &str, focus: bool) -> Response {
    fill(ui, r, 9, CARD);
    let res = ui.put(
        r.shrink2(vec2(10., 6.)),
        TextEdit::singleline(s)
            .frame(false)
            .font(FontId::proportional(14.))
            .hint_text(ph)
            .desired_width(r.width() - 20.),
    );
    if focus {
        res.request_focus()
    }
    res
}
pub fn slider(ui: &Ui, r: Rect, f: f32, t: &str, ok: bool, seek: bool) -> Option<f32> {
    let res = ui.interact(
        r,
        ui.id().with(("slider", t)),
        if ok {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        },
    );
    let on = res.hovered() || res.dragged();
    let v = if ok && (res.clicked() || res.is_pointer_button_down_on() || res.drag_stopped()) {
        res.interact_pointer_pos()
            .map(|pos| ((pos.x - r.min.x) / r.width()).clamp(0., 1.))
    } else {
        None
    };
    let n = v.unwrap_or(f).clamp(0., 1.);
    let y = r.center().y;
    let x = r.left() + n * r.width();
    let h = if seek && !on { 3. } else { 5. };
    let bar = Rect::from_min_size(pos2(r.min.x, y - h / 2.), vec2(r.width(), h));
    fill(ui, bar, 3, Color32::from_white_alpha(42));
    fill(
        ui,
        bar.with_max_x(x),
        3,
        if ok {
            if seek { INK } else { BLUE }
        } else {
            DIM
        },
    );
    if ok && (!seek || on) {
        ui.painter().circle_filled(
            pos2(x, y),
            if on { 5.5 } else { 4. },
            if on || seek { INK } else { BLUE },
        );
    }
    if ok {
        res.on_hover_cursor(CursorIcon::PointingHand);
    }
    v
}
impl Nova {
    pub fn app_icon(&mut self, ui: &Ui, r: Rect, path: &str, name: &str) {
        if !path.is_empty() && !self.icons.contains_key(path) {
            let _ = self.itx.send(path.into());
            self.icons.insert(path.into(), None);
        }
        if let Some(Some(t)) = self.icons.get(path) {
            tex(ui, r, t, 4)
        } else {
            fill(ui, r, 6, DARK);
            center(
                ui,
                r,
                &name.chars().take(1).collect::<String>().to_uppercase(),
                12.,
                BLUE,
            )
        }
    }
    pub fn panel(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let rad = [0, 16, 24][self.p.corner_style.min(2) as usize];
        fill(
            ui,
            r,
            rad,
            if self.p.glass {
                Color32::from_rgba_unmultiplied(16, 18, 22, 242)
            } else {
                BG
            },
        );
        self.header(ui, r);
        let home = self.page == Home;
        let body = if home {
            at(r, 0., 46., W, r.height() - 99.)
        } else {
            at(r, 13., 46., 350., r.height() - 99.)
        };
        let frozen = self.desk.menu.is_some();
        ui.scope_builder(UiBuilder::new().max_rect(body).id_salt(self.page), |ui| {
            if frozen {
                ui.disable()
            }
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .scroll_bar_visibility(if home {
                    scroll_area::ScrollBarVisibility::AlwaysHidden
                } else {
                    scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                })
                .show(ui, |ui| {
                    ui.set_width(body.width());
                    match self.page {
                        Metrics => self.graphs(ui),
                        Home => self.home(ui),
                        Sound | Devices | Profiles | Profile | Duck => self.audio_page(ui),
                        Player => self.player(ui),
                        Games | Game | Search => self.library(ui),
                        Settings => self.settings(ui),
                    }
                });
        });
        let y = r.height() - 49.;
        fill(ui, at(r, 14., y, 348., 1.), 0, rgb(39, 42, 47));
        for (i, (page, ic, name)) in [
            (Home, "\u{e80f}", "Обзор"),
            (Sound, "\u{e767}", "Звук"),
            (Games, PAD, "Игры"),
            (Profiles, "\u{e9e9}", "Профили"),
        ]
        .into_iter()
        .enumerate()
        {
            let rr = at(r, 11. + 88. * i as f32, y + 7., 87., 34.);
            let on = self.page == page
                || matches!(
                    (self.page, page),
                    (Devices | Duck, Sound) | (Game, Games) | (Profile, Profiles)
                );
            let transition = if self.p.motion {
                ui.ctx()
                    .animate_bool_with_time(ui.id().with(("nav", i)), on, 0.12)
            } else {
                if on { 1. } else { 0. }
            };
            if transition > 0. {
                fill(
                    ui,
                    at(rr, 18., -7., 51., 2.),
                    1,
                    BLUE.gamma_multiply(transition),
                )
            }
            if tap(ui, rr, name) {
                self.go(page)
            }
            let k = if on { BLUE } else { DIM };
            let dx = if i == 3 {
                4.
            } else if i == 0 {
                10.
            } else {
                13.
            };
            glyph(ui, at(rr, dx, 0., 18., 34.), ic, 14., k);
            txt(
                ui,
                at(rr, dx + 22., 0., rr.width() - dx - 22., 34.),
                name,
                12.,
                true,
                k,
            );
        }
        self.widget_menu(ui, r);
        if let Some((s, t)) = &self.toast {
            if t.elapsed().as_millis() < 2400 {
                let a = at(r, 18., y - 39., 340., 34.);
                fill(ui, a, 10, INK);
                center(ui, a, s, 12., BG)
            } else {
                self.toast = None
            }
        }
    }
    pub fn render_block(&mut self, ui: &mut Ui, r: Rect, id: &str) {
        let h = r.height();
        fill(ui, r, 13, CARD);
        match id {
            "pilot" => self.pilot_bar(ui, r),
            "music" => self.music(ui, r),
            "mixer" => self.quick_mix(ui, r),
            "launch" => self.launch_bar(ui, r),
            "stats" => self.stats(ui, r),
            "memo" => {
                ui.put(
                    r.shrink(10.),
                    TextEdit::multiline(&mut self.p.memo)
                        .frame(false)
                        .hint_text("Заметка")
                        .desired_width(328.),
                );
            }
            "timer" => {
                let v = self
                    .timer
                    .map(|t| t.saturating_duration_since(Instant::now()).as_secs_f64())
                    .unwrap_or(self.p.minutes as f64 * 60.);
                center(ui, at(r, 8., 0., 93., h), &media::time(v), 18., INK);
                for (i, n) in [5, 15, 25].into_iter().enumerate() {
                    if pill(
                        ui,
                        at(r, 104. + 42. * i as f32, h / 2. - 14., 38., 28.),
                        &format!("{n}′"),
                        false,
                    ) {
                        self.p.minutes = n;
                        self.timer = None
                    }
                }
                if pill(
                    ui,
                    at(r, 238., h / 2. - 14., 100., 28.),
                    if self.timer.is_some() {
                        "Стоп"
                    } else {
                        "Старт"
                    },
                    true,
                ) {
                    self.timer = if self.timer.is_some() {
                        None
                    } else {
                        Some(Instant::now() + Duration::from_secs(self.p.minutes as u64 * 60))
                    }
                }
            }
            _ => {
                let keys = self.profiles();
                if keys.is_empty() {
                    if pill(ui, r, "Создать профиль звука", false) {
                        self.go(Profiles)
                    }
                } else {
                    for (i, k) in keys.iter().take(3).enumerate() {
                        let a = at(r, 8. + i as f32 * 112., h / 2. - 16., 108., 32.);
                        fill(ui, a, 8, LINE);
                        txt(ui, a.shrink(6.), k, 12., true, INK);
                        if tap(ui, a, k) {
                            self.apply_profile(k)
                        }
                    }
                }
            }
        }
    }
    fn stats(&mut self, ui: &Ui, r: Rect) {
        if hit(ui, r, "stats")
            .on_hover_text("История за минуту")
            .clicked()
        {
            self.go(Metrics)
        }
        for (i, name) in ["CPU", "GPU", "RAM"].into_iter().enumerate() {
            let a = at(r, 12. + i as f32 * 114., 0., 99., r.height());
            if i > 0 {
                fill(ui, at(a, -10., 7., 1., a.height() - 14.), 0, LINE)
            }
            let n = self.series.last().map(|s| s[i]).unwrap_or(-1);
            let value = if n >= 0 {
                format!("{n}%")
            } else {
                "—".into()
            };
            let tall = a.height() > 43.;
            if tall {
                txt(ui, at(a, 0., 0., 42., 24.), name, 11.5, true, DIM);
                ui.painter().text(
                    a.min + vec2(95., 12.),
                    Align2::RIGHT_CENTER,
                    &value,
                    FontId::new(14., FontFamily::Name("boss".into())),
                    INK,
                );
                let view = at(a, 0., 26., 95., a.height() - 33.);
                let data = &self.series[self.series.len().saturating_sub(32)..];
                let point = |j: usize| {
                    pos2(
                        view.right() - (data.len() - 1 - j) as f32 * view.width() / 31.,
                        view.bottom() - view.height() * data[j][i].max(0) as f32 / 100.,
                    )
                };
                for h in [0., 0.5, 1.] {
                    ui.painter().hline(
                        view.x_range(),
                        view.bottom() - h * view.height(),
                        Stroke::new(1.0f32, Color32::from_white_alpha(13)),
                    );
                }
                for (j, pair) in data.windows(2).enumerate() {
                    if pair[0][i] >= 0 && pair[1][i] >= 0 {
                        ui.painter()
                            .line_segment([point(j), point(j + 1)], Stroke::new(1.7f32, BLUE));
                    }
                }
                if n >= 0 {
                    ui.painter().circle_filled(point(data.len() - 1), 2., BLUE);
                }
            } else {
                txt(ui, a, name, 11., true, DIM);
                txt(ui, at(a, 32., 0., 38., a.height()), &value, 12., true, INK);
                for j in 0..6 {
                    let bh = 5. + j as f32 * 1.6;
                    fill(
                        ui,
                        at(a, 71. + j as f32 * 4.4, a.height() * 0.5 + 6. - bh, 2.7, bh),
                        1,
                        if n > j * 100 / 6 {
                            BLUE
                        } else {
                            rgb(65, 72, 81)
                        },
                    );
                }
            }
        }
    }
    fn music(&mut self, ui: &mut Ui, r: Rect) {
        let m = self.m.clone();
        let h = r.height();
        let mini = h < 90.;
        let a = if mini { 54. } else { (h - 34.).min(137.) };
        let art = at(r, 12., if mini { 11. } else { 10. }, a, a);
        if let Some(t) = &self.backdrop {
            tex(ui, r, t, 14)
        } else {
            fill(ui, r, 14, rgb(30, 40, 52))
        }
        fill(ui, art.expand(1.), 11, Color32::from_white_alpha(25));
        if let Some(t) = &self.cover {
            tex(ui, art, t, 10)
        } else {
            fill(ui, art, 10, DARK);
            glyph(ui, art, "\u{e8d6}", 26., BLUE)
        }
        if hit(ui, art, "art")
            .on_hover_text("Плеер и источники")
            .clicked()
        {
            self.go(Player)
        }
        let x = art.width() + 26.;
        let w = 350. - x - 11.;
        let gap = if h >= 150. {
            24. + (h - 150.) * 0.33
        } else {
            0.
        };
        let top = if mini { 10. } else { 9. };
        if gap > 0. {
            txt(ui, at(r, x, 8., w, 18.), &m.source, 11., true, BLUE);
        }
        let name = if m.title.is_empty() {
            "Нет воспроизведения"
        } else {
            &m.title
        };
        let artist = if m.artist.is_empty() {
            if m.source.is_empty() {
                "Откройте плеер"
            } else {
                &m.source
            }
        } else {
            &m.artist
        };
        let area = at(r, x, top + gap, if mini { w - 97. } else { w - 30. }, 44.);
        txt(
            ui,
            area.with_max_y(area.top() + 23.),
            name,
            if mini { 15. } else { 18. },
            true,
            INK,
        );
        txt(
            ui,
            area.with_min_y(area.top() + 22.),
            artist,
            12.5,
            false,
            DIM,
        );
        if hit(ui, area, "source")
            .on_hover_text(format!("{name}\n{artist}"))
            .clicked()
        {
            self.go(Player)
        }
        if self.page != Player
            && !mini
            && icon(
                ui,
                at(r, 310., 8., 30., 27.),
                MORE,
                "Выбрать источник и таймер",
                INK,
            )
        {
            self.go(Player)
        }
        let yy = if mini { 33. } else { h - 44. };
        let xx = if mini { 296. } else { x + w * 0.49 };
        let space = if mini { 34. } else { w * 0.207 };
        for (i, (ic, tip, ok, cmd, active)) in [
            (
                "\u{e8b1}",
                "Перемешать",
                m.can_shuffle,
                Cmd::Shuffle,
                m.shuffled,
            ),
            ("\u{e892}", "Предыдущий", m.can_prev, Cmd::Prev, false),
            (
                if m.playing { "\u{e769}" } else { PLAY },
                "Пауза / запуск",
                m.can_toggle,
                Cmd::Toggle,
                false,
            ),
            ("\u{e893}", "Следующий", m.can_next, Cmd::Next, false),
            (
                "\u{e8ee}",
                "Повтор",
                m.can_repeat,
                Cmd::Repeat,
                m.repeat > 0,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if mini && (i == 0 || i == 4) {
                continue;
            }
            let b = at(r, xx + (i as f32 - 2.) * space - 15., yy - 16., 30., 32.);
            if i == 2 {
                let a = hit(ui, b, tip);
                ui.painter().circle_filled(
                    b.center(),
                    if mini { 14. } else { 17. },
                    if !ok {
                        DIM
                    } else if a.hovered() {
                        BLUE
                    } else {
                        INK
                    },
                );
                glyph(ui, b, ic, 15., BG);
                if ok && a.clicked() {
                    self.send(cmd)
                }
            } else if ok {
                if icon(
                    ui,
                    b,
                    ic,
                    tip,
                    if active {
                        BLUE
                    } else if i == 0 || i == 4 {
                        DIM
                    } else {
                        INK
                    },
                ) {
                    self.send(cmd)
                }
            } else {
                glyph(ui, b, ic, 14., DIM.gamma_multiply(0.45))
            }
            if i == 4 && m.repeat == 2 {
                center(ui, b.translate(vec2(9., -8.)), "1", 9., BLUE);
            }
        }
        let y = h - 23.;
        let bar = if mini {
            at(r, x, h - 21., w - 38., 17.)
        } else {
            at(r, 47., y, 256., 21.)
        };
        let frac = if m.duration > 0. {
            m.position / m.duration
        } else {
            0.
        };
        let v = slider(
            ui,
            bar,
            frac as f32,
            "seek",
            m.can_seek && m.duration > 0.,
            true,
        );
        if let Some(value) = v {
            self.seek = Some(value as f64 * m.duration)
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            if let Some(sec) = self.seek.take() {
                self.send(Cmd::Seek(sec))
            }
        }
        if mini {
            center(
                ui,
                at(r, 303., h - 22., 40., 18.),
                &media::time(self.seek.unwrap_or(m.position)),
                10.,
                INK,
            )
        } else {
            center(
                ui,
                at(r, 4., y, 42., 21.),
                &media::time(self.seek.unwrap_or(m.position)),
                10.,
                INK,
            );
            center(
                ui,
                at(r, 304., y, 42., 21.),
                &media::time(m.duration),
                10.,
                INK,
            );
        }
    }
    fn player(&mut self, ui: &mut Ui) {
        let r = row(ui, 164.);
        self.music(ui, r);
        title(ui, "Источник воспроизведения");
        let m = self.m.clone();
        if option(
            ui,
            "\u{e8d6}",
            "Автоматически",
            if m.selected.is_none() {
                "Выбрано"
            } else {
                ""
            },
        ) {
            self.send(Cmd::Select(None))
        }
        for (i, k) in m.sources.iter().enumerate() {
            if option(ui, if m.selected == Some(i) { OK } else { PLAY }, k, "") {
                self.send(Cmd::Select(Some(i)))
            }
        }
        title(ui, "Поставить на паузу через");
        let r = row(ui, 36.);
        for (i, n) in [15, 30, 45, 60].into_iter().enumerate() {
            if pill(
                ui,
                at(r, i as f32 * 89., 0., 83., 32.),
                &format!("{n} мин"),
                false,
            ) {
                self.send(Cmd::Sleep(n))
            }
        }
        if m.sleep_seconds > 0
            && option(
                ui,
                X,
                "Отменить таймер",
                &media::time(m.sleep_seconds as f64),
            )
        {
            self.send(Cmd::Sleep(0))
        }
        if !m.error.is_empty() {
            hint(ui, &m.error)
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        let mut boot = self.boot;
        if toggle(ui, "Запускать в трее вместе с Windows", &mut boot) && self.live()
        {
            match startup::set(boot) {
                Ok(()) => self.boot = boot,
                Err(e) => self.note(e),
            }
        }
        if option(
            ui,
            "\u{e765}",
            "Открыть панель",
            ["Ctrl Alt Space", "Ctrl Alt N", "Ctrl Shift Space"][self.p.hotkey as usize],
        ) {
            self.p.hotkey = (self.p.hotkey + 1) % 3;
            if !self.preview {
                self.cmd = tray::start(ui.ctx().clone(), self.p.hotkey)
            }
        }
        toggle(ui, "Островок плеера   ·   Ctrl Alt I", &mut self.p.island);
        if self.p.island {
            toggle(
                ui,
                "Скрывать в играх и на полном экране",
                &mut self.p.hide_in_games,
            );
            toggle(ui, "Громкость колёсиком", &mut self.p.island_wheel);
            if option(
                ui,
                "\u{e7f4}",
                "Монитор островка",
                if self.p.island_position.is_some() {
                    "Закреплён"
                } else {
                    "За панелью"
                },
            ) {
                self.p.island_position = None;
                self.note("Перетащите островок для закрепления")
            }
        }
        if option(ui, "\u{e8a9}", "Виджеты", "") {
            self.go(Home);
            self.desk.menu = Some(crate::board::Menu::All)
        }
        toggle(ui, "Профиль «Игры» для ручной сессии", &mut self.p.game_mix);
        toggle(ui, "Мини-режим", &mut self.p.small);
        toggle(ui, "Полупрозрачный фон", &mut self.p.glass);
        toggle(ui, "Плавные переходы", &mut self.p.motion);
        if option(
            ui,
            "\u{e91b}",
            "Углы панели",
            ["Прямые", "Мягкие", "Круглые"][self.p.corner_style.min(2) as usize],
        ) {
            self.p.corner_style = (self.p.corner_style + 1) % 3
        }
        hint(
            ui,
            "Ctrl Alt K   ·   поиск       Ctrl Alt G   ·   игровая сессия",
        );
        if option(ui, "\u{e7e8}", "Завершить NOVA", "7.1  ·  Rust") {
            self.quit = true
        }
    }
}

impl Nova {
    fn graphs(&self, ui: &mut Ui) {
        hint(ui, "Последняя минута  ·  обновление каждую секунду");
        for (i, name) in ["Процессор", "Видеокарта", "Оперативная память"]
            .into_iter()
            .enumerate()
        {
            let r = row(ui, 109.).shrink2(vec2(0., 3.));
            fill(ui, r, 12, CARD);
            txt(ui, at(r, 13., 0., 222., 37.), name, 13., true, INK);
            let data: Vec<_> = self.series.iter().map(|s| s[i]).collect();
            let avg = |n: i32| if n < 0 { "—".into() } else { format!("{n}%") };
            let peak = data.iter().max().copied().unwrap_or(-1);
            let current = data.last().copied().unwrap_or(-1);
            txt(
                ui,
                at(r, 228., 0., 76., 37.),
                &format!("Пик {}", avg(peak)),
                11.,
                false,
                DIM,
            );
            center(ui, at(r, 293., 0., 47., 37.), &avg(current), 14., BLUE);
            let boxx = at(r, 13., 40., 324., 51.);
            for h in [0., 0.5, 1.] {
                ui.painter().hline(
                    boxx.x_range(),
                    boxx.bottom() - boxx.height() * h,
                    Stroke::new(1.0f32, LINE),
                );
            }
            let point = |j: usize| {
                pos2(
                    boxx.right() - (data.len() - 1 - j) as f32 * boxx.width() / 59.,
                    boxx.bottom() - boxx.height() * data[j] as f32 * 0.01,
                )
            };
            for (j, s) in data.windows(2).enumerate() {
                if s[0] >= 0 && s[1] >= 0 {
                    ui.painter()
                        .line_segment([point(j), point(j + 1)], Stroke::new(1.8f32, BLUE));
                }
            }
            if current >= 0 {
                ui.painter().circle_filled(point(data.len() - 1), 3., BLUE);
            }
        }
        if option(ui, "\u{e9d9}", "Диспетчер задач", "") && !self.preview {
            let _ = std::process::Command::new("taskmgr.exe").spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(c: &Context, events: Vec<Event>, enabled: bool) -> Option<f32> {
        let mut changed = None;
        let _ = c.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(376., 510.))),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    changed = slider(
                        ui,
                        Rect::from_min_size(pos2(40., 95.), vec2(240., 20.)),
                        0.5,
                        "track",
                        enabled,
                        true,
                    );
                });
            },
        );
        changed
    }
    fn button(p: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn click_and_release_seek_identically_to_drag() {
        let c = Context::default();
        let p = pos2(100., 105.);
        let end = pos2(220., 105.);
        frame(&c, vec![], true);
        frame(&c, vec![Event::PointerMoved(p)], true);
        frame(&c, vec![button(p, true)], true);
        assert_eq!(frame(&c, vec![button(p, false)], true), Some(0.25));
        frame(&c, vec![button(p, true)], true);
        assert_eq!(frame(&c, vec![Event::PointerMoved(end)], true), Some(0.75));
        assert_eq!(frame(&c, vec![button(end, false)], true), Some(0.75));
    }
    #[test]
    fn read_only_seek_is_not_interactive() {
        let c = Context::default();
        let p = pos2(100., 105.);
        frame(&c, vec![], false);
        assert_eq!(
            frame(
                &c,
                vec![Event::PointerMoved(p), button(p, true), button(p, false)],
                false
            ),
            None
        )
    }
}

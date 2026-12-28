use super::*;
use std::collections::BTreeMap;

#[derive(Clone)]
pub enum Menu {
    All,
    One(String, f32),
}
#[derive(Clone)]
enum Action {
    Move {
        key: String,
        grab: f32,
        y: f32,
    },
    Size {
        key: String,
        origin: f32,
        height: f32,
        level: i32,
    },
}
#[derive(Clone)]
struct Layout {
    order: Vec<String>,
    normal: BTreeMap<String, i32>,
    mini: BTreeMap<String, i32>,
}
#[derive(Default)]
pub struct Desk {
    pub menu: Option<Menu>,
    action: Option<Action>,
    undo: Vec<Layout>,
}
impl Desk {
    pub fn active(&self) -> bool {
        self.menu.is_some() || self.action.is_some()
    }
    pub fn reset(&mut self) {
        self.menu = None;
        self.action = None
    }
    fn remember(&mut self, p: &Prefs) {
        if self.undo.len() >= 24 {
            self.undo.remove(0);
        }
        self.undo.push(Layout {
            order: p.board.clone(),
            normal: p.heights.clone(),
            mini: p.mini_heights.clone(),
        });
    }
}
fn name(key: &str) -> &'static str {
    prefs::BLOCKS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|p| p.1)
        .unwrap_or("")
}
fn sizes(p: &mut Prefs) -> &mut BTreeMap<String, i32> {
    if p.small {
        &mut p.mini_heights
    } else {
        &mut p.heights
    }
}
fn dots(ui: &Ui, at: Pos2, k: Color32) {
    for x in [-2., 2.] {
        for y in [-5., 0., 5.] {
            ui.painter().circle_filled(at + vec2(x, y), 1.25, k);
        }
    }
}
fn place(layout: &mut Vec<String>, key: &str, to: usize) {
    if let Some(i) = layout.iter().position(|k| k == key) {
        let item = layout.remove(i);
        layout.insert(to.min(layout.len()), item);
    }
}
impl Nova {
    fn revert(&mut self) {
        self.desk.reset();
        if let Some(prev) = self.desk.undo.pop() {
            self.p.board = prev.order;
            self.p.heights = prev.normal;
            self.p.mini_heights = prev.mini;
        }
    }
    fn widget_visibility(&mut self, key: &str) {
        self.desk.remember(&self.p);
        if self.p.board.iter().any(|k| k == key) {
            self.p.board.retain(|k| k != key)
        } else {
            self.p.board.push(key.to_string())
        }
    }
    fn widget_size(&mut self, key: &str, level: i32) {
        if level != self.p.level(key) {
            self.desk.remember(&self.p);
            sizes(&mut self.p).insert(key.to_string(), level);
        }
    }
    fn card_h(&self, key: &str) -> f32 {
        if let Some(Action::Size { key: k, level, .. }) = &self.desk.action
            && key == k
        {
            return Prefs::height_at(k, *level);
        }
        self.p.block_height(key)
    }
    pub fn home_height(&self) -> f32 {
        (100.
            + self
                .p
                .board
                .iter()
                .map(|k| self.card_h(k) + 8.)
                .sum::<f32>())
        .clamp(274., 690.)
    }
    pub fn header(&mut self, ui: &mut Ui, r: Rect) {
        let back = !matches!(self.page, Home | Sound | Games | Profiles);
        if back {
            if icon(ui, at(r, 7., 7., 32., 32.), "\u{e72b}", "Назад", INK) {
                self.back()
            }
        } else {
            tex(ui, at(r, 14., 11., 23., 23.), &self.logo, 0)
        }
        let label = match self.page {
            Metrics => "Нагрузка ПК",
            Game => "Игра",
            Settings => "Настройки",
            Search => "Поиск",
            Devices => "Аудиовыход",
            Duck => "AudioPilot",
            Player => "Плеер",
            Profile => "Профиль",
            Sound => "Звук",
            Games => "Игры",
            Profiles => "Профили",
            Home => "NOVA",
        };
        txt(ui, at(r, 44., 0., 128., 46.), label, 16., true, INK);
        let undo = self.page == Home && !self.desk.undo.is_empty();
        if undo
            && icon(
                ui,
                at(r, 96., 7., 28., 31.),
                "\u{e7a7}",
                "Отменить правку · Ctrl Z",
                BLUE,
            )
        {
            self.revert()
        }
        if self.page == Home && !undo {
            if self.preview {
                txt(ui, at(r, 96., 0., 38., 46.), "демо", 10., true, BLUE)
            } else if self.game.is_some() {
                glyph(ui, at(r, 98., 0., 29., 46.), PAD, 15., BLUE)
            }
        }
        if ui
            .interact(
                at(
                    r,
                    8.,
                    0.,
                    if back {
                        0.
                    } else if undo {
                        86.
                    } else {
                        120.
                    },
                    45.,
                ),
                ui.id().with("window"),
                Sense::drag(),
            )
            .drag_started()
            || back
                && ui
                    .interact(
                        at(r, 44., 0., 150., 45.),
                        ui.id().with("window-alt"),
                        Sense::drag(),
                    )
                    .drag_started()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        if !back {
            let b = at(r, 131., 9., 87., 28.);
            fill(
                ui,
                b,
                8,
                if self.desk.menu.is_some() {
                    DARK
                } else {
                    rgb(34, 40, 47)
                },
            );
            glyph(ui, at(b, 4., 0., 22., 28.), ADD, 11., BLUE);
            txt(ui, at(b, 25., 0., 62., 28.), "Виджеты", 11.5, true, BLUE);
            if tap(ui, b, "widgets") {
                let close = self.desk.menu.is_some();
                self.go(Home);
                self.desk.menu = if close { None } else { Some(Menu::All) };
            }
        }
        for (i, (ic, tip)) in [
            (SEARCH, "Поиск · Ctrl K"),
            (
                if self.p.small { "\u{e740}" } else { "\u{e73f}" },
                "Мини-режим",
            ),
            (PIN, "Поверх окон"),
            (GEAR, "Настройки"),
            (X, "Закрыть панель"),
        ]
        .iter()
        .enumerate()
        {
            let active = match i {
                0 => self.page == Search,
                1 => self.p.small,
                2 => self.p.top,
                3 => self.page == Settings,
                _ => false,
            };
            if icon(
                ui,
                at(r, 221. + 30. * i as f32, 8., 29., 30.),
                ic,
                tip,
                if active { BLUE } else { DIM },
            ) {
                match i {
                    0 => self.go(Search),
                    1 => {
                        self.desk.reset();
                        self.p.small = !self.p.small;
                        self.go(Home)
                    }
                    2 => {
                        self.p.top = !self.p.top;
                        ui.ctx()
                            .send_viewport_cmd(ViewportCommand::WindowLevel(if self.p.top {
                                WindowLevel::AlwaysOnTop
                            } else {
                                WindowLevel::Normal
                            }))
                    }
                    3 => {
                        if self.page == Settings {
                            self.back()
                        } else {
                            self.go(Settings)
                        }
                    }
                    _ => self.display(ui.ctx(), false),
                }
            }
        }
    }
    pub fn home(&mut self, ui: &mut Ui) {
        if ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Z))
            && !ui.ctx().wants_keyboard_input()
        {
            self.revert()
        }
        if self.p.board.is_empty() {
            let r = row(ui, 150.);
            center(
                ui,
                at(r, 0., 0., W, 70.),
                "Что показать на обзоре?",
                15.,
                INK,
            );
            if pill(ui, at(r, 83., 72., 210., 36.), "Добавить виджеты", true) {
                self.desk.menu = Some(Menu::All)
            }
            return;
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let origin = ui.cursor().min;
        let mut order = self.p.board.clone();
        let mut floating = None;
        if let Some(action) = &mut self.desk.action {
            let cursor = pointer.unwrap_or(origin);
            match action {
                Action::Move { key, grab, y } => {
                    if pointer.is_some() {
                        *y = cursor.y
                    }
                    let top = *y - *grab;
                    let height = self.p.block_height(key);
                    order.retain(|k| k != key);
                    let mut slot = 0;
                    let mut yy = origin.y;
                    for k in &order {
                        let h = self.p.block_height(k);
                        if top > yy + (h - height) * 0.5 + (height * 0.5) {
                            slot += 1;
                        }
                        yy += h + 8.;
                    }
                    order.insert(slot, key.clone());
                    floating = Some((key.clone(), top));
                    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                    let clip = ui.clip_rect();
                    if cursor.y < clip.top() + 16. {
                        ui.scroll_with_delta(vec2(0., 8.));
                        ui.ctx().request_repaint()
                    }
                    if cursor.y > clip.bottom() - 16. {
                        ui.scroll_with_delta(vec2(0., -8.));
                        ui.ctx().request_repaint()
                    }
                }
                Action::Size {
                    key,
                    origin,
                    height,
                    level,
                } => {
                    let target = *height + cursor.y - *origin;
                    if pointer.is_some() {
                        *level = (0..4)
                            .min_by_key(|i| {
                                (Prefs::height_at(key, *i) - target).abs().round() as i32
                            })
                            .unwrap_or(1)
                    }
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                }
            }
        }
        let mut blocks = Vec::new();
        for id in &order {
            let h = self.card_h(id);
            let frame = row(ui, h);
            ui.add_space(8.);
            let r = at(frame, 17., 0., 350., h);
            if let Some((moving, top)) = &floating
                && moving == id
            {
                fill(ui, r, 13, DARK);
                let y = top.clamp(
                    ui.clip_rect().top() - h + 18.,
                    ui.clip_rect().bottom() - 18.,
                );
                blocks.push((id, r.translate(vec2(0., y - r.top())), true));
            } else {
                blocks.push((id, r, false))
            }
        }
        blocks.sort_by_key(|b| b.2);
        for (id, r, moving) in blocks {
            if !ui.is_rect_visible(r) {
                continue;
            }
            let handle = at(r, -17., 0., 23., r.height());
            let corner = at(r, 337., r.height() - 14., 21., 20.);
            let grip = ui
                .interact(
                    handle,
                    ui.id().with(("handle", id)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::Grab);
            let background = ui.interact(r, ui.id().with(("bg", id)), Sense::drag());
            let hover =
                pointer.is_some_and(|p| r.contains(p) || handle.contains(p) || corner.contains(p));
            let sizing = matches!(&self.desk.action,Some(Action::Size{key,..})if key==id);
            if moving || sizing {
                fill(ui, r.expand(1.5), 14, BLUE)
            }
            let mut inner = ui.new_child(UiBuilder::new().id_salt(("card", id)).max_rect(r));
            inner.set_clip_rect(r.intersect(ui.clip_rect()));
            self.render_block(&mut inner, r, id);
            let resize = ui
                .interact(corner, ui.id().with(("resize", id)), Sense::drag())
                .on_hover_cursor(CursorIcon::ResizeVertical);
            if self.desk.menu.is_none() {
                let color = if moving || sizing || grip.hovered() {
                    BLUE
                } else if hover {
                    DIM
                } else {
                    rgb(88, 97, 111)
                };
                dots(ui, pos2(handle.left() + 9., handle.center().y), color);
                if hover || sizing {
                    for i in [3., 7., 11.] {
                        ui.painter().line_segment(
                            [r.max - vec2(i + 2., 2.), r.max - vec2(2., i + 2.)],
                            Stroke::new(
                                1.5f32,
                                if resize.hovered() || sizing {
                                    BLUE
                                } else {
                                    DIM
                                },
                            ),
                        );
                    }
                }
                if !self.desk.active() {
                    if let Some(pos) = ui.input(|i| i.pointer.press_origin()) {
                        if resize.drag_started() {
                            self.desk.action = Some(Action::Size {
                                key: id.clone(),
                                origin: pos.y,
                                height: r.height(),
                                level: self.p.level(id),
                            })
                        } else if grip.drag_started() || background.drag_started() {
                            self.desk.action = Some(Action::Move {
                                key: id.clone(),
                                grab: pos.y - r.top(),
                                y: pointer.unwrap_or(pos).y,
                            })
                        }
                    }
                    if grip.clicked() || hover && ui.input(|i| i.pointer.secondary_clicked()) {
                        self.desk.menu = Some(Menu::One(id.clone(), r.center().y));
                    }
                }
                if self.desk.action.is_none() {
                    grip.on_hover_text("Тянуть для перемещения · нажать для настройки");
                    resize.on_hover_text("Потянуть вверх или вниз");
                }
            }
        }
        if self.desk.action.is_some() {
            ui.ctx().request_repaint()
        }
        if !ui.input(|i| i.pointer.primary_down())
            && let Some(finished) = self.desk.action.take()
        {
            if ui.input(|i| i.pointer.primary_released()) {
                match finished {
                    Action::Move { .. } if order != self.p.board => {
                        self.desk.remember(&self.p);
                        self.p.board = order
                    }
                    Action::Size { key, level, .. } => self.widget_size(&key, level),
                    _ => {}
                }
            }
        }
    }

    pub fn widget_menu(&mut self, ui: &mut Ui, area: Rect) {
        let Some(menu) = self.desk.menu.clone() else {
            return;
        };
        if self.page != Home {
            self.desk.reset();
            return;
        }
        let all = matches!(menu, Menu::All);
        let b = match &menu {
            Menu::All => at(area, 12., 46., 352., 214.),
            Menu::One(_, y) => at(
                area,
                13.,
                (y - 64.).clamp(46., area.height() - 148.),
                290.,
                135.,
            ),
        };
        let click_away = ui.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| p.y > 45. && !b.contains(p))
        });
        if click_away {
            self.desk.reset();
            return;
        }
        let shade = at(area, 0., 46., area.width(), area.height() - 46.);
        fill(
            ui,
            shade,
            16,
            Color32::from_black_alpha(if all { 110 } else { 65 }),
        );
        fill(ui, b.expand(1.), 15, rgb(68, 77, 89));
        fill(ui, b, 14, rgb(32, 36, 43));
        let title = match &menu {
            Menu::All => "Виджеты",
            Menu::One(k, _) => name(k),
        };
        txt(ui, at(b, 14., 2., 170., 35.), title, 14., true, INK);
        if icon(ui, at(b, b.width() - 36., 3., 31., 31.), X, "Закрыть", DIM) {
            self.desk.menu = None;
            return;
        }
        match menu {
            Menu::All => {
                if icon(
                    ui,
                    at(b, 278., 3., 31., 31.),
                    "\u{e72c}",
                    "Вернуть исходный набор и размеры",
                    DIM,
                ) {
                    self.desk.remember(&self.p);
                    self.p.board = Prefs::default().board;
                    self.p.heights.clear();
                    self.p.mini_heights.clear();
                }
                for (i, (key, label)) in prefs::BLOCKS.iter().enumerate() {
                    let a = at(
                        b,
                        8. + (i % 2) as f32 * 170.,
                        39. + (i / 2) as f32 * 35.,
                        166.,
                        31.,
                    );
                    let on = self.p.board.iter().any(|k| k == key);
                    fill(ui, a, 8, if on { DARK } else { LINE });
                    glyph(
                        ui,
                        at(a, 2., 0., 28., 31.),
                        if on { OK } else { ADD },
                        12.,
                        if on { BLUE } else { DIM },
                    );
                    txt(
                        ui,
                        at(a, 29., 0., 135., 31.),
                        label,
                        11.7,
                        true,
                        if on { INK } else { DIM },
                    );
                    if tap(ui, a, key) {
                        self.widget_visibility(key)
                    }
                }
                dots(ui, b.min + vec2(18., 194.), BLUE);
                txt(
                    ui,
                    at(b, 31., 179., 317., 30.),
                    "Тяни за точки слева, за угол меняй высоту",
                    11.5,
                    false,
                    DIM,
                )
            }
            Menu::One(key, _) => {
                let level = self.p.level(&key);
                for (i, label) in ["Мини", "Малый", "Средний", "Макс."]
                    .into_iter()
                    .enumerate()
                {
                    if pill(
                        ui,
                        at(b, 10. + 68. * i as f32, 41., 65., 33.),
                        label,
                        i as i32 == level,
                    ) {
                        self.widget_size(&key, i as i32);
                        self.desk.menu = None
                    }
                }
                let idx = self
                    .p
                    .board
                    .iter()
                    .position(|v| v == &key)
                    .unwrap_or_default();
                for (i, (label, to)) in [("Вверх", idx.saturating_sub(1)), ("Вниз", idx + 1)]
                    .into_iter()
                    .enumerate()
                {
                    if to == idx || to >= self.p.board.len() {
                        continue;
                    }
                    if pill(ui, at(b, 10. + 76. * i as f32, 90., 71., 32.), label, false) {
                        self.desk.remember(&self.p);
                        place(&mut self.p.board, &key, to);
                        self.desk.menu = None
                    }
                }
                if pill(ui, at(b, 179., 90., 101., 32.), "Скрыть", false) {
                    self.widget_visibility(&key);
                    self.desk.menu = None
                }
            }
        }
    }
}

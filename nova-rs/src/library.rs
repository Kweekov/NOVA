use super::*;
use std::collections::HashSet;

// One worker, at most one snapshot in flight. This keeps ToolHelp and Steam
// registry reads off the paint path, even during a resize or music seek.
type Request = (games::Tracker, Vec<games::WatchTarget>);
struct Poller {
    tx: mpsc::Sender<Request>,
    rx: Receiver<games::Tracker>,
    busy: bool,
    ignore: bool,
}
impl Poller {
    fn new() -> Self {
        let (tx, requests) = mpsc::channel::<Request>();
        let (results, rx) = mpsc::channel();
        thread::spawn(move || {
            while let Ok((mut tracker, items)) = requests.recv() {
                tracker.poll(&items);
                if results.send(tracker).is_err() {
                    break;
                }
            }
        });
        Self {
            tx,
            rx,
            busy: false,
            ignore: false,
        }
    }
}
#[derive(Default)]
pub struct Watch {
    manual: Option<Instant>,
    worker: Option<Poller>,
    cursor: usize,
}

fn matches_id(e: &Entry, value: &str) -> bool {
    e.id.eq_ignore_ascii_case(value) || e.path.eq_ignore_ascii_case(value)
}
pub(crate) fn contains(items: &[String], e: &Entry) -> bool {
    items.iter().any(|id| matches_id(e, id))
}
fn watch_list(items: &[Entry], p: &Prefs) -> Vec<games::WatchTarget> {
    let mut keys = HashSet::new();
    let mut watched = Vec::new();
    for e in items {
        if !e.game && !contains(&p.games, e) {
            continue;
        }
        let (mut process, mut steam_id) = (e.process.as_str(), e.steam_id.as_str());
        if let Some(rule) = p.game_rules.get(&e.key) {
            if !rule.enabled {
                continue;
            }
            if !rule.process_name.trim().is_empty() {
                process = rule.process_name.trim();
                steam_id = "";
            }
        }
        if (!process.is_empty() || !steam_id.is_empty()) && keys.insert(e.key.as_str()) {
            // The poller never opens paths, resolves links or draws icons.
            watched.push(games::WatchTarget {
                key: e.key.clone(),
                process: games::process_key(process),
                steam_id: steam_id.to_owned(),
                check_process: !process.is_empty(),
            })
        }
    }
    watched
}

pub(crate) fn profile_key(p: &Prefs, key: &str) -> Option<String> {
    if key.is_empty() {
        return p.game_mix.then(|| "Игры".into());
    }
    match p
        .game_rules
        .get(key)
        .map(|rule| rule.profile.as_str())
        .unwrap_or("")
    {
        "off" => None,
        "" => Some(format!("game/{key}")),
        name => Some(name.into()),
    }
}
fn session_time(t: Instant) -> String {
    let seconds = t.elapsed().as_secs();
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

impl Nova {
    fn switch_game(&mut self, active: Option<String>) {
        let next = active.or_else(|| self.game_watch.manual.map(|_| String::new()));
        let same = self.game.as_ref().map(|(key, _)| key) == next.as_ref();
        if !same {
            self.undo = Session::default();
            self.game = next.map(|key| {
                let now = self
                    .game_watch
                    .manual
                    .or_else(|| self.game.as_ref().map(|v| v.1))
                    .unwrap_or_else(Instant::now);
                (key, now)
            });
        }
        if let Some((key, _)) = &self.game {
            let mix = profile_key(&self.p, key)
                .and_then(|k| self.p.sound.profiles.get(&k))
                .cloned()
                .unwrap_or_default();
            if !same || self.session.levels != mix {
                self.session.change(&self.audio, &self.s, mix);
            }
        } else if !same {
            self.session.restore(&self.audio);
        }
    }

    pub fn track(&mut self) {
        if self.preview {
            return;
        }
        if !self.p.auto_games {
            self.game_watch.worker = None;
            self.tracker.reset();
            self.switch_game(None);
            return;
        }
        let watched = watch_list(&self.items, &self.p);
        if watched.is_empty() {
            self.game_watch.worker = None;
            self.tracker.reset();
            self.switch_game(None);
            return;
        }
        let w = self.game_watch.worker.get_or_insert_with(Poller::new);
        if w.busy {
            match w.rx.try_recv() {
                Ok(tracker) => self.tracker = tracker,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => {
                    self.game_watch.worker = None;
                    return;
                }
            }
            if std::mem::take(&mut w.ignore) {
                self.tracker.ignore_running()
            }
        }
        let key = self
            .tracker
            .active()
            .filter(|key| watched.iter().any(|e| &e.key == key));
        w.busy =
            w.tx.send((std::mem::take(&mut self.tracker), watched))
                .is_ok();
        self.switch_game(key);
    }
    pub fn toggle_game(&mut self) {
        if !self.live() {
            return;
        }
        if self.game.is_some() {
            self.game_watch.manual = None;
            self.tracker.ignore_running();
            if let Some(w) = &mut self.game_watch.worker {
                w.ignore = true;
            }
            self.switch_game(None);
            self.note("Игровая сессия завершена");
        } else {
            self.game_watch.manual = Some(Instant::now());
            self.switch_game(None);
            if self.p.game_mix && !self.p.sound.profiles.contains_key("Игры") {
                self.note("Нет профиля «Игры» · звук не изменён")
            }
        }
    }

    pub(crate) fn pin_app(&mut self, e: &Entry) {
        if contains(&self.p.pins, e) {
            self.p.pins.retain(|v| !matches_id(e, v));
            self.note("Убрано из быстрого запуска");
        } else {
            self.p.pins.insert(0, e.id.clone());
            self.note(
                if self.desktop || self.p.board.iter().any(|b| b == "launch") {
                    "Закреплено в быстром запуске"
                } else {
                    "Добавь виджет «Запуск и сессия»"
                },
            );
        }
    }
    pub(crate) fn launch_app(&mut self, e: &Entry) {
        if !self.live() {
            return;
        }
        // Let Windows give the target focus. NOVA keeps its viewport, page
        // and search state, including when it lives on another monitor.
        if games::launch(e).is_err() {
            self.note("Не удалось запустить. Проверь ярлык");
        }
    }
    fn open_game(&mut self, e: &Entry) {
        self.game_edit = e.clone();
        self.go(Game)
    }
    pub(crate) fn pick_app(&mut self, game: bool) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(if game {
                "Выбери игру"
            } else {
                "Выбери программу"
            })
            .add_filter("Программа или ярлык", &["exe", "lnk", "url"])
            .pick_file()
        else {
            return;
        };
        let Some(e) = path.to_str().and_then(games::entry) else {
            self.note("Нужен EXE, ярлык или игра Steam");
            return;
        };
        if !contains(&self.p.shortcuts, &e) {
            self.p.shortcuts.push(e.path.clone())
        }
        if game {
            if !contains(&self.p.games, &e) {
                self.p.games.push(e.id.clone())
            }
            self.open_game(&e);
        } else if !contains(&self.p.pins, &e) {
            self.pin_app(&e)
        }
        self.rx = scan(&self.p);
    }

    pub fn launch_bar(&mut self, ui: &mut Ui, r: Rect) {
        let h = r.height();
        let mid = h / 2.;
        let mut entries: Vec<Entry> = self
            .p
            .pins
            .iter()
            .filter_map(|pin| self.items.iter().find(|e| matches_id(e, pin)).cloned())
            .take(5) // four visible shortcuts and an overflow indicator
            .collect();
        if entries.is_empty() {
            let mut keys = HashSet::new();
            entries.extend(
                self.items
                    .iter()
                    .filter(|e| e.game && keys.insert(&e.key))
                    .take(4)
                    .cloned(),
            );
        }
        let tile = 39.;
        let row_h = (h - 8.).min(44.);
        let area = at(r, 7., mid - row_h / 2., tile * 4., row_h);
        if entries.is_empty() {
            if tap(ui, area, "quick-find") {
                self.go(Search)
            }
            glyph(ui, at(area, 0., 0., 30., row_h), SEARCH, 15., BLUE);
            txt(
                ui,
                at(area, 32., 0., 113., row_h),
                "Приложения",
                12.,
                true,
                INK,
            );
        }
        for (i, e) in entries.iter().take(4).enumerate() {
            let b = at(area, tile * i as f32, 0., tile, row_h);
            let target = if entries.len() == 1 { area } else { b };
            let hover = hit(ui, target, &e.id);
            if hover.hovered() {
                fill(ui, target, 9, HOVER)
            }
            if entries.len() == 1 {
                let title = at(area, tile + 3., 0., area.width() - tile - 24., row_h);
                txt(ui, title, &e.name, 12.5, true, INK);
                glyph(
                    ui,
                    at(area, area.width() - 21., 0., 21., row_h),
                    PLAY,
                    12.,
                    BLUE,
                );
            }
            let size = if h < 54. {
                22.
            } else if h < 64. {
                26.
            } else {
                30.
            };
            self.app_icon(
                ui,
                Rect::from_center_size(b.center(), vec2(size, size)),
                &e.path,
                &e.name,
            );
            if hover
                .on_hover_text(format!("Запустить {}", e.name))
                .clicked()
            {
                self.launch_app(e)
            }
        }
        if icon(
            ui,
            at(r, 166., mid - 16., 32., 32.),
            if entries.len() > 4 { MORE } else { ADD },
            "Все приложения и закрепление · Ctrl K",
            DIM,
        ) {
            self.go(Search)
        }
        let active = self.game.is_some();
        let height = (h - 12.).min(38.);
        let b = at(r, 207., mid - height / 2., 135., height);
        fill(ui, b, 9, if active { BLUE } else { DARK });
        let response = hit(ui, b, "toggle-session");
        if response.hovered() {
            fill(ui, b, 9, HOVER)
        }
        let label = self
            .game
            .as_ref()
            .map(|(_, t)| session_time(*t))
            .unwrap_or_else(|| "Старт сессии".into());
        glyph(
            ui,
            at(b, 5., 0., 31., height),
            if active { "\u{e71a}" } else { PAD },
            16.,
            if active { BG } else { BLUE },
        );
        txt(
            ui,
            at(b, 38., 0., 92., height),
            &label,
            12.,
            true,
            if active { BG } else { BLUE },
        );
        if response
            .on_hover_text(if self.game.is_some() {
                "Завершить сессию"
            } else {
                "Начать игровую сессию вручную"
            })
            .clicked()
        {
            self.toggle_game()
        }
    }

    fn session_row(&mut self, ui: &mut Ui) {
        let r = row(ui, 63.);
        fill(ui, r, 13, DARK);
        let name = self
            .game
            .as_ref()
            .and_then(|(key, _)| self.items.iter().find(|e| &e.key == key))
            .map(|e| e.name.as_str())
            .unwrap_or("Игровая сессия");
        txt(ui, at(r, 13., 7., 208., 20.), name, 13., true, INK);
        let clock = self
            .game
            .as_ref()
            .map(|(_, t)| session_time(*t))
            .unwrap_or_else(|| "00:00:00".into());
        txt(ui, at(r, 13., 26., 200., 30.), &clock, 20., true, BLUE);
        if pill(
            ui,
            at(r, 224., 15., 114., 33.),
            if self.game.is_some() {
                "Завершить"
            } else {
                "Начать"
            },
            self.game.is_none(),
        ) {
            self.toggle_game()
        }
        if toggle(ui, "Авторежим при запуске игры", &mut self.p.auto_games) {
            self.track()
        }
    }
    pub fn library(&mut self, ui: &mut Ui) {
        if self.page == Game {
            self.game_rule(ui);
            return;
        }
        let games = self.page == Games;
        if games {
            self.session_row(ui);
            ui.add_space(4.);
        }
        let r = row(ui, 36.);
        let focus = std::mem::take(&mut self.focus);
        let input = field(
            ui,
            at(r, 0., 0., 308., 35.),
            &mut self.q,
            if games {
                "Найти игру"
            } else {
                "Найти игру или приложение"
            },
            focus,
        );
        if icon(
            ui,
            at(r, 313., 0., 36., 35.),
            ADD,
            if games {
                "Добавить игру с диска"
            } else {
                "Добавить приложение с диска"
            },
            BLUE,
        ) {
            self.pick_app(games)
        }
        ui.add_space(5.);
        if !games && self.q.trim().is_empty() {
            ui.add_space(7.);
            let shortcuts = row(ui, 31.);
            for (i, (page, label)) in [
                (Games, "Игры"),
                (Sound, "Микшер"),
                (Profiles, "Профили"),
                (Settings, "Настройки"),
            ]
            .into_iter()
            .enumerate()
            {
                if pill(
                    ui,
                    at(shortcuts, i as f32 * 89., 0., 83., 30.),
                    label,
                    false,
                ) {
                    self.go(page)
                }
            }
        }
        let mut keys = HashSet::new();
        let mut results: Vec<_> = games::search(&self.items, &self.q)
            .into_iter()
            .filter(|e| {
                !games || ((e.game || contains(&self.p.games, e)) && keys.insert(e.key.clone()))
            })
            .cloned()
            .collect();
        if self.q.trim().is_empty() {
            results.sort_by_cached_key(|e| {
                let rank = self
                    .p
                    .pins
                    .iter()
                    .position(|pin| matches_id(e, pin))
                    .unwrap_or(usize::MAX);
                (
                    games && !self.game.as_ref().is_some_and(|(key, _)| key == &e.key),
                    rank,
                )
            })
        }
        let info = row(ui, 30.);
        txt(
            ui,
            at(info, 3., 0., 177., 30.),
            &format!(
                "{}  ·  {}",
                if games {
                    "Библиотека"
                } else {
                    "Приложения"
                },
                results.len()
            ),
            12.,
            true,
            DIM,
        );
        txt(
            ui,
            at(info, 184., 0., 166., 30.),
            if games {
                "Выбери игру для настройки"
            } else {
                "Enter — запустить"
            },
            11.5,
            false,
            DIM,
        );
        if results.is_empty() {
            hint(
                ui,
                if self.q.is_empty() {
                    "Добавь игру или программу кнопкой «+»"
                } else {
                    "Ничего не найдено. Попробуй другое название."
                },
            );
            return;
        }
        if focus || input.changed() {
            self.game_watch.cursor = 0
        }
        let keyboard = input.has_focus() || input.lost_focus() || focus;
        let key = |key| keyboard && ui.input(|i| i.key_pressed(key));
        let down = key(Key::ArrowDown);
        let up = key(Key::ArrowUp);
        let enter = key(Key::Enter);
        let cursor = &mut self.game_watch.cursor;
        if down {
            *cursor += 1
        }
        if up {
            *cursor = cursor.saturating_sub(1)
        }
        *cursor = (*cursor).min(results.len() - 1);
        let selected = *cursor;
        let max_h = if games {
            241.
        } else if self.q.trim().is_empty() {
            305.
        } else {
            343.
        };
        if enter {
            self.launch_app(&results[selected]);
        }
        ScrollArea::vertical()
            .id_salt(("library", games))
            .max_height(max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(344.);
                for (i, e) in results.iter().enumerate() {
                    let r = row(ui, 47.).shrink2(vec2(0., 2.));
                    let chosen = selected == i && keyboard;
                    if chosen && (down || up || focus || input.changed()) {
                        ui.scroll_to_rect(r, None);
                    }
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let pinned = contains(&self.p.pins, e);
                    let live = self.game.as_ref().is_some_and(|(key, _)| key == &e.key);
                    let main = at(r, 0., 0., 270., 43.);
                    let hit = hit(ui, main, &e.id);
                    fill(ui, r, 9, if chosen || live { DARK } else { CARD });
                    if hit.hovered() {
                        fill(ui, main, 9, HOVER)
                    }
                    self.app_icon(ui, at(r, 10., 8., 27., 27.), &e.path, &e.name);
                    txt(ui, at(r, 47., 3., 214., 20.), &e.name, 13., true, INK);
                    let detail = if games {
                        let rule = self.p.game_rules.get(&e.key).cloned().unwrap_or_default();
                        if !self.p.auto_games || !rule.enabled {
                            "Авторежим выключен".into()
                        } else if rule.process_name.is_empty()
                            && e.process.is_empty()
                            && e.steam_id.is_empty()
                        {
                            "Выбери процесс".into()
                        } else if rule.profile == "off" {
                            "Без смены звука".into()
                        } else if rule.profile.is_empty() {
                            if self
                                .p
                                .sound
                                .profiles
                                .contains_key(&format!("game/{}", e.key))
                            {
                                "Свой профиль".into()
                            } else {
                                "Настроить звук".into()
                            }
                        } else {
                            format!("Профиль · {}", rule.profile)
                        }
                    } else if !e.steam_id.is_empty() {
                        "Steam".into()
                    } else if e.game {
                        "Игра".into()
                    } else if pinned {
                        "Быстрый запуск".into()
                    } else {
                        "Приложение".into()
                    };
                    txt(
                        ui,
                        at(r, 47., 22., 214., 17.),
                        &detail,
                        11.,
                        false,
                        if live { BLUE } else { DIM },
                    );
                    if hit.on_hover_text(&e.name).clicked() {
                        if games {
                            self.open_game(e)
                        } else {
                            self.launch_app(e)
                        }
                    }
                    if icon(
                        ui,
                        at(r, 271., 4., 34., 35.),
                        if pinned { STARRED } else { STAR },
                        if pinned {
                            "Открепить"
                        } else {
                            "В быстрый запуск"
                        },
                        if pinned { BLUE } else { DIM },
                    ) {
                        self.pin_app(e)
                    }
                    if games {
                        if icon(ui, at(r, 306., 4., 34., 35.), PLAY, "Запустить игру", BLUE)
                        {
                            self.launch_app(e)
                        }
                    } else if icon(
                        ui,
                        at(r, 306., 4., 34., 35.),
                        PAD,
                        if e.game {
                            "Профиль игры"
                        } else {
                            "Добавить в игры"
                        },
                        if e.game { BLUE } else { DIM },
                    ) {
                        let entry = games::entry(&e.path).unwrap_or_else(|| e.clone());
                        if !e.game && !contains(&self.p.games, e) {
                            self.p.games.push(e.id.clone());
                            self.rx = scan(&self.p);
                        }
                        self.open_game(&entry)
                    }
                }
            });
    }

    fn game_rule(&mut self, ui: &mut Ui) {
        let e = self.game_edit.clone();
        if e.key.is_empty() {
            hint(ui, "Выбери игру в библиотеке");
            return;
        }
        let mut rule = self.p.game_rules.get(&e.key).cloned().unwrap_or_default();
        let initial = (
            rule.enabled,
            rule.process_name.clone(),
            rule.profile.clone(),
        );
        let header = row(ui, 56.);
        fill(ui, header, 12, CARD);
        self.app_icon(ui, at(header, 11., 10., 36., 36.), &e.path, &e.name);
        txt(ui, at(header, 58., 0., 173., 56.), &e.name, 15., true, INK);
        let pinned = contains(&self.p.pins, &e);
        if icon(
            ui,
            at(header, 232., 10., 34., 36.),
            if pinned { STARRED } else { STAR },
            if pinned {
                "Открепить"
            } else {
                "В быстрый запуск"
            },
            if pinned { BLUE } else { DIM },
        ) {
            self.pin_app(&e)
        }
        if pill(ui, at(header, 269., 12., 72., 32.), "Играть", true) {
            self.launch_app(&e)
        }
        toggle(ui, "Игровой режим при запуске", &mut rule.enabled);
        if !self.p.auto_games && option(ui, PAD, "Включить авторежим", "Для всех игр")
        {
            self.p.auto_games = true;
        }
        let process = if !rule.process_name.is_empty() {
            format!("{}.exe", rule.process_name)
        } else if !e.steam_id.is_empty() {
            format!("Steam · {}", e.steam_id)
        } else if !e.process.is_empty() {
            format!("{}.exe", e.process)
        } else {
            "Выбери файл игры".into()
        };
        let r = row(ui, 43.);
        fill(ui, r, 9, CARD);
        txt(
            ui,
            at(r, 11., 3., 195., 16.),
            "Процесс игры",
            11.,
            false,
            DIM,
        );
        txt(ui, at(r, 11., 19., 195., 20.), &process, 12., true, INK);
        if !rule.process_name.is_empty()
            && icon(
                ui,
                at(r, 207., 5., 32., 33.),
                "\u{e72c}",
                "Распознавать автоматически",
                DIM,
            )
        {
            rule.process_name.clear()
        }
        if pill(ui, at(r, 243., 6., 99., 31.), "Выбрать EXE", false) {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Выбери EXE самой игры")
                .add_filter("Процесс игры", &["exe"])
                .pick_file()
            {
                if let Some(proc_name) = games::entry(&path.to_string_lossy())
                    .map(|e| e.process)
                    .filter(|s| !s.is_empty())
                {
                    rule.process_name = proc_name;
                    rule.enabled = true;
                } else {
                    self.note("Выбери саму игру, а не лаунчер")
                }
            }
        }
        title(ui, "Профиль звука");
        let profiles = self.profiles();
        let common = !rule.profile.is_empty() && rule.profile != "off";
        let choices = row(ui, 34.);
        if pill(
            ui,
            at(choices, 0., 0., 111., 32.),
            "Свой",
            rule.profile.is_empty(),
        ) {
            rule.profile.clear()
        }
        if pill(ui, at(choices, 117., 0., 111., 32.), "Общий", common) && !common {
            rule.profile = profiles
                .iter()
                .find(|k| k.as_str() == "Игры")
                .or(profiles.first())
                .cloned()
                .unwrap_or_else(|| "Игры".into());
        }
        if pill(
            ui,
            at(choices, 234., 0., 116., 32.),
            "Без смены",
            rule.profile == "off",
        ) {
            rule.profile = "off".into()
        }
        if rule.profile != "off" {
            if !rule.profile.is_empty() && !profiles.is_empty() {
                ui.add_space(5.);
                for group in profiles.chunks(3) {
                    let row = row(ui, 33.);
                    for (i, key) in group.iter().enumerate() {
                        let a = at(row, 117. * i as f32, 0., 112., 29.);
                        let on = rule.profile == *key;
                        fill(ui, a, 8, if on { DARK } else { CARD });
                        if tap(ui, a, key) {
                            rule.profile = key.clone()
                        }
                        txt(
                            ui,
                            a.shrink2(vec2(9., 0.)),
                            key,
                            12.,
                            true,
                            if on { BLUE } else { INK },
                        );
                    }
                }
            }
            ui.add_space(6.);
            let key = if rule.profile.is_empty() {
                format!("game/{}", e.key)
            } else {
                rule.profile.clone()
            };
            let saved = self.p.sound.profiles.contains_key(&key);
            let name = if rule.profile.is_empty() {
                "Для игры"
            } else {
                &rule.profile
            };
            if option(
                ui,
                MIX,
                if saved {
                    "Настроить профиль"
                } else {
                    "Создать профиль"
                },
                name,
            ) {
                self.profile = key;
                self.go(Profile)
            }
            hint(
                ui,
                if saved {
                    "При выходе NOVA вернёт исходную громкость."
                } else {
                    "Пока профиль не сохранён, звук не изменится."
                },
            );
        } else {
            hint(ui, "Запустится только игровой режим.")
        }
        if initial
            != (
                rule.enabled,
                rule.process_name.clone(),
                rule.profile.clone(),
            )
        {
            self.p.game_rules.insert(e.key.clone(), rule);
        }
        if e.key.starts_with("app:") && option(ui, X, "Убрать из моих игр", "") {
            self.p.games.retain(|v| !matches_id(&e, v));
            // scan() also imports v6 process rules. Clear this binding while
            // keeping both the application shortcut and its personal mix.
            self.p.game_rules.remove(&e.key);
            self.rx = scan(&self.p);
            self.go(Games);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watch_override_preserves_launch_target() {
        let mut p = Prefs::default();
        p.game_rules.insert(
            "steam:7".into(),
            prefs::Rule {
                process_name: "custom".into(),
                ..Default::default()
            },
        );
        let entries = [Entry {
            game: true,
            key: "steam:7".into(),
            steam_id: "7".into(),
            ..Default::default()
        }];
        let watched = watch_list(&entries, &p);
        assert!(watched[0].steam_id.is_empty());
        assert_eq!(watched[0].process, "custom");
        assert_eq!(entries[0].steam_id, "7");
        p.game_rules.get_mut("steam:7").unwrap().enabled = false;
        assert!(watch_list(&entries, &p).is_empty());
    }
    #[test]
    fn personal_shared_and_manual() {
        let mut p = Prefs::default();
        assert_eq!(profile_key(&p, "exe:cs2").as_deref(), Some("game/exe:cs2"));
        p.game_rules.insert(
            "exe:cs2".into(),
            prefs::Rule {
                profile: "voice".into(),
                ..Default::default()
            },
        );
        assert_eq!(profile_key(&p, "exe:cs2").as_deref(), Some("voice"));
        p.game_rules.get_mut("exe:cs2").unwrap().profile = "off".into();
        assert!(profile_key(&p, "exe:cs2").is_none());
        assert!(profile_key(&p, "").is_none());
        p.game_mix = true;
        assert_eq!(profile_key(&p, "").as_deref(), Some("Игры"));
    }
}

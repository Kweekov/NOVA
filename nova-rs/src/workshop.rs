//! Local Workshop. Browsing and installing packages never grants permission to run.
use super::*;
use crate::mods::{self, Entry};

#[derive(Clone, Copy, PartialEq)]
enum Confirmation {
    Replace,
    Run,
    Remove,
    Restore,
}

#[derive(Default, Clone)]
struct Browser {
    installed: bool,
    filter: String,
    selected: Option<Entry>,
    confirmation: Option<Confirmation>,
    error: String,
}

impl Browser {
    fn select(&mut self, d: &mut Deck, item: Entry) {
        self.error.clear();
        self.selected = Some(item);
        self.confirmation = None;
        d.open("workshop-detail");
    }

    fn tab(&mut self, installed: bool) {
        self.installed = installed;
        self.error.clear();
        self.filter.clear();
        self.confirmation = None;
    }
}

fn kind(key: &str) -> (&'static str, &'static str) {
    match key {
        "player" => ("Плеер", "\u{e8d6}"),
        "mix" => ("Микшер", MIX),
        "auto" => ("Автоприглушение", AUDIO),
        "profiles" => ("Профили звука", HEAD),
        "system" => ("Система", "\u{e9d9}"),
        "launch" => ("Быстрый запуск", "\u{e80a}"),
        "game" => ("Игровой режим", PAD),
        "dock" => ("Панель", "\u{e73f}"),
        "island" => ("Островок", "\u{e8a7}"),
        "settings" => ("Настройки", GEAR),
        "menu" => ("Меню", "\u{e700}"),
        "shell" => ("Оболочка", "\u{e7f4}"),
        "widget" => ("Виджет", "\u{e8a9}"),
        "service" => ("Фоновая служба", "\u{e945}"),
        _ => ("Мод", "\u{e74c}"),
    }
}

fn matches_query(item: &Entry, q: &str) -> bool {
    q.is_empty()
        || [
            &item.title,
            &item.id,
            &item.author,
            &item.description,
            &item.kind,
        ]
        .iter()
        .any(|s| s.to_lowercase().contains(q))
        || kind(&item.kind).0.to_lowercase().contains(q)
}

fn status(item: &Entry) -> &'static str {
    if !item.error.is_empty() {
        "Ошибка"
    } else if item.running {
        "Работает"
    } else if item.enabled {
        "Запуск"
    } else {
        "Выключен"
    }
}

fn response(ui: &Ui, r: Rect, id: Id, title: &str, ac: Color32) -> Response {
    let resp = ui
        .interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), title)
    });
    if resp.hovered() {
        fill(ui, r, 9, HOVER);
    }
    if resp.has_focus() {
        border(ui, r, 9, ac);
    }
    resp
}

fn icon_button(ui: &Ui, r: Rect, label: &str, ic: &str, ac: Color32) -> bool {
    let hit = response(ui, r, ui.id().with(label), label, ac);
    glyph(ui, r, ic, 15., if hit.hovered() { ac } else { INK });
    hit.on_hover_text(label).clicked()
}

fn mark(ui: &Ui, d: &Deck, rect: Rect, item: &Entry) {
    fill(ui, rect, 11, d.ac.gamma_multiply(0.13));
    glyph(ui, rect, kind(&item.kind).1, rect.height() * 0.47, d.ac);
}

fn message(ui: &mut Ui, text: &str, color: Color32) {
    if text.is_empty() {
        return;
    }
    ui.add_space(6.);
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(12.5)
                .line_height(Some(17.))
                .color(color),
        )
        .wrap()
        .selectable(false),
    );
    ui.add_space(4.);
}

fn controls(ui: &mut Ui, n: &mut Nova, d: &mut Deck, b: &mut Browser) {
    let tabs = row(ui, 34.);
    fill(ui, tabs, 11, Color32::from_black_alpha(56));
    let half = (tabs.width() - 6.) * 0.5;
    let count = n.mods.entries.len();
    for (i, title) in ["Каталог".to_string(), format!("Установлено · {count}")]
        .iter()
        .enumerate()
    {
        let tab = at(tabs, 3. + half * i as f32, 3., half, 28.);
        let selected = b.installed == (i == 1);
        if selected {
            fill(ui, tab, 9, d.ac.gamma_multiply(0.15));
        }
        let hit = response(ui, tab, ui.id().with(("workshop-tab", i)), title, d.ac);
        center(
            ui,
            tab,
            title,
            if half < 132. { 11. } else { 12.5 },
            if selected { d.ac } else { sub() },
        );
        if hit.clicked() && !selected {
            b.tab(i == 1);
        }
    }
    ui.add_space(10.);
    let bar = row(ui, 34.);
    let import_width = if bar.width() >= 300. { 86. } else { 35. };
    let input = at(bar, 0., 0., bar.width() - 82. - import_width, 34.);
    fill(ui, input, 9, Color32::from_white_alpha(10));
    glyph(ui, at(input, 2., 0., 29., 34.), SEARCH, 13., sub());
    let edit = ui.place(
        at(input, 30., 6., input.width() - 58., 22.),
        TextEdit::singleline(&mut b.filter)
            .id(ui.id().with("workshop-query"))
            .font(FontId::proportional(13.))
            .frame(false)
            .char_limit(100)
            .hint_text(if input.width() < 164. {
                "Поиск"
            } else {
                "Мод или автор"
            })
            .desired_width(input.width() - 58.),
    );
    border(ui, input, 9, if edit.has_focus() { d.ac } else { thin() });
    if !b.filter.is_empty()
        && icon_button(
            ui,
            at(input, input.width() - 29., 3., 28., 28.),
            "Очистить поиск",
            X,
            d.ac,
        )
    {
        b.filter.clear();
        edit.request_focus();
    }
    let import = at(bar, input.width() + 8., 0., import_width, 34.);
    fill(ui, import, 9, d.ac);
    let pick = response(
        ui,
        import,
        ui.id().with("pick-file"),
        "Выбрать файл .novamod",
        INK,
    );
    if import_width > 35. {
        glyph(ui, at(import, 6., 0., 20., 34.), ADD, 13., d.ink);
        txt(
            ui,
            at(import, 29., 0., 55., 34.),
            "Импорт",
            12.5,
            true,
            d.ink,
        );
    } else {
        glyph(ui, import, ADD, 16., d.ink);
    }
    if pick.on_hover_text("Открыть .novamod").clicked()
        && let Some(file) = rfd::FileDialog::new()
            .add_filter("Мод NOVA", &["novamod"])
            .pick_file()
    {
        match mods::inspect(&file) {
            Ok(entry) => b.select(d, entry),
            Err(error) => b.error = error,
        }
    }
    if icon_button(
        ui,
        at(bar, bar.width() - 72., 0., 34., 34.),
        "Открыть папку каталога",
        "\u{e8b7}",
        d.ac,
    ) {
        let folder = n.mods.root.join("catalog");
        if std::fs::create_dir_all(&folder).is_err()
            || !native::open_target(&folder.to_string_lossy())
        {
            b.error = "Не удалось открыть папку каталога".into();
        }
    }
    if icon_button(
        ui,
        at(bar, bar.width() - 34., 0., 34., 34.),
        "Обновить список",
        REFRESH,
        d.ac,
    ) {
        b.error.clear();
        n.mods.refresh();
        n.note("Список модов обновлён");
    }
    ui.add_space(5.);
}

fn listing(ui: &mut Ui, d: &Deck, item: &Entry, state: &str) -> bool {
    let r = row(ui, 60.);
    let id = ui
        .id()
        .with(("workshop-item", &item.id, &item.hash, &item.path));
    let resp = response(ui, r.shrink2(vec2(0., 1.)), id, &item.title, d.ac);
    mark(ui, d, at(r, 4., 11., 38., 38.), item);
    let right = if state.is_empty() { 24. } else { 91. };
    let width = r.width() - 52. - right;
    txt(ui, at(r, 52., 8., width, 22.), &item.title, 13.5, true, INK);
    let subtitle = format!("{}  ·  {}", kind(&item.kind).0, item.author);
    txt(
        ui,
        at(r, 52., 30., width, 20.),
        &subtitle,
        11.5,
        false,
        sub(),
    );
    if !state.is_empty() {
        let color = match state {
            "Ошибка" => ui.visuals().error_fg_color,
            "Работает" | "Заменить" | "Запуск" => d.ac,
            _ => sub(),
        };
        center(ui, at(r, r.width() - 88., 0., 68., 60.), state, 11.5, color);
    }
    glyph(
        ui,
        at(r, r.width() - 21., 0., 20., 60.),
        GO,
        11.,
        if resp.hovered() { d.ac } else { sub() },
    );
    line(ui, r);
    resp.clicked()
}

fn confirm(ui: &mut Ui, d: &Deck, label: &str) -> Option<bool> {
    ui.add_space(6.);
    let r = row(ui, 35.);
    let w = (r.width() * 0.32).min(101.);
    if action(ui, at(r, 0., 0., w, 35.), "Отмена", "", None) {
        Some(false)
    } else if action(
        ui,
        at(r, w + 6., 0., r.width() - w - 6., 35.),
        label,
        "",
        Some((d.ac, d.ink)),
    ) {
        Some(true)
    } else {
        None
    }
}

fn browser(ui: &mut Ui, n: &mut Nova, d: &mut Deck, b: &mut Browser) {
    controls(ui, n, d, b);
    if n.mods.safe && !n.preview {
        info(ui, "Безопасный режим. Запуск модов отключён.");
    }
    message(ui, &b.error, ui.visuals().error_fg_color);
    let list = if b.installed {
        &n.mods.entries
    } else {
        &n.mods.catalog
    };
    let q = b.filter.trim().to_lowercase();
    let rows: Vec<_> = list.iter().filter(|m| matches_query(m, &q)).collect();
    if rows.is_empty() {
        if !q.is_empty() {
            section(ui, "Ничего не найдено");
            info(ui, "Попробуй другое название или имя автора.");
        } else if b.installed {
            section(ui, "Пока нет установленных модов");
            if button(ui, "Выбрать в каталоге", GO) {
                b.tab(false);
            }
        } else {
            section(ui, "Добавь первый мод");
            info(
                ui,
                "Выбери файл .novamod через +. Можно также скопировать пакет в папку каталога и обновить список.",
            );
        }
    } else {
        let label = if b.installed {
            let active = list.iter().filter(|m| m.running).count();
            let ram: f32 = list.iter().map(|m| m.memory_mb).sum();
            if ram > 0. {
                format!("Работают · {active}     Память · {ram:.1} МБ")
            } else {
                format!("Работают · {active}")
            }
        } else {
            format!("На этом ПК · {}", rows.len())
        };
        section(ui, &label);
        for item in rows {
            let label = if b.installed {
                status(item)
            } else if let Some(loaded) = n.mods.entries.iter().find(|m| m.id == item.id) {
                if loaded.hash == item.hash {
                    "Установлен"
                } else {
                    "Заменить"
                }
            } else {
                ""
            };
            if listing(ui, d, item, label) {
                b.select(d, item.clone());
            }
        }
    }
    if b.installed && n.mods.entries.iter().any(|e| e.enabled || e.running) {
        if b.confirmation == Some(Confirmation::Restore) {
            info(
                ui,
                "Отключить все моды и вернуть стандартный интерфейс? Установленные файлы останутся на месте.",
            );
            if let Some(approved) = confirm(ui, d, "Восстановить") {
                b.confirmation = None;
                if approved {
                    n.restore_mods();
                }
            }
        } else if button(ui, "Отключить все моды", "\u{e71a}") {
            b.confirmation = Some(Confirmation::Restore);
        }
    }
    if !b.installed && !n.mods.catalog.is_empty() {
        info(ui, "Для добавления мода выбери файл .novamod.");
    }
    for problem in &n.mods.errors {
        message(ui, problem, ui.visuals().error_fg_color);
    }
}

fn heading(ui: &mut Ui, d: &Deck, item: &Entry, installed: bool) {
    let r = row(ui, 56.);
    mark(ui, d, at(r, 0., 1., 50., 50.), item);
    txt(
        ui,
        at(r, 62., 0., r.width() - 62., 26.),
        &item.title,
        16.,
        true,
        INK,
    );
    let byline = format!("{}  ·  {}", kind(&item.kind).0, item.author);
    txt(
        ui,
        at(r, 62., 26., r.width() - 62., 22.),
        &byline,
        12.,
        false,
        sub(),
    );
    info(ui, &item.description);
    let r = row(ui, 34.);
    line(ui, r);
    txt(ui, at(r, 0., 0., 85., 34.), "Версия", 12.5, false, sub());
    txt(
        ui,
        at(r, 90., 0., r.width() - 90., 34.),
        &item.version,
        12.5,
        true,
        INK,
    );
    if installed {
        let r = row(ui, 34.);
        line(ui, r);
        txt(ui, at(r, 0., 0., 85., 34.), "Состояние", 12.5, false, sub());
        let status = if item.running && item.memory_mb > 0. {
            format!("{}   ·   {:.1} МБ", status(item), item.memory_mb)
        } else {
            status(item).to_owned()
        };
        txt(
            ui,
            at(r, 90., 0., r.width() - 90., 34.),
            &status,
            12.5,
            true,
            if item.running { d.ac } else { INK },
        );
    }
    let r = row(ui, 34.);
    txt(ui, at(r, 0., 0., 85., 34.), "ID", 12.5, false, sub());
    txt(
        ui,
        at(r, 90., 0., r.width() - 90., 34.),
        &item.id,
        12.5,
        true,
        INK,
    );
    if !item.error.is_empty() {
        message(ui, &item.error, ui.visuals().error_fg_color);
    }
}

fn export(item: &Entry) -> Result<bool, String> {
    use std::io::Write;
    let Some(target) = rfd::FileDialog::new()
        .add_filter("Мод NOVA", &["novamod"])
        .set_file_name(format!("{}.novamod", item.id))
        .save_file()
    else {
        return Ok(false);
    };
    if !target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("novamod"))
    {
        return Err("Выбери имя с расширением .novamod".into());
    }
    let pkg = crate::mod_package::load(&item.path)?;
    if pkg.meta.hash != item.hash {
        return Err("Пакет изменился. Обнови список модов.".into());
    }
    let mut file = std::fs::File::create_new(&target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "Такой файл уже есть. Выбери другое имя.".to_owned()
        } else {
            format!("Не удалось создать файл. {e}")
        }
    })?;
    file.write_all(&pkg.source)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("Не удалось записать пакет. {e}"))?;
    Ok(true)
}

fn install(n: &mut Nova, b: &mut Browser, item: &Entry) -> Result<(), String> {
    let id = n.mods.install_checked(&item.path, &item.hash)?;
    b.tab(true);
    b.selected = n.mods.entries.iter().find(|m| m.id == id).cloned();
    n.note("Мод установлен и выключен");
    Ok(())
}

fn conflict<'a>(item: &Entry, entries: &'a [Entry]) -> Option<&'a Entry> {
    if matches!(item.kind.as_str(), "service" | "widget") {
        return None;
    }
    entries
        .iter()
        .find(|m| m.kind == item.kind && m.id != item.id && m.enabled)
}

fn details(ui: &mut Ui, n: &mut Nova, d: &mut Deck, b: &mut Browser) -> Result<(), String> {
    let Some(selected) = b.selected.clone() else {
        return Err("Мод недоступен. Вернись в каталог и обнови список.".into());
    };
    let current = n.mods.entries.iter().find(|m| m.id == selected.id).cloned();
    let reviewed = current.as_ref().filter(|m| m.hash == selected.hash);
    let installed = reviewed.is_some();
    let item = reviewed.unwrap_or(&selected);
    heading(ui, d, item, installed);

    // A grant is tied to the exact reviewed source, never just the displayed name or id.
    if b.confirmation == Some(Confirmation::Run) && installed && !item.enabled && !n.mods.safe {
        let r = row(ui, 31.);
        let warn = ui.visuals().warn_fg_color;
        glyph(ui, at(r, 0., 0., 19., 31.), "\u{e7ba}", 15., warn);
        txt(
            ui,
            at(r, 26., 0., r.width() - 26., 31.),
            "Права пользователя Windows",
            13.,
            true,
            warn,
        );
        message(
            ui,
            "Мод сможет читать и менять файлы, запускать программы и выходить в сеть. Будет запускаться вместе с NOVA.",
            INK,
        );
        if let Some(other) = conflict(item, &n.mods.entries) {
            info(ui, &format!("Этот мод отключит «{}».", other.title));
        }
        if item.kind == "shell" {
            info(
                ui,
                "Пробная замена интерфейса на 20 секунд. Если не подтвердить, вернётся прежняя оболочка.",
            );
        }
        info(
            ui,
            "Автор не проверен. Включай только те программы, которым доверяешь.",
        );
        if let Some(yes) = confirm(ui, d, "Доверяю, включить") {
            b.confirmation = None;
            if yes {
                n.enable_mod(&item.id, &item.hash)?;
            }
        }
    } else if !installed {
        if let Some(old) = current.as_ref() {
            info(
                ui,
                &format!(
                    "Установлен «{}» версии {}.{}",
                    old.title,
                    old.version,
                    if old.enabled {
                        " При замене мод отключится."
                    } else {
                        ""
                    }
                ),
            );
            if b.confirmation == Some(Confirmation::Replace) {
                message(
                    ui,
                    "Предыдущий пакет будет заменён. Новая версия останется выключенной.",
                    ui.visuals().warn_fg_color,
                );
                if let Some(yes) = confirm(ui, d, "Заменить") {
                    b.confirmation = None;
                    if yes {
                        install(n, b, item)?;
                    }
                }
            } else if primary(ui, d, "Заменить пакет", REFRESH) {
                b.confirmation = Some(Confirmation::Replace);
            }
        } else {
            info(
                ui,
                "Пакет сохранится на этом ПК. Для запуска нужно отдельно подтвердить доверие.",
            );
            if primary(ui, d, "Установить без запуска", ADD) {
                install(n, b, item)?;
            }
        }
    } else if b.confirmation == Some(Confirmation::Remove) {
        message(
            ui,
            "Удалить мод из установленных? NOVA остановит его и удалит локальную копию пакета.",
            ui.visuals().warn_fg_color,
        );
        if let Some(yes) = confirm(ui, d, "Удалить мод") {
            b.confirmation = None;
            if yes {
                n.mods.remove(&item.id)?;
                d.back();
                n.note("Мод удалён");
            }
        }
    } else {
        if item.enabled || item.running {
            if primary(ui, d, "Отключить мод", "\u{e71a}") {
                n.mods.disable(&item.id)?;
                n.note("Мод отключён");
            }
        } else if n.mods.safe {
            info(
                ui,
                "Чтобы включить мод, запусти NOVA без безопасного режима.",
            );
        } else if primary(ui, d, "Включить мод", PLAY) {
            b.confirmation = Some(Confirmation::Run);
        }
        match group(ui, &[("Экспорт", "\u{e898}"), ("Удалить", "\u{e74d}")]) {
            Some(0) => {
                if export(item)? {
                    n.note("Пакет сохранён без локальных настроек");
                }
            }
            Some(1) => b.confirmation = Some(Confirmation::Remove),
            _ => {}
        }
    }
    ui.add_space(8.);
    egui::CollapsingHeader::new(RichText::new("Источник и SHA-256").size(12.).color(sub()))
        .id_salt(("package-origin", &item.hash))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(item.path.to_string_lossy())
                        .size(12.)
                        .color(sub()),
                )
                .wrap()
                .selectable(true),
            );
            ui.add_space(4.);
            ui.add(
                egui::Label::new(RichText::new(&item.hash).size(12.).color(INK))
                    .wrap()
                    .selectable(true),
            );
        });
    Ok(())
}

pub fn show(ui: &mut Ui, n: &mut Nova, d: &mut Deck) {
    let key = Id::new("nova-workshop");
    let mut browser_state = ui.data(|m| m.get_temp::<Browser>(key)).unwrap_or_default();
    if d.focus_panel {
        browser_state.error.clear();
        browser_state.confirmation = None;
        if d.page == "workshop" {
            browser_state.selected = None;
            if !n.preview || n.mods.catalog.is_empty() {
                n.mods.refresh();
            }
        } else if n.preview && browser_state.selected.is_none() {
            if n.mods.catalog.is_empty() {
                n.mods.refresh();
            }
            browser_state.selected = n.mods.catalog.first().cloned();
        }
    }
    // Demo uses the same layout as the app but must not change the real library.
    ui.add_enabled_ui(!n.preview, |ui| {
        if n.preview {
            ui.set_opacity(1.);
        }
        if d.page == "workshop-detail" {
            if ui.input(|i| i.pointer.primary_clicked()) {
                browser_state.error.clear();
            }
            if let Err(e) = details(ui, n, d, &mut browser_state) {
                browser_state.error = e;
            }
            message(ui, &browser_state.error, ui.visuals().error_fg_color);
        } else {
            browser(ui, n, d, &mut browser_state);
        }
    });
    ui.data_mut(|m| m.insert_temp(key, browser_state));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: &str) -> Entry {
        Entry {
            id: id.into(),
            kind: kind.into(),
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn conflict_excludes_self_inactive_and_nonexclusive_mods() {
        let mut active = vec![
            item("a", "player"),
            item("b", "widget"),
            item("c", "service"),
        ];
        assert!(conflict(&active[0], &active).is_none());
        assert!(conflict(&item("other", "widget"), &active).is_none());
        assert!(conflict(&item("other", "service"), &active).is_none());
        assert_eq!(conflict(&item("other", "player"), &active).unwrap().id, "a");
        active[0].enabled = false;
        assert!(conflict(&item("other", "player"), &active).is_none());
    }

    #[test]
    fn search_matches_localized_kind_and_author_without_case() {
        let mut e = item("radio", "player");
        e.author = "ЗИМА".into();
        assert!(matches_query(&e, "зима"));
        assert!(matches_query(&e, "плеер"));
        assert!(!matches_query(&e, "система"));
    }

    #[test]
    fn selecting_a_second_card_does_not_reuse_first_cards_consent() {
        let ctx = Context::default();
        setup(&ctx);
        let mut d = Deck::default();
        d.open("workshop");
        d.ac = BLUE;
        let first = item("a", "player");
        let mut second = item("b", "service");
        second.title = "Очень длинное название фонового мода".repeat(2);
        second.author = "Автор с длинным именем и фамилией".repeat(2);
        let mut b = Browser {
            selected: Some(first.clone()),
            confirmation: Some(Confirmation::Run),
            ..Default::default()
        };
        let mut frame = |events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(230., 270.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        for m in [&first, &second] {
                            if listing(ui, &d, m, "Установлен") {
                                b.select(&mut d, m.clone());
                            }
                        }
                        assert!(ui.min_rect().width() <= 230.);
                    });
                },
            );
        };
        let pos = pos2(120., 92.);
        frame(vec![]);
        frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        assert_eq!(d.page, "workshop-detail");
        assert_eq!(b.selected.unwrap().id, "b");
        assert!(b.confirmation.is_none());
        d.back();
        assert_eq!(d.page, "workshop");
    }
}

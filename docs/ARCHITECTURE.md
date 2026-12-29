[← NOVA](../README.md) · [Сборка](BUILD.md) · [Участие в проекте](../CONTRIBUTING.md)

# Архитектура NOVA

NOVA — приложение Windows x64 на Rust с интерфейсом egui. Для модов NOVA использует Lua 5.4 и те же элементы интерфейса, что и у встроенных виджетов. Окно аппаратного рендеринга передаёт Windows область видимых карточек, благодаря чему клики в промежутках получает рабочий стол или другое приложение.

```mermaid
flowchart TD
    File["Файл *.nova.lua"] --> Spec["Lua API и проверка мода"]
    Spec --> Render["render и обработчики"]
    Render --> Card["Компоненты виджета"]
    Card -->|События| Render
    Services["Звук, медиа, игры и метрики Windows"] --> State["Состояние NOVA"]
    State --> Card
    State --> Builtin["Встроенные карточки"]
    Card --> Layout["Раскладка и интерфейс egui"]
    Builtin --> Layout
    Layout <--> Profile["Профиль пользователя"]
    Layout --> DX["Direct3D 11 + DirectComposition"]
    Layout --> GL["Резервный режим OpenGL"]
```

## Структура проекта

| Каталог | Назначение |
| --- | --- |
| [widgets/examples](../widgets/examples/) | Примеры модов на Lua 5.4 |
| [docs/widgets](widgets/README.md) | Руководство по NOVA Mod SDK |
| [nova-rs/src](../nova-rs/src/) | Приложение, интерфейс, интеграции с Windows |
| [nova-rs/native](../nova-rs/native/) | Графический модуль на C++ |
| [nova-rs/assets](../nova-rs/assets/) | Шрифты, иллюстрации, значки и открытый ключ обновлений |
| [installer](../installer/) | Установщик Inno Setup и подготовка обновлений |
| [qa](../qa/README.md) | Тесты окон, сравнение изображений и измерение памяти |
| [tools](../tools/) | Проверка виджетов и отдельный эксперимент с рендерингом |

## Путь от файла до рабочего стола

1. [widget_kit.rs](../nova-rs/src/widget_kit.rs) связывает коллекцию пользователя с приложением. За панели управления отвечает [widget_panels.rs](../nova-rs/src/widget_panels.rs).
2. [widget_lua.rs](../nova-rs/src/widget_lua.rs) исполняет скрипт в ограниченной среде Lua. Мод получает данные через `ctx`, формирует карточку в `render` и обрабатывает события. [widget_spec.rs](../nova-rs/src/widget_spec.rs) задаёт ограничения для компонентов.
3. [widget_view.rs](../nova-rs/src/widget_view.rs) строит интерфейс из допустимых компонентов и получает актуальные значения из NOVA. Через `ui.action` мод может предложить пользователю одно из встроенных действий.
4. [gpu_layout.rs](../nova-rs/src/gpu_layout.rs) рассчитывает координаты карточек, обрабатывает перенос, привязку, изменение размеров и меню. [desktop.rs](../nova-rs/src/desktop.rs) синхронизирует область окна с раскладкой.
5. [dx.rs](../nova-rs/src/dx.rs) и [dx.cpp](../nova-rs/native/dx.cpp) выводят кадр через Direct3D 11 и DirectComposition. Параметр `--opengl` выбирает резервный режим eframe. При старте в трее с выключенным островком основной режим откладывает создание графического устройства до показа виджетов.

## Где менять поведение

| Задача | Точки входа |
| --- | --- |
| Написать мод на Lua | [Примеры](../widgets/examples/) и [руководство](widgets/README.md) |
| Проверить запуск, события и состояние | [main.rs](../nova-rs/src/main.rs), [native.rs](../nova-rs/src/native.rs), [tray.rs](../nova-rs/src/tray.rs) |
| Изменить карточки и панели настроек | [gpu_tiles.rs](../nova-rs/src/gpu_tiles.rs), [gpu_player.rs](../nova-rs/src/gpu_player.rs), [gpu_panels.rs](../nova-rs/src/gpu_panels.rs) |
| Изучить микшер и правила игры | [audio.rs](../nova-rs/src/audio.rs), [games.rs](../nova-rs/src/games.rs), [prefs.rs](../nova-rs/src/prefs.rs) |
| Проверить музыкальный сеанс или обложку | [media.rs](../nova-rs/src/media.rs), [artwork.rs](../nova-rs/src/artwork.rs), [gpu_local.rs](../nova-rs/src/gpu_local.rs) |
| Проверить сохранение и восстановление | [storage.rs](../nova-rs/src/storage.rs), [описание профиля](INSTALL.md#данные-и-удаление) |
| Проверить автозапуск и обновления | [startup.rs](../nova-rs/src/startup.rs), [update.rs](../nova-rs/src/update.rs) |

## Проверки

Для пользовательских карточек начни с [проверки модов](BUILD.md#проверка-модов). Проверки приложения находятся в [widget_check.rs](../nova-rs/src/widget_check.rs). [GitHub Actions](../.github/workflows/widgets.yml) собирает приложение, запускает тесты виджетов и проверяет примеры при открытии и обновлении pull request и при отправке изменений в ветку `main`. Для изменений графического модуля сравни снимки одних и тех же сцен и проверь переключение окон в [наборе QA](../qa/README.md). [Эксперимент WGL и Direct2D](../tools/render-bench/README.md) измеряет отдельную сцену. Потребление памяти всего приложения измеряется отдельно.

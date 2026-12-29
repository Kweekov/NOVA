# NOVA Mod SDK

[Первый мод](../docs/widgets/README.md) · [Скачать SDK](https://github.com/Kweekov/NOVA/releases/latest/download/NOVA-Mod-SDK.zip) · [Справочник Lua API 1](FORMAT.md)

Открой эту папку в редакторе и скопируй [шаблон](starter/my-mod.nova.lua) в новый файл. Задай свой `id`, опиши виджет в `render(ctx)` и проверь обработчики событий. Готовый файл устанавливается через **Виджеты → Моды → Установить**.

- [Разработка и тестирование](AUTHORING.md)
- [Пять примеров](examples/)
- [Подсказки для Lua Language Server](library/nova.lua)
- [Codex](AGENTS.md) · [Claude Code](CLAUDE.md)

Проверка из этой папки при установленной NOVA 9.2

```powershell
powershell -NoProfile -File ..\tools\check-widgets.ps1 -Path .\starter\my-mod.nova.lua
```

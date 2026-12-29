[← NOVA](../README.md) · [Архитектура](ARCHITECTURE.md) · [Подготовка релиза](RELEASE.md)

# Сборка и тестирование NOVA

Для сборки нужны Windows 11 x64, Visual Studio Build Tools с компонентами C++ и Windows SDK, Rust 1.99.1 для MSVC и драйвер видеокарты с поддержкой Direct3D 11 или OpenGL. Команды PowerShell выполняются из корня репозитория.

Для новой карточки из готовых компонентов достаточно [NOVA Mod SDK](widgets/README.md) и приложения NOVA 9.2. Для проверки с установленным приложением передай его путь в параметре `-Exe`.

## Сборка и тестирование

```powershell
Push-Location -LiteralPath .\nova-rs
try {
    cargo +1.99.1 build --release --locked
    if ($LASTEXITCODE) { throw 'Ошибка сборки' }
    cargo +1.99.1 test --release --locked
    if ($LASTEXITCODE) { throw 'Тесты завершились с ошибкой' }
} finally {
    Pop-Location
}
```

Сборка создаст `nova-rs\target\release\nova.exe`. Важно запускать Cargo внутри `nova-rs`, чтобы применялись настройки статической компоновки CRT из [конфигурации проекта](../nova-rs/.cargo/config.toml). Модуль [native/dx.cpp](../nova-rs/native/dx.cpp) компилируется вместе с приложением.

## Проверка модов

В PowerShell 7 проверь все [примеры](../widgets/examples/) с помощью [скрипта](../tools/check-widgets.ps1). Параметр `-Path` принимает каталог или отдельный файл `*.nova.lua`.

```powershell
pwsh -NoProfile -File .\tools\check-widgets.ps1 -Path .\widgets\examples -Exe .\nova-rs\target\release\nova.exe
```

Для своей коллекции укажи путь к ней вместо `.\widgets\examples`. Проверку также можно запустить через `NOVA.exe --check-widgets <путь>`. Она выполняет Lua-код в среде NOVA, вызывает обработчики и проверяет отрисовку на трёх размерах при трёх масштабах. Подробности в [справочнике](../widgets/FORMAT.md). Перед отправкой изменений проверь виджет на рабочем столе в компактном и расширенном виде.

В [GitHub Actions](../.github/workflows/widgets.yml) на Windows выполняются сборка, `cargo test --release --locked widget` и проверка примеров. Для воспроизведения локально используй стабильную версию Rust для x64 MSVC.

## Проверка интерфейса

Предварительный просмотр открывает интерфейс приложения без установки.

```powershell
.\nova-rs\target\release\nova.exe --preview
```

Для снимков с демонстрационными данными создай отдельную папку. Так PNG останутся за пределами исходников.

```powershell
$exe = (Resolve-Path -LiteralPath .\nova-rs\target\release\nova.exe).Path
$out = Join-Path $PWD ('qa\run-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $out | Out-Null
Start-Process -FilePath $exe -ArgumentList '--gpu-demo' -WorkingDirectory $out -WindowStyle Hidden -Wait
Get-ChildItem -LiteralPath $out -Filter '*.png'
```

Проверь изменение размера, контекстное меню, настройки, скрытие панели и клики между карточками. Для переключения окон, сравнения кадров и измерения памяти используй [сценарии QA](../qa/README.md). При сравнении разных версий воспроизводи одинаковую раскладку, источники звука и состояние плеера.

## Интеграционные тесты Windows

Полный прогон включает проверки с реальным аудиовыходом Windows и миниатюрой текущего трека. Аудиотест создаёт бесшумный сеанс для своего процесса и проверяет восстановление уровней после смены профиля и приглушения.

```powershell
Push-Location -LiteralPath .\nova-rs
try {
    cargo +1.99.1 test --release --locked -- --include-ignored
    if ($LASTEXITCODE) { throw 'Интеграционные тесты завершились с ошибкой' }
} finally {
    Pop-Location
}
```

## Проверка импорта из NOVA 8

Для импорта используется `rusty-leveldb` 4.0.2. Если загрузить новую раскладку не удалось, NOVA пробует прочитать `nova-layout-free-v1`, `player` и `desk` из временной копии LevelDB профиля `WebView8`. Исходная база сохраняется. Проверяй этот сценарий на отдельном тестовом профиле. [Где хранится раскладка](INSTALL.md#данные-и-удаление).

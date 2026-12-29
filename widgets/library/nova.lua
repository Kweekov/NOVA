---@meta

-- NOVA Mod SDK · API 1 · Lua 5.4
-- Открой в редакторе папку с .luarc.json. Подключать этот файл в моде не нужно.
-- Объявления для LuaLS. Функции и данные предоставляет NOVA.

---@alias NovaIcon "grid" | "clock" | "game" | "sound" | "star" | "heart" | "system" | "music"

---@alias NovaSource
---| "cpu"    # Загрузка процессора
---| "gpu"    # Загрузка видеокарты
---| "ram"    # Использование оперативной памяти
---| "volume" # Общая громкость
---| "peak"   # Уровень звукового сигнала

---@alias NovaAction
---| "play_pause"  # Воспроизвести или поставить на паузу
---| "previous"    # Предыдущий трек
---| "next"        # Следующий трек
---| "mute"        # Выключить или включить общий звук
---| "open_mixer"  # Открыть микшер
---| "open_music"  # Открыть меню музыки
---| "open_games"  # Открыть игровой режим

---Латинские строчные буквы и цифры, до 40 знаков. Начинай с буквы.
---Между словами допустим одиночный дефис. Пример — round-count.
---@alias NovaKey string

---Локальные данные одного мода. До 32 ключей, только целые от −999999 до 999999.
---При первом обращении ключ может отсутствовать. Например, ctx.state.wins or 0.
---@alias NovaState table<NovaKey, integer|nil>

---NOVA передаёт этот объект каждому обработчику. Между вызовами сохраняется ctx.state.
---@class (exact) NovaContext
---@field cpu integer Загрузка процессора, 0–100 или −1 при отсутствии данных.
---@field gpu integer Загрузка видеокарты, 0–100 или −1 при отсутствии данных.
---@field ram integer Занятая оперативная память, 0–100 или −1 при отсутствии данных.
---@field volume integer Установленная громкость, 0–100 или −1 при отсутствии данных.
---@field peak integer Текущий уровень звука, 0–100 или −1 при отсутствии данных.
---@field time string Локальное время HH:MM:SS.
---@field date string Локальная дата DD.MM.YYYY.
---@field track string Название трека до 200 знаков. Может быть пустым.
---@field artist string Исполнитель до 200 знаков. Может быть пустым.
---@field playing boolean Идёт воспроизведение.
---@field tick integer Номер тика, начиная с нуля.
---@field state NovaState Сохраняемые значения этого мода.

---Один элемент карточки. Создавай его функциями ui и возвращай в списке из render.
---@class (exact) NovaComponent
---@field type "text" | "clock" | "metric" | "progress" | "button" | "toggle" | "counter" | "slider"
---@field text? string
---@field seconds? boolean
---@field label? string
---@field source? NovaSource | NovaKey
---@field key? NovaKey
---@field default? integer | boolean
---@field step? integer
---@field action? string

---Верни эту таблицу из файла *.nova.lua. Обработчики меняют состояние до render.
---@class (exact) NovaMod
---@field api 1 Версия API.
---@field id NovaKey Постоянный уникальный id. Префикс nova- зарезервирован.
---@field title string Заголовок от 1 до 48 знаков.
---@field icon? NovaIcon По умолчанию grid.
---@field width? integer Начальная ширина от 128 до 640. По умолчанию 280.
---@field height? integer Начальная высота от 128 до 640. По умолчанию 200.
---@field render fun(ctx: NovaContext): NovaComponent[] Список из 1–8 элементов без пропусков.
---@field on_event? fun(ctx: NovaContext, key: NovaKey, value: integer) Событие кнопки или изменение значения.
---@field on_tick? fun(ctx: NovaContext) Примерно раз в секунду, пока мод виден.
---@field test? fun(ctx: NovaContext) Проверки через assert на отдельном состоянии.

---Подписи элементов содержат 1–32 знака. Ключи переключателей, ползунков и
---счётчиков должны быть уникальны, без имён системных полей шаблона, peak и tick.
---@class NovaUI
ui = {}

---Одна строка. Доступны {time}, {date}, {track}, {artist}, {cpu}, {gpu}, {ram},
---{volume} и ключи ползунков, счётчиков и переключателей в фигурных скобках.
---@param text string От 1 до 160 знаков. В шаблоне {time} показаны часы и минуты.
---@return NovaComponent
function ui.text(text) end

---Локальное время Windows.
---@param seconds? boolean Показывать секунды. По умолчанию false.
---@return NovaComponent
function ui.clock(seconds) end

---Число в процентах. Для CPU, GPU и RAM при достаточной ширине виден график.
---@param label string Подпись.
---@param source NovaSource | NovaKey Системный показатель или ключ ползунка в этом виджете.
---@return NovaComponent
function ui.metric(label, source) end

---Заполнение шкалы от 0 до 100 процентов.
---@param label string Подпись.
---@param source NovaSource | NovaKey Системный показатель или ключ ползунка в этом виджете.
---@return NovaComponent
function ui.progress(label, source) end

---Локальная кнопка. Вызывает on_event(ctx, key, 1). Запись в ctx.state делает обработчик.
---@param label string Подпись.
---@param key NovaKey Имя события без префикса. Имя tick зарезервировано.
---@return NovaComponent
function ui.button(label, key) end

---Кнопка встроенной команды NOVA. Системные команды отключены при проверке и в предпросмотре.
---@param label string Подпись.
---@param action NovaAction Команда NOVA.
---@return NovaComponent
function ui.action(label, action) end

---Счётчик. До on_event новое целое значение записывается в ctx.state[key].
---@param label string Подпись.
---@param key NovaKey Ключ состояния.
---@param default? integer От −999999 до 999999. По умолчанию 0.
---@param step? integer Шаг от 1 до 9999. По умолчанию 1.
---@return NovaComponent
function ui.counter(label, key, default, step) end

---Переключатель. До on_event записывает в ctx.state[key] целое 1 или 0.
---@param label string Подпись.
---@param key NovaKey Ключ состояния.
---@param default? boolean По умолчанию false.
---@return NovaComponent
function ui.toggle(label, key, default) end

---Локальный ползунок. До on_event записывает в ctx.state[key] число от 0 до 100.
---@param label string Подпись.
---@param key NovaKey Ключ состояния.
---@param default? integer От 0 до 100. По умолчанию 0.
---@return NovaComponent
function ui.slider(label, key, default) end

-- Доступная часть стандартной библиотеки Lua.

---@param value any
---@return string
function tostring(value) end

---@param value any
---@param base? integer
---@return number|nil
function tonumber(value, base) end

---@param value any
---@return "nil" | "boolean" | "number" | "string" | "table" | "function" | "thread" | "userdata"
function type(value) end

---Прерывает вызов при false или nil. Используй в test(ctx).
---@generic T
---@param value T
---@param message? string
---@return T
function assert(value, message) end

---@generic K,V
---@param t table<K,V>
---@return fun(t: table<K,V>, key?: K): K,V
---@return table<K,V>
---@return nil
function pairs(t) end

---@generic T
---@param t T[]
---@return fun(t: T[], i: integer): integer,T
---@return T[]
---@return integer
function ipairs(t) end

---@class NovaMath
math = {}

---@generic T: number
---@param x T
---@param ... T
---@return T
function math.min(x, ...) end

---@generic T: number
---@param x T
---@param ... T
---@return T
function math.max(x, ...) end

---@param x number
---@return integer
function math.floor(x) end

---@param x number
---@return integer
function math.ceil(x) end

---@generic T: number
---@param x T
---@return T
function math.abs(x) end

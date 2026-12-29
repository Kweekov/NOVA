//! One short-lived Lua 5.4 VM per event. The only persisted values are bounded integers.
use crate::widget_spec::{self, Widget};
use mlua::{
    ChunkMode, Error, Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value,
};
use serde_json::{Map, Value as Json};
use std::collections::BTreeMap;

pub type State = BTreeMap<String, i32>;

#[derive(Default, Clone)]
pub struct Inputs {
    pub cpu: i32,
    pub gpu: i32,
    pub ram: i32,
    pub volume: i32,
    pub peak: i32,
    pub time: String,
    pub date: String,
    pub track: String,
    pub artist: String,
    pub playing: bool,
    pub tick: i32,
}

const MAX_SOURCE: usize = 32 * 1024;
const MAX_MEMORY: usize = 2 * 1024 * 1024;
const MAX_INSTRUCTIONS: u32 = 50_000;

fn key_ok(key: &str) -> bool {
    key.len() <= 40
        && key.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && key.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn string(v: &Value, max: usize) -> mlua::Result<String> {
    let Value::String(s) = v else {
        return Err(Error::runtime("Ожидалась строка"));
    };
    if s.as_bytes().len() > max {
        return Err(Error::runtime("Слишком длинная строка"));
    }
    Ok(s.to_str()?.to_owned())
}

// Do not recursively serialize Lua values. A table here may reference itself.
fn scalar(value: Value) -> mlua::Result<Json> {
    match value {
        Value::Boolean(b) => Ok(Json::Bool(b)),
        Value::Integer(n) => Ok(Json::from(n)),
        Value::String(_) => Ok(Json::String(string(&value, 640)?)),
        _ => Err(Error::runtime(
            "Ожидалась строка, целое число или логическое значение",
        )),
    }
}

fn ui_library(lua: &Lua) -> mlua::Result<Table> {
    let ui = lua.create_table()?;
    let constructors: &[(&str, &[&str], usize)] = &[
        ("text", &["text"], 1),
        ("clock", &["seconds"], 0),
        ("metric", &["label", "source"], 2),
        ("progress", &["label", "source"], 2),
        ("button", &["label", "action"], 2),
        ("action", &["label", "action"], 2),
        ("counter", &["label", "key", "default", "step"], 2),
        ("toggle", &["label", "key", "default"], 2),
        ("slider", &["label", "key", "default"], 2),
    ];
    for &(name, fields, min) in constructors {
        let make = lua.create_function(move |lua, args: MultiValue| {
            if !(min..=fields.len()).contains(&args.len()) {
                return Err(Error::runtime(format!(
                    "ui.{name} — неверное число аргументов"
                )));
            }
            let component = lua.create_table()?;
            component.raw_set("type", if name == "action" { "button" } else { name })?;
            for (&field, value) in fields.iter().zip(args) {
                if field == "action" {
                    let key = string(&value, 40)?;
                    if name == "button" {
                        if !key_ok(&key) || key == "tick" {
                            return Err(Error::runtime("ui.button — недопустимый ключ события"));
                        }
                        component.raw_set(field, format!("event:{key}"))?;
                        continue;
                    }
                    if key.starts_with("event:") {
                        return Err(Error::runtime(
                            "Для локального события используйте ui.button",
                        ));
                    }
                }
                component.raw_set(field, value)?;
            }
            Ok(component)
        })?;
        ui.raw_set(name, make)?;
    }
    Ok(ui)
}

fn environment(lua: &Lua) -> mlua::Result<Table> {
    let base = lua.globals();
    let env = lua.create_table()?;
    let math = lua.create_table()?;
    let library: Table = base.raw_get("math")?;
    for name in ["min", "max", "floor", "ceil", "abs"] {
        math.raw_set(name, library.raw_get::<Function>(name)?)?;
    }
    env.raw_set("math", math)?;
    for name in ["tostring", "tonumber", "ipairs", "pairs", "type", "assert"] {
        env.raw_set(name, base.raw_get::<Function>(name)?)?;
    }
    env.raw_set("ui", ui_library(lua)?)?;
    Ok(env)
}

fn context(lua: &Lua, data: &Inputs, state: &State) -> mlua::Result<Table> {
    let ctx = lua.create_table()?;
    for (name, value) in [
        ("cpu", data.cpu),
        ("gpu", data.gpu),
        ("ram", data.ram),
        ("volume", data.volume),
        ("peak", data.peak),
        ("tick", data.tick),
    ] {
        ctx.raw_set(name, value)?;
    }
    for (name, value) in [
        ("time", &data.time),
        ("date", &data.date),
        ("track", &data.track),
        ("artist", &data.artist),
    ] {
        ctx.raw_set(name, value.chars().take(200).collect::<String>())?;
    }
    ctx.raw_set("playing", data.playing)?;
    if state.len() > 32
        || state
            .iter()
            .any(|(k, v)| !key_ok(k) || !(-999_999..=999_999).contains(v))
    {
        return Err(Error::runtime("Недопустимое сохранённое состояние виджета"));
    }
    let values = lua.create_table()?;
    for (key, &value) in state {
        values.raw_set(key.as_str(), value)?;
    }
    ctx.raw_set("state", values)?;
    Ok(ctx)
}

fn read_state(ctx: &Table) -> mlua::Result<State> {
    let mut result = State::new();
    let values: Table = ctx.raw_get("state")?;
    for pair in values.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let key = string(&key, 40)?;
        if result.len() >= 32 || !key_ok(&key) {
            return Err(Error::runtime(
                "В ctx.state разрешены до 32 ключей вида my-key",
            ));
        }
        let Value::Integer(n @ -999_999..=999_999) = value else {
            return Err(Error::runtime(format!(
                "ctx.state.{key} — нужно целое число от −999999 до 999999"
            )));
        };
        result.insert(key, n as i32);
    }
    Ok(result)
}

fn definition(module: &Table) -> mlua::Result<Map<String, Json>> {
    let mut fields = Map::new();
    for pair in module.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let key = string(&key, 40)?;
        match key.as_str() {
            "api" if matches!(value, Value::Integer(1)) => {
                fields.insert("version".into(), Json::from(1));
            }
            "api" => return Err(Error::runtime("Поддерживается только api = 1")),
            "render" | "on_tick" | "on_event" | "test" => {
                if !matches!(value, Value::Function(_)) {
                    return Err(Error::runtime(format!("Поле {key} должно быть функцией")));
                }
            }
            "id" | "title" | "icon" | "width" | "height" => {
                fields.insert(key, scalar(value)?);
            }
            _ => return Err(Error::runtime(format!("Неизвестное поле мода «{key}»"))),
        }
    }
    for key in ["api", "id", "title", "render"] {
        if !module.contains_key(key)? {
            return Err(Error::runtime(format!("В моде отсутствует поле {key}")));
        }
    }
    Ok(fields)
}

fn components(rows: Table) -> mlua::Result<Json> {
    let n = rows.raw_len();
    if !(1..=8).contains(&n) {
        return Err(Error::runtime(
            "render должен вернуть список из 1–8 компонентов",
        ));
    }
    let mut list = vec![Json::Null; n];
    for pair in rows.pairs::<Value, Value>() {
        let (key, value) = pair?;
        let (Value::Integer(i), Value::Table(row)) = (key, value) else {
            return Err(Error::runtime(
                "render должен вернуть нумерованный список компонентов",
            ));
        };
        if !(1..=n as i64).contains(&i) {
            return Err(Error::runtime(
                "Нумерация компонентов должна идти подряд от 1",
            ));
        }
        let mut fields = Map::new();
        for field in row.pairs::<Value, Value>() {
            let (k, v) = field?;
            if fields.len() == 5 {
                return Err(Error::runtime("В компоненте слишком много полей"));
            }
            fields.insert(string(&k, 40)?, scalar(v)?);
        }
        list[i as usize - 1] = Json::Object(fields);
    }
    if list.iter().any(Json::is_null) {
        return Err(Error::runtime("В списке компонентов есть пропуски"));
    }
    Ok(Json::Array(list))
}

fn execute(
    source: &str,
    data: &Inputs,
    state: &State,
    event: Option<(&str, i32)>,
) -> mlua::Result<(Json, State)> {
    // Load only math in addition to the VM's base functions. The module receives
    // a separate environment with no fallback to globals, package loader or IO.
    let lua = Lua::new_with(StdLib::MATH, LuaOptions::default())?;
    lua.set_memory_limit(MAX_MEMORY)?;
    lua.set_type_metatable::<mlua::String>(None);
    let env = environment(&lua)?;
    let ctx = context(&lua, data, state)?;
    lua.set_hook(
        HookTriggers::new().every_nth_instruction(MAX_INSTRUCTIONS),
        |_, _| Err(Error::runtime("Превышен лимит 50000 инструкций Lua")),
    )?;
    let module: Table = lua
        .load(source)
        .set_name("widget.lua")
        .set_mode(ChunkMode::Text)
        .set_environment(env)
        .call(())?;
    let mut fields = definition(&module)?;
    let render: Function = module.raw_get("render")?;
    if let Some((key, value)) = event {
        match key {
            "tick" | "@test" => {
                let name = if key == "tick" { "on_tick" } else { "test" };
                if let Some(handler) = module.raw_get::<Option<Function>>(name)? {
                    handler.call::<()>(&ctx)?;
                }
            }
            _ if key_ok(key) => {
                if let Some(handler) = module.raw_get::<Option<Function>>("on_event")? {
                    handler.call::<()>((&ctx, key, value))?;
                }
            }
            _ => return Err(Error::runtime("Недопустимое имя события")),
        }
    }
    fields.insert("components".into(), components(render.call(&ctx)?)?);
    Ok((Json::Object(fields), read_state(&ctx)?))
}

pub fn run(
    source: &str,
    data: &Inputs,
    state: &mut State,
    event: Option<(&str, i32)>,
) -> Result<Widget, String> {
    if source.len() > MAX_SOURCE {
        return Err("Исходный код Lua превышает 32 КиБ".into());
    }
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (doc, next) = execute(source, data, state, event).map_err(|error| match error {
        Error::MemoryError(_) => "Превышен лимит памяти Lua в 2 МиБ".to_owned(),
        _ => error
            .to_string()
            .lines()
            .next()
            .unwrap_or("Ошибка Lua")
            .chars()
            .filter(|c| !c.is_control())
            .take(240)
            .collect(),
    })?;
    let bytes = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
    let widget = widget_spec::parse(&bytes)?;
    *state = next;
    Ok(widget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget_spec::Component;

    const MOD: &str = r#"
        assert(seen == nil)
        seen = true
        return {
            api=1, id='match', title='Match', icon='game', width=300, height=420,
            on_tick=function(ctx) ctx.state.elapsed=ctx.tick end,
            on_event=function(ctx,key,value)
                assert(key=='win')
                ctx.state.wins=(ctx.state.wins or 0)+value
            end,
            test=function(ctx) assert(ctx.state.wins==3, 'expected three wins') end,
            render=function(ctx)
                local score=ctx.state.wins or 0
                return {
                    ui.text(ctx.track..' '..tostring(score)), ui.clock(true),
                    ui.metric('CPU','cpu'), ui.progress('Goal','goal'),
                    ui.button('Win','win'), ui.counter('Score','score',score,2),
                    ui.toggle('Ready','ready',ctx.playing), ui.slider('Goal','goal',50)
                }
            end
        }
    "#;

    fn body(expression: &str) -> String {
        format!("return {{api=1,id='match',title='Match',render=function(ctx) {expression} end}}")
    }

    #[test]
    fn events_are_isolated_and_render_reads_updated_state() {
        let data = Inputs {
            tick: 23,
            track: "Игра".into(),
            playing: true,
            ..Default::default()
        };
        let mut state = State::new();
        let initial = run(MOD, &data, &mut state, None).unwrap();
        assert!(state.is_empty());
        assert_eq!((initial.width, initial.height), (300, 420));
        assert!(
            matches!(&initial.components[4],Component::Button { action, .. } if action=="event:win")
        );
        assert!(matches!(
            &initial.components[6],
            Component::Toggle { default: true, .. }
        ));
        assert!(run(MOD, &data, &mut state, Some(("@test", 0))).is_err());
        for value in [1, 2] {
            run(MOD, &data, &mut state, Some(("win", value))).unwrap();
        }
        let frame = run(MOD, &data, &mut state, Some(("tick", 1))).unwrap();
        assert_eq!(state["wins"], 3);
        assert_eq!(state["elapsed"], 23);
        assert!(matches!(&frame.components[0],Component::Text { text } if text=="Игра 3"));
        run(MOD, &data, &mut state, Some(("@test", 0))).unwrap();
        let action = body("return {ui.action('Play','play_pause')}");
        run(&action, &data, &mut state, None).unwrap();
    }

    #[test]
    fn only_explicit_capabilities_and_text_are_available() {
        let script = body(
            r#"
            assert(_G==nil and os==nil and io==nil and debug==nil and package==nil)
            assert(load==nil and dofile==nil and loadfile==nil and require==nil)
            assert(pcall==nil and xpcall==nil and coroutine==nil and collectgarbage==nil)
            assert(string==nil and getmetatable==nil and setmetatable==nil and math.random==nil)
            assert(math.min(1,2)==1 and math.max(1,2)==2 and math.abs(-1)==1)
            assert(math.ceil(0.5)==1 and math.floor(0.5)==0)
            assert(type(tonumber('2'))=='number' and type(pairs)=='function' and type(ipairs)=='function')
            return {ui.clock()}
        "#,
        );
        let input = Inputs::default();
        let mut state = State::new();
        run(&script, &input, &mut state, None).unwrap();
        for source in [
            "\x1bLua",
            "return ('a'):rep(2)",
            "return {api=1,id='bad',title='Bad',extra=true,render=function() return {ui.clock()} end}",
        ] {
            assert!(run(source, &input, &mut state, None).is_err());
        }
        assert!(run(&" ".repeat(MAX_SOURCE + 1), &input, &mut state, None).is_err());
    }

    #[test]
    fn failures_never_commit_partial_state() {
        let mut state = State::from([("wins".into(), 3)]);
        for expr in [
            "ctx.state.wins=4 return {ui.action('bad','run')}",
            "ctx.state.wins=5 assert(false,'failed')",
            "ctx.state.wins=1000000 return {ui.clock()}",
            "ctx.state.wins=0.1 return {ui.clock()}",
            "ctx.state.loop=ctx.state return {ui.clock()}",
            "ctx.state['bad key']=1 return {ui.clock()}",
            "for i=1,33 do ctx.state['k'..i]=i end return {ui.clock()}",
            "local t={} t[1]=t return t",
            "return {ui.clock(),[3]=ui.clock()}",
            "return {ui.button('bad','tick')}",
            "return {ui.action('bad','event:test')}",
            "return {ui.text('a','b')}",
        ] {
            assert!(
                run(&body(expr), &Inputs::default(), &mut state, None).is_err(),
                "{expr}"
            );
            assert_eq!(state, State::from([("wins".into(), 3)]));
        }
    }

    #[test]
    fn stops_nontermination_and_excessive_allocations() {
        let mut state = State::new();
        for script in [
            "while true do end".to_owned(),
            body("ctx.state.foo=1 while true do end"),
        ] {
            let err = run(&script, &Inputs::default(), &mut state, None).unwrap_err();
            assert!(err.contains("50000"), "{err}");
        }
        let script =
            body("ctx.state.foo=1 local x='xxxxxxxx' for i=1,22 do x=x..x end return {ui.clock()}");
        let err = run(&script, &Inputs::default(), &mut state, None).unwrap_err();
        assert!(err.contains("памяти"), "{err}");
        assert!(state.is_empty());
    }
}

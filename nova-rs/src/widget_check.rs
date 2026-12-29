//! Console-free widget verification. Run before the tray, audio and profile startup.
use crate::{
    native::Deck,
    widget_kit::{self, Mod},
    widget_lua::{self, State},
    widget_spec::{Component, Widget},
    widget_view,
};
use eframe::egui::{
    CentralPanel, Context, Frame, RawInput, Rect, Shape, ViewportId, epaint, pos2, vec2,
};
use std::{
    io::{self, Write},
    path::Path,
    sync::Arc,
};

const SCALES: [f32; 3] = [1., 1.25, 1.5];

fn render(ctx: &Context, spec: &Widget, r: Rect, scale: f32) -> Result<(), &'static str> {
    let mut deck = Deck::default();
    deck.ac = super::BLUE;
    deck.plate = super::CARD;
    deck.ink = super::INK;
    deck.base = super::BG;
    let screen = r.expand(16.);
    let mut input = RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    input
        .viewports
        .get_mut(&ViewportId::ROOT)
        .unwrap()
        .native_pixels_per_point = Some(scale);
    let out = ctx.run(input, |c| {
        CentralPanel::default().frame(Frame::NONE).show(c, |ui| {
            ui.set_clip_rect(r);
            widget_view::draw(ui, r, None, &mut deck, spec);
        });
    });
    if (out.pixels_per_point - scale).abs() > 0.001 {
        return Err("Масштаб отрисовки не совпал с запрошенным");
    }
    if !out.shapes.iter().any(|s| matches!(s.shape, Shape::Text(_))) {
        return Err("Не удалось нарисовать текст виджета");
    }
    // Text and scrollable rows may extend outside their clip. Validate the actual
    // scissor rectangles and final triangle data rather than rejecting long strings.
    let mut visible = false;
    for job in ctx.tessellate(out.shapes, out.pixels_per_point) {
        let clip = job.clip_rect;
        if !clip.is_finite() || !clip.is_positive() || !r.expand(1. / scale).contains_rect(clip) {
            return Err("Область отрисовки выходит за рамки виджета");
        }
        let epaint::Primitive::Mesh(mesh) = job.primitive else {
            return Err("Неподдерживаемая графическая команда");
        };
        if !mesh.is_valid()
            || mesh.indices.len() % 3 != 0
            || mesh
                .vertices
                .iter()
                .any(|v| !v.pos.is_finite() || !v.uv.is_finite())
        {
            return Err("Повреждённые индексы или координаты отрисовки");
        }
        visible |= !mesh.indices.is_empty() && mesh.calc_bounds().intersects(clip);
    }
    if !visible {
        return Err("Нет видимых элементов");
    }
    Ok(())
}

/// Produce one genuine change, including counters/sliders already at their maximum.
/// Native media and volume actions are intentionally outside this simulation.
fn interaction(c: &Component) -> Option<(&str, i32)> {
    match c {
        Component::Button { action, .. } => action.strip_prefix("event:").map(|key| (key, 1)),
        Component::Toggle { key, default, .. } => Some((key, i32::from(!*default))),
        Component::Slider { key, default, .. } => Some((
            key,
            if *default == 100 {
                99
            } else {
                i32::from(*default) + 1
            },
        )),
        Component::Counter {
            key, default, step, ..
        } => {
            let value = if *default == 999_999 {
                default - step
            } else {
                (default + step).min(999_999)
            };
            Some((key, value))
        }
        _ => None,
    }
}

pub(crate) fn exercise(m: &Mod, errors: &mut Vec<String>) {
    let mut run = |tick, state: &mut State, event: (&str, i32)| {
        let data = widget_view::inputs(None, tick);
        let result = widget_lua::run(&m.source, &data, state, Some(event));
        let why = match result {
            Ok(w) if w.id == m.initial.id => return true,
            Ok(w) => format!("изменён id на {}", w.id),
            Err(message) => message,
        };
        errors.push(format!("{} · {} ({}) · {why}", m.initial.id, event.0, tick));
        false
    };

    // Ticks form a sequence. Each control and the author's tests start in isolation.
    let mut state = State::default();
    for tick in 1..=3 {
        if !run(tick, &mut state, ("tick", 1)) {
            break;
        }
    }
    for c in &m.initial.components {
        if let Some((key, value)) = interaction(c) {
            let mut state = State::default();
            if !matches!(c, Component::Button { .. }) {
                state.insert(key.to_owned(), value);
            }
            run(0, &mut state, (key, value));
        }
    }
    run(0, &mut State::default(), ("@test", 0));
}

pub fn verify(mods: &[Arc<Mod>]) -> Result<usize, Vec<String>> {
    if mods.is_empty() {
        return Err(vec!["В папке нет модов *.nova.lua".into()]);
    }
    let ctx = Context::default();
    super::setup(&ctx);
    let mut errors = Vec::new();
    let mut frames = 0;
    for m in mods {
        exercise(m, &mut errors);
        let w = &m.initial;
        for scale in SCALES {
            for (width, height) in [(128, 128), (w.width, w.height), (640, 640)] {
                let r = Rect::from_min_size(pos2(16., 16.), vec2(width.into(), height.into()));
                match render(&ctx, w, r, scale) {
                    Ok(()) => frames += 1,
                    Err(reason) => errors.push(format!(
                        "{} · {width}×{height} · {}% — {reason}",
                        w.id,
                        scale * 100.
                    )),
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(frames)
    } else {
        errors.push(format!(
            "Успешных проверок отрисовки — {frames} из {}",
            mods.len() * SCALES.len() * 3
        ));
        Err(errors)
    }
}

fn check(args: &[String], out: &mut impl Write) -> Result<(), Vec<String>> {
    let [path] = args else {
        return Err(vec![
            "Укажите один файл или папку после --check-widgets".into(),
        ]);
    };
    let (mods, mut errors) = widget_kit::load(Path::new(path));
    if mods.is_empty() && !errors.is_empty() {
        return Err(errors);
    }
    let frames = match verify(&mods) {
        Ok(n) => n,
        Err(failures) => {
            errors.extend(failures);
            return Err(errors);
        }
    };
    for m in &mods {
        let w = &m.initial;
        let _ = writeln!(
            out,
            "OK · {} · {}×{} · {} · Lua и отрисовка",
            w.id, w.width, w.height, w.title
        );
    }
    if !errors.is_empty() {
        errors.push(format!(
            "Проверено исправных модов — {}. Проверок отрисовки — {frames}",
            mods.len()
        ));
        return Err(errors);
    }
    let _ = writeln!(
        out,
        "NOVA_WIDGETS_OK · Виджетов {} · Проверок отрисовки {frames}",
        mods.len()
    );
    Ok(())
}

pub fn run(args: &[String]) -> i32 {
    match check(args, &mut io::stdout().lock()) {
        Ok(()) => 0,
        Err(errors) => {
            let mut err = io::stderr().lock();
            for msg in errors {
                let _ = writeln!(err, "Ошибка · {msg}");
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(source: &str) -> Arc<Mod> {
        Arc::new(Mod::parse(source.to_owned()).unwrap())
    }

    #[test]
    fn renders_all_scales_and_sizes_for_example_directory() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/examples");
        let (mods, errors) = widget_kit::load(&dir);
        assert!(errors.is_empty(), "{errors:?}");
        let mut out = vec![];
        check(&[dir.to_string_lossy().into()], &mut out).unwrap();
        let report = String::from_utf8(out).unwrap();
        assert!(report.contains("NOVA_WIDGETS_OK"));
        assert!(report.trim_end().ends_with(&format!(" {}", mods.len() * 9)));
        for m in mods {
            assert!(report.contains(&m.initial.id));
        }
    }

    #[test]
    fn repeated_counters_and_long_text_are_scrollable_on_smallest_card() {
        let mut source = format!(
            "return {{api=1,id='tiny',title='Test',render=function(ctx) return {{ui.text('{}')",
            "{artist} ".repeat(17)
        );
        for i in 1..8 {
            source.push_str(&format!(
                ",ui.counter('{}','count-{i}',-999999,50)",
                "П".repeat(32)
            ));
        }
        source.push_str("} end}");
        let m = example(&source);
        assert!(widget_view::scrolls(
            &m.initial,
            Rect::from_min_size(pos2(0., 0.), vec2(128., 128.))
        ));
        assert_eq!(verify(&[m]).unwrap(), 9);
    }

    #[test]
    fn tick_state_is_shared_but_controls_and_author_tests_are_isolated() {
        let m = example(
            r#"
            return {api = 1, id = "controls", title = "Controls",
              render = function(ctx)
                return {ui.button("Win","win"), ui.toggle("Ready","ready",true),
                        ui.counter("Score","score",999999,2), ui.slider("Target","target",100),
                        ui.action("Mute","mute")}
              end,
              on_tick = function(ctx)
                assert((ctx.state.count or 0) + 1 == ctx.tick)
                ctx.state.count = ctx.tick
              end,
              on_event = function(ctx,key,value)
                assert(ctx.state.count == nil and ctx.state.called == nil)
                ctx.state.called = 1
                if key == "win" then
                  assert(ctx.state.win == nil and value == 1)
                else
                  local values = {ready = 0,score = 999997,target = 99}
                  assert(ctx.state[key] == value and value == values[key])
                end
              end,
              test = function(ctx)
                assert(ctx.state.count == nil and ctx.state.called == nil)
              end}
        "#,
        );
        assert_eq!(verify(&[m]).unwrap(), 9);
    }

    #[test]
    fn failed_author_assertion_and_broken_event_are_reported() {
        let m = example(
            r#"
            return {api=1,id="broken",title="Broken",
              render=function(ctx) return {ui.button("Go","go")} end,
              on_event=function(ctx,key,value) assert(key ~= "go", "event failed") end,
              test=function(ctx) assert(false, "author failed") end}
        "#,
        );
        let errors = verify(&[m]).unwrap_err().join("\n");
        assert!(
            errors.contains("broken · go") && errors.contains("event failed"),
            "{errors}"
        );
        assert!(
            errors.contains("broken · @test") && errors.contains("author failed"),
            "{errors}"
        );
    }

    #[test]
    fn invalid_arguments_never_report_success() {
        let mut out = vec![];
        assert!(check(&[], &mut out).is_err());
        assert!(check(&["missing".into(), "extra".into()], &mut out).is_err());
        assert!(verify(&[]).is_err());
        assert!(out.is_empty());
    }
}

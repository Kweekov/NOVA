//! Public screenshots of the actual native widgets. Only synthetic session data,
//! bundled illustrations and locally drawn geometric marks enter these frames.
//! Invoke with --gpu-demo from a dedicated capture directory in preview mode.
use super::*;
use native::Deck;
use serde_json::json;

const SCENES: [(&str, &str); 16] = [
    ("overview", ""),
    ("hidden", ""),
    ("music", "queue"),
    ("mixer", "audio"),
    ("launcher", "launch"),
    ("settings", "settings"),
    ("games", "games"),
    ("widgets", ""),
    ("squares", ""),
    ("widget-kit", ""),
    ("widget-library", "kit"),
    ("widget-preview", "kit-detail"),
    ("workshop", "workshop"),
    ("workshop-detail", "workshop-detail"),
    ("pulse", ""),
    ("atelier", ""),
];

pub fn setup(n: &mut Nova, d: &mut Deck) {
    assert!(n.preview, "demo capture requires preview mode");
    n.qa = 0;
    n.waiting = false;
    n.start = Instant::now();
    n.p = Prefs::default();
    n.p.motion = false;
    n.p.island = false;
    n.p.updates = false;
    n.boot = false;
    n.page = Home;
    n.game = None;
    n.toast = None;
    n.cover = None;
    n.backdrop = None;
    n.icons.clear();
    n.items.clear();
    d.close();
    d.forms = Default::default();
    d.layout = Default::default();
    d.narrow = Default::default();
    d.panel_pos = None;
    d.shortcut = None;
    d.focus.clear();
    d.undo.clear();
    d.redo.clear();
    d.grid = false;
    d.snap = false;
    d.lock = false;
    d.step = 24;
    d.theme = 0;
    d.fold = false;
    d.game = "summit".into();
    d.toolbar = true;
    d.current = Some(0);
    // Display names only. No path is opened by the demo.
    d.files = ["Orbit", "Northbound", "Low Tide"].map(Into::into).to_vec();
    n.m = media::Snapshot {
        source: "NOVA".into(),
        title: "Orbit".into(),
        artist: "Pulse District".into(),
        duration: 210.,
        position: 72.,
        playing: true,
        can_toggle: true,
        can_seek: true,
        can_next: true,
        can_prev: true,
        cover_id: 1,
        ..Default::default()
    };
    let channels = [
        ("nova", "Музыка", 0.58, 0.11),
        ("discord", "Discord", 0.72, 0.0),
        ("summit", "Игра", 0.86, 0.045),
    ];
    n.s = audio::Snapshot {
        master: 0.72,
        peak: 0.19,
        gain: 1.,
        device: "Наушники".into(),
        device_id: "demo".into(),
        outputs: vec![
            audio::Output {
                id: "demo".into(),
                name: "Наушники".into(),
            },
            audio::Output {
                id: "studio".into(),
                name: "Колонки".into(),
            },
        ],
        apps: channels
            .into_iter()
            .map(|(key, name, volume, peak)| audio::Channel {
                key: format!("demo|{key}"),
                name: name.into(),
                app: key.into(),
                volume,
                peak,
                device: "Наушники".into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    n.p.sound.enabled = true;
    n.p.sound.target = "nova".into();
    n.p.sound.percent = 25;
    for (name, levels) in [
        ("Обычный", [0.58, 0.72, 0.86]),
        ("Игры", [0.27, 0.85, 0.94]),
        ("Музыка", [0.84, 0.42, 0.21]),
    ] {
        let mix =
            n.s.apps
                .iter()
                .zip(levels)
                .map(|(a, volume)| {
                    (
                        a.key.clone(),
                        prefs::Level {
                            volume,
                            muted: false,
                        },
                    )
                })
                .collect();
        n.p.sound.profiles.insert(name.into(), mix);
    }
    n.p.game_rules.insert(
        "summit".into(),
        prefs::Rule {
            profile: "Игры".into(),
            ..Default::default()
        },
    );
    n.series = (0..38)
        .map(|i| {
            let t = i as f32;
            [
                (15. + 8. * (t / 3.).sin() + (t % 4.)).round() as i32,
                (29. + 10. * (t / 6.).cos() + (t % 7.)).round() as i32,
                (46. + 0.7 * (t / 3.).cos()).round() as i32,
            ]
        })
        .collect();
    for (key, name) in [
        ("summit", "Summit"),
        ("relay", "Relay"),
        ("pulse", "Pulse"),
        ("lumen", "Lumen"),
        ("atlas", "Atlas"),
    ] {
        let id = format!("demo:{key}");
        n.items.push(Entry {
            id: id.clone(),
            identity: id.clone(),
            path: id.clone(),
            key: key.into(),
            name: name.into(),
            game: key == "summit",
            ..Default::default()
        });
        n.p.pins.push(id);
    }
}
// Procedural demo app emblems avoid referencing installed applications.
fn emblem(i: usize) -> ColorImage {
    let hues = [
        (245, 128, 88),
        (104, 114, 252),
        (240, 69, 137),
        (28, 175, 158),
        (73, 155, 251),
    ];
    let (a, b, c) = hues[i];
    let mut px = ColorImage::filled([80, 80], Color32::TRANSPARENT);
    for y in 0..80 {
        for x in 0..80 {
            let u = (x as f32 - 39.5) / 40.;
            let v = (y as f32 - 39.5) / 40.;
            let l = 0.93 - 0.18 * v - 0.1 * u;
            let col = |k: u8| (k as f32 * l).clamp(0., 255.) as u8;
            let r = (u * u + v * v).sqrt();
            let fg = match i {
                0 => {
                    v <= 0.45
                        && ((u + 0.12).abs() * 1.46 - 0.58 < v
                            || (u - 0.29).abs() * 1.45 - 0.26 < v)
                        && ((u + 0.12).abs() * 1.46 - 0.18 > v
                            || (u - 0.29).abs() * 1.45 + 0.09 > v)
                }
                1 => (r < 0.56 && (v < 0.34 || u < -0.19)) && !(v.abs() < 0.07 && u.abs() < 0.28),
                2 => {
                    u.abs() < 0.53 && (u * 5.).round() % 2. == 0. && v.abs() < 0.51 - 0.72 * u.abs()
                }
                3 => (r > 0.38 && r < 0.50) || r < 0.18,
                _ => {
                    r < 0.56
                        && (r > 0.47
                            || v.abs() < 0.045
                            || ((u * u * 3. + v * v).sqrt() - 0.52).abs() < 0.056)
                }
            };
            px[(x, y)] = if fg {
                Color32::WHITE
            } else {
                rgb(col(a), col(b), col(c))
            };
        }
    }
    px
}

fn scene(n: &mut Nova, d: &mut Deck) {
    let (name, page) = SCENES[n.qa];
    d.close();
    d.layout = Default::default();
    d.panel_pos = None;
    d.toolbar = matches!(name, "overview" | "widgets" | "squares");
    d.current = Some(0);
    if !page.is_empty() {
        // Leave an unobstructed column to the right of the dashboard.
        d.layout = serde_json::from_value(json!({"poses":{
            "player":{"x":40,"y":122,"w":521,"h":591},
            "launch":{"x":577,"y":122,"w":408,"h":133},
            "game":{"x":577,"y":271,"w":408,"h":150},
            "profiles":{"x":577,"y":437,"w":408,"h":128},
            "system":{"x":577,"y":581,"w":408,"h":132}
        }}))
        .expect("fixed demo layout");
        d.panel_pos = Some([1024., 162.]);
        d.open(page);
    }
    if name == "pulse" {
        n.mod_ui
            .example("player", include_str!("../../qa/fixtures/pulse.json"));
        n.mod_ui
            .example("ext:series", include_str!("../../qa/fixtures/series.json"));
        d.layout=serde_json::from_value(json!({"poses":{"player":{"x":270,"y":148,"w":386,"h":580},"game":{"x":674,"y":148,"w":370,"h":176},"kit0":{"x":674,"y":342,"w":370,"h":190},"system":{"x":674,"y":550,"w":370,"h":178}},"widgets":{"kit0":"ext:series"},"hidden":["launch","profiles"]})).unwrap();
    }
    if name == "atelier" {
        n.mod_ui.views.clear();
        n.mod_ui
            .example("shell", include_str!("../../qa/fixtures/atelier.json"));
    }
    if page.starts_with("workshop") {
        if page == "workshop-detail" {
            d.stack.push("workshop".into());
        }
    }
    if name == "widget-kit" {
        d.toolbar = true;
        d.layout=serde_json::from_value(json!({
            "hidden":["launch","system"],
            "widgets":{"kit0":"nova-match","kit1":"nova-local-time","kit2":"nova-performance","kit3":"nova-practice"},
            "poses":{
                "player":{"x":133,"y":100,"w":514,"h":632},
                "game":{"x":663,"y":100,"w":314,"h":174},
                "kit0":{"x":663,"y":290,"w":314,"h":248},
                "kit1":{"x":663,"y":554,"w":314,"h":178},
                "kit2":{"x":993,"y":100,"w":314,"h":218},
                "kit3":{"x":993,"y":334,"w":314,"h":244},
                "profiles":{"x":993,"y":594,"w":314,"h":138}
            }
        })).unwrap();
        d.widget_values=serde_json::from_value(json!({"nova-match":{"us":9,"them":6},"nova-practice":{"running":1,"difficulty":70,"elapsed":13,"rounds":7}})).unwrap();
    }
    if page == "kit-detail" {
        d.kit.selected = "nova-match".into();
        d.stack.push("kit".into());
    }
    if name == "widgets" {
        d.layout_action("spread", "")
    }
    if name == "squares" {
        d.layout_action("squares", "")
    }
    if name == "mixer" {
        n.s.ducking = true;
        n.s.gain = 0.25;
        n.s.apps[1].peak = 0.35;
    } else {
        n.s.ducking = false;
        n.s.gain = 1.;
        n.s.apps[1].peak = 0.;
    }
    n.m.position = 72. + n.qa as f64 * 2.;
    n.start = Instant::now();
}
fn background(c: &Context) {
    let r = c.content_rect();
    let mut mesh = Mesh::default();
    for y in 0..=32 {
        for x in 0..=48 {
            let u = x as f32 / 48.;
            let v = y as f32 / 32.;
            let a = (-((u - 0.29).powi(2) * 6. + (v - 0.1).powi(2) * 4.)).exp();
            let b = (-((u - 1.).powi(2) * 5. + (v - 1.).powi(2) * 3.)).exp();
            let col = rgb(
                (20. + 82. * a + 46. * b) as u8,
                (16. + 35. * a + 17. * b) as u8,
                (23. + 28. * a + 31. * b) as u8,
            );
            mesh.colored_vertex(r.min + r.size() * vec2(u, v), col);
            if x > 0 && y > 0 {
                let p = y * 49 + x;
                mesh.add_triangle(p - 50, p - 49, p);
                mesh.add_triangle(p, p - 1, p - 50);
            }
        }
    }
    c.layer_painter(LayerId::background())
        .add(Shape::mesh(mesh));
}

pub fn frame(n: &mut Nova, d: &mut Deck, c: &Context) {
    assert!(n.preview);
    if n.qa >= SCENES.len() {
        n.quit = true;
        return;
    }
    if n.icons.is_empty() {
        for (i, e) in n.items.iter().enumerate() {
            let tex = c.load_texture(e.id.clone(), emblem(i), TextureOptions::LINEAR);
            n.icons.insert(e.path.clone(), Some(tex));
        }
        scene(n, d);
    }
    if n.waiting {
        if let Some(img) = c.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        }) {
            let bytes = img
                .pixels
                .iter()
                .flat_map(|p| p.to_srgba_unmultiplied())
                .collect::<Vec<_>>();
            let name = format!("{}.png", SCENES[n.qa].0);
            let output =
                ::image::RgbaImage::from_raw(img.width() as u32, img.height() as u32, bytes)
                    .expect("RGBA frame");
            let png = if output.dimensions() == (1440, 900) {
                output
            } else {
                ::image::imageops::resize(
                    &output,
                    1440,
                    900,
                    ::image::imageops::FilterType::Lanczos3,
                )
            };
            png.save(&name).expect("write PNG screenshot");
            n.waiting = false;
            n.qa += 1;
            if n.qa == SCENES.len() {
                n.quit = true;
                return;
            }
            scene(n, d);
        } else if n.start.elapsed().as_secs() > 8 {
            n.quit = true;
            return;
        }
    } else if n.start.elapsed() >= Duration::from_millis(330) {
        c.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()));
        n.waiting = true;
    }
    background(c);
    c.request_repaint_after(Duration::from_millis(25));
}

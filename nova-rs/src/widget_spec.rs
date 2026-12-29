//! Strict internal render tree shared by the Lua bridge, renderer and tests.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MAX_BYTES: usize = 32 * 1024;
const ICONS: &[&str] = &[
    "grid", "clock", "game", "sound", "star", "heart", "system", "music",
];
const SOURCES: &[&str] = &["cpu", "gpu", "ram", "volume", "peak"];
const FIELDS: &[&str] = &[
    "time", "date", "track", "artist", "cpu", "gpu", "ram", "volume",
];
const ACTIONS: &[&str] = &[
    "play_pause",
    "next",
    "previous",
    "mute",
    "open_mixer",
    "open_music",
    "open_games",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Widget {
    pub version: u32,
    pub id: String,
    pub title: String,
    #[serde(default = "icon")]
    pub icon: String,
    #[serde(default = "width")]
    pub width: u16,
    #[serde(default = "height")]
    pub height: u16,
    pub components: Vec<Component>,
}

fn icon() -> String {
    "grid".into()
}
fn width() -> u16 {
    280
}
fn height() -> u16 {
    200
}
fn step() -> i32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Component {
    Text {
        text: String,
    },
    Clock {
        #[serde(default)]
        seconds: bool,
    },
    Metric {
        source: String,
        label: String,
    },
    Progress {
        source: String,
        label: String,
    },
    Button {
        label: String,
        action: String,
    },
    Toggle {
        key: String,
        label: String,
        #[serde(default)]
        default: bool,
    },
    Counter {
        key: String,
        label: String,
        #[serde(default)]
        default: i32,
        #[serde(default = "step")]
        step: i32,
    },
    Slider {
        key: String,
        label: String,
        #[serde(default)]
        default: u8,
    },
}

fn identifier(s: &str) -> bool {
    s.len() <= 40
        && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn display_text(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}

fn template(mut s: &str, keys: &BTreeMap<&str, bool>) -> bool {
    while let Some((before, rest)) = s.split_once('{') {
        let Some((key, after)) = rest.split_once('}') else {
            return false;
        };
        if before.contains('}') || !(FIELDS.contains(&key) || keys.contains_key(key)) {
            return false;
        }
        s = after;
    }
    !s.contains('}')
}

impl Widget {
    fn validate(&self) -> Result<(), String> {
        use Component::*;
        if self.version != 1 {
            return Err("Для поля version поддерживается только число 1".into());
        }
        if !identifier(&self.id) {
            return Err("Поле id должно содержать до 40 знаков в формате my-widget".into());
        }
        if self.id.starts_with("nova-") {
            return Err("Префикс nova- в поле id зарезервирован для встроенных виджетов".into());
        }
        if !display_text(&self.title, 48) {
            return Err("Нужен заголовок title от 1 до 48 знаков без переводов строк".into());
        }
        if !ICONS.contains(&self.icon.as_str()) {
            return Err(format!(
                "Для icon выберите один из вариантов — {}",
                ICONS.join(", ")
            ));
        }
        if !(128..=640).contains(&self.width) || !(128..=640).contains(&self.height) {
            return Err("Значения width и height должны быть от 128 до 640".into());
        }
        if !(1..=8).contains(&self.components.len()) {
            return Err("В списке components должно быть от 1 до 8 элементов".into());
        }

        // Resolve local state before references. A progress bar may precede its slider.
        let mut keys = BTreeMap::new();
        for (i, c) in self.components.iter().enumerate() {
            let (Toggle { key, .. } | Counter { key, .. } | Slider { key, .. }) = c else {
                continue;
            };
            let k = key.as_str();
            if k == "tick" || !identifier(k) || FIELDS.contains(&k) || SOURCES.contains(&k) {
                return Err(format!(
                    "components[{i}].key — нужен свободный ключ вида my-key до 40 знаков"
                ));
            }
            if keys.insert(k, matches!(c, Slider { .. })).is_some() {
                return Err(format!("components[{i}].key — ключ {k} уже занят"));
            }
        }
        for (i, c) in self.components.iter().enumerate() {
            let label = match c {
                Text { text } => {
                    if !display_text(text, 160) || !template(text, &keys) {
                        return Err(format!(
                            "components[{i}].text — проверьте длину (1–160), скобки и имена переменных"
                        ));
                    }
                    continue;
                }
                Clock { .. } => continue,
                Metric { source, label } | Progress { source, label } => {
                    if !SOURCES.contains(&source.as_str())
                        && keys.get(source.as_str()) != Some(&true)
                    {
                        return Err(format!(
                            "components[{i}].source — нужен системный показатель или ключ ползунка"
                        ));
                    }
                    label
                }
                Button { label, action } => {
                    if !ACTIONS.contains(&action.as_str())
                        && !action
                            .strip_prefix("event:")
                            .is_some_and(|key| identifier(key) && key != "tick")
                    {
                        return Err(format!(
                            "components[{i}].action — выберите действие из списка {}",
                            ACTIONS.join(", ")
                        ));
                    }
                    label
                }
                Slider { label, default, .. } => {
                    if *default > 100 {
                        return Err(format!(
                            "components[{i}].default — задайте значение от 0 до 100"
                        ));
                    }
                    label
                }
                Counter {
                    label,
                    default,
                    step,
                    ..
                } => {
                    if !(-999_999..=999_999).contains(default) || !(1..=9999).contains(step) {
                        return Err(format!(
                            "components[{i}] — задайте default от −999999 до 999999 и step от 1 до 9999"
                        ));
                    }
                    label
                }
                Toggle { label, .. } => label,
            };
            if !display_text(label, 32) {
                return Err(format!(
                    "components[{i}].label — нужна подпись от 1 до 32 знаков без переводов строк"
                ));
            }
        }
        Ok(())
    }
}

pub fn parse(bytes: &[u8]) -> Result<Widget, String> {
    if bytes.len() > MAX_BYTES {
        return Err("Размер файла превышает 32 КиБ".into());
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return Err("Ожидался объект JSON в кодировке UTF-8".into());
    }
    let widget: Widget = serde_json::from_slice(bytes).map_err(|e| {
        let detail: String = e
            .to_string()
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        format!(
            "Ошибка JSON в строке {}, столбце {} — {detail}",
            e.line(),
            e.column()
        )
    })?;
    widget.validate()?;
    Ok(widget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn spec(components: Value) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "version": 1, "id": "test-kit", "title": "Сессия",
            "components": components
        }))
        .unwrap()
    }

    #[test]
    fn defaults_roundtrip_and_forward_references() {
        let data = spec(json!([
            {"type":"clock"},
            {"type":"text","text":"{time} {wins} {volume} {mic} {load}"},
            {"type":"progress","label":"Нагрузка","source":"load"},
            {"type":"metric","label":"Сигнал","source":"peak"},
            {"type":"slider","label":"Цель","key":"load"},
            {"type":"toggle","label":"Микрофон","key":"mic"},
            {"type":"counter","label":"Победы","key":"wins"},
            {"type":"button","label":"Микшер","action":"open_mixer"}
        ]));
        let w = parse(&[&[0xef, 0xbb, 0xbf][..], &data].concat()).unwrap();
        assert_eq!((w.width, w.height, w.icon.as_str()), (280, 200, "grid"));
        assert!(matches!(
            w.components[0],
            Component::Clock { seconds: false }
        ));
        assert!(matches!(
            w.components[6],
            Component::Counter {
                default: 0,
                step: 1,
                ..
            }
        ));
        assert_eq!(
            parse(&serde_json::to_vec(&w).unwrap())
                .unwrap()
                .components
                .len(),
            8
        );
    }

    #[test]
    fn denies_unsupported_instructions_and_broken_state() {
        for invalid in [
            json!([]),
            json!([{"type":"button","label":"Run","action":"exec"}]),
            json!([{"type":"clock","script":"anything"}]),
            json!([{"type":"html","text":"hi"}]),
            json!([{"type":"slider","label":"A","key":"a","default":101}]),
            json!([{"type":"counter","label":"A","key":"a","step":0}]),
            json!([{"type":"toggle","label":"A","key":"cpu"}]),
            json!([{"type":"toggle","label":"A","key":"bad--key"}]),
            json!([{"type":"toggle","label":"A","key":"same"},{"type":"slider","label":"B","key":"same"}]),
            json!([{"type":"metric","label":"A","source":"a"},{"type":"toggle","label":"B","key":"a"}]),
            json!([{"type":"progress","label":"A","source":"unknown"}]),
            json!([{"type":"text","text":"{}"}]),
            json!([{"type":"text","text":"{{time}}"}]),
            json!([{"type":"text","text":"{cpu}}"}]),
            json!([{"type":"text","text":"{missing}"}]),
        ] {
            assert!(parse(&spec(invalid.clone())).is_err(), "{invalid}");
        }
    }

    #[test]
    fn rejects_invalid_root_and_enforces_limits() {
        let bytes = spec(json!([{"type":"clock"}]));
        let original: Value = serde_json::from_slice(&bytes).unwrap();
        for (field, invalid) in [
            ("version", json!(2)),
            ("id", json!("../../other")),
            ("id", json!("nova-system")),
            ("title", json!("  ")),
            ("icon", json!("url")),
            ("width", json!(127)),
            ("height", json!(641)),
            ("commands", json!([])),
            ("components", json!(vec![json!({"type":"clock"}); 9])),
        ] {
            let mut changed = original.clone();
            changed[field] = invalid;
            assert!(
                parse(&serde_json::to_vec(&changed).unwrap()).is_err(),
                "{field}"
            );
        }
        let mut padded = bytes;
        padded.resize(MAX_BYTES, b' ');
        assert!(parse(&padded).is_ok());
        padded.push(b' ');
        assert!(parse(&padded).is_err());
    }
}

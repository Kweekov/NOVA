//! A player and a complete dashboard sharing transport controls.
use crate::protocol::{Mod, buttons, command, label, shortened, text};
use serde_json::{Value, json};

pub struct Deck {
    shell: bool,
    stats: bool,
    state: Value,
    recap: Option<String>,
}

fn seconds(value: &Value) -> u64 {
    value.as_f64().unwrap_or(0.).clamp(0., 31_536_000.) as u64
}

fn stamp(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn percent(value: &Value) -> u64 {
    value.as_f64().unwrap_or(0.).clamp(0., 100.).round() as u64
}

impl Deck {
    pub fn new(shell: bool) -> Self {
        Self {
            shell,
            stats: false,
            state: Value::Null,
            recap: None,
        }
    }

    fn player(&self, rows: &mut Vec<Value>) {
        let s = &self.state;
        let title = shortened(
            text(s, "track", "Музыка на паузе"),
            if self.shell { 34 } else { 22 },
        );
        let artist = shortened(text(s, "artist", "Медиаплеер Windows"), 36);
        let duration = seconds(&s["duration"]);
        let position = seconds(&s["position"]).min(duration);
        rows.push(label("heading", &title));
        rows.push(label("text", &artist));
        if duration > 0 {
            rows.push(json!({
                "type":"slider", "key":"seek",
                "label":format!("{} / {}", stamp(position), stamp(duration)),
                "value": (position * 100 + duration / 2) / duration
            }));
        }
        let play = if s["playing"] == true {
            "Пауза"
        } else {
            "Играть"
        };
        rows.push(buttons(&[
            ("prev", "Назад"),
            ("play", play),
            ("next", "Далее"),
        ]));
    }

    fn view(&self) -> Value {
        let mut rows = Vec::new();
        let s = &self.state;
        if self.shell {
            let time = shortened(text(s, "time", "—"), 8);
            rows.push(label("clock", &time));
        }
        if self.stats {
            let game = text(s, "game", "");
            let status = if game.is_empty() {
                self.recap.clone().unwrap_or_else(|| "Система".into())
            } else {
                format!("В игре · {}", shortened(game, 24))
            };
            rows.push(label("heading", &status));
            for (key, name) in [
                ("cpu", "Процессор"),
                ("gpu", "Видеокарта"),
                ("ram", "Память"),
            ] {
                match s[key].as_f64() {
                    Some(n) if n >= 0. => {
                        rows.push(json!({"type":"progress","label":name,"value":percent(&s[key])}))
                    }
                    _ => rows.push(label("text", &format!("{name} · нет данных"))),
                }
            }
        } else {
            self.player(&mut rows);
        }
        rows.push(json!({"type":"slider","key":"volume","label":"Громкость","value":percent(&s["volume"])}));
        if self.shell {
            rows.push(buttons(&[
                (
                    "tab",
                    if self.stats {
                        "Музыка"
                    } else {
                        "Система"
                    },
                ),
                ("mixer", "Микшер"),
                ("settings", "Настройки"),
            ]));
            rows.push(buttons(&[
                ("workshop", "Workshop"),
                ("restore", "Вернуть NOVA"),
            ]));
        }
        json!({
            "type":"view",
            "title": if self.shell { "Atelier" } else { "Pulse" },
            "accent": if self.shell { "#A8D8FF" } else { "#A8E8D1" },
            "rows":rows
        })
    }
}

impl Mod for Deck {
    fn handle(&mut self, event: &Value) -> Vec<Value> {
        match text(event, "type", "") {
            "init" => (),
            "state" => self.state = event.clone(),
            "event" if self.shell && event["topic"] == "recap" && event["from"] == "recap" => {
                self.recap = event["data"]["summary"].as_str().map(|s| shortened(s, 34));
            }
            "click" => {
                let key = text(event, "key", "");
                let value = &event["value"];
                match key {
                    "prev" | "play" | "next" => return vec![command(key, Value::Null)],
                    "mixer" | "settings" | "workshop" | "restore" if self.shell => {
                        return vec![command(key, Value::Null)];
                    }
                    "volume" if value.is_number() => {
                        return vec![command(key, json!(percent(value)))];
                    }
                    "seek" if value.is_number() && seconds(&self.state["duration"]) > 0 => {
                        let duration = seconds(&self.state["duration"]);
                        return vec![command(key, json!((duration * percent(value) + 50) / 100))];
                    }
                    "tab" if self.shell => self.stats = !self.stats,
                    _ => return vec![],
                }
            }
            _ => return vec![],
        }
        vec![self.view()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_and_transport_use_seconds() {
        let mut deck = Deck::new(false);
        let seek = json!({"type":"click", "key":"seek", "value":40});
        assert!(deck.handle(&seek).is_empty());
        let view = deck.handle(
            &json!({"type":"state","playing":true,"track":"Эхо","duration":150,"position":60}),
        );
        assert_eq!(view[0]["rows"][2]["label"], "1:00 / 2:30");
        assert_eq!(view[0]["rows"][2]["value"], 40);
        assert_eq!(deck.handle(&seek)[0]["value"], 60);
        assert_eq!(
            deck.handle(&json!({"type":"click","key":"play"}))[0]["name"],
            "play"
        );
        assert!(
            deck.handle(&json!({"type":"click","key":"restore"}))
                .is_empty()
        );
        assert_eq!(
            deck.handle(&json!({"type":"click","key":"volume","value":900}))[0]["value"],
            100
        );
    }

    #[test]
    fn system_tab_receives_a_summary_only_from_recap() {
        let mut deck = Deck::new(true);
        let mut message =
            json!({"type":"event","topic":"recap","from":"other","data":{"summary":"Сессия 1"}});
        assert!(deck.handle(&message).is_empty());
        message["from"] = json!("recap");
        deck.handle(&message);
        let view = deck.handle(&json!({"type":"click","key":"tab"}));
        assert_eq!(view[0]["rows"][1]["text"], "Сессия 1");
        let data = deck.handle(&json!({"type":"state","gpu":-1,"ram":82}));
        assert_eq!(data[0]["rows"][3]["type"], "text");
        assert_eq!(data[0]["rows"][4]["value"], 82);
    }
}

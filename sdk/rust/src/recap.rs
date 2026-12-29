//! Purely local session summary. No accounts, sockets, files or game hooks.
use crate::protocol::{Mod, shortened, text};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Sessions {
    recent: VecDeque<String>,
}

impl Mod for Sessions {
    fn handle(&mut self, event: &Value) -> Vec<Value> {
        if event["type"] != "game.ended" {
            return vec![];
        }
        let session = &event["session"];
        if !session.is_number() && !session.as_str().is_some_and(|s| !s.trim().is_empty()) {
            return vec![];
        }
        let id = session.to_string();
        if id.len() > 256 || self.recent.contains(&id) {
            return vec![];
        }
        let Some(seconds) = event["seconds"].as_u64() else {
            return vec![];
        };
        self.recent.push_back(id);
        if self.recent.len() > 128 {
            self.recent.pop_front();
        }
        let name = shortened(text(event, "game", "Игра"), 38);
        let duration = if seconds >= 3600 {
            format!("{} ч {} мин", seconds / 3600, seconds % 3600 / 60)
        } else {
            format!("{} мин {} с", seconds / 60, seconds % 60)
        };
        let summary = format!("{name} · {duration}");
        vec![
            json!({"type":"notify","text":summary}),
            json!({"type":"publish","topic":"recap","data":{"summary":summary}}),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_or_missing_events_do_not_produce_notifications() {
        let mut app = Sessions::default();
        let mut e = json!({"type":"game.ended","game":"Summit","seconds":3694});
        assert!(app.handle(&e).is_empty());
        e["session"] = json!("test-1");
        let messages = app.handle(&e);
        assert_eq!(messages[0]["text"], "Summit · 1 ч 1 мин");
        assert_eq!(messages[0]["text"], messages[1]["data"]["summary"]);
        assert!(app.handle(&e).is_empty());
        e["session"] = json!(2);
        assert_eq!(app.handle(&e).len(), 2);
        e["type"] = json!("game.started");
        assert!(app.handle(&e).is_empty());
    }
}

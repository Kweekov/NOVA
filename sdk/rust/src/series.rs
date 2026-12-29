//! A scoreboard that survives restarts and only writes after a real edit.
use crate::protocol::{Mod, buttons, label};
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

#[derive(Default)]
pub struct Series {
    points: u8,
    file: Option<PathBuf>,
}

impl Series {
    pub fn load() -> Self {
        let file = std::env::var_os("NOVA_MOD_DATA")
            .filter(|s| !s.is_empty())
            .map(|s| PathBuf::from(s).join("points.txt"));
        let points = file
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| s.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .min(10);
        Self { points, file }
    }
}

impl Mod for Series {
    fn handle(&mut self, e: &Value) -> Vec<Value> {
        let mut result = Vec::new();
        if e["type"] == "click" {
            let before = self.points;
            match e["key"].as_str() {
                Some("plus") => self.points = (self.points + 1).min(10),
                Some("minus") => self.points = self.points.saturating_sub(1),
                Some("reset") => self.points = 0,
                _ => return result,
            }
            if self.points != before
                && let Some(path) = &self.file
            {
                let tmp = path.with_extension("new");
                if fs::write(&tmp, self.points.to_string())
                    .and_then(|()| fs::rename(tmp, path))
                    .is_err()
                {
                    result
                        .push(json!({"type":"notify","text":"Не удалось сохранить счёт на диск"}));
                }
            }
        } else if e["type"] != "init" {
            return result;
        }
        result.push(json!({"type":"view","title":"Десятка","accent":"#FFD294","rows":[
            label("heading",&format!("{} из 10",self.points)),
            {"type":"progress","label": if self.points == 10 {"Цель достигнута"} else {"Серия побед"}, "value":self.points*10},
            buttons(&[("minus","−1"), ("reset","Сброс"), ("plus","+1")]),
        ]}));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn score_stays_inside_the_goal() {
        let mut series = Series::default();
        for (key, goal) in [("minus", 0), ("plus", 10), ("reset", 0)] {
            for _ in 0..12 {
                series.handle(&json!({"type":"click","key":key}));
            }
            assert_eq!(series.points, goal);
        }
    }
}

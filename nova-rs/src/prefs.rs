use crate::audio::{Audio, Snapshot};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap as Map, fs, path::PathBuf};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "PascalCase")]
pub struct Level {
    pub volume: f32,
    pub muted: bool,
}
pub type Mix = Map<String, Level>;
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Duck {
    pub enabled: bool,
    pub trigger: String,
    pub target: String,
    pub more_triggers: Vec<String>,
    pub more_targets: Vec<String>,
    pub percent: u8,
    pub delay: u8,
    pub release_ms: u32,
    pub profiles: Map<String, Mix>,
}
impl Duck {
    pub fn sources(&self) -> Vec<String> {
        Self::list(&self.trigger, &self.more_triggers)
    }
    pub fn targets(&self) -> Vec<String> {
        Self::list(&self.target, &self.more_targets)
    }
    fn list(first: &str, tail: &[String]) -> Vec<String> {
        let mut ids = Vec::new();
        for s in std::iter::once(first).chain(tail.iter().map(String::as_str)) {
            let s = s.trim().to_lowercase();
            if !s.is_empty() && !ids.contains(&s) {
                ids.push(s)
            }
        }
        ids
    }
    pub fn source(&self, id: &str) -> bool {
        self.trigger == id || self.more_triggers.iter().any(|a| a == id)
    }
    pub fn target(&self, id: &str) -> bool {
        self.target == id || self.more_targets.iter().any(|a| a == id)
    }
    pub fn select(&mut self, app: &str, listen: bool) {
        let (mut a, mut b) = (self.sources(), self.targets());
        let (add, remove) = if listen {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        remove.retain(|k| k != app);
        if add.iter().any(|s| s == app) {
            add.retain(|s| s != app)
        } else {
            add.push(app.to_owned())
        }
        let mut a = a.into_iter();
        let mut b = b.into_iter();
        self.trigger = a.next().unwrap_or_default();
        self.more_triggers = a.collect();
        self.target = b.next().unwrap_or_default();
        self.more_targets = b.collect();
    }
}
impl Default for Duck {
    fn default() -> Self {
        Self {
            enabled: false,
            trigger: "discord".into(),
            target: "яндекс музыка".into(),
            more_triggers: vec![],
            more_targets: vec![],
            percent: 25,
            delay: 15,
            release_ms: 550,
            profiles: Map::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Rule {
    pub enabled: bool,
    pub process_name: String,
    pub profile: String,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            enabled: true,
            process_name: String::new(),
            profile: String::new(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default, rename_all = "PascalCase")]
pub struct Spot {
    pub display: String,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Prefs {
    pub updates: bool,
    pub island: bool,
    pub island_position: Option<Spot>,
    pub island_wheel: bool,
    pub hide_in_games: bool,
    pub auto_games: bool,
    pub game_mix: bool,
    pub game_rules: Map<String, Rule>,
    pub games: Vec<String>,
    pub pins: Vec<String>,
    pub shortcuts: Vec<String>,
    pub mix_pins: Vec<String>,
    pub hotkey: u8,
    pub top: bool,
    pub motion: bool,
    pub memo: String,
    pub minutes: u32,
    pub corner_style: u8,
    pub sound: Duck,
    pub board: Vec<String>,
    pub heights: Map<String, i32>,
    pub pilot_apps: Map<String, String>,
    pub mini_heights: Map<String, i32>,
    pub layout_rev: u8,
    pub small: bool,
    pub pos: Option<[f32; 2]>,
    pub glass: bool,
    pub sites: Map<String, String>,
    pub screen: usize,
    pub hd_art: bool,
    pub desk_size: Option<[f32; 2]>,
    pub desk_pos: Option<[f32; 2]>,
    pub panel_size: Option<[f32; 2]>,
}
pub const BLOCKS: [(&str, &str); 8] = [
    ("music", "Плеер"),
    ("pilot", "Автоприглушение"),
    ("mixer", "Громкость"),
    ("launch", "Запуск и сессия"),
    ("stats", "Нагрузка ПК"),
    ("timer", "Таймер"),
    ("memo", "Заметка"),
    ("profiles", "Профили звука"),
];
impl Default for Prefs {
    fn default() -> Self {
        Self {
            updates: true,
            island: true,
            island_position: None,
            island_wheel: true,
            hide_in_games: true,
            auto_games: true,
            game_mix: false,
            game_rules: Map::new(),
            games: vec![],
            pins: vec![],
            shortcuts: vec![],
            mix_pins: vec![],
            hotkey: 0,
            top: false,
            motion: true,
            memo: String::new(),
            minutes: 25,
            corner_style: 1,
            sound: Duck::default(),
            board: BLOCKS.iter().take(5).map(|p| p.0.into()).collect(),
            heights: Map::new(),
            pilot_apps: Map::new(),
            mini_heights: Map::new(),
            layout_rev: 0,
            small: false,
            pos: None,
            glass: false,
            sites: Map::new(),
            screen: 0,
            hd_art: true,
            desk_size: None,
            desk_pos: None,
            panel_size: None,
        }
    }
}
fn local() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
}
fn file() -> PathBuf {
    local().join("NOVA").join("rust-v7.json")
}
impl Prefs {
    pub fn read() -> Self {
        let mut p: Self = if let Ok(bytes) = fs::read(file()) {
            serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                let _ = fs::copy(file(), file().with_extension("broken.json"));
                Self::default()
            })
        } else {
            let mut old: Self = fs::read(local().join("NOVA/local.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            old.sound = fs::read(local().join("AudioPilot/settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            old
        };
        if p.layout_rev == 0 {
            if !p.board.iter().any(|k| k == "pilot") {
                p.board.insert(
                    p.board.iter().position(|k| k == "mixer").unwrap_or(0),
                    "pilot".into(),
                )
            }
            p.layout_rev = 1;
        }
        let mut seen = std::collections::BTreeSet::new();
        p.board.retain(|id| seen.insert(id.clone()));
        p.board.retain(|k| BLOCKS.iter().any(|b| b.0 == k));
        p.hotkey = p.hotkey.min(2);
        p.minutes = p.minutes.clamp(1, 99);
        p.sound.delay = p.sound.delay.clamp(10, 50);
        p.sound.percent = p.sound.percent.min(100);
        p.corner_style = p.corner_style.min(2);
        p
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = file();
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, path)
    }
    pub fn duck(&self, a: &Audio) {
        let d = &self.sound;
        a.set_duck(
            d.enabled,
            d.sources(),
            d.targets(),
            d.percent,
            d.delay as u32 * 100,
            d.release_ms,
        );
    }
    pub fn level(&self, id: &str) -> i32 {
        if self.small {
            self.mini_heights.get(id).copied().unwrap_or(0).clamp(0, 3)
        } else {
            self.heights.get(id).copied().unwrap_or(1).clamp(0, 3)
        }
    }
    pub fn block_height(&self, id: &str) -> f32 {
        Self::height_at(id, self.level(id))
    }
    pub fn height_at(id: &str, level: i32) -> f32 {
        let i = level.clamp(0, 3) as usize;
        match id {
            "music" => [78., 120., 151., 186.][i],
            "pilot" => [40., 54., 74., 94.][i],
            "mixer" => [109., 166., 202., 238.][i],
            "launch" => [42., 54., 64., 78.][i],
            "stats" => [29., 38., 48., 66.][i],
            "memo" => [72., 98., 152., 212.][i],
            _ => [44., 56., 72., 84.][i],
        }
    }
    pub fn ideal(&self) -> f32 {
        (100.
            + self
                .board
                .iter()
                .map(|k| self.block_height(k) + 8.)
                .sum::<f32>())
        .clamp(274., 690.)
    }
}
pub fn capture(s: &Snapshot) -> Mix {
    s.apps
        .iter()
        .map(|a| {
            (
                a.key.clone(),
                Level {
                    volume: a.volume,
                    muted: a.muted,
                },
            )
        })
        .chain(std::iter::once((
            String::new(),
            Level {
                volume: s.master,
                muted: s.muted,
            },
        )))
        .collect()
}
fn write(a: &Audio, key: &str, v: &Level) {
    if v.muted {
        a.set_mute(key, true);
    }
    a.set_volume(key, v.volume.clamp(0., 1.));
    if !v.muted {
        a.set_mute(key, false);
    }
}
#[derive(Default)]
pub struct Session {
    pub before: Mix,
    pub levels: Mix,
}
impl Session {
    pub fn fresh(&mut self, live: &Mix) -> Vec<(String, Level)> {
        let mut todo = vec![];
        for (k, v) in &self.levels {
            if !self.before.contains_key(k) {
                if let Some(old) = live.get(k) {
                    self.before.insert(k.clone(), old.clone());
                    todo.push((k.clone(), v.clone()));
                }
            }
        }
        todo
    }
    pub fn apply_new(&mut self, a: &Audio, s: &Snapshot) {
        if self.levels.is_empty() {
            return;
        }
        for (k, v) in self.fresh(&capture(s)) {
            write(a, &k, &v);
        }
    }
    pub fn change(&mut self, a: &Audio, s: &Snapshot, next: Mix) {
        let mut live = capture(s);
        for (k, v) in std::mem::take(&mut self.before) {
            if live.contains_key(&k) {
                if !next.contains_key(&k) {
                    write(a, &k, &v);
                }
                live.insert(k, v);
            }
        }
        self.levels = next;
        for (k, v) in self.fresh(&live) {
            write(a, &k, &v);
        }
    }
    pub fn restore(&mut self, a: &Audio) {
        for (k, v) in std::mem::take(&mut self.before) {
            write(a, &k, &v);
        }
        self.levels.clear();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_reapply() {
        let a = Level {
            volume: 0.87,
            muted: false,
        };
        let b = Level {
            volume: 0.13,
            muted: true,
        };
        let mut s = Session::default();
        s.levels.insert("out|game".into(), b.clone());
        assert!(s.fresh(&Mix::new()).is_empty());
        let live = Mix::from([
            ("out|game".into(), a.clone()),
            ("chat|music".into(), b.clone()),
        ]);
        assert_eq!(s.fresh(&live), vec![("out|game".into(), b)]);
        assert!(s.fresh(&live).is_empty());
        assert_eq!(s.before.len(), 1);
        assert_eq!(s.before["out|game"], a);
    }
    #[test]
    fn migrates() {
        let p:Prefs=serde_json::from_str(r#"{"Games":["a"],"Island":false,"GameRules":{"g":{"ProcessName":"val","Enabled":true}}}"#).unwrap();
        assert!(!p.island);
        assert_eq!(p.game_rules["g"].process_name, "val");
        assert_eq!(p.board.len(), 5);
    }
}

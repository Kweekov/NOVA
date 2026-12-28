//! Windows system media controls. Only the worker touches WinRT sessions or artwork streams.
use std::{
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Metadata,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as RepeatMode,
    },
    Storage::Streams::DataReader,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result as WinResult,
};

#[derive(Clone, Default)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub source: String,
    pub playing: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub shuffled: bool,
    pub repeat: u8, // 0 off, 1 list, 2 track
    pub position: f64,
    pub duration: f64,
    pub cover: Option<Arc<Vec<u8>>>,
    pub cover_id: u64,
    pub sources: Vec<String>,
    pub selected: Option<usize>,
    pub sleep_seconds: u64,
    pub error: String,
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Toggle,
    Prev,
    Next,
    Seek(f64),
    Select(Option<usize>),
    Shuffle,
    Repeat,
    Sleep(u32),
}

pub fn time(seconds: f64) -> String {
    let n = seconds.floor() as u64;
    if n >= 3600 {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{}:{:02}", n / 60, n % 60)
    }
}

#[derive(Clone)]
struct Published {
    data: Snapshot,
    sampled: Instant,
    speed: f64,
    timer: Option<Instant>,
    warning_until: Instant,
    track: u64,
    list: u64,
}

impl Published {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            data: Snapshot::default(),
            sampled: now,
            speed: 1.,
            timer: None,
            warning_until: now,
            track: 0,
            list: 0,
        }
    }
    fn position(&self) -> f64 {
        let elapsed = if self.data.playing {
            self.sampled.elapsed().as_secs_f64() * self.speed
        } else {
            0.
        };
        (self.data.position + elapsed).clamp(0., self.data.duration)
    }
    fn warn(&mut self, message: &str) {
        self.data.error = message.into();
        self.warning_until = Instant::now() + Duration::from_secs(3);
    }
    fn view(&self) -> Snapshot {
        let mut s = self.data.clone();
        s.position = self.position();
        let now = Instant::now();
        s.sleep_seconds = self.timer.map_or(0, |t| {
            t.saturating_duration_since(now).as_secs_f64().ceil() as u64
        });
        if now >= self.warning_until {
            s.error.clear();
        }
        s
    }
}

struct Request {
    command: Command,
    track: u64,
    list: u64,
}

pub struct Media {
    requests: Sender<Request>,
    shared: Arc<Mutex<Published>>,
}
impl Media {
    pub fn new() -> Self {
        let (requests, rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Published::new()));
        let target = shared.clone();
        let spawn = std::thread::Builder::new()
            .name("NOVA media".into())
            .spawn(move || {
                // A dedicated MTA lets async operations complete without a UI dispatcher.
                if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
                    target
                        .lock()
                        .unwrap()
                        .warn("Не удалось подключиться к медиаслужбе Windows");
                    return;
                }
                Worker::new().run(rx, target);
                unsafe { RoUninitialize() };
            });
        if spawn.is_err() {
            shared.lock().unwrap().warn("Плеер недоступен");
        }
        Self { requests, shared }
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap().view()
    }
    pub fn send(&self, command: Command) {
        let current = self.shared.lock().unwrap();
        let _ = self.requests.send(Request {
            command,
            track: current.track,
            list: current.list,
        });
    }
}

fn app_name(id: &str) -> String {
    let id_lower = id.to_lowercase();
    for (key, name) in [
        ("yandex", "Яндекс Музыка"),
        ("яндекс", "Яндекс Музыка"),
        ("spotify", "Spotify"),
        ("chrome", "Google Chrome"),
        ("msedge", "Microsoft Edge"),
        ("firefox", "Firefox"),
        ("telegram", "Telegram"),
        ("applemusic", "Apple Music"),
        ("vlc", "VLC"),
        ("zunemusic", "Медиаплеер"),
    ] {
        if id_lower.contains(key) {
            return name.into();
        }
    }
    let tail = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let stem = tail.split(['!', '_']).next().unwrap_or(tail);
    let name = stem.strip_suffix(".exe").unwrap_or(stem);
    if name.is_empty() || name.starts_with('{') {
        "Плеер Windows".into()
    } else {
        name.into()
    }
}

fn artwork(props: &Metadata) -> WinResult<Option<Arc<Vec<u8>>>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if !(1..=16 * 1024 * 1024).contains(&size) {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(size as u32)?.join()?;
    if u64::from(loaded) != size {
        return Ok(None);
    }
    let mut bytes = vec![0; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(Some(Arc::new(bytes)))
}

// Some players publish the new title before replacing the old thumbnail.
// If two tracks really share a cover the second poll confirms it.
fn refresh_cover(s: &mut Snapshot, changed: bool, next: Option<Arc<Vec<u8>>>) {
    if changed {
        s.cover = next.filter(|pic| Some(pic) != s.cover.as_ref());
        s.cover_id += 1;
    } else if next.is_some() && next != s.cover {
        s.cover = next;
        s.cover_id += 1;
    }
}
#[test]
fn artwork_lag_and_same_album() {
    let mut s = Snapshot::default();
    let a = Some(Arc::new(vec![1]));
    let b = Some(Arc::new(vec![2]));
    refresh_cover(&mut s, true, a.clone());
    refresh_cover(&mut s, true, a.clone());
    assert!(s.cover.is_none());
    refresh_cover(&mut s, false, a.clone());
    assert_eq!(s.cover, a);
    refresh_cover(&mut s, false, b.clone());
    let id = s.cover_id;
    refresh_cover(&mut s, false, None);
    refresh_cover(&mut s, false, b.clone());
    assert_eq!((s.cover, s.cover_id), (b, id));
}

const TICKS: f64 = 10_000_000.;
fn progress(position: f64, duration: f64, speed: f64, age: f64) -> f64 {
    let advanced = position + age * speed;
    if (0.0..duration).contains(&age) && advanced <= duration + 1. {
        advanced.clamp(0., duration)
    } else {
        position.clamp(0., duration)
    }
}

fn timeline(session: &Session, speed: f64) -> WinResult<(i64, f64, f64)> {
    let t = session.GetTimelineProperties()?;
    let origin = t.StartTime()?.Duration;
    let length = t.EndTime()?.Duration.saturating_sub(origin) as f64 / TICKS;
    if length <= 0. || length > 86400. {
        return Ok((0, 0., 0.));
    }
    let pos = t.Position()?.Duration.saturating_sub(origin) as f64 / TICKS;
    let age = t.LastUpdatedTime().map_or(0., |date| {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        now + 11_644_473_600. - date.UniversalTime as f64 / TICKS
    });
    Ok((origin, length, progress(pos, length, speed, age)))
}

#[derive(PartialEq)]
struct TrackId(String, String, String, String, i32);
struct Worker {
    state: Published,
    manager: Option<Manager>,
    sources: Vec<Session>,
    current: Option<Session>,
    chosen: Option<Session>,
    timer_session: Option<Session>,
    identity: Option<TrackId>,
    retry_cover: Instant,
    cover_attempt: u8,
    seek_until: Instant,
    origin: i64,
}

impl Worker {
    fn new() -> Self {
        Self {
            state: Published::new(),
            manager: None,
            sources: Vec::new(),
            current: None,
            chosen: None,
            timer_session: None,
            identity: None,
            retry_cover: Instant::now(),
            cover_attempt: 0,
            seek_until: Instant::now(),
            origin: 0,
        }
    }
    fn run(mut self, rx: Receiver<Request>, target: Arc<Mutex<Published>>) {
        let mut poll_at = Instant::now();
        loop {
            if self.state.timer.is_some_and(|t| t <= Instant::now()) {
                self.state.timer = None;
                if let Some(player) = self.timer_session.take() {
                    if player
                        .GetPlaybackInfo()
                        .and_then(|i| i.PlaybackStatus())
                        .ok()
                        == Some(Status::Playing)
                        && !player
                            .TryPauseAsync()
                            .and_then(|op| op.join())
                            .unwrap_or(false)
                    {
                        self.state.warn("Плеер не ответил на паузу");
                    }
                }
                poll_at = Instant::now();
            }
            if Instant::now() >= poll_at {
                if self.refresh().is_err() {
                    self.manager = None;
                    self.clear_track();
                }
                poll_at = Instant::now()
                    + Duration::from_millis(if self.current.is_some() { 950 } else { 1550 });
                if self.current.is_some() {
                    poll_at = poll_at.min(self.retry_cover);
                }
            }
            // Never hold the UI-facing lock across a Windows call.
            *target.lock().unwrap() = self.state.clone();
            let next = self
                .state
                .timer
                .map_or(poll_at, |deadline| deadline.min(poll_at));
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => continue,
                Ok(req) => {
                    let selection = matches!(req.command, Command::Select(_));
                    if !self.execute(req).unwrap_or(false) {
                        self.state.warn("Команда недоступна в этом плеере");
                    }
                    poll_at =
                        Instant::now() + Duration::from_millis(if selection { 0 } else { 175 });
                }
            }
        }
    }

    fn clear_track(&mut self) {
        if self.identity.take().is_some() {
            self.state.track += 1;
            self.state.data.cover_id += 1;
        }
        let s = &mut self.state.data;
        self.current = None;
        *s = Snapshot {
            sources: std::mem::take(&mut s.sources),
            selected: s.selected,
            cover_id: s.cover_id,
            error: std::mem::take(&mut s.error),
            ..Default::default()
        };
    }

    fn refresh(&mut self) -> WinResult<()> {
        if self.manager.is_none() {
            self.manager = Some(Manager::RequestAsync()?.join()?);
        }
        let manager = self.manager.as_ref().unwrap();
        let list = manager.GetSessions()?;
        let sources: Vec<_> = (0..list.Size()?)
            .filter_map(|i| list.GetAt(i).ok())
            .collect();
        if self.sources != sources {
            self.sources = sources;
            self.state.list += 1;
            self.state.data.sources = self
                .sources
                .iter()
                .map(|s| app_name(&s.SourceAppUserModelId().unwrap_or_default().to_string()))
                .collect();
        }
        let selected = self
            .chosen
            .as_ref()
            .and_then(|chosen| self.sources.iter().position(|s| s == chosen));
        self.state.data.selected = selected;
        if selected.is_none() {
            self.chosen = None;
        }
        if self
            .timer_session
            .as_ref()
            .is_some_and(|target| !self.sources.contains(target))
        {
            self.state.timer = None;
            self.timer_session = None;
        }
        let Some(session) = self
            .chosen
            .clone()
            .or_else(|| {
                let preferred = manager.GetCurrentSession().ok();
                let playing = |s: &Session| {
                    s.GetPlaybackInfo()
                        .and_then(|i| i.PlaybackStatus())
                        .is_ok_and(|v| v == Status::Playing)
                };
                preferred
                    .as_ref()
                    .filter(|s| playing(s))
                    .cloned()
                    .or_else(|| self.sources.iter().find(|s| playing(s)).cloned())
                    .or_else(|| {
                        self.sources
                            .iter()
                            .zip(&self.state.data.sources)
                            .find(|(_, label)| label.as_str() == "Яндекс Музыка")
                            .map(|(s, _)| s.clone())
                    })
                    .or(preferred)
            })
            .or_else(|| self.sources.first().cloned())
        else {
            self.clear_track();
            return Ok(());
        };
        let props = session.TryGetMediaPropertiesAsync()?.join()?;
        let id = session.SourceAppUserModelId()?.to_string();
        let title = props.Title().unwrap_or_default().to_string();
        let artist = props.Artist().unwrap_or_default().to_string();
        let identity = TrackId(
            id.clone(),
            title.clone(),
            artist.clone(),
            props.AlbumTitle().unwrap_or_default().to_string(),
            props.TrackNumber().unwrap_or_default(),
        );
        let changed =
            self.identity.as_ref() != Some(&identity) || self.current.as_ref() != Some(&session);
        let info = session.GetPlaybackInfo()?;
        let controls = info.Controls()?;
        let playing = info.PlaybackStatus()? == Status::Playing;
        let rate = info
            .PlaybackRate()
            .and_then(|r| r.Value())
            .ok()
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or(1.);
        let (origin, duration, pos) =
            timeline(&session, if playing { rate } else { 0. }).unwrap_or_default();
        let now = Instant::now();
        let estimate = self.state.position();
        let s = &mut self.state.data;
        if changed {
            self.state.track += 1;
            self.identity = Some(identity);
            self.cover_attempt = 0;
        }
        if changed || duration == 0. || now >= self.seek_until || (pos - estimate).abs() < 1.5 {
            s.position = pos;
            self.seek_until = now;
        } else {
            s.position = estimate.min(duration);
        }
        self.state.sampled = now;
        self.state.speed = rate;
        s.source = app_name(&id);
        s.title = title;
        s.artist = artist;
        s.playing = playing;
        s.duration = duration;
        s.can_seek = duration > 0. && controls.IsPlaybackPositionEnabled().unwrap_or(false);
        s.can_toggle = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
            || (if playing {
                controls.IsPauseEnabled()
            } else {
                controls.IsPlayEnabled()
            })
            .unwrap_or(false);
        s.can_prev = controls.IsPreviousEnabled().unwrap_or(false);
        s.can_next = controls.IsNextEnabled().unwrap_or(false);
        s.can_shuffle = controls.IsShuffleEnabled().unwrap_or(false);
        s.can_repeat = controls.IsRepeatEnabled().unwrap_or(false);
        s.shuffled = info
            .IsShuffleActive()
            .and_then(|v| v.Value())
            .unwrap_or(false);
        s.repeat = match info.AutoRepeatMode().and_then(|v| v.Value()).ok() {
            Some(RepeatMode::List) => 1,
            Some(RepeatMode::Track) => 2,
            _ => 0,
        };
        if changed || now >= self.retry_cover {
            let next = artwork(&props).ok().flatten();
            refresh_cover(s, changed, next);
            let delay = match self.cover_attempt {
                0 => 180,
                1 => 390,
                2 => 850,
                3 => 1800,
                4 => 3500,
                _ if s.cover.is_none() => 4500,
                _ => 20000,
            };
            self.cover_attempt = self.cover_attempt.saturating_add(1);
            self.retry_cover = Instant::now() + Duration::from_millis(delay);
        }
        self.current = Some(session);
        self.origin = origin;
        Ok(())
    }

    fn execute(&mut self, req: Request) -> WinResult<bool> {
        if let Command::Select(choice) = req.command {
            if choice.is_some() && req.list != self.state.list {
                return Ok(false);
            }
            self.chosen = choice.and_then(|i| self.sources.get(i).cloned());
            return Ok(choice.is_none() || self.chosen.is_some());
        }
        if matches!(req.command, Command::Sleep(0)) {
            self.timer_session = None;
            self.state.timer = None;
            return Ok(true);
        }
        let Some(player) = self.current.as_ref() else {
            return Ok(false);
        };
        if req.track != self.state.track {
            return Ok(false);
        }
        let s = &mut self.state.data;
        match req.command {
            Command::Sleep(minutes) => {
                self.timer_session = Some(player.clone());
                self.state.timer =
                    Some(Instant::now() + Duration::from_secs(u64::from(minutes.min(1440)) * 60));
                Ok(true)
            }
            Command::Toggle if s.can_toggle => {
                let info = player.GetPlaybackInfo()?;
                if info.Controls()?.IsPlayPauseToggleEnabled()? {
                    player.TryTogglePlayPauseAsync()?.join()
                } else if info.PlaybackStatus()? == Status::Playing {
                    player.TryPauseAsync()?.join()
                } else {
                    player.TryPlayAsync()?.join()
                }
            }
            Command::Prev if s.can_prev => player.TrySkipPreviousAsync()?.join(),
            Command::Next if s.can_next => player.TrySkipNextAsync()?.join(),
            Command::Seek(seconds) if s.can_seek && seconds.is_finite() => {
                let seconds = seconds.clamp(0., s.duration);
                let ticks = self.origin.saturating_add((seconds * TICKS).round() as i64);
                if !player.TryChangePlaybackPositionAsync(ticks)?.join()? {
                    return Ok(false);
                }
                self.state.sampled = Instant::now();
                self.seek_until = self.state.sampled + Duration::from_millis(1800);
                s.position = seconds;
                Ok(true)
            }
            Command::Shuffle if s.can_shuffle => {
                player.TryChangeShuffleActiveAsync(!s.shuffled)?.join()
            }
            Command::Repeat if s.can_repeat => {
                let next = match s.repeat {
                    0 => RepeatMode::List,
                    1 => RepeatMode::Track,
                    _ => RepeatMode::None,
                };
                player.TryChangeAutoRepeatModeAsync(next)?.join()
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_and_podcast_lengths() {
        assert_eq!(time(249.8), "4:09");
        assert_eq!(time(3714.), "1:01:54");
    }
    #[test]
    fn smooth_position_and_stale_clock() {
        assert_eq!(progress(10., 100., 1.5, 2.), 13.);
        assert_eq!(progress(10., 100., 1.5, 500.), 10.);
        assert_eq!(progress(8., 100., 0., 16.), 8.);
        assert_eq!(progress(110., 100., 1., 0.), 100.);
    }
    #[test]
    fn dropped_player_clears_cover_and_selection_is_guarded() {
        let mut worker = Worker::new();
        worker.identity = Some(TrackId(
            "a".into(),
            "title".into(),
            "artist".into(),
            String::new(),
            1,
        ));
        worker.state.data.cover = Some(Arc::new(vec![1]));
        worker.clear_track();
        assert!(worker.state.data.cover.is_none());
        assert!(
            !worker
                .execute(Request {
                    command: Command::Select(Some(0)),
                    track: 0,
                    list: 1
                })
                .unwrap()
        );
    }
}

#[test]
#[ignore = "reads dimensions of the current desktop artwork"]
fn measure_artwork() {
    let media = Media::new();
    std::thread::sleep(Duration::from_millis(650));
    let s = media.snapshot();
    println!(
        "Available {} / Yandex {} / current {}",
        s.sources.len(),
        s.sources.iter().any(|a| a == "Яндекс Музыка"),
        s.source
    );
    let pos = s.sources.iter().position(|a| a == "Яндекс Музыка");
    if let Some(i) = pos {
        media.send(Command::Select(Some(i)))
    }
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(300));
        if let Some(data) = media.snapshot().cover {
            let img = image::load_from_memory(&data).unwrap();
            println!(
                "Thumbnail size {} x {} ({} bytes)",
                img.width(),
                img.height(),
                data.len()
            );
            if let Some(hd) = crate::artwork::better(&data) {
                let a = image::load_from_memory(&hd).unwrap();
                println!("Local match {} x {}", a.width(), a.height());
            }
            return;
        }
    }
    println!("No artwork in this session");
}

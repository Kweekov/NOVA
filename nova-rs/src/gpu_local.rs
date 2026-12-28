//! Native Windows playback for the user-selected local queue. No audio engine at idle.
use super::*;
use native::Deck;
use serde_json::Value;
use windows::{
    Foundation::{TimeSpan, TypedEventHandler, Uri},
    Media::{
        Core::MediaSource,
        Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs},
    },
    core::{HSTRING, IInspectable},
};
#[derive(Default)]
pub struct Player {
    pub context: Option<Context>,
    backend: Option<Backend>,
    generation: u64,
}
struct Backend {
    mp: MediaPlayer,
    rx: Receiver<bool>,
}
impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.mp.Pause();
        let _ = self.mp.Close();
    }
}
impl Backend {
    fn open(url: &str) -> windows::core::Result<Self> {
        let mp = MediaPlayer::new()?;
        mp.CommandManager()?.SetIsEnabled(false)?;
        let src = MediaSource::CreateFromUri(&Uri::CreateUri(&HSTRING::from(url))?)?;
        let (tx, rx) = mpsc::channel();
        let ok = tx.clone();
        mp.MediaEnded(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |_, _| {
                let _ = ok.send(true);
                Ok(())
            },
        ))?;
        mp.MediaFailed(
            &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, _| {
                let _ = tx.send(false);
                Ok(())
            }),
        )?;
        mp.SetSource(&src)?;
        mp.Play()?;
        Ok(Self { mp, rx })
    }
}
impl Deck {
    fn start_track(&mut self, n: &mut Nova, i: usize) {
        let Some(p) = self.files.get(i) else { return };
        let Some(new) = url::Url::from_file_path(p)
            .ok()
            .and_then(|u| Backend::open(u.as_str()).ok())
        else {
            n.note("Не удалось открыть аудиофайл");
            return;
        };
        if self.current.is_none() && n.m.playing && n.m.can_toggle && n.m.source != "NOVA" {
            n.send(Cmd::Toggle)
        }
        self.player.backend = Some(new);
        self.current = Some(i);
        self.player.generation += 1;
    }
    pub(crate) fn local_control(&mut self, n: &mut Nova, cmd: Cmd) {
        let (Some(i), Some(b)) = (self.current, &self.player.backend) else {
            return;
        };
        let Ok(s) = b.mp.PlaybackSession() else {
            return;
        };
        match cmd {
            Cmd::Toggle => {
                if s.PlaybackState().ok() == Some(MediaPlaybackState::Playing) {
                    let _ = b.mp.Pause();
                } else {
                    let _ = b.mp.Play();
                }
            }
            Cmd::Seek(t) => {
                let _ = s.SetPosition(TimeSpan {
                    Duration: (t.max(0.) * 1e7) as i64,
                });
            }
            Cmd::Next => self.start_track(n, (i + 1) % self.files.len()),
            Cmd::Prev => self.start_track(n, (i + self.files.len() - 1) % self.files.len()),
            _ => {}
        }
    }
    pub(crate) fn local_command(&mut self, n: &mut Nova, key: &str, v: &Value) -> bool {
        match key {
            "files" => {
                if let Some(files) = rfd::FileDialog::new()
                    .add_filter(
                        "Аудиофайлы",
                        &["mp3", "wav", "aac", "flac", "m4a", "ogg", "wma", "opus"],
                    )
                    .pick_files()
                {
                    let first = self.files.len();
                    self.files.extend(files);
                    if self.current.is_none() {
                        self.start_track(n, first)
                    }
                }
            }
            "track" => self.start_track(n, v["value"].as_u64().unwrap_or(0) as usize),
            "source" => {
                self.current = None;
                self.player.backend = None;
                return false;
            }
            _ if self.current.is_none() => return false,
            "play" => self.local_control(n, Cmd::Toggle),
            "next" => self.local_control(n, Cmd::Next),
            "prev" => self.local_control(n, Cmd::Prev),
            "seek" => self.local_control(n, Cmd::Seek(v["value"].as_f64().unwrap_or(0.))),
            _ => return false,
        }
        true
    }
    pub(crate) fn local_tick(&mut self, n: &mut Nova) -> Option<media::Snapshot> {
        let mut i = self.current?;
        if let Ok(ended) = self.player.backend.as_ref()?.rx.try_recv() {
            if !ended {
                n.note("Не удалось воспроизвести файл");
                self.current = None;
                self.player.backend = None;
                return None;
            }
            if i + 1 < self.files.len() {
                self.start_track(n, i + 1);
                i = self.current?
            }
        }
        let s = self.player.backend.as_ref()?.mp.PlaybackSession().ok()?;
        Some(media::Snapshot {
            title: self.files[i].file_stem()?.to_string_lossy().into_owned(),
            artist: "На этом устройстве".into(),
            source: "NOVA".into(),
            cover_id: u64::MAX - self.player.generation,
            playing: s.PlaybackState().ok() == Some(MediaPlaybackState::Playing),
            can_toggle: true,
            can_next: self.files.len() > 1,
            can_prev: self.files.len() > 1,
            can_seek: s.CanSeek().unwrap_or(false),
            position: s.Position().unwrap_or_default().Duration as f64 / 1e7,
            duration: s.NaturalDuration().unwrap_or_default().Duration as f64 / 1e7,
            sources: n.m.sources.clone(),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "opens a silent WAV file in the Windows media backend"]
    fn native_playback_finishes_and_closes() {
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() };
        let file = std::env::temp_dir().join(format!("nova-silence-{}.wav", std::process::id()));
        let mut wav = Vec::from(*b"RIFF");
        wav.extend(16036u32.to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(8000u32.to_le_bytes());
        wav.extend(16000u32.to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(16000u32.to_le_bytes());
        wav.resize(16044, 0);
        std::fs::write(&file, wav).unwrap();
        let b = Backend::open(url::Url::from_file_path(&file).unwrap().as_str()).unwrap();
        let done = b.rx.recv_timeout(Duration::from_secs(8));
        drop(b);
        let _ = std::fs::remove_file(file);
        unsafe { RoUninitialize() };
        assert_eq!(Ok(true), done);
    }
}

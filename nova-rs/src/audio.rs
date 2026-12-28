//! Windows Core Audio. Only value snapshots cross the COM thread boundary.
use std::{
    collections::BTreeMap,
    ptr::null,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::CloseHandle,
        Media::Audio::{
            Endpoints::{IAudioEndpointVolume, IAudioMeterInformation},
            *,
        },
        System::{
            Com::{
                StructuredStorage::{PropVariantClear, PropVariantToStringAlloc},
                *,
            },
            Threading::{
                OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
    core::{GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result},
};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub master: f32,
    pub muted: bool,
    pub peak: f32,
    pub device: String,
    pub device_id: String,
    pub outputs: Vec<Output>,
    pub apps: Vec<Channel>,
    pub ducking: bool,
    pub gain: f32,
    pub error: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Default)]
pub struct Channel {
    pub key: String,
    pub app: String,
    pub name: String,
    pub path: String,
    pub device: String,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
}
impl Snapshot {
    // At meter refresh rates almost every field except levels stays the same.
    // Keep ownership independent of the worker and avoid cloning every path.
    fn copy_from(&mut self, src: &Self) {
        self.master = src.master;
        self.muted = src.muted;
        self.peak = src.peak;
        self.ducking = src.ducking;
        self.gain = src.gain;
        self.device.clone_from(&src.device);
        self.device_id.clone_from(&src.device_id);
        self.error.clone_from(&src.error);
        if self.outputs != src.outputs {
            self.outputs.clone_from(&src.outputs);
        }
        self.apps.resize_with(src.apps.len(), Channel::default);
        for (dst, src) in self.apps.iter_mut().zip(&src.apps) {
            dst.update(src, src.volume, src.muted, src.peak);
        }
    }
}
impl Channel {
    fn update(&mut self, src: &Self, volume: f32, muted: bool, peak: f32) {
        self.key.clone_from(&src.key);
        self.app.clone_from(&src.app);
        self.name.clone_from(&src.name);
        self.device.clone_from(&src.device);
        self.path.clone_from(&src.path);
        self.volume = volume;
        self.muted = muted;
        self.peak = peak;
    }
}
#[derive(Default, PartialEq)]
struct Duck {
    trigger: Vec<String>,
    target: Vec<String>,
    percent: u8,
    delay_ms: u32,
    release_ms: u32,
}
impl Duck {
    fn build(
        enabled: bool,
        trigger: Vec<String>,
        mut target: Vec<String>,
        percent: u8,
        delay_ms: u32,
    ) -> Self {
        target.retain(|name| !trigger.contains(name));
        if enabled && !trigger.is_empty() && !target.is_empty() {
            Self {
                trigger,
                target,
                percent: percent.min(100),
                delay_ms: delay_ms.max(1000),
                release_ms: 550,
            }
        } else {
            Self::default()
        }
    }
    fn signal(&self, c: &Channel, audible: &[&str]) -> f32 {
        if self.trigger.contains(&c.app)
            && !c.muted
            && c.volume > 0.
            && c.key
                .rsplit_once('|')
                .is_some_and(|(id, _)| audible.contains(&id))
        {
            c.peak
        } else {
            0.
        }
    }
}
enum Command {
    Volume(String, f32),
    Mute(String, bool),
    Switch(String),
    Duck(Duck),
    Test,
    Stop,
}
pub struct Audio {
    tx: Sender<Command>,
    state: Arc<Mutex<Snapshot>>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Audio {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(Snapshot::default()));
        let copy = state.clone();
        let worker = thread::Builder::new()
            .name("nova-audio".into())
            .spawn(move || {
                if run(rx, &copy).is_err() {
                    copy.lock().unwrap().error = "Служба звука Windows недоступна".into();
                }
            })
            .ok();
        if worker.is_none() {
            state.lock().unwrap().error = "Не удалось запустить микшер".into();
        }
        Self { tx, state, worker }
    }
    #[allow(dead_code)]
    pub fn snapshot(&self) -> Snapshot {
        self.state.lock().unwrap().clone()
    }
    pub fn snapshot_into(&self, out: &mut Snapshot) {
        out.copy_from(&self.state.lock().unwrap());
    }
    pub fn set_volume(&self, key: &str, v: f32) {
        if v.is_finite() {
            let _ = self.tx.send(Command::Volume(key.into(), v.clamp(0., 1.)));
        }
    }
    pub fn set_mute(&self, key: &str, muted: bool) {
        let _ = self.tx.send(Command::Mute(key.into(), muted));
    }
    pub fn switch(&self, id: &str) {
        let _ = self.tx.send(Command::Switch(id.into()));
    }
    pub fn test(&self) {
        let _ = self.tx.send(Command::Test);
    }
    pub fn set_duck(
        &self,
        enabled: bool,
        trigger: Vec<String>,
        target: Vec<String>,
        percent: u8,
        delay_ms: u32,
        release_ms: u32,
    ) {
        let mut settings = Duck::build(enabled, trigger, target, percent, delay_ms);
        settings.release_ms = release_ms.clamp(100, 3000);
        let _ = self.tx.send(Command::Duck(settings));
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct Gate {
    until: u64,
    started: u64,
    candidate: Option<u64>,
    gain: f32,
    start_gain: f32,
}
impl Default for Gate {
    fn default() -> Self {
        Self {
            until: 0,
            started: 0,
            candidate: None,
            gain: 1.,
            start_gain: 1.,
        }
    }
}
impl Gate {
    fn tick(&mut self, now: u64, peak: f32, settings: &Duck) {
        let hold = u64::from(settings.delay_ms.max(1000));
        if now < self.until {
            if peak >= 0.007 {
                self.until = now + hold;
            }
        } else if peak < 0.020 {
            self.candidate = None;
        } else {
            match self.candidate.map(|first| now - first) {
                Some(45..=220) => {
                    self.started = now;
                    self.start_gain = self.gain;
                    self.until = now + hold;
                    self.candidate = None;
                }
                Some(0..45) => (),
                _ => self.candidate = Some(now),
            }
        }
        let smooth = |ms: u64, total: f32| {
            let t = (ms as f32 / total).min(1.);
            t * t * (3. - 2. * t)
        };
        let floor = settings.percent as f32 / 100.;
        let release = if settings.release_ms == 0 {
            550
        } else {
            u64::from(settings.release_ms)
        };
        self.gain = if self.until == 0 || now >= self.until + release {
            self.until = 0;
            1.
        } else if now < self.until {
            self.start_gain + (floor - self.start_gain) * smooth(now - self.started, 150.)
        } else {
            floor + (1. - floor) * smooth(now - self.until, release as f32)
        };
    }
}

// Strings returned by Core Audio and PropVariantToStringAlloc belong to the COM allocator.
unsafe fn take_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let value = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.0.cast()));
        value
    }
}
fn device_name(device: &IMMDevice) -> Result<String> {
    unsafe {
        let mut v = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?;
        let name = PropVariantToStringAlloc(&v);
        let _ = PropVariantClear(&mut v);
        Ok(take_string(name?))
    }
}
fn process(pid: u32) -> (String, String) {
    if pid == 0 {
        return ("system".into(), String::new());
    }
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = vec![0u16; 32768];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(handle);
            if ok.is_ok() {
                let path = String::from_utf16_lossy(&buf[..len as usize]);
                if let Some(stem) = std::path::Path::new(&path).file_stem() {
                    return (stem.to_string_lossy().to_lowercase(), path);
                }
            }
        }
    }
    (format!("pid-{pid}"), String::new())
}
fn display_name(app: &str) -> String {
    match app {
        "system" => "Системные звуки",
        "chatgpt" => "ChatGPT",
        "chrome" => "Google Chrome",
        "msedge" => "Microsoft Edge",
        "firefox" => "Firefox",
        "browser" => "Яндекс Браузер",
        "telegram" => "Telegram",
        "valorant-win64-shipping" => "VALORANT",
        "яндекс музыка" | "yandex music" => "Яндекс Музыка",
        "vlc" => "VLC",
        "spotify" => "Spotify",
        "discord" => "Discord",
        "discordptb" => "Discord PTB",
        "discordcanary" => "Discord Canary",
        "wmplayer" => "Windows Media Player",
        "steamwebhelper" | "steam" => "Steam",
        "obs64" => "OBS Studio",
        "music.ui" => "Медиаплеер",
        "zoom" => "Zoom",
        "ms-teams" => "Teams",
        "cs2" => "Counter-Strike 2",
        _ => {
            let mut chars = app.chars();
            return chars
                .next()
                .map(|c| format!("{}{}", c.to_uppercase(), chars.as_str()))
                .unwrap_or_default();
        }
    }
    .into()
}

// Same private IPolicyConfig ABI as v6. Keep communications routing untouched.
#[repr(transparent)]
#[derive(Clone)]
struct Policy(IUnknown);
#[repr(C)]
struct PolicyVtbl {
    base: IUnknown_Vtbl,
    slots: [usize; 10],
    set_default: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
unsafe impl Interface for Policy {
    type Vtable = PolicyVtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
fn switch_output(devices: &IMMDeviceEnumerator, id: &str) -> Result<()> {
    unsafe {
        let prev = take_string(
            devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .GetId()?,
        );
        let config: Policy = CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )?;
        let set = |value: &str, role| {
            let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
            (config.vtable().set_default)(config.as_raw(), PCWSTR(wide.as_ptr()), role).ok()
        };
        set(id, eConsole)?;
        if let Err(e) = set(id, eMultimedia) {
            let _ = set(&prev, eConsole);
            return Err(e);
        }
        Ok(())
    }
}

struct Endpoint {
    info: Output,
    control: IAudioEndpointVolume,
    meter: Option<IAudioMeterInformation>,
}
struct Level {
    base: f32,
    last: f32,
}
struct Session {
    channel: Channel,
    control: ISimpleAudioVolume,
    meter: Option<IAudioMeterInformation>,
    down: Option<Level>,
}
fn peak(meter: &Option<IAudioMeterInformation>) -> f32 {
    meter
        .as_ref()
        .and_then(|m| unsafe { m.GetPeakValue() }.ok())
        .unwrap_or_default()
}
impl Session {
    fn open(
        base: IAudioSessionControl,
        out: &Output,
        previous: &mut BTreeMap<String, Self>,
    ) -> Result<(String, Self)> {
        unsafe {
            let session = base.cast::<IAudioSessionControl2>()?;
            let id = format!(
                "{}|{}",
                out.id,
                take_string(session.GetSessionInstanceIdentifier()?)
            );
            if let Some(old) = previous.remove(&id) {
                return Ok((id, old));
            }
            let (app, path) = process(session.GetProcessId()?);
            let channel = Channel {
                key: format!("{}|{}", out.id, app),
                device: out.name.clone(),
                name: display_name(&app),
                app,
                path,
                ..Default::default()
            };
            Ok((
                id,
                Self {
                    channel,
                    control: base.cast()?,
                    meter: base.cast().ok(),
                    down: None,
                },
            ))
        }
    }
    fn sample(&mut self) -> Result<()> {
        unsafe {
            let v = self.control.GetMasterVolume()?;
            self.channel.muted = self.control.GetMute()?.as_bool();
            self.channel.peak = peak(&self.meter);
            self.channel.volume = match &mut self.down {
                Some(d) => {
                    if (v - d.last).abs() > 0.001 {
                        d.base = v;
                        d.last = v;
                    }
                    d.base
                }
                None => v,
            };
        }
        Ok(())
    }
    fn set(&mut self, base: f32, gain: f32) -> Result<()> {
        let v = base * gain;
        unsafe {
            self.control.SetMasterVolume(v, null())?;
        }
        self.channel.volume = base;
        if gain < 1. {
            self.down = Some(Level {
                base,
                last: unsafe { self.control.GetMasterVolume() }.unwrap_or(v),
            });
        } else {
            self.down = None;
        }
        Ok(())
    }
    fn restore(&mut self) -> Result<()> {
        if let Some(d) = &self.down {
            unsafe {
                if (self.control.GetMasterVolume()? - d.last).abs() < 0.001 {
                    self.control.SetMasterVolume(d.base, null())?;
                }
            }
            self.down = None;
        }
        Ok(())
    }
    fn apply(&mut self, gain: f32, releasing: bool) -> Result<()> {
        if gain >= 1. {
            return self.restore();
        }
        if releasing && self.down.is_none() {
            return Ok(());
        }
        let v = self.channel.volume;
        if (v * gain - self.down.as_ref().map_or(v, |d| d.last)).abs() > 0.0001 {
            self.set(v, gain)?;
        }
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

#[derive(Default)]
struct Mixer {
    outputs: BTreeMap<String, Endpoint>,
    sessions: BTreeMap<String, Session>,
    default_id: String,
    settings: Duck,
    gate: Gate,
}
impl Mixer {
    fn scan(&mut self, devices: &IMMDeviceEnumerator) -> Result<()> {
        unsafe {
            let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut outputs = BTreeMap::new();
            let mut sessions = BTreeMap::new();
            for index in 0..list.GetCount()? {
                let Ok(device) = list.Item(index) else {
                    continue;
                };
                let Ok(id) = device.GetId().map(|p| take_string(p)) else {
                    continue;
                };
                let Ok(control) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else {
                    continue;
                };
                let info = Output {
                    name: device_name(&device).unwrap_or_else(|_| "Устройство вывода".into()),
                    id: id.clone(),
                };
                let meter = device.Activate(CLSCTX_ALL, None).ok();
                if let Ok(streams) = device
                    .Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
                    .and_then(|m| m.GetSessionEnumerator())
                {
                    for i in 0..streams.GetCount().unwrap_or(0) {
                        let Ok(base) = streams.GetSession(i) else {
                            continue;
                        };
                        if !base.GetState().is_ok_and(|s| s != AudioSessionStateExpired) {
                            continue;
                        }
                        if let Ok((key, value)) = Session::open(base, &info, &mut self.sessions) {
                            sessions.insert(key, value);
                        }
                    }
                }
                outputs.insert(
                    id,
                    Endpoint {
                        info,
                        control,
                        meter,
                    },
                );
            }
            self.default_id = devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|d| d.GetId())
                .map(|p| take_string(p))
                .unwrap_or_default();
            self.outputs = outputs;
            self.sessions = sessions;
            Ok(())
        }
    }
    fn handle(&mut self, now: u64, cmd: Command, devices: &IMMDeviceEnumerator) -> Result<()> {
        unsafe {
            match cmd {
                Command::Volume(key, v) if key.is_empty() => {
                    if let Some(out) = self.outputs.get(&self.default_id) {
                        out.control.SetMasterVolumeLevelScalar(v, null())?;
                    }
                }
                Command::Mute(key, m) if key.is_empty() => {
                    if let Some(out) = self.outputs.get(&self.default_id) {
                        out.control.SetMute(m, null())?;
                    }
                }
                Command::Volume(key, v) => {
                    for s in self.sessions.values_mut().filter(|s| s.channel.key == key) {
                        let gain = if self.settings.target.contains(&s.channel.app) {
                            self.gate.gain
                        } else {
                            1.
                        };
                        s.set(v, gain)?;
                    }
                }
                Command::Mute(key, m) => {
                    for s in self.sessions.values().filter(|s| s.channel.key == key) {
                        s.control.SetMute(m, null())?;
                    }
                }
                Command::Test if !self.settings.target.is_empty() => {
                    self.gate.started = now;
                    self.gate.start_gain = self.gate.gain;
                    self.gate.until = self.gate.until.max(now + 2000);
                }
                Command::Duck(settings) if self.settings != settings => {
                    if settings.trigger.is_empty()
                        || !settings
                            .trigger
                            .iter()
                            .any(|a| self.settings.trigger.contains(a))
                    {
                        self.gate = Gate::default();
                    }
                    self.settings = settings;
                }
                Command::Switch(id) if self.outputs.contains_key(&id) => {
                    switch_output(devices, &id)?;
                    self.scan(devices)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn read(&mut self, now: u64, state: &mut Snapshot) {
        state.device_id.clone_from(&self.default_id);
        state.master = 0.;
        state.muted = false;
        state.peak = 0.;
        state.device.clear();
        state.ducking = false;
        state.error.clear();
        state
            .outputs
            .resize_with(self.outputs.len(), Output::default);
        let mut audible = Vec::with_capacity(self.outputs.len());
        for ((id, out), slot) in self.outputs.iter().zip(&mut state.outputs) {
            slot.id.clone_from(id);
            slot.name.clone_from(&out.info.name);
            let volume = unsafe { out.control.GetMasterVolumeLevelScalar() }.unwrap_or(0.);
            let muted = unsafe { out.control.GetMute() }
                .map(|m| m.as_bool())
                .unwrap_or(true);
            if !muted && volume > 0. {
                audible.push(id.as_str());
            }
            if *id == self.default_id {
                state.master = volume;
                state.muted = muted;
                state.device.clone_from(&out.info.name);
                state.peak = peak(&out.meter);
            }
        }
        state.outputs.sort_by(|a, b| a.name.cmp(&b.name));
        let mut trigger = 0_f32;
        let mut groups = BTreeMap::<&str, (&Channel, f32, bool, f32)>::new();
        for s in self.sessions.values_mut() {
            if s.sample().is_err() {
                continue;
            }
            let c = &s.channel;
            trigger = trigger.max(self.settings.signal(c, &audible));
            groups
                .entry(&c.key)
                .and_modify(|(_, volume, muted, peak)| {
                    *muted &= c.muted;
                    *volume = volume.max(c.volume);
                    *peak = peak.max(c.peak);
                })
                .or_insert((c, c.volume, c.muted, c.peak));
        }
        state.apps.resize_with(groups.len(), Channel::default);
        for (dst, (src, volume, muted, peak)) in state.apps.iter_mut().zip(groups.into_values()) {
            dst.update(src, volume, muted, peak);
        }
        state.apps.sort_by(|a, b| a.name.cmp(&b.name));
        self.gate.tick(now, trigger, &self.settings);
        state.gain = self.gate.gain;
        for s in self.sessions.values_mut() {
            let result = if self.settings.target.contains(&s.channel.app) {
                s.apply(self.gate.gain, now >= self.gate.until)
            } else {
                s.restore()
            };
            if result.is_err() {
                state.error = "Не удалось изменить громкость приложения".into();
            }
            state.ducking |= s.down.is_some();
        }
    }
}

fn run(rx: Receiver<Command>, state: &Mutex<Snapshot>) -> Result<()> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
    }
    let _apartment = Apartment;
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let start = Instant::now();
    let mut mixer = Mixer::default();
    let mut snap = Snapshot::default();
    let mut next_scan = 0;
    let mut error_until = 0;
    let mut message = "";
    let mut pending = None;
    loop {
        let now = start.elapsed().as_millis() as u64;
        if now >= next_scan {
            if mixer.scan(&devices).is_err() {
                message = "Список устройств недоступен";
                error_until = now + 2200;
            }
            next_scan = now + 1800;
        }
        for cmd in pending.take().into_iter().chain(rx.try_iter().take(128)) {
            if matches!(cmd, Command::Stop) {
                return Ok(());
            }
            let switching = matches!(cmd, Command::Switch(_));
            if mixer.handle(now, cmd, &devices).is_err() {
                message = if switching {
                    "Выбери выход в параметрах звука Windows"
                } else {
                    "Изменение громкости недоступно"
                };
                error_until = now + 4000;
            }
        }
        mixer.read(now, &mut snap);
        if error_until > now {
            snap.error = message.into();
        }
        // Double buffer. Never hold the UI-facing lock across a COM call.
        std::mem::swap(&mut *state.lock().unwrap(), &mut snap);
        let ms = 48;
        match rx.recv_timeout(Duration::from_millis(ms)) {
            Ok(command) => pending = Some(command),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meter_snapshots_reuse_storage_and_clear_stale_fields() {
        let mut live = Snapshot {
            master: 0.7,
            muted: true,
            peak: 0.6,
            ducking: true,
            error: "error".into(),
            device: "device".into(),
            outputs: vec![Output::default()],
            apps: vec![Channel {
                path: "app.exe".into(),
                peak: 0.5,
                ..Channel::default()
            }],
            ..Snapshot::default()
        };
        let mut dst = Snapshot::default();
        dst.copy_from(&live);
        let path = dst.apps[0].path.as_ptr();
        live.apps[0].peak = 0.3;
        dst.copy_from(&live);
        assert_eq!(dst.apps[0].path.as_ptr(), path);
        assert_eq!(dst.apps[0].peak, 0.3);
        Mixer::default().read(1, &mut live);
        dst.copy_from(&live);
        assert!(dst.apps.is_empty() && dst.outputs.is_empty());
        assert!(dst.error.is_empty() && dst.device.is_empty());
        assert!(!dst.muted && !dst.ducking);
        assert_eq!((dst.master, dst.peak), (0., 0.));
    }
    #[test]
    fn ignores_isolated_meter_spikes() {
        let mut gate = Gate::default();
        let duck = Duck {
            percent: 25,
            ..Default::default()
        };
        for (now, peak) in [
            (0, 0.2),
            (48, 0.),
            (96, 0.2),
            (400, 0.5),
            (420, 0.1),
            (450, 0.),
        ] {
            gate.tick(now, peak, &duck);
            assert_eq!(gate.gain, 1.);
        }
    }

    #[test]
    fn holds_across_half_second_pauses_then_releases() {
        let mut gate = Gate::default();
        let duck = Duck {
            percent: 25,
            delay_ms: 300,
            ..Default::default()
        };
        gate.tick(0, 0.5, &duck);
        gate.tick(50, 0.5, &duck);
        gate.tick(125, 0., &duck);
        assert_eq!(gate.gain, 0.625);
        for (now, peak) in [(200, 0.), (550, 0.008), (1050, 0.), (1450, 0.)] {
            gate.tick(now, peak, &duck);
            assert_eq!(gate.gain, 0.25);
        }
        gate.tick(1825, 0., &duck);
        assert_eq!(gate.gain, 0.625);
        gate.tick(2100, 0., &duck);
        assert_eq!(gate.gain, 1.);
    }

    #[test]
    fn speech_during_release_resumes_without_jump() {
        let mut gate = Gate::default();
        let duck = Duck {
            percent: 20,
            ..Default::default()
        };
        for t in [0, 50, 1250] {
            gate.tick(t, 0.1, &duck);
        }
        let release_gain = gate.gain;
        gate.tick(1300, 0.1, &duck);
        assert_eq!(gate.gain, release_gain);
        gate.tick(1450, 0., &duck);
        assert!((gate.gain - 0.2).abs() < 0.0001);
    }
}

#[cfg(test)]
mod recovery {
    use super::*;
    use crate::prefs::{Level, Mix, Session as GameMix};
    #[test]
    fn nested_game_profiles_restore_the_first_level_and_mute() {
        let (tx, rx) = mpsc::channel();
        let mixer = Audio {
            tx,
            state: Default::default(),
            worker: None,
        };
        let mut before = Snapshot::default();
        let key = "headset|music";
        before.apps.push(Channel {
            key: key.into(),
            volume: 0.7,
            muted: true,
            ..Default::default()
        });
        let mix = |v| {
            Mix::from([(
                key.to_owned(),
                Level {
                    volume: v,
                    muted: false,
                },
            )])
        };
        let mut game = GameMix::default();
        game.change(&mixer, &before, mix(0.35));
        before.apps[0].muted = false;
        before.apps[0].volume = 0.35;
        game.change(&mixer, &before, mix(0.15));
        before.apps[0].volume = 0.15;
        game.change(&mixer, &before, mix(0.35));
        game.restore(&mixer);
        let mut levels = vec![];
        let mut muted = vec![];
        for cmd in rx.try_iter() {
            match cmd {
                Command::Volume(k, v) => {
                    assert_eq!(k, key);
                    levels.push(v)
                }
                Command::Mute(k, m) => {
                    assert_eq!(k, key);
                    muted.push(m)
                }
                _ => panic!("unexpected command"),
            }
        }
        assert_eq!(levels, vec![0.35, 0.15, 0.35, 0.7]);
        assert_eq!(muted, vec![false, false, false, true]);
    }
}

#[cfg(test)]
mod groups_test {
    use super::*;
    #[test]
    fn independent_sources_share_release_but_never_duck_themselves() {
        let d = Duck::build(
            true,
            vec!["call".into(), "party".into()],
            vec!["music".into(), "web".into(), "party".into()],
            20,
            1500,
        );
        assert_eq!(d.target, vec!["music", "web"]);
        let sample = |app: &str, muted| {
            d.signal(
                &Channel {
                    key: format!("out|{app}"),
                    app: app.into(),
                    peak: 0.7,
                    muted,
                    volume: 0.5,
                    ..Default::default()
                },
                &["out"],
            )
        };
        assert_eq!(sample("music", false), 0.);
        assert_eq!(sample("party", true), 0.);
        let mut g = Gate::default();
        for (t, name) in [
            (0, "call"),
            (50, "call"),
            (300, "call"),
            (1550, "party"),
            (2600, "party"),
        ] {
            g.tick(t, sample(name, false), &d);
            if t >= 300 {
                assert!((g.gain - 0.2).abs() < 0.001)
            }
        }
        g.tick(4050, 0., &d);
        assert!((g.gain - 0.2).abs() < 0.001);
        g.tick(4650, 0., &d);
        assert_eq!(g.gain, 1.);
    }
}

#[cfg(test)]
mod live_windows {
    use super::*;
    use std::{thread, time::Duration};
    #[test]
    fn temporary_game() {
        if std::env::var_os("NOVA_TEST_GAME").is_some() {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
        }
    }
    // Opt in. Start an independent WASAPI stream without submitting samples. Never target a real application.
    #[test]
    #[ignore = "requires an active audio endpoint"]
    fn silent_session_profile_and_duck() {
        struct Stop;
        impl Drop for Stop {
            fn drop(&mut self) {
                unsafe {
                    CoUninitialize();
                }
            }
        }
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        }
        let _stop = Stop;
        let _client = unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let device = devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .unwrap();
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).unwrap();
            let format = client.GetMixFormat().unwrap();
            let init = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_NOPERSIST,
                1_000_000,
                0,
                format,
                None,
            );
            CoTaskMemFree(Some(format.cast()));
            init.unwrap();
            client.Start().unwrap();
            client
        };
        let exe = std::env::current_exe().unwrap();
        let audio = Audio::new();
        let observer = Audio::new();
        let wait = |ms| thread::sleep(Duration::from_millis(ms));
        wait(900);
        let s = audio.snapshot();
        let me = s
            .apps
            .iter()
            .find(|a| {
                a.app == exe.file_stem().unwrap().to_string_lossy().to_lowercase()
                    && a.path.to_lowercase() == exe.to_string_lossy().to_lowercase()
            })
            .expect("no per-process audio channel");
        let read = || {
            observer
                .snapshot()
                .apps
                .iter()
                .find(|a| a.key == me.key)
                .unwrap()
                .volume
        };
        let file = exe.with_file_name(format!("nova-fixture-{}.exe", std::process::id()));
        std::fs::copy(&exe, &file).unwrap();
        let entry = crate::games::entry(file.to_str().unwrap()).unwrap();
        let mut nova = crate::Nova::new(
            &eframe::egui::Context::default(),
            crate::prefs::Prefs::default(),
            true,
            true,
            false,
        );
        // Exercise the real polling loop with no tray or user configuration.
        nova.preview = false;
        nova.s = s.clone();
        nova.items = vec![entry.clone()];
        let mut child = std::process::Command::new(&file)
            .args(["--exact", "audio::live_windows::temporary_game"])
            .env("NOVA_TEST_GAME", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let level = crate::prefs::Level {
            volume: 0.4,
            muted: me.muted,
        };
        nova.p.sound.profiles.insert(
            format!("game/{}", entry.key),
            [(me.key.clone(), level)].into(),
        );
        for _ in 0..15 {
            nova.track();
            wait(100);
            if nova.game.is_some() {
                break;
            }
        }
        assert_eq!(nova.game.as_ref().map(|g| &g.0), Some(&entry.key));
        wait(500);
        assert!((read() - 0.4).abs() < 0.005);
        audio.set_duck(
            true,
            vec!["test-no-input".into()],
            vec![me.app.clone()],
            25,
            1200,
            350,
        );
        audio.test();
        wait(650);
        assert!((read() - 0.1).abs() < 0.005);
        wait(2350);
        assert!((read() - 0.4).abs() < 0.005);
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
        let _ = std::fs::remove_file(file);
        for _ in 0..15 {
            nova.track();
            wait(100);
            if nova.game.is_none() {
                break;
            }
        }
        assert!(nova.game.is_none());
        wait(500);
        assert!((read() - me.volume).abs() < 0.005);
    }
}

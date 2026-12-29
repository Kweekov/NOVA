//! Workshop host. Only exact, explicitly approved package bytes can launch.
//! A worker has ordinary user privileges. The job contains failures; it is NOT a sandbox.
use crate::mod_package::{self as pkg, Package, Stage};
pub use crate::mod_package::{Entry, inspect};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{
    JobObjects::*,
    ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    },
    Threading::{CREATE_NO_WINDOW, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ},
};

const MAX_FRAME: usize = 65536;
const MAX_INSTALLED: usize = 64;
const MAX_RUNNING: usize = 16;
const MAX_CATALOG: usize = 128;
const START: Duration = Duration::from_secs(8);
const HEARTBEAT: Duration = Duration::from_secs(12);

type Msg = Result<Value, String>;
type Grants = BTreeMap<String, String>;

// The kernel closes the non-inheritable handle even on an unclean host exit.
fn attach(child: &Child) -> Result<OwnedHandle, String> {
    unsafe {
        let raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let job = OwnedHandle::from_raw_handle(raw);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            raw,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        ) == 0
            || AssignProcessToJobObject(raw, child.as_raw_handle()) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(job)
    }
}

fn memory(job: &OwnedHandle) -> f32 {
    // Query process tree (py.exe launches a separate Python process).
    #[repr(C)]
    struct Members {
        count: u32,
        returned: u32,
        ids: [usize; 64],
    }
    let mut members = Members {
        count: 0,
        returned: 0,
        ids: [0; 64],
    };
    let mut total = 0f32;
    unsafe {
        if QueryInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicProcessIdList,
            (&raw mut members).cast(),
            size_of_val(&members) as u32,
            std::ptr::null_mut(),
        ) == 0
        {
            return 0.;
        }
        for &id in members.ids.iter().take(members.returned as usize) {
            let raw = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, id as u32);
            if !raw.is_null() {
                let _handle = OwnedHandle::from_raw_handle(raw);
                let mut stats = PROCESS_MEMORY_COUNTERS_EX2::default();
                let size = size_of_val(&stats) as u32;
                let ptr = (&raw mut stats).cast::<PROCESS_MEMORY_COUNTERS>();
                if K32GetProcessMemoryInfo(raw, ptr, size) != 0 && stats.PrivateWorkingSetSize != 0
                {
                    total += stats.PrivateWorkingSetSize as f32 / 1048576.;
                } else if K32GetProcessMemoryInfo(
                    raw,
                    ptr,
                    size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                ) != 0
                {
                    total += stats.WorkingSetSize as f32 / 1048576.;
                }
            }
        }
    }
    total
}

fn read_frame(reader: &mut impl BufRead) -> Msg {
    let mut line = Vec::new();
    reader
        .take(MAX_FRAME as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?;
    if line.len() > MAX_FRAME {
        return Err("Сообщение мода превышает 64 КиБ".into());
    }
    if !line.ends_with(b"\n") {
        return Err("Мод закрыл канал связи".into());
    }
    let msg: Value =
        serde_json::from_slice(&line).map_err(|e| format!("Некорректный JSON мода · {e}"))?;
    if !msg["type"]
        .as_str()
        .is_some_and(|s| !s.is_empty() && s.len() <= 64)
    {
        return Err("В сообщении нет поля type".into());
    }
    Ok(msg)
}

struct Worker {
    child: Child,
    job: Option<OwnedHandle>,
    _stage: Stage,
    tx: SyncSender<Vec<u8>>,
    rx: Receiver<Msg>,
    started: Instant,
    last_ping: Option<Instant>,
    failure: Option<String>,
}
impl Worker {
    fn launch(root: &Path, package: Package) -> Result<Self, String> {
        let data = root.join("data");
        pkg::dir(&data)?;
        let data = data.join(&package.meta.id);
        pkg::dir(&data)?;
        let stage = Stage::extract(&root.join("runtime"), &package)?;
        let program = stage.0.join(&package.entry);
        let mut cmd = if package.entry.to_ascii_lowercase().ends_with(".py") {
            let mut cmd = Command::new("py.exe");
            cmd.args(["-3", "-E", "-B", "-u", "-X", "utf8"])
                .arg(program);
            cmd
        } else {
            Command::new(program)
        };
        let mut child = cmd
            .current_dir(&stage.0)
            .env("NOVA_MOD_DATA", &data)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Не удалось запустить мод · {e}"))?;
        let job = attach(&child).map_err(|e| {
            let _ = child.kill();
            let _ = child.wait();
            format!("Не удалось подключить процесс мода · {e}")
        })?;
        let out = child.stdout.take().unwrap();
        let mut input = child.stdin.take().unwrap();
        let (tx, inbox) = mpsc::sync_channel::<Vec<u8>>(24);
        let (events, rx) = mpsc::sync_channel(32);
        let mut w = Self {
            child,
            job: Some(job),
            _stage: stage,
            tx,
            rx,
            started: Instant::now(),
            last_ping: None,
            failure: None,
        };
        // Slow or broken pipes must never block the render loop.
        thread::Builder::new()
            .name("mod-out".into())
            .spawn(move || {
                let mut reader = BufReader::new(out);
                loop {
                    let event = read_frame(&mut reader);
                    let failed = event.is_err();
                    if events.send(event).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        thread::Builder::new()
            .name("mod-in".into())
            .spawn(move || {
                for bytes in inbox {
                    if input.write_all(&bytes).and_then(|_| input.flush()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        w.send(&json!({"type":"init","api":1,"id":package.meta.id,"kind":package.meta.kind}));
        Ok(w)
    }
    fn send(&mut self, v: &Value) {
        if self.failure.is_some() {
            return;
        }
        if let Ok(mut bytes) = serde_json::to_vec(v) {
            bytes.push(b'\n');
            if bytes.len() <= MAX_FRAME && self.tx.try_send(bytes).is_err() {
                self.failure = Some("Мод не принимает команды".into())
            }
        }
    }
    fn drain(
        &mut self,
        entry: &mut Entry,
        events: &mut Vec<(String, Value)>,
    ) -> Result<(), String> {
        if let Some(e) = self.failure.take() {
            return Err(e);
        }
        if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("Мод завершился · {}", status.code().unwrap_or(-1)));
        }
        for _ in 0..16 {
            let msg = match self.rx.try_recv() {
                Ok(msg) => msg?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return Err("Мод отключён от канала связи".into());
                }
            };
            match msg["type"].as_str() {
                Some("ready") if self.last_ping.is_none() => {
                    self.last_ping = Some(Instant::now());
                    entry.running = true;
                }
                Some("ready") => return Err("Повторное сообщение ready".into()),
                _ if self.last_ping.is_none() => {
                    return Err("Первым сообщением мода должно быть ready".into());
                }
                Some("ping") => {
                    self.last_ping = Some(Instant::now());
                    continue;
                }
                _ => {}
            }
            events.push((entry.id.clone(), msg))
        }
        match self.last_ping {
            None if self.started.elapsed() > START => Err("Мод не запустился за 8 с".into()),
            Some(t) if t.elapsed() > HEARTBEAT => Err("Мод не отвечает дольше 12 с".into()),
            _ => Ok(()),
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.job.take());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Manager {
    pub entries: Vec<Entry>,
    pub catalog: Vec<Entry>,
    pub errors: Vec<String>,
    pub safe: bool,
    pub root: PathBuf,
    grants: Grants,
    workers: BTreeMap<String, Worker>,
    measured: Instant,
}

fn enumerate(dir: &Path, errors: &mut Vec<String>) -> Vec<PathBuf> {
    if !dir.exists() {
        return vec![];
    }
    let mut files = Vec::new();
    let read = pkg::dir(dir).and_then(|_| fs::read_dir(dir).map_err(|e| e.to_string()));
    match read {
        Ok(iter) => {
            for path in iter.take(512).flatten().map(|x| x.path()) {
                if path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("novamod"))
                {
                    files.push(path)
                }
            }
        }
        Err(e) => errors.push(e),
    }
    files.sort();
    files
}
fn scan(folder: &Path, installed: bool, errors: &mut Vec<String>) -> Vec<Entry> {
    let mut entries = Vec::new();
    let limit = if installed {
        MAX_INSTALLED
    } else {
        MAX_CATALOG
    };
    for path in enumerate(folder, errors).into_iter().take(limit) {
        let name = path.file_name().unwrap().to_string_lossy();
        match inspect(&path) {
            Ok(e) if !installed || name == format!("{}.novamod", e.id) => entries.push(e),
            Ok(_) => errors.push(format!("{name} · неверное имя установленного пакета")),
            Err(e) => errors.push(format!("{name} · {e}")),
        }
    }
    entries
}
impl Manager {
    pub fn new(root: PathBuf, safe: bool) -> Self {
        let root = std::path::absolute(&root).unwrap_or(root);
        let mut m = Self {
            root,
            safe,
            entries: vec![],
            catalog: vec![],
            errors: vec![],
            grants: Grants::new(),
            workers: BTreeMap::new(),
            measured: Instant::now(),
        };
        if !m.root.exists() {
            return m;
        }
        if let Err(err) = pkg::dir(&m.root) {
            m.errors.push(err);
            return m;
        }
        let path = m.root.join("enabled.json");
        if path.exists() {
            match pkg::regular(&path, 64 * 1024)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Grants>(&bytes).ok())
            {
                Some(g) => m.grants = g,
                None => m
                    .errors
                    .push("Список доверенных версий повреждён. Моды выключены.".into()),
            }
        }
        m.entries = scan(&m.root.join("packages"), true, &mut m.errors);
        if !safe {
            let approved = std::mem::take(&mut m.grants);
            for i in 0..m.entries.len() {
                let e = &m.entries[i];
                let Some(hash) = approved.get(&e.id) else {
                    continue;
                };
                if &e.hash != hash {
                    m.entries[i].error = "Файл изменился. Подтверди новую версию.".into();
                } else if let Err(error) = m.start(i, hash) {
                    m.entries[i].error = error;
                }
            }
            if m.grants != approved
                && let Err(err) = m.persist()
            {
                m.errors.push(err)
            }
        }
        m
    }
    fn persist(&self) -> Result<(), String> {
        pkg::dir(&self.root)?;
        let path = self.root.join("enabled.json");
        let bytes = serde_json::to_vec(&self.grants).map_err(|e| e.to_string())?;
        pkg::save(&path, &bytes)
    }
    fn start(&mut self, i: usize, hash: &str) -> Result<(), String> {
        if self.safe {
            return Err("В безопасном режиме запуск модов отключён".into());
        }
        let e = &mut self.entries[i];
        if e.hash != hash {
            return Err("Проверь версию мода ещё раз".into());
        }
        if self.workers.contains_key(&e.id) {
            return Ok(());
        }
        if self.workers.len() >= MAX_RUNNING {
            return Err("Уже запущено 16 модов".into());
        }
        let package = pkg::load(&e.path)?;
        if package.meta.hash != hash || package.meta.id != e.id {
            return Err("Пакет изменился. Обнови список и проверь версию.".into());
        }
        let worker = Worker::launch(&self.root, package)?;
        self.workers.insert(e.id.clone(), worker);
        self.grants.insert(e.id.clone(), e.hash.clone());
        e.enabled = true;
        e.error.clear();
        Ok(())
    }
    fn stop(&mut self, i: usize) {
        let e = &mut self.entries[i];
        self.workers.remove(&e.id);
        self.grants.remove(&e.id);
        e.running = false;
        e.enabled = false;
        e.memory_mb = 0.;
    }
    fn index(&self, id: &str) -> Result<usize, String> {
        self.entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| "Мод не найден".into())
    }
    pub fn enable(&mut self, id: &str, hash: &str) -> Result<(), String> {
        let i = self.index(id)?;
        self.start(i, hash)?;
        if let Err(error) = self.persist() {
            self.stop(i);
            return Err(error);
        }
        Ok(())
    }
    pub fn disable(&mut self, id: &str) -> Result<(), String> {
        let i = self.index(id)?;
        self.stop(i);
        self.persist()
    }
    pub fn stop_all(&mut self) {
        for i in 0..self.entries.len() {
            self.stop(i)
        }
        self.grants.clear();
        if let Err(e) = self.persist() {
            self.errors.push(e)
        }
    }
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        let i = self.index(id)?;
        self.disable(id)?;
        fs::remove_file(&self.entries[i].path).map_err(|e| e.to_string())?;
        self.entries.remove(i);
        Ok(())
    }
    #[cfg(test)]
    pub fn install(&mut self, path: &Path) -> Result<String, String> {
        self.import(path, None)
    }
    pub fn install_checked(&mut self, path: &Path, hash: &str) -> Result<String, String> {
        self.import(path, Some(hash))
    }
    fn import(&mut self, path: &Path, checked: Option<&str>) -> Result<String, String> {
        let mut p = pkg::load(path)?;
        if checked.is_some_and(|v| v != p.meta.hash) {
            return Err("Содержимое изменилось. Проверь пакет ещё раз.".into());
        }
        let id = p.meta.id.clone();
        let folder = self.root.join("packages");
        pkg::dir(&self.root)?;
        pkg::dir(&folder)?;
        p.meta.path = folder.join(format!("{id}.novamod"));
        let prior = self.index(&id).ok();
        if let Some(i) = prior {
            if checked.is_none() {
                return Err("Для замены мода подтверди обновление".into());
            }
            if self.entries[i].hash == p.meta.hash {
                return Err("Эта версия уже установлена".into());
            }
            self.disable(&id)?;
        } else {
            if self.entries.len() >= MAX_INSTALLED {
                return Err("Установлено 64 мода".into());
            }
            if p.meta.path.try_exists().map_err(|e| e.to_string())? {
                return Err("Файл уже существует. Проверь папку пакетов.".into());
            }
            if self.grants.remove(&id).is_some() {
                self.persist()?
            }
        }
        pkg::save(&p.meta.path, &p.source)?;
        if let Some(i) = prior {
            self.entries[i] = p.meta
        } else {
            self.entries.push(p.meta)
        }
        Ok(id)
    }
    pub fn refresh(&mut self) {
        self.errors.clear();
        let mut fresh = scan(&self.root.join("packages"), true, &mut self.errors);
        let mut revoked = false;
        for i in 0..self.entries.len() {
            let e = &self.entries[i];
            if let Some(next) = fresh.iter_mut().find(|n| n.id == e.id && n.hash == e.hash) {
                *next = e.clone();
            } else if e.enabled {
                self.stop(i);
                revoked = true;
            }
        }
        self.entries = fresh;
        if revoked && let Err(e) = self.persist() {
            self.errors.push(e)
        }
        let folder = self.root.join("catalog");
        if let Err(e) = pkg::dir(&self.root).and_then(|_| pkg::dir(&folder)) {
            self.errors.push(e)
        }
        self.catalog = scan(&folder, false, &mut self.errors);
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            self.catalog
                .extend(scan(&dir.join("Workshop"), false, &mut self.errors))
        }
        let mut seen = BTreeSet::new();
        self.catalog.retain(|e| seen.insert(e.hash.clone()));
    }
    pub fn send(&mut self, id: &str, v: &Value) {
        if let Some(w) = self.workers.get_mut(id) {
            w.send(v)
        }
    }
    pub fn broadcast(&mut self, v: &Value) {
        // Lifecycle transitions can happen before the first ready frame. They
        // follow init in the same ordered pipe. Snapshot updates can wait.
        let transition = matches!(v["type"].as_str(), Some("game.started" | "game.ended"));
        for w in self.workers.values_mut() {
            if transition || w.last_ping.is_some() {
                w.send(v)
            }
        }
    }
    pub fn tick(&mut self) -> Vec<(String, Value)> {
        let mut out = vec![];
        if self.workers.is_empty() {
            return out;
        }
        let measure = self.measured.elapsed() >= Duration::from_secs(2);
        if measure {
            self.measured = Instant::now()
        }
        let mut revoked = false;
        for i in 0..self.entries.len() {
            let e = &mut self.entries[i];
            let Some(w) = self.workers.get_mut(&e.id) else {
                continue;
            };
            let before = out.len();
            if let Err(error) = w.drain(e, &mut out) {
                out.truncate(before);
                e.error = error;
                self.stop(i);
                revoked = true;
            } else if measure && let Some(job) = &w.job {
                e.memory_mb = memory(job)
            }
        }
        if revoked && let Err(e) = self.persist() {
            self.errors.push(e)
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "nova-mod-check-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
        fn write(&self, source: &str) -> PathBuf {
            let path = self.0.join("sample.novamod");
            let record = json!({
                "api":1,"id":"sample","title":"Спорт","version":"1.0.0","author":"Test",
                "description":"Test plugin","kind":"service","entry":"run.py",
                "files":{"run.py":STANDARD.encode(source),"assets/a.txt":STANDARD.encode("A")}
            });
            fs::write(&path, record.to_string()).unwrap();
            path
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn pipe_rejects_malformed_or_excessive_frames() {
        for data in [
            "",
            "\n",
            "[]\n",
            "{}\n",
            "false\n",
            "{\"type\":1}\n",
            "{\"type\":\"ready\"}",
        ] {
            assert!(read_frame(&mut data.as_bytes()).is_err());
        }
        let large = vec![b'a'; MAX_FRAME * 2];
        let mut input = large.as_slice();
        assert!(read_frame(&mut input).is_err());
        assert_eq!(input.len(), MAX_FRAME - 1);
        assert_eq!(
            read_frame(&mut b"{\"type\":\"ping\"}\r\n".as_slice()).unwrap()["type"],
            "ping"
        );
    }
    #[test]
    fn install_is_inert_and_update_is_bound_to_reviewed_bytes() {
        let t = Temp::new();
        let mut m = Manager::new(t.0.clone(), false);
        let path = t.write("# harmless sample");
        let before = inspect(&path).unwrap();
        assert_eq!(m.install(&path).unwrap(), "sample");
        assert!(!m.entries[0].enabled);
        assert!(!t.0.join("runtime").exists());
        assert!(m.enable("sample", "wrong").is_err());
        let new = t.write("# another edition");
        let hash = inspect(&new).unwrap().hash;
        assert!(m.install(&new).is_err());
        assert!(m.install_checked(&new, &before.hash).is_err());
        assert_eq!(inspect(&m.entries[0].path).unwrap().hash, before.hash);
        m.install_checked(&new, &hash).unwrap();
        assert!(!m.entries[0].enabled);
        assert!(m.enable("sample", &before.hash).is_err());
        fs::write(
            t.0.join("enabled.json"),
            json!({"sample":before.hash}).to_string(),
        )
        .unwrap();
        let mut m = Manager::new(t.0.clone(), false);
        assert!(!m.entries[0].enabled && !m.entries[0].error.is_empty());
        assert!(m.grants.is_empty());
        let new = t.write("# tampered");
        fs::copy(new, &m.entries[0].path).unwrap();
        assert!(m.enable("sample", &hash).is_err());
        assert!(!t.0.join("runtime").exists());
        m.remove("sample").unwrap();
        assert!(m.entries.is_empty());
    }
    #[test]
    fn safe_mode_ignores_grants_and_never_starts_code() {
        let t = Temp::new();
        let mut m = Manager::new(t.0.clone(), true);
        let path = t.write("# safe mode test");
        m.install(&path).unwrap();
        let hash = inspect(&path).unwrap().hash;
        fs::write(t.0.join("enabled.json"), json!({"sample":hash}).to_string()).unwrap();
        let mut m = Manager::new(t.0.clone(), true);
        assert!(!m.entries[0].enabled && !m.entries[0].running);
        assert_eq!(
            serde_json::from_slice::<Grants>(&fs::read(t.0.join("enabled.json")).unwrap())
                .unwrap()
                .get("sample"),
            Some(&hash)
        );
        assert!(m.enable("sample", &hash).is_err());
        assert!(m.tick().is_empty());
        m.stop_all();
        assert_eq!(fs::read_to_string(t.0.join("enabled.json")).unwrap(), "{}");
        assert!(!t.0.join("runtime").exists());
    }
    #[test]
    fn catalog_skips_invalid_packages_and_never_runs_install_hooks() {
        let t = Temp::new();
        let catalog = t.0.join("catalog");
        fs::create_dir(&catalog).unwrap();
        let path = t.write("# sample");
        let hash = inspect(&path).unwrap().hash;
        fs::copy(&path, catalog.join("a.novamod")).unwrap();
        fs::copy(&path, catalog.join("duplicate.novamod")).unwrap();
        fs::write(catalog.join("invalid.novamod"), b"bad").unwrap();
        let mut m = Manager::new(t.0.clone(), false);
        m.refresh();
        assert_eq!(m.catalog.iter().filter(|e| e.hash == hash).count(), 1);
        assert!(m.errors.iter().any(|s| s.contains("invalid.novamod")));
        assert!(m.entries.is_empty() && m.workers.is_empty());
    }
}

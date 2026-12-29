//! Only stable, newer x64 packages signed by the embedded release key are eligible.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ring::{digest, signature};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
const RELEASE: &str = "https://github.com/Kweekov/NOVA/releases";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const KEY: &[u8] = include_bytes!("../assets/update.pub");
const MAX: u64 = 96 * 1024 * 1024;
type Result<T> = std::result::Result<T, &'static str>;
#[derive(serde::Deserialize)]
struct Manifest {
    version: String,
    sha256: String,
    signature: String,
}
fn version(s: &str) -> Option<[u32; 3]> {
    let mut parts = s.split('.');
    let mut out = [0; 3];
    for n in &mut out {
        let text = parts.next()?;
        *n = text.parse().ok()?;
        if n.to_string() != text {
            return None;
        }
    }
    parts.next().is_none().then_some(out)
}
fn verify(m: &Manifest, key: &[u8]) -> Result<bool> {
    let new = version(&m.version).ok_or("Неверная версия")?;
    if m.sha256.len() != 64 || !m.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Неверная сумма");
    }
    let msg = format!("NOVA-Windows-x64\n{}\n{}\n", m.version, m.sha256);
    let sig = STANDARD
        .decode(&m.signature)
        .map_err(|_| "Неверная подпись")?;
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(msg.as_bytes(), &sig)
        .map_err(|_| "Подпись не подтверждена")?;
    Ok(new > version(VERSION).unwrap())
}
fn fetch(url: &str, max: u64) -> Result<Vec<u8>> {
    if let Ok(data) = request(url, max) {
        return Ok(data);
    }
    // Some networks allow the GitHub API but reset the release assets CDN.
    // The fallback is a fixed repo and filename, subject to the same signature,
    // monotonic version, size and digest checks as the main endpoint.
    let name = if max == MAX {
        "NOVA-10-Setup-x64.exe"
    } else {
        "update.json"
    };
    let fallback = format!("https://api.github.com/repos/Kweekov/NOVA/contents/{name}?ref=updates");
    request(&fallback, max)
}
fn request(url: &str, max: u64) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(if max == MAX { 180 } else { 20 })))
        .build()
        .into();
    let mut reply = agent
        .get(url)
        .header("User-Agent", "NOVA-Windows")
        .header(
            "Accept",
            if url.starts_with("https://api.github.com/") {
                "application/vnd.github.raw+json"
            } else {
                "*/*"
            },
        )
        .call()
        .map_err(|e| {
            #[cfg(test)]
            eprintln!("request error: {e}");
            let _ = e;
            "GitHub недоступен. Повторить позже"
        })?;
    if !reply.status().is_success() {
        return Err("Релиз недоступен");
    }
    let mut data = Vec::new();
    reply
        .body_mut()
        .as_reader()
        .take(max + 1)
        .read_to_end(&mut data)
        .map_err(|_| "Ошибка загрузки")?;
    if data.is_empty() || data.len() as u64 > max {
        return Err("Неверный размер файла");
    }
    Ok(data)
}
fn matches(bytes: &[u8], expected: &str) -> bool {
    let sum = digest::digest(&digest::SHA256, bytes);
    sum.as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
        == expected
}
struct Package {
    path: PathBuf,
    manifest: Manifest,
}
fn download() -> Result<Option<Package>> {
    let bytes = fetch(&format!("{RELEASE}/latest/download/update.json"), 4096)?;
    let m: Manifest = serde_json::from_slice(&bytes).map_err(|_| "Неверное описание релиза")?;
    if !verify(&m, KEY)? {
        return Ok(None);
    }
    let data = fetch(
        &format!("{RELEASE}/download/v{}/NOVA-10-Setup-x64.exe", m.version),
        MAX,
    )?;
    if !matches(&data, &m.sha256) {
        return Err("Ошибка проверки установщика");
    }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Нет папки приложения")?)
        .join("NOVA")
        .join("updates");
    let err = "Не удалось сохранить обновление";
    fs::create_dir_all(&dir).map_err(|_| err)?;
    let path = dir.join(format!("NOVA-{}-{}.exe", m.version, &m.sha256[..16]));
    if !fs::read(&path).is_ok_and(|bytes| matches(&bytes, &m.sha256)) {
        let temp = dir.join(format!("nova-{}.part", std::process::id()));
        let mut f = fs::File::create_new(&temp).map_err(|_| err)?;
        f.write_all(&data).map_err(|_| err)?;
        drop(f);
        fs::rename(temp, &path).map_err(|_| err)?;
    }
    Ok(Some(Package { path, manifest: m }))
}
#[derive(Default)]
pub struct Updater {
    job: Option<mpsc::Receiver<Result<Option<Package>>>>,
    package: Option<Package>,
    checked: Option<Instant>,
    pub restart: bool,
    pub label: String,
}
impl Updater {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn ready(&self) -> bool {
        self.package.is_some()
    }
    pub fn check(&mut self) {
        if crate::test_profile::enabled() {
            self.label = "Тестовая версия · обновления отключены".into();
            return;
        }
        if self.busy() || self.ready() {
            return;
        }
        self.label = "Проверяю GitHub…".into();
        self.checked = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(download());
        });
    }
    pub fn tick(&mut self, auto: bool) -> bool {
        if auto && self.checked.is_none_or(|t| t.elapsed().as_secs() >= 86400) {
            self.check()
        }
        let Some(rx) = &self.job else { return false };
        let result = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return false,
            _ => Err("Проверка прервана"),
        };
        self.job = None;
        match result {
            Err(e) => self.label = e.into(),
            Ok(None) => self.label = "Установлена последняя версия".into(),
            Ok(Some(p)) => {
                self.label = format!("NOVA {} готова к установке", p.manifest.version);
                self.package = Some(p);
                return true;
            }
        }
        false
    }
    pub fn install(&self) {
        use std::os::windows::fs::OpenOptionsExt;
        let Some(pkg) = &self.package else { return };
        if verify(&pkg.manifest, KEY) != Ok(true) {
            return;
        }
        // Keep writes and renames excluded until Windows has opened the verified file.
        let Ok(mut f) = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&pkg.path)
        else {
            return;
        };
        let mut bytes = Vec::new();
        if (&mut f).take(MAX + 1).read_to_end(&mut bytes).is_err()
            || !matches(&bytes, &pkg.manifest.sha256)
        {
            return;
        }
        let mut cmd = std::process::Command::new(&pkg.path);
        cmd.args(["/VERYSILENT", "/NORESTART", "/SP-", "/SUPPRESSMSGBOXES"]);
        if self.restart {
            cmd.arg("/NOVARESTART=1");
        }
        let _ = cmd.spawn();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test]
    fn version_and_signature() {
        assert!(version("8.10.0") > version("8.2.0"));
        for bad in ["9.9", "9.9.9/other", "8.3.0-rc", "8.03.1", "8.3.0.2"] {
            assert_eq!(version(bad), None);
        }
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let k = key.public_key().as_ref();
        for v in ["0.0.1", VERSION, "999.0.0"] {
            let sha256 =
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string();
            assert!(matches(b"abc", &sha256));
            assert!(!matches(b"abd", &sha256));
            let signature = STANDARD.encode(
                key.sign(format!("NOVA-Windows-x64\n{v}\n{sha256}\n").as_bytes())
                    .as_ref(),
            );
            let mut m = Manifest {
                version: v.into(),
                sha256,
                signature,
            };
            assert_eq!(verify(&m, k), Ok(v == "999.0.0"));
            assert!(verify(&m, KEY).is_err());
            m.sha256.replace_range(0..1, "0");
            assert!(verify(&m, k).is_err());
        }
    }
    #[test]
    fn release_probe() {
        if std::env::var_os("NOVA_TEST_RELEASE").is_none() {
            return;
        }
        let bytes = fetch(&format!("{RELEASE}/latest/download/update.json"), 4096).unwrap();
        let m: Manifest = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(m.version, VERSION);
        assert_eq!(verify(&m, KEY), Ok(false));
        let data = fetch(
            &format!("{RELEASE}/download/v{VERSION}/NOVA-10-Setup-x64.exe"),
            MAX,
        )
        .unwrap();
        assert!(matches(&data, &m.sha256));
    }
}

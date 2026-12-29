//! Package parser and staging. Inspection never starts an executable or unpacks a file.
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::digest::{SHA256, digest};
use serde::{
    Deserialize, Deserializer,
    de::{Error, MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
};

pub(crate) const MAX_SIZE: u64 = 32 * 1024 * 1024;
const MAX_FILES: usize = 128;
const MAX_DECODED: usize = 24 * 1024 * 1024;

#[derive(Clone, Default, Debug)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: String,
    pub hash: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub running: bool,
    pub error: String,
    pub memory_mb: f32,
}

#[derive(Deserialize)]
struct Manifest {
    api: u32,
    id: String,
    title: String,
    version: String,
    author: String,
    description: String,
    kind: String,
    entry: String,
    #[serde(deserialize_with = "decode_files")]
    files: BTreeMap<String, Vec<u8>>,
}

pub(crate) struct Package {
    pub meta: Entry,
    pub source: Vec<u8>,
    pub entry: String,
    files: BTreeMap<String, Vec<u8>>,
}

fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

pub(crate) fn valid_id(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name.as_bytes()[0].is_ascii_lowercase()
        && !reserved(name)
        && name.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn valid_name(name: &str) -> bool {
    name.len() <= 128
        && name.split('/').count() <= 8
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.ends_with('.')
                && !reserved(part)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        })
}

fn decode_files<'de, D: Deserializer<'de>>(de: D) -> Result<BTreeMap<String, Vec<u8>>, D::Error> {
    struct Files;
    impl<'de> Visitor<'de> for Files {
        type Value = BTreeMap<String, Vec<u8>>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("files с именами файлов и данными Base64")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut out = BTreeMap::new();
            let mut names = BTreeSet::new();
            let mut total = 0;
            while let Some(name) = map.next_key::<String>()? {
                if out.len() >= MAX_FILES {
                    return Err(M::Error::custom("В пакете больше 128 файлов"));
                }
                if !valid_name(&name) || !names.insert(name.to_ascii_lowercase()) {
                    return Err(M::Error::custom("Недопустимое или повторное имя файла"));
                }
                let b64 = map.next_value::<String>()?;
                let data = STANDARD
                    .decode(b64)
                    .map_err(|_| M::Error::custom("Неверная кодировка Base64"))?;
                total += data.len();
                if total > MAX_DECODED {
                    return Err(M::Error::custom("Размер содержимого превышает 24 МиБ"));
                }
                out.insert(name, data);
            }
            for name in &names {
                if name
                    .match_indices('/')
                    .any(|(i, _)| names.contains(&name[..i]))
                {
                    return Err(M::Error::custom("Имя файла совпадает с именем каталога"));
                }
            }
            Ok(out)
        }
    }
    de.deserialize_map(Files)
}

fn label(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.len() <= max * 4
        && s.chars().count() <= max
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

pub(crate) fn regular(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || meta.len() > limit
    {
        return Err("Ожидается обычный файл допустимого размера без ссылок".into());
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > limit {
        return Err("Слишком большой файл".into());
    }
    Ok(bytes)
}

pub(crate) fn load(path: &Path) -> Result<Package, String> {
    if !path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("novamod"))
    {
        return Err("Нужен файл .novamod".into());
    }
    let source = regular(path, MAX_SIZE)?;
    let manifest: Manifest = serde_json::from_slice(
        source.strip_prefix(&[239, 187, 191]).unwrap_or(&source),
    )
    .map_err(|e| {
        format!(
            "Ошибка манифеста · {}",
            e.to_string().chars().take(120).collect::<String>()
        )
    })?;
    let Manifest {
        api,
        id,
        title,
        author,
        version,
        description,
        kind,
        entry,
        files,
    } = manifest;
    if api != 1 {
        return Err("Поддерживается NOVA Mod API 1".into());
    }
    if !valid_id(&id) {
        return Err("Недопустимый id мода".into());
    }
    if !label(&title, 80)
        || !label(&author, 80)
        || !label(&version, 32)
        || !label(&description, 600)
    {
        return Err("Проверь название, автора, версию и описание".into());
    }
    if !matches!(
        kind.as_str(),
        "player"
            | "mix"
            | "auto"
            | "profiles"
            | "system"
            | "launch"
            | "game"
            | "dock"
            | "island"
            | "settings"
            | "menu"
            | "shell"
            | "widget"
            | "service"
    ) {
        return Err("Неизвестная область интерфейса".into());
    }
    let ext = entry.to_ascii_lowercase();
    if entry.contains('/')
        || !(ext.ends_with(".exe") || ext.ends_with(".py"))
        || !files.get(&entry).is_some_and(|v| !v.is_empty())
    {
        return Err("Укажи файл запуска .exe или .py в корне пакета".into());
    }
    let hash = digest(&SHA256, &source)
        .as_ref()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    Ok(Package {
        meta: Entry {
            id,
            title,
            version,
            author,
            description,
            kind,
            hash,
            path: path.to_owned(),
            ..Default::default()
        },
        source,
        entry,
        files,
    })
}

pub fn inspect(path: &Path) -> Result<Entry, String> {
    Ok(load(path)?.meta)
}

pub(crate) fn dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("Папка модов не должна быть ссылкой".into());
    }
    Ok(())
}

fn nonce() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{}-{now}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

pub(crate) fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", nonce()));
    let mut f = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let result = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    result.and_then(|_| fs::rename(&tmp, path)).map_err(|e| {
        let _ = fs::remove_file(tmp);
        e.to_string()
    })
}

// A new private directory per launch avoids stale executables or added sidecar files.
pub(crate) struct Stage(pub PathBuf);
impl Stage {
    pub fn extract(base: &Path, p: &Package) -> Result<Self, String> {
        dir(base)?;
        let root = base.join(nonce());
        fs::create_dir(&root).map_err(|e| e.to_string())?;
        let stage = Self(root);
        for (name, bytes) in &p.files {
            let mut path = stage.0.clone();
            let mut parts = name.split('/').peekable();
            while let Some(part) = parts.next() {
                path.push(part);
                if parts.peek().is_some() {
                    dir(&path)?;
                }
            }
            let mut f = fs::File::create_new(path).map_err(|e| e.to_string())?;
            f.write_all(bytes).map_err(|e| e.to_string())?;
        }
        Ok(stage)
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn archive_paths_cannot_escape_or_alias_windows_names() {
        for name in [
            "",
            "/tmp/file",
            "../go",
            "a/../run",
            "a/./b",
            "a//b",
            "a/",
            "a/x.",
            "C:file",
            "stream:ads",
            "dir\\name",
            "dir/CON.txt",
            "com1",
            "aux",
            "LPT9.py",
            "bad name",
            "\\\\server\\share",
            "link~1",
            "dir/NUL.dll",
            "dir/PRN",
            "dir/COM¹.txt",
        ] {
            assert!(!valid_name(name), "{name}");
        }
        assert!(valid_name("resources-1/dark_bg.png"));
        for name in [
            "nul", "aux", "x--y", "a:", "com1", "-file", "x-", "NOVA", "",
        ] {
            assert!(!valid_id(name))
        }
        assert!(valid_id("clock-1"));
    }
    #[test]
    fn duplicate_entries_conflicts_and_invalid_base64_fail_before_unpacking() {
        let base = r#"{"api":1,"id":"abc","title":"A","version":"1","author":"B","description":"C","kind":"player","entry":"run.py","files":{EXTRA}}"#;
        for file in [
            r#""run.py":"YQ==","run.py":"Yg==""#,
            r#""run.py":"YQ==","RUN.PY":"Yg==""#,
            r#""run.py":"YQ==","RUN.py/picture.png":"Yg==""#,
            r#""run.py":"@!""#,
        ] {
            assert!(serde_json::from_str::<Manifest>(&base.replace("EXTRA", file)).is_err());
        }
        let mut value =
            serde_json::from_str::<serde_json::Value>(&base.replace("EXTRA", "")).unwrap();
        for i in 0..=MAX_FILES {
            value["files"][format!("file{i}")] = json!("YQ==")
        }
        assert!(serde_json::from_value::<Manifest>(value).is_err());
    }
}

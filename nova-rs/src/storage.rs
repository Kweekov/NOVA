//! Small, independent snapshots of the last readable preferences and layout.
use serde::de::DeserializeOwned;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

fn parse<T: DeserializeOwned>(data: &[u8]) -> Option<T> {
    serde_json::from_slice(data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data)).ok()
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Option<T> {
    [path, &path.with_extension("json.bak")]
        .into_iter()
        .find_map(|file| parse(&fs::read(file).ok()?))
}

fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        path.extension().unwrap().to_string_lossy(),
        std::process::id()
    ));
    let mut file = fs::File::create(&tmp)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)
}

pub fn save<T: DeserializeOwned>(path: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let backup = path.with_extension("json.bak");
    let old = match fs::read(path) {
        Ok(v) => Some(v),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    if let Some(bytes) = old.as_deref() {
        if bytes == data && backup.is_file() {
            return Ok(());
        }
        if parse::<T>(bytes).is_some() {
            replace(&backup, bytes)?;
        } else {
            // Keep the original for manual recovery. Never rotate it into .bak.
            replace(&path.with_extension("broken.json"), bytes)?;
        }
    }
    if !backup.is_file() {
        replace(&backup, data)?;
    }
    if old.as_deref() != Some(data) {
        replace(path, data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn survives_truncation_missing_file_and_repeat_saves() {
        let dir = std::env::temp_dir().join(format!(
            "nova-qa-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("config.json");
        save::<u16>(&path, b"42").unwrap();
        save::<u16>(&path, b"99").unwrap();
        save::<u16>(&path, b"99").unwrap();
        assert_eq!(read::<u16>(&path), Some(99));
        fs::write(&path, b"{").unwrap();
        assert_eq!(read::<u16>(&path), Some(42));
        save::<u16>(&path, b"42").unwrap();
        assert_eq!(fs::read(path.with_extension("broken.json")).unwrap(), b"{");
        fs::remove_file(&path).unwrap();
        assert_eq!(read::<u16>(&path), Some(42));
        fs::remove_dir_all(dir).unwrap();
    }
}

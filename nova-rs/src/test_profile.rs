//! Local test build. Clone settings once, never write to the installed profile.
use std::{fs, io, path::Path};
use windows_sys::{Win32::UI::WindowsAndMessaging::*, core::w};
pub const fn enabled() -> bool {
    cfg!(feature = "lab")
}

pub fn old_running() -> bool {
    unsafe {
        if FindWindowW(w!("NOVA.7.NotificationArea"), w!("NOVA 9")).is_null() {
            return false;
        }
        MessageBoxW(
            std::ptr::null_mut(),
            w!(
                "Сначала закрой NOVA 9 через значок в трее → «Выйти из NOVA». Затем снова открой NOVA 10. Настройки останутся в отдельной копии."
            ),
            w!("NOVA 10 · Тестовая версия"),
            MB_ICONINFORMATION,
        );
    }
    true
}
fn copy_once(old: &Path, new: &Path) -> io::Result<()> {
    let marker = new.join("profile.ready");
    if marker.is_file() {
        return Ok(());
    }
    fs::create_dir_all(new)?;
    for name in [
        "rust-v7.json",
        "desktop-v9.json",
        "rust-v7.json.bak",
        "desktop-v9.json.bak",
    ] {
        let src = old.join(name);
        let dst = new.join(name);
        if src.is_file() && !dst.exists() {
            fs::copy(src, dst)?;
        }
    }
    let widgets = old.join("widgets");
    if widgets.is_dir() {
        let dest = new.join("widgets");
        fs::create_dir_all(&dest)?;
        for f in fs::read_dir(widgets)? {
            let f = f?;
            let out = dest.join(f.file_name());
            if f.file_type()?.is_file()
                && !out.exists()
                && f.file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".nova.lua")
                && f.metadata()?.len() <= 32768
            {
                fs::copy(f.path(), out)?;
            }
        }
    }
    fs::write(marker, b"10")
}
pub fn seed() -> bool {
    let dst = crate::native::folder();
    if !dst.is_absolute() || copy_once(&dst.with_file_name("NOVA"), &dst).is_err() {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                w!(
                    "Не удалось подготовить тестовый профиль NOVA-10-Test. Проверь доступ к папке LocalAppData."
                ),
                w!("NOVA 10"),
                MB_ICONERROR,
            );
        }
        return false;
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_profile_never_reimports_or_copies_trust() {
        let root = std::env::temp_dir().join(format!(
            "nova-copy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let src = root.join("NOVA");
        let dst = root.join("test");
        fs::create_dir_all(src.join("widgets")).unwrap();
        fs::write(src.join("rust-v7.json"), "old").unwrap();
        fs::write(src.join("widgets/one.nova.lua"), "mod").unwrap();
        fs::write(src.join("enabled.json"), "bad").unwrap();
        copy_once(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(dst.join("rust-v7.json")).unwrap(), "old");
        fs::write(dst.join("rust-v7.json"), "new").unwrap();
        copy_once(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(dst.join("rust-v7.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(src.join("rust-v7.json")).unwrap(), "old");
        assert!(!dst.join("enabled.json").exists());
        assert!(dst.join("widgets/one.nova.lua").exists());
        fs::remove_dir_all(root).unwrap();
    }
}

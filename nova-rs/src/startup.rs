//! Same user-scoped shortcut as the NOVA installer. No registry or all-users writes.
use std::{
    ffi::OsString,
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateGuid, CoCreateInstance,
            CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
        },
        UI::Shell::{
            FOLDERID_Startup, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{HSTRING, Interface, w},
};

const NAME: &str = "NOVA (автозапуск).lnk";
fn folder() -> Result<PathBuf, String> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Startup, KF_FLAG_DEFAULT, None)
            .map_err(|_| "Папка автозагрузки Windows недоступна".to_owned())?;
        let dir = PathBuf::from(OsString::from_wide(p.as_wide()));
        CoTaskMemFree(Some(p.0.cast()));
        if !dir.is_absolute() {
            return Err("Не удалось определить путь автозагрузки".into());
        }
        Ok(dir)
    }
}
pub fn enabled() -> bool {
    folder().is_ok_and(|dir| dir.join(NAME).is_file())
}

pub fn set(enabled: bool) -> Result<(), String> {
    if crate::test_profile::enabled() {
        return Err("Тестовая сборка не меняет автозапуск NOVA 9".into());
    }
    // The window may use another COM apartment. Shell links need a dedicated STA.
    std::thread::Builder::new()
        .name("nova-shortcut".into())
        .spawn(move || {
            let dir = folder()?;
            let exe = std::env::current_exe().map_err(|_| "Не удалось найти NOVA".to_owned())?;
            update(&dir, &exe, enabled)
                .map_err(|_| "Не удалось изменить ярлык в папке автозагрузки".to_owned())
        })
        .map_err(|_| "Не удалось настроить автозапуск".to_owned())?
        .join()
        .map_err(|_| "Ошибка автозапуска".to_owned())?
}

fn update(dir: &Path, exe: &Path, enabled: bool) -> Result<(), Box<dyn std::error::Error>> {
    if !dir.is_absolute() || !exe.is_absolute() {
        return Err("Некорректный путь".into());
    }
    let file = dir.join(NAME);
    if !enabled {
        if let Err(e) = fs::remove_file(file) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.into());
            }
        }
        return Ok(());
    }

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    fs::create_dir_all(dir)?;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let temp = dir.join(format!("NOVA-{:?}.lnk", CoCreateGuid()?));
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))?;
        link.SetWorkingDirectory(&HSTRING::from(
            exe.parent().ok_or("Нет папки NOVA")?.as_os_str(),
        ))?;
        link.SetArguments(w!("--startup"))?;
        link.SetDescription(w!("Запуск NOVA в области уведомлений"))?;
        let persist: IPersistFile = link.cast()?;
        let saved = persist.Save(&HSTRING::from(temp.as_os_str()), true);
        drop(persist);
        drop(link);
        if let Err(e) = saved {
            let _ = fs::remove_file(&temp);
            return Err(e.into());
        }
        if let Err(e) = fs::rename(&temp, file) {
            let _ = fs::remove_file(temp);
            return Err(e.into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcut_in_sandbox() {
        let exe = std::env::current_exe().unwrap();
        let dir = exe
            .parent()
            .unwrap()
            .join(format!("test-nova-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        update(&dir, &exe, true).unwrap();
        update(&dir, &exe, true).unwrap();
        let file = dir.join(NAME);
        assert!(file.is_file());
        unsafe {
            use windows::Win32::System::Com::STGM_READ;
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.cast::<IPersistFile>()
                    .unwrap()
                    .Load(&HSTRING::from(file.as_os_str()), STGM_READ)
                    .unwrap();
                let mut out = [0u16; 128];
                link.GetArguments(&mut out).unwrap();
                assert_eq!(
                    String::from_utf16_lossy(&out).trim_end_matches('\0'),
                    "--startup"
                );
            }
            CoUninitialize();
        }
        update(&dir, &exe, false).unwrap();
        update(&dir, &exe, false).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}

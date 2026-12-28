//! Windows library, shortcut icons and session tracking. Discovery, polling and
//! icon extraction are synchronous: keep them off the frame-rendering path.
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::ptr::null_mut;
use std::{fs, mem::size_of};
use windows::Win32::{
    Foundation::CloseHandle,
    Graphics::Gdi::*,
    System::{
        Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Environment::ExpandEnvironmentStringsW,
        Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        RemoteDesktop::ProcessIdToSessionId,
    },
    UI::{
        Shell::{
            CSIDL_COMMON_DESKTOPDIRECTORY, CSIDL_COMMON_PROGRAMS, CSIDL_DESKTOPDIRECTORY,
            CSIDL_PROGRAMS, IShellLinkW, SHDefExtractIconW, SHGetFolderPathW, ShellExecuteW,
            ShellLink,
        },
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON, SW_SHOWNORMAL},
    },
};
use windows::core::{HSTRING, Interface, PCWSTR, w};

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub path: String,
    pub key: String,
    pub process: String,
    pub steam_id: String,
    pub identity: String,
    pub game: bool,
}

struct Apartment(bool);
impl Apartment {
    fn enter() -> Self {
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn string16(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|c| *c == 0).next().unwrap_or_default())
}

fn local(path: &str) -> bool {
    !path.starts_with(r"\\")
        && !path.starts_with("//")
        && !path.contains('\0')
        && Path::new(path).is_absolute()
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}

fn known(name: &str) -> Option<&'static str> {
    Some(match name.to_lowercase().as_str() {
        "valorant" => "VALORANT-Win64-Shipping",
        "league of legends" => "League of Legends",
        "minecraft for windows" => "Minecraft.Windows",
        "counter-strike 2" => "cs2",
        "dota 2" => "dota2",
        "fortnite" => "FortniteClient-Win64-Shipping",
        "apex legends" => "r5apex",
        "overwatch" => "Overwatch",
        "roblox player" => "RobloxPlayerBeta",
        "genshin impact" => "GenshinImpact",
        "world of warcraft" => "Wow",
        "pubg" => "TslGame",
        "escape from tarkov" => "EscapeFromTarkov",
        _ => return None,
    })
}

fn executable(path: &str) -> Option<String> {
    if !local(path) || extension(path) != "exe" {
        return None;
    }
    let stem = Path::new(path).file_stem()?.to_str()?;
    match stem.to_lowercase().as_str() {
        "steam" | "riotclientservices" | "epicgameslauncher" | "battle.net" | "upc" | "update"
        | "explorer" | "cmd" | "powershell" | "rundll32" | "discord" | "obs64" | "eadesktop"
        | "launcher" | "gog galaxy" | "galaxyclient" | "nova" | "msiexec" | "javaw" | "chrome"
        | "msedge" => None,
        _ => Some(stem.to_owned()),
    }
}

#[derive(Default)]
struct Link {
    args: String,
    target: String,
    icon: String,
    index: i32,
}
fn read_link(path: &str) -> Option<Link> {
    let _com = Apartment::enter();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut buf = [0u16; 2048];
        let mut data = Link::default();
        if link.GetPath(&mut buf, null_mut(), 0).is_ok() {
            data.target = string16(&buf);
        }
        buf.fill(0);
        if link.GetIconLocation(&mut buf, &mut data.index).is_ok() {
            data.icon = string16(&buf);
        }
        buf.fill(0);
        if link.GetArguments(&mut buf).is_ok() {
            data.args = string16(&buf)
        }
        Some(data)
    }
}

fn steam_shortcut(path: &str) -> Option<Link> {
    if !local(path) || fs::metadata(path).ok()?.len() > 16384 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let text = if bytes.starts_with(&[0xff, 0xfe]) {
        String::from_utf16_lossy(
            &bytes[2..]
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    };
    parse_steam(&text)
}

fn parse_steam(text: &str) -> Option<Link> {
    let mut section = false;
    let mut data = Link::default();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.eq_ignore_ascii_case("[InternetShortcut]");
            continue;
        }
        if !section {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "url" => {
                if !data.target.is_empty() {
                    return None;
                }
                let uri = value.trim().to_ascii_lowercase();
                let digits = uri.strip_prefix("steam://rungameid/")?;
                if !digits.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let id = digits.parse::<u64>().ok()?;
                if id == 0 {
                    return None;
                }
                data.target = id.to_string();
            }
            "iconfile" => data.icon = value.trim().to_string(),
            "iconindex" => data.index = value.trim().parse().unwrap_or(0),
            _ => {}
        }
    }
    (!data.target.is_empty()).then_some(data)
}

fn describe(path: &str, custom: bool) -> Option<Entry> {
    let path = path.strip_prefix("app:").unwrap_or(path);
    if !local(path) || !Path::new(path).is_file() {
        return None;
    }
    let name = Path::new(path).file_stem()?.to_str()?.to_owned();
    let mut steam_id = String::new();
    let known_process = known(&name);
    let mut process = known_process.unwrap_or_default().to_string();
    match extension(path).as_str() {
        "url" => steam_id = steam_shortcut(path)?.target,
        "exe" if process.is_empty() => process = executable(path).unwrap_or_default(),
        "lnk" if custom && process.is_empty() => {
            process = read_link(path)
                .and_then(|d| executable(&d.target))
                .unwrap_or_default()
        }
        "exe" | "lnk" => {}
        _ => return None,
    }
    let id = format!("app:{path}");
    let key = if !steam_id.is_empty() {
        format!("steam:{steam_id}")
    } else if let Some(proc_name) = known_process {
        format!("exe:{}", proc_name.to_lowercase())
    } else {
        id.to_lowercase()
    };
    let game = !steam_id.is_empty() || known_process.is_some() || (custom && !process.is_empty());
    // Keep launch arguments local. Different profiles of one executable remain distinct.
    let identity = if !key.starts_with("app:") {
        key.clone()
    } else if extension(path) == "lnk" {
        read_link(path)
            .filter(|l| !l.target.is_empty())
            .map(|l| format!("{}\0{}", l.target.to_lowercase(), l.args.trim()))
            .unwrap_or_else(|| key.clone())
    } else {
        format!("{}\0", path.to_lowercase())
    };
    Some(Entry {
        identity,
        id,
        name,
        path: path.to_string(),
        key,
        process,
        steam_id,
        game,
    })
}

pub fn entry(path: &str) -> Option<Entry> {
    describe(path, true)
}

fn enumerate(root: &Path, depth: u8, files: &mut Vec<String>) {
    let Ok(dir) = fs::read_dir(root) else {
        return;
    };
    for item in dir.flatten() {
        if files.len() >= 2400 {
            return;
        }
        let Ok(kind) = item.file_type() else { continue };
        let path = item.path();
        if kind.is_dir() && depth > 0 {
            if !item
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("startup")
            {
                enumerate(&path, depth - 1, files);
            }
            continue;
        }
        let Some(path) = path.to_str() else {
            continue;
        };
        if !kind.is_file() || !matches!(extension(path).as_str(), "lnk" | "url") {
            continue;
        }
        let name = item.file_name().to_string_lossy().to_lowercase();
        if [
            "uninstall",
            "удалить",
            "деинсталляция",
            "readme",
            "справка",
            "nova (автозапуск)",
        ]
        .iter()
        .any(|s| name.contains(s))
        {
            continue;
        }
        files.push(path.to_owned());
    }
}

pub fn discover(extra: &[String]) -> Vec<Entry> {
    let _com = Apartment::enter();
    let mut files = Vec::new();
    for (folder, depth) in [
        (CSIDL_DESKTOPDIRECTORY, 0),
        (CSIDL_COMMON_DESKTOPDIRECTORY, 0),
        (CSIDL_PROGRAMS, 8),
        (CSIDL_COMMON_PROGRAMS, 8),
    ] {
        let mut buf = [0u16; 260];
        if unsafe { SHGetFolderPathW(None, folder as i32, None, 0, &mut buf) }.is_ok() {
            let root = string16(&buf);
            if local(&root) {
                enumerate(Path::new(&root), depth, &mut files);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for (paths, custom) in [(extra, true), (files.as_slice(), false)] {
        for path in paths {
            if seen.insert(path.strip_prefix("app:").unwrap_or(path).to_lowercase()) {
                if let Some(item) = describe(path, custom) {
                    result.push(item);
                }
            }
        }
    }
    result.sort_by_cached_key(|e| (!e.game, e.name.to_lowercase()));
    result
}

pub fn search<'a>(all: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let lower = query.trim().to_lowercase();
    let words: Vec<_> = lower.split_whitespace().collect();
    if words.is_empty() {
        return all.iter().collect();
    }
    let mut hits = all
        .iter()
        .filter_map(|item| {
            let name = item.name.to_lowercase();
            let folder = Path::new(&item.path)
                .parent()
                .and_then(Path::file_name)
                .unwrap_or_default()
                .to_string_lossy();
            let terms = format!(
                "{} {} {} {}",
                name,
                folder,
                item.process,
                if item.steam_id.is_empty() {
                    ""
                } else {
                    "steam"
                }
            )
            .to_lowercase();
            words
                .iter()
                .all(|w| terms.contains(w))
                .then_some((!name.starts_with(&lower), item))
        })
        .collect::<Vec<_>>();
    hits.sort_by_key(|(later, _)| *later);
    hits.into_iter().map(|(_, e)| e).collect()
}

pub fn launch(item: &Entry) -> Result<(), String> {
    let invalid = "Не удалось открыть приложение. Проверь ярлык.".to_string();
    let current = entry(&item.path).ok_or_else(|| invalid.clone())?;
    if current.steam_id != item.steam_id {
        return Err(invalid);
    }
    let target = if current.steam_id.is_empty() {
        current.path
    } else {
        format!("steam://rungameid/{}", current.steam_id)
    };
    let _com = Apartment::enter();
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        Err(invalid)
    } else {
        Ok(())
    }
}

fn extract(file: &str, index: i32) -> Option<HICON> {
    let mut buf = [0u16; 2048];
    let len = unsafe {
        ExpandEnvironmentStringsW(&HSTRING::from(file.trim_matches('"')), Some(&mut buf))
    } as usize;
    if len == 0 || len > buf.len() {
        return None;
    }
    let path = string16(&buf);
    if !local(&path)
        || !matches!(
            extension(&path).as_str(),
            "ico" | "exe" | "dll" | "icl" | "cpl"
        )
    {
        return None;
    }
    let mut icon = HICON::default();
    unsafe { SHDefExtractIconW(&HSTRING::from(path), index, 0, Some(&mut icon), None, 64) }
        .ok()
        .ok()?;
    (!icon.0.is_null()).then_some(icon)
}

/// Draw on two opaque backgrounds to reconstruct alpha even for old mask-only icons.
fn rgba(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = 64;
        info.bmiHeader.biHeight = -64;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut ptr = null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() || ptr.is_null() {
            if !dc.0.is_null() {
                let _ = DeleteDC(dc);
            }
            let _ = DeleteObject(bmp.into());
            return None;
        }
        let old = SelectObject(dc, bmp.into());
        let draw = |background: u8| {
            std::ptr::write_bytes(ptr.cast::<u8>(), background, 64 * 64 * 4);
            DrawIconEx(dc, 0, 0, icon, 64, 64, 0, None, DI_NORMAL).ok()?;
            if !GdiFlush().as_bool() {
                return None;
            }
            Some(std::slice::from_raw_parts(ptr.cast::<u8>(), 64 * 64 * 4).to_vec())
        };
        let dark = draw(0);
        let light = draw(255);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bmp.into());
        let mut pixels = dark?;
        for (p, q) in pixels.chunks_exact_mut(4).zip(light?.chunks_exact(4)) {
            let alpha = 255 - q[0].saturating_sub(p[0]);
            p.swap(0, 2);
            p[3] = alpha;
            if alpha > 0 && alpha < 255 {
                for c in &mut p[..3] {
                    *c = ((*c as u32 * 255 + alpha as u32 / 2) / alpha as u32).min(255) as u8;
                }
            }
        }
        Some(pixels)
    }
}

pub fn icon(path: &str) -> Option<Vec<u8>> {
    let path = path.strip_prefix("app:").unwrap_or(path);
    if !local(path) {
        return None;
    }
    let _com = Apartment::enter();
    let h = match extension(path).as_str() {
        "lnk" => read_link(path)
            .and_then(|d| extract(&d.icon, d.index).or_else(|| extract(&d.target, 0))),
        "url" => steam_shortcut(path).and_then(|d| extract(&d.icon, d.index)),
        _ => extract(path, 0),
    }
    .or_else(|| {
        use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
        let mut info = SHFILEINFOW::default();
        unsafe {
            SHGetFileInfoW(
                &HSTRING::from(path),
                Default::default(),
                Some(&mut info),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        let icon = info.hIcon;
        (!icon.0.is_null()).then_some(icon)
    })?;
    let bytes = rgba(h);
    let _ = unsafe { DestroyIcon(h) };
    bytes
}

fn steam_running(id: &str) -> bool {
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let sub = HSTRING::from(format!(r"Software\Valve\Steam\Apps\{id}"));
    let mut state = 0u32;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &sub,
            w!("Running"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut state as *mut u32).cast()),
            Some(&mut size),
        )
    }
    .is_ok()
        && state == 1
}

pub(crate) struct WatchTarget {
    pub key: String,
    pub process: String,
    pub steam_id: String,
    pub check_process: bool,
}

pub(crate) fn process_key(name: &str) -> String {
    let mut key = name.to_lowercase();
    key.truncate(key.trim_end_matches(".exe").len());
    key
}

fn process_name<'a>(wide: &[u16], buf: &'a mut String) -> &'a str {
    let len = wide.iter().position(|&s| s == 0).unwrap_or(wide.len());
    let name = &wide[..len];
    if name.iter().all(|&s| s < 128) {
        buf.clear();
        buf.extend(name.iter().map(|&s| (s as u8).to_ascii_lowercase() as char));
    } else {
        *buf = String::from_utf16_lossy(name).to_lowercase();
    }
    buf.trim_end_matches(".exe")
}

fn running(watched: &[WatchTarget]) -> Option<Vec<String>> {
    if watched.is_empty() {
        return Some(vec![]);
    }
    // Keep only watched names. Reuse a single conversion buffer for the full
    // process snapshot, and query the Windows session only for matching names.
    let mut names: HashMap<_, _> = watched
        .iter()
        .filter(|item| item.check_process)
        .map(|item| (item.process.as_str(), false))
        .collect();
    names.insert("steam", false);
    let mut name = String::with_capacity(260);
    unsafe {
        let mut session = 0;
        ProcessIdToSessionId(std::process::id(), &mut session).ok()?;
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut p = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut res = Process32FirstW(snap, &mut p);
        if res.is_err() {
            let _ = CloseHandle(snap);
            return None;
        }
        while res.is_ok() {
            if let Some(found) = names.get_mut(process_name(&p.szExeFile, &mut name)) {
                let mut sid = 0;
                if !*found
                    && ProcessIdToSessionId(p.th32ProcessID, &mut sid).is_ok()
                    && sid == session
                {
                    *found = true;
                }
            }
            res = Process32NextW(snap, &mut p);
        }
        let _ = CloseHandle(snap);
    }
    let steam = names["steam"];
    Some(
        watched
            .iter()
            .filter(|e| {
                (e.check_process && names[e.process.as_str()])
                    || (steam && steam_running(&e.steam_id))
            })
            .map(|e| e.key.clone())
            .collect(),
    )
}

#[derive(Default)]
pub struct Tracker {
    stack: Vec<String>,
    ignored: HashSet<String>,
    missing: HashSet<String>,
}
impl Tracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn ignore_running(&mut self) {
        self.ignored.extend(self.stack.iter().cloned());
    }
    pub fn active(&self) -> Option<String> {
        self.stack
            .iter()
            .rev()
            .find(|k| !self.ignored.contains(*k))
            .cloned()
    }
    pub fn poll(&mut self, watched: &[WatchTarget]) -> Option<String> {
        if let Some(keys) = running(watched) {
            self.update(&keys);
        }
        self.active()
    }
    fn update(&mut self, keys: &[String]) {
        self.stack.retain(|key| {
            if keys.contains(key) {
                self.missing.remove(key);
                return true;
            }
            if self.missing.insert(key.clone()) {
                return true;
            }
            self.ignored.remove(key);
            self.missing.remove(key);
            false
        });
        for k in keys {
            if !self.stack.contains(k) {
                self.stack.push(k.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlap_relaunch_and_short_process_handoff() {
        let mut tr = Tracker::default();
        let a = String::from("a");
        let b = String::from("b");
        tr.update(&[a.clone()]);
        tr.update(&[a.clone(), b.clone()]);
        tr.update(&[a.clone()]);
        assert_eq!(tr.active(), Some(b.clone()));
        tr.update(&[a.clone()]);
        assert_eq!(tr.active(), Some(a.clone()));
        tr.ignore_running();
        tr.update(&[a.clone()]);
        assert_eq!(tr.active(), None);
        tr.update(&[]);
        tr.update(&[]);
        tr.update(&[a.clone()]);
        assert_eq!(tr.active(), Some(a));
    }
    #[test]
    fn validate_steam() {
        let value = "[InternetShortcut]\r\nURL=steam://rungameid/730";
        assert_eq!(parse_steam(value).unwrap().target, "730");
        for suffix in ["/test", " --args", "\nURL=steam://rungameid/4"] {
            assert!(parse_steam(&format!("{value}{suffix}")).is_none());
        }
    }
    #[test]
    fn normalized_process_names_reuse_the_conversion_buffer() {
        let mut buf = String::new();
        for name in [
            "Game.EXE",
            "ПрИмЕр.exe",
            "game-beta",
            "Demo.exe.exe",
            "STEAM.exe",
        ] {
            let wide: Vec<_> = name.encode_utf16().chain([0, 100]).collect();
            let expected = name.to_lowercase();
            assert_eq!(
                process_name(&wide, &mut buf),
                expected.trim_end_matches(".exe")
            );
            assert_eq!(process_key(name), expected.trim_end_matches(".exe"));
        }
    }
    #[test]
    fn local_process_and_icon() {
        let executable = std::env::current_exe().unwrap();
        let me = entry(executable.to_str().unwrap()).unwrap();
        assert_eq!(
            Tracker::default().poll(&[WatchTarget {
                key: me.key.clone(),
                process: process_key(&me.process),
                check_process: true,
                steam_id: String::new(),
            }]),
            Some(me.key)
        );
        let explorer = std::env::var("WINDIR").unwrap() + r"\explorer.exe";
        let image = icon(&explorer).unwrap();
        assert_eq!(image.len(), 64 * 64 * 4);
        assert!(image.chunks_exact(4).any(|p| p[3] > 0));
    }
}

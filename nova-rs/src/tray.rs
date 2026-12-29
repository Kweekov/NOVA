//! Windows notification area and global shortcuts. The message pump runs
//! independently so NOVA still responds when every egui viewport is hidden.
use eframe::egui::Context;
use std::{
    cell::{Cell, OnceCell},
    ptr::{null, null_mut},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("NOVA.7.NotificationArea");
const ICON: u32 = WM_APP + 1;
const SHOW: u32 = WM_APP + 2;
const KEY_SELECT: u32 = NIN_SELECT | 1;
const RETRY_ICON: usize = 1;

struct Pump {
    ctx: Context,
    events: Sender<u32>,
    taskbar_created: u32,
    shortcuts: [Cell<&'static str>; 4],
}
thread_local! { static PUMP: OnceCell<Pump> = const { OnceCell::new() }; }
struct Worker {
    window: isize,
    thread: JoinHandle<()>,
}
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);

pub fn existing() -> bool {
    unsafe {
        let hwnd = FindWindowW(CLASS, null());
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != 0 {
            AllowSetForegroundWindow(pid);
        }
        PostMessageW(hwnd, SHOW, 0, 0) != 0
    }
}

pub fn start(ctx: Context, hotkey: u8) -> Receiver<u32> {
    stop();
    let (events, rx) = mpsc::channel();
    let (ready, wait) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name("nova-tray".into())
        .spawn(move || {
            unsafe {
                let module = GetModuleHandleW(null());
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: module,
                    lpszClassName: CLASS,
                    ..Default::default()
                };
                // A class may already exist after changing the global shortcut.
                RegisterClassW(&class);
                let pump = Pump {
                    events,
                    ctx,
                    taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                    shortcuts: std::array::from_fn(|_| Cell::new("")),
                };
                let _ = PUMP.with(|slot| slot.set(pump));
                // A hidden top-level window receives Explorer's TaskbarCreated broadcast.
                let hwnd = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    CLASS,
                    w!("NOVA 10"),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    module,
                    null(),
                );
                let _ = ready.send(hwnd as isize);
                if hwnd.is_null() {
                    emit(8);
                    return;
                }
                let instance = CreateMutexW(null(), 0, w!("Local\\NOVA.7.Instance"));
                install_keys(hwnd, hotkey);
                add_icon(hwnd);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if IsWindow(hwnd) != 0 {
                    DestroyWindow(hwnd);
                }
                UnregisterClassW(CLASS, module);
                if !instance.is_null() {
                    CloseHandle(instance);
                }
            }
        });
    if let Ok(thread) = worker
        && let Ok(window) = wait.recv()
        && window != 0
    {
        *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Worker { window, thread });
    }
    rx
}

pub fn stop() {
    let old = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(worker) = old {
        unsafe {
            let hwnd = worker.window as HWND;
            PostMessageW(hwnd, WM_CANCELMODE, 0, 0);
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        let _ = worker.thread.join();
    }
}

fn emit(action: u32) {
    PUMP.with(|slot| {
        if let Some(pump) = slot.get()
            && pump.events.send(action).is_ok()
        {
            pump.ctx.request_repaint();
        }
    });
}

fn shortcuts(hotkey: u8) -> [(u32, u16, &'static str); 4] {
    let alt = MOD_CONTROL | MOD_ALT;
    [
        match hotkey {
            1 => (alt, VK_N, "Ctrl+Alt+N"),
            2 => (MOD_CONTROL | MOD_SHIFT, VK_SPACE, "Ctrl+Shift+Space"),
            _ => (alt, VK_SPACE, "Ctrl+Alt+Space"),
        },
        (alt, VK_I, "Ctrl+Alt+I"),
        (alt, VK_K, "Ctrl+Alt+K"),
        (alt, VK_G, "Ctrl+Alt+G"),
    ]
}

fn install_keys(hwnd: HWND, hotkey: u8) {
    for (index, (modifiers, key, label)) in shortcuts(hotkey).into_iter().enumerate() {
        let ok =
            unsafe { RegisterHotKey(hwnd, index as i32 + 1, modifiers | MOD_NOREPEAT, key.into()) };
        if ok != 0 {
            PUMP.with(|slot| {
                if let Some(pump) = slot.get() {
                    pump.shortcuts[index].set(label);
                }
            });
        } else if index == 0 {
            emit(8);
        }
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

fn add_icon(hwnd: HWND) {
    unsafe {
        let mut data = icon_data(hwnd);
        data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        data.uCallbackMessage = ICON;
        data.hIcon = LoadImageW(
            GetModuleHandleW(null()),
            1usize as *const u16,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        if data.hIcon.is_null() {
            data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        for (c, unit) in data
            .szTip
            .iter_mut()
            .zip("NOVA · Игры и звук".encode_utf16())
        {
            *c = unit;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
            KillTimer(hwnd, RETRY_ICON);
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data);
        } else {
            // At sign-in NOVA can start before Explorer has made its taskbar.
            SetTimer(hwnd, RETRY_ICON, 3000, None);
        }
    }
}

fn popup(hwnd: HWND, point: POINT) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (id, name) in [
            (1, "Показать / скрыть NOVA"),
            (2, "Островок"),
            (3, "Поиск"),
            (4, "Игровой режим"),
            (0, ""),
            (6, "Микшер"),
            (10, "Показать панель виджетов"),
            (7, "Настройки"),
            (11, "Workshop · Моды"),
            (12, "Отключить моды и вернуть интерфейс"),
            (0, ""),
            (5, "Выйти из NOVA"),
        ] {
            if id == 0 {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                continue;
            }
            let key = PUMP
                .with(|slot| {
                    slot.get()
                        .and_then(|pump| pump.shortcuts.get(id - 1))
                        .map(Cell::get)
                })
                .unwrap_or("");
            let mut label = name.to_string();
            if !key.is_empty() {
                label.push('\t');
                label.push_str(key);
            }
            let title: Vec<u16> = label.encode_utf16().chain([0]).collect();
            AppendMenuW(menu, MF_STRING, id, title.as_ptr());
        }
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if id > 0 {
            emit(id as u32);
        }
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            SHOW => emit(9),
            WM_HOTKEY if (1..=4).contains(&wp) => emit(wp as u32),
            ICON => match lp as u16 as u32 {
                NIN_SELECT | KEY_SELECT => emit(1),
                WM_CONTEXTMENU => {
                    let mut point = POINT {
                        x: wp as i16 as i32,
                        y: (wp >> 16) as i16 as i32,
                    };
                    if point.x == -1 && point.y == -1 {
                        GetCursorPos(&mut point);
                    }
                    popup(hwnd, point);
                }
                _ => {}
            },
            WM_TIMER if wp == RETRY_ICON => add_icon(hwnd),
            WM_DESTROY => {
                KillTimer(hwnd, RETRY_ICON);
                for id in 1..=4 {
                    UnregisterHotKey(hwnd, id);
                }
                Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
                PostQuitMessage(0);
            }
            _ if msg != 0 && PUMP.with(|s| s.get().is_some_and(|p| p.taskbar_created == msg)) => {
                add_icon(hwnd)
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

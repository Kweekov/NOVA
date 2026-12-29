//! The GPU draws to a borderless native surface. The actual Windows
//! region is the union of the cards. Unused pixels belong to other programs.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use serde_json::Value;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};
use windows_sys::{
    Win32::Foundation::{POINT, SIZE},
    core::w,
};

#[derive(Default, Copy, Clone, PartialEq)]
struct Area {
    i: i32,
    j: i32,
    w: i32,
    h: i32,
}
fn screens() -> Vec<Area> {
    unsafe extern "system" fn collect(mon: HMONITOR, _: HDC, _: *mut RECT, arg: LPARAM) -> i32 {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(mon, &mut info) } != 0 {
            let r = info.rcWork;
            let v = unsafe { &mut *(arg as *mut Vec<Area>) };
            let area = Area {
                i: r.left,
                j: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            };
            if info.dwFlags & 1 == 1 {
                v.insert(0, area)
            } else {
                v.push(area)
            }
        }
        1
    }
    let mut list = Vec::<Area>::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut list as *mut _ as LPARAM,
        );
    }
    list
}
pub struct Surface {
    hwnd: HWND,
    area: Area,
    visible: bool,
    extent: (i32, i32),
    step: f64,
    guide: Guide,
    pub count: usize,
    stamp: std::time::Instant,
}
// Even borderless winit windows can retain WS_CAPTION. DefWindowProc may
// repaint that caption for a single frame when a shortcut takes focus.
pub(crate) fn strip_chrome(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let flat = (style
            & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX))
            | WS_POPUP;
        let clean =
            ex & !(WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_STATICEDGE | WS_EX_DLGMODALFRAME);
        if flat != style || clean != ex {
            SetWindowLongW(hwnd, GWL_STYLE, flat as i32);
            SetWindowLongW(hwnd, GWL_EXSTYLE, clean as i32);
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE,
            );
        } else {
            return;
        }
        let none: u32 = 0xfffffffe; // DWMWA_COLOR_NONE
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            34,
            (&none as *const u32).cast(),
            4,
        );
    }
}
impl Surface {
    // Click-through holes never generate a button event in our window.
    // Check only while a context menu is visible, without capturing the mouse.
    pub fn outside_press(&self) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
        };
        unsafe {
            let primary = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                VK_RBUTTON
            } else {
                VK_LBUTTON
            };
            let mut pt = POINT::default();
            GetAsyncKeyState(primary as i32) < 0
                && GetCursorPos(&mut pt) != 0
                && WindowFromPoint(pt) != self.hwnd
        }
    }

    pub fn new(f: &impl HasWindowHandle) -> Self {
        let RawWindowHandle::Win32(handle) = f.window_handle().unwrap().as_raw() else {
            unreachable!()
        };
        let hwnd = handle.hwnd.get() as HWND;
        strip_chrome(hwnd);
        // Do not block the desktop while the first GPU frame is built.
        unsafe {
            let r = CreateRectRgn(0, 0, 1, 1);
            if SetWindowRgn(hwnd, r, 0) == 0 {
                DeleteObject(r);
            }
        }
        Self {
            hwnd,
            area: Area::default(),
            visible: false,
            extent: (0, 0),
            step: 0.,
            guide: Guide::default(),
            count: 1,
            stamp: std::time::Instant::now(),
        }
    }
    pub fn fit(&mut self, visible: bool, index: usize, force: bool) {
        strip_chrome(self.hwnd);
        if !visible {
            self.visible = false;
            return;
        }
        if self.visible && !force && self.stamp.elapsed().as_secs() < 2 {
            return;
        }
        self.stamp = std::time::Instant::now();
        let all = screens();
        self.count = all.len();
        let Some(&a) = all.get(index).or_else(|| all.first()) else {
            return;
        };
        if force || !self.visible || self.area != a {
            self.area = a;
            self.extent = (0, 0);
            self.visible = true;
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    a.i,
                    a.j,
                    0,
                    0,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
                );
            }
        }
    }
    pub fn bounds(&self, scale: f32) -> [f32; 2] {
        [self.area.w as f32 / scale, self.area.h as f32 / scale]
    }
    // Preserve logical positions on the monitor while limiting the actual
    // GPU backbuffer to the occupied portion when editing is finished.
    pub fn trim(&mut self, w: i32, h: i32) {
        let size = (
            w.clamp(8, self.area.w.max(8)),
            h.clamp(8, self.area.h.max(8)),
        );
        if self.extent != size {
            self.extent = size;
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    size.0,
                    size.1,
                    SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
                );
            }
        }
    }
    pub fn shape(&mut self, msg: &Value) {
        let Some(list) = msg["rects"].as_array() else {
            return;
        };
        if list.len() > 32 {
            return;
        }
        let scale = msg["scale"].as_f64().unwrap_or(1.).clamp(0.25, 8.);
        self.step = msg["grid"]
            .as_f64()
            .filter(|v| (8.0..=64.0).contains(v))
            .unwrap_or(0.)
            * scale;
        unsafe {
            let union = CreateRectRgn(0, 0, 0, 0);
            if union.is_null() {
                return;
            }
            let mut ok = list.is_empty(); // A plugin-owned shell can supply all visible windows.
            for r in list {
                let Some(values) = r.as_array() else { continue };
                if values.len() != 5 {
                    continue;
                }
                let at = |i: usize| {
                    (values[i].as_f64().unwrap_or(0.) * scale)
                        .round()
                        .clamp(-40000., 40000.) as i32
                };
                let (l, t, rr, b, d) = (at(0), at(1), at(2), at(3), at(4) * 2);
                if l >= rr || t >= b {
                    continue;
                }
                let part = CreateRoundRectRgn(l, t, rr + 1, b + 1, d, d);
                if !part.is_null() {
                    ok |= CombineRgn(union, union, part, RGN_OR) != 0;
                    DeleteObject(part);
                }
            }
            if !ok || SetWindowRgn(self.hwnd, union, 1) == 0 {
                DeleteObject(union);
            }
        }
    }

    pub fn draw_grid(&mut self, visible: bool) {
        if visible && self.visible && self.step >= 2. {
            self.guide.update(self.hwnd, self.area, self.step);
        } else {
            self.guide.hide()
        }
    }
}

// A per-pixel alpha bitmap is built only when the monitor, DPI or step changes.
// It is always below the widgets. It receives neither focus nor mouse events.
#[derive(Default)]
struct Guide {
    window: Option<HWND>,
    painted: Option<(Area, f64)>,
}
fn guide_pixels(dst: &mut [u32], w: usize, h: usize, step: f64) {
    dst.fill(0);
    let at = |n: usize| (n as f64 * step).round() as usize;
    let dense = step < 14.;
    for i in 0.. {
        let x = at(i);
        if x >= w {
            break;
        }
        if dense && i % 4 != 0 {
            continue;
        }
        for row in dst.chunks_exact_mut(w) {
            row[x] = 0x19191919;
            if x + 1 < w {
                row[x + 1] = 0x10000000;
            }
        }
    }
    for j in 0.. {
        let y = at(j);
        if y >= h {
            break;
        }
        if !dense || j % 4 == 0 {
            dst[y * w..(y + 1) * w].fill(0x19191919);
            if y + 1 < h {
                dst[(y + 1) * w..(y + 2) * w].fill(0x10000000);
            }
        }
        for i in 0.. {
            let x = at(i);
            if x >= w {
                break;
            }
            dst[y * w + x] = if dense { 0x52525252 } else { 0x88888888 };
            if !dense && x + 1 < w && y + 1 < h {
                dst[y * w + x + 1] = 0x62626262;
                dst[(y + 1) * w + x] = 0x62626262;
                dst[(y + 1) * w + x + 1] = 0x32000000;
            }
        }
    }
}
impl Guide {
    fn hide(&mut self) {
        if let Some(window) = self.window.take() {
            unsafe {
                DestroyWindow(window);
            }
        }
        self.painted = None;
    }
    fn update(&mut self, root: HWND, a: Area, step: f64) {
        if a.w <= 0 || a.h <= 0 || i64::from(a.w) * i64::from(a.h) > 36000000 {
            return self.hide();
        }
        unsafe {
            let window = match self.window {
                Some(h) => h,
                None => {
                    let h = CreateWindowExW(
                        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        w!("STATIC"),
                        w!("NOVA · Направляющие"),
                        WS_POPUP,
                        0,
                        0,
                        1,
                        1,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        std::ptr::null(),
                    );
                    if h.is_null() {
                        return;
                    }
                    self.window = Some(h);
                    h
                }
            };
            let change = self.painted != Some((a, step));
            if change {
                // Never show an uninitialised surface, even if allocation or composition fails.
                ShowWindow(window, SW_HIDE);
                let mut info = BITMAPINFO::default();
                info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = a.w;
                info.bmiHeader.biHeight = -a.h;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return self.hide();
                }
                let mut bits = null_mut();
                let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bitmap.is_null() || bits.is_null() {
                    if !bitmap.is_null() {
                        DeleteObject(bitmap);
                    }
                    DeleteDC(dc);
                    return self.hide();
                }
                let old = SelectObject(dc, bitmap);
                let pixels =
                    std::slice::from_raw_parts_mut(bits.cast::<u32>(), (a.w * a.h) as usize);
                guide_pixels(pixels, a.w as usize, a.h as usize, step);
                let dest = POINT { x: a.i, y: a.j };
                let size = SIZE { cx: a.w, cy: a.h };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let ok = UpdateLayeredWindow(
                    window,
                    null_mut(),
                    &dest,
                    &size,
                    dc,
                    &POINT::default(),
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                SelectObject(dc, old);
                DeleteObject(bitmap);
                DeleteDC(dc);
                if ok == 0 {
                    return self.hide();
                }
                self.painted = Some((a, step));
            }
            if change || GetWindow(root, GW_HWNDNEXT) != window {
                SetWindowPos(
                    window,
                    root,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}
impl Drop for Guide {
    fn drop(&mut self) {
        self.hide()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn grid_is_clear_between_lines_and_never_opaque() {
        for step in [8., 16., 24., 32., 48., 64., 30., 36., 22.5] {
            let mut px = vec![u32::MAX; 1024 * 768];
            super::guide_pixels(&mut px, 1024, 768, step);
            assert!(px.iter().all(|v| v >> 24 < 160));
            assert!(px.iter().filter(|v| **v == 0).count() > px.len() * 7 / 10);
            assert_eq!(px[5 * 1024 + 5], 0);
            let n = step.round() as usize;
            assert_ne!(px[n * 1024 + n], 0);
            assert_ne!(px[0], 0);
        }
    }
}

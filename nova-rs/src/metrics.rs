//! Windows counters sampled on the background worker only.
use std::{
    collections::HashMap,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::FILETIME,
        System::{
            Performance::*,
            SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::GetSystemTimes,
        },
    },
    core::w,
};

pub struct Metrics {
    last: Option<(u64, u64)>,
    gpu: Option<Gpu>,
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            last: cpu_times(),
            gpu: Gpu::open(),
        }
    }
    pub fn read(&mut self) -> [i32; 3] {
        let cpu = cpu_times().and_then(|(idle, total)| {
            let (old_idle, old_total) = self.last.replace((idle, total))?;
            let elapsed = total.checked_sub(old_total)?;
            let inactive = idle.checked_sub(old_idle)?;
            if elapsed == 0 {
                return None;
            }
            Some((100.0 * elapsed.saturating_sub(inactive) as f64 / elapsed as f64).round() as i32)
        });
        let mut info = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let ram = if unsafe { GlobalMemoryStatusEx(&mut info) } != 0 {
            info.dwMemoryLoad.min(100) as i32
        } else {
            -1
        };
        let gpu = self.gpu.as_mut().and_then(Gpu::read);
        [cpu.unwrap_or(-1), gpu.unwrap_or(-1), ram]
    }
}

fn cpu_times() -> Option<(u64, u64)> {
    fn ticks(t: FILETIME) -> u64 {
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    }
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    Some((ticks(idle), ticks(kernel) + ticks(user)))
}

struct Gpu {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W>,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Gpu {
    fn open() -> Option<Self> {
        let mut query = null_mut();
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 {
            return None;
        }
        let mut gpu = Self {
            query,
            counter: null_mut(),
            buffer: Vec::new(),
        };
        // The English API translates the path on localized Windows installations.
        let path = w!(r"\GPU Engine(*)\Utilization Percentage");
        if unsafe { PdhAddEnglishCounterW(query, path, 0, &mut gpu.counter) } != 0 {
            return None;
        }
        unsafe {
            PdhCollectQueryData(query);
        }
        Some(gpu)
    }

    fn read(&mut self) -> Option<i32> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let row = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let mut count = 0;
        // PDH writes both the aligned item list and the trailing UTF-16 names into
        // this buffer. Only grow it on demand, e.g. after another game is opened.
        for _ in 0..3 {
            let mut size = (self.buffer.len() * row) as u32;
            let ptr = if size == 0 {
                null_mut()
            } else {
                self.buffer.as_mut_ptr()
            };
            let status = unsafe {
                PdhGetFormattedCounterArrayW(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut size,
                    &mut count,
                    ptr,
                )
            };
            if status == PDH_MORE_DATA {
                if size > 16 * 1024 * 1024 {
                    return None;
                }
                self.buffer
                    .resize_with((size as usize).div_ceil(row) + 16, Default::default);
                continue;
            }
            if status != 0 {
                return None;
            }
            let mut engines = HashMap::<&[u16], f64>::new();
            for item in self.buffer.get(..count as usize)? {
                if item.FmtValue.CStatus > PDH_CSTATUS_NEW_DATA || item.szName.is_null() {
                    continue;
                }
                let value = unsafe { item.FmtValue.Anonymous.doubleValue };
                if !value.is_finite() || value < 0.0 {
                    continue;
                }
                // Pointers are valid until the next use of the PDH output buffer.
                let mut len = 0;
                while unsafe { *item.szName.add(len) } != 0 {
                    len += 1
                }
                let name = unsafe { std::slice::from_raw_parts(item.szName, len) };
                // Sum all processes using the same physical engine, then select
                // the busiest one instead of adding independent engines together.
                if let Some(start) = name.windows(5).position(|s| s == [108, 117, 105, 100, 95]) {
                    *engines.entry(&name[start..]).or_default() += value;
                }
            }
            return engines
                .into_values()
                .reduce(f64::max)
                .map(|v| v.round().clamp(0.0, 100.0) as i32);
        }
        None
    }
}

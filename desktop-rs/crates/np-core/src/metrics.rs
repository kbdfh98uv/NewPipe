// SPDX-License-Identifier: GPL-3.0-or-later
//! Diagnostic snapshots only. Never walk the working set in a render loop.
#[derive(Default, Debug)]
pub struct Memory {
    pub resident_kib: Option<u64>,
    pub private_kib: Option<u64>,
    pub shared_kib: Option<u64>,
    pub private_dirty_kib: Option<u64>,
}
#[cfg(target_os = "linux")]
pub fn sample() -> Memory {
    let Ok(raw) = std::fs::read_to_string("/proc/self/smaps_rollup") else {
        return Memory::default();
    };
    let get = |name: &str| {
        raw.lines()
            .find_map(|line| line.strip_prefix(name))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
    };
    let sum = |a, b| Some(get(a)? + get(b)?);
    Memory {
        resident_kib: get("Rss:"),
        private_dirty_kib: get("Private_Dirty:"),
        private_kib: sum("Private_Clean:", "Private_Dirty:"),
        shared_kib: sum("Shared_Clean:", "Shared_Dirty:"),
    }
}
#[cfg(windows)]
pub fn sample() -> Memory {
    // x64 PROCESS_MEMORY_COUNTERS_EX2. Older hosts expose only the base counters.
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(process: isize, buffer: *mut usize, length: u32) -> i32;
    }
    let mut data = [0usize; 12];
    data[10] = usize::MAX;
    for n in [12, 10] {
        let length = (n * std::mem::size_of::<usize>()) as u32;
        data[0] = length as usize;
        // SAFETY: -1 denotes this process and data spans both supported layouts.
        if unsafe { K32GetProcessMemoryInfo(-1, data.as_mut_ptr(), length) } != 0 {
            let r = data[2] as u64;
            let private =
                (n == 12 && data[10] > 0 && data[10] <= data[2]).then_some(data[10] as u64);
            return Memory {
                resident_kib: Some(r / 1024),
                private_dirty_kib: None,
                private_kib: private.map(|v| v / 1024),
                shared_kib: private.map(|v| (r - v) / 1024),
            };
        }
    }
    Memory::default()
}
#[cfg(not(any(target_os = "linux", windows)))]
pub fn sample() -> Memory {
    Memory::default()
}

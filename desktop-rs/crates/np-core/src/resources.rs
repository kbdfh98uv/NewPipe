// SPDX-License-Identifier: GPL-3.0-or-later
use super::Settings;

#[cfg(target_os = "linux")]
fn memory_mib() -> Option<(u64, u64)> {
    // The two counters are normally in the first three lines. Fall back
    // to the full file for unusual kernels or incomplete reads.
    use std::io::Read;
    let mut buf = [0u8; 512];
    let mut file = std::fs::File::open("/proc/meminfo").ok()?;
    let n = file.read(&mut buf).ok()?;
    let prefix = std::str::from_utf8(&buf[..n]).ok()?;
    let complete = prefix.rsplit_once('\n').map_or("", |(text, _)| text);
    parse_memory(complete).or_else(|| parse_memory(&std::fs::read_to_string("/proc/meminfo").ok()?))
}
#[cfg(target_os = "linux")]
fn parse_memory(data: &str) -> Option<(u64, u64)> {
    let mib = |key: &str| {
        data.lines()
            .find_map(|line| line.strip_prefix(key))?
            .split_whitespace()
            .next()?
            .parse::<u64>()
            .ok()
            .map(|n| n / 1024)
    };
    Some((mib("MemTotal:")?, mib("MemAvailable:")?))
}
#[cfg(windows)]
fn memory_mib() -> Option<(u64, u64)> {
    #[repr(C)]
    struct Status {
        length: u32,
        load: u32,
        total: u64,
        available: u64,
        other: [u64; 5],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut s = Status {
        length: std::mem::size_of::<Status>() as u32,
        load: 0,
        total: 0,
        available: 0,
        other: [0; 5],
    };
    // MEMORYSTATUSEX has two DWORDs and seven DWORDLONGs.
    (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some((s.total >> 20, s.available >> 20))
}
#[cfg(not(any(windows, target_os = "linux")))]
fn memory_mib() -> Option<(u64, u64)> {
    None
}

impl Settings {
    pub fn pressure_budget() -> Option<usize> {
        match memory_mib()?.1 {
            0..=63 => Some(0),
            64..=127 => Some(1 << 20),
            128..=255 => Some(2 << 20),
            256..=511 => Some(3 << 20),
            _ => None,
        }
    }
    pub fn nano(&self) -> bool {
        self.profile == "nano"
    }
    pub fn min_ahead(&self) -> u8 {
        if self.nano() { 1 } else { 16 }
    }
    pub fn preset(&mut self, profile: &str) {
        let (name, height, textures, disk, ahead, back) = match profile {
            // 1 MiB of read-ahead keeps a 480p YouTube stream (≈0.5 Mbps,
            // ~12 s of video) playable while capping mpv's demux cache at
            // ~1 MiB per stream; 4 MiB pushed the process over the 100 MB
            // budget on a 4 GB N100 (measured 2026-12-31).
            "nano" => ("nano", 360, 4, 32, 1, 1),
            "normal" => ("normal", 720, 16, 100, 20, 8),
            _ => ("potato", 480, 8, 64, 16, 8),
        };
        self.profile = name.into();
        self.height = height;
        self.textures_mib = textures;
        self.disk_mib = disk;
        self.ahead_mib = ahead;
        self.back_mib = back;
        self.codec = "h264".into();
    }
    pub(crate) fn initial() -> Self {
        Self::for_memory(
            memory_mib(),
            std::thread::available_parallelism().map_or(1, usize::from),
        )
    }
    fn for_memory(memory: Option<(u64, u64)>, cores: usize) -> Self {
        let mut s = Self::default();
        if let Some((total, available)) = memory {
            if total <= 4096 || available < 768 {
                s.preset("nano");
            } else if cores > 2 && total >= 7168 && available >= 2048 {
                s.preset("normal");
            }
        }
        s
    }
    /// Invoke once at startup, before graphics, network or decoder workers.
    pub fn configure_allocator(&self) {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        if self.nano() {
            unsafe extern "C" {
                fn mallopt(param: i32, value: i32) -> i32;
            }
            // glibc M_ARENA_MAX. Limit fragmentation across short-lived decoder threads.
            unsafe {
                if std::env::var_os("MALLOC_ARENA_MAX").is_none() {
                    mallopt(-8, 1);
                }
                // Keep big, short-lived image and decoder buffers out of the heap.
                if std::env::var_os("MALLOC_MMAP_THRESHOLD_").is_none() {
                    mallopt(-3, 128 * 1024);
                }
            }
        }
    }
}
#[test]
fn resource_presets() {
    let mut s = Settings::for_memory(Some((1024, 600)), 2);
    assert!(s.nano());
    assert_eq!(
        (s.height, s.ahead_mib, s.back_mib, s.textures_mib),
        (360, 1, 1, 4)
    );
    s.instance = "http://localhost".into();
    s.audio_only = true;
    s.preset("potato");
    assert_eq!(s.min_ahead(), 16);
    assert!(s.audio_only && !s.instance.is_empty());
    assert_eq!(Settings::for_memory(Some((8192, 4096)), 2).height, 480);
    assert_eq!(Settings::for_memory(None, 2), Settings::default());
    assert_eq!(Settings::for_memory(Some((8000, 3000)), 4).height, 720);
    assert!(Settings::for_memory(Some((4000, 300)), 2).nano());
}
#[test]
fn nano_round_trip() -> std::io::Result<()> {
    let file = std::env::temp_dir().join(format!("volt-nano-{}.json", std::process::id()));
    let mut s = Settings::default();
    s.preset("nano");
    s.height = 720;
    s.save(&file)?;
    let read = Settings::load(&file)?;
    std::fs::remove_file(file)?;
    assert_eq!(s, read);
    Ok(())
}

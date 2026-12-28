pub mod metrics;
mod resources;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
#[cfg(not(windows))]
fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
fn replace_file(from: &Path, to: &Path) -> io::Result<()> {
    use std::{iter, os::windows::ffi::OsStrExt};

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    let from: Vec<u16> = from
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(iter::once(0)).collect();

    // SAFETY: Both paths are NUL-terminated UTF-16 buffers that remain alive
    // for the call. MoveFileExW does not retain either pointer.
    let result = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct StreamInfo {
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub channel_id: String,
    #[serde(default)]
    pub duration: String,
    #[serde(default)]
    pub detail: String,
    pub tracks: Vec<Track>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<Caption>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub translations: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<(u64, String)>,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Caption {
    pub label: String,
    pub url: String,
    pub translatable: bool,
}
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AudioRole {
    Original,
    Alternate,
    #[default]
    Unknown,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Track {
    pub url: std::sync::Arc<str>,
    pub mime: String,
    pub height: u32,
    pub bitrate: u64,
    #[serde(default)]
    pub fps: u32,
    #[serde(default)]
    pub role: AudioRole,
    #[serde(default)]
    pub label: String,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct ChannelInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub videos: Vec<StreamInfo>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct PlaylistInfo {
    pub name: String,
    pub videos: Vec<StreamInfo>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Comment {
    pub author: String,
    pub text: String,
}
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone)]
#[serde(default)]
pub struct Settings {
    pub instance: String,
    pub direct_experimental: bool,
    pub hardware: Vec<String>,
    pub profile: String,
    pub height: u32,
    pub codec: String,
    pub audio_only: bool,
    pub textures_mib: u8,
    pub disk_mib: u8,
    pub ahead_mib: u8,
    pub back_mib: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            instance: String::new(),
            direct_experimental: false,
            hardware: vec![],
            profile: "potato".into(),
            height: 480,
            codec: "h264".into(),
            audio_only: false,
            textures_mib: 8,
            disk_mib: 100,
            ahead_mib: 16,
            back_mib: 8,
        }
    }
}
impl Settings {
    pub fn load(path: &Path) -> io::Result<Self> {
        const MAX_SETTINGS_BYTES: u64 = 64 * 1024;

        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::initial());
            }
            Err(error) => return Err(error),
        };
        let mut raw = Vec::new();
        file.take(MAX_SETTINGS_BYTES + 1).read_to_end(&mut raw)?;
        if raw.len() as u64 > MAX_SETTINGS_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "settings.json supera el límite de 64 KiB",
            ));
        }

        let mut s: Self = serde_json::from_slice(&raw)?;
        // Retired providers must not silently opt private installations into public servers.
        if s.instance
            .split(',')
            .any(|url| url.trim().starts_with("pt+"))
        {
            s.instance = s
                .instance
                .split(',')
                .map(str::trim)
                .filter(|url| !url.is_empty() && !url.starts_with("pt+"))
                .collect::<Vec<_>>()
                .join(",");
            if s.instance.is_empty() {
                s.direct_experimental = true;
            }
        }
        s.textures_mib = s.textures_mib.min(24);
        s.disk_mib = s.disk_mib.min(100);
        s.ahead_mib = s.ahead_mib.clamp(s.min_ahead(), 24);
        s.back_mib = s.back_mib.min(8);
        s.hardware
            .retain(|codec| matches!(codec.as_str(), "av1" | "h264" | "vp9"));
        s.hardware.sort_unstable();
        s.hardware.dedup();
        if !matches!(s.codec.as_str(), "h264" | "vp9") {
            s.codec = "h264".into();
        }
        if !matches!(s.height, 360 | 480 | 720 | 1080) {
            s.height = 480;
        }
        Ok(s)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let data = serde_json::to_vec_pretty(self)?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));

        let mut candidate = None;
        for _ in 0..32 {
            let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let temporary = parent.join(format!(
                ".np-settings-{}-{sequence}.tmp",
                std::process::id()
            ));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
            {
                Ok(file) => {
                    candidate = Some((file, temporary));
                    break;
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }

        let Some((mut file, temporary)) = candidate else {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "No se pudo reservar un archivo temporal para los ajustes",
            ));
        };
        let written = file.write_all(&data).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        if let Err(error) = replace_file(&temporary, path) {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
        if let Ok(directory) = fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    }
}
#[test]
fn settings_save_replaces_existing_file() {
    let path = std::env::temp_dir().join(format!("np-save-{}.json", std::process::id()));
    let first = Settings {
        instance: "https://example.invalid".into(),
        ..Default::default()
    };
    first.save(&path).unwrap();

    let replacement = Settings::default();
    replacement.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), replacement);

    fs::remove_file(path).unwrap();
}

#[test]
fn settings_reject_oversized_files() {
    let path = std::env::temp_dir().join(format!("np-large-settings-{}.json", std::process::id()));
    fs::write(&path, vec![b' '; 64 * 1024 + 1]).unwrap();

    let error = Settings::load(&path).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);

    fs::remove_file(path).unwrap();
}

#[test]
fn settings_normalize_codec_preferences() {
    let path = std::env::temp_dir().join(format!("np-codecs-{}.json", std::process::id()));
    fs::write(
        &path,
        br#"{"hardware":["av1","vp9","h264","vp9","unknown"],"codec":"invalid"}"#,
    )
    .unwrap();

    let settings = Settings::load(&path).unwrap();
    assert_eq!(
        settings.hardware,
        vec!["av1".to_owned(), "h264".to_owned(), "vp9".to_owned()]
    );
    assert_eq!(settings.codec, "h264");

    fs::remove_file(path).unwrap();
}

#[test]
fn limits() {
    let p = std::env::temp_dir().join(format!("np-{}.json", std::process::id()));
    Settings {
        textures_mib: 99,
        ..Default::default()
    }
    .save(&p)
    .unwrap();
    assert_eq!(Settings::load(&p).unwrap().textures_mib, 24);
    fs::remove_file(p).unwrap();
}
pub fn portable() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    if let Some(dir) = exe.parent()
        && dir.join("portable").is_file()
    {
        std::env::set_current_dir(dir)?
    }
    Ok(())
}

#[test]
fn migrate_old_providers() {
    let path = std::env::temp_dir().join(format!("np-provider-{}.json", std::process::id()));
    for (old, expected, direct) in [
        ("pt+https://old.example", "", true),
        (
            "pt+https://old.example, https://video.example",
            "https://video.example",
            false,
        ),
        ("", "", false),
    ] {
        Settings {
            instance: old.into(),
            ..Settings::default()
        }
        .save(&path)
        .unwrap();
        let settings = Settings::load(&path).unwrap();
        assert_eq!(settings.instance, expected);
        assert_eq!(settings.direct_experimental, direct);
    }
    fs::remove_file(path).unwrap();
}

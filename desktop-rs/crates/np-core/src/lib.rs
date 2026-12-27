use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct StreamInfo {
    pub id: String,
    pub title: String,
    pub thumbnail: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub duration: String,
    #[serde(default)]
    pub detail: String,
    pub tracks: Vec<Track>,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Track {
    pub url: String,
    pub mime: String,
    pub height: u32,
    pub bitrate: u64,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct ChannelInfo {
    pub id: String,
    pub name: String,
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
#[derive(Serialize, Deserialize, Debug, PartialEq)]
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
            height: 720,
            codec: "h264".into(),
            audio_only: false,
            textures_mib: 16,
            disk_mib: 100,
            ahead_mib: 20,
            back_mib: 8,
        }
    }
}
impl Settings {
    pub fn load(path: &Path) -> io::Result<Self> {
        let raw = match fs::read(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            r => r?,
        };
        let mut s: Self = serde_json::from_slice(&raw)?;
        s.textures_mib = s.textures_mib.min(24);
        s.disk_mib = s.disk_mib.min(100);
        s.ahead_mib = s.ahead_mib.clamp(16, 24);
        s.back_mib = s.back_mib.min(8);
        if !matches!(s.height, 360 | 480 | 720 | 1080) {
            s.height = 720
        }
        Ok(s)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        fs::write(path, serde_json::to_vec_pretty(self)?)
    }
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

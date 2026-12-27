use eframe::egui::{ColorImage, Context, TextureHandle, Ui};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, SystemTime},
};
type Item = (String, Option<ColorImage>);
pub struct Cache {
    tx: mpsc::SyncSender<String>,
    rx: mpsc::Receiver<Item>,
    pending: HashSet<String>,
    failed: VecDeque<String>,
    textures: VecDeque<(String, TextureHandle)>,
    pub bytes: usize,
    cap: usize,
}
const DIR: &str = "thumbnails";
fn prune(limit: u64) -> u64 {
    let mut files = Vec::new();
    let mut total = 0;
    for e in fs::read_dir(DIR).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|s| s == "npthumb")
            && let Ok(m) = e.metadata()
        {
            files.push((
                m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                m.len(),
                e.path(),
            ));
            total += m.len()
        }
    }
    files.sort_unstable();
    for (_, n, path) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= n
        }
    }
    total
}
fn load(a: &ureq::Agent, url: &str, lock: &Mutex<()>, max: u64) -> Option<ColorImage> {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    let path = format!("{DIR}/{:016x}.npthumb", h.finish());
    let bytes = if let Ok(f) = fs::File::open(&path) {
        let _ = f.set_modified(SystemTime::now());
        if f.metadata().ok()?.len() > 2 << 20 {
            return None;
        }
        fs::read(path).ok()?
    } else {
        let bytes = a
            .get(url)
            .call()
            .ok()?
            .body_mut()
            .with_config()
            .limit(2 << 20)
            .read_to_vec()
            .ok()?;
        let _guard = lock.lock().ok()?;
        let n = bytes.len() as u64;
        if n <= max && prune(max - n) <= max - n {
            let _ = fs::write(path, &bytes);
        }
        bytes
    };
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(16 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(320, 180).into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        &img,
    ))
}
impl Cache {
    pub fn new(ctx: Context, s: &np_core::Settings) -> Self {
        let (tx, q) = mpsc::sync_channel::<String>(12);
        let (out, rx) = mpsc::sync_channel(2);
        let q = Arc::new(Mutex::new(q));
        let lock = Arc::new(Mutex::new(()));
        let disk = u64::from(s.disk_mib.min(100)) << 20;
        let _ = fs::create_dir_all(DIR);
        prune(disk);
        for _ in 0..2 {
            let (ctx, q, out, lock) = (ctx.clone(), q.clone(), out.clone(), lock.clone());
            let _worker = std::thread::Builder::new()
                .stack_size(768 * 1024)
                .spawn(move || {
                    let a = ureq::Agent::new_with_config(
                        ureq::Agent::config_builder()
                            .timeout_global(Some(Duration::from_secs(5)))
                            .build(),
                    );
                    loop {
                        let msg = match q.lock() {
                            Ok(r) => r.recv(),
                            Err(_) => return,
                        };
                        let Ok(url) = msg else { return };
                        let img = load(&a, &url, &lock, disk);
                        if out.send((url, img)).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                });
        }
        Self {
            tx,
            rx,
            bytes: 0,
            pending: Default::default(),
            failed: Default::default(),
            textures: Default::default(),
            cap: usize::from(s.textures_mib.min(24)) << 20,
        }
    }
    pub fn drain(&mut self, ctx: &Context) {
        while let Ok((url, img)) = self.rx.try_recv() {
            self.pending.remove(&url);
            if let Some(img) = img {
                let cost = img.pixels().len() * 4;
                if cost > self.cap {
                    continue;
                }
                while self.bytes + cost > self.cap {
                    if let Some((_, old)) = self.textures.pop_front() {
                        self.bytes -= old.byte_size()
                    } else {
                        break;
                    }
                }
                self.bytes += cost;
                self.textures
                    .push_back((url, ctx.load_texture("thumb", img, Default::default())));
            } else {
                self.failed.push_back(url);
                if self.failed.len() > 128 {
                    self.failed.pop_front();
                }
            }
        }
    }
    pub fn show(&mut self, ui: &Ui, url: &str, rect: eframe::egui::Rect) {
        if self.cap == 0 || !url.starts_with("http") {
            return;
        }
        if let Some(i) = self.textures.iter().position(|p| p.0 == url)
            && let Some(item) = self.textures.remove(i)
        {
            eframe::egui::Image::new((item.1.id(), rect.size()))
                .corner_radius(11)
                .paint_at(ui, rect);
            self.textures.push_back(item);
        } else if !self.pending.contains(url)
            && !self.failed.iter().any(|x| x == url)
            && self.tx.try_send(url.into()).is_ok()
        {
            self.pending.insert(url.into());
        }
    }
}
#[test]
fn texture_eviction() {
    let ctx = Context::default();
    let (tx, _) = mpsc::sync_channel(1);
    let (out, rx) = mpsc::sync_channel(2);
    let mut c = Cache {
        tx,
        rx,
        bytes: 0,
        pending: Default::default(),
        failed: Default::default(),
        textures: Default::default(),
        cap: 16,
    };
    for key in 0..500 {
        out.send((
            key.to_string(),
            Some(ColorImage::filled([2, 2], eframe::egui::Color32::BLACK)),
        ))
        .unwrap();
        c.drain(&ctx)
    }
    assert_eq!(c.bytes, 16);
    assert_eq!(c.textures[0].0, "499");
}
pub fn disk() -> u64 {
    fs::read_dir(DIR)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

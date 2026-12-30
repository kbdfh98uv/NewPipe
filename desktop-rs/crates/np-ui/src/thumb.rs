use eframe::egui::{Color32, ColorImage, Context, TextureHandle, Ui};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::Path,
    sync::{
        Arc, LazyLock, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant, SystemTime},
};
type Item = (Arc<str>, Option<ColorImage>);
struct Thumbnail {
    texture: TextureHandle,
    aspect: f32,
    accent: Color32,
    bytes: usize,
    used: u64,
}

// Bound the key/handle overhead even for tiny or transparent placeholders.
const MAX_TEXTURES: usize = 512;
#[derive(Default)]
struct Textures {
    entries: HashMap<Arc<str>, Thumbnail>,
    clock: u64,
}
impl Textures {
    fn get(&mut self, url: &str) -> Option<&Thumbnail> {
        let item = self.entries.get_mut(url)?;
        self.clock = self.clock.wrapping_add(1);
        item.used = self.clock;
        Some(item)
    }

    fn evict(&mut self) -> Option<usize> {
        // Scan only on eviction, never when painting a page of cache hits.
        let key = self
            .entries
            .iter()
            .min_by_key(|(_, item)| item.used)?
            .0
            .clone();
        self.entries.remove(&key).map(|t| t.bytes)
    }
}

#[derive(Default)]
struct Pressure {
    checked: Option<Instant>,
    hidden_since: Option<Instant>,
    limit: Option<usize>,
    tile_bytes: usize,
    requested: usize,
}

type Session = Arc<LazyLock<ureq::Agent>>;
struct Request {
    url: Arc<str>,
    cancel: Arc<AtomicBool>,
    session: Session,
}

// A visible batch shares connections. Disk hits never initialize the client.
fn session() -> Session {
    Arc::new(LazyLock::new(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .max_idle_connections(2)
            .max_idle_connections_per_host(2)
            .build()
            .into()
    }))
}

pub struct Cache {
    tx: mpsc::SyncSender<Request>,
    session: Option<Session>,
    rx: mpsc::Receiver<Item>,
    saturated: bool,
    pending: HashMap<Arc<str>, (Arc<AtomicBool>, bool)>,
    failed: HashMap<Arc<str>, Instant>,
    failed_order: VecDeque<Arc<str>>,
    textures: Textures,
    pub bytes: usize,
    cap: usize,
    pressure: Pressure,
    disk: Arc<OnceLock<Mutex<u64>>>,
}
const DIR: &str = "thumbnails";
const FAILURE_TTL: Duration = Duration::from_secs(30);
const MAX_FAILED_URLS: usize = 128;
const MAX_THUMB_URL_LEN: usize = 16 * 1024;

fn supported_thumbnail_url(url: &str) -> bool {
    url.len() <= MAX_THUMB_URL_LEN && (url.starts_with("https://") || url.starts_with("http://"))
}

#[test]
fn thumbnail_decoder_rejects_excessive_dimensions() {
    let source = image::RgbaImage::new(MAX_IMAGE_WIDTH + 1, 1);
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(source)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();

    assert!(decode(encoded.get_ref(), (320, 180)).is_none());
}

#[test]
fn thumbnail_urls_require_http_schemes_and_a_size_limit() {
    assert!(supported_thumbnail_url("https://example.org/thumb.jpg"));
    assert!(supported_thumbnail_url("http://example.org/thumb.jpg"));
    assert!(!supported_thumbnail_url(
        "httpmalformed://example.org/thumb.jpg"
    ));
    assert!(!supported_thumbnail_url("file:///tmp/thumb.jpg"));
    assert!(!supported_thumbnail_url(&"x".repeat(MAX_THUMB_URL_LEN + 1)));
}
fn disk_entries() -> impl Iterator<Item = (fs::DirEntry, fs::Metadata)> {
    fs::read_dir(DIR)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            if Path::new(&e.file_name())
                .extension()
                .is_none_or(|s| s != "npthumb")
            {
                return None;
            }
            let meta = e.metadata().ok()?;
            meta.is_file().then_some((e, meta))
        })
}

fn disk_usage() -> u64 {
    disk_entries().fold(0u64, |sum, (_, meta)| sum.saturating_add(meta.len()))
}

// Normal startup needs only the total. Build a bounded list of deletion
// candidates only on overflow. Compare modification times before allocating
// paths, and rescan only when a whole batch did not free enough space.
fn prune(limit: u64, mut total: u64) -> u64 {
    const BATCH: usize = 512;
    while total > limit {
        let mut oldest = std::collections::BinaryHeap::with_capacity(BATCH);
        for (entry, meta) in disk_entries() {
            let time = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if oldest.len() == BATCH {
                if let Some((last, _, _)) = oldest.peek()
                    && *last <= time
                {
                    continue;
                }
                oldest.pop();
            }
            oldest.push((time, meta.len(), entry.path()));
        }
        let before = total;
        for (_, len, path) in oldest.into_sorted_vec() {
            if fs::remove_file(path).is_ok() {
                total = total.saturating_sub(len);
                if total <= limit {
                    return total;
                }
            }
        }
        if total == before {
            // Another process may have cleared the directory.
            return disk_usage();
        }
    }
    total
}
fn initial_usage(limit: u64) -> u64 {
    if limit == 0 {
        // With disk caching disabled there is no need to order deletions.
        return disk_entries()
            .filter(|(entry, _)| fs::remove_file(entry.path()).is_err())
            .fold(0u64, |sum, (_, meta)| sum.saturating_add(meta.len()));
    }
    prune(limit, disk_usage())
}
// Even at the smallest setting a full search page fits without evicting
// its own visible tiles and scheduling another decode on every repaint.
fn dimensions(mib: u8) -> (u32, u32) {
    let units = ((f64::from(mib) * 1048576. / (60. * 4. * 16. * 9.)).sqrt() as u32).clamp(1, 20);
    (units * 16, units * 9)
}

const MAX_THUMB_BYTES: usize = 2 << 20;
const MAX_IMAGE_WIDTH: u32 = 1920;
const MAX_IMAGE_HEIGHT: u32 = 1080;
const MAX_IMAGE_ALLOC: u64 = 12 << 20;

// Choose the smallest native IDCT that still covers the fitted thumbnail.
// Other JPEG variants fall back to the same limited decoder as PNG and WebP.
fn reduced_jpeg(bytes: &[u8], size: (u32, u32)) -> Option<image::RgbImage> {
    use zune_jpeg::{
        JpegDecoder, JpegScale,
        zune_core::{colorspace::ColorSpace, options::DecoderOptions},
    };
    let opts = DecoderOptions::default()
        .set_max_width(MAX_IMAGE_WIDTH as usize)
        .set_max_height(MAX_IMAGE_HEIGHT as usize)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(std::io::Cursor::new(bytes), opts);
    decoder.decode_headers().ok()?;
    let scale = [
        JpegScale::Eighth,
        JpegScale::Quarter,
        JpegScale::ThreeEighths,
        JpegScale::Half,
        JpegScale::FiveEighths,
        JpegScale::ThreeQuarters,
        JpegScale::SevenEighths,
    ]
    .into_iter()
    .find(|&s| {
        decoder
            .scaled_dimensions(s)
            .is_some_and(|(w, h)| w >= size.0 as usize || h >= size.1 as usize)
    })?;
    let (w, h) = decoder.scaled_dimensions(scale)?;
    let len = decoder.scaled_output_buffer_size(scale)?;
    if len != w * h * 3 || len > MAX_IMAGE_ALLOC as usize {
        return None;
    }
    let mut rgb = vec![0; len];
    decoder.decode_scaled_into(scale, &mut rgb).ok()?;
    image::RgbImage::from_raw(w as u32, h as u32, rgb)
}
#[test]
fn reduced_jpeg_keeps_colors_and_aspect() {
    let mut encoded = Vec::new();
    let src = image::RgbImage::from_pixel(1280, 720, image::Rgb([194, 76, 28]));
    image::codecs::jpeg::JpegEncoder::new(&mut encoded)
        .encode_image(&src)
        .unwrap();
    let im = reduced_jpeg(&encoded, (160, 90)).unwrap();
    assert_eq!(im.dimensions(), (160, 90));
    let c = im.get_pixel(3, 3);
    assert!(c[0] > 180 && c[1] < 90 && c[2] < 40);
    assert_eq!(
        decode(&encoded, (320, 180)).unwrap().resolution(),
        [320, 180]
    );
}
#[cfg(test)]
fn decode(bytes: &[u8], size: (u32, u32)) -> Option<ColorImage> {
    decode_visible(bytes, size, &AtomicBool::new(false))
}

fn decode_visible(bytes: &[u8], size: (u32, u32), cancel: &AtomicBool) -> Option<ColorImage> {
    let reduced = bytes
        .starts_with(&[0xff, 0xd8])
        .then(|| reduced_jpeg(bytes, size))
        .flatten();
    let image = if let Some(rgb) = reduced {
        image::DynamicImage::ImageRgb8(rgb)
    } else {
        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_WIDTH);
        limits.max_image_height = Some(MAX_IMAGE_HEIGHT);
        limits.max_alloc = Some(MAX_IMAGE_ALLOC);
        reader.limits(limits);

        reader.decode().ok()?
    };
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    // Leave small images at native resolution. glow already scales them
    // when painting. Do not materialize a second RGBA buffer for opaque RGB.
    let fitted = if image.width() > size.0 || image.height() > size.1 {
        let small = image.thumbnail(size.0, size.1);
        drop(image);
        small
    } else {
        image
    };
    let dims = [fitted.width() as usize, fitted.height() as usize];
    if dims.contains(&0) || cancel.load(Ordering::Relaxed) {
        return None;
    }
    Some(match fitted {
        image::DynamicImage::ImageRgb8(rgb) => ColorImage::from_rgb(dims, rgb.as_raw()),
        image::DynamicImage::ImageLuma8(gray) => ColorImage::from_gray(dims, gray.as_raw()),
        other => ColorImage::from_rgba_unmultiplied(dims, other.into_rgba8().as_raw()),
    })
}

fn discard_cache(path: &Path, lock: &Mutex<u64>) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if fs::remove_file(path).is_ok()
        && let Ok(mut used) = lock.lock()
    {
        *used = used.saturating_sub(metadata.len());
    }
}

fn cached(
    path: &Path,
    lock: &Mutex<u64>,
    size: (u32, u32),
    cancel: &AtomicBool,
    bytes: &mut Vec<u8>,
) -> Option<ColorImage> {
    let file = fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let length = meta.len();
    if length > MAX_THUMB_BYTES as u64 {
        drop(file);
        discard_cache(path, lock);
        return None;
    }

    // Leave room for the EOF probe without doubling the allocation.
    bytes.clear();
    bytes.reserve(length as usize + 1);
    if (&file)
        .take(MAX_THUMB_BYTES as u64 + 1)
        .read_to_end(bytes)
        .is_err()
        || bytes.len() > MAX_THUMB_BYTES
    {
        discard_cache(path, lock);
        return None;
    }

    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    if let Some(image) = decode_visible(bytes, size, cancel) {
        // Keep disk recency without writing metadata each time the user scrolls back.
        if meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| age >= Duration::from_secs(60))
        {
            let _ = file.set_modified(SystemTime::now());
        }
        return Some(image);
    }

    // A cancelled conversion says nothing about the integrity of the file.
    if !cancel.load(Ordering::Relaxed) {
        discard_cache(path, lock);
    }
    None
}

fn store(path: &Path, bytes: &[u8], lock: &Mutex<u64>, max: u64) {
    let length = bytes.len() as u64;
    if length > max {
        return;
    }
    let Ok(mut used) = lock.lock() else {
        return;
    };
    if *used > max - length {
        // Evict a batch to amortize directory scans at capacity.
        *used = prune((max - length).min(max * 95 / 100), *used);
    }
    if *used <= max - length {
        if fs::write(path, bytes).is_ok() {
            *used += length;
        } else {
            *used = initial_usage(max);
        }
    }
}

fn load(
    a: &LazyLock<ureq::Agent>,
    url: &str,
    lock: &Mutex<u64>,
    max: u64,
    size: (u32, u32),
    cancel: &AtomicBool,
    bytes: &mut Vec<u8>,
) -> Option<(ColorImage, Option<String>)> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let path = (max > 0).then(|| {
        let mut h = DefaultHasher::new();
        url.hash(&mut h);
        format!("{DIR}/{:016x}.npthumb", h.finish())
    });
    if let Some(path) = path.as_deref()
        && let Some(image) = cached(Path::new(path), lock, size, cancel, bytes)
    {
        return Some((image, None));
    }

    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    download(a, url, cancel, bytes)?;
    let image = decode_visible(bytes, size, cancel)?;
    Some((image, path))
}

// Return the HTTP connection and release the body before decoding pixels.
fn download(
    a: &ureq::Agent,
    url: &str,
    cancel: &AtomicBool,
    bytes: &mut Vec<u8>,
) -> Option<()> {
    let mut response = a.get(url).call().ok()?;
    bytes.clear();
    if let Some(len) = response.body().content_length() {
        if len > MAX_THUMB_BYTES as u64 {
            return None;
        }
        bytes.reserve((len as usize).min(64 * 1024));
    }
    let mut stream = response
        .body_mut()
        .with_config()
        .limit(MAX_THUMB_BYTES as u64)
        .reader();
    let mut chunk = [0; 16384];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    Some(())
}
impl Cache {
    pub fn new(ctx: Context, s: &np_core::Settings) -> std::io::Result<Self> {
        let (tx, q) = mpsc::sync_channel::<Request>(if s.nano() { 4 } else { 12 });
        let (out, rx) = mpsc::sync_channel(if s.nano() { 1 } else { 2 });
        let q = Arc::new(Mutex::new(q));
        let size = if s.nano() {
            dimensions(s.textures_mib).min((160, 90))
        } else {
            dimensions(s.textures_mib)
        };
        let disk = u64::from(s.disk_mib.min(100)) << 20;
        let lock = Arc::new(OnceLock::new());
        let workers = if s.nano() { 1 } else { 2 };
        for _ in 0..workers {
            let (ctx, q, out, lock) = (ctx.clone(), q.clone(), out.clone(), lock.clone());
            let worker = std::thread::Builder::new()
                .name("np-thumbnail".into())
                .stack_size(768 * 1024)
                .spawn(move || {
                    // Both workers share the initial scan. Never block the first UI frame.
                    let usage = lock.get_or_init(|| {
                        if disk > 0 {
                            let _ = fs::create_dir_all(DIR);
                        }
                        Mutex::new(initial_usage(disk))
                    });
                    let mut scratch = Vec::new();
                    let reuse_limit = if workers == 1 { 16 * 1024 } else { 64 * 1024 };
                    loop {
                        let msg = match q.lock() {
                            Ok(r) => r.recv(),
                            Err(_) => return,
                        };
                        let Ok(Request {
                            url,
                            cancel,
                            session: a,
                        }) = msg
                        else {
                            return;
                        };
                        let (image, save) =
                            match load(&a, &url, usage, disk, size, &cancel, &mut scratch) {
                                Some((image, path)) if !cancel.load(Ordering::Relaxed) => {
                                    (Some(image), path)
                                }
                                _ => (None, None),
                            };
                        // Display a verified thumbnail before a slow write or eviction scan.
                        // If the UI queue is full, use that time to persist it instead.
                        let deferred = match out.try_send((url, image)) {
                            Ok(()) => {
                                ctx.request_repaint();
                                None
                            }
                            Err(mpsc::TrySendError::Full(item)) => Some(item),
                            Err(mpsc::TrySendError::Disconnected(_)) => return,
                        };
                        if let Some(path) = save
                            && !cancel.load(Ordering::Relaxed)
                        {
                            store(Path::new(&path), &scratch, usage, disk);
                        }
                        // Release large responses before a potentially blocking send.
                        if scratch.capacity() > reuse_limit {
                            scratch = Vec::new();
                        } else {
                            scratch.clear();
                        }
                        if let Some(item) = deferred {
                            if out.send(item).is_err() {
                                return;
                            }
                            ctx.request_repaint();
                        }
                    }
                });

            if let Err(error) = worker {
                drop(tx);
                drop(rx);
                return Err(error);
            }
        }
        Ok(Self {
            tx,
            session: None,
            rx,
            bytes: 0,
            saturated: false,
            pending: Default::default(),
            failed: Default::default(),
            failed_order: Default::default(),
            textures: Default::default(),
            disk: lock,
            cap: usize::from(s.textures_mib.min(24)) << 20,
            pressure: Pressure {
                tile_bytes: size.0 as usize * size.1 as usize * 4,
                ..Default::default()
            },
        })
    }
    fn budget(&self) -> usize {
        self.pressure
            .limit
            .map_or(self.cap, |limit| limit.min(self.cap))
    }

    // Called only on event-driven frames. Keep the lower budget in force
    // during upload and scheduling, not just at eviction time.
    pub fn begin_frame(&mut self, ctx: &Context, has_items: bool) {
        self.pressure.requested = 0;
        if (has_items || self.bytes > 0 || !self.pending.is_empty())
            && self
                .pressure
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        {
            self.pressure.checked = Some(Instant::now());
            self.pressure.limit = np_core::Settings::pressure_budget();
            let budget = self.budget();
            self.trim_to(budget);
            if budget == 0 {
                for (ticket, _) in self.pending.values() {
                    ticket.store(true, Ordering::Relaxed);
                }
            }
        }
        if !self.pending.is_empty() {
            self.drain(ctx);
        }
    }
    pub fn disk_bytes(&self) -> Option<u64> {
        self.disk.get()?.try_lock().ok().map(|v| *v)
    }
    pub fn trim_to(&mut self, budget: usize) {
        if budget == 0 {
            self.textures.entries.clear();
            self.bytes = 0;
            return;
        }
        while self.bytes > budget {
            let Some(n) = self.textures.evict() else {
                break;
            };
            self.bytes -= n;
        }
    }
    // The player only needs the current cover for its ambient tint. Keep
    // on-disk thumbnails so returning to search does not require the network.
    #[cfg(any(feature = "mpv", test))]
    pub fn enter_player(&mut self, cover: Option<&str>) {
        for (url, (ticket, _)) in &self.pending {
            if Some(url.as_ref()) != cover {
                ticket.store(true, Ordering::Relaxed);
            }
        }
        if let Some(cover) = cover {
            self.textures.entries.retain(|url, _| url.as_ref() == cover);
            self.bytes = self.textures.entries.values().map(|t| t.bytes).sum();
        } else {
            self.trim_to(0);
        }
    }
    pub fn finish_frame(&mut self) {
        // Do not pin TLS state in sleeping workers when leaving the grid.
        // In-flight requests hold their own reference until they finish.
        if self.pressure.requested == 0 {
            self.session = None;
        }
        for (cancel, visible) in self.pending.values_mut() {
            if !*visible {
                cancel.store(true, Ordering::Relaxed);
            }
            *visible = false;
        }
    }
    // Give brief tab changes a grace period. Only schedule a wakeup while
    // there is something to free, never a repeating cleanup task.
    pub fn reclaim_hidden(&mut self, ctx: &Context, nano: bool) {
        if self.pressure.requested != 0 || self.bytes == 0 {
            self.pressure.hidden_since = None;
            return;
        }
        let since = self.pressure.hidden_since.get_or_insert_with(Instant::now);
        let grace = Duration::from_secs(if nano { 5 } else { 30 });
        let left = grace.saturating_sub(since.elapsed());
        if left.is_zero() {
            self.pressure.hidden_since = None;
            self.textures = Textures::default();
            self.bytes = 0;
        } else {
            ctx.request_repaint_after(left);
        }
    }

    pub fn drain(&mut self, ctx: &Context) {
        while let Ok((url, img)) = self.rx.try_recv() {
            self.saturated = false;
            if self
                .pending
                .remove(&url)
                .is_some_and(|(ticket, _)| ticket.load(Ordering::Relaxed))
            {
                continue;
            }
            if let Some(img) = img {
                let cost = img.pixels().len() * 4;
                let budget = self.budget();
                if cost > budget {
                    continue;
                }
                if let Some(old) = self.textures.entries.remove(&url) {
                    self.bytes -= old.bytes;
                }
                self.trim_to(budget - cost);
                if self.textures.entries.len() >= MAX_TEXTURES
                    && let Some(n) = self.textures.evict()
                {
                    self.bytes -= n;
                }
                self.bytes += cost;
                let accent = img
                    .pixels()
                    .iter()
                    .step_by(179)
                    .copied()
                    .max_by_key(|p| {
                        let rgb = [p.r(), p.g(), p.b()];
                        rgb.iter().max().copied().unwrap_or_default()
                            - rgb.iter().min().copied().unwrap_or_default()
                    })
                    .unwrap_or(Color32::GRAY);
                let [width, height] = img.resolution();
                self.textures.clock = self.textures.clock.wrapping_add(1);
                self.textures.entries.insert(
                    url,
                    Thumbnail {
                        texture: ctx.load_texture("thumb", img, Default::default()),
                        aspect: width as f32 / height.max(1) as f32,
                        accent,
                        bytes: cost,
                        used: self.textures.clock,
                    },
                );
            } else {
                self.remember_failure(url);
            }
        }
    }
    pub fn accent(&self, url: &str) -> Option<Color32> {
        self.textures.entries.get(url).map(|item| item.accent)
    }
    pub fn show(&mut self, ui: &Ui, url: &str, rect: eframe::egui::Rect) -> bool {
        if self.cap == 0 || !supported_thumbnail_url(url) {
            return false;
        }
        // Reserve visible tiles in display order. When a page is larger
        // than the pressure budget, loading every hit would evict its peers
        // and start another repaint/download cycle.
        if self.pressure.limit.is_some()
            && self.pressure.requested + self.pressure.tile_bytes > self.budget()
        {
            return false;
        }
        self.pressure.requested += self.pressure.tile_bytes;
        if let Some(item) = self.textures.get(url) {
            let ratio = item.aspect / rect.aspect_ratio();
            let uv = eframe::egui::Rect::from_center_size(
                eframe::egui::pos2(0.5, 0.5),
                eframe::egui::vec2((1. / ratio).min(1.), ratio.min(1.)),
            );
            ui.painter().add(
                eframe::egui::epaint::RectShape::filled(rect, 11, Color32::WHITE)
                    .with_texture(item.texture.id(), uv),
            );
            return true;
        }
        if let Some((_, visible)) = self.pending.get_mut(url) {
            *visible = true;
        } else if !self.saturated && !self.is_failed(url) {
            let ticket = Arc::new(AtomicBool::new(false));
            let url: Arc<str> = url.into();
            let request = Request {
                url: url.clone(),
                cancel: ticket.clone(),
                session: self.session.get_or_insert_with(session).clone(),
            };
            if self.tx.try_send(request).is_ok() {
                self.pending.insert(url, (ticket, true));
            } else {
                // A worker completion wakes egui, including for cancelled jobs.
                // Until then there is no room to enqueue another visible tile.
                self.saturated = true;
            }
        }
        false
    }

    fn remember_failure(&mut self, url: Arc<str>) {
        let now = Instant::now();
        // Equal TTLs keep the queue ordered by expiration, including refreshes.
        if self.failed.remove(&url).is_some() {
            self.failed_order.retain(|key| key != &url);
        }
        while let Some(key) = self.failed_order.front() {
            if self.failed.len() < MAX_FAILED_URLS
                && self.failed.get(key).is_some_and(|expires| *expires > now)
            {
                break;
            }
            self.failed.remove(key);
            self.failed_order.pop_front();
        }

        self.failed.insert(url.clone(), now + FAILURE_TTL);
        self.failed_order.push_back(url);
    }

    fn is_failed(&mut self, url: &str) -> bool {
        match self.failed.get(url).copied() {
            Some(expires) if expires > Instant::now() => true,
            Some(_) => {
                self.failed.remove(url);
                self.failed_order.retain(|key| key.as_ref() != url);
                false
            }
            None => false,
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
        session: None,
        rx,
        saturated: false,
        bytes: 0,
        pending: Default::default(),
        failed: Default::default(),
        failed_order: Default::default(),
        textures: Default::default(),
        cap: 16,
        pressure: Default::default(),
        disk: Default::default(),
    };
    let cancel = Arc::new(AtomicBool::new(false));
    c.pending.insert("old".into(), (cancel.clone(), true));
    c.finish_frame();
    assert!(!cancel.load(Ordering::Relaxed));
    c.finish_frame();
    assert!(cancel.load(Ordering::Relaxed));
    out.send(("old".into(), None)).unwrap();
    c.drain(&ctx);
    assert!(!c.is_failed("old"));
    for key in 0..500 {
        out.send((
            key.to_string().into(),
            Some(ColorImage::filled([2, 2], eframe::egui::Color32::BLACK)),
        ))
        .unwrap();
        c.drain(&ctx)
    }
    assert_eq!(c.bytes, 16);
    assert!(c.textures.entries.contains_key("499"));
    let ticket = Arc::new(AtomicBool::new(false));
    c.pending.insert("hidden".into(), (ticket.clone(), true));
    c.enter_player(Some("499"));
    assert!(ticket.load(Ordering::Relaxed));
    assert_eq!(c.bytes, 16);
    c.enter_player(None);
    assert_eq!(c.bytes, 0);
    c.trim_to(0);
    assert!(c.textures.entries.is_empty() && c.bytes == 0);
}
#[test]
fn failed_urls_expire_and_can_be_retried() {
    let (tx, _) = mpsc::sync_channel(1);
    let (_, rx) = mpsc::sync_channel(1);
    let mut cache = Cache {
        tx,
        session: None,
        rx,
        saturated: false,
        pending: Default::default(),
        failed: HashMap::from([(
            "https://example.org/image.jpg".into(),
            Instant::now() - Duration::from_secs(1),
        )]),
        failed_order: Default::default(),
        textures: Default::default(),
        bytes: 0,
        cap: 16,
        pressure: Default::default(),
        disk: Default::default(),
    };

    assert!(!cache.is_failed("https://example.org/image.jpg"));
    assert!(cache.failed.is_empty());
}

#[test]
fn failed_url_cooldown_is_active() {
    let (tx, _) = mpsc::sync_channel(1);
    let (_, rx) = mpsc::sync_channel(1);
    let mut cache = Cache {
        tx,
        session: None,
        rx,
        saturated: false,
        pending: Default::default(),
        failed: HashMap::from([(
            "https://example.org/image.jpg".into(),
            Instant::now() + FAILURE_TTL,
        )]),
        failed_order: Default::default(),
        textures: Default::default(),
        bytes: 0,
        cap: 16,
        pressure: Default::default(),
        disk: Default::default(),
    };

    assert!(cache.is_failed("https://example.org/image.jpg"));
}

#[test]
fn failed_thumbnail_cache_evicts_the_oldest_entry() {
    let (tx, _) = mpsc::sync_channel(1);
    let (_, rx) = mpsc::sync_channel(1);
    let mut cache = Cache {
        tx,
        session: None,
        rx,
        saturated: false,
        pending: Default::default(),
        failed: HashMap::new(),
        failed_order: VecDeque::new(),
        textures: Default::default(),
        bytes: 0,
        cap: 16,
        pressure: Default::default(),
        disk: Default::default(),
    };

    for index in 0..=MAX_FAILED_URLS {
        cache.remember_failure(format!("https://example.org/{index}.jpg").into());
    }

    assert_eq!(cache.failed.len(), MAX_FAILED_URLS);
    assert_eq!(cache.failed_order.len(), MAX_FAILED_URLS);
    assert!(!cache.is_failed("https://example.org/0.jpg"));
    assert!(cache.is_failed("https://example.org/128.jpg"));
}

#[test]
fn repeated_thumbnail_failure_refreshes_without_duplicates() {
    let (tx, _) = mpsc::sync_channel(1);
    let (_, rx) = mpsc::sync_channel(1);
    let mut cache = Cache {
        tx,
        session: None,
        rx,
        saturated: false,
        pending: Default::default(),
        failed: HashMap::new(),
        failed_order: VecDeque::new(),
        textures: Default::default(),
        bytes: 0,
        cap: 16,
        pressure: Default::default(),
        disk: Default::default(),
    };
    let url: Arc<str> = "https://example.org/retry.jpg".into();

    cache.remember_failure(url.clone());
    cache.remember_failure(url.clone());

    assert_eq!(cache.failed.len(), 1);
    assert_eq!(cache.failed_order.len(), 1);
    assert!(cache.is_failed(&url));
}

#[test]
fn corrupt_cache_entries_are_removed() {
    let dir = std::env::temp_dir().join(format!("np-thumb-cache-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("corrupt.npth");
    fs::write(&path, b"not an image").unwrap();

    let used = Mutex::new(11);
    assert!(
        cached(
            &path,
            &used,
            (320, 180),
            &AtomicBool::new(false),
            &mut Vec::new()
        )
        .is_none()
    );
    assert!(!path.exists());
    assert_eq!(*used.lock().unwrap(), 0);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn thumbnails_decode_to_the_requested_size() {
    let source = image::RgbaImage::from_pixel(640, 360, image::Rgba([20, 40, 60, 255]));
    let mut encoded = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(source)
        .write_to(&mut encoded, image::ImageFormat::Png)
        .unwrap();

    let decoded = decode(encoded.get_ref(), (320, 180)).unwrap();
    assert_eq!(decoded.resolution(), [320, 180]);
}

#[test]
fn page_fits_texture_budget() {
    for mib in 1..=24 {
        let (w, h) = dimensions(mib);
        assert!(w <= 320 && h <= 180);
        assert!(60 * w * h * 4 <= u32::from(mib) << 20);
    }
    assert_eq!(dimensions(16), (320, 180));
}

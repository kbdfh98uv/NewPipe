use super::*;
use libloading::Library;
use std::sync::Arc;

#[cfg(target_os = "linux")]
static MODULE: std::sync::Mutex<Option<Arc<Library>>> = std::sync::Mutex::new(None);

// Keep only the loader reference across repeated Linux opens. Each playback
// still owns a fresh client. Single-play sessions release the entire module.
fn load_mpv(path: &std::path::Path) -> Result<Arc<Library>, String> {
    let open = || {
        // SAFETY: only called with the system libmpv soname or the bundled DLL.
        unsafe { Library::new(path) }
            .map(Arc::new)
            .map_err(|e| format!("No se pudo cargar {}: {e}", path.display()))
    };
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        static PREVIOUS: AtomicBool = AtomicBool::new(false);
        if let Some(lib) = MODULE.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok(lib.clone());
        }
        let lib = open()?;
        if PREVIOUS.swap(true, Ordering::Relaxed) {
            let mut cached = MODULE.lock().unwrap_or_else(|e| e.into_inner());
            return Ok(cached.get_or_insert_with(|| lib.clone()).clone());
        }
        Ok(lib)
    }
    #[cfg(not(target_os = "linux"))]
    open()
}
use std::ffi::{CStr, CString, c_char, c_void};
type Handle = *mut c_void;
type Destroy = unsafe extern "C" fn(Handle);
type SetOptionString = unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32;
type Initialize = unsafe extern "C" fn(Handle) -> i32;
type AsyncCommand = unsafe extern "C" fn(Handle, u64, *const *const c_char) -> i32;
type Command = unsafe extern "C" fn(Handle, *const *const c_char) -> i32;
type GetProperty = unsafe extern "C" fn(Handle, *const c_char, i32, *mut c_void) -> i32;
type GetPropertyString = unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char;
type MpvFree = unsafe extern "C" fn(Handle);
type WakeupCallback = unsafe extern "C" fn(Handle);
type SetWakeupCallback = unsafe extern "C" fn(Handle, WakeupCallback, Handle);
#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    userdata: u64,
    data: Handle,
}
type Observe = unsafe extern "C" fn(Handle, u64, *const c_char, i32) -> i32;
type WaitEvent = unsafe extern "C" fn(Handle, f64) -> *const Event;

#[derive(Debug, PartialEq, Eq)]
struct Output {
    window: Option<u64>,
    audio_only: bool,
    nano: bool,
    ahead: String,
    back: String,
    decoder_limit: Option<u8>,
}

impl Output {
    fn new(window: Option<u64>, s: &Settings) -> Self {
        // Different saved limits may yield the same effective mpv buffers.
        let (ahead, back) = demux_limits(s);
        let nano = s.nano();
        Self {
            window,
            audio_only: s.audio_only,
            nano,
            ahead,
            back,
            decoder_limit: decoder_limit(s),
        }
    }
}

#[test]
fn reuse_respects_decoder_policy_across_quality_changes() {
    let mut s = Settings::default();
    let low = Output::new(None, &s);
    s.height = 720;
    let high = Output::new(None, &s);
    assert_ne!(low, high);
    s.height = 1080;
    assert_eq!(Output::new(None, &s), high);
    s.preset("nano");
    let compact = Output::new(None, &s);
    s.height = 480;
    assert_ne!(Output::new(None, &s), compact);
}

pub struct Player {
    h: Handle,
    destroy: Destroy,
    command_fn: Command,
    async_command: AsyncCommand,
    loaded: std::cell::Cell<bool>,
    subtitle_result: std::cell::Cell<Option<bool>>,
    get_property_string: GetPropertyString,
    get_property: GetProperty,
    free: MpvFree,
    set_wakeup_callback: SetWakeupCallback,
    wait_event: WaitEvent,
    observe: Observe,
    changed: std::cell::Cell<bool>,
    sound_changed: std::cell::Cell<bool>,
    path_matches: std::cell::Cell<bool>,
    tracks_changed: std::cell::Cell<bool>,
    decoder_changed: std::cell::Cell<bool>,
    audio_role: std::cell::Cell<AudioRole>,
    manual_audio: bool,
    output: Output,
    url: Arc<str>,
    wake: Option<Box<Box<dyn Fn() + Send + Sync>>>,
    // Keep the DLL loaded until every player field has been dropped.
    _lib: Arc<Library>,
    _trim: TrimAfterUnload,
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.h) }
    }
}
// Rust drops fields in declaration order, including the dynamic library.
// Reclaim free pages after dlclose and library finalizers, not before.
struct TrimAfterUnload;
impl Drop for TrimAfterUnload {
    fn drop(&mut self) {
        // On glibc the decoder and graphics threads can leave large unused
        // arenas. Return free pages only on teardown, never while decoding.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            unsafe extern "C" {
                fn malloc_trim(pad: usize) -> i32;
            }
            malloc_trim(0);
        }
    }
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn check(code: i32) -> Result<(), String> {
    if code < 0 {
        Err(format!("libmpv error {code}"))
    } else {
        Ok(())
    }
}
unsafe extern "C" fn notify_wakeup(data: Handle) {
    if data.is_null() {
        return;
    }

    // SAFETY: libmpv receives this pointer from Player::wake. The boxed
    // callback remains alive until mpv_terminate_destroy returns in Drop.
    let callback = unsafe { &*data.cast::<Box<dyn Fn() + Send + Sync>>() };

    // A Rust panic must never unwind through libmpv's C callback boundary.
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(callback));
}

fn audio_path(a: &str) -> Cow<'_, str> {
    let (separator, escaped) = if cfg!(windows) {
        (';', "\\;")
    } else {
        (':', "\\:")
    };
    if a.contains(separator) {
        Cow::Owned(a.replace(separator, escaped))
    } else {
        Cow::Borrowed(a)
    }
}

// Short option and property names stay on the stack. Always validate the
// terminator and reject interior NULs, including on the long URL path.
fn c_string<'a>(s: &str, buf: &'a mut [u8]) -> Result<Cow<'a, CStr>, String> {
    if s.len() >= buf.len() {
        return CString::new(s).map(Cow::Owned).map_err(err);
    }
    buf[..s.len()].copy_from_slice(s.as_bytes());
    buf[s.len()] = 0;
    CStr::from_bytes_with_nul(&buf[..=s.len()])
        .map(Cow::Borrowed)
        .map_err(err)
}

#[test]
fn option_buffers_reuse_storage_and_reject_embedded_nuls() {
    let mut buf = [0; 5];
    assert_eq!(c_string("long", &mut buf).unwrap().as_ref(), c"long");
    assert_eq!(c_string("v", &mut buf).unwrap().as_ref(), c"v");
    assert_eq!(c_string("extra", &mut buf).unwrap().as_ref(), c"extra");
    assert!(c_string("a\0b", &mut buf).is_err());
    assert!(c_string("long\0url", &mut buf).is_err());
}

impl Player {
    /// Release the loader cache only. Active clients always hold their own Arc.
    /// Never unload the EGL dispatcher or run library destructors under the lock.
    #[cfg(target_os = "linux")]
    pub fn release_idle_module() {
        let module = MODULE.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(lib) = module {
            drop(lib);
            drop(TrimAfterUnload);
        }
    }

    pub fn open(s: &Settings, tracks: &[Track], wid: Option<u64>) -> Result<Self, String> {
        Self::open_at(s, tracks, wid, 0.)
    }
    pub fn open_at(
        s: &Settings,
        tracks: &[Track],
        wid: Option<u64>,
        seconds: f64,
    ) -> Result<Self, String> {
        Self::open_selected(s, select_tracks(tracks, s)?, wid, seconds)
    }
    pub fn open_selected(
        s: &Settings,
        pair: Selection<'_>,
        wid: Option<u64>,
        seconds: f64,
    ) -> Result<Self, String> {
        let url = pair.primary.url.as_ref();
        let audio = pair.audio.map(|a| a.url.as_ref());
        let path = if cfg!(windows) {
            std::env::current_exe()
                .map_err(err)?
                .with_file_name("libmpv-2.dll")
        } else {
            "libmpv.so.2".into()
        };
        // Symbols follow mpv/client.h API 2. Library outlives the unique client handle.
        unsafe {
            let lib = load_mpv(&path)?;
            let destroy = *lib.get::<Destroy>(b"mpv_terminate_destroy").map_err(err)?;
            let create = *lib
                .get::<unsafe extern "C" fn() -> Handle>(b"mpv_create")
                .map_err(err)?;
            let set = *lib
                .get::<SetOptionString>(b"mpv_set_option_string")
                .map_err(err)?;
            let initialize = *lib.get::<Initialize>(b"mpv_initialize").map_err(err)?;
            let async_command = *lib.get::<AsyncCommand>(b"mpv_command_async").map_err(err)?;
            let command_fn = *lib.get::<Command>(b"mpv_command").map_err(err)?;
            let get_property = *lib.get::<GetProperty>(b"mpv_get_property").map_err(err)?;
            let get_property_string = *lib
                .get::<GetPropertyString>(b"mpv_get_property_string")
                .map_err(err)?;
            let free = *lib.get::<MpvFree>(b"mpv_free").map_err(err)?;
            let set_wakeup_callback = *lib
                .get::<SetWakeupCallback>(b"mpv_set_wakeup_callback")
                .map_err(err)?;
            let wait_event = *lib.get::<WaitEvent>(b"mpv_wait_event").map_err(err)?;

            let observe = *lib.get::<Observe>(b"mpv_observe_property").map_err(err)?;
            let h = create();
            if h.is_null() {
                return Err("mpv_create".into());
            }
            let p = Self {
                h,
                destroy,
                command_fn,
                async_command,
                loaded: Default::default(),
                subtitle_result: Default::default(),
                get_property_string,
                get_property,
                free,
                set_wakeup_callback,
                wait_event,
                observe,
                changed: Default::default(),
                sound_changed: Default::default(),
                path_matches: Default::default(),
                tracks_changed: std::cell::Cell::new(true),
                decoder_changed: std::cell::Cell::new(true),
                audio_role: std::cell::Cell::new(pair.role),
                manual_audio: pair.manual_audio,
                output: Output::new(wid, s),
                url: pair.primary.url.clone(),
                wake: None,
                _lib: lib,
                _trim: TrimAfterUnload,
            };
            let mut opts = playback_options(s);
            #[cfg(target_os = "linux")]
            if !s.audio_only
                && s.nano()
                && std::env::var_os("DISPLAY").is_some()
                && std::env::var_os("NP_MPV_AUTO_GPU").is_none()
            {
                // Keep the EGL dispatcher loaded for the lifetime of the X11 UI.
                // Repeated dlclose/dlopen lost video after ten cycles on Mesa.
                // No mpv handle, drawable, texture or decoder is cached here.
                static EGL: std::sync::OnceLock<Option<Library>> = std::sync::OnceLock::new();
                if EGL
                    .get_or_init(|| Library::new("libEGL.so.1").ok())
                    .is_some()
                {
                    opts.push(("gpu-api", "opengl".into()));
                }
            }
            opts.extend(stream_network_options(url));
            if seconds > 0. {
                opts.push(("start", seconds.to_string().into()));
            }
            if std::env::var_os("NP_TEST_HEADLESS").is_some() {
                opts.push(("gpu-sw", "yes".into()));
                opts.push(("hwdec", "no".into()));
                opts.push(("ao", "null".into()));
            }
            opts.push(("vo", if s.audio_only { "null" } else { "gpu" }.into()));
            if let Some(w) = wid {
                opts.push(("wid", w.to_string().into()))
            }
            if let Some(a) = audio {
                opts.push(("audio-files", audio_path(a)));
            }
            // Cheap scalers, applied first so later options win. mpv older
            // than 0.37 has no such profile and keeps its defaults.
            let _ = set(h, c"profile".as_ptr(), c"fast".as_ptr());
            let mut key = [0; 48];
            let mut value = [0; 192];
            for (k, v) in opts {
                let name = c_string(k, &mut key)?;
                let data = c_string(&v, &mut value)?;
                check(set(h, name.as_ptr(), data.as_ptr())).map_err(|e| format!("{k}: {e}"))?
            }
            // Newer libmpv builds may provide libcurl's HTTP backend. Apply
            // these options only to YouTube's CDN and ignore unsupported ones,
            // so older FFmpeg-only builds keep their normal playback path.
            if super::is_youtube_cdn(url) {
                let _ = set(h, c"curl-connect-timeout".as_ptr(), c"6".as_ptr());
                let _ = set(h, c"curl-max-request-size".as_ptr(), c"8MiB".as_ptr());
                if s.nano() {
                    // 2 MiB per connection (video + audio) added ~5 MB of
                    // private memory on top of the demux cache without any
                    // measurable buffering benefit at 480p on a N100.
                    let _ = set(h, c"curl-buffer-size".as_ptr(), c"128KiB".as_ptr());
                }
            }
            // Diagnostic overrides for benchmarks. Same idea as NP_TEST_HEADLESS:
            // never set in a release, only when explicitly asked to probe costs.
            if let Ok(extra) = std::env::var("NP_MPV_OPTIONS") {
                let mut ekey = [0; 64];
                let mut evalue = [0; 256];
                for pair in extra.split(',').filter(|s| !s.is_empty()) {
                    let Some((k, v)) = pair.split_once('=') else {
                        continue;
                    };
                    let name = c_string(k, &mut ekey)?;
                    let data = c_string(v, &mut evalue)?;
                    let _ = set(h, name.as_ptr(), data.as_ptr());
                }
            }
            check(initialize(h))?;
            p.command(&["loadfile", url])?;
            Ok(p)
        }
    }
    pub fn audio_output_only(&self) -> bool {
        self.output.audio_only
    }
    pub fn audio_role(&self) -> AudioRole {
        self.audio_role.get()
    }

    // A manifest can expose additional languages only after the demuxer opens.
    fn select_original(&self) -> Result<(), String> {
        use std::fmt::Write;

        fn field<'a>(path: &'a mut String, prefix: usize, key: &str) -> Result<&'a CStr, String> {
            path.truncate(prefix);
            path.push_str(key);
            path.push('\0');
            CStr::from_bytes_with_nul(path.as_bytes()).map_err(err)
        }

        // Explicit provider choices take precedence over automatic title
        // detection, including across reconnects and resolution changes.
        if self.manual_audio {
            return Ok(());
        }
        let count = self
            .read_text(c"track-list/count", |s| {
                s.to_str().ok()?.parse::<usize>().ok()
            })
            .flatten()
            .unwrap_or(0);
        // With one confirmed original track there is no alternative to select.
        if count == 0
            || (count == 1
                && self.audio_role.get() == AudioRole::Original
                && self.flag(c"track-list/0/selected") == Some(true))
        {
            return Ok(());
        }
        let mut total = 0;
        let mut dubbed = false;
        let mut path = String::with_capacity(32);
        for i in 0..count.min(256) {
            path.clear();
            write!(path, "track-list/{i}/").map_err(err)?;
            let prefix = path.len();
            let kind = field(&mut path, prefix, "type")?;
            if self.read_text(kind, |t| t == c"audio") != Some(true) {
                continue;
            }
            total += 1;
            let title = field(&mut path, prefix, "title")?;
            let role = self.read_text(title, |title| {
                let title = title.to_string_lossy();
                let contains = |word: &[u8]| {
                    title
                        .as_bytes()
                        .windows(word.len())
                        .any(|part| part.eq_ignore_ascii_case(word))
                };
                if contains(b"dubbed") || contains(b"doblado") {
                    AudioRole::Alternate
                } else if title
                    .split(|c: char| !c.is_alphabetic())
                    .any(|s| s.eq_ignore_ascii_case("original"))
                {
                    AudioRole::Original
                } else {
                    AudioRole::Unknown
                }
            });
            if role == Some(AudioRole::Alternate) {
                dubbed = true;
                continue;
            }
            if role == Some(AudioRole::Original)
                || self.flag(field(&mut path, prefix, "original")?) == Some(true)
            {
                if self.flag(field(&mut path, prefix, "selected")?) != Some(true) {
                    let Some(id) = self.property_cstr(field(&mut path, prefix, "id")?) else {
                        continue;
                    };
                    self.command(&["set", "aid", &id])?;
                }
                self.audio_role.set(AudioRole::Original);
                return Ok(());
            }
        }
        if (total > 1 || dubbed) && self.audio_role.get() != AudioRole::Original {
            self.command(&["set", "aid", "no"])?;
            self.audio_role.set(AudioRole::Alternate);
        }
        Ok(())
    }

    pub fn can_reuse(&self, next_url: &str) -> bool {
        same_network_policy(&self.url, next_url)
    }

    pub fn take_loaded(&self) -> bool {
        self.loaded.take()
    }
    pub fn take_subtitle_result(&self) -> Option<bool> {
        self.subtitle_result.take()
    }
    /// Network I/O must not block the egui thread. mpv copies the parameters.
    pub fn add_subtitle(&self, url: &str) -> Result<(), String> {
        let url = CString::new(url).map_err(err)?;
        let args = [
            c"sub-add".as_ptr(),
            url.as_ptr(),
            c"select".as_ptr(),
            c"NewPipe".as_ptr(),
            std::ptr::null(),
        ];
        unsafe { check((self.async_command)(self.h, 1, args.as_ptr())) }
    }
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        if matches!(args.first(), Some(&"loadfile" | &"loadlist" | &"stop")) {
            self.path_matches.set(false);
        }
        // Common control commands fit on the stack. Keep the general path
        // below for long URLs, subtitles and commands with many arguments.
        let mut storage = [0u8; 256];
        let mut ptrs = [std::ptr::null::<c_char>(); 9];
        if args.len() < ptrs.len() {
            let mut tail = storage.as_mut_slice();
            for (index, arg) in args.iter().enumerate() {
                if arg.len() >= tail.len() {
                    return self.long_command(args, &mut ptrs);
                }
                if arg.as_bytes().contains(&0) {
                    return Err("Argumento de mpv con byte nulo".into());
                }
                let (part, rest) = tail.split_at_mut(arg.len() + 1);
                part[..arg.len()].copy_from_slice(arg.as_bytes());
                ptrs[index] = part.as_ptr().cast();
                tail = rest;
            }
            // Each part ends in its untouched zero byte. The final pointer
            // is null and mpv_command consumes the arguments synchronously.
            return unsafe { check((self.command_fn)(self.h, ptrs.as_ptr())) };
        }
        self.long_command(args, &mut ptrs)
    }
    fn long_command(&self, args: &[&str], slots: &mut [*const c_char]) -> Result<(), String> {
        // Build all strings before taking pointers, so no reallocation
        // can invalidate them while libmpv consumes the command.
        let mut storage = Vec::with_capacity(args.iter().map(|arg| arg.len() + 1).sum());
        for arg in args {
            if arg.as_bytes().contains(&0) {
                return Err("Argumento de mpv con byte nulo".into());
            }
            storage.extend_from_slice(arg.as_bytes());
            storage.push(0);
        }
        // A long media URL usually still fits the caller's pointer array.
        let mut extra;
        let ptrs = if args.len() < slots.len() {
            slots
        } else {
            extra = vec![std::ptr::null(); args.len() + 1];
            extra.as_mut_slice()
        };
        let mut offset = 0;
        for (slot, arg) in ptrs.iter_mut().zip(args) {
            *slot = storage[offset..].as_ptr().cast::<c_char>();
            offset += arg.len() + 1;
        }
        ptrs[args.len()] = std::ptr::null();
        unsafe { check((self.command_fn)(self.h, ptrs.as_ptr())) }
    }
    pub fn property(&self, name: &str) -> Option<String> {
        let mut buf = [0; 64];
        self.property_cstr(&c_string(name, &mut buf).ok()?)
    }
    pub fn property_cstr(&self, name: &CStr) -> Option<String> {
        self.read_text(name, |s| s.to_string_lossy().into_owned())
    }
    // A borrowed mpv value can be compared or parsed before mpv_free. The
    // callback cannot return a reference into the temporary allocation.
    fn read_text<T>(&self, name: &CStr, read: impl FnOnce(&CStr) -> T) -> Option<T> {
        unsafe {
            let value = (self.get_property_string)(self.h, name.as_ptr());
            if value.is_null() {
                return None;
            }
            let result = read(CStr::from_ptr(value));
            (self.free)(value.cast());
            Some(result)
        }
    }
    /// MPV_FORMAT_DOUBLE writes one C double, without allocating a string.
    pub fn number(&self, name: &CStr) -> Option<f64> {
        let mut value = 0.0_f64;
        // SAFETY: mpv_get_property is synchronous. Format 5 requires double*.
        let code =
            unsafe { (self.get_property)(self.h, name.as_ptr(), 5, (&raw mut value).cast()) };
        (code >= 0 && value.is_finite()).then_some(value)
    }
    pub fn flag(&self, name: &CStr) -> Option<bool> {
        let mut value = 0_i32;
        // SAFETY: MPV_FORMAT_FLAG (3) writes a C int, not a Rust bool.
        let code =
            unsafe { (self.get_property)(self.h, name.as_ptr(), 3, (&raw mut value).cast()) };
        (code >= 0).then_some(value != 0)
    }
    pub fn position(&self) -> Option<f64> {
        // A stale time-pos must never be saved against a newly requested URL.
        let matches = self
            .read_text(c"path", |path| path.to_bytes() == self.url.as_bytes())
            .unwrap_or(false);
        self.path_matches.set(matches);
        if matches { self.time_position() } else { None }
    }
    fn time_position(&self) -> Option<f64> {
        self.number(c"time-pos").filter(|v| *v >= 0.)
    }

    /// Called only after draining events. The observed path has already been
    /// compared with this URL. Explicit saves and track switches still call
    /// position() to verify the current file synchronously.
    pub fn tick_position(&self) -> Option<f64> {
        if self.has_wakeup() && self.path_matches.get() {
            self.time_position()
        } else {
            self.position()
        }
    }
    /// Reuse only an equivalent output and HTTP policy. A rejected command
    /// invalidates the client; the caller then opens a clean one.
    pub fn reload(
        &mut self,
        s: &Settings,
        tracks: &[Track],
        wid: Option<u64>,
        seconds: f64,
        paused: bool,
    ) -> Result<(), String> {
        self.reload_selected(s, select_tracks(tracks, s)?, wid, seconds, paused)
    }
    pub fn reload_selected(
        &mut self,
        s: &Settings,
        pair: Selection<'_>,
        wid: Option<u64>,
        seconds: f64,
        paused: bool,
    ) -> Result<(), String> {
        let url = pair.primary.url.as_ref();
        let audio = pair.audio.map(|a| a.url.as_ref());
        let same_primary = Arc::ptr_eq(&self.url, &pair.primary.url);
        if self.output != Output::new(wid, s) || (!same_primary && !self.can_reuse(url)) {
            return Err("Cambió la configuración de salida".into());
        }
        self.command(&[
            "set",
            "audio-files",
            &audio.map(audio_path).unwrap_or_default(),
        ])?;
        self.set_start(seconds)?;
        self.command(&["set", "pause", if paused { "yes" } else { "no" }])?;
        self.command(&["set", "aid", "auto"])?;
        self.command(&["set", "vid", if s.audio_only { "no" } else { "auto" }])?;
        self.command(&["loadfile", url, "replace"])?;
        if !same_primary {
            self.url = pair.primary.url.clone();
        }
        self.loaded.set(false);
        self.subtitle_result.set(None);
        self.audio_role.set(pair.role);
        self.manual_audio = pair.manual_audio;
        Ok(())
    }
    fn set_start(&self, pos: f64) -> Result<(), String> {
        if pos == 0. {
            self.command(&["set", "start", "0"])
        } else {
            self.command(&["set", "start", &pos.to_string()])
        }
    }
    pub fn resume(&self, pos: f64) -> Result<(), String> {
        self.set_start(pos)?;
        self.command(&["loadfile", &self.url, "replace"])
    }
    pub fn has_wakeup(&self) -> bool {
        self.wake.is_some()
    }
    pub fn wake(&mut self, f: impl Fn() + Send + Sync + 'static) -> Result<(), String> {
        if self.h.is_null() {
            return Err("El reproductor no está inicializado".into());
        }
        if self.wake.is_some() {
            return Ok(());
        }
        // MPV_FORMAT_NONE only signals changes. Never subscribe to time-pos
        // since that could wake the UI for every decoded frame.
        for key in [c"paused-for-cache", c"pause", c"duration"] {
            check(unsafe { (self.observe)(self.h, 1, key.as_ptr(), 0) })?;
        }
        for key in [c"volume", c"mute"] {
            check(unsafe { (self.observe)(self.h, 4, key.as_ptr(), 0) })?;
        }
        check(unsafe { (self.observe)(self.h, 5, c"path".as_ptr(), 0) })?;
        // Isolate track updates from volume/position refreshes.
        for key in [c"track-list", c"aid", c"vid", c"sid"] {
            check(unsafe { (self.observe)(self.h, 2, key.as_ptr(), 0) })?;
        }
        if !self.output.audio_only {
            for key in [c"hwdec-current", c"video-format"] {
                check(unsafe { (self.observe)(self.h, 3, key.as_ptr(), 0) })?;
            }
        }
        let mut cb: Box<Box<dyn Fn() + Send + Sync>> = Box::new(Box::new(f));
        // Stable callback storage remains alive through terminate_destroy.
        unsafe {
            (self.set_wakeup_callback)(
                self.h,
                notify_wakeup,
                (&mut *cb as *mut Box<dyn Fn() + Send + Sync>).cast(),
            )
        }
        self.wake = Some(cb);
        Ok(())
    }
    pub fn take_decoder_changed(&self) -> bool {
        self.decoder_changed.take()
    }
    pub fn take_tracks_changed(&self) -> bool {
        self.tracks_changed.take()
    }
    pub fn take_sound_changed(&self) -> bool {
        self.sound_changed.take()
    }
    pub fn take_controls_changed(&self) -> bool {
        self.changed.replace(false)
    }
    pub fn event(&self, timeout: f64) -> Result<Option<Outcome>, String> {
        unsafe {
            let mut delay = timeout;
            loop {
                let event = (self.wait_event)(self.h, delay);
                if event.is_null() {
                    return Err("libmpv devolvió un evento nulo".into());
                }
                let e = &*event;
                delay = 0.;
                // START_FILE, END_FILE, FILE_LOADED, queue overflow or a path
                // notification invalidate the fast progress path, including redirects.
                if matches!(e.id, 6..=8 | 24) || (e.id == 22 && e.userdata == 5) {
                    self.path_matches.set(false);
                }
                match e.id {
                    0 => return Ok(None),
                    1 => return Ok(Some(Outcome::Closed)),
                    // FILE_LOADED, PLAYBACK_RESTART (including seeks), PROPERTY_CHANGE.
                    5 if e.userdata == 1 => self.subtitle_result.set(Some(e.error >= 0)),
                    8 => {
                        self.loaded.set(true);
                        self.decoder_changed.set(true);
                        self.tracks_changed.set(true);
                        self.select_original()?;
                        self.changed.set(true);
                    }
                    22 if e.userdata == 4 => self.sound_changed.set(true),
                    22 if e.userdata == 3 => self.decoder_changed.set(true),
                    22 if e.userdata == 2 => self.tracks_changed.set(true),
                    24 => {
                        self.changed.set(true);
                        self.tracks_changed.set(true);
                        self.decoder_changed.set(true);
                    }
                    21 | 22 => self.changed.set(true),
                    7 if !e.data.is_null() => {
                        let d = e.data.cast::<i32>();
                        if let Some(outcome) = end_file(*d, *d.add(1)) {
                            return Ok(Some(outcome));
                        }
                    }
                    _ => (),
                }
            }
        }
    }
    pub fn wait(&self) -> Result<(), String> {
        use std::time::{Duration, Instant};

        let mut retry = Retry::default();
        let mut next_sample = Instant::now() + Duration::from_secs(1);
        loop {
            // CLI only needs a checkpoint for reconnecting. Event bursts from
            // the decoder should not trigger a synchronous path read each time.
            let timeout = next_sample.saturating_duration_since(Instant::now());
            match self.event(timeout.as_secs_f64())? {
                Some(Outcome::Ended | Outcome::Closed) => return Ok(()),
                Some(Outcome::Failed(code)) => {
                    let Some(delay) = retry.delay(code) else {
                        return check(code);
                    };
                    std::thread::sleep(delay);
                    self.resume(retry.position)?;
                    next_sample = Instant::now() + Duration::from_secs(1);
                }
                None if Instant::now() >= next_sample => {
                    if let Some(pos) = self.tick_position() {
                        retry.position = pos;
                    }
                    next_sample = Instant::now() + Duration::from_secs(1);
                }
                None => (),
            }
        }
    }
}

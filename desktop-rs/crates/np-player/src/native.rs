use super::*;
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_void};
type Handle = *mut c_void;
type Destroy = unsafe extern "C" fn(Handle);
#[repr(C)]
struct Event {
    id: i32,
    error: i32,
    userdata: u64,
    data: Handle,
}
pub struct Player {
    lib: Library,
    h: Handle,
    destroy: Destroy,
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.h) }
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
impl Player {
    pub fn open(s: &Settings, tracks: &[Track], wid: Option<u64>) -> Result<Self, String> {
        let (url, audio) = select(tracks, s)?;
        let path = if cfg!(windows) {
            std::env::current_exe()
                .map_err(err)?
                .with_file_name("libmpv-2.dll")
        } else {
            "libmpv.so.2".into()
        };
        // Symbols follow mpv/client.h API 2. Library outlives the unique client handle.
        unsafe {
            let lib = Library::new(&path)
                .map_err(|e| format!("No se pudo cargar {}: {e}", path.display()))?;
            let destroy = *lib.get::<Destroy>(b"mpv_terminate_destroy").map_err(err)?;
            let h = lib
                .get::<unsafe extern "C" fn() -> Handle>(b"mpv_create")
                .map_err(err)?();
            if h.is_null() {
                return Err("mpv_create".into());
            }
            let p = Self { lib, h, destroy };
            let set = p
                .lib
                .get::<unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32>(
                    b"mpv_set_option_string",
                )
                .map_err(err)?;
            let mut opts = options(s);
            if std::env::var_os("NP_TEST_HEADLESS").is_some() {
                opts.push(("gpu-sw", "yes".into()));
                opts.push(("hwdec", "no".into()));
                opts.push(("ao", "null".into()));
            }
            opts.push(("vo", "gpu".into()));
            if let Some(w) = wid {
                opts.push(("wid", w.to_string()))
            }
            if let Some(a) = audio {
                opts.push((
                    "audio-files",
                    if cfg!(windows) {
                        a.replace(';', "\\;")
                    } else {
                        a.replace(':', "\\:")
                    },
                ))
            }
            for (k, v) in opts {
                check(set(
                    h,
                    CString::new(k).map_err(err)?.as_ptr(),
                    CString::new(v).map_err(err)?.as_ptr(),
                ))
                .map_err(|e| format!("{k}: {e}"))?
            }
            check(p
                .lib
                .get::<unsafe extern "C" fn(Handle) -> i32>(b"mpv_initialize")
                .map_err(err)?(h))?;
            p.command(&["loadfile", url])?;
            Ok(p)
        }
    }
    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let a = args
            .iter()
            .map(|x| CString::new(*x))
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        let mut ptrs: Vec<_> = a.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        unsafe {
            check(self
                .lib
                .get::<unsafe extern "C" fn(Handle, *const *const c_char) -> i32>(b"mpv_command")
                .map_err(err)?(self.h, ptrs.as_ptr()))
        }
    }
    pub fn property(&self, name: &str) -> Option<String> {
        unsafe {
            let free = self
                .lib
                .get::<unsafe extern "C" fn(Handle)>(b"mpv_free")
                .ok()?;
            let p = self
                .lib
                .get::<unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char>(
                    b"mpv_get_property_string",
                )
                .ok()?(self.h, CString::new(name).ok()?.as_ptr());
            if p.is_null() {
                return None;
            }
            let v = CStr::from_ptr(p).to_string_lossy().into_owned();
            free(p.cast());
            Some(v)
        }
    }
    pub fn wait(&self) -> Result<(), String> {
        unsafe {
            let wait = self
                .lib
                .get::<unsafe extern "C" fn(Handle, f64) -> *const Event>(b"mpv_wait_event")
                .map_err(err)?;
            loop {
                let e = &*wait(self.h, -1.0);
                match e.id {
                    1 => return Ok(()),
                    7 => {
                        if !e.data.is_null() {
                            return check(*e.data.cast::<i32>().add(1));
                        }
                        return check(e.error);
                    }
                    _ => (),
                }
            }
        }
    }
}

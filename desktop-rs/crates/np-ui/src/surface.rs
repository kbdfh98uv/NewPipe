use raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(target_os = "linux")]
use x11_dl::xlib;
// Make the embedded video transparent to input only. egui owns mouse gestures.
#[cfg(target_os = "linux")]
#[link(name = "libXext.so.6", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn XShapeCombineRectangles(
        display: *mut xlib::Display,
        win: xlib::Window,
        kind: i32,
        x: i32,
        y: i32,
        rectangles: *mut xlib::XRectangle,
        n: i32,
        op: i32,
        order: i32,
    );
}
pub struct Surface {
    pub id: u64,
    /// Last placement sent to the window system.
    placed: std::cell::Cell<Option<Option<[i32; 4]>>>,
    #[cfg(target_os = "linux")]
    x: xlib::Xlib,
    #[cfg(target_os = "linux")]
    display: *mut xlib::Display,
}
impl Surface {
    pub fn new(frame: &eframe::Frame) -> Result<Self, String> {
        let handle = frame.window_handle().map_err(|e| e.to_string())?.as_raw();
        // Only use the native parent during its lifetime. mpv is dropped before this child.
        #[cfg(target_os = "linux")]
        unsafe {
            let parent = match handle {
                RawWindowHandle::Xlib(w) => w.window,
                RawWindowHandle::Xcb(w) => w.window.get() as u64,
                _ => return Err("Se requiere X11 o XWayland".into()),
            };
            let x = xlib::Xlib::open().map_err(|e| e.to_string())?;
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return Err("XOpenDisplay".into());
            }
            let id = (x.XCreateSimpleWindow)(display, parent, 0, 0, 1, 1, 0, 0, 0);
            // ShapeInput, ShapeSet with an empty region.
            XShapeCombineRectangles(display, id, 2, 0, 0, std::ptr::null_mut(), 0, 0, 0);
            (x.XSync)(display, 0);
            Ok(Self {
                id,
                placed: Default::default(),
                x,
                display,
            })
        }
        #[cfg(windows)]
        unsafe {
            let RawWindowHandle::Win32(w) = handle else {
                return Err("HWND".into());
            };
            let id = CreateWindowExW(
                0,
                "STATIC\0".encode_utf16().collect::<Vec<_>>().as_ptr(),
                std::ptr::null(),
                0x4e000000, // WS_DISABLED forwards pointer input to the parent HWND.
                0,
                0,
                1,
                1,
                w.hwnd.get(),
                0,
                0,
                0,
            );
            if id == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Self {
                id: id as u64,
                placed: Default::default(),
            })
        }
    }
    /// Some X11 drivers leave the mpv child unmapped if its parent was
    /// hidden during initialization. Do this once per file, never per frame.
    #[cfg(target_os = "linux")]
    pub fn show_video(&self) {
        unsafe {
            (self.x.XMapSubwindows)(self.display, self.id);
            (self.x.XFlush)(self.display);
        }
    }
    pub fn place(&self, rect: Option<[i32; 4]>) {
        // Moving the child on every UI frame repaints it over the video.
        let previous = self.placed.replace(Some(rect));
        if previous == Some(rect) {
            return;
        }
        let visibility_changed = previous.is_none_or(|old| old.is_some() != rect.is_some());
        unsafe {
            #[cfg(target_os = "linux")]
            {
                if let Some([x, y, w, h]) = rect {
                    (self.x.XMoveResizeWindow)(
                        self.display,
                        self.id,
                        x,
                        y,
                        w.max(1) as u32,
                        h.max(1) as u32,
                    );
                    if visibility_changed {
                        (self.x.XMapWindow)(self.display, self.id);
                    }
                } else {
                    (self.x.XUnmapWindow)(self.display, self.id);
                }
                (self.x.XFlush)(self.display);
            }
            #[cfg(windows)]
            {
                if let Some([x, y, w, h]) = rect {
                    MoveWindow(self.id as isize, x, y, w, h, 1);
                }
                if visibility_changed {
                    ShowWindow(self.id as isize, if rect.is_some() { 5 } else { 0 });
                }
            }
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            #[cfg(target_os = "linux")]
            {
                (self.x.XCloseDisplay)(self.display);
            }
            #[cfg(windows)]
            {
                DestroyWindow(self.id as isize);
            }
        }
    }
}
#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: isize,
    ) -> isize;
    fn MoveWindow(id: isize, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
    fn ShowWindow(id: isize, cmd: i32) -> i32;
    fn DestroyWindow(id: isize) -> i32;
}

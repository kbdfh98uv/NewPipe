"""Apply the Windows ABI bindings only to the runner's disposable checkout."""
from pathlib import Path

def edit(file, *pairs):
    p = Path(file + ".blood")
    s = p.read_text()
    for old, new in pairs:
        if old not in s:
            raise ValueError((file, old))
        s = s.replace(old, new)
    p.write_text(s)

edit("gtk_api", ('"gdk_x11_window_get_type"', '"gdk_window_get_type"'),
     ('"gdk_x11_window_get_xid"', '"gdk_win32_window_get_handle"'))
edit("mpv", ('name: std.ffi.CStr, flags: i32', 'name: std.ffi.CStr'),
     ('"dlopen"', '"LoadLibraryA"'), ('"dlsym"', '"GetProcAddress"'),
     ('"dlclose"', '"FreeLibrary"'), ('c"libmpv.so.2", 2', 'c"libmpv-2.dll"'),
     ('Media.locale(1,', 'Media.locale(4,'), ('c"x11"', 'c"gpu"'))
edit("sqlite", ('"open"', '"_open"'), ('"write"', '"_write"'),
     ('"fsync"', '"_commit"'), ('"close"', '"_close"'), ('"unlink"', '"_unlink"'),
     ('data: [u8]) -> i64 = "_write"', 'data: [u8]) -> i32 = "_write"'),
     ('path, 193, 384', 'path, 33537, 384'))
edit("package", ('"dlopen", "dlclose", "dlsym"', '"LoadLibraryA", "FreeLibrary", "GetProcAddress"'),
     ('"open", "write", "close", "fsync", "unlink"', '"_open", "_write", "_close", "_commit", "_unlink"'),
     ('"dl", ', '"kernel32", '))
edit("settings", ('let exe = std.sys.Fs.read_link("/proc/self/exe") ?? ""',
                  'let exe = "VoltTube.exe"'))

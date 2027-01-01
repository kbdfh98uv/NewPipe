"""Read RGB pixels on the isolated Xvfb display through GTK's own libraries."""
import ctypes as c
from contextlib import contextmanager


def symbol(library, name, result, *args):
    fn = getattr(library, name)
    fn.argtypes = args
    fn.restype = result
    return fn


gdk = c.CDLL("libgdk-3.so.0")
ptr = c.c_void_p
integer = c.c_int
init = symbol(gdk, "gdk_init_check", integer, ptr, ptr)
root = symbol(gdk, "gdk_get_default_root_window", ptr)
capture = symbol(gdk, "gdk_pixbuf_get_from_window", ptr, ptr, integer, integer, integer, integer)
stride = symbol(gdk, "gdk_pixbuf_get_rowstride", integer, ptr)
channels = symbol(gdk, "gdk_pixbuf_get_n_channels", integer, ptr)
pixels = symbol(gdk, "gdk_pixbuf_get_pixels", c.POINTER(c.c_ubyte), ptr)
release = symbol(gdk, "g_object_unref", None, ptr)


@contextmanager
def screenshot(width=1110, height=730):
    assert init(None, None), "Xvfb display required"
    image = capture(root(), 0, 0, width, height)
    assert image
    try:
        row, step, data = stride(image), channels(image), pixels(image)

        def rgb(x, y):
            assert 0 <= x < width and 0 <= y < height
            start = y * row + x * step
            return tuple(data[start:start + 3])

        yield rgb
    finally:
        release(image)


def check_home():
    # Compare the nine background swatches, away from labels, icons and corners.
    colors = (0x481839, 0x282155, 0x0A4246, 0x112E57, 0x392353, 0x632422,
              0x153B29, 0x582C13, 0x253461)
    with screenshot() as rgb:
        for i, color in enumerate(colors):
            x, y = 120 + (i % 3) * 335, 135 + (i // 3) * 167
            assert rgb(x, y) == tuple(color.to_bytes(3, "big")), (x, y, rgb(x, y))


def seek_bar_y():
    # Menus and font metrics vary across distros. Find the actual trough
    # instead of assuming a fixed Y coordinate below the video.
    with screenshot() as rgb:
        matches = [y for y in range(510, 625)
                   if all(rgb(x, y) == (65, 65, 65) for x in (510, 580, 630))]
        assert matches, "no seek bar"
        return matches[len(matches) // 2]

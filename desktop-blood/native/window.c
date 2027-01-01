// SPDX-License-Identifier: GPL-3.0-or-later
// GTK owns widgets and signal lifetimes. Only numeric actions and copied
// strings cross the boundary; GTK never calls back into Blood.
#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <stdint.h>
#include <string.h>

enum { MAX_WIDGETS = 256, MAX_ROWS = 60 };
static GtkWidget *w[MAX_WIDGETS], *covers[MAX_ROWS];
static int action;
static gboolean closing;

static void clicked(GtkWidget *widget, gpointer data) {
    (void)widget;
    action = GPOINTER_TO_INT(data);
}

static gboolean close_request(GtkWidget *widget, GdkEvent *event, gpointer data) {
    (void)widget; (void)event; (void)data;
    closing = TRUE;
    return TRUE; // Give the player time to release its X11 child.
}

static gboolean hotkey(GtkWidget *widget, GdkEventKey *e, gpointer data) {
    (void)data;
    if ((e->state & GDK_CONTROL_MASK) && (e->keyval == GDK_KEY_l || e->keyval == GDK_KEY_k)) {
        gtk_widget_grab_focus(w[2]);
        gtk_editable_select_region(GTK_EDITABLE(w[2]), 0, -1);
    } else if ((e->state & GDK_CONTROL_MASK) && e->keyval == GDK_KEY_q) closing = TRUE;
    else if (e->keyval == GDK_KEY_Escape) action = 90;
    else if (e->keyval == GDK_KEY_F11) action = 91;
    else if (GTK_IS_ENTRY(gtk_window_get_focus(GTK_WINDOW(widget)))) return FALSE;
    else if (e->keyval == GDK_KEY_space) action = 80;
    else if (e->keyval == GDK_KEY_Up) action = 86;
    else if (e->keyval == GDK_KEY_Down) action = 85;
    else if (e->keyval == GDK_KEY_m) action = 88;
    else if (e->keyval == GDK_KEY_s) action = 89;
    else if (e->keyval == GDK_KEY_f) action = 91;
    else if (e->keyval == GDK_KEY_c) action = 92;
    else if (e->keyval == GDK_KEY_a) action = 93;
    else if (e->keyval == GDK_KEY_Left) action = 81;
    else if (e->keyval == GDK_KEY_Right) action = 82;
    else return FALSE;
    return TRUE;
}

int vt_window(const char *css) {
    if (!gtk_init_check(NULL, NULL)) return 0;
    GtkCssProvider *provider = gtk_css_provider_new();
    GError *error = NULL;
    if (!gtk_css_provider_load_from_data(provider, css, -1, &error)) {
        g_warning("VoltTube: %s", error->message);
        g_error_free(error);
        g_object_unref(provider);
        return 0;
    }
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(),
        GTK_STYLE_PROVIDER(provider), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    g_object_unref(provider);
    w[0] = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_default_size(GTK_WINDOW(w[0]), 1110, 730);
    gtk_window_set_title(GTK_WINDOW(w[0]), "VoltTube");
    gtk_window_set_icon_name(GTK_WINDOW(w[0]), "video-x-generic");
    g_signal_connect(w[0], "delete-event", G_CALLBACK(close_request), NULL);
    g_signal_connect(w[0], "key-press-event", G_CALLBACK(hotkey), NULL);
    return 1;
}

static void style(GtkWidget *widget, const char *name) {
    if (*name) gtk_style_context_add_class(gtk_widget_get_style_context(widget), name);
}

static GtkWidget *label(const char *text, const char *css) {
    GtkWidget *item = gtk_label_new(text);
    gtk_label_set_xalign(GTK_LABEL(item), 0.0);
    gtk_label_set_ellipsize(GTK_LABEL(item), PANGO_ELLIPSIZE_END);
    gtk_label_set_max_width_chars(GTK_LABEL(item), 96);
    style(item, css);
    return item;
}

static void pack(GtkWidget *parent, GtkWidget *item, int expand) {
    if (GTK_IS_BOX(parent))
        gtk_box_pack_start(GTK_BOX(parent), item, expand, TRUE, 0);
    else gtk_container_add(GTK_CONTAINER(parent), item);
}

void vt_add(int id, int parent, const char *type, const char *text, const char *css, int expand) {
    g_return_if_fail(id > 0 && id < MAX_WIDGETS && parent >= 0 && parent < MAX_WIDGETS);
    GtkWidget *item;
    if (!strcmp(type, "row")) item = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    else if (!strcmp(type, "col")) item = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    else if (!strcmp(type, "scroll")) {
        item = gtk_scrolled_window_new(NULL, NULL);
        gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(item), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    } else if (!strcmp(type, "button")) {
        item = gtk_button_new_with_label(text);
        g_signal_connect(item, "clicked", G_CALLBACK(clicked), GINT_TO_POINTER(id));
        if (!strcmp(css, "nav")) gtk_widget_set_halign(gtk_bin_get_child(GTK_BIN(item)), GTK_ALIGN_START);
    } else if (!strcmp(type, "input")) {
        item = gtk_entry_new();
        gtk_entry_set_placeholder_text(GTK_ENTRY(item), text);
        gtk_entry_set_max_length(GTK_ENTRY(item), 1024);
        g_signal_connect(item, "activate", G_CALLBACK(clicked), GINT_TO_POINTER(id));
    } else if (!strcmp(type, "screen")) {
        item = gtk_drawing_area_new();
        gtk_widget_set_size_request(item, 320, 180);
    } else if (!strcmp(type, "progress")) {
        item = gtk_progress_bar_new();
        gtk_widget_set_valign(item, GTK_ALIGN_CENTER);
    } else item = label(text, "");
    style(item, css);
    w[id] = item;
    pack(w[parent], item, expand);
    gtk_widget_show(item);
}

void vt_text(int id, const char *text) {
    if (GTK_IS_LABEL(w[id])) gtk_label_set_text(GTK_LABEL(w[id]), text);
    else if (GTK_IS_BUTTON(w[id])) gtk_button_set_label(GTK_BUTTON(w[id]), text);
    else if (GTK_IS_ENTRY(w[id])) gtk_entry_set_text(GTK_ENTRY(w[id]), text);
}

size_t vt_read(int id, char *out, size_t cap) {
    const char *text = gtk_entry_get_text(GTK_ENTRY(w[id]));
    size_t n = MIN(cap, strlen(text));
    memcpy(out, text, n);
    return n;
}

void vt_visible(int id, int show) { gtk_widget_set_visible(w[id], show); }
void vt_highlight(int id, int on) {
    GtkStyleContext *ctx = gtk_widget_get_style_context(w[id]);
    if (on) gtk_style_context_add_class(ctx, "active");
    else gtk_style_context_remove_class(ctx, "active");
}
void vt_progress(int id, uint64_t pos, uint64_t end) {
    gtk_progress_bar_set_fraction(GTK_PROGRESS_BAR(w[id]), end ? MIN(1.0, (double)pos/end) : 0);
}
void vt_full(int on) {
    if (on) gtk_window_fullscreen(GTK_WINDOW(w[0]));
    else gtk_window_unfullscreen(GTK_WINDOW(w[0]));
}
uint64_t vt_wid(int id) {
    gtk_widget_realize(w[id]);
    GdkWindow *window = gtk_widget_get_window(w[id]);
    return window && GDK_IS_X11_WINDOW(window) ? GDK_WINDOW_XID(window) : 0;
}
// The network worker may post a wakeup between the last channel read and
// entering GTK. Queue a real source so that this notification cannot be lost.
static gboolean reply_ready(gpointer data) {
    (void)data;
    return G_SOURCE_REMOVE;
}
void vt_wake(void) { g_idle_add(reply_ready, NULL); }

static gboolean playback_tick(gpointer data) {
    (void)data;
    return G_SOURCE_CONTINUE;
}
int vt_next(int wait_ms) {
    if (!closing && !action) {
        guint timer = wait_ms > 0 ? g_timeout_add(wait_ms, playback_tick, NULL) : 0;
        g_main_context_iteration(NULL, wait_ms != 0);
        if (timer) g_source_remove(timer);
    }
    int value = action;
    action = 0;
    return closing ? -1 : value;
}
void vt_quit(void) { gtk_widget_destroy(w[0]); }

void vt_clear(int id) {
    memset(covers, 0, sizeof covers);
    GList *children = gtk_container_get_children(GTK_CONTAINER(w[id]));
    for (GList *it = children; it; it = it->next) gtk_widget_destroy(it->data);
    g_list_free(children);
    GtkWidget *scroll = gtk_widget_get_ancestor(w[id], GTK_TYPE_SCROLLED_WINDOW);
    if (scroll) gtk_adjustment_set_value(gtk_scrolled_window_get_vadjustment(GTK_SCROLLED_WINDOW(scroll)), 0);
}

void vt_card(int parent, int index, const char *title, const char *subtitle,
             const char *duration, const char *detail, int video) {
    g_return_if_fail(index >= 0 && index < MAX_ROWS);
    GtkWidget *card = gtk_button_new();
    style(card, "card");
    GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 16);
    pack(card, row, 0);
    if (video) {
        GtkWidget *cover = gtk_image_new_from_icon_name("media-playback-start-symbolic", GTK_ICON_SIZE_DND);
        gtk_widget_set_size_request(cover, 144, 81);
        style(cover, "cover");
        pack(row, cover, 0);
        covers[index] = cover;
    }
    GtkWidget *col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 5);
    gtk_widget_set_valign(col, GTK_ALIGN_CENTER);
    pack(row, col, 1);
    pack(col, label(title, "title"), 0);
    if (*subtitle) {
        GtkWidget *sub = label(subtitle, "sub");
        if (!video) {
            gtk_label_set_ellipsize(GTK_LABEL(sub), PANGO_ELLIPSIZE_NONE);
            gtk_label_set_line_wrap(GTK_LABEL(sub), TRUE);
            gtk_label_set_line_wrap_mode(GTK_LABEL(sub), PANGO_WRAP_WORD_CHAR);
            gtk_label_set_max_width_chars(GTK_LABEL(sub), 54);
        }
        pack(col, sub, 0);
    }
    if (*detail) pack(col, label(detail, "detail"), 0);
    pack(row, label(duration, "time"), 0);
    g_signal_connect(card, "clicked", G_CALLBACK(clicked), GINT_TO_POINTER(100 + index));
    pack(w[parent], card, 0);
    gtk_widget_show_all(card);
}

static void scale_cover(GdkPixbufLoader *loader, int width, int height, gpointer data) {
    (void)data;
    gdk_pixbuf_loader_set_size(loader, 144, 81);
    if (width < 1 || height < 1 || width > 4096 || height > 4096)
        gdk_pixbuf_loader_set_size(loader, 1, 1);
}

void vt_cover(int index, const unsigned char *bytes, size_t n) {
    if (index < 0 || index >= MAX_ROWS || !covers[index] || n < 8 || n > 524288) return;
    const char *type = !memcmp(bytes, "\x89PNG\r\n\x1a\n", 8) ? "png" :
        bytes[0] == 0xff && bytes[1] == 0xd8 ? "jpeg" : NULL;
    if (!type) return;
    GdkPixbufLoader *loader = gdk_pixbuf_loader_new_with_type(type, NULL);
    if (!loader) return;
    g_signal_connect(loader, "size-prepared", G_CALLBACK(scale_cover), NULL);
    gboolean ok = gdk_pixbuf_loader_write(loader, bytes, n, NULL);
    if (gdk_pixbuf_loader_close(loader, NULL) && ok) {
        GdkPixbuf *pix = gdk_pixbuf_loader_get_pixbuf(loader);
        if (pix) gtk_image_set_from_pixbuf(GTK_IMAGE(covers[index]), pix);
    }
    g_object_unref(loader);
}

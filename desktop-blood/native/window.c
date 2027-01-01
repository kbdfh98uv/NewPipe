// SPDX-License-Identifier: GPL-3.0-or-later
// GTK owns widgets and signal lifetimes. Only numeric actions and copied
// strings cross the boundary; GTK never calls back into Blood.
#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <stdint.h>
#include <string.h>
#include "posters.h"

enum { MAX_WIDGETS = 256, MAX_ROWS = 60 };
static GtkWidget *w[MAX_WIDGETS], *covers[MAX_ROWS];
static int action;
static gboolean closing, dragging, updating;
static uint64_t seek_ms;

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
    else if (e->keyval == GDK_KEY_o) action = 94;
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
    else if (GTK_IS_FLOW_BOX(parent))
        gtk_flow_box_insert(GTK_FLOW_BOX(parent), item, -1);
    else gtk_container_add(GTK_CONTAINER(parent), item);
}

static GtkWidget *button(int id, const char *title) {
    GtkWidget *item = title ? gtk_button_new_with_label(title) : gtk_button_new();
    g_signal_connect(item, "clicked", G_CALLBACK(clicked), GINT_TO_POINTER(id));
    return item;
}

static GtkWidget *topic(int id, const char *title) {
    GtkWidget *item = button(id, NULL);
    GtkWidget *overlay = gtk_overlay_new();
    GtkWidget *area = gtk_drawing_area_new();
    gtk_widget_set_size_request(area, 202, 135);
    g_signal_connect(area, "draw", G_CALLBACK(draw_topic), GINT_TO_POINTER(id - 70));
    pack(overlay, area, 0);
    GtkWidget *caption = label(title, "topic-label");
    gtk_widget_set_valign(caption, GTK_ALIGN_CENTER);
    gtk_overlay_add_overlay(GTK_OVERLAY(overlay), caption);
    gtk_overlay_set_overlay_pass_through(GTK_OVERLAY(overlay), caption, TRUE);
    pack(item, overlay, 0);
    gtk_widget_show_all(item);
    return item;
}

static GtkWidget *flow(void) {
    GtkWidget *grid = gtk_flow_box_new();
    gtk_flow_box_set_selection_mode(GTK_FLOW_BOX(grid), GTK_SELECTION_NONE);
    gtk_flow_box_set_homogeneous(GTK_FLOW_BOX(grid), TRUE);
    gtk_flow_box_set_min_children_per_line(GTK_FLOW_BOX(grid), 1);
    gtk_flow_box_set_max_children_per_line(GTK_FLOW_BOX(grid), 3);
    gtk_flow_box_set_row_spacing(GTK_FLOW_BOX(grid), 12);
    gtk_flow_box_set_column_spacing(GTK_FLOW_BOX(grid), 14);
    return grid;
}

static gboolean slider_press(GtkWidget *item, GdkEventButton *event, gpointer data) {
    (void)item; (void)data;
    if (event->button == 1) dragging = TRUE;
    return FALSE;
}

static void seek_changed(GtkRange *range, gpointer data) {
    (void)data;
    if (!updating && !dragging) {
        seek_ms = (uint64_t)gtk_range_get_value(range);
        action = 84;
    }
}

static gboolean slider_release(GtkWidget *item, GdkEventButton *event, gpointer data) {
    if (event->button == 1 && dragging) {
        dragging = FALSE;
        seek_changed(GTK_RANGE(item), data);
    }
    return FALSE;
}

static GtkWidget *track_picker(int id, const char *description) {
    GtkWidget *item = gtk_combo_box_text_new();
    gtk_widget_set_tooltip_text(item, description);
    GList *cells = gtk_cell_layout_get_cells(GTK_CELL_LAYOUT(item));
    for (GList *it = cells; it; it = it->next)
        g_object_set(it->data, "ellipsize", PANGO_ELLIPSIZE_END, "width-chars", 10, NULL);
    g_list_free(cells);
    g_signal_connect(item, "changed", G_CALLBACK(clicked), GINT_TO_POINTER(id));
    return item;
}

void vt_choices_reset(int id) {
    g_signal_handlers_block_by_func(w[id], clicked, GINT_TO_POINTER(id));
    gtk_combo_box_text_remove_all(GTK_COMBO_BOX_TEXT(w[id]));
}

void vt_choice(int id, uint64_t value, const char *text) {
    char key[32];
    g_snprintf(key, sizeof key, "%" G_GUINT64_FORMAT, (guint64)value);
    gtk_combo_box_text_append(GTK_COMBO_BOX_TEXT(w[id]), key, text);
}

void vt_choices_done(int id, uint64_t value) {
    char key[32];
    g_snprintf(key, sizeof key, "%" G_GUINT64_FORMAT, (guint64)value);
    gtk_combo_box_set_active_id(GTK_COMBO_BOX(w[id]), key);
    g_signal_handlers_unblock_by_func(w[id], clicked, GINT_TO_POINTER(id));
}

uint64_t vt_selected(int id) {
    const char *key = gtk_combo_box_get_active_id(GTK_COMBO_BOX(w[id]));
    return key ? g_ascii_strtoull(key, NULL, 10) : 0;
}

void vt_add(int id, int parent, const char *type, const char *text, const char *css, int expand) {
    g_return_if_fail(id > 0 && id < MAX_WIDGETS && parent >= 0 && parent < MAX_WIDGETS);
    GtkWidget *item;
    if (!strcmp(type, "row")) item = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 8);
    else if (!strcmp(type, "col")) item = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    else if (!strcmp(type, "flow")) item = flow();
    else if (!strcmp(type, "choice")) item = track_picker(id, text);
    else if (!strcmp(type, "poster") && id >= 70 && id <= 78) item = topic(id, text);
    else if (!strcmp(type, "scroll")) {
        item = gtk_scrolled_window_new(NULL, NULL);
        gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(item), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    } else if (!strcmp(type, "button")) {
        item = button(id, text);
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
        item = gtk_scale_new_with_range(GTK_ORIENTATION_HORIZONTAL, 0, 1, 1);
        gtk_scale_set_draw_value(GTK_SCALE(item), FALSE);
        gtk_widget_set_tooltip_text(item, "Ir a otra posición del vídeo");
        g_signal_connect(item, "button-press-event", G_CALLBACK(slider_press), NULL);
        g_signal_connect(item, "button-release-event", G_CALLBACK(slider_release), NULL);
        g_signal_connect(item, "value-changed", G_CALLBACK(seek_changed), NULL);
    } else item = label(text, "");
    if (id == 37) gtk_entry_set_width_chars(GTK_ENTRY(item), 10);
    if (id == 69) gtk_widget_set_tooltip_text(item, "Mostrar u ocultar menú lateral");
    if (id == 94) gtk_widget_set_tooltip_text(item, "Calidad, audio y subtítulos");
    if (id == 88) gtk_widget_set_tooltip_text(item, "Silenciar o activar sonido (M)");
    if (id == 59) gtk_box_set_spacing(GTK_BOX(item), 5);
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
    if (end && dragging) return;
    if (!end) dragging = FALSE;
    updating = TRUE;
    gtk_widget_set_sensitive(w[id], end > 0);
    gtk_range_set_range(GTK_RANGE(w[id]), 0, end ? (double)end : 1);
    gtk_range_set_value(GTK_RANGE(w[id]), MIN(pos, end));
    updating = FALSE;
}
uint64_t vt_seek(void) { return seek_ms; }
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

static gboolean draw_cover(GtkWidget *area, cairo_t *cr, gpointer data) {
    (void)data;
    GdkPixbuf *pix = g_object_get_data(G_OBJECT(area), "thumbnail");
    double w = gtk_widget_get_allocated_width(area), h = gtk_widget_get_allocated_height(area);
    round_rect(cr, 0, 0, w, h, 11);
    cairo_clip(cr);
    if (pix) {
        double pw = gdk_pixbuf_get_width(pix), ph = gdk_pixbuf_get_height(pix);
        double scale = MAX(w / pw, h / ph);
        cairo_translate(cr, (w - scale*pw)/2, (h - scale*ph)/2);
        cairo_scale(cr, scale, scale);
        gdk_cairo_set_source_pixbuf(cr, pix, 0, 0);
        cairo_paint(cr);
    } else {
        color(cr, 0x232428, 1);
        cairo_paint(cr);
        cairo_translate(cr, w/2, h/2);
        triangle(cr, -7, -10, -7, 10, 10, 0, 0x87898e);
    }
    return FALSE;
}

// The main hit target plays immediately. Keep a separate keyboard-accessible
// action for the video details, queue, lists and channel subscriptions.
static void tile(int parent, int index, const char *title, const char *author,
                 const char *duration, const char *detail) {
    GtkWidget *col = gtk_box_new(GTK_ORIENTATION_VERTICAL, 3);
    GtkWidget *play = button(200 + index, NULL);
    style(play, "tile");
    GtkWidget *overlay = gtk_overlay_new();
    GtkWidget *cover = covers[index] = gtk_drawing_area_new();
    gtk_widget_set_size_request(cover, 210, 145);
    g_signal_connect(cover, "draw", G_CALLBACK(draw_cover), NULL);
    pack(overlay, cover, 0);
    if (*duration) {
        GtkWidget *badge = label(duration, "badge");
        gtk_widget_set_halign(badge, GTK_ALIGN_END);
        gtk_widget_set_valign(badge, GTK_ALIGN_END);
        gtk_overlay_add_overlay(GTK_OVERLAY(overlay), badge);
        gtk_overlay_set_overlay_pass_through(GTK_OVERLAY(overlay), badge, TRUE);
    }
    gtk_widget_set_tooltip_text(play, title);
    pack(play, overlay, 1);
    pack(col, play, 0);
    GtkWidget *row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 5);
    GtkWidget *text = gtk_box_new(GTK_ORIENTATION_VERTICAL, 3);
    GtkWidget *heading = label(title, "tile-title");
    gtk_label_set_max_width_chars(GTK_LABEL(heading), 18);
    pack(text, heading, 0);
    if (*author || *detail) {
        GtkWidget *sub = label(*author ? author : detail, "detail");
        gtk_label_set_max_width_chars(GTK_LABEL(sub), 18);
        pack(text, sub, 0);
    }
    pack(row, text, 1);
    GtkWidget *details = button(100 + index, "⋮");
    style(details, "more");
    gtk_widget_set_tooltip_text(details, "Abrir ficha, guardar o agregar a la cola");
    pack(row, details, 0);
    pack(col, row, 0);
    pack(w[parent], col, 0);
    gtk_widget_show_all(col);
}

void vt_card(int parent, int index, const char *title, const char *subtitle,
             const char *duration, const char *detail, int video) {
    g_return_if_fail(index >= 0 && index < MAX_ROWS);
    if (video == 2) {
        tile(parent, index, title, subtitle, duration, detail);
        return;
    }
    GtkWidget *card = button(100 + index, NULL);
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
    pack(w[parent], card, 0);
    gtk_widget_show_all(card);
}

static void scale_cover(GdkPixbufLoader *loader, int width, int height, gpointer data) {
    int wide = GTK_IS_DRAWING_AREA(data);
    gdk_pixbuf_loader_set_size(loader, wide ? 256 : 144, wide ? 144 : 81);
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
    g_signal_connect(loader, "size-prepared", G_CALLBACK(scale_cover), covers[index]);
    gboolean ok = gdk_pixbuf_loader_write(loader, bytes, n, NULL);
    if (gdk_pixbuf_loader_close(loader, NULL) && ok) {
        GdkPixbuf *pix = gdk_pixbuf_loader_get_pixbuf(loader);
        if (pix && GTK_IS_DRAWING_AREA(covers[index])) {
            g_object_set_data_full(G_OBJECT(covers[index]), "thumbnail", g_object_ref(pix), g_object_unref);
            gtk_widget_queue_draw(covers[index]);
        } else if (pix) gtk_image_set_from_pixbuf(GTK_IMAGE(covers[index]), pix);
    }
    g_object_unref(loader);
}

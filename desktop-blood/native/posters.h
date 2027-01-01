// SPDX-License-Identifier: GPL-3.0-or-later
// Small vector posters in the same order and palette as desktop-rs/browse.rs.
// Paint at the current GTK scale, without a pixbuf or a network request.
static void color(cairo_t *cr, unsigned rgb, double alpha) {
    cairo_set_source_rgba(cr, (rgb >> 16) / 255., (rgb >> 8 & 255) / 255.,
                          (rgb & 255) / 255., alpha);
}
static void disc(cairo_t *cr, double x, double y, double r, unsigned rgb) {
    cairo_arc(cr, x, y, r, 0, 2 * G_PI);
    color(cr, rgb, 1);
    cairo_fill(cr);
}
static void line(cairo_t *cr, double x, double y, double u, double v, int width, unsigned rgb) {
    cairo_move_to(cr, x, y);
    cairo_line_to(cr, u, v);
    cairo_set_line_width(cr, width);
    color(cr, rgb, 1);
    cairo_stroke(cr);
}
static void triangle(cairo_t *cr, int x, int y, int u, int v, int a, int b, unsigned rgb) {
    cairo_move_to(cr, x, y);
    cairo_line_to(cr, u, v);
    cairo_line_to(cr, a, b);
    cairo_close_path(cr);
    color(cr, rgb, 1);
    cairo_fill(cr);
}
static void round_rect(cairo_t *cr, double x, double y, double w, double h, double r) {
    cairo_new_sub_path(cr);
    cairo_arc(cr, x+w-r, y+r, r, -G_PI_2, 0);
    cairo_arc(cr, x+w-r, y+h-r, r, 0, G_PI_2);
    cairo_arc(cr, x+r, y+h-r, r, G_PI_2, G_PI);
    cairo_arc(cr, x+r, y+r, r, G_PI, 3*G_PI_2);
    cairo_close_path(cr);
}
static gboolean draw_topic(GtkWidget *area, cairo_t *cr, gpointer data) {
    static const unsigned palette[][3] = {
        {0x481839, 0xff708d, 0xffbc9f}, {0x282155, 0x9585ff, 0x7effed}, {0x0a4246, 0x49cba5, 0xffda88},
        {0x112e57, 0x448ff2, 0x93eaff}, {0x392353, 0xce88ff, 0xffc4ad}, {0x632422, 0xfd765d, 0xffdb9a},
        {0x153b29, 0x9bdc59, 0xf9ed99}, {0x582c13, 0xffa63a, 0xffe7bc}, {0x253461, 0x78a3ff, 0xff9baa}
    };
    int id = GPOINTER_TO_INT(data);
    unsigned bg = palette[id][0], a = palette[id][1], b = palette[id][2], ink = 0x151322;
    double w = gtk_widget_get_allocated_width(area), h = gtk_widget_get_allocated_height(area);
    double scale = MIN(h / 155., w / 350.);
    round_rect(cr, 0, 0, w, h, 13);
    cairo_clip(cr);
    color(cr, bg, 1);
    cairo_paint(cr);
    cairo_translate(cr, w - 80 * scale, h / 2);
    cairo_scale(cr, scale, scale);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    for (int r = 60; r <= 80; r += 9) {
        cairo_arc(cr, 0, 0, r, 0, 2*G_PI);
        cairo_set_line_width(cr, 1.5);
        color(cr, a, .25);
        cairo_stroke(cr);
    }
    switch (id) {
    case 0:
        disc(cr,0,0,54,a);
        for (int r=30; r<=50; r+=5) {
            cairo_arc(cr,0,0,r,0,2*G_PI);
            color(cr,b,.65);
            cairo_stroke(cr);
        }
        disc(cr,0,0,22,ink);
        disc(cr,0,0,6,b);
        line(cr,-59,28,-59,-18,6,b);
        line(cr,-59,-18,-36,-26,6,b);
        disc(cr,-67,29,10,b);
        break;
    case 1:
        line(cr,-28,-10,-39,17,35,a);
        line(cr,28,-10,39,17,35,a);
        line(cr,-31,-10,31,-10,44,a);
        line(cr,-36,-9,-15,-9,7,ink);
        line(cr,-26,-19,-26,1,7,ink);
        disc(cr,22,-5,6,b);
        disc(cr,35,-15,6,ink);
        break;
    case 2:
        disc(cr,16,-15,36,b);
        triangle(cr,-64,34,-20,-30,25,34,a);
        triangle(cr,-21,34,16,-15,58,34,0xf5fafb);
        triangle(cr,-64,34,-20,1,22,34,0x148b81);
        break;
    case 3:
        for (int i=-24; i<=24; i+=12) {
            line(cr,i,-51,i,51,4,b);
            line(cr,-51,i,51,i,4,b);
        }
        round_rect(cr,-37,-37,74,74,10);
        color(cr,a,1); cairo_fill(cr);
        round_rect(cr,-21,-21,42,42,5);
        color(cr,ink,1); cairo_fill(cr);
        disc(cr,-10,-10,4,b);
        break;
    case 4:
        for (int i=0;i<3;i++) {
            cairo_rotate(cr,G_PI/3);
            cairo_save(cr);
            cairo_scale(cr,1,.38);
            cairo_arc(cr,0,0,54,0,2*G_PI);
            cairo_restore(cr);
            color(cr,a,1); cairo_set_line_width(cr,4); cairo_stroke(cr);
        }
        disc(cr,0,0,11,b);
        break;
    case 5:
        round_rect(cr,-49,-34,98,73,8);
        color(cr,a,1); cairo_fill(cr);
        line(cr,-49,-19,49,-19,10,ink);
        for (int i=-41;i<37;i+=23) line(cr,i,-34,i+10,-24,8,b);
        triangle(cr,-9,-8,-9,27,20,10,ink);
        break;
    case 6:
        disc(cr,0,0,50,a);
        cairo_rotate(cr,-.4);
        line(cr,-47,0,47,0,5,ink);
        line(cr,0,-47,0,47,5,ink);
        for (int i=-1;i<=1;i+=2) {
            cairo_move_to(cr,34*i,-35);
            cairo_curve_to(cr,14*i,-15,14*i,15,34*i,35);
            cairo_stroke(cr);
        }
        break;
    case 7:
        line(cr,-44,-2,44,-2,10,b);
        triangle(cr,-44,0,44,0,0,48,a);
        disc(cr,0,12,29,a);
        line(cr,-26,40,26,40,7,b);
        for (int i=-20;i<=20;i+=20) line(cr,i,-23,i+7,-43,5,b);
        break;
    case 8:
        disc(cr,0,0,48,a);
        disc(cr,31,29,22,bg);
        disc(cr,-19,17,9,ink);
        disc(cr,-23,-12,9,b);
        disc(cr,0,-28,9,0xffec9e);
        disc(cr,22,-15,8,0x89ffda);
        break;
    }
    return FALSE;
}

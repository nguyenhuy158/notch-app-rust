use crate::{
    gtk::*,
    language,
    media::{self, player, Player},
    name, pack, ui,
};
use std::time::Instant;

pub(crate) const COVER: Int = 240;
const SPACE: UInt = 0x20;
const VIEW: &str = "lyrics-reader";
const GAP: Int = 32;
const BLUR_SIZE: Int = 8;
const BILINEAR: Int = 2;
const DRIFT_SECONDS: f64 = 180.;
const BACKDROP_ALPHA: f64 = 0.32;

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_container_set_border_width(w: Obj, width: UInt);
    fn gtk_window_fullscreen_on_monitor(window: Obj, screen: Obj, monitor: Int);
    fn gtk_widget_reparent(widget: Obj, parent: Obj);
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(overlay: Obj, widget: Obj);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_queue_draw(widget: Obj);
    fn gtk_image_get_pixbuf(widget: Obj) -> Obj;
    fn gtk_widget_set_halign(widget: Obj, align: Int);
    fn gtk_widget_set_hexpand(widget: Obj, expand: Int);
    fn gtk_button_clicked(widget: Obj);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_screen_get_monitor_at_point(screen: Obj, x: Int, y: Int) -> Int;
    fn gdk_screen_get_monitor_at_window(screen: Obj, window: Obj) -> Int;
    fn gdk_cairo_set_source_pixbuf(cr: Obj, image: Obj, x: f64, y: f64);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_translate(cr: Obj, x: f64, y: f64);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_rotate(cr: Obj, angle: f64);
    fn cairo_paint_with_alpha(cr: Obj, alpha: f64);
}
#[derive(Clone, Copy)]
pub(in crate::media) struct Reader {
    window: Obj,
    backdrop: Obj,
    pub(super) karaoke: Obj,
    start: Instant,
}
impl Reader {
    pub(in crate::media) unsafe fn redraw(self) {
        gtk_widget_queue_draw(self.backdrop);
    }
}
unsafe extern "C" fn draw(widget: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let Some(reader) = p.lyrics.reader.get() else {
        return FALSE;
    };
    let cover = gtk_image_get_pixbuf(p.cover);
    if cover.is_null() {
        return FALSE;
    }
    let image = media::gdk_pixbuf_scale_simple(cover, BLUR_SIZE, BLUR_SIZE, BILINEAR);
    if image.is_null() {
        return FALSE;
    }
    let w = f64::from(gtk_widget_get_allocated_width(widget));
    let h = f64::from(gtk_widget_get_allocated_height(widget));
    cairo_translate(cr, w / 2., h / 2.);
    if animations(widget) {
        cairo_rotate(
            cr,
            reader.start.elapsed().as_secs_f64() * std::f64::consts::TAU / DRIFT_SECONDS,
        );
    }
    let size = f64::from(BLUR_SIZE);
    let scale = w.hypot(h) / size;
    cairo_scale(cr, scale, scale);
    gdk_cairo_set_source_pixbuf(cr, image, -size / 2., -size / 2.);
    cairo_paint_with_alpha(cr, BACKDROP_ALPHA);
    g_object_unref(image);
    FALSE
}
unsafe fn animations(widget: Obj) -> bool {
    #[link(name = "gtk-3")]
    extern "C" {
        fn gtk_widget_get_settings(widget: Obj) -> Obj;
    }
    #[link(name = "gobject-2.0")]
    extern "C" {
        fn g_object_get(object: Obj, property: Str, ...);
    }
    let mut enabled: Int = FALSE;
    g_object_get(
        gtk_widget_get_settings(widget),
        cs("gtk-enable-animations").as_ptr(),
        &mut enabled,
        std::ptr::null::<i8>(),
    );
    enabled != FALSE
}
unsafe fn refresh_cover(p: &Player) {
    p.art.borrow_mut().take();
    if let Some(t) = p.state.borrow().as_ref() {
        media::art(p, &t.art);
    }
}
pub(super) unsafe extern "C" fn open(_: Obj, _: Obj) {
    let (Some(p), Some(u)) = (player(), ui()) else {
        return;
    };
    if let Some(reader) = p.lyrics.reader.get() {
        gtk_window_present(reader.window);
        return;
    }
    let window = gtk_application_window_new(u.app);
    gtk_window_set_title(window, cs(language::text("Full-screen lyrics")).as_ptr());
    gtk_window_set_decorated(window, FALSE);
    let overlay = gtk_overlay_new();
    name(overlay, VIEW);
    gtk_container_add(window, overlay);
    let backdrop = gtk_drawing_area_new();
    signal!(backdrop, "draw", draw);
    gtk_container_add(overlay, backdrop);
    let container = gtk_box_new(VERTICAL, 0);
    gtk_overlay_add_overlay(overlay, container);
    gtk_container_set_border_width(container, GAP as UInt);
    let close = media::button("window-close-symbolic", "Close (Esc)");
    const ALIGN_END: Int = 2;
    gtk_widget_set_halign(close, ALIGN_END);
    signal!(close, "clicked", clicked_close);
    let toolbar = gtk_box_new(HORIZONTAL, GAP);
    gtk_widget_set_halign(toolbar, ALIGN_END);
    let karaoke = super::karaoke::Karaoke::button();
    pack(toolbar, karaoke, false);
    pack(toolbar, close, false);
    pack(container, toolbar, false);
    let cols = gtk_box_new(HORIZONTAL, GAP);
    pack(container, cols, true);
    p.lyrics.reader.set(Some(Reader {
        window,
        backdrop,
        karaoke,
        start: Instant::now(),
    }));
    gtk_widget_reparent(p.standard, cols);
    gtk_orientable_set_orientation(p.standard, VERTICAL);
    gtk_widget_set_valign(p.standard, crate::ALIGN_CENTER);
    gtk_widget_reparent(p.lyrics.pane, cols);
    gtk_widget_set_hexpand(p.lyrics.pane, TRUE);
    signal!(window, "key-press-event", key);
    signal!(window, "delete-event", deleted);
    gtk_widget_show_all(window);
    gtk_widget_hide(p.lyrics.expand);
    gtk_widget_hide(p.lyrics.title);
    let rows = p.lyrics.rows.borrow();
    gtk_widget_set_visible(p.lyrics.scroll, (!rows.is_empty()) as Int);
    gtk_widget_set_visible(p.lyrics.status, rows.is_empty() as Int);
    drop(rows);
    p.lyrics.karaoke.sync(p);
    refresh_cover(p);
    let screen = gtk_widget_get_screen(u.window);
    let monitor = crate::x11_monitor(u.window)
        .and_then(|_| crate::pointer_monitor_center(u.window))
        .map(|(x, y)| gdk_screen_get_monitor_at_point(screen, x, y))
        .unwrap_or_else(|| {
            gdk_screen_get_monitor_at_window(screen, gtk_widget_get_window(u.window))
        });
    crate::set_open(u, false);
    gtk_widget_hide(u.window);
    gtk_window_fullscreen_on_monitor(window, screen, monitor);
    gtk_window_present(window);
    media::refresh(p);
}
pub(crate) unsafe fn close() -> bool {
    let Some(p) = player() else { return false };
    let Some(reader) = p.lyrics.reader.take() else {
        return false;
    };
    p.lyrics.karaoke.reset();
    gtk_widget_reparent(p.standard, p.root);
    gtk_widget_reparent(p.lyrics.pane, p.root);
    for widget in [p.standard, p.lyrics.pane] {
        gtk_box_set_child_packing(p.root, widget, TRUE, TRUE, 0, GTK_PACK_START);
    }
    gtk_orientable_set_orientation(p.standard, HORIZONTAL);
    const FILL: Int = 0;
    gtk_widget_set_valign(p.standard, FILL);
    gtk_widget_set_hexpand(p.lyrics.pane, FALSE);
    gtk_widget_show(p.lyrics.title);
    gtk_widget_show(p.lyrics.expand);
    gtk_widget_destroy(reader.window);
    refresh_cover(p);
    if let Some(u) = ui() {
        gtk_widget_show(u.window);
        crate::set_open(u, true);
        gtk_window_present(u.window);
    }
    p.lyrics.refresh(p);
    p.skin.display(p);
    true
}
unsafe extern "C" fn deleted(_: Obj, _: Obj, _: Obj) -> Int {
    close();
    TRUE
}
unsafe extern "C" fn clicked_close(_: Obj, _: Obj) {
    close();
}
unsafe extern "C" fn key(_: Obj, event: Obj, _: Obj) -> Int {
    let mut code = 0;
    if gdk_event_get_keyval(event, &mut code) == FALSE {
        return FALSE;
    }
    match code {
        crate::ESCAPE => {
            close();
        }
        super::karaoke::KEY => super::karaoke::toggle(),
        SPACE => {
            if let Some(p) = player() {
                if p.state.borrow().as_ref().is_some_and(|t| t.toggle) {
                    gtk_button_clicked(p.controls[1]);
                }
            }
        }
        _ => return FALSE,
    }
    TRUE
}

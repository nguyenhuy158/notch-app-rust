use super::*;
use std::ffi::CStr;
use std::time::Instant;

const TICK_MS: UInt = 30;
const EJECT_SECONDS: f64 = 0.7;
const CHEMICAL_DELAY: f64 = 0.5;
const DEVELOP_SECONDS: f64 = 2.;
const HOLD_SECONDS: f64 = 2.6;
const FADE_SECONDS: f64 = 0.35;
const PHOTO_W: i32 = 96;
const PHOTO_H: i32 = 72;
const PAPER_W: f64 = 108.;
const PAPER_H: f64 = 100.;
const PAPER_PAD: f64 = 6.;
const TRAVEL: f64 = 100.;
const TILT: f64 = 4.;
const AFTER: UInt = 1;
const BILINEAR: Int = 2;
const DATE_FORMAT: &str = "%-d/%-m/%y";
const BODY_BAND: f64 = 26.;
const INK: [f64; 3] = [0.12, 0.1, 0.14];
const PAPER: [f64; 3] = [0.98, 0.97, 0.93];

#[link(name = "cairo")]
extern "C" {
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(cr: Obj);
    fn cairo_arc(cr: Obj, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_rotate(cr: Obj, a: f64);
    fn cairo_translate(cr: Obj, x: f64, y: f64);
    fn cairo_paint_with_alpha(cr: Obj, a: f64);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_select_font_face(cr: Obj, f: Str, slant: Int, weight: Int);
    fn cairo_set_font_size(cr: Obj, size: f64);
    fn cairo_show_text(cr: Obj, s: Str);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_cairo_set_source_pixbuf(cr: Obj, image: Obj, x: f64, y: f64);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_get_width(image: Obj) -> Int;
    fn gdk_pixbuf_get_height(image: Obj) -> Int;
    fn gdk_pixbuf_new_subpixbuf(image: Obj, x: Int, y: Int, w: Int, h: Int) -> Obj;
    fn gdk_pixbuf_copy(image: Obj) -> Obj;
    fn gdk_pixbuf_saturate_and_pixelate(src: Obj, dst: Obj, saturation: f32, pixelate: Int);
    fn gdk_pixbuf_scale_simple(src: Obj, w: Int, h: Int, interpolation: Int) -> Obj;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_queue_draw(widget: Obj);
    fn gtk_widget_get_allocation(widget: Obj, r: *mut Rectangle);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_date_time_new_now_local() -> Obj;
    fn g_date_time_format(t: Obj, format: Str) -> *mut std::ffi::c_char;
    fn g_date_time_unref(t: Obj);
}

struct Print {
    image: Obj,
    faded: Obj,
    started: Instant,
    date: String,
}
impl Drop for Print {
    fn drop(&mut self) {
        unsafe {
            g_object_unref(self.image);
            g_object_unref(self.faded);
        }
    }
}
thread_local! {
    static PRINT:std::cell::RefCell<Option<Print>>=const{std::cell::RefCell::new(None)};
    static TIMER:Cell<UInt>=const{Cell::new(0)};
}
pub(super) fn busy() -> bool {
    PRINT.with(|p| p.borrow().is_some())
}
pub(super) unsafe fn connect(root: Obj) {
    g_signal_connect_data(
        root,
        cs("draw").as_ptr(),
        Some(std::mem::transmute::<*const (), Callback>(
            draw as *const (),
        )),
        null_mut(),
        None,
        AFTER,
    );
}
pub(super) unsafe fn clear() {
    let timer = TIMER.replace(0);
    if timer != 0 {
        g_source_remove(timer);
    }
    PRINT.with(|p| p.borrow_mut().take());
}
pub(super) unsafe fn eject(source: Obj) {
    if source.is_null() {
        return;
    }
    let (sw, sh) = (gdk_pixbuf_get_width(source), gdk_pixbuf_get_height(source));
    let cropped_w = sw.min(sh * PHOTO_W / PHOTO_H);
    let cropped_h = sh.min(sw * PHOTO_H / PHOTO_W);
    let crop = gdk_pixbuf_new_subpixbuf(
        source,
        (sw - cropped_w) / 2,
        (sh - cropped_h) / 2,
        cropped_w,
        cropped_h,
    );
    if crop.is_null() {
        return;
    }
    let image = gdk_pixbuf_scale_simple(crop, PHOTO_W, PHOTO_H, BILINEAR);
    g_object_unref(crop);
    if image.is_null() {
        return;
    }
    let faded = gdk_pixbuf_copy(image);
    if faded.is_null() {
        g_object_unref(image);
        return;
    }
    const INITIAL_SATURATION: f32 = 0.2;
    gdk_pixbuf_saturate_and_pixelate(image, faded, INITIAL_SATURATION, FALSE);
    let date = g_date_time_new_now_local();
    let stamp = g_date_time_format(date, cs(DATE_FORMAT).as_ptr());
    let caption = if stamp.is_null() {
        String::new()
    } else {
        let s = CStr::from_ptr(stamp).to_string_lossy().into_owned();
        g_free(stamp.cast());
        s
    };
    g_date_time_unref(date);
    PRINT.with(|p| {
        p.replace(Some(Print {
            image,
            faded,
            started: Instant::now(),
            date: caption,
        }))
    });
    TIMER.set(g_timeout_add(TICK_MS, tick, null_mut()));
    if let Some(p) = panel() {
        p.selfie.show_controls();
    }
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let expired = PRINT.with(|s| {
        s.borrow().as_ref().map_or(true, |p| {
            p.started.elapsed().as_secs_f64() >= HOLD_SECONDS + FADE_SECONDS
        })
    });
    if expired {
        TIMER.set(0);
        PRINT.with(|p| p.borrow_mut().take());
    }
    if let Some(p) = panel() {
        gtk_widget_queue_draw(p.root);
        if expired {
            p.selfie.show_controls();
        }
    }
    (!expired) as Int
}
unsafe fn color(cr: Obj, rgb: [f64; 3], a: f64) {
    cairo_set_source_rgba(cr, rgb[0], rgb[1], rgb[2], a);
}
unsafe fn rect(cr: Obj, x: f64, y: f64, w: f64, h: f64, rgb: [f64; 3], a: f64) {
    color(cr, rgb, a);
    cairo_rectangle(cr, x, y, w, h);
    cairo_fill(cr);
}
unsafe fn disc(cr: Obj, x: f64, y: f64, r: f64, rgb: [f64; 3]) {
    color(cr, rgb, 1.);
    cairo_arc(cr, x, y, r, 0., std::f64::consts::TAU);
    cairo_fill(cr);
}
unsafe fn label(cr: Obj, x: f64, y: f64, s: &str, rgb: [f64; 3], size: f64, a: f64) {
    color(cr, rgb, a);
    cairo_select_font_face(cr, cs("monospace").as_ptr(), 0, 0);
    cairo_set_font_size(cr, size);
    cairo_move_to(cr, x, y);
    cairo_show_text(cr, cs(s).as_ptr());
}
unsafe extern "C" fn draw(root: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = panel().filter(|p| p.selfie.skin.get() == Skin::Cassette && p.open.get()) else {
        return FALSE;
    };
    let mut frame = Rectangle::default();
    let mut base = Rectangle::default();
    gtk_widget_get_allocation(p.frame, &mut frame);
    gtk_widget_get_allocation(root, &mut base);
    let x = f64::from(frame.x - base.x);
    let y = f64::from(frame.y - base.y);
    let w = f64::from(frame.width);
    let h = f64::from(frame.height);
    let bottom = y + h - BODY_BAND;
    cairo_save(cr);
    rect(
        cr,
        x + w * 0.32,
        bottom - 4.,
        60.,
        4.,
        [0.89, 0.43, 0.16],
        1.,
    );
    rect(
        cr,
        x + w * 0.32 + 60.,
        bottom - 4.,
        60.,
        4.,
        [1., 0.78, 0.3],
        1.,
    );
    disc(cr, x + 22., bottom + 13., 9., [0.6, 0.6, 0.6]);
    disc(cr, x + 22., bottom + 13., 7., [0.12, 0.12, 0.12]);
    disc(cr, x + 20., bottom + 11., 3., [0.3, 0.4, 0.6]);
    label(
        cr,
        x + w / 2. - 20.,
        bottom + 17.,
        "INSTANT",
        PAPER,
        9.,
        0.85,
    );
    rect(cr, x + w - 36., bottom + 8., 22., 10., PAPER, 0.86);
    PRINT.with(|slot| {
        let guard = slot.borrow();
        let Some(print) = guard.as_ref() else {
            return;
        };
        let t = print.started.elapsed().as_secs_f64();
        let out = 1. - (1. - (t / EJECT_SECONDS).clamp(0., 1.)).powi(3);
        let develop = ((t - CHEMICAL_DELAY) / DEVELOP_SECONDS).clamp(0., 1.);
        let alpha = (4. * out).min(1.) * (1. - ((t - HOLD_SECONDS) / FADE_SECONDS).clamp(0., 1.));
        cairo_translate(cr, x + w - PAPER_W + TRAVEL * out, y + (h - PAPER_H) / 2.);
        cairo_rotate(cr, (TILT * out).to_radians());
        rect(cr, 2., 3., PAPER_W, PAPER_H, INK, 0.45 * alpha);
        rect(cr, 0., 0., PAPER_W, PAPER_H, PAPER, alpha);
        rect(
            cr,
            PAPER_PAD,
            PAPER_PAD,
            f64::from(PHOTO_W),
            f64::from(PHOTO_H),
            INK,
            alpha,
        );
        gdk_cairo_set_source_pixbuf(cr, print.faded, PAPER_PAD, PAPER_PAD);
        cairo_paint_with_alpha(cr, alpha * develop);
        gdk_cairo_set_source_pixbuf(cr, print.image, PAPER_PAD, PAPER_PAD);
        cairo_paint_with_alpha(cr, alpha * develop * develop);
        label(cr, 20., PAPER_H - PAPER_PAD, &print.date, INK, 11., alpha);
    });
    cairo_restore(cr);
    FALSE
}

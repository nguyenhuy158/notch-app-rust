use crate::{gtk::*, CLOSED, OPEN};

const CLOSED_RADII: (f64, f64) = (6., 10.);
const OPEN_RADII: (f64, f64) = (14., 24.);
const CUBIC_CONTROL: f64 = 2. / 3.;
const CAIRO_FORMAT_A8: Int = 2;

#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgb(cr: Obj, r: f64, g: f64, b: f64);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_rel_curve_to(cr: Obj, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64);
    fn cairo_close_path(cr: Obj);
    fn cairo_fill(cr: Obj);
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_clip(cr: Obj);
    fn cairo_image_surface_create(format: Int, width: Int, height: Int) -> Obj;
    fn cairo_create(surface: Obj) -> Obj;
    fn cairo_destroy(cr: Obj);
    fn cairo_surface_destroy(surface: Obj);
    fn cairo_region_create() -> Obj;
    fn cairo_region_destroy(region: Obj);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_cairo_region_create_from_surface(surface: Obj) -> Obj;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_is_composited(widget: Obj) -> Int;
    fn gtk_widget_shape_combine_region(widget: Obj, region: Obj);
    fn gtk_widget_input_shape_combine_region(widget: Obj, region: Obj);
}

pub(crate) unsafe fn outline(cr: Obj, width: Int, height: Int) {
    let progress = (f64::from(height - CLOSED.1) / f64::from(OPEN.1 - CLOSED.1)).clamp(0., 1.);
    let t = CLOSED_RADII.0 + progress * (OPEN_RADII.0 - CLOSED_RADII.0);
    let b = CLOSED_RADII.1 + progress * (OPEN_RADII.1 - CLOSED_RADII.1);
    let (w, h) = (f64::from(width), f64::from(height));
    let k = CUBIC_CONTROL;
    cairo_move_to(cr, 0., 0.);
    cairo_rel_curve_to(cr, k * t, 0., t, (1. - k) * t, t, t);
    cairo_line_to(cr, t, h - b);
    cairo_rel_curve_to(cr, 0., k * b, (1. - k) * b, b, b, b);
    cairo_line_to(cr, w - t - b, h);
    cairo_rel_curve_to(cr, k * b, 0., b, -(1. - k) * b, b, -b);
    cairo_line_to(cr, w - t, t);
    cairo_rel_curve_to(cr, 0., -k * t, (1. - k) * t, -t, t, -t);
    cairo_close_path(cr);
}

pub(super) unsafe extern "C" fn draw(root: Obj, cr: Obj, _: Obj) -> Int {
    cairo_set_source_rgb(cr, 0., 0., 0.);
    outline(
        cr,
        gtk_widget_get_allocated_width(root),
        gtk_widget_get_allocated_height(root),
    );
    if crate::media::vangogh::active() || crate::mirror::painted_visible() {
        cairo_save(cr);
        cairo_clip(cr);
        crate::media::vangogh::background(cr, root);
        cairo_restore(cr);
    } else {
        cairo_fill(cr);
    }
    crate::media::wings::glow::fallback(cr);
    FALSE
}

pub(super) unsafe extern "C" fn allocate(window: Obj, rect: *const Rectangle, _: Obj) {
    apply(window, *rect, crate::fullscreen::hidden());
}

pub(super) unsafe fn apply(window: Obj, rect: Rectangle, hidden: bool) {
    let Rectangle { width, height, .. } = rect;
    const KEY: &[u8] = b"notch-shape-dimensions\0";
    type Dimensions = (Int, Int, bool);
    unsafe extern "C" fn drop_dimensions(pointer: Obj) {
        drop(Box::from_raw(pointer.cast::<Dimensions>()));
    }
    let key = KEY.as_ptr().cast();
    let previous = g_object_get_data(window, key).cast::<Dimensions>();
    let size = (width, height, hidden);
    if previous.is_null() {
        g_object_set_data_full(
            window,
            key,
            Box::into_raw(Box::new(size)).cast(),
            Some(drop_dimensions),
        );
    } else if *previous == size {
        return;
    } else {
        *previous = size;
    }
    if hidden {
        let empty = cairo_region_create();
        gtk_widget_input_shape_combine_region(window, empty);
        if gtk_widget_is_composited(window) == FALSE {
            gtk_widget_shape_combine_region(window, empty);
        }
        cairo_region_destroy(empty);
        return;
    }
    let surface = cairo_image_surface_create(CAIRO_FORMAT_A8, width, height);
    let cr = cairo_create(surface);
    outline(cr, width, height);
    cairo_fill(cr);
    let region = gdk_cairo_region_create_from_surface(surface);
    gtk_widget_input_shape_combine_region(window, region);
    if gtk_widget_is_composited(window) == FALSE {
        gtk_widget_shape_combine_region(window, region);
    }
    cairo_region_destroy(region);
    cairo_destroy(cr);
    cairo_surface_destroy(surface);
}

use super::*;
use std::{
    cell::OnceCell,
    f64::consts::{FRAC_PI_2, TAU},
};

const PANEL: &[u8] = include_bytes!("../../../../Resources/VanGogh/vangogh-panel.jpg");
const PAINTER: &[u8] = include_bytes!("../../../../Resources/VanGogh/vangogh-painter.png");
const RIDER_HEIGHT: Int = 23;
const RIDER_WIDTH: Int = 15;
const RAIL_HEIGHT: f64 = 7.;
const COVER_RADIUS: f64 = 10.;
const FILTER_RADIUS: usize = 4;
const RGB: usize = 3;
const INK: u32 = 0x0b1433;
const NAVY: u32 = 0x0e1a48;
const CREAM: u32 = 0xf7e7b0;
const YELLOW: u32 = 0xf2c14e;
const INACTIVE: [u32; 3] = [0x0f1945, 0x192961, 0x0a1233];
const ACTIVE: [u32; 4] = [YELLOW, 0xf7d96b, 0xd99a2b, 0xffefb3];
const STROKE_W: Int = 720;
const STROKE_H: Int = 30;
const DAUBS: usize = 520;
const CAIRO_FORMAT_ARGB32: Int = 0;
const CAIRO_LINE_CAP_ROUND: Int = 1;
const PANEL_DECODE_WIDTH: Int = 960;

#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_clip(cr: Obj);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_translate(cr: Obj, x: f64, y: f64);
    fn cairo_paint(cr: Obj);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(cr: Obj);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_stroke(cr: Obj);
    fn cairo_set_line_width(cr: Obj, x: f64);
    fn cairo_set_line_cap(cr: Obj, cap: Int);
    fn cairo_arc(cr: Obj, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_close_path(cr: Obj);
    fn cairo_image_surface_create(format: Int, w: Int, h: Int) -> Obj;
    fn cairo_create(surface: Obj) -> Obj;
    fn cairo_destroy(cr: Obj);
    fn cairo_set_source_surface(cr: Obj, surface: Obj, x: f64, y: f64);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_cairo_set_source_pixbuf(cr: Obj, image: Obj, x: f64, y: f64);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_new_from_stream_at_scale(
        stream: Obj,
        w: Int,
        h: Int,
        preserve: Int,
        cancel: Obj,
        error: *mut Obj,
    ) -> Obj;
    fn gdk_pixbuf_get_n_channels(image: Obj) -> Int;
    fn gdk_pixbuf_get_rowstride(image: Obj) -> Int;
    fn gdk_pixbuf_get_pixels(image: Obj) -> *mut u8;
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_memory_input_stream_new_from_data(
        data: *const u8,
        length: isize,
        destroy: Option<unsafe extern "C" fn(Obj)>,
    ) -> Obj;
}
struct Brushes {
    track: Obj,
    paint: Obj,
    painter: Obj,
}
thread_local! {
    static LANDSCAPE: OnceCell<Obj> = const { OnceCell::new() };
    static BRUSHES: OnceCell<Brushes> = const { OnceCell::new() };
    static OIL: Cell<Obj> = const { Cell::new(null_mut()) };
}
pub(crate) unsafe fn decode(bytes: &'static [u8], w: Int, h: Int) -> Obj {
    let stream = g_memory_input_stream_new_from_data(bytes.as_ptr(), bytes.len() as isize, None);
    let pix = gdk_pixbuf_new_from_stream_at_scale(stream, w, h, TRUE, null_mut(), null_mut());
    g_object_unref(stream);
    pix
}
unsafe fn color(cr: Obj, c: u32, a: f64) {
    let channel = |shift: u32| f64::from((c >> shift) & 255) / 255.;
    cairo_set_source_rgba(cr, channel(16), channel(8), channel(0), a);
}
pub(crate) unsafe fn background(cr: Obj, widget: Obj) {
    let image = LANDSCAPE.with(|c| *c.get_or_init(|| decode(PANEL, PANEL_DECODE_WIDTH, -1)));
    if image.is_null() {
        color(cr, NAVY, 1.);
        cairo_paint(cr);
        return;
    }
    let (w, h) = (
        f64::from(gtk_widget_get_allocated_width(widget)),
        f64::from(gtk_widget_get_allocated_height(widget)),
    );
    let (iw, ih) = (
        f64::from(gdk_pixbuf_get_width(image)),
        f64::from(gdk_pixbuf_get_height(image)),
    );
    let factor = (w / iw).max(h / ih);
    cairo_save(cr);
    cairo_translate(cr, (w - iw * factor) / 2., (h - ih * factor) / 2.);
    cairo_scale(cr, factor, factor);
    gdk_cairo_set_source_pixbuf(cr, image, 0., 0.);
    cairo_paint(cr);
    cairo_restore(cr);
}
struct Seed(u64);
impl Seed {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % 1_000_000) as f64 / 1_000_000.
    }
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + self.next() * (b - a)
    }
}
unsafe fn stroke(seed: u64, colors: &[u32]) -> Obj {
    let (w, h) = (f64::from(STROKE_W), f64::from(STROKE_H));
    let surface = cairo_image_surface_create(CAIRO_FORMAT_ARGB32, STROKE_W, STROKE_H);
    let cr = cairo_create(surface);
    let mut r = Seed(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1);
    cairo_set_line_cap(cr, CAIRO_LINE_CAP_ROUND);
    for _ in 0..DAUBS {
        let x = r.range(4., w - 4.);
        let half = h / 2. * (0.45 + x.min(w - x) / 40. * 0.55).min(1.);
        let y = h / 2. + r.range(-half + 4., half - 4.);
        color(cr, colors[(r.next() * colors.len() as f64) as usize], 0.92);
        cairo_set_line_width(cr, r.range(5., 9.));
        cairo_move_to(cr, x, y);
        cairo_line_to(cr, x + r.range(14., 34.), y + r.range(-2., 2.));
        cairo_stroke(cr);
    }
    cairo_destroy(cr);
    surface
}
unsafe fn rail(cr: Obj, surface: Obj, w: f64, y: f64, ratio: f64) {
    cairo_save(cr);
    cairo_rectangle(cr, 0., y, w * ratio, RAIL_HEIGHT);
    cairo_clip(cr);
    cairo_translate(cr, 0., y);
    cairo_scale(
        cr,
        w / f64::from(STROKE_W),
        RAIL_HEIGHT / f64::from(STROKE_H),
    );
    cairo_set_source_surface(cr, surface, 0., 0.);
    cairo_paint(cr);
    cairo_restore(cr);
}
pub(super) unsafe extern "C" fn brush(w: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return TRUE };
    let state = p.state.borrow();
    let Some(t) = state.as_ref().filter(|t| t.length > 0) else {
        return TRUE;
    };
    let ratio = if p.dragging.get() {
        gtk_range_get_value(w) * MICRO / t.length as f64
    } else {
        estimated(p, t) as f64 / t.length as f64
    };
    let ratio = ratio.clamp(0., 1.);
    let width = f64::from(gtk_widget_get_allocated_width(w)).max(1.);
    let height = f64::from(gtk_widget_get_allocated_height(w));
    BRUSHES.with(|c| {
        let b = c.get_or_init(|| Brushes {
            track: stroke(7, &INACTIVE),
            paint: stroke(11, &ACTIVE),
            painter: decode(PAINTER, RIDER_WIDTH, RIDER_HEIGHT),
        });
        rail(cr, b.track, width, height - RAIL_HEIGHT, 1.);
        rail(cr, b.paint, width, height - RAIL_HEIGHT, ratio);
        if !b.painter.is_null() {
            let half = f64::from(gdk_pixbuf_get_width(b.painter)) / 2.;
            let bob = if t.playing {
                f64::from((p.vangogh.frame.get() / 2) % 2)
            } else {
                0.
            };
            let left = (ratio * width - half).clamp(0., (width - 2. * half).max(0.));
            gdk_cairo_set_source_pixbuf(
                cr,
                b.painter,
                left,
                height - RAIL_HEIGHT - f64::from(gdk_pixbuf_get_height(b.painter)) + 2. - bob,
            );
            cairo_paint(cr);
        }
    });
    TRUE
}
pub(super) unsafe extern "C" fn equalizer(w: Obj, cr: Obj, _: Obj) -> Int {
    let frame = player().map_or(0, |p| p.vangogh.frame.get());
    let h = f64::from(gtk_widget_get_allocated_height(w));
    color(cr, YELLOW, 1.);
    for i in 0..4u32 {
        let height = 4. + f64::from((frame.wrapping_mul(i + 1).wrapping_add(i * 3)) % 9);
        cairo_rectangle(cr, f64::from(i * 4), h - height, 2.5, height);
    }
    cairo_fill(cr);
    TRUE
}
unsafe fn rounded(cr: Obj, x: f64, y: f64, side: f64, r: f64) {
    let end = side - r;
    cairo_arc(cr, x + end, y + r, r, -FRAC_PI_2, 0.);
    cairo_arc(cr, x + end, y + end, r, 0., FRAC_PI_2);
    cairo_arc(cr, x + r, y + end, r, FRAC_PI_2, 2. * FRAC_PI_2);
    cairo_arc(cr, x + r, y + r, r, 2. * FRAC_PI_2, 3. * FRAC_PI_2);
    cairo_close_path(cr);
}
pub(super) unsafe extern "C" fn cover(_: Obj, cr: Obj, _: Obj) -> Int {
    let image = OIL.with(Cell::get);
    let side = f64::from(COVER_SIZE);
    rounded(cr, 0., 0., side, COVER_RADIUS);
    color(cr, INK, 1.);
    cairo_fill(cr);
    const BORDER: f64 = 3.;
    cairo_save(cr);
    rounded(
        cr,
        BORDER,
        BORDER,
        side - 2. * BORDER,
        COVER_RADIUS - BORDER,
    );
    cairo_clip(cr);
    if image.is_null() {
        color(cr, NAVY, 1.);
        cairo_paint(cr);
        color(cr, CREAM, 0.7);
        cairo_arc(cr, side * 0.46, side * 0.57, 6., 0., TAU);
        cairo_fill(cr);
        cairo_set_line_width(cr, 3.);
        cairo_move_to(cr, side * 0.51, side * 0.56);
        cairo_line_to(cr, side * 0.51, side * 0.37);
        cairo_line_to(cr, side * 0.60, side * 0.40);
        cairo_stroke(cr);
    } else {
        gdk_cairo_set_source_pixbuf(cr, image, 0., 0.);
        cairo_paint(cr);
    }
    cairo_restore(cr);
    TRUE
}
pub(crate) fn kuwahara(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    stride: usize,
    channels: usize,
) {
    let dim = width + 1;
    let mut sums = vec![[0u64; RGB * 2]; dim * (height + 1)];
    for y in 0..height {
        let mut line = [0; RGB * 2];
        for x in 0..width {
            for c in 0..RGB {
                let v = u64::from(pixels[y * stride + x * channels + c]);
                line[c] += v;
                line[c + RGB] += v * v;
            }
            for (i, s) in line.iter().enumerate() {
                sums[(y + 1) * dim + x + 1][i] = sums[y * dim + x + 1][i] + s;
            }
        }
    }
    for y in 0..height {
        for x in 0..width {
            let mut best = f64::INFINITY;
            let mut mean = [0.; RGB];
            for (lo, hi) in [
                (y.saturating_sub(FILTER_RADIUS), y + 1),
                (y, (y + FILTER_RADIUS + 1).min(height)),
            ] {
                for (left, right) in [
                    (x.saturating_sub(FILTER_RADIUS), x + 1),
                    (x, (x + FILTER_RADIUS + 1).min(width)),
                ] {
                    let n = ((hi - lo) * (right - left)) as f64;
                    let avg = |i| {
                        let total: u64 = sums[hi * dim + right][i] + sums[lo * dim + left][i]
                            - sums[hi * dim + left][i]
                            - sums[lo * dim + right][i];
                        total as f64 / n
                    };
                    let m: [f64; RGB] = std::array::from_fn(avg);
                    let variance: f64 = m
                        .iter()
                        .enumerate()
                        .map(|(c, v)| avg(c + RGB) - v * v)
                        .sum();
                    if variance < best {
                        best = variance;
                        mean = m;
                    }
                }
            }
            let luma = mean[0] * 0.2126 + mean[1] * 0.7152 + mean[2] * 0.0722;
            let texture = (x as f64 * 0.25 + (y as f64 * 0.19).sin() + y as f64 * 0.79).sin() * 2.;
            for (c, v) in mean.iter().enumerate() {
                let oil =
                    ((luma + (v - luma) * 1.35 - 127.5) * 1.08 + 127.5 + texture).clamp(0., 255.);
                pixels[y * stride + x * channels + c] = oil.round() as u8;
            }
        }
    }
}
pub(super) unsafe fn oil(input: Obj) {
    let image = if input.is_null() {
        null_mut()
    } else {
        gdk_pixbuf_scale_simple(input, COVER_SIZE, COVER_SIZE, 2)
    };
    if !image.is_null() {
        let side = COVER_SIZE as usize;
        let stride = gdk_pixbuf_get_rowstride(image) as usize;
        let channels = gdk_pixbuf_get_n_channels(image) as usize;
        let pixels = std::slice::from_raw_parts_mut(
            gdk_pixbuf_get_pixels(image),
            stride * (side - 1) + side * channels,
        );
        kuwahara(pixels, side, side, stride, channels);
    }
    let old = OIL.with(|c| c.replace(image));
    if !old.is_null() {
        g_object_unref(old)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rectangular_frames_preserve_padding_and_alpha() {
        let (width, height, channels, stride) = (9, 5, 4, 40);
        let mut frame = vec![77; stride * height];
        kuwahara(&mut frame, width, height, stride, channels);
        for row in frame.chunks_exact(stride) {
            assert!(row[width * channels..].iter().all(|v| *v == 77));
            assert!(row[..width * channels]
                .chunks_exact(channels)
                .all(|p| p[3] == 77));
        }
    }
    #[test]
    fn oil_filter_preserves_an_edge_and_alpha() {
        let size = 12;
        let mut original = vec![255; size * size * 4];
        for y in 0..size {
            for x in 0..size / 2 {
                original[(y * size + x) * 4..(y * size + x) * 4 + 3].fill(0);
            }
        }
        let mut out = original;
        kuwahara(&mut out, size, size, size * 4, 4);
        for y in 0..size {
            assert!(out[(y * size + 5) * 4] < 5);
            assert!(out[(y * size + 6) * 4] > 250);
        }
        assert!(out.chunks_exact(4).all(|p| p[3] == 255));
    }
}

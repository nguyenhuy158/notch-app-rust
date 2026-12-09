use super::*;
use crate::media::skin::Skin;
#[path = "../../../shared/welcome.rs"]
mod handwriting;
use handwriting::{CURVES, SOURCE_SIZE};
const SAMPLES: usize = 24;
const START: (f64, f64) = (6., 70.);
const LINE_WIDTH: f64 = 5.2;
const ROUND: Int = 1;
type Color = (f64, f64, f64);
const STANDARD: [Color; 3] = [(0.35, 0.66, 1.), (0.65, 0.49, 1.), (1., 0.48, 0.71)];
const PIXEL: [Color; 3] = [(0.2, 0.78, 0.5), (0.62, 0.94, 0.5), (0.94, 1., 0.75)];
const CASSETTE: [Color; 3] = [(0.81, 0.56, 0.27), (0.97, 0.83, 0.62), (0.99, 0.9, 0.77)];
const PAINT: [Color; 3] = [(0.37, 0.57, 0.75), (0.98, 0.79, 0.29), (0.99, 0.96, 0.75)];
extern "C" {
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_set_line_width(cr: Obj, w: f64);
    fn cairo_stroke(cr: Obj);
    fn cairo_set_line_cap(cr: Obj, n: Int);
    fn cairo_set_line_join(cr: Obj, n: Int);
    fn cairo_pattern_create_linear(x: f64, y: f64, x2: f64, y2: f64) -> Obj;
    fn cairo_pattern_add_color_stop_rgb(p: Obj, o: f64, r: f64, g: f64, b: f64);
    fn cairo_set_source(cr: Obj, p: Obj);
    fn cairo_pattern_destroy(p: Obj);
}
pub(super) unsafe extern "C" fn draw(_: Obj, cr: Obj, _: Obj) -> Int {
    let Some(start) = ui().and_then(|u| u.welcome.began.get()) else {
        return FALSE;
    };
    let progress = (start.elapsed().as_millis() as f64 / PEN_MS as f64).min(1.);
    let count = (progress * (CURVES.len() * SAMPLES) as f64) as usize;
    let scale = (ART_SIZE.0 as f64 / SOURCE_SIZE.0).min(ART_SIZE.1 as f64 / SOURCE_SIZE.1);
    cairo_scale(cr, scale, scale);
    let colors = match media::current_skin() {
        Skin::Pixel => PIXEL,
        Skin::Cassette => CASSETTE,
        Skin::VanGogh => PAINT,
        _ => STANDARD,
    };
    let gradient = cairo_pattern_create_linear(0., 0., SOURCE_SIZE.0, 0.);
    for (index, (r, g, b)) in colors.into_iter().enumerate() {
        cairo_pattern_add_color_stop_rgb(
            gradient,
            index as f64 / (colors.len() - 1) as f64,
            r,
            g,
            b,
        );
    }
    cairo_set_source(cr, gradient);
    cairo_pattern_destroy(gradient);
    cairo_set_line_width(cr, LINE_WIDTH);
    cairo_set_line_cap(cr, ROUND);
    cairo_set_line_join(cr, ROUND);
    cairo_move_to(cr, START.0, START.1);
    let (mut x, mut y) = START;
    for (index, [ax, ay, bx, by, cx, cy]) in CURVES.into_iter().enumerate() {
        let available = count.saturating_sub(index * SAMPLES).min(SAMPLES);
        if available == 0 {
            break;
        }
        for sample in 1..=available {
            let t = sample as f64 / SAMPLES as f64;
            let u = 1. - t;
            let axis = |p: f64, a: f64, b: f64, c: f64| {
                u * u * u * p + 3. * u * u * t * a + 3. * u * t * t * b + t * t * t * c
            };
            cairo_line_to(cr, axis(x, ax, bx, cx), axis(y, ay, by, cy));
        }
        (x, y) = (cx, cy);
    }
    cairo_stroke(cr);
    FALSE
}

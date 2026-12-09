use super::*;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const SHELL: u32 = 0x2b2621;
const EDGE: u32 = 0x4a4038;
const LABEL: u32 = 0xf0e3cc;
const ORANGE: u32 = 0xff8a5c;
const RULE: u32 = 0xbaa88a;
const WINDOW: u32 = 0x1c1714;
const TAPE: u32 = 0x593b26;
const MARKER: u32 = 0xe33b3b;
const PLATE: u32 = 0x241f1c;
const NOTE: u32 = 0xfff5b8;
const WIDTH: f64 = 316.;
const HEIGHT: f64 = 150.;
const REEL_Y: f64 = 81.;
const REELS: [f64; 2] = [100., 216.];
const SPOKES: usize = 6;
const FONT: &str = "Comic Neue, Trebuchet MS, DejaVu Sans Italic";
const PANGO_SCALE: Int = 1024;
#[link(name = "cairo")]
extern "C" {
    fn cairo_save(c: Obj);
    fn cairo_restore(c: Obj);
    fn cairo_set_source_rgb(c: Obj, r: f64, g: f64, b: f64);
    fn cairo_translate(c: Obj, x: f64, y: f64);
    fn cairo_scale(c: Obj, x: f64, y: f64);
    fn cairo_rectangle(c: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_arc(c: Obj, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_fill(c: Obj);
    fn cairo_close_path(c: Obj);
    fn cairo_new_path(c: Obj);
    fn cairo_move_to(c: Obj, x: f64, y: f64);
    fn cairo_line_to(c: Obj, x: f64, y: f64);
    fn cairo_set_line_width(c: Obj, w: f64);
    fn cairo_stroke(c: Obj);
    fn cairo_clip_extents(c: Obj, x1: *mut f64, y1: *mut f64, x2: *mut f64, y2: *mut f64);
}
#[link(name = "pango-1.0")]
extern "C" {
    fn pango_font_description_from_string(s: Str) -> Obj;
    fn pango_font_description_set_absolute_size(font: Obj, size: f64);
    fn pango_font_description_free(font: Obj);
    fn pango_layout_set_font_description(layout: Obj, font: Obj);
    fn pango_layout_set_width(layout: Obj, width: Int);
    fn pango_layout_set_alignment(layout: Obj, align: Int);
    fn pango_layout_set_ellipsize(layout: Obj, mode: Int);
    fn pango_layout_set_single_paragraph_mode(layout: Obj, on: Int);
    fn pango_layout_set_text(layout: Obj, s: Str, len: Int);
}
#[link(name = "pangocairo-1.0")]
extern "C" {
    fn pango_cairo_create_layout(c: Obj) -> Obj;
    fn pango_cairo_show_layout(c: Obj, layout: Obj);
}
pub(crate) struct Canvas(pub(crate) Obj);
impl Canvas {
    unsafe fn color(&self, rgb: u32) {
        let channel = |shift: u32| f64::from((rgb >> shift) & 255) / 255.;
        cairo_set_source_rgb(self.0, channel(16), channel(8), channel(0));
    }
    pub(crate) unsafe fn box_at(&self, x: f64, y: f64, w: f64, h: f64, r: f64, color: u32) {
        self.color(color);
        if r <= 0. {
            cairo_rectangle(self.0, x, y, w, h)
        } else {
            for (cx, cy, start) in [
                (x + w - r, y + r, -FRAC_PI_2),
                (x + w - r, y + h - r, 0.),
                (x + r, y + h - r, FRAC_PI_2),
                (x + r, y + r, PI),
            ] {
                cairo_arc(self.0, cx, cy, r, start, start + FRAC_PI_2);
            }
            cairo_close_path(self.0);
        }
        cairo_fill(self.0);
    }
    pub(crate) unsafe fn circle(&self, x: f64, y: f64, r: f64, color: u32) {
        self.color(color);
        cairo_arc(self.0, x, y, r, 0., TAU);
        cairo_fill(self.0);
    }
    pub(crate) unsafe fn polygon(&self, points: &[(f64, f64)], color: u32) {
        self.color(color);
        let Some(((x, y), rest)) = points.split_first() else {
            return;
        };
        cairo_move_to(self.0, *x, *y);
        for (x, y) in rest {
            cairo_line_to(self.0, *x, *y)
        }
        cairo_close_path(self.0);
        cairo_fill(self.0);
    }
    pub(crate) unsafe fn text(
        &self,
        text: &str,
        area: (f64, f64, f64),
        px: f64,
        align: Int,
        color: u32,
    ) {
        self.font_text(text, area, (FONT, px, align), color);
    }
    pub(crate) unsafe fn font_text(
        &self,
        text: &str,
        area: (f64, f64, f64),
        style: (&str, f64, Int),
        color: u32,
    ) {
        let (family, px, align) = style;
        let (x, y, w) = area;
        let layout = pango_cairo_create_layout(self.0);
        let font = pango_font_description_from_string(cs(family).as_ptr());
        pango_font_description_set_absolute_size(font, px * f64::from(PANGO_SCALE));
        pango_layout_set_font_description(layout, font);
        pango_font_description_free(font);
        pango_layout_set_width(layout, (w * f64::from(PANGO_SCALE)) as Int);
        pango_layout_set_alignment(layout, align);
        pango_layout_set_ellipsize(layout, ELLIPSIZE_END);
        pango_layout_set_single_paragraph_mode(layout, TRUE);
        pango_layout_set_text(layout, cs(text).as_ptr(), -1);
        self.color(color);
        cairo_move_to(self.0, x, y);
        pango_cairo_show_layout(self.0, layout);
        cairo_new_path(self.0);
        g_object_unref(layout);
    }
    unsafe fn reels(&self, ratio: f64, angle: f64) {
        self.box_at(72., 62., 172., 38., 19., WINDOW);
        self.box_at(118., 76., 80., 10., 0., TAPE);
        for (x, wound) in REELS.into_iter().zip([1. - ratio, ratio]) {
            self.circle(x, REEL_Y, 18., EDGE);
            self.circle(x, REEL_Y, 10. + 7. * wound, TAPE);
            self.circle(x, REEL_Y, 9., LABEL);
            self.color(SHELL);
            cairo_set_line_width(self.0, 2.4);
            for i in 0..SPOKES {
                let (sin, cos) = (angle + TAU * i as f64 / SPOKES as f64).sin_cos();
                cairo_move_to(self.0, x + 3. * cos, REEL_Y + 3. * sin);
                cairo_line_to(self.0, x + 7.5 * cos, REEL_Y + 7.5 * sin);
            }
            cairo_stroke(self.0);
        }
    }
}
pub(super) unsafe extern "C" fn draw(w: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = player() else { return FALSE };
    let f = &p.cassette;
    let state = p.state.borrow();
    let track = state.as_ref();
    let duration = track.map_or(0, |t| t.length);
    let pos = f
        .preview
        .get()
        .unwrap_or_else(|| track.map_or(0, |t| estimated(p, t)));
    let ratio = if duration > 0 {
        (pos as f64 / duration as f64).clamp(0., 1.)
    } else {
        0.
    };
    let counter = match track {
        None => "--:-- / --:--".into(),
        Some(_) if duration <= 0 => language::text("● Live").into(),
        _ => format!("{} / {}", clock(pos), clock(duration)),
    };
    let width = f64::from(gtk_widget_get_allocated_width(w));
    let height = f64::from(gtk_widget_get_allocated_height(w));
    let scale = (width / WIDTH).min(height / HEIGHT);
    let c = Canvas(cr);
    cairo_save(cr);
    cairo_translate(
        cr,
        (width - WIDTH * scale) / 2.,
        (height - HEIGHT * scale) / 2.,
    );
    cairo_scale(cr, scale, scale);
    let (mut x1, mut y1, mut x2, mut y2) = (0., 0., 0., 0.);
    cairo_clip_extents(cr, &mut x1, &mut y1, &mut x2, &mut y2);
    let only_reels = y1 >= 62. && y2 <= 101. && x1 >= 73. && x2 <= 243.;
    if !only_reels {
        c.box_at(0., 0., WIDTH, HEIGHT, 14., EDGE);
        c.box_at(2., 2., WIDTH - 4., HEIGHT - 4., 12., SHELL);
        c.box_at(14., 10., 288., 86., 6., LABEL);
        c.box_at(14., 10., 288., 20., 5., ORANGE);
        c.box_at(14., 24., 288., 6., 0., ORANGE);
        c.text(language::text("SIDE A"), (24., 13., 80.), 12., 0, SHELL);
        c.text(&counter, (125., 13., 167.), 12., 2, SHELL);
        c.box_at(24., 36., 268., 1., 0., RULE);
        let mark = 24. + ratio * 268.;
        c.polygon(&[(mark - 4., 32.), (mark + 4., 32.), (mark, 40.)], MARKER);
        let artist = track.map(|t| t.artist.as_str()).unwrap_or("");
        let title = track
            .map(|t| {
                if t.title.is_empty() {
                    t.source.trim_start_matches(MPRIS_PREFIX)
                } else {
                    &t.title
                }
            })
            .unwrap_or(language::text("No tape"));
        c.text(
            title,
            (24., 39., if artist.is_empty() { 268. } else { 169. }),
            17.,
            0,
            SHELL,
        );
        if !artist.is_empty() {
            c.text(&format!("— {artist}"), (195., 44., 97.), 12., 2, EDGE)
        }
        for y in [66., 76., 86.] {
            c.box_at(24., y, 268., 1., 0., RULE);
        }
        c.polygon(
            &[(62., 150.), (80., 114.), (236., 114.), (254., 150.)],
            PLATE,
        );
        for x in REELS {
            c.circle(x, 134., 4., SHELL);
        }
    }
    c.reels(ratio, f.angle.get());
    if f.fast() {
        for i in 0..8 {
            let offset = ((f.angle.get() * 10.) as i64 + i * 19).rem_euclid(133) as f64;
            c.box_at((i * 17 % 57) as f64 + 12., offset + 6., 72., 0.45, 0., RULE);
        }
    }
    if let (Some(target), Some(drag)) = (f.preview.get(), f.drag.borrow().as_ref()) {
        c.box_at(65., 96., 186., 33., 2., NOTE);
        let arrow = if target < drag.base {
            "◀◀"
        } else {
            "▶▶"
        };
        c.text(
            &format!("{arrow}  {} / {}", clock(target), clock(duration)),
            (68., 101., 180.),
            17.,
            1,
            SHELL,
        );
    }
    cairo_restore(cr);
    TRUE
}

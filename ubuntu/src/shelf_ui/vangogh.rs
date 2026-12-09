use super::{themed::*, *};
use crate::media::TapeCanvas;

pub(super) const TILE: (Int, Int) = (88, 92);
pub(super) const BRUSH_TIME: Duration = Duration::from_millis(750);
const INK: u32 = 0x0b1433;
const NAVY: u32 = 0x0e1a48;
const CREAM: u32 = 0xf7e7b0;
const GOLD: u32 = 0xf2c14e;
const MUTED: u32 = 0xa9bde6;
const SERIF: &str = "Georgia, DejaVu Serif";
const BOLD: &str = "Georgia Bold, DejaVu Serif Bold";
const ITALIC: &str = "Georgia Italic, DejaVu Serif Italic";
const CENTER: Int = 1;
const BANDS: usize = 4;
const DELAY: f64 = 0.18;
const SWEEP: f64 = 0.46;
#[link(name = "cairo")]
extern "C" {
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_close_path(cr: Obj);
}
const PREVIEW_PATH: &str = "thumbnail::path";
#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_info_get_attribute_byte_string(i: Obj, a: Str) -> Str;
}
pub(super) unsafe fn video_thumbnail(path: Str) -> Obj {
    let file = g_file_new_for_path(path);
    let attr = cs(PREVIEW_PATH);
    let info = g_file_query_info(file, attr.as_ptr(), 0, null_mut(), null_mut());
    g_object_unref(file);
    if info.is_null() {
        return null_mut();
    }
    let preview = g_file_info_get_attribute_byte_string(info, attr.as_ptr());
    let image = if preview.is_null() {
        null_mut()
    } else {
        gdk_pixbuf_new_from_file_at_scale(preview, TILE.0, TILE.1, TRUE, null_mut())
    };
    g_object_unref(info);
    image
}
struct BrushArt {
    basket: Obj,
    sheet: Obj,
}
impl Drop for BrushArt {
    fn drop(&mut self) {
        unsafe {
            for img in [self.basket, self.sheet] {
                if !img.is_null() {
                    g_object_unref(img);
                }
            }
        }
    }
}
impl BrushArt {
    unsafe fn new() -> Self {
        let decode = crate::media::artwork;
        Self {
            basket: decode(
                include_bytes!("../../../Resources/VanGogh/apple-basket.svg"),
                208,
                164,
            ),
            sheet: decode(
                include_bytes!("../../../Resources/VanGogh/canvas-sheet.svg"),
                80,
                108,
            ),
        }
    }
}
thread_local! {
    static ART: BrushArt = unsafe { BrushArt::new() };
}
unsafe fn art(cr: Obj, img: Obj, x: f64, y: f64, w: f64, h: f64) {
    if img.is_null() {
        return;
    }
    cairo_save(cr);
    cairo_translate(cr, x, y);
    cairo_scale(
        cr,
        w / f64::from(gdk_pixbuf_get_width(img)),
        h / f64::from(gdk_pixbuf_get_height(img)),
    );
    gdk_cairo_set_source_pixbuf(cr, img, 0., 0.);
    cairo_rectangle(
        cr,
        0.,
        0.,
        f64::from(gdk_pixbuf_get_width(img)),
        f64::from(gdk_pixbuf_get_height(img)),
    );
    cairo_clip(cr);
    cairo_paint(cr);
    cairo_restore(cr);
}
fn sweep(t: f64, band: usize) -> f64 {
    ((t - DELAY * band as f64) / SWEEP).clamp(0., 1.)
}
unsafe fn reveal(cr: Obj, t: f64) {
    let w = f64::from(TILE.0);
    let h = f64::from(TILE.1);
    cairo_translate(cr, w / 2., h / 2.);
    cairo_rotate(cr, -0.42);
    for n in 0..BANDS {
        let y = -h * 0.72 + n as f64 * h * 0.36;
        let a = sweep(t, n);
        if a <= 0. {
            continue;
        }
        let x = -w + 2. * w * a;
        cairo_move_to(cr, -w, y);
        cairo_line_to(cr, x - 3., y);
        for k in 0..8 {
            cairo_line_to(
                cr,
                x + if k % 2 == 0 { 2. } else { -3. },
                y + (k + 1) as f64 * h * 0.36 / 8.,
            );
        }
        cairo_line_to(cr, -w, y + h * 0.36 + 1.);
        cairo_close_path(cr);
    }
    cairo_clip(cr);
    cairo_rotate(cr, 0.42);
    cairo_translate(cr, -w / 2., -h / 2.);
}
pub(super) unsafe fn tile(c: &TapeCanvas, i: &Item, phase: Option<(f64, bool)>) {
    cairo_save(c.0);
    if let Some((t, false)) = phase {
        reveal(c.0, t);
    }
    if let Some((t, true)) = phase {
        cairo_push_group(c.0);
        cairo_translate(c.0, 10. * t, 5. * t);
        cairo_scale(c.0, 1. + 0.9 * t, 1. - 0.14 * t);
    }
    c.box_at(1., 1., 86., 90., 12., 0x625e5e);
    c.box_at(2., 2., 84., 88., 11., NAVY);
    if !i.image.is_null() {
        c.box_at(5., 6., 78., 61., 6., INK);
        c.box_at(7., 8., 74., 57., 4., GOLD);
        photo(c, i, 9., 10., 70., 53.);
    } else {
        ART.with(|a| art(c.0, a.sheet, 24., 8., 40., 54.));
        let label = if i.directory {
            "DIR".into()
        } else if i.ext.is_empty() {
            "FILE".into()
        } else {
            i.ext.chars().take(4).collect::<String>()
        };
        c.box_at(17., 42., 34., 14., 3., INK);
        c.box_at(18., 43., 32., 12., 2., i.tint);
        c.font_text(&label, (18., 43., 32.), (BOLD, 8.5, CENTER), 0xffffff);
    }
    c.font_text(&i.title, (4., 70., 80.), (SERIF, 11., CENTER), CREAM);
    if let Some((t, true)) = phase {
        let colors = [GOLD, CREAM, 0x6587bc];
        for row in 0..15 {
            let y = row as f64 * 6.;
            let width = (t * 1.9 - row as f64 * 0.06).clamp(0., 1.) * 82.;
            if width > 0. {
                c.box_at(3., y + 2., width, 4., 2., colors[row % 3]);
            }
        }
        cairo_pop_group_to_source(c.0);
        cairo_paint_with_alpha(c.0, 1. - t * t);
    }
    cairo_restore(c.0);
}
pub(super) unsafe fn zone(c: &TapeCanvas, w: f64, h: f64, wide: bool, targeted: bool) {
    if !wide {
        c.font_text("⤓", (0., h * 0.21, w), (BOLD, 23., CENTER), GOLD);
        c.font_text(language::text("Drop here"), (0., h * 0.60, w), (BOLD, 12., CENTER), CREAM);
        return;
    }
    let x = ((w - 443.) / 2.).max(4.);
    let y = (h - 82.) / 2.;
    cairo_save(c.0);
    cairo_translate(c.0, x + 52., y + 82.);
    if targeted {
        cairo_translate(c.0, 0., -3.);
        cairo_rotate(c.0, (-8f64).to_radians());
    }
    ART.with(|a| art(c.0, a.basket, -52., -82., 104., 82.));
    cairo_restore(c.0);
    let tx = x + 119.;
    let tw = (w - tx - 5.).max(1.);
    c.font_text(
        if targeted {
            language::text("Drop it in the basket")
        } else {
            language::text("Drag files onto the notch")
        },
        (tx, h / 2. - 21., tw),
        (BOLD, 15., 0),
        CREAM,
    );
    c.font_text(
        language::text("Drag out to drop anywhere."),
        (tx, h / 2. + 5., tw),
        (ITALIC, 12., 0),
        MUTED,
    );
}

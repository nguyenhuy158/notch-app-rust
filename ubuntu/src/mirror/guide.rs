use super::{
    detector::{self, Face},
    *,
};
use std::cell::RefCell;

pub(super) const WIDTH: Int = 320;
pub(super) const HEIGHT: Int = 180;
const SAMPLE_MS: UInt = 500;
const NO_FACE_SAMPLES: u8 = 4;
const DARK: u8 = 71;
const CENTER: Face = Face {
    x: 0.2,
    y: 0.2,
    w: 0.6,
    h: 0.6,
};
const CLOSE: f64 = 0.62;
const FAR: f64 = 0.20;
const LEFT: f64 = 0.36;
const RIGHT: f64 = 0.64;
const HIGH: f64 = 0.28;
const LOW: f64 = 0.64;
const CENTER_ALIGN: Int = 3;
const BOTTOM_ALIGN: Int = 2;
const CHIP_INSET: Int = 8;
pub(super) const SINK: &str = "guide";
pub(super) const BRANCH:&str="queue max-size-buffers=1 leaky=downstream ! videorate drop-only=true ! videoscale ! videoconvert ! video/x-raw,width=320,height=180,framerate=2/1,pixel-aspect-ratio=1/1,format=RGB ! gdkpixbufsink name=guide sync=false post-messages=false enable-last-sample=false";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Hint {
    Left,
    Right,
    High,
    Low,
    Close,
    Far,
    NoFace,
    Dark,
}
impl Hint {
    fn title(self) -> &'static str {
        match self {
            Self::Left => "Move a little to your left",
            Self::Right => "Move a little to your right",
            Self::High => "Face sits high in the frame",
            Self::Low => "Raise the camera to eye level",
            Self::Close => "Move back a little",
            Self::Far => "Move closer",
            Self::NoFace => "Can't see your face",
            Self::Dark => "Your face is dark",
        }
    }
    fn symbol(self) -> &'static str {
        match self {
            Self::Left => "←",
            Self::Right => "→",
            Self::High => "↓",
            Self::Low => "↑",
            Self::Close => "↘",
            Self::Far => "↗",
            Self::NoFace => "◌",
            Self::Dark => "☼",
        }
    }
}
fn framing(b: Face) -> Option<Hint> {
    let x = b.x + b.w / 2.;
    let y = b.y + b.h / 2.;
    if b.h > CLOSE {
        Some(Hint::Close)
    } else if b.h < FAR {
        Some(Hint::Far)
    } else if x < LEFT {
        Some(Hint::Left)
    } else if x > RIGHT {
        Some(Hint::Right)
    } else if y < HIGH {
        Some(Hint::High)
    } else if y > LOW {
        Some(Hint::Low)
    } else {
        None
    }
}
fn luminance(data: &[u8], w: usize, h: usize, b: Face) -> u8 {
    let span = |start: f64, size: f64, n: usize| {
        ((start * n as f64) as usize).min(n)..(((start + size) * n as f64) as usize).min(n)
    };
    let mut total = 0u64;
    let mut count = 0u64;
    for y in span(b.y, b.h, h).step_by(2) {
        for x in span(b.x, b.w, w).step_by(2) {
            total += u64::from(data[y * w + x]);
            count += 1;
        }
    }
    if count == 0 {
        u8::MAX
    } else {
        (total / count) as u8
    }
}
#[derive(Default)]
struct Filter {
    missing: u8,
    candidate: Option<Option<Hint>>,
    published: Option<Hint>,
}
impl Filter {
    fn observe(&mut self, face: Option<Face>, light: u8) -> Option<Hint> {
        let next = if light <= DARK {
            Some(Hint::Dark)
        } else if let Some(b) = face {
            self.missing = 0;
            framing(b)
        } else {
            self.missing = self.missing.saturating_add(1);
            if self.missing >= NO_FACE_SAMPLES {
                Some(Hint::NoFace)
            } else {
                self.published
            }
        };
        if self.candidate == Some(next) {
            self.published = next;
        } else {
            self.candidate = Some(next);
        }
        self.published
    }
}

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_overlay_set_overlay_pass_through(w: Obj, c: Obj, pass: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_set_halign(w: Obj, a: Int);
    fn gtk_widget_set_margin_bottom(w: Obj, n: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_bin_get_child(w: Obj) -> Obj;
    fn gtk_widget_set_no_show_all(w: Obj, on: Int);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_get_width(p: Obj) -> Int;
    fn gdk_pixbuf_get_height(p: Obj) -> Int;
    fn gdk_pixbuf_get_rowstride(p: Obj) -> Int;
    fn gdk_pixbuf_get_n_channels(p: Obj) -> Int;
    fn gdk_pixbuf_get_pixels(p: Obj) -> *mut u8;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_translate(cr: Obj, x: f64, y: f64);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_arc(cr: Obj, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_set_dash(cr: Obj, dash: *const f64, n: Int, offset: f64);
    fn cairo_set_line_width(cr: Obj, w: f64);
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_stroke(cr: Obj);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(cb: Idle, data: Obj) -> UInt;
}
pub(super) struct Guide {
    pub overlay: Obj,
    oval: Obj,
    chip: Obj,
    symbol: Obj,
    text: Obj,
    light: Obj,
    timer: Cell<UInt>,
    epoch: Cell<u64>,
    pending: Cell<bool>,
    filter: RefCell<Filter>,
}
impl Guide {
    pub unsafe fn new(frame: Obj) -> Self {
        let overlay = gtk_overlay_new();
        gtk_container_add(overlay, frame);
        let oval = gtk_drawing_area_new();
        gtk_overlay_add_overlay(overlay, oval);
        gtk_overlay_set_overlay_pass_through(overlay, oval, TRUE);
        signal!(oval, "draw", draw);
        let chip = gtk_box_new(HORIZONTAL, 5);
        name(chip, "guide-chip");
        gtk_widget_set_valign(chip, BOTTOM_ALIGN);
        gtk_widget_set_halign(chip, CENTER_ALIGN);
        gtk_widget_set_margin_bottom(chip, CHIP_INSET);
        let symbol = gtk_label_new(null());
        let text = gtk_label_new(null());
        pack(chip, symbol, false);
        pack(chip, text, false);
        let light = gtk_button_new();
        gtk_container_add(light, gtk_label_new(null()));
        signal!(light, "clicked", brighten);
        pack(chip, light, false);
        gtk_overlay_add_overlay(overlay, chip);
        for w in [oval, chip, light] {
            gtk_widget_set_no_show_all(w, TRUE);
        }
        for w in [symbol, text, gtk_bin_get_child(light)] {
            gtk_widget_show(w);
        }
        Self {
            overlay,
            oval,
            chip,
            symbol,
            text,
            light,
            timer: Cell::new(0),
            epoch: Cell::new(0),
            pending: Cell::new(false),
            filter: Default::default(),
        }
    }
    pub unsafe fn stop(&self) {
        let timer = self.timer.replace(0);
        if timer != 0 {
            g_source_remove(timer);
        }
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.pending.set(false);
        self.filter.replace(Filter::default());
        self.render();
    }
    pub unsafe fn start(&self) {
        self.timer.set(g_timeout_add(SAMPLE_MS, sample, null_mut()));
    }
    pub unsafe fn render(&self) {
        let hint = self.filter.borrow().published;
        gtk_widget_set_visible(self.chip, hint.is_some() as Int);
        gtk_widget_set_visible(
            self.oval,
            hint.is_some_and(|h| !matches!(h, Hint::Dark | Hint::NoFace)) as Int,
        );
        if let Some(hint) = hint {
            language::label(self.text, hint.title());
            gtk_label_set_text(self.symbol, cs(hint.symbol()).as_ptr());
            let action = crate::edge_light::guide_action().filter(|_| hint == Hint::Dark);
            if let Some(action) = action {
                language::label(gtk_bin_get_child(self.light), action);
            }
            gtk_widget_set_visible(self.light, action.is_some() as Int);
        }
        gtk_widget_queue_draw(self.oval);
    }
}
unsafe extern "C" fn brighten(_: Obj, _: Obj) {
    crate::edge_light::brighten();
}
unsafe extern "C" fn draw(w: Obj, cr: Obj, _: Obj) -> Int {
    let h = f64::from(gtk_widget_get_allocated_height(w));
    cairo_save(cr);
    cairo_translate(
        cr,
        f64::from(gtk_widget_get_allocated_width(w)) / 2.,
        h * 0.45,
    );
    cairo_scale(cr, h * 0.25, h * 0.33);
    cairo_arc(cr, 0., 0., 1., 0., std::f64::consts::TAU);
    cairo_restore(cr);
    let dashes = [5., 4.];
    cairo_set_dash(cr, dashes.as_ptr(), 2, 0.);
    cairo_set_line_width(
        cr,
        if crate::media::current_skin() == Skin::Pixel {
            2.
        } else {
            1.4
        },
    );
    cairo_set_source_rgba(cr, 1., 1., 1., 0.55);
    cairo_stroke(cr);
    FALSE
}
unsafe extern "C" fn sample(_: Obj) -> Int {
    let Some(p) = panel() else { return FALSE };
    if p.guide.pending.get() {
        return TRUE;
    }
    let stream = p.stream.borrow();
    let Some(s) = stream.as_ref() else {
        return FALSE;
    };
    let mut pix: Obj = null_mut();
    g_object_get(
        s.guide_sink,
        cs("last-pixbuf").as_ptr(),
        &mut pix,
        null::<i8>(),
    );
    if pix.is_null() {
        return TRUE;
    }
    let (w, h, pitch, ch) = (
        gdk_pixbuf_get_width(pix) as usize,
        gdk_pixbuf_get_height(pix) as usize,
        gdk_pixbuf_get_rowstride(pix) as usize,
        gdk_pixbuf_get_n_channels(pix) as usize,
    );
    let mut gray = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = std::slice::from_raw_parts(gdk_pixbuf_get_pixels(pix).add(y * pitch), w * ch);
        for rgb in row.chunks_exact(ch) {
            gray.push(
                ((54 * u32::from(rgb[0]) + 183 * u32::from(rgb[1]) + 19 * u32::from(rgb[2])) >> 8)
                    as u8,
            );
        }
    }
    g_object_unref(pix);
    p.guide.pending.set(true);
    let epoch = p.guide.epoch.get();
    std::thread::spawn(move || {
        let face = detector::largest(&gray, w, h);
        let light = luminance(&gray, w, h, face.unwrap_or(CENTER));
        g_idle_add(
            deliver,
            Box::into_raw(Box::new((epoch, face, light))).cast(),
        );
    });
    TRUE
}
unsafe extern "C" fn deliver(data: Obj) -> Int {
    let (epoch, face, light) = *Box::from_raw(data.cast::<(u64, Option<Face>, u8)>());
    if let Some(p) = panel().filter(|p| p.guide.epoch.get() == epoch) {
        p.guide.pending.set(false);
        let was = p.guide.filter.borrow().published;
        let current = p.guide.filter.borrow_mut().observe(face, light);
        if was != current {
            p.guide.render();
        }
    }
    FALSE
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framing_uses_the_largest_raw_face_before_horizontal_flip() {
        let rect = |x, y, h| Face {
            x: x - 0.1,
            y: y - h / 2.,
            w: 0.2,
            h,
        };
        for (x, y, h, expected) in [
            (0.5, 0.5, 0.4, None),
            (0.2, 0.5, 0.4, Some(Hint::Left)),
            (0.8, 0.5, 0.4, Some(Hint::Right)),
            (0.5, 0.22, 0.4, Some(Hint::High)),
            (0.5, 0.8, 0.4, Some(Hint::Low)),
            (0.2, 0.5, 0.7, Some(Hint::Close)),
            (0.8, 0.5, 0.15, Some(Hint::Far)),
        ] {
            assert_eq!(framing(rect(x, y, h)), expected);
        }
        let mut pixels = vec![240; 100];
        for y in 2..8 {
            pixels[y * 10 + 2..y * 10 + 8].fill(12);
        }
        assert_eq!(luminance(&pixels, 10, 10, CENTER), 12);
        assert_eq!(luminance(&pixels, 10, 10, rect(0.1, 0.1, 0.2)), 240);
    }
    #[test]
    fn hints_require_confirmation_and_missing_faces_require_four_observations() {
        let mut f = Filter::default();
        assert_eq!(f.observe(None, 0), None);
        assert_eq!(f.observe(None, 0), Some(Hint::Dark));
        for _ in 0..4 {
            assert_eq!(f.observe(None, 255), Some(Hint::Dark));
        }
        assert_eq!(f.observe(None, 255), Some(Hint::NoFace));
        let face = Face {
            x: 0.02,
            y: 0.2,
            w: 0.3,
            h: 0.35,
        };
        assert_eq!(f.observe(Some(face), 255), Some(Hint::NoFace));
        assert_eq!(f.observe(Some(face), 255), Some(Hint::Left));
    }
}

use super::*;
use crate::{screenshots, shelf, shelf_ui, ui};

const GRID: Int = 112;
const EXPORT_SCALE: Int = 8;
const NEAREST: Int = 0;
const BILINEAR: Int = 2;
const SATURATION: f64 = 1.25;
const CONTRAST: f64 = 1.12;
const MAX: f64 = 255.;
const COLOR_LEVELS: u8 = 5;
const INTERVALS: f64 = (COLOR_LEVELS - 1) as f64;
const LAST: &str = "last-pixbuf";
const PICTURES_FOLDER: &str = "Roost";
const AVATAR: &str = "Avatar 8-bit";
const FORMAT: &str = "png";
const FLASH_MS: UInt = 140;
const READY: &str = "Check yourself before the call";
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_image_new_from_pixbuf(image: Obj) -> Obj;
    fn gtk_image_set_from_pixbuf(widget: Obj, pixbuf: Obj);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref_sink(obj: Obj) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_scale_simple(src: Obj, w: Int, h: Int, interpolation: Int) -> Obj;
    fn gdk_pixbuf_get_width(src: Obj) -> Int;
    fn gdk_pixbuf_get_height(src: Obj) -> Int;
    fn gdk_pixbuf_get_rowstride(src: Obj) -> Int;
    fn gdk_pixbuf_get_n_channels(src: Obj) -> Int;
    fn gdk_pixbuf_get_pixels(src: Obj) -> *mut u8;
}
pub(super) unsafe fn image() -> Obj {
    g_object_ref_sink(gtk_image_new_from_pixbuf(null_mut()))
}
pub(super) struct Controls {
    pub themed: Cell<bool>,
    effect: Cell<bool>,
    last: Cell<Obj>,
    row: Obj,
    toggle: Obj,
    save: Obj,
    flash: Cell<UInt>,
}
impl Controls {
    pub unsafe fn new(parent: Obj) -> Self {
        let row = gtk_box_new(HORIZONTAL, 4);
        let (toggle, _) = action("view-grid-symbolic", "8-bit selfie");
        let (save, _) = action("camera-photo-symbolic", "Save avatar");
        name(toggle, "selfie-toggle");
        name(save, "save-avatar");
        signal!(toggle, "clicked", toggle_effect);
        signal!(save, "clicked", save_avatar);
        pack(row, toggle, false);
        pack(row, save, false);
        pack(parent, row, false);
        Self {
            themed: Cell::new(false),
            effect: Cell::new(false),
            last: Cell::new(null_mut()),
            row,
            toggle,
            save,
            flash: Cell::new(0),
        }
    }
    pub fn active(&self) -> bool {
        self.themed.get() && self.effect.get()
    }
    pub unsafe fn show_controls(&self) {
        gtk_widget_set_visible(self.row, self.themed.get() as Int);
        gtk_widget_set_visible(
            self.save,
            (self.active() && !self.last.get().is_null()) as Int,
        );
        shelf_ui::class(self.toggle, "effect-on", self.active());
    }
    pub unsafe fn clear(&self) {
        let last = self.last.replace(null_mut());
        if !last.is_null() {
            g_object_unref(last);
        }
        let timer = self.flash.replace(0);
        if timer != 0 {
            g_source_remove(timer);
        }
        if let Some(p) = panel() {
            shelf_ui::class(p.frame, "flashing", false);
            gtk_label_set_text(
                p.note,
                cs(if self.themed.get() {
                    READY
                } else {
                    "Check your camera before a call."
                })
                .as_ptr(),
            );
        }
        self.show_controls();
    }
}
unsafe extern "C" fn toggle_effect(_: Obj, _: Obj) {
    let Some(p) = panel() else {
        return;
    };
    let running = p.stream.borrow().is_some();
    p.selfie.effect.set(!p.selfie.effect.get());
    reset(p, OFF);
    if running {
        start(null_mut(), null_mut());
    }
}
fn posterize(rgb: &mut [u8]) {
    let luma = 0.2126 * f64::from(rgb[0]) + 0.7152 * f64::from(rgb[1]) + 0.0722 * f64::from(rgb[2]);
    for channel in rgb.iter_mut().take(3) {
        let sat = luma + (f64::from(*channel) - luma) * SATURATION;
        let value = ((sat / MAX - 0.5) * CONTRAST + 0.5).clamp(0., 1.);
        *channel = ((value * INTERVALS).round() * MAX / INTERVALS).round() as u8;
    }
}
pub(super) unsafe extern "C" fn new_frame(bus: Obj, _: Obj, _: Obj) {
    let Some(p) = panel() else {
        return;
    };
    let stream = p.stream.borrow();
    let Some(s) = stream
        .as_ref()
        .filter(|s| s.bus == bus && !s.pixels.is_null())
    else {
        return;
    };
    let mut raw: Obj = null_mut();
    g_object_get(s.pixels, cs(LAST).as_ptr(), &mut raw, null::<i8>());
    if raw.is_null() {
        return;
    }
    let width = gdk_pixbuf_get_width(raw);
    let height = gdk_pixbuf_get_height(raw);
    let rows = (GRID * height / width).max(1);
    let small = gdk_pixbuf_scale_simple(raw, GRID, rows, BILINEAR);
    g_object_unref(raw);
    if small.is_null() {
        return;
    }
    let stride = gdk_pixbuf_get_rowstride(small) as usize;
    let channels = gdk_pixbuf_get_n_channels(small) as usize;
    let pixels = gdk_pixbuf_get_pixels(small);
    for y in 0..rows as usize {
        let row = std::slice::from_raw_parts_mut(pixels.add(y * stride), GRID as usize * channels);
        for rgb in row.chunks_exact_mut(channels) {
            posterize(rgb);
        }
    }
    let view = gdk_pixbuf_scale_simple(small, PREVIEW.0, PREVIEW.1, NEAREST);
    if !view.is_null() {
        gtk_image_set_from_pixbuf(s.widget, view);
        g_object_unref(view);
    }
    let old = p.selfie.last.replace(small);
    if !old.is_null() {
        g_object_unref(old);
    } else {
        p.selfie.show_controls();
    }
}
unsafe extern "C" fn clear_flash(_: Obj) -> Int {
    if let Some(p) = panel() {
        p.selfie.flash.set(0);
        shelf_ui::class(p.frame, "flashing", false);
    }
    FALSE
}
unsafe extern "C" fn save_avatar(_: Obj, _: Obj) {
    let (Some(p), Some(u)) = (panel(), ui()) else {
        return;
    };
    let raw = p.selfie.last.get();
    if raw.is_null() {
        return;
    }
    let big = gdk_pixbuf_scale_simple(
        raw,
        gdk_pixbuf_get_width(raw) * EXPORT_SCALE,
        gdk_pixbuf_get_height(raw) * EXPORT_SCALE,
        NEAREST,
    );
    if big.is_null() {
        return;
    }
    let result = screenshots::pictures().and_then(|dir| {
        shelf_ui::drops::with_png(big, |bytes| {
            shelf::save_new(&dir.join(PICTURES_FOLDER), AVATAR, FORMAT, bytes).ok()
        })
    });
    g_object_unref(big);
    let label = match result {
        Some(path) => {
            let stored = shelf_ui::add_paths(u, vec![path]);
            shelf_ui::class(p.frame, "flashing", true);
            let old = p
                .selfie
                .flash
                .replace(g_timeout_add(FLASH_MS, clear_flash, null_mut()));
            if old != 0 {
                g_source_remove(old);
            }
            if stored {
                "Avatar saved to Pictures and Files"
            } else {
                "Avatar saved to Pictures"
            }
        }
        None => "Could not save the avatar",
    };
    gtk_label_set_text(p.note, cs(label).as_ptr());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn five_levels_preserve_neutral_endpoints_and_alpha() {
        for (input, want) in [(0, 0), (64, 64), (128, 128), (191, 191), (255, 255)] {
            let mut pixel = [input, input, input, 71];
            posterize(&mut pixel);
            assert_eq!(pixel, [want, want, want, 71]);
        }
    }
}

use super::*;
use crate::media::TapeCanvas;
use std::time::{Duration, Instant};

pub(super) const TILE: (Int, Int) = (112, 76);
const COMPACT_WIDTH: Int = 140;
const ENTER: Duration = Duration::from_millis(450);
const EJECT: Duration = Duration::from_millis(420);
const FPS_MS: UInt = 32;
const STATE: &str = "notch-shelf-art";
const CANVAS: &str = "notch-shelf-canvas";
const ALIGN_END: Int = 2;
const ALIGN_START: Int = 1;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_get_parent(w: Obj) -> Obj;
    fn gtk_event_controller_get_widget(w: Obj) -> Obj;
    fn gtk_widget_set_halign(w: Obj, a: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_set_sensitive(w: Obj, on: Int);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    pub(super) fn gdk_pixbuf_new_from_file_at_scale(
        f: Str,
        w: Int,
        h: Int,
        keep: Int,
        e: *mut Obj,
    ) -> Obj;
    pub(super) fn gdk_pixbuf_get_width(image: Obj) -> Int;
    pub(super) fn gdk_pixbuf_get_height(image: Obj) -> Int;
}
#[link(name = "gdk-3")]
extern "C" {
    pub(super) fn gdk_cairo_set_source_pixbuf(cr: Obj, img: Obj, x: f64, y: f64);
}
#[link(name = "cairo")]
extern "C" {
    pub(super) fn cairo_translate(cr: Obj, x: f64, y: f64);
    pub(super) fn cairo_scale(cr: Obj, x: f64, y: f64);
    pub(super) fn cairo_rotate(cr: Obj, a: f64);
    pub(super) fn cairo_paint(cr: Obj);
    pub(super) fn cairo_save(cr: Obj);
    pub(super) fn cairo_restore(cr: Obj);
    pub(super) fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    pub(super) fn cairo_clip(cr: Obj);
    pub(super) fn cairo_push_group(cr: Obj);
    pub(super) fn cairo_pop_group_to_source(cr: Obj);
    pub(super) fn cairo_paint_with_alpha(cr: Obj, a: f64);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(w: Obj) -> Obj;
}
unsafe extern "C" fn hover(c: Obj, _: f64, _: f64, _: Obj) {
    class(gtk_event_controller_get_widget(c), "hover", true);
}
unsafe extern "C" fn leave(c: Obj, _: Obj) {
    class(gtk_event_controller_get_widget(c), "hover", false);
}
pub(super) unsafe fn hoverable(wrapper: Obj) {
    let pointer = gtk_event_controller_motion_new(wrapper);
    gtk_event_controller_set_propagation_phase(pointer, GTK_PHASE_CAPTURE);
    signal!(pointer, "enter", hover);
    signal!(pointer, "leave", leave);
    g_object_set_data_full(
        wrapper,
        cs("shelf-hover").as_ptr(),
        pointer,
        Some(g_object_unref),
    );
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Photo,
    Audio,
    Video,
    Document,
}
pub(super) struct Item {
    pub kind: Kind,
    pub title: String,
    pub stem: String,
    pub ext: String,
    pub image: Obj,
    pub tint: u32,
    pub directory: bool,
    painted: bool,
    motion: Cell<Option<(Instant, bool)>>,
    timer: Cell<UInt>,
}
impl Item {
    fn new(path: &Path, painted: bool) -> Self {
        let ext = path
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let (kind, tint) = match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp" => {
                (Kind::Photo, 0x30b059)
            }
            "mp3" | "flac" | "wav" | "m4a" | "aac" | "ogg" | "opus" => (Kind::Audio, 0xff4f8c),
            "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" => (Kind::Video, 0xa854f7),
            "pdf" => (Kind::Document, 0xff5952),
            "zip" | "tar" | "7z" | "gz" | "xz" => (Kind::Document, 0x8f8f94),
            "txt" | "md" | "rs" | "py" | "c" | "html" | "json" | "js" | "css" => {
                (Kind::Document, 0x0a85ff)
            }
            _ if path.is_dir() => (Kind::Document, 0x63d1ff),
            _ => (Kind::Document, 0xff9e0a),
        };
        let image = CString::new(path.as_os_str().as_bytes()).map_or(null_mut(), |file| unsafe {
            match kind {
                Kind::Photo => gdk_pixbuf_new_from_file_at_scale(
                    file.as_ptr(),
                    TILE.0,
                    TILE.1,
                    TRUE,
                    null_mut(),
                ),
                Kind::Video if painted => vangogh::video_thumbnail(file.as_ptr()),
                _ => null_mut(),
            }
        });
        Self {
            kind,
            directory: path.is_dir(),
            painted,
            tint,
            title: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            stem: path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            ext: ext.to_ascii_uppercase(),
            image,
            motion: Cell::new(None),
            timer: Cell::new(0),
        }
    }
    fn duration(&self, removing: bool) -> Duration {
        if removing {
            EJECT
        } else if self.painted {
            vangogh::BRUSH_TIME
        } else {
            ENTER
        }
    }
    unsafe fn animate(&self, w: Obj, removing: bool) {
        self.motion.set(Some((Instant::now(), removing)));
        if self.timer.get() == 0 {
            self.timer
                .set(g_timeout_add(FPS_MS, frame, g_object_ref(w)));
        }
    }
}
unsafe extern "C" fn drop_item(p: Obj) {
    let i = Box::from_raw(p.cast::<Item>());
    if !i.image.is_null() {
        g_object_unref(i.image);
    }
}
unsafe fn state(w: Obj) -> Option<&'static Item> {
    g_object_get_data(w, cs(STATE).as_ptr())
        .cast::<Item>()
        .as_ref()
}
unsafe extern "C" fn frame(w: Obj) -> Int {
    if let Some(i) = state(w) {
        if let Some((start, removing)) = i.motion.get() {
            if start.elapsed() < i.duration(removing) {
                gtk_widget_queue_draw(w);
                return TRUE;
            }
            i.timer.set(0);
            i.motion.set(None);
            if removing {
                if let Some(u) = ui() {
                    draw_files(u);
                }
            } else {
                gtk_widget_queue_draw(w);
            }
        }
    }
    g_object_unref(w);
    FALSE
}
unsafe extern "C" fn draw_tile(w: Obj, cr: Obj, _: Obj) -> Int {
    let Some(i) = state(w) else { return TRUE };
    let c = TapeCanvas(cr);
    if i.painted {
        let phase = i.motion.get().map(|(start, out)| {
            (
                start.elapsed().as_secs_f64() / i.duration(out).as_secs_f64(),
                out,
            )
        });
        vangogh::tile(&c, i, phase);
        return TRUE;
    }
    cairo_save(cr);
    let mut alpha = 1.;
    if let Some((start, removing)) = i.motion.get() {
        let time = if removing { EJECT } else { ENTER };
        let t = (start.elapsed().as_secs_f64() / time.as_secs_f64()).min(1.);
        let (y, angle, fade) = if removing {
            (-34. * t, -0.10 * t, 1. - t)
        } else {
            (
                -38. * (1. - t).powi(2) * ((t * 2.7).cos()),
                0.08 * (1. - t),
                (t * 4.).min(1.),
            )
        };
        cairo_translate(cr, 0., y);
        cairo_rotate(cr, angle);
        alpha = fade;
    }
    if alpha < 1. {
        cairo_push_group(cr);
        cassette::paint_tile(&c, i);
        cairo_pop_group_to_source(cr);
        cairo_paint_with_alpha(cr, alpha);
    } else {
        cassette::paint_tile(&c, i);
    }
    cairo_restore(cr);
    TRUE
}
pub(super) unsafe fn tile(path: &Path, b: Obj, remove: Obj, fresh: bool, painted: bool) -> Obj {
    let canvas = gtk_drawing_area_new();
    let size = if painted { vangogh::TILE } else { TILE };
    gtk_widget_set_size_request(canvas, size.0, size.1);
    let i = Box::new(Item::new(path, painted));
    g_object_set_data_full(
        canvas,
        cs(STATE).as_ptr(),
        Box::into_raw(i).cast(),
        Some(drop_item),
    );
    signal!(canvas, "draw", draw_tile);
    name(b, "tape-tile");
    gtk_container_add(b, canvas);
    let wrapper = gtk_overlay_new();
    name(wrapper, "tape-item");
    gtk_widget_set_valign(wrapper, ALIGN_CENTER);
    gtk_container_add(wrapper, b);
    hoverable(wrapper);
    name(remove, "tape-remove");
    gtk_widget_set_halign(remove, ALIGN_END);
    gtk_widget_set_valign(remove, ALIGN_START);
    gtk_overlay_add_overlay(wrapper, remove);
    g_object_set_data_full(remove, cs(CANVAS).as_ptr(), canvas, None);
    if fresh {
        state(canvas).unwrap().animate(canvas, false);
    }
    wrapper
}
pub(super) unsafe fn eject(remove: Obj) -> bool {
    let canvas = g_object_get_data(remove, cs(CANVAS).as_ptr());
    if canvas.is_null() {
        return false;
    }
    let Some(i) = state(canvas) else { return false };
    gtk_widget_set_sensitive(gtk_widget_get_parent(remove), FALSE);
    i.animate(canvas, true);
    true
}
pub(super) struct Zone {
    pub root: Obj,
    canvas: Obj,
    wide: Cell<bool>,
    targeted: Cell<bool>,
}
impl Zone {
    pub(super) unsafe fn new() -> Self {
        let root = gtk_button_new();
        name(root, "cassette-case");
        language::tooltip(root, "Add files to the tape shelf");
        let canvas = gtk_drawing_area_new();
        gtk_container_add(root, canvas);
        signal!(canvas, "draw", draw_zone);
        signal!(root, "clicked", chooser);
        Self {
            root,
            canvas,
            wide: Cell::new(true),
            targeted: Cell::new(false),
        }
    }
    pub(super) unsafe fn display(&self, on: bool, wide: bool, painted: bool) {
        gtk_widget_set_visible(self.root, on as Int);
        if !on {
            return;
        }
        language::tooltip(
            self.root,
            if painted {
                "Add files to the painted shelf"
            } else {
                "Add files to the tape shelf"
            },
        );
        self.wide.set(wide);
        gtk_widget_set_size_request(self.root, if wide { -1 } else { COMPACT_WIDTH }, -1);
        gtk_box_set_child_packing(
            gtk_widget_get_parent(self.root),
            self.root,
            wide as Int,
            TRUE,
            0,
            GTK_PACK_START,
        );
        gtk_widget_queue_draw(self.canvas);
    }
    pub(super) unsafe fn redraw(&self) { gtk_widget_queue_draw(self.canvas); }
    pub(super) unsafe fn target(&self, on: bool) {
        if self.targeted.replace(on) != on {
            gtk_widget_queue_draw(self.canvas);
        }
    }
}
unsafe extern "C" fn draw_zone(w: Obj, cr: Obj, _: Obj) -> Int {
    if let Some(u) = ui() {
        let z = &u.files.case;
        let draw = if u.files.style.get() == Skin::VanGogh {
            vangogh::zone
        } else {
            cassette::paint_zone
        };
        draw(
            &TapeCanvas(cr),
            f64::from(gtk_widget_get_allocated_width(w)),
            f64::from(gtk_widget_get_allocated_height(w)),
            z.wide.get(),
            z.targeted.get(),
        );
    }
    TRUE
}
pub(super) unsafe fn photo(c: &TapeCanvas, i: &Item, x: f64, y: f64, w: f64, h: f64) {
    if i.image.is_null() {
        return;
    }
    let iw = f64::from(gdk_pixbuf_get_width(i.image));
    let ih = f64::from(gdk_pixbuf_get_height(i.image));
    let zoom = (w / iw).max(h / ih);
    cairo_save(c.0);
    cairo_rectangle(c.0, x, y, w, h);
    cairo_clip(c.0);
    cairo_translate(c.0, x + (w - iw * zoom) / 2., y + (h - ih * zoom) / 2.);
    cairo_scale(c.0, zoom, zoom);
    gdk_cairo_set_source_pixbuf(c.0, i.image, 0., 0.);
    cairo_paint(c.0);
    cairo_restore(c.0);
}

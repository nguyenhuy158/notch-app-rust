use super::*;
use std::time::{Duration, Instant};

const SLOT: Int = 62;
const SLOT_COUNT: usize = 5;
const PREVIEW: Int = 42;
const MINI_PREVIEW: Int = 21;
const ALIGN_START: Int = 1;
const ALIGN_END: Int = 2;
const ART_SIZE: (Int, Int) = (96, 66);
const COMPACT_ART: (Int, Int) = (56, 38);
const CHEST_WIDTH: Int = 140;
const EFFECT: &str = "pixel-shelf-effect";
const OWNER: &str = "pixel-shelf-tile";
const BURST: Duration = Duration::from_millis(420);
const PLUS: Duration = Duration::from_millis(900);
const TICK_MS: UInt = 30;
const SHARD_GRID: Int = 5;
const YELLOW: u32 = 0xffe66d;
const BORDER: u32 = 0xe8e0ff;
const PINK: u32 = 0xff6eab;
const CYAN: u32 = 0x66dbff;
const CLOSED: [&str; 12] = [
    "................",
    "................",
    "................",
    "..222222222222..",
    ".23333333333332.",
    "2333333333333332",
    "2222222442222222",
    "2111111441111112",
    "2111111551111112",
    "2111111111111112",
    "2111111111111112",
    "2222222222222222",
];
const OPEN: [&str; 12] = [
    "..222222222222..",
    ".23333333333332.",
    ".26666666666662.",
    "..222222222222..",
    "....7..7...7....",
    "..777.7777.777..",
    "2777777777777772",
    "2222222442222222",
    "2111111441111112",
    "2111111551111112",
    "2111111111111112",
    "2222222222222222",
];
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_overlay_set_overlay_pass_through(w: Obj, c: Obj, pass: Int);
    fn gtk_widget_set_halign(w: Obj, align: Int);
    fn gtk_widget_set_margin_top(w: Obj, margin: Int);
    fn gtk_widget_set_sensitive(w: Obj, on: Int);
    fn gtk_event_controller_get_widget(c: Obj) -> Obj;
    fn gtk_widget_get_parent(w: Obj) -> Obj;
    fn gtk_widget_set_opacity(w: Obj, opacity: f64);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_label_set_line_wrap(w: Obj, on: Int);
    fn gtk_image_new_from_pixbuf(image: Obj) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_new_from_file_at_scale(
        path: Str,
        x: Int,
        y: Int,
        keep: Int,
        error: *mut Obj,
    ) -> Obj;
    fn gdk_pixbuf_scale_simple(image: Obj, x: Int, y: Int, interpolation: Int) -> Obj;
    fn gdk_pixbuf_get_width(image: Obj) -> Int;
    fn gdk_pixbuf_get_height(image: Obj) -> Int;
    fn gdk_pixbuf_get_pixels(image: Obj) -> *mut u8;
    fn gdk_pixbuf_get_rowstride(image: Obj) -> Int;
    fn gdk_pixbuf_get_n_channels(image: Obj) -> Int;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(cr: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_fill(cr: Obj);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(w: Obj) -> Obj;
}
pub(super) struct Chest {
    pub root: Obj,
    layout: Obj,
    canvas: Obj,
    title: Obj,
    hint: Obj,
    wide: Cell<bool>,
    targeted: Cell<bool>,
}
unsafe fn block(cr: Obj, col: u32, x: f64, y: f64, w: f64, h: f64, a: f64) {
    let chan = |s: u32| f64::from((col >> s) & 255) / 255.;
    cairo_set_source_rgba(cr, chan(16), chan(8), chan(0), a);
    cairo_rectangle(cr, x, y, w, h);
    cairo_fill(cr);
}
unsafe extern "C" fn chest_art(w: Obj, cr: Obj, _: Obj) -> Int {
    let targeted = ui().is_some_and(|u| u.files.chest.targeted.get());
    let rows = if targeted { &OPEN } else { &CLOSED };
    let width = gtk_widget_get_allocated_width(w);
    let height = gtk_widget_get_allocated_height(w);
    let cell = (width / 16).min(height / 12).max(1);
    let (left, top) = ((width - 16 * cell) / 2, (height - 12 * cell) / 2);
    for (y, row) in rows.iter().enumerate() {
        for (x, pixel) in row.bytes().enumerate() {
            let col = match pixel {
                b'1' => 0x9e6133,
                b'2' => 0x402112,
                b'3' => 0xc78045,
                b'4' | b'7' => YELLOW,
                b'5' => 0x0d0a1f,
                b'6' => 0x29140d,
                _ => continue,
            };
            block(
                cr,
                col,
                f64::from(left + x as Int * cell),
                f64::from(top + y as Int * cell),
                f64::from(cell),
                f64::from(cell),
                1.,
            );
        }
    }
    if targeted {
        for (x, y, color) in [
            (left, top + cell, YELLOW),
            (width - left - 6, top + 2 * cell, CYAN),
        ] {
            block(cr, color, x as f64, y as f64, 6., 2., 1.);
            block(cr, color, (x + 2) as f64, (y - 2) as f64, 2., 6., 1.);
        }
    }
    TRUE
}
impl Chest {
    pub(super) unsafe fn new() -> Self {
        let root = gtk_button_new();
        name(root, "pixel-chest");
        info(root, "Add files to the chest");
        signal!(root, "clicked", chooser);
        let layout = gtk_box_new(HORIZONTAL, 12);
        gtk_widget_set_halign(layout, ALIGN_CENTER);
        gtk_widget_set_valign(layout, ALIGN_CENTER);
        let canvas = gtk_drawing_area_new();
        signal!(canvas, "draw", chest_art);
        pack(layout, canvas, false);
        let text = gtk_box_new(VERTICAL, 3);
        let title = text_label("", "pixel-chest-title");
        let hint = text_label("Drag items out to use them elsewhere.", "pixel-hint");
        gtk_label_set_line_wrap(hint, TRUE);
        gtk_widget_set_valign(text, ALIGN_CENTER);
        pack(text, title, false);
        pack(text, hint, false);
        pack(layout, text, false);
        gtk_container_add(root, layout);
        Self {
            root,
            layout,
            canvas,
            title,
            hint,
            wide: Cell::new(true),
            targeted: Cell::new(false),
        }
    }
    pub(super) unsafe fn display(&self, active: bool, wide: bool) {
        gtk_widget_set_visible(self.root, active as Int);
        if !active {
            return;
        }
        self.wide.set(wide);
        gtk_box_set_child_packing(
            gtk_widget_get_parent(self.root),
            self.root,
            wide as Int,
            TRUE,
            0,
            GTK_PACK_START,
        );
        gtk_orientable_set_orientation(self.layout, if wide { HORIZONTAL } else { VERTICAL });
        gtk_box_set_spacing(self.layout, if wide { 18 } else { 3 });
        gtk_widget_set_visible(self.hint, wide as Int);
        let (w, h) = if wide { ART_SIZE } else { COMPACT_ART };
        gtk_widget_set_size_request(self.root, if wide { -1 } else { CHEST_WIDTH }, -1);
        gtk_widget_set_size_request(self.canvas, w, h);
        self.refresh();
    }
    pub(super) unsafe fn target(&self, on: bool) {
        if self.targeted.replace(on) != on {
            self.refresh();
        }
    }
    unsafe fn refresh(&self) {
        let title = if self.targeted.get() {
            "Drop it in the chest!"
        } else if self.wide.get() {
            "Drag items here to stash them"
        } else {
            "Drop here"
        };
        gtk_label_set_text(self.title, cs(title).as_ptr());
        gtk_widget_queue_draw(self.canvas);
    }
}
unsafe fn thumbnail(path: &Path) -> Option<Obj> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tiff"
    ) {
        return None;
    }
    let p = CString::new(path.as_os_str().as_bytes()).ok()?;
    let src =
        gdk_pixbuf_new_from_file_at_scale(p.as_ptr(), MINI_PREVIEW, MINI_PREVIEW, TRUE, null_mut());
    if src.is_null() {
        return None;
    }
    let (w, h) = (gdk_pixbuf_get_width(src), gdk_pixbuf_get_height(src));
    let stride = gdk_pixbuf_get_rowstride(src) as usize;
    let nc = gdk_pixbuf_get_n_channels(src) as usize;
    let pixels = gdk_pixbuf_get_pixels(src);
    for y in 0..h as usize {
        for x in 0..w as usize {
            for ch in 0..3 {
                let q = pixels.add(y * stride + x * nc + ch);
                *q = ((u16::from(*q) + 25) / 51 * 51) as u8;
            }
        }
    }
    const NEAREST: Int = 0;
    let big = gdk_pixbuf_scale_simple(src, w * 2, h * 2, NEAREST);
    g_object_unref(src);
    if big.is_null() {
        return None;
    }
    let image = gtk_image_new_from_pixbuf(big);
    g_object_unref(big);
    Some(image)
}
unsafe fn document(path: &Path) -> Obj {
    let ext: String = if path.is_dir() {
        "DIR".into()
    } else {
        path.extension()
            .map(|e| e.to_string_lossy().to_uppercase().chars().take(4).collect())
            .unwrap_or_else(|| "FILE".into())
    };
    let w = text_label(&ext, "pixel-doc");
    let tint = match ext.as_str() {
        "DIR" => "directory",
        "PDF" => "pdf",
        "MP3" | "OGG" | "WAV" | "M4A" | "FLAC" => "audio",
        "ZIP" | "GZ" | "TAR" | "7Z" | "XZ" => "archive",
        "TXT" | "MD" | "RS" | "C" | "PY" | "JSON" | "JS" | "CSS" | "HTML" => "text",
        _ => "other",
    };
    class(w, tint, true);
    gtk_label_set_xalign(w, 0.5);
    gtk_widget_set_size_request(w, 34, PREVIEW);
    w
}
struct Arrival {
    start: Instant,
    label: Obj,
}
unsafe extern "C" fn rise(ptr: Obj) -> Int {
    let a = &*ptr.cast::<Arrival>();
    let t = (a.start.elapsed().as_secs_f64() / PLUS.as_secs_f64()).min(1.);
    gtk_widget_set_margin_top(a.label, ((1. - t) * 14.).round() as Int);
    gtk_widget_set_opacity(a.label, (2. - 2. * t).min(1.));
    if t >= 1. {
        g_object_unref(a.label);
        drop(Box::from_raw(ptr.cast::<Arrival>()));
        FALSE
    } else {
        TRUE
    }
}
unsafe fn overlay(w: Obj, b: Obj, pass: bool) {
    gtk_overlay_add_overlay(w, b);
    gtk_overlay_set_overlay_pass_through(w, b, pass as Int);
}
unsafe extern "C" fn hover(c: Obj, _: f64, _: f64, _: Obj) {
    class(gtk_event_controller_get_widget(c), "hover", true);
}
unsafe extern "C" fn leave(c: Obj, _: Obj) {
    class(gtk_event_controller_get_widget(c), "hover", false);
}
pub(super) unsafe fn tile(path: &Path, b: Obj, remove: Obj, label: Obj, fresh: bool) -> Obj {
    let content = gtk_box_new(VERTICAL, 3);
    let clickable = gtk_overlay_new();
    gtk_widget_set_halign(clickable, ALIGN_CENTER);
    name(b, "pixel-slot");
    gtk_widget_set_size_request(b, SLOT, SLOT);
    let item = thumbnail(path).unwrap_or_else(|| document(path));
    gtk_widget_set_valign(item, ALIGN_CENTER);
    gtk_widget_set_halign(item, ALIGN_CENTER);
    gtk_container_add(b, item);
    gtk_container_add(clickable, b);
    let count = text_label("x1", "pixel-count");
    gtk_widget_set_halign(count, ALIGN_END);
    gtk_widget_set_valign(count, ALIGN_END);
    overlay(clickable, count, true);
    name(remove, "pixel-remove");
    gtk_widget_set_halign(remove, ALIGN_END);
    gtk_widget_set_valign(remove, ALIGN_START);
    overlay(clickable, remove, false);
    if fresh {
        let plus = text_label("+1 ITEM", "pixel-plus");
        gtk_widget_set_halign(plus, ALIGN_CENTER);
        gtk_widget_set_valign(plus, ALIGN_START);
        overlay(clickable, plus, true);
        let arrival = Box::new(Arrival {
            start: Instant::now(),
            label: g_object_ref(plus),
        });
        g_timeout_add(TICK_MS, rise, Box::into_raw(arrival).cast());
    }
    gtk_widget_set_valign(content, ALIGN_CENTER);
    const ELLIPSIZE_MIDDLE: Int = 2;
    gtk_label_set_max_width_chars(label, 9);
    gtk_label_set_ellipsize(label, ELLIPSIZE_MIDDLE);
    pack(content, clickable, false);
    pack(content, label, false);
    let wrapper = gtk_overlay_new();
    name(wrapper, "pixel-item");
    let pointer = gtk_event_controller_motion_new(wrapper);
    gtk_event_controller_set_propagation_phase(pointer, GTK_PHASE_CAPTURE);
    signal!(pointer, "enter", hover);
    signal!(pointer, "leave", leave);
    g_object_set_data_full(
        wrapper,
        cs("pixel-hover").as_ptr(),
        pointer,
        Some(g_object_unref),
    );
    gtk_widget_set_valign(wrapper, ALIGN_CENTER);
    gtk_container_add(wrapper, content);
    g_object_set_data_full(remove, cs(OWNER).as_ptr(), wrapper, None);
    wrapper
}
pub(super) unsafe fn placeholders(parent: Obj, n: usize) {
    for _ in n..SLOT_COUNT {
        let column = gtk_box_new(VERTICAL, 3);
        gtk_widget_set_valign(column, ALIGN_CENTER);
        let empty = gtk_label_new(null());
        name(empty, "pixel-empty-slot");
        gtk_widget_set_size_request(empty, SLOT, SLOT);
        pack(column, empty, false);
        pack(column, text_label(" ", "filename"), false);
        pack(parent, column, false);
        gtk_widget_show_all(column);
    }
}
struct Burst {
    start: Instant,
    canvas: Obj,
}
unsafe extern "C" fn drop_burst(ptr: Obj) {
    drop(Box::from_raw(ptr.cast::<Burst>()));
}
unsafe extern "C" fn shards(w: Obj, cr: Obj, _: Obj) -> Int {
    let ptr = g_object_get_data(w, cs(EFFECT).as_ptr()).cast::<Burst>();
    let Some(burst) = ptr.as_ref() else {
        return TRUE;
    };
    let t = (burst.start.elapsed().as_secs_f64() / BURST.as_secs_f64()).min(1.);
    let mid = f64::from(gtk_widget_get_allocated_width(w)) / 2.;
    let step = f64::from(SLOT / SHARD_GRID);
    for y in 0..SHARD_GRID {
        for x in 0..SHARD_GRID {
            let dx = f64::from(x - SHARD_GRID / 2);
            let dy = f64::from(y - SHARD_GRID / 2);
            let col = [BORDER, PINK, CYAN, YELLOW][(x * 3 + y) as usize % 4];
            let size = step * (1. - t);
            block(
                cr,
                col,
                mid + dx * step * (1. + t),
                f64::from(SLOT) / 2. + dy * step * (1. + t) + 35. * t * t - 17. * t,
                size,
                size,
                1. - t,
            );
        }
    }
    TRUE
}
unsafe extern "C" fn burst_tick(w: Obj) -> Int {
    let Some(b) = g_object_get_data(w, cs(EFFECT).as_ptr())
        .cast::<Burst>()
        .as_ref()
    else {
        g_object_unref(w);
        return FALSE;
    };
    if b.start.elapsed() < BURST {
        gtk_widget_queue_draw(b.canvas);
        TRUE
    } else {
        if let Some(u) = ui() {
            draw_files(u);
        }
        g_object_unref(w);
        FALSE
    }
}
pub(super) unsafe fn shatter(remove: Obj, u: &Ui) -> bool {
    let wrap = g_object_get_data(remove, cs(OWNER).as_ptr());
    if !u.files.visible.get() || wrap.is_null() {
        return false;
    }
    let children = gtk_container_get_children(wrap);
    if children.is_null() {
        return false;
    }
    gtk_widget_set_opacity((*children).data, 0.);
    g_list_free(children);
    gtk_widget_set_sensitive(wrap, FALSE);
    let canvas = gtk_drawing_area_new();
    overlay(wrap, canvas, true);
    gtk_widget_show(canvas);
    let data = Box::new(Burst {
        start: Instant::now(),
        canvas,
    });
    g_object_set_data_full(
        canvas,
        cs(EFFECT).as_ptr(),
        Box::into_raw(data).cast(),
        Some(drop_burst),
    );
    signal!(canvas, "draw", shards);
    g_timeout_add(TICK_MS, burst_tick, g_object_ref(canvas));
    true
}

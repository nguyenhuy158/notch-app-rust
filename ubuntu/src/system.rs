mod metrics;
use crate::{cancel, gtk::*, icon, language, name, pack};
use metrics::{History, Metric};
use std::{
    cell::{Cell, RefCell},
    f64::consts::{FRAC_PI_2, TAU},
    ptr::{null, null_mut},
};

pub(super) const OPEN_SYSTEM: (i32, i32) = (590, 176);
const INTERVAL_MS: u32 = 1500;
const DISK_TICKS: u32 = 10;
const RING: Int = 40;
const SEGMENTS: u32 = 30;
const TILE_GAP: Int = 8;
const METER_COUNT: usize = 6;
const COLUMNS: usize = 3;
const MEMORY_CHIP: &str = "memory-chip";
const THERMOMETER: &str = "thermometer";
const OUTER_INSET: f64 = 1.;
const INNER_INSET: f64 = 5.;
const DIM_ALPHA: f64 = 0.22;
const SEGMENT_WIDTH: f64 = 2.;
const CENTER_ICON_SIZE: Int = 16;
const SYSTEM_METERS: [(&str, &str, [f64; 3]); METER_COUNT] = [
    ("CPU", "computer-symbolic", [0.32, 0.85, 0.62]),
    ("Memory", MEMORY_CHIP, [0.42, 0.65, 1.]),
    ("Battery", "battery-symbolic", [0.68, 0.88, 0.32]),
    ("Network", "network-wired-symbolic", [0.32, 0.80, 0.95]),
    ("Disk", "drive-harddisk-symbolic", [0.70, 0.60, 1.]),
    ("Temperature", THERMOMETER, [1., 0.55, 0.35]),
];
struct Tile {
    symbol: &'static str,
    widget: Obj,
    ring: Obj,
    value: Obj,
    detail: Obj,
    last_detail: RefCell<String>,
    fraction: Cell<f64>,
    color: [f64; 3],
}
pub struct Panel {
    pub widget: Obj,
    tiles: [Tile; METER_COUNT],
    timer: Cell<UInt>,
    tick: Cell<UInt>,
    history: RefCell<History>,
}
thread_local! {static PANEL:Cell<*const Panel>=const{Cell::new(null())};}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_grid_new() -> Obj;
    fn gtk_grid_set_column_homogeneous(w: Obj, b: Int);
    fn gtk_grid_set_row_homogeneous(w: Obj, b: Int);
    fn gtk_grid_attach(w: Obj, c: Obj, x: Int, y: Int, width: Int, height: Int);
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_overlay_new() -> Obj;
    fn gtk_overlay_add_overlay(w: Obj, c: Obj);
    fn gtk_widget_queue_draw(w: Obj);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgba(c: Obj, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_line_width(c: Obj, w: f64);
    fn cairo_move_to(c: Obj, x: f64, y: f64);
    fn cairo_line_to(c: Obj, x: f64, y: f64);
    fn cairo_stroke(c: Obj);
    fn cairo_rectangle(c: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_arc(c: Obj, x: f64, y: f64, r: f64, from: f64, to: f64);
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_file_query_filesystem_info(
        file: Obj,
        attributes: Str,
        cancel: Obj,
        error: *mut Obj,
    ) -> Obj;
    fn g_file_info_has_attribute(info: Obj, key: Str) -> Int;
    fn g_file_info_get_attribute_uint64(info: Obj, key: Str) -> u64;
}
unsafe fn filesystem() -> Metric {
    let file = g_file_new_for_path(cs("/").as_ptr());
    let data = g_file_query_filesystem_info(
        file,
        cs("filesystem::size,filesystem::free").as_ptr(),
        null_mut(),
        null_mut(),
    );
    g_object_unref(file);
    if data.is_null() {
        return Metric::missing("Unavailable");
    }
    let attr = |key: &str| {
        let name = cs(key);
        (g_file_info_has_attribute(data, name.as_ptr()) != FALSE)
            .then(|| g_file_info_get_attribute_uint64(data, name.as_ptr()))
    };
    let metric = match (attr("filesystem::size"), attr("filesystem::free")) {
        (Some(total), Some(free)) => metrics::disk(total, free),
        _ => Metric::missing("Unavailable"),
    };
    g_object_unref(data);
    metric
}
unsafe extern "C" fn draw(w: Obj, cr: Obj, _: Obj) -> Int {
    let Some(p) = PANEL.get().as_ref() else {
        return FALSE;
    };
    let Some(tile) = p.tiles.iter().find(|t| t.ring == w) else {
        return FALSE;
    };
    let x = f64::from(gtk_widget_get_allocated_width(w)) / 2.;
    let y = f64::from(gtk_widget_get_allocated_height(w)) / 2.;
    let radius = f64::from(RING) / 2.;
    let lit = (tile.fraction.get() * f64::from(SEGMENTS)).round() as u32;
    let [r, g, b] = tile.color;
    cairo_set_line_width(cr, SEGMENT_WIDTH);
    for i in 0..SEGMENTS {
        let angle = TAU * f64::from(i) / f64::from(SEGMENTS) - FRAC_PI_2;
        let (sin, cos) = angle.sin_cos();
        cairo_set_source_rgba(cr, r, g, b, if i < lit { 1. } else { DIM_ALPHA });
        cairo_move_to(
            cr,
            x + (radius - INNER_INSET) * cos,
            y + (radius - INNER_INSET) * sin,
        );
        cairo_line_to(
            cr,
            x + (radius - OUTER_INSET) * cos,
            y + (radius - OUTER_INSET) * sin,
        );
        cairo_stroke(cr);
    }
    cairo_set_source_rgba(cr, 1., 1., 1., 0.94);
    if tile.symbol == MEMORY_CHIP {
        let half_width = 7.;
        let half_height = 4.;
        cairo_rectangle(
            cr,
            x - half_width,
            y - half_height,
            half_width * 2.,
            half_height * 2.,
        );
        for offset in [-4., 0., 4.] {
            cairo_move_to(cr, x + offset, y + half_height);
            cairo_line_to(cr, x + offset, y + half_height + 2.);
        }
        cairo_stroke(cr);
    } else if tile.symbol == THERMOMETER {
        let bulb_radius = 3.;
        cairo_arc(cr, x, y + bulb_radius, bulb_radius, 0., TAU);
        cairo_move_to(cr, x, y);
        cairo_line_to(cr, x, y - 7.);
        cairo_stroke(cr);
    }
    FALSE
}
unsafe fn label(parent: Obj, text: &str, style: &str) -> Obj {
    let w = gtk_label_new(cs(text).as_ptr());
    gtk_label_set_xalign(w, 0.);
    name(w, style);
    pack(parent, w, false);
    w
}
impl Tile {
    unsafe fn new(title: &'static str, symbol: &'static str, color: [f64; 3]) -> Self {
        let widget = gtk_box_new(HORIZONTAL, TILE_GAP);
        let overlay = gtk_overlay_new();
        let ring = gtk_drawing_area_new();
        gtk_widget_set_size_request(ring, RING, RING);
        gtk_container_add(overlay, ring);
        if symbol != MEMORY_CHIP && symbol != THERMOMETER {
            gtk_overlay_add_overlay(overlay, icon(symbol, CENTER_ICON_SIZE));
        }
        signal!(ring, "draw", draw);
        pack(widget, overlay, false);
        let text = gtk_box_new(VERTICAL, 0);
        language::label(label(text, title, "system-title"), title);
        let value = label(text, "—", "system-value");
        let detail = label(text, "", "system-detail");
        pack(widget, text, true);
        Self {
            symbol,
            widget,
            ring,
            value,
            detail,
            last_detail: RefCell::default(),
            color,
            fraction: Cell::new(0.),
        }
    }
    unsafe fn refresh_detail(&self) {
        let raw = self.last_detail.borrow();
        let detail = ["logical cores", "GiB free"]
            .iter()
            .find_map(|suffix| {
                raw.strip_suffix(suffix)
                    .map(|value| format!("{value}{}", language::text(suffix)))
            })
            .unwrap_or_else(|| language::text(&raw).to_string());
        gtk_label_set_text(self.detail, cs(&detail).as_ptr());
    }
    unsafe fn set(&self, metric: Metric) {
        gtk_label_set_text(self.value, cs(&metric.0).as_ptr());
        self.last_detail.replace(metric.1);
        self.refresh_detail();
        self.fraction.set(metric.2);
        gtk_widget_queue_draw(self.ring);
    }
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    if let Some(p) = PANEL.get().as_ref() {
        p.sample();
        TRUE
    } else {
        FALSE
    }
}
impl Panel {
    pub unsafe fn new() -> &'static Self {
        let widget = gtk_grid_new();
        name(widget, "system");
        language::tooltip(widget, "System metrics");
        gtk_grid_set_row_homogeneous(widget, TRUE);
        gtk_grid_set_column_homogeneous(widget, TRUE);
        let tiles = SYSTEM_METERS.map(|(title, symbol, color)| Tile::new(title, symbol, color));
        for (i, t) in tiles.iter().enumerate() {
            gtk_grid_attach(
                widget,
                t.widget,
                (i % COLUMNS) as Int,
                (i / COLUMNS) as Int,
                1,
                1,
            );
        }
        let panel = Box::leak(Box::new(Panel {
            widget,
            tiles,
            timer: Cell::new(0),
            tick: Cell::new(0),
            history: RefCell::default(),
        }));
        PANEL.set(panel);
        panel
    }
    pub(crate) unsafe fn language_changed(&self) {
        if self.timer.get() != 0 {
            for tile in &self.tiles {
                tile.refresh_detail();
            }
        }
    }
    pub unsafe fn display(&self, on: bool) {
        gtk_widget_set_visible(self.widget, on as Int);
        if on && self.timer.get() == 0 {
            self.tick.set(0);
            self.sample();
            self.timer.set(g_timeout_add(INTERVAL_MS, tick, null_mut()));
        } else if !on {
            cancel(&self.timer);
            self.history.replace(History::default());
        }
    }
    unsafe fn sample(&self) {
        let [cpu, memory, network] = self.history.borrow_mut().collect();
        let [processor, ram, battery, link, disk, temperature] = &self.tiles;
        processor.set(cpu);
        ram.set(memory);
        link.set(network);
        battery.set(metrics::power());
        temperature.set(metrics::temperature());
        if self.tick.get() == 0 {
            disk.set(filesystem())
        }
        self.tick.set((self.tick.get() + 1) % DISK_TICKS);
    }
}

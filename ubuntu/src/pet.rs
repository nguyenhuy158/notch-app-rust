use crate::{
    gtk::*, language, media, opening::save_choice, primary_monitor, shelf::state_file, ui,
};
use std::{
    cell::Cell,
    fs,
    ptr::null_mut,
    time::{Duration, Instant},
};

const ENABLED: &str = "notch/desktop-cat";
const COAT: &str = "notch/cat-coat";
const SIZE: &str = "notch/cat-size";
const POSITION: &str = "notch/cat-position";
const ON: &str = "on";
const OFF: &str = "off";
const TITLE: &str = "Notch Desktop Pet";
const BASE: (i32, i32) = (360, 320);
const PERCENT: i32 = 100;
const SIZES: [(&str, i32); 4] = [("75%", 75), ("100%", 100), ("125%", 125), ("150%", 150)];
const MARGINS: (i32, i32) = (24, 18);
const FRAMES: i32 = 5;
const TICK_MS: u32 = 250;
const TOUCH: Duration = Duration::from_millis(420);
const NAP: Duration = Duration::from_secs(45);
const BUTTON_EVENTS: Int = (1 << 8) | (1 << 9) | (1 << 2);
const PRIMARY_BUTTON: UInt = 1;
const COMPOSITE_SOURCE: Int = 1;
const INTERPOLATE_BILINEAR: Int = 2;
macro_rules! coat {
    ($file:literal,$name:literal) => {
        (
            $file,
            $name,
            include_bytes!(concat!("../../Resources/DesktopPet/Frames/", $file, ".png")).as_slice(),
        )
    };
}
const COATS: [(&str, &str, &[u8]); 8] = [
    coat!("Classic-Black", "Classic Black"),
    coat!("Ca-Phe-Sua", "Cà phê sữa"),
    coat!("Bac-Xiu", "Bạc xỉu"),
    coat!("Matcha", "Matcha"),
    coat!("Khoai-Mon", "Khoai môn"),
    coat!("Tra-Sua", "Trà sữa"),
    coat!("Me-Den", "Mè đen"),
    coat!("Tam-The", "Tam thể"),
];
#[derive(Clone, Copy, PartialEq)]
#[repr(i32)]
enum Pose {
    Idle,
    Typing,
    Dancing,
    Carried,
    Asleep,
}
thread_local! {
    static WINDOW:Cell<Obj> = const{Cell::new(null_mut())};
    static SHEET:Cell<Obj> = const{Cell::new(null_mut())};
    static SURFACE:Cell<Obj> = const{Cell::new(null_mut())};
    static POSE:Cell<Option<Pose>> = const{Cell::new(None)};
    static LAST:Cell<Instant> = Cell::new(Instant::now());
    static TIMER:Cell<UInt> = const{Cell::new(0)};
    static DRAG:Cell<Option<(Int,Int)>> = const{Cell::new(None)};
    static COAT_INDEX:Cell<usize> = const{Cell::new(0)};
    static SIZE_INDEX:Cell<usize> = const{Cell::new(1)};
    static DIMENSIONS:Cell<(Int,Int)> = const{Cell::new(BASE)};
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_menu_new() -> Obj;
    fn gtk_menu_item_new_with_label(label: Str) -> Obj;
    fn gtk_menu_item_set_submenu(item: Obj, menu: Obj);
    fn gtk_menu_shell_append(menu: Obj, item: Obj);
    fn gtk_check_menu_item_new_with_label(label: Str) -> Obj;
    fn gtk_radio_menu_item_new_with_label_from_widget(group: Obj, label: Str) -> Obj;
    fn gtk_check_menu_item_set_active(item: Obj, on: Int);
    fn gtk_check_menu_item_get_active(item: Obj) -> Int;
    fn gtk_window_get_application(w: Obj) -> Obj;
    fn gtk_window_set_accept_focus(w: Obj, on: Int);
    fn gtk_window_set_focus_on_map(w: Obj, on: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_set_app_paintable(w: Obj, on: Int);
    fn gtk_widget_input_shape_combine_region(w: Obj, region: Obj);
    fn gtk_widget_shape_combine_region(w: Obj, region: Obj);
    fn gtk_widget_realize(w: Obj);
    fn gtk_widget_is_composited(w: Obj) -> Int;
    fn gtk_widget_add_events(w: Obj, mask: Int);
    fn gtk_window_begin_move_drag(w: Obj, button: Int, x: Int, y: Int, time: UInt);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_event_get_root_coords(event: Obj, x: *mut f64, y: *mut f64) -> Int;
    fn gdk_event_get_button(event: Obj, button: *mut UInt) -> Int;
    fn gdk_event_get_time(event: Obj) -> UInt;
    fn gdk_cairo_surface_create_from_pixbuf(p: Obj, scale: Int, w: Obj) -> Obj;
    fn gdk_cairo_region_create_from_surface(s: Obj) -> Obj;
    fn gdk_window_get_device_position(
        window: Obj,
        device: Obj,
        x: *mut Int,
        y: *mut Int,
        mask: *mut UInt,
    ) -> Obj;
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_new_subpixbuf(p: Obj, x: Int, y: Int, w: Int, h: Int) -> Obj;
    fn gdk_pixbuf_scale_simple(p: Obj, w: Int, h: Int, filter: Int) -> Obj;
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_surface(cr: Obj, s: Obj, x: f64, y: f64);
    fn cairo_set_operator(cr: Obj, op: Int);
    fn cairo_paint(cr: Obj);
    fn cairo_region_destroy(region: Obj);
    fn cairo_surface_destroy(s: Obj);
}
fn read(key: &str) -> String {
    state_file(key)
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .unwrap_or_default()
}
pub(crate) fn visible() -> bool {
    !WINDOW.get().is_null()
}
unsafe fn append(menu: Obj, item: Obj, title: &'static str) {
    language::menu(item, title);
    gtk_menu_shell_append(menu, item);
    gtk_widget_show(item);
}
unsafe fn submenu(menu: Obj, title: &'static str) -> Obj {
    let entry = gtk_menu_item_new_with_label(cs(title).as_ptr());
    let sub = gtk_menu_new();
    gtk_menu_item_set_submenu(entry, sub);
    append(menu, entry, title);
    sub
}
unsafe fn radios(
    menu: Obj,
    titles: impl Iterator<Item = &'static str>,
    selected: usize,
    callback: Callback,
) {
    let mut group = null_mut();
    for (i, title) in titles.enumerate() {
        let row = gtk_radio_menu_item_new_with_label_from_widget(group, cs(title).as_ptr());
        group = row;
        append(menu, row, title);
        gtk_check_menu_item_set_active(row, (i == selected) as Int);
        g_signal_connect_data(
            row,
            cs("toggled").as_ptr(),
            Some(callback),
            i as Obj,
            None,
            0,
        );
    }
}
pub(crate) unsafe fn settings() -> Obj {
    let item = gtk_menu_item_new_with_label(cs("Desktop pet").as_ptr());
    language::menu(item, "Desktop pet");
    let menu = gtk_menu_new();
    gtk_menu_item_set_submenu(item, menu);
    let enabled = gtk_check_menu_item_new_with_label(cs("Show desktop cat").as_ptr());
    append(menu, enabled, "Show desktop cat");
    gtk_check_menu_item_set_active(enabled, (read(ENABLED) == ON) as Int);
    signal!(enabled, "toggled", toggle);
    let coat = read(COAT);
    COAT_INDEX.set(COATS.iter().position(|c| c.0 == coat).unwrap_or_default());
    let size = read(SIZE);
    SIZE_INDEX.set(SIZES.iter().position(|s| s.0 == size).unwrap_or(1));
    radios(
        submenu(menu, "Coat"),
        COATS.iter().map(|c| c.1),
        COAT_INDEX.get(),
        std::mem::transmute::<*const (), Callback>(choose_coat as *const ()),
    );
    radios(
        submenu(menu, "Cat size"),
        SIZES.iter().map(|s| s.0),
        SIZE_INDEX.get(),
        std::mem::transmute::<*const (), Callback>(choose_size as *const ()),
    );
    item
}
unsafe extern "C" fn choose_coat(row: Obj, index: Obj) {
    let i = index as usize;
    if gtk_check_menu_item_get_active(row) != FALSE && save_choice(COAT, COATS[i].0) {
        COAT_INDEX.set(i);
        if visible() {
            load_sheet();
            refresh();
        }
    }
}
unsafe extern "C" fn choose_size(row: Obj, index: Obj) {
    let i = index as usize;
    if gtk_check_menu_item_get_active(row) != FALSE && save_choice(SIZE, SIZES[i].0) {
        SIZE_INDEX.set(i);
        if visible() {
            place();
            refresh();
        }
    }
}
unsafe extern "C" fn toggle(row: Obj, _: Obj) {
    let on = gtk_check_menu_item_get_active(row) != FALSE;
    if save_choice(ENABLED, if on { ON } else { OFF }) {
        if on {
            show()
        } else {
            close()
        }
    }
}
pub(crate) unsafe fn restore() {
    if read(ENABLED) == ON {
        show()
    }
}
fn geometry(area: Rectangle, size: i32, pos: Option<(Int, Int)>) -> Rectangle {
    let scale = (size as f64 / PERCENT as f64)
        .min((area.width - MARGINS.0).max(1) as f64 / BASE.0 as f64)
        .min((area.height - MARGINS.1).max(1) as f64 / BASE.1 as f64);
    let width = (BASE.0 as f64 * scale).round().max(1.) as Int;
    let height = (BASE.1 as f64 * scale).round().max(1.) as Int;
    let right = area.x + (area.width - width).max(0);
    let bottom = area.y + (area.height - height).max(0);
    let (x, y) = pos.unwrap_or((right - MARGINS.0, bottom - MARGINS.1));
    Rectangle {
        x: x.clamp(area.x, right),
        y: y.clamp(area.y, bottom),
        width,
        height,
    }
}
unsafe fn place() {
    let window = WINDOW.get();
    let Some(main) = ui() else { return };
    let saved = read(POSITION);
    let point = saved
        .split_once(' ')
        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
    let display = gtk_widget_get_display(main.window);
    let monitor = point
        .map(|(x, y)| gdk_display_get_monitor_at_point(display, x, y))
        .filter(|m| !m.is_null())
        .or_else(|| primary_monitor(main.window));
    let Some(mon) = monitor else { return };
    let mut area = Rectangle::default();
    gdk_monitor_get_workarea(mon, &mut area);
    let r = geometry(area, SIZES[SIZE_INDEX.get()].1, point);
    DIMENSIONS.set((r.width, r.height));
    gtk_widget_set_size_request(window, r.width, r.height);
    gtk_window_resize(window, r.width, r.height);
    gtk_window_move(window, r.x, r.y);
    POSE.set(None);
}
unsafe fn load_sheet() {
    let new = media::artwork(COATS[COAT_INDEX.get()].2, BASE.0 * FRAMES, BASE.1);
    let old = SHEET.replace(new);
    if !old.is_null() {
        g_object_unref(old)
    }
    POSE.set(None);
}
unsafe fn refresh() {
    let w = WINDOW.get();
    let sheet = SHEET.get();
    if w.is_null() || sheet.is_null() {
        return;
    }
    let idle = LAST.get().elapsed();
    let pose = if DRAG.get().is_some() {
        Pose::Carried
    } else if idle < TOUCH {
        Pose::Typing
    } else if media::pet_playing() {
        Pose::Dancing
    } else if idle >= NAP {
        Pose::Asleep
    } else {
        Pose::Idle
    };
    if POSE.replace(Some(pose)) == Some(pose) {
        return;
    }
    let frame = gdk_pixbuf_new_subpixbuf(sheet, (pose as Int) * BASE.0, 0, BASE.0, BASE.1);
    let (width, height) = DIMENSIONS.get();
    let scaled = gdk_pixbuf_scale_simple(frame, width, height, INTERPOLATE_BILINEAR);
    g_object_unref(frame);
    if scaled.is_null() {
        return;
    }
    let surface = gdk_cairo_surface_create_from_pixbuf(scaled, 1, null_mut());
    g_object_unref(scaled);
    if surface.is_null() {
        return;
    }
    let old = SURFACE.replace(surface);
    if !old.is_null() {
        cairo_surface_destroy(old)
    }
    let region = gdk_cairo_region_create_from_surface(surface);
    gtk_widget_input_shape_combine_region(w, region);
    if gtk_widget_is_composited(w) == FALSE {
        gtk_widget_shape_combine_region(w, region)
    }
    cairo_region_destroy(region);
    gtk_widget_queue_draw(w);
}
unsafe extern "C" fn draw(_: Obj, cr: Obj, _: Obj) -> Int {
    let surface = SURFACE.get();
    if !surface.is_null() {
        cairo_set_operator(cr, COMPOSITE_SOURCE);
        cairo_set_source_surface(cr, surface, 0., 0.);
        cairo_paint(cr);
    }
    TRUE
}
unsafe extern "C" fn press(w: Obj, event: Obj, _: Obj) -> Int {
    let mut button = 0;
    gdk_event_get_button(event, &mut button);
    if button != PRIMARY_BUTTON {
        return FALSE;
    }
    let (mut x, mut y) = (0., 0.);
    gdk_event_get_root_coords(event, &mut x, &mut y);
    LAST.set(Instant::now());
    DRAG.set(Some((x as Int, y as Int)));
    refresh();
    gtk_window_begin_move_drag(
        w,
        button as Int,
        x as Int,
        y as Int,
        gdk_event_get_time(event),
    );
    TRUE
}
unsafe extern "C" fn motion(_: Obj, _: Obj, _: Obj) -> Int {
    LAST.set(Instant::now());
    refresh();
    FALSE
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let w = WINDOW.get();
    if w.is_null() {
        return FALSE;
    }
    if DRAG.get().is_some() {
        let device = gdk_seat_get_pointer(gdk_display_get_default_seat(gtk_widget_get_display(w)));
        let mut mask = 0;
        gdk_window_get_device_position(
            gtk_widget_get_window(w),
            device,
            null_mut(),
            null_mut(),
            &mut mask,
        );
        if mask & PRIMARY_BUTTON_MASK as UInt == 0 {
            DRAG.set(None);
            let (mut x, mut y) = (0, 0);
            gtk_window_get_position(w, &mut x, &mut y);
            if crate::x11_monitor(w).is_some() {
                save_choice(POSITION, &format!("{x} {y}"));
            }
            LAST.set(Instant::now());
        }
    }
    refresh();
    TRUE
}
unsafe fn show() {
    if visible() {
        return;
    }
    let Some(u) = ui() else { return };
    let w = gtk_application_window_new(gtk_window_get_application(u.window));
    gtk_window_set_title(w, cs(TITLE).as_ptr());
    gtk_window_set_decorated(w, FALSE);
    gtk_window_set_focus_on_map(w, FALSE);
    gtk_window_set_accept_focus(w, FALSE);
    gtk_window_set_skip_taskbar_hint(w, TRUE);
    gtk_window_set_skip_pager_hint(w, TRUE);
    gtk_window_set_keep_above(w, TRUE);
    gtk_window_stick(w);
    let visual = gdk_screen_get_rgba_visual(gtk_widget_get_screen(w));
    if !visual.is_null() {
        gtk_widget_set_visual(w, visual)
    }
    gtk_widget_set_app_paintable(w, TRUE);
    gtk_widget_add_events(w, BUTTON_EVENTS);
    signal!(w, "draw", draw);
    signal!(w, "button-press-event", press);
    signal!(w, "motion-notify-event", motion);
    signal!(w, "destroy", destroyed);
    WINDOW.set(w);
    place();
    load_sheet();
    gtk_widget_realize(w);
    refresh();
    gtk_widget_show(w);
    TIMER.set(g_timeout_add(TICK_MS, tick, null_mut()));
    media::pet_visibility_changed();
}
unsafe fn close() {
    let w = WINDOW.get();
    if !w.is_null() {
        gtk_widget_destroy(w);
    }
}
unsafe extern "C" fn destroyed(_: Obj, _: Obj) {
    WINDOW.set(null_mut());
    DRAG.set(None);
    POSE.set(None);
    let timer = TIMER.replace(0);
    if timer != 0 {
        g_source_remove(timer);
    }
    let image = SHEET.replace(null_mut());
    if !image.is_null() {
        g_object_unref(image);
    }
    let s = SURFACE.replace(null_mut());
    if !s.is_null() {
        cairo_surface_destroy(s);
    }
    media::pet_visibility_changed();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cat_fits_work_area_and_restores_inside_monitor() {
        let a = Rectangle {
            x: -1000,
            y: 30,
            width: 1000,
            height: 600,
        };
        let r = geometry(a, 100, None);
        assert_eq!((r.x, r.y, r.width, r.height), (-384, 292, 360, 320));
        let r = geometry(a, 150, Some((800, -30)));
        assert_eq!((r.x, r.y), (-540, 30));
        let r = geometry(
            Rectangle {
                x: 0,
                y: 0,
                width: 300,
                height: 180,
            },
            150,
            None,
        );
        assert!(r.width <= 300 && r.height <= 180 && r.x >= 0 && r.y >= 0);
    }
}

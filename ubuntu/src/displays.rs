use crate::{
    fullscreen, gtk::*, media, name, opening, primary_monitor, publish_placement, set_open, shape,
    ui, x11_monitor, Ui, CLOSED, INT32_TYPE,
};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
};

const SLOT_TITLE: &str = "Notch Display ";
const SELECT: &str = "display-select";
const FULL: &str = "display-slot-fullscreen";
const MODE: &str = "all:";
const PIN: &str = "all-pinned:";
const PADDING: Int = 8;
const UNSET: Int = -1;
const SLOT_HIDDEN: &[u8] = b"notch-display-hidden\0";

#[derive(Clone, Copy)]
struct Slot {
    index: Int,
    monitor: Obj,
    window: Obj,
    canvas: Obj,
    button: Obj,
}

thread_local! {
    static SLOTS: RefCell<Vec<Slot>> = const { RefCell::new(Vec::new()) };
    static WINGS: Cell<Obj> = const { Cell::new(null_mut()) };
    static SOURCE: Cell<Obj> = const { Cell::new(null_mut()) };
    static MAIN_CANVAS: Cell<Obj> = const { Cell::new(null_mut()) };
    static ACTIVE: Cell<Int> = const { Cell::new(UNSET) };
}

extern "C" {
    fn gdk_display_get_n_monitors(d: Obj) -> Int;
    fn gtk_offscreen_window_new() -> Obj;
    fn gtk_offscreen_window_get_surface(w: Obj) -> Obj;
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_reparent(w: Obj, p: Obj);
    fn gtk_widget_queue_draw(w: Obj);
    fn g_object_ref(object: Obj) -> Obj;
    fn gtk_window_set_accept_focus(w: Obj, b: Int);
    fn gtk_widget_set_opacity(w: Obj, opacity: f64);
    fn cairo_set_source_surface(cr: Obj, s: Obj, x: f64, y: f64);
    fn cairo_paint(cr: Obj);
}

pub(super) fn remember(w: Obj) {
    WINGS.set(w)
}
pub(super) fn all(u: &Ui) -> bool {
    u.opening.display.get() == opening::Display::All
}
pub(super) fn multiple() -> bool {
    !SOURCE.get().is_null()
}
pub(super) fn placement(u: &Ui) -> String {
    format!(
        "{}{}",
        if u.expanded.get() { PIN } else { MODE },
        ACTIVE.get()
    )
}
fn slots() -> Vec<Slot> {
    SLOTS.with_borrow(Clone::clone)
}

unsafe fn index_for(u: &Ui, m: Obj) -> Option<Int> {
    let d = gtk_widget_get_display(u.window);
    (0..gdk_display_get_n_monitors(d)).find(|&i| gdk_display_get_monitor(d, i) == m)
}
pub(super) unsafe fn follow(u: &Ui) {
    if all(u) {
        if let Some(i) = x11_monitor(u.window).and_then(|m| index_for(u, m)) {
            select(u, i)
        }
    }
}
unsafe fn select(u: &Ui, i: Int) {
    let d = gtk_widget_get_display(u.window);
    if !all(u)
        || u.expanded.get()
        || !(0..gdk_display_get_n_monitors(d)).contains(&i)
        || ACTIVE.replace(i) == i
    {
        return;
    }
    let m = gdk_display_get_monitor(d, i);
    let mut r = Rectangle::default();
    gdk_monitor_get_geometry(m, &mut r);
    u.display_anchor
        .set(Some((r.x + r.width / 2, r.y + r.height / 2)));
    publish_placement(u);
    crate::adjust_x(u);
    fullscreen::refresh();
    resize(u);
}
unsafe extern "C" fn chosen(_: Obj, value: Obj, _: Obj) {
    if let Some(u) = ui() {
        select(u, g_variant_get_int32(value))
    }
}
unsafe extern "C" fn visibility(_: Obj, value: Obj, _: Obj) {
    let encoded = g_variant_get_int32(value);
    let on = encoded < 0;
    let Some(index) = encoded.checked_abs().and_then(|n| n.checked_sub(1)) else {
        return;
    };
    if let Some(s) = slots().iter().find(|s| s.index == index) {
        conceal(*s, on)
    }
}
pub(super) unsafe fn register(app: Obj) {
    for (name, callback) in [
        (SELECT, chosen as unsafe extern "C" fn(Obj, Obj, Obj)),
        (FULL, visibility),
    ] {
        let a = g_simple_action_new(cs(name).as_ptr(), INT32_TYPE.as_ptr());
        signal!(a, "activate", callback);
        g_action_map_add_action(app, a);
        g_object_unref(a);
    }
}
unsafe extern "C" fn render(_: Obj, cr: Obj, _: Obj) -> Int {
    let src = SOURCE.get();
    if !src.is_null() {
        let surface = gtk_offscreen_window_get_surface(src);
        if !surface.is_null() {
            cairo_set_source_surface(cr, surface, 0., 0.);
            cairo_paint(cr);
        }
    }
    FALSE
}
unsafe extern "C" fn damage(_: Obj, _: Obj, _: Obj) -> Int {
    let canvas = MAIN_CANVAS.get();
    if !canvas.is_null() {
        gtk_widget_queue_draw(canvas)
    }
    for s in slots() {
        gtk_widget_queue_draw(s.canvas)
    }
    FALSE
}
unsafe fn canvas() -> Obj {
    let w = gtk_drawing_area_new();
    signal!(w, "draw", render);
    w
}
unsafe fn slot(u: &Ui, index: Int, monitor: Obj) -> Slot {
    let window = gtk_application_window_new(u.app);
    let button = gtk_button_new();
    let canvas = canvas();
    gtk_window_set_title(window, cs(&format!("{SLOT_TITLE}{index}")).as_ptr());
    gtk_window_set_decorated(window, FALSE);
    gtk_window_set_resizable(window, FALSE);
    gtk_window_set_keep_above(window, TRUE);
    gtk_window_set_skip_pager_hint(window, TRUE);
    gtk_window_set_skip_taskbar_hint(window, TRUE);
    gtk_window_set_accept_focus(window, FALSE);
    gtk_window_set_type_hint(
        window,
        if x11_monitor(u.window).is_some() {
            DOCK
        } else {
            UTILITY
        },
    );
    gtk_window_stick(window);
    let visual = gdk_screen_get_rgba_visual(gtk_widget_get_screen(window));
    if !visual.is_null() {
        gtk_widget_set_visual(window, visual)
    }
    name(window, "notch-window");
    let root = gtk_box_new(VERTICAL, 0);
    name(root, "notch");
    signal!(root, "draw", shape::draw);
    name(button, "handle");
    gtk_container_add(button, canvas);
    crate::pack(root, button, true);
    gtk_container_add(window, root);
    signal!(button, "clicked", clicked);
    gtk_widget_show_all(root);
    Slot {
        index,
        monitor: g_object_ref(monitor),
        window,
        canvas,
        button,
    }
}
unsafe extern "C" fn clicked(b: Obj, _: Obj) {
    if let Some(u) = ui() {
        if let Some(s) = slots().iter().find(|s| s.button == b) {
            if !u.expanded.get() {
                select(u, s.index);
                set_open(u, true)
            }
        }
    }
}
pub(super) unsafe fn resize(u: &Ui) {
    if !multiple() {
        return;
    }
    let width = media::wings::collapsed_width(CLOSED.1);
    gtk_widget_set_size_request(SOURCE.get(), width - PADDING * 2, CLOSED.1);
    let x11 = x11_monitor(u.window).is_some();
    for s in slots() {
        let mut area = Rectangle::default();
        gdk_monitor_get_geometry(s.monitor, &mut area);
        gtk_widget_set_size_request(s.window, width, CLOSED.1);
        gtk_window_resize(s.window, width, CLOSED.1);
        if x11 {
            let (x, y) = crate::centered(area, width);
            gtk_window_move(s.window, x, y);
        }
        gtk_widget_set_visible(s.window, (s.index != ACTIVE.get()) as Int);
        if x11 {
            conceal(s, fullscreen::covers(s.monitor))
        } else if s.index != ACTIVE.get() {
            conceal(
                s,
                !g_object_get_data(s.window, SLOT_HIDDEN.as_ptr().cast()).is_null(),
            );
        }
    }
}
unsafe fn conceal(s: Slot, hidden: bool) {
    g_object_set_data_full(
        s.window,
        SLOT_HIDDEN.as_ptr().cast(),
        if hidden { s.window } else { null_mut() },
        None,
    );
    let width = media::wings::collapsed_width(CLOSED.1);
    gtk_widget_set_opacity(s.window, if hidden { 0. } else { 1. });
    shape::apply(
        s.window,
        Rectangle {
            width,
            height: CLOSED.1,
            ..Default::default()
        },
        hidden,
    );
}
pub(super) unsafe fn x11_visibility() {
    if !multiple() {
        return;
    }
    if ui().is_some_and(|u| x11_monitor(u.window).is_some()) {
        for s in slots() {
            if s.index != ACTIVE.get() {
                conceal(s, fullscreen::covers(s.monitor))
            }
        }
    }
}
unsafe fn clear() {
    for s in SLOTS.take() {
        gtk_widget_destroy(s.window);
        g_object_unref(s.monitor);
    }
}
pub(super) unsafe fn configure(u: &Ui) {
    rebuild(u)
}
pub(super) unsafe fn rebuild(u: &Ui) {
    let d = gtk_widget_get_display(u.window);
    let n = gdk_display_get_n_monitors(d);
    if all(u)
        && multiple()
        && n >= 2
        && SLOTS.with_borrow(|slots| {
            slots.len() == n as usize
                && slots
                    .iter()
                    .all(|s| gdk_display_get_monitor(d, s.index) == s.monitor)
        })
    {
        resize(u);
        return;
    }
    clear();
    if !all(u) || n < 2 {
        if multiple() {
            let src = SOURCE.replace(null_mut());
            let c = MAIN_CANVAS.replace(null_mut());
            gtk_widget_destroy(c);
            gtk_widget_reparent(WINGS.get(), u.closed);
            gtk_widget_destroy(src);
            media::visible(
                u.expanded.get() && u.tab.get() == crate::Tab::Media,
                !u.expanded.get(),
            );
        }
        ACTIVE.set(UNSET);
        if all(u) {
            publish_placement(u)
        }
        return;
    }
    if !multiple() {
        let src = gtk_offscreen_window_new();
        SOURCE.set(src);
        name(src, "notch");
        gtk_widget_reparent(WINGS.get(), src);
        let c = canvas();
        MAIN_CANVAS.set(c);
        gtk_container_add(u.closed, c);
        gtk_widget_show(c);
        signal!(src, "damage-event", damage);
        gtk_widget_show(src);
    }
    let current = ACTIVE.get();
    if !(0..n).contains(&current) {
        ACTIVE.set(
            primary_monitor(u.window)
                .and_then(|m| index_for(u, m))
                .unwrap_or(0),
        );
    }
    let windows = (0..n)
        .map(|i| slot(u, i, gdk_display_get_monitor(d, i)))
        .collect();
    SLOTS.replace(windows);
    publish_placement(u);
    resize(u);
    media::visible(u.expanded.get() && u.tab.get() == crate::Tab::Media, true);
}

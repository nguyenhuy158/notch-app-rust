use crate::{gtk::*, shape, ui, x11_monitor, Ui};
use std::{cell::Cell, ptr::null_mut};

const ACTION: &str = "display-fullscreen";
const BOOLEAN: &[u8] = b"b\0";

thread_local! {
    static X_SCREEN: Cell<Obj> = const { Cell::new(null_mut()) };
    static WAYLAND_FULL: Cell<bool> = const { Cell::new(false) };
    static HIDDEN: Cell<bool> = const { Cell::new(false) };
}

#[link(name = "wnck-3")]
extern "C" {
    fn wnck_screen_get_default() -> Obj;
    fn wnck_screen_force_update(screen: Obj);
    fn wnck_screen_get_active_workspace(screen: Obj) -> Obj;
    fn wnck_screen_get_windows(screen: Obj) -> *mut List;
    fn wnck_window_is_fullscreen(window: Obj) -> Int;
    fn wnck_window_is_visible_on_workspace(window: Obj, workspace: Obj) -> Int;
    fn wnck_window_get_geometry(window: Obj, x: *mut Int, y: *mut Int, w: *mut Int, h: *mut Int);
}

extern "C" {
    fn gtk_widget_set_opacity(widget: Obj, opacity: f64);
    fn gdk_monitor_get_scale_factor(monitor: Obj) -> Int;
    fn g_variant_get_boolean(value: Obj) -> Int;
}

pub(super) fn hidden() -> bool {
    HIDDEN.get()
}

unsafe fn covered(screen: Obj, monitor: Obj) -> bool {
    let workspace = wnck_screen_get_active_workspace(screen);
    if workspace.is_null() {
        return false;
    }
    let mut area = Rectangle::default();
    gdk_monitor_get_geometry(monitor, &mut area);
    let scale = gdk_monitor_get_scale_factor(monitor);
    let center = (
        (area.x + area.width / 2) * scale,
        (area.y + area.height / 2) * scale,
    );
    let mut windows = wnck_screen_get_windows(screen);
    while !windows.is_null() {
        let w = (*windows).data;
        if wnck_window_is_fullscreen(w) != FALSE
            && wnck_window_is_visible_on_workspace(w, workspace) != FALSE
        {
            let mut r = Rectangle::default();
            wnck_window_get_geometry(w, &mut r.x, &mut r.y, &mut r.width, &mut r.height);
            if (r.x..r.x + r.width).contains(&center.0) && (r.y..r.y + r.height).contains(&center.1)
            {
                return true;
            }
        }
        windows = (*windows).next;
    }
    false
}

pub(super) unsafe fn covers(monitor: Obj) -> bool {
    let screen = X_SCREEN.get();
    !screen.is_null() && covered(screen, monitor)
}

pub(super) unsafe fn refresh() {
    crate::displays::x11_visibility();
    let Some(u) = ui() else { return };
    let hide = !u.expanded.get()
        && match (X_SCREEN.get(), x11_monitor(u.window)) {
            (s, Some(m)) if !s.is_null() => covered(s, m),
            _ => WAYLAND_FULL.get(),
        };
    if HIDDEN.replace(hide) != hide {
        gtk_widget_set_opacity(u.window, if hide { 0. } else { 1. });
        let rect = Rectangle {
            width: gtk_widget_get_allocated_width(u.window),
            height: gtk_widget_get_allocated_height(u.window),
            ..Default::default()
        };
        shape::allocate(u.window, &rect, null_mut());
    }
}
unsafe extern "C" fn changed(_: Obj, _: Obj) {
    refresh()
}
unsafe extern "C" fn changed_window(_: Obj, _: Obj, _: Obj) {
    refresh()
}
unsafe extern "C" fn state(_: Obj, _: UInt, _: UInt, _: Obj) {
    refresh()
}
unsafe extern "C" fn opened(_: Obj, window: Obj, _: Obj) {
    watch(window);
    refresh();
}

unsafe fn watch(window: Obj) {
    signal!(window, "state-changed", state);
    signal!(window, "geometry-changed", changed);
    signal!(window, "workspace-changed", changed);
}

pub(super) unsafe fn start(u: &Ui) {
    if x11_monitor(u.window).is_none() {
        return;
    }
    let s = wnck_screen_get_default();
    if s.is_null() {
        return;
    }
    wnck_screen_force_update(s);
    X_SCREEN.set(s);
    let mut windows = wnck_screen_get_windows(s);
    while !windows.is_null() {
        watch((*windows).data);
        windows = (*windows).next;
    }
    signal!(s, "window-opened", opened);
    signal!(s, "window-closed", changed_window);
    signal!(s, "active-workspace-changed", changed_window);
    refresh();
}
unsafe extern "C" fn reported(_: Obj, value: Obj, _: Obj) {
    WAYLAND_FULL.set(g_variant_get_boolean(value) != FALSE);
    refresh();
}
pub(super) unsafe fn register(app: Obj) {
    let a = g_simple_action_new(cs(ACTION).as_ptr(), BOOLEAN.as_ptr());
    signal!(a, "activate", reported);
    g_action_map_add_action(app, a);
    g_object_unref(a);
}

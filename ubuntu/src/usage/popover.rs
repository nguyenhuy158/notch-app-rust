use super::*;
use crate::{ui, Tab};
const WINDOW_POPUP: Int = 1;
const POPUP_MENU_HINT: Int = 9;
const SOUTH: Int = 8;
const NORTH: Int = 2;
const FLIP_Y_SLIDE_X: Int = 6;
const POINTER_KEYBOARD: UInt = 9;
const SHADOW_GAP: Int = 3;
const WIDTH: Int = 460;
const HEIGHT: Int = 166;
const SOLO: Int = 260;
const ESCAPE: UInt = 0xff1b;
const PRIMARY: UInt = 1;
const EVENTS: Int = (1 << 8) | (1 << 10);
thread_local! {static CURRENT:Cell<Obj>=const{Cell::new(null_mut())};static ORIGINAL:Cell<Obj>=const{Cell::new(null_mut())};static SEAT:Cell<Obj>=const{Cell::new(null_mut())};}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_new(kind: Int) -> Obj;
    fn gtk_window_set_transient_for(w: Obj, parent: Obj);
    fn gtk_widget_realize(w: Obj);
    fn gtk_widget_get_parent(w: Obj) -> Obj;
    fn gtk_container_remove(parent: Obj, child: Obj);
    fn gtk_widget_translate_coordinates(
        from: Obj,
        to: Obj,
        x: Int,
        y: Int,
        out_x: *mut Int,
        out_y: *mut Int,
    ) -> Int;
    fn gtk_widget_add_events(w: Obj, mask: Int);
    fn gtk_widget_get_pointer(w: Obj, x: *mut Int, y: *mut Int);
    fn gtk_grab_add(w: Obj);
    fn gtk_grab_remove(w: Obj);
    fn gtk_get_current_event() -> Obj;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_window_move_to_rect(
        w: Obj,
        rect: *const Rectangle,
        anchor: Int,
        window: Int,
        hints: Int,
        dx: Int,
        dy: Int,
    );
    fn gdk_event_get_button(e: Obj, v: *mut UInt) -> Int;
    fn gdk_event_free(e: Obj);
    fn gdk_seat_grab(
        seat: Obj,
        w: Obj,
        cap: UInt,
        owner: Int,
        cursor: Obj,
        event: Obj,
        prepare: Obj,
        data: Obj,
    ) -> Int;
    fn gdk_seat_ungrab(seat: Obj);
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_ref(w: Obj) -> Obj;
}
pub(crate) fn is_open() -> bool {
    !CURRENT.get().is_null()
}
pub(crate) unsafe fn dismiss() {
    let window = CURRENT.replace(null_mut());
    if window.is_null() {
        return;
    }
    let seat = SEAT.replace(null_mut());
    if !seat.is_null() {
        gdk_seat_ungrab(seat);
    }
    gtk_grab_remove(window);
    let Some(u) = ui() else { return };
    let w = u.ai.widget;
    gtk_widget_hide(w);
    move_widget(w, ORIGINAL.replace(null_mut()));
    gtk_widget_set_size_request(w, -1, -1);
    u.ai.display(false);
    gtk_widget_destroy(window);
}
unsafe fn move_widget(w: Obj, to: Obj) {
    g_object_ref(w);
    let old = gtk_widget_get_parent(w);
    if !old.is_null() {
        gtk_container_remove(old, w);
    }
    gtk_container_add(to, w);
    g_object_unref(w);
}
pub(crate) unsafe extern "C" fn pressed(w: Obj, event: Obj, _: Obj) -> Int {
    let mut button = 0;
    if gdk_event_get_button(event, &mut button) == FALSE || button != PRIMARY {
        return FALSE;
    }
    open(w);
    TRUE
}
unsafe extern "C" fn outside(w: Obj, _event: Obj, _: Obj) -> Int {
    let (mut x, mut y) = (0, 0);
    gtk_widget_get_pointer(w, &mut x, &mut y);
    if (0..gtk_widget_get_allocated_width(w)).contains(&x)
        && (0..gtk_widget_get_allocated_height(w)).contains(&y)
    {
        return FALSE;
    }
    dismiss();
    TRUE
}
unsafe extern "C" fn key(_: Obj, event: Obj, _: Obj) -> Int {
    let mut value = 0;
    if gdk_event_get_keyval(event, &mut value) == FALSE || value != ESCAPE {
        return FALSE;
    }
    dismiss();
    TRUE
}
pub(crate) unsafe fn open(anchor: Obj) {
    let Some(u) = ui() else { return };
    u.opening.stop();
    if u.ai.enabled.get() {
        crate::select_tab(u, Tab::Ai);
        return;
    }
    if is_open() {
        dismiss();
        return;
    }
    let relative = gtk_widget_get_window(u.window);
    if relative.is_null() {
        return;
    }
    let mut rect = Rectangle {
        width: gtk_widget_get_allocated_width(anchor),
        height: gtk_widget_get_allocated_height(anchor),
        ..Default::default()
    };
    if gtk_widget_translate_coordinates(anchor, u.window, 0, 0, &mut rect.x, &mut rect.y) == FALSE {
        return;
    }
    let win = gtk_window_new(WINDOW_POPUP);
    crate::name(win, "usage-popover");
    gtk_window_set_title(win, cs(language_title()).as_ptr());
    gtk_window_set_transient_for(win, u.window);
    gtk_window_set_type_hint(win, POPUP_MENU_HINT);
    gtk_window_set_decorated(win, FALSE);
    gtk_window_set_resizable(win, FALSE);
    gtk_widget_add_events(win, EVENTS);
    let w = u.ai.widget;
    ORIGINAL.set(gtk_widget_get_parent(w));
    CURRENT.set(win);
    move_widget(w, win);
    let width = if codex::installed() { WIDTH } else { SOLO };
    u.ai.size(crate::work_width(u));
    gtk_widget_set_size_request(w, width.min(crate::work_width(u)), HEIGHT);
    u.ai.display(false);
    signal!(win, "button-press-event", outside);
    signal!(win, "key-press-event", key);
    gtk_widget_realize(win);
    let window = gtk_widget_get_window(win);
    gdk_window_move_to_rect(window, &rect, SOUTH, NORTH, FLIP_Y_SLIDE_X, 0, SHADOW_GAP);
    gtk_widget_show(win);
    let seat = gdk_display_get_default_seat(gtk_widget_get_display(win));
    let event = gtk_get_current_event();
    gtk_grab_add(win);
    let status = gdk_seat_grab(
        seat,
        window,
        POINTER_KEYBOARD,
        TRUE,
        null_mut(),
        event,
        null_mut(),
        null_mut(),
    );
    if !event.is_null() {
        gdk_event_free(event);
    }
    if status == 0 {
        SEAT.set(seat);
    } else {
        dismiss();
    }
}
fn language_title() -> &'static str {
    tr("AI usage", "Mức dùng AI")
}

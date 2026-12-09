use super::*;
use std::os::raw::{c_long, c_ulong};
const CORE: UInt = 0x100;
const STATE_NOTIFY: UInt = 2;
const GROUP_MASK: c_ulong = 1 << 4;
const PROPERTY: &str = "_XKB_RULES_NAMES";
const XA_STRING: c_ulong = 31;
const RULES_LAYOUT: usize = 2;
const PROPERTY_LIMIT: c_long = 1024;
const IO_IN: Int = 1;
const EVENT_LONGS: usize = 24;
const XKB_MAJOR: Int = 1;
const XKB_MINOR: Int = 0;
const FMT_BYTES: Int = 8;
thread_local! {static DISPLAY:Cell<Obj>=const{Cell::new(null_mut())};}
#[repr(C)]
#[derive(Default)]
struct State {
    group: u8,
    locked_group: u8,
    base_group: u16,
    latched_group: u16,
    mods: u8,
    base_mods: u8,
    latched_mods: u8,
    locked_mods: u8,
    compat_state: u8,
    grab_mods: u8,
    compat_grab_mods: u8,
    lookup_mods: u8,
    compat_lookup_mods: u8,
    ptr_buttons: u16,
}
#[link(name = "X11")]
extern "C" {
    fn XOpenDisplay(name: Str) -> Obj;
    fn XCloseDisplay(d: Obj) -> Int;
    fn XConnectionNumber(d: Obj) -> Int;
    fn XDefaultRootWindow(d: Obj) -> c_ulong;
    fn XPending(d: Obj) -> Int;
    fn XNextEvent(d: Obj, event: *mut c_long) -> Int;
    fn XFlush(d: Obj) -> Int;
    fn XkbQueryExtension(
        d: Obj,
        opcode: *mut Int,
        event: *mut Int,
        error: *mut Int,
        major: *mut Int,
        minor: *mut Int,
    ) -> Int;
    fn XkbSelectEventDetails(
        d: Obj,
        device: UInt,
        kind: UInt,
        affect: c_ulong,
        detail: c_ulong,
    ) -> Int;
    fn XkbGetState(d: Obj, device: UInt, state: *mut State) -> Int;
    fn XInternAtom(d: Obj, name: Str, only_exists: Int) -> c_ulong;
    fn XGetWindowProperty(
        d: Obj,
        w: c_ulong,
        p: c_ulong,
        start: c_long,
        len: c_long,
        delete: Int,
        kind: c_ulong,
        ty: *mut c_ulong,
        fmt: *mut Int,
        count: *mut c_ulong,
        remaining: *mut c_ulong,
        data: *mut *mut u8,
    ) -> Int;
    fn XFree(data: Obj) -> Int;
}
extern "C" {
    fn gdk_display_get_default() -> Obj;
    fn gdk_x11_display_get_type() -> usize;
    fn g_unix_fd_add(
        fd: Int,
        condition: Int,
        callback: unsafe extern "C" fn(Int, Int, Obj) -> Int,
        data: Obj,
    ) -> UInt;
}
pub(super) unsafe fn layout() -> Option<bool> {
    let d = DISPLAY.get();
    if d.is_null() {
        return None;
    }
    let mut state = State::default();
    if XkbGetState(d, CORE, &mut state) != 0 {
        return None;
    }
    let atom = XInternAtom(d, cs(PROPERTY).as_ptr(), TRUE);
    if atom == 0 {
        return None;
    }
    let (mut kind, mut format, mut size, mut remaining, mut data) = (0, 0, 0, 0, null_mut());
    let status = XGetWindowProperty(
        d,
        XDefaultRootWindow(d),
        atom,
        0,
        PROPERTY_LIMIT,
        FALSE,
        XA_STRING,
        &mut kind,
        &mut format,
        &mut size,
        &mut remaining,
        &mut data,
    );
    if data.is_null() {
        return None;
    }
    let found = if status == 0 && kind == XA_STRING && format == FMT_BYTES && remaining == 0 {
        std::slice::from_raw_parts(data, size as usize)
            .split(|b| *b == 0)
            .nth(RULES_LAYOUT)
            .and_then(|v| std::str::from_utf8(v).ok())
            .and_then(|names| names.split(',').nth(state.group as usize))
            .map(vietnamese)
    } else {
        None
    };
    XFree(data.cast());
    found
}
unsafe extern "C" fn event(_: Int, condition: Int, d: Obj) -> Int {
    if condition & IO_IN == 0 {
        DISPLAY.set(null_mut());
        XCloseDisplay(d);
        return FALSE;
    }
    let mut event = [0; EVENT_LONGS];
    while XPending(d) > 0 {
        XNextEvent(d, event.as_mut_ptr());
    }
    schedule();
    TRUE
}
pub(super) unsafe fn start() {
    let backend = gdk_display_get_default();
    if backend.is_null() || g_type_check_instance_is_a(backend, gdk_x11_display_get_type()) == FALSE
    {
        return;
    }
    let d = XOpenDisplay(std::ptr::null());
    if d.is_null() {
        return;
    }
    let (mut major, mut minor, mut op, mut base, mut err) = (XKB_MAJOR, XKB_MINOR, 0, 0, 0);
    if XkbQueryExtension(d, &mut op, &mut base, &mut err, &mut major, &mut minor) == FALSE
        || XkbSelectEventDetails(d, CORE, STATE_NOTIFY, GROUP_MASK, GROUP_MASK) == FALSE
    {
        XCloseDisplay(d);
        return;
    }
    DISPLAY.set(d);
    XFlush(d);
    g_unix_fd_add(XConnectionNumber(d), IO_IN, event, d);
}

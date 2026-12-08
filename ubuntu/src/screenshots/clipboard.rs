use crate::gtk::*;
use std::cell::Cell;
use std::ffi::{c_long, c_ulong};
use std::ptr::null_mut;

const CLIPBOARD: &str = "CLIPBOARD";
const OWNER_PID: &str = "_NET_WM_PID";
const CARDINAL: &str = "CARDINAL";
const CAPTURE_TOOLS: &[&str] = &[
    "xfce4-screenshooter",
    "gnome-screenshot",
    "spectacle",
    "mate-screenshot",
];
const PID_BITS: Int = 32;
const RICH_TYPES: &[&str] = &[
    "text/html",
    "text/rtf",
    "application/rtf",
    "org.chromium.source-url",
];

thread_local! { static GENERATION: Cell<usize> = const { Cell::new(0) }; }

#[repr(C)]
struct OwnerChange {
    event_type: Int,
    window: Obj,
    send_event: i8,
    owner: Obj,
}

#[link(name = "gdk-3")]
extern "C" {
    fn gdk_atom_intern(name: Str, only_existing: Int) -> Obj;
    fn gdk_property_get(
        window: Obj,
        property: Obj,
        kind: Obj,
        offset: c_ulong,
        length: c_ulong,
        delete: Int,
        actual_kind: *mut Obj,
        format: *mut Int,
        size: *mut Int,
        result: *mut *mut u8,
    ) -> Int;
    fn gdk_display_get_default() -> Obj;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_clipboard_get(selection: Obj) -> Obj;
    fn gtk_clipboard_request_targets(
        clipboard: Obj,
        callback: unsafe extern "C" fn(Obj, *mut Obj, Int, Obj),
        data: Obj,
    );
    fn gtk_clipboard_request_image(
        clipboard: Obj,
        callback: unsafe extern "C" fn(Obj, Obj, Obj),
        data: Obj,
    );
    fn gtk_targets_include_image(targets: *const Obj, count: Int, writable: Int) -> Int;
    fn gtk_targets_include_text(targets: *const Obj, count: Int) -> Int;
    fn gtk_targets_include_uri(targets: *const Obj, count: Int) -> Int;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_signal_handler_disconnect(object: Obj, handler: usize);
}

unsafe fn atom(name: &str) -> Obj {
    gdk_atom_intern(cs(name).as_ptr(), FALSE)
}

fn invalidate() -> Obj {
    GENERATION.with(|g| {
        let next = g.get().wrapping_add(1);
        g.set(next);
        next as Obj
    })
}
fn current(token: Obj) -> bool {
    GENERATION.with(|g| g.get() == token as usize)
}

pub(super) struct Subscription {
    clipboard: Obj,
    handler: usize,
}
impl Subscription {
    pub(super) unsafe fn start() -> Option<Self> {
        let display = gdk_display_get_default();
        if display.is_null()
            || g_type_check_instance_is_a(display, g_type_from_name(cs("GdkX11Display").as_ptr()))
                == FALSE
        {
            return None;
        }
        let clipboard = gtk_clipboard_get(atom(CLIPBOARD));
        let handler = g_signal_connect_data(
            clipboard,
            cs("owner-change").as_ptr(),
            Some(std::mem::transmute::<*const (), Callback>(
                owner_changed as *const (),
            )),
            null_mut(),
            None,
            0,
        );
        Some(Self { clipboard, handler })
    }
}
impl Drop for Subscription {
    fn drop(&mut self) {
        invalidate();
        unsafe {
            g_signal_handler_disconnect(self.clipboard, self.handler);
        }
    }
}

unsafe fn capture_owner(window: Obj) -> bool {
    if window.is_null() {
        return false;
    }
    let cardinal = atom(CARDINAL);
    let mut kind = null_mut();
    let (mut format, mut size) = (0, 0);
    let mut value = null_mut();
    if gdk_property_get(
        window,
        atom(OWNER_PID),
        cardinal,
        0,
        std::mem::size_of::<u32>() as c_ulong,
        FALSE,
        &mut kind,
        &mut format,
        &mut size,
        &mut value,
    ) == FALSE
        || value.is_null()
    {
        return false;
    }
    let pid =
        (kind == cardinal && format == PID_BITS && size as usize >= std::mem::size_of::<c_long>())
            .then(|| *value.cast::<c_ulong>());
    crate::gtk::g_free(value.cast());
    pid.and_then(|pid| std::fs::read_link(format!("/proc/{pid}/exe")).ok())
        .and_then(|p| p.file_name().map(|s| s.to_owned()))
        .is_some_and(|name| CAPTURE_TOOLS.iter().any(|&n| name == n))
}
unsafe extern "C" fn owner_changed(clipboard: Obj, event: *const OwnerChange, _: Obj) {
    let token = invalidate();
    if event.as_ref().is_some_and(|e| capture_owner(e.owner)) {
        gtk_clipboard_request_targets(clipboard, targets, token);
    }
}
unsafe extern "C" fn targets(clipboard: Obj, formats: *mut Obj, count: Int, token: Obj) {
    if !current(token)
        || formats.is_null()
        || count <= 0
        || gtk_targets_include_image(formats, count, FALSE) == FALSE
        || gtk_targets_include_text(formats, count) != FALSE
        || gtk_targets_include_uri(formats, count) != FALSE
    {
        return;
    }
    let formats = std::slice::from_raw_parts(formats, count as usize);
    if RICH_TYPES.iter().all(|s| !formats.contains(&atom(s))) {
        gtk_clipboard_request_image(clipboard, image, token);
    }
}
unsafe extern "C" fn image(_: Obj, image: Obj, token: Obj) {
    if !current(token) || image.is_null() {
        return;
    }
    if let Some(ui) = crate::ui() {
        if let Some(path) = crate::shelf_ui::drops::save_image(image, "Screenshot") {
            if !crate::shelf_ui::add_paths(ui, vec![path.clone()]) {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

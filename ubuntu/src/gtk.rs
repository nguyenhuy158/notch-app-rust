use std::ffi::{c_char, c_int, c_uint, c_void, CString};
pub type Obj = *mut c_void;
pub type Str = *const c_char;
pub type Int = c_int;
pub type UInt = c_uint;
pub type Callback = unsafe extern "C" fn();
pub type Idle = unsafe extern "C" fn(Obj) -> Int;
pub const FALSE: Int = 0;
pub const TRUE: Int = 1;
pub const HORIZONTAL: Int = 0;
pub const VERTICAL: Int = 1;

pub const GTK_ICON_BUTTON: Int = 4;
pub const GTK_PHASE_CAPTURE: Int = 1;
pub const UTILITY: Int = 5;

pub const CSS_PRIORITY: UInt = 600;

#[repr(C)]
#[derive(Default, Copy, Clone)]
pub struct Rectangle {
    pub x: Int,
    pub y: Int,
    pub width: Int,
    pub height: Int,
}
pub fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "�")).expect("NULs replaced")
}

pub unsafe fn bind(o: Obj, name: &str, f: Callback) {
    g_signal_connect_data(o, cs(name).as_ptr(), Some(f), std::ptr::null_mut(), None, 0);
}
macro_rules! signal {
    ($o:expr,$n:expr,$f:expr) => {
        crate::gtk::bind(
            $o,
            $n,
            std::mem::transmute::<*const (), crate::gtk::Callback>($f as *const ()),
        )
    };
}
pub(crate) use signal;
#[link(name = "gtk-3")]
extern "C" {
    pub fn gtk_application_new(id: Str, flags: UInt) -> Obj;
    pub fn gtk_application_window_new(app: Obj) -> Obj;
    pub fn gtk_window_resize(w: Obj, x: Int, y: Int);
    pub fn gtk_widget_show(w: Obj);
    pub fn gtk_window_set_title(w: Obj, s: Str);
    pub fn gtk_window_set_decorated(w: Obj, b: Int);
    pub fn gtk_window_set_resizable(w: Obj, b: Int);
    pub fn gtk_window_set_skip_taskbar_hint(w: Obj, b: Int);
    pub fn gtk_window_set_skip_pager_hint(w: Obj, b: Int);
    pub fn gtk_window_set_keep_above(w: Obj, b: Int);
    pub fn gtk_window_set_type_hint(w: Obj, h: Int);
    pub fn gtk_window_stick(w: Obj);
    pub fn gtk_window_move(w: Obj, x: Int, y: Int);
    pub fn gtk_window_present(w: Obj);
    pub fn gtk_window_get_position(w: Obj, x: *mut Int, y: *mut Int);
    pub fn gtk_widget_set_visual(w: Obj, v: Obj);
    pub fn gtk_widget_get_screen(w: Obj) -> Obj;
    pub fn gtk_widget_show_all(w: Obj);
    pub fn gtk_widget_hide(w: Obj);
    pub fn gtk_widget_set_visible(w: Obj, b: Int);
    pub fn gtk_widget_get_allocated_width(w: Obj) -> Int;
    pub fn gtk_widget_get_allocated_height(w: Obj) -> Int;
    pub fn gtk_widget_set_size_request(w: Obj, x: Int, y: Int);
    pub fn gtk_widget_set_name(w: Obj, s: Str);
    pub fn gtk_widget_set_tooltip_text(w: Obj, s: Str);

    pub fn gtk_widget_get_accessible(w: Obj) -> Obj;
    pub fn gtk_event_controller_motion_new(w: Obj) -> Obj;
    pub fn gtk_event_controller_set_propagation_phase(c: Obj, phase: Int);
    pub fn gtk_widget_get_display(w: Obj) -> Obj;
    pub fn gtk_box_new(orientation: Int, spacing: Int) -> Obj;
    pub fn gtk_box_pack_start(b: Obj, child: Obj, expand: Int, fill: Int, padding: UInt);
    pub fn gtk_container_add(w: Obj, child: Obj);
    pub fn gtk_button_new() -> Obj;
    pub fn gtk_button_set_image(w: Obj, img: Obj);
    pub fn gtk_label_new(s: Str) -> Obj;
    pub fn gtk_label_set_xalign(w: Obj, a: f32);
    pub fn gtk_image_new_from_icon_name(s: Str, size: Int) -> Obj;
    pub fn gtk_image_set_pixel_size(w: Obj, size: Int);

    pub fn gtk_css_provider_new() -> Obj;
    pub fn gtk_css_provider_load_from_data(p: Obj, s: Str, n: isize, e: *mut Obj) -> Int;
    pub fn gtk_style_context_add_provider_for_screen(s: Obj, p: Obj, priority: UInt);

}
#[link(name = "gdk-3")]
extern "C" {
    pub fn gdk_screen_get_rgba_visual(s: Obj) -> Obj;
    pub fn gdk_display_get_primary_monitor(d: Obj) -> Obj;
    pub fn gdk_display_get_monitor(d: Obj, i: Int) -> Obj;
    pub fn gdk_monitor_get_workarea(m: Obj, r: *mut Rectangle);
    pub fn gdk_event_get_keyval(e: Obj, val: *mut UInt) -> Int;
}

#[link(name = "gio-2.0")]
extern "C" {
    pub fn g_application_run(a: Obj, argc: Int, argv: *mut *mut c_char) -> Int;
    pub fn g_application_quit(a: Obj);

}
#[link(name = "atk-1.0")]
extern "C" {
    pub fn atk_object_set_name(o: Obj, s: Str);
}
#[link(name = "gobject-2.0")]
extern "C" {
    pub fn g_signal_connect_data(
        o: Obj,
        s: Str,
        f: Option<Callback>,
        d: Obj,
        destroy: Option<unsafe extern "C" fn(Obj, Obj)>,
        flags: UInt,
    ) -> usize;
    pub fn g_object_unref(o: Obj);
    pub fn g_object_set_data_full(
        o: Obj,
        key: Str,
        data: Obj,
        destroy: Option<unsafe extern "C" fn(Obj)>,
    );

    pub fn g_type_from_name(name: Str) -> usize;
    pub fn g_type_check_instance_is_a(o: Obj, t: usize) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    pub fn g_set_prgname(s: Str);
    pub fn g_set_application_name(s: Str);
    pub fn g_timeout_add(ms: UInt, f: Idle, d: Obj) -> UInt;
    pub fn g_source_remove(id: UInt) -> Int;

}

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

pub const GTK_PACK_START: Int = 0;
pub const GTK_ICON_BUTTON: Int = 4;
pub const GTK_PHASE_CAPTURE: Int = 1;
pub const DOCK: Int = 6;
pub const UTILITY: Int = 5;

pub const CSS_PRIORITY: UInt = 600;

pub const GTK_POLICY_AUTOMATIC: Int = 1;
pub const GTK_POLICY_NEVER: Int = 2;
pub const CUSTOM_DROP: Int = 0;
pub const COPY: Int = 1 << 1;
pub const ELLIPSIZE_END: Int = 3;
pub const ACCEPT: Int = -3;
pub const CANCEL: Int = -6;
pub const FILE_OPEN: Int = 0;
pub const PRIMARY_BUTTON_MASK: Int = 256;
#[repr(C)]
pub struct SList {
    pub data: Obj,
    pub next: *mut SList,
}
#[repr(C)]
pub struct List {
    pub data: Obj,
    pub next: *mut List,
    pub prev: *mut List,
}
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
    pub fn gtk_widget_get_window(w: Obj) -> Obj;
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
    pub fn gdk_device_get_window_at_position(device: Obj, x: *mut Int, y: *mut Int) -> Obj;
    pub fn gdk_window_get_toplevel(window: Obj) -> Obj;
    pub fn gtk_widget_set_margin_top(w: Obj, margin: Int);
    pub fn gtk_widget_set_margin_start(w: Obj, margin: Int);
    pub fn gtk_widget_set_margin_end(w: Obj, margin: Int);
    pub fn gtk_widget_set_valign(w: Obj, align: Int);
    pub fn gtk_widget_set_size_request(w: Obj, x: Int, y: Int);
    pub fn gtk_widget_set_name(w: Obj, s: Str);
    pub fn gtk_widget_set_tooltip_text(w: Obj, s: Str);

    pub fn gtk_widget_get_accessible(w: Obj) -> Obj;
    pub fn gtk_event_controller_motion_new(w: Obj) -> Obj;
    pub fn gtk_event_controller_set_propagation_phase(c: Obj, phase: Int);
    pub fn gtk_widget_get_display(w: Obj) -> Obj;
    pub fn gtk_orientable_set_orientation(w: Obj, orientation: Int);
    pub fn gtk_box_set_child_packing(
        w: Obj,
        child: Obj,
        expand: Int,
        fill: Int,
        padding: UInt,
        pack_type: Int,
    );
    pub fn gtk_box_set_spacing(w: Obj, spacing: Int);
    pub fn gtk_separator_new(orientation: Int) -> Obj;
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
    pub fn gtk_label_set_text(w: Obj, s: Str);
    pub fn gtk_scrolled_window_new(h: Obj, v: Obj) -> Obj;
    pub fn gtk_scrolled_window_set_policy(w: Obj, h: Int, v: Int);
    pub fn gtk_widget_get_style_context(w: Obj) -> Obj;
    pub fn gtk_style_context_add_class(w: Obj, c: Str);
    pub fn gtk_style_context_remove_class(w: Obj, c: Str);
    pub fn gtk_drag_dest_find_target(w: Obj, ctx: Obj, targets: Obj) -> Obj;
    pub fn gtk_drag_dest_set_track_motion(w: Obj, track: Int);
    pub fn gtk_drag_get_data(w: Obj, ctx: Obj, target: Obj, time: UInt);
    pub fn gtk_drag_dest_set(w: Obj, defaults: Int, targets: Obj, n: Int, actions: Int);
    pub fn gtk_drag_dest_add_uri_targets(w: Obj);
    pub fn gtk_image_new_from_gicon(icon: Obj, size: Int) -> Obj;
    pub fn gtk_widget_destroy(w: Obj);
    pub fn gtk_box_pack_end(b: Obj, child: Obj, expand: Int, fill: Int, padding: UInt);
    pub fn gtk_container_get_children(w: Obj) -> *mut List;
    pub fn gtk_label_set_ellipsize(w: Obj, m: Int);
    pub fn gtk_label_set_max_width_chars(w: Obj, n: Int);
    pub fn gtk_file_chooser_dialog_new(
        title: Str,
        parent: Obj,
        action: Int,
        first: Str,
        ...
    ) -> Obj;
    pub fn gtk_file_chooser_set_select_multiple(w: Obj, y: Int);
    pub fn gtk_file_chooser_get_filenames(w: Obj) -> *mut SList;
    pub fn gtk_dialog_run(w: Obj) -> Int;
    pub fn gtk_drag_finish(ctx: Obj, success: Int, delete: Int, time: UInt);
    pub fn gtk_drag_source_set(w: Obj, mask: Int, targets: Obj, n: Int, actions: Int);
    pub fn gtk_drag_source_add_uri_targets(w: Obj);
    pub fn gtk_selection_data_get_uris(data: Obj) -> *mut *mut c_char;
    pub fn gtk_selection_data_set_uris(data: Obj, uris: *mut Str) -> Int;
}

#[link(name = "gdk-3")]
extern "C" {
    pub fn gdk_screen_get_rgba_visual(s: Obj) -> Obj;
    pub fn gdk_display_get_monitor_at_window(display: Obj, window: Obj) -> Obj;
    pub fn gdk_display_get_monitor_at_point(display: Obj, x: Int, y: Int) -> Obj;
    pub fn gdk_display_get_default_seat(display: Obj) -> Obj;
    pub fn gdk_seat_get_pointer(seat: Obj) -> Obj;
    pub fn gdk_device_get_position(device: Obj, screen: *mut Obj, x: *mut Int, y: *mut Int);
    pub fn gdk_display_get_primary_monitor(d: Obj) -> Obj;
    pub fn gdk_display_get_monitor(d: Obj, i: Int) -> Obj;
    pub fn gdk_monitor_get_geometry(m: Obj, r: *mut Rectangle);
    pub fn gdk_monitor_get_workarea(m: Obj, r: *mut Rectangle);
    pub fn gdk_event_get_keyval(e: Obj, val: *mut UInt) -> Int;
    pub fn gdk_drag_status(ctx: Obj, action: Int, time: UInt);
}

#[link(name = "gio-2.0")]
extern "C" {
    pub fn g_variant_get_int32(value: Obj) -> Int;
    pub fn g_simple_action_new(name: Str, parameter_type: *const u8) -> Obj;
    pub fn g_simple_action_new_stateful(name: Str, parameter_type: Obj, state: Obj) -> Obj;
    pub fn g_simple_action_set_enabled(action: Obj, enabled: Int);
    pub fn g_simple_action_set_state(action: Obj, state: Obj);
    pub fn g_action_map_add_action(map: Obj, action: Obj);
    pub fn g_application_run(a: Obj, argc: Int, argv: *mut *mut c_char) -> Int;
    pub fn g_application_quit(a: Obj);
    pub fn g_file_new_for_path(p: Str) -> Obj;
    pub fn g_file_query_info(
        file: Obj,
        attributes: Str,
        flags: i32,
        cancellable: Obj,
        err: *mut Obj,
    ) -> Obj;
    pub fn g_file_info_get_symbolic_icon(info: Obj) -> Obj;
    pub fn g_file_new_for_uri(s: Str) -> Obj;
    pub fn g_file_is_native(f: Obj) -> Int;
    pub fn g_file_get_path(f: Obj) -> *mut c_char;
    pub fn g_file_get_uri(f: Obj) -> *mut c_char;
    pub fn g_app_info_launch_default_for_uri(s: Str, ctx: Obj, e: *mut Obj) -> Int;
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
    pub fn g_object_get_data(o: Obj, key: Str) -> Obj;
}

#[link(name = "glib-2.0")]
extern "C" {
    pub fn g_set_prgname(s: Str);
    pub fn g_set_application_name(s: Str);
    pub fn g_variant_new_string(value: Str) -> Obj;
    pub fn g_timeout_add(ms: UInt, f: Idle, d: Obj) -> UInt;
    pub fn g_source_remove(id: UInt) -> Int;
    pub fn g_free(o: Obj);
    pub fn g_strfreev(s: *mut *mut c_char);
    pub fn g_slist_free(l: *mut SList);
    pub fn g_list_free(l: *mut List);
}

use crate::{gtk::*, language::text, ui};
use std::{cell::Cell, ptr::null_mut, thread};

pub(super) const TITLE: &str = "Biometric unlock";
const REMOTE: &str = "Use the local lock screen for biometric unlock. This remote desktop session uses its own sign-in.";
const UNAVAILABLE: &str = "No supported fingerprint reader is available through fprintd. Use the sign-in methods offered by your desktop.";
const AVAILABLE: &str = "A fingerprint reader is available. Open Users in System Settings, select Fingerprint Login and follow the enrollment steps. Your desktop handles local unlock.";
const SETTINGS: &str = "Open Users settings";
const MANUAL: &str = "Configure fingerprint login through your desktop's account settings.";
const PANEL_IDS: [&str; 2] = [
    "gnome-users-panel.desktop",
    "gnome-user-accounts-panel.desktop",
];
const SYSTEM_BUS: Int = 1;
const SERVICE: &str = "net.reactivated.Fprint";
const MANAGER: &str = "net.reactivated.Fprint.Manager";
const PATH: &str = "/net/reactivated/Fprint/Manager";
const DEVICES: &str = "GetDevices";
const TIMEOUT_MS: Int = 2500;
const MODAL: Int = 1;
const CLOSE: Int = -7;
const TEXT_FORMAT: &[u8] = b"%s\0";
const CENTER_SCREEN: Int = 3;
const INFO: Int = 0;
const NO_BUTTONS: Int = 0;
thread_local! {static BUSY:Cell<bool>=const{Cell::new(false)};}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(bus: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_dbus_connection_call_sync(
        bus: Obj,
        service: Str,
        path: Str,
        interface: Str,
        method: Str,
        params: Obj,
        reply: Obj,
        flags: Int,
        timeout: Int,
        cancel: Obj,
        error: *mut Obj,
    ) -> Obj;
    fn g_desktop_app_info_new(name: Str) -> Obj;
    fn g_app_info_launch(app: Obj, files: Obj, context: Obj, error: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_get_child_value(value: Obj, index: usize) -> Obj;
    fn g_variant_n_children(value: Obj) -> usize;
    fn g_variant_unref(value: Obj);
    fn g_idle_add(callback: Idle, data: Obj) -> UInt;
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_window_set_position(window: Obj, position: Int);
    fn gtk_message_dialog_new(
        parent: Obj,
        flags: Int,
        kind: Int,
        buttons: Int,
        format: Str,
        ...
    ) -> Obj;
    fn gtk_dialog_add_button(dialog: Obj, label: Str, response: Int) -> Obj;
}
#[derive(Clone, Copy)]
enum Support {
    Remote,
    Missing,
    Reader,
}
fn support() -> Support {
    if ["XRDP_SESSION", "XRDP_SOCKET_PATH", "SSH_CONNECTION"]
        .iter()
        .any(|key| std::env::var_os(key).is_some())
    {
        return Support::Remote;
    }
    unsafe {
        let bus = g_bus_get_sync(SYSTEM_BUS, null_mut(), null_mut());
        if bus.is_null() {
            return Support::Missing;
        }
        let result = g_dbus_connection_call_sync(
            bus,
            cs(SERVICE).as_ptr(),
            cs(PATH).as_ptr(),
            cs(MANAGER).as_ptr(),
            cs(DEVICES).as_ptr(),
            null_mut(),
            null_mut(),
            0,
            TIMEOUT_MS,
            null_mut(),
            null_mut(),
        );
        g_object_unref(bus);
        if result.is_null() {
            return Support::Missing;
        }
        let devices = g_variant_get_child_value(result, 0);
        let has_reader = g_variant_n_children(devices) > 0;
        g_variant_unref(devices);
        g_variant_unref(result);
        if has_reader {
            Support::Reader
        } else {
            Support::Missing
        }
    }
}
pub(super) unsafe extern "C" fn show(_: Obj, _: Obj) {
    if BUSY.replace(true) {
        return;
    }
    thread::spawn(|| {
        let found = support();
        unsafe {
            g_idle_add(present, Box::into_raw(Box::new(found)).cast());
        }
    });
}
unsafe extern "C" fn present(data: Obj) -> Int {
    let support = *Box::from_raw(data.cast::<Support>());
    if let Some(u) = ui() {
        let app = if matches!(support, Support::Reader) {
            PANEL_IDS
                .iter()
                .map(|id| g_desktop_app_info_new(cs(id).as_ptr()))
                .find(|v| !v.is_null())
                .unwrap_or(null_mut())
        } else {
            null_mut()
        };
        let detail = match support {
            Support::Reader => AVAILABLE,
            Support::Remote => REMOTE,
            Support::Missing => UNAVAILABLE,
        };
        let message = if matches!(support, Support::Reader) && app.is_null() {
            format!("{}\n{}", text(detail), text(MANUAL))
        } else {
            text(detail).to_owned()
        };
        let dialog = gtk_message_dialog_new(
            u.window,
            MODAL,
            INFO,
            NO_BUTTONS,
            TEXT_FORMAT.as_ptr().cast(),
            cs(&message).as_ptr(),
        );
        gtk_window_set_position(dialog, CENTER_SCREEN);
        gtk_window_set_keep_above(dialog, TRUE);
        gtk_window_set_title(dialog, cs(text(TITLE)).as_ptr());
        gtk_dialog_add_button(dialog, cs(text("Close")).as_ptr(), CLOSE);
        if !app.is_null() {
            gtk_dialog_add_button(dialog, cs(text(SETTINGS)).as_ptr(), ACCEPT);
        }
        let choice = gtk_dialog_run(dialog);
        gtk_widget_destroy(dialog);
        if !app.is_null() {
            if choice == ACCEPT {
                g_app_info_launch(app, null_mut(), null_mut(), null_mut());
            }
            g_object_unref(app);
        }
    }
    BUSY.set(false);
    FALSE
}

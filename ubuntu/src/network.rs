use crate::{gtk::*, language, push, ui};
use std::{
    cell::Cell,
    ffi::CStr,
    ptr::null_mut,
    time::{Duration, Instant},
};

pub(super) const KEY: &str = "system-network";
pub(super) const LABEL: &str = "Network connection alerts";
const PREF: &str = "notch/network-alerts";
const OFF: &str = "off";
const ON: &str = "on";
const SYSTEM_BUS: Int = 1;
const NO_AUTO_START: Int = 4;
const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_PATH: &str = "/org/freedesktop/login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const SLEEP: &[u8] = b"PrepareForSleep";
const STATE: &str = "State";
const CONNECTION: &str = "PrimaryConnectionType";
const CONNECTED_GLOBAL: UInt = 70;
const UNKNOWN: UInt = 0;
const DEBOUNCE: Duration = Duration::from_secs(4);
const WAKE: Duration = Duration::from_secs(20);
const LOST_DURATION: Duration = Duration::from_secs(8);
const BACK_DURATION: Duration = Duration::from_millis(2500);
const SETTINGS: [&str; 2] = [
    "gnome-network-panel.desktop",
    "nm-connection-editor.desktop",
];

#[link(name = "gio-2.0")]
extern "C" {
    fn g_dbus_proxy_new_for_bus(
        kind: Int,
        flags: Int,
        info: Obj,
        name: Str,
        path: Str,
        interface: Str,
        cancel: Obj,
        ready: unsafe extern "C" fn(Obj, Obj, Obj),
        data: Obj,
    );
    fn g_dbus_proxy_new_for_bus_finish(result: Obj, error: Obj) -> Obj;
    fn g_dbus_proxy_get_cached_property(proxy: Obj, key: Str) -> Obj;
    fn g_desktop_app_info_new(id: Str) -> Obj;
    fn g_app_info_launch(app: Obj, files: Obj, context: Obj, error: Obj) -> Int;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_get_uint32(v: Obj) -> UInt;
    fn g_variant_get_string(v: Obj, len: *mut usize) -> Str;
    fn g_variant_get_boolean(v: Obj) -> Int;
    fn g_variant_get_child_value(v: Obj, index: usize) -> Obj;
    fn g_variant_unref(v: Obj);
}
#[derive(Default)]
struct Watch {
    online: Cell<Option<bool>>,
    shown: Cell<bool>,
    pending: Cell<UInt>,
    quiet_until: Cell<Option<Instant>>,
    sleeping: Cell<bool>,
    service: Cell<Option<Obj>>,
    login: Cell<Option<Obj>>,
}
thread_local! {static WATCH:Watch=Watch::default();}
pub(super) fn enabled() -> bool {
    crate::shelf::state_file(PREF)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or(true, |v| v.trim() != OFF)
}
pub(super) unsafe fn set_enabled(on: bool) -> bool {
    if !crate::opening::save_choice(PREF, if on { ON } else { OFF }) {
        return false;
    }
    if !on {
        WATCH.with(|w| {
            crate::cancel(&w.pending);
            w.shown.set(false);
        });
        if let Some(u) = ui() {
            u.push.network(None);
        }
    }
    true
}
pub(super) unsafe fn start() {
    for (name, path, interface, cb) in [
        (
            NM,
            NM_PATH,
            NM,
            network_ready as unsafe extern "C" fn(Obj, Obj, Obj),
        ),
        (LOGIN, LOGIN_PATH, LOGIN_MANAGER, login_ready),
    ] {
        g_dbus_proxy_new_for_bus(
            SYSTEM_BUS,
            NO_AUTO_START,
            null_mut(),
            cs(name).as_ptr(),
            cs(path).as_ptr(),
            cs(interface).as_ptr(),
            null_mut(),
            cb,
            null_mut(),
        );
    }
}
unsafe extern "C" fn network_ready(_: Obj, result: Obj, _: Obj) {
    let p = g_dbus_proxy_new_for_bus_finish(result, null_mut());
    if p.is_null() {
        return;
    }
    WATCH.with(|w| w.service.set(Some(p)));
    signal!(p, "notify::g-name-owner", owner);
    signal!(p, "g-properties-changed", changed);
    sample(p);
}
unsafe extern "C" fn login_ready(_: Obj, result: Obj, _: Obj) {
    let p = g_dbus_proxy_new_for_bus_finish(result, null_mut());
    if !p.is_null() {
        WATCH.with(|w| w.login.set(Some(p)));
        signal!(p, "g-signal", login_signal);
    }
}
unsafe extern "C" fn owner(p: Obj, _: Obj, _: Obj) {
    WATCH.with(|w| {
        crate::cancel(&w.pending);
        w.online.set(None);
        w.shown.set(false);
    });
    if let Some(u) = ui() {
        u.push.network(None);
    }
    sample(p);
}
unsafe extern "C" fn changed(p: Obj, _: Obj, _: Obj, _: Obj) {
    sample(p);
}
unsafe extern "C" fn login_signal(_: Obj, _: Str, event: Str, params: Obj, _: Obj) {
    if CStr::from_ptr(event).to_bytes() != SLEEP {
        return;
    }
    let v = g_variant_get_child_value(params, 0);
    let asleep = g_variant_get_boolean(v) != FALSE;
    g_variant_unref(v);
    WATCH.with(|w| {
        w.sleeping.set(asleep);
        if asleep && w.pending.get() != 0 {
            w.online.set(Some(true));
        }
        crate::cancel(&w.pending);
        if !asleep {
            w.quiet_until.set(Some(Instant::now() + WAKE));
            if let Some(p) = w.service.get() {
                sample(p);
            }
        }
    });
}
unsafe fn sample(p: Obj) {
    let v = g_dbus_proxy_get_cached_property(p, cs(STATE).as_ptr());
    if v.is_null() {
        return;
    }
    let state = g_variant_get_uint32(v);
    g_variant_unref(v);
    if state == UNKNOWN {
        return;
    }
    WATCH.with(|w| {
        if w.sleeping.get() {
            return;
        }
        let online = state == CONNECTED_GLOBAL;
        let old = w.online.replace(Some(online));
        if old == Some(online) || old.is_none() {
            return;
        }
        if online {
            crate::chirp::network_back();
            crate::cancel(&w.pending);
            if w.shown.replace(false) && enabled() {
                post(false, p);
            }
        } else if enabled() {
            let delay = w.quiet_until.get().map_or(DEBOUNCE, |end| {
                end.saturating_duration_since(Instant::now()).max(DEBOUNCE)
            });
            w.pending
                .set(g_timeout_add(delay.as_millis() as UInt, lost, null_mut()));
        }
    });
}
unsafe extern "C" fn lost(_: Obj) -> Int {
    WATCH.with(|w| {
        w.pending.set(0);
        if w.online.get() == Some(false) && !w.sleeping.get() && enabled() {
            w.shown.set(true);
            post(true, null_mut());
        }
    });
    FALSE
}
unsafe fn back_detail(p: Obj) -> &'static str {
    let v = g_dbus_proxy_get_cached_property(p, cs(CONNECTION).as_ptr());
    if v.is_null() {
        return "Your Internet connection is back.";
    }
    let detail = match CStr::from_ptr(g_variant_get_string(v, null_mut())).to_bytes() {
        b"802-11-wireless" => "Using Wi-Fi.",
        b"802-3-ethernet" => "Using Ethernet.",
        _ => "Your Internet connection is back.",
    };
    g_variant_unref(v);
    detail
}
unsafe fn post(lost: bool, p: Obj) {
    let Some(u) = ui() else { return };
    let (title, body, icon, tone, duration) = if lost {
        (
            "No Internet connection",
            "Connect to Wi-Fi, Ethernet, or Personal Hotspot to continue.",
            "network-offline-symbolic",
            "red",
            LOST_DURATION,
        )
    } else {
        (
            "Back online",
            back_detail(p),
            "network-transmit-receive-symbolic",
            "green",
            BACK_DURATION,
        )
    };
    u.push.network(Some(push::Card {
        id: Some(KEY.into()),
        title: language::text(title).into(),
        body: language::text(body).into(),
        icon: Some(icon.into()),
        tone: tone.into(),
        urgent: lost,
        duration,
        ..Default::default()
    }));
}
pub(super) unsafe fn open_settings() {
    for id in SETTINGS {
        let app = g_desktop_app_info_new(cs(id).as_ptr());
        if app.is_null() {
            continue;
        }
        let success = g_app_info_launch(app, null_mut(), null_mut(), null_mut()) != FALSE;
        g_object_unref(app);
        if success {
            return;
        }
    }
}

pub(super) unsafe fn shutdown() {
    WATCH.with(|w| {
        crate::cancel(&w.pending);
        for proxy in [w.login.take(), w.service.take()].into_iter().flatten() {
            g_object_unref(proxy);
        }
    });
}

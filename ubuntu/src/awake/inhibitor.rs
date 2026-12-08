use super::*;
const BUS_SESSION: Int = 2;
const NO_AUTO_START: Int = 1;
const DBUS_TIMEOUT_MS: Int = 750;
const INHIBIT: &str = "Inhibit";
const UNINHIBIT: &str = "UnInhibit";
const STRINGS: &str = "(ss)";
const COOKIE: &str = "(u)";
const UNIT: &str = "()";
const INHIBIT_SUSPEND: UInt = 4;
const INHIBIT_IDLE: UInt = 8;
#[derive(Clone, Copy)]
struct Service {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
}
const POWER: Service = Service {
    name: "org.freedesktop.PowerManagement",
    path: "/org/freedesktop/PowerManagement/Inhibit",
    interface: "org.freedesktop.PowerManagement.Inhibit",
};
const SCREEN: Service = Service {
    name: "org.freedesktop.ScreenSaver",
    path: "/org/freedesktop/ScreenSaver",
    interface: "org.freedesktop.ScreenSaver",
};
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_application_inhibit(app: Obj, window: Obj, flags: UInt, reason: Str) -> UInt;
    fn gtk_application_uninhibit(app: Obj, cookie: UInt);
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(kind: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_dbus_connection_call_sync(
        bus: Obj,
        dest: Str,
        path: Str,
        iface: Str,
        method: Str,
        args: Obj,
        replies: Obj,
        flags: Int,
        timeout: Int,
        cancel: Obj,
        error: *mut Obj,
    ) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_new(fmt: Str, ...) -> Obj;
    fn g_variant_get_child_value(v: Obj, i: usize) -> Obj;
    fn g_variant_get_uint32(v: Obj) -> UInt;
    fn g_variant_unref(v: Obj);
}
impl Service {
    unsafe fn call(self, bus: Obj, method: &str, args: Obj, reply: &str) -> Obj {
        g_dbus_connection_call_sync(
            bus,
            cs(self.name).as_ptr(),
            cs(self.path).as_ptr(),
            cs(self.interface).as_ptr(),
            cs(method).as_ptr(),
            args,
            cs(reply).as_ptr() as Obj,
            NO_AUTO_START,
            DBUS_TIMEOUT_MS,
            null_mut(),
            null_mut(),
        )
    }
    unsafe fn acquire(self, bus: Obj) -> Option<UInt> {
        let args = g_variant_new(
            cs(STRINGS).as_ptr(),
            cs(crate::APP_ID).as_ptr(),
            cs(TITLE).as_ptr(),
        );
        let reply = self.call(bus, INHIBIT, args, COOKIE);
        if reply.is_null() {
            return None;
        }
        let value = g_variant_get_child_value(reply, 0);
        let cookie = g_variant_get_uint32(value);
        g_variant_unref(value);
        g_variant_unref(reply);
        Some(cookie)
    }
    unsafe fn release(self, bus: Obj, cookie: UInt) {
        let args = g_variant_new(cs(COOKIE).as_ptr(), cookie);
        let reply = self.call(bus, UNINHIBIT, args, UNIT);
        if !reply.is_null() {
            g_variant_unref(reply);
        }
    }
}
pub(super) enum Inhibitor {
    Gtk(Obj, UInt),
    Desktop {
        bus: Obj,
        power: UInt,
        screen: Option<UInt>,
    },
}
impl Inhibitor {
    pub(super) unsafe fn acquire(app: Obj, window: Obj) -> Option<Self> {
        let cookie = gtk_application_inhibit(
            app,
            window,
            INHIBIT_SUSPEND | INHIBIT_IDLE,
            cs(TITLE).as_ptr(),
        );
        if cookie != 0 {
            return Some(Self::Gtk(app, cookie));
        }
        let bus = g_bus_get_sync(BUS_SESSION, null_mut(), null_mut());
        if bus.is_null() {
            return None;
        }
        if let Some(power) = POWER.acquire(bus) {
            Some(Self::Desktop {
                bus,
                power,
                screen: SCREEN.acquire(bus),
            })
        } else {
            g_object_unref(bus);
            None
        }
    }
}
impl Drop for Inhibitor {
    fn drop(&mut self) {
        unsafe {
            match *self {
                Self::Gtk(app, cookie) => gtk_application_uninhibit(app, cookie),
                Self::Desktop { bus, power, screen } => {
                    if let Some(screen) = screen {
                        SCREEN.release(bus, screen);
                    }
                    POWER.release(bus, power);
                    g_object_unref(bus);
                }
            }
        }
    }
}

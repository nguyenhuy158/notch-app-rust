use super::{changed, Level};
use crate::gtk::*;
use std::{
    ffi::CStr,
    path::Path,
    ptr::{null, null_mut},
};

const SYSTEM: Int = 1;
const SESSION: Int = 2;
const UPOWER: &str = "org.freedesktop.UPower";
const KEYBOARD_PATH: &str = "/org/freedesktop/UPower/KbdBacklight";
const KEYBOARD_IFACE: &str = "org.freedesktop.UPower.KbdBacklight";
const GNOME: &str = "org.gnome.SettingsDaemon.Power";
const SCREEN_PATH: &str = "/org/gnome/SettingsDaemon/Power";
const SCREEN_IFACE: &str = "org.gnome.SettingsDaemon.Power.Screen";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const MAXIMUM: &str = "GetMaxBrightness";
const DBUS_TIMEOUT: Int = 600;
const SYSFS: &str = "/sys/class";
const BACKLIGHT: &str = "backlight";
const LEDS: &str = "leds";
const KBD_SUFFIX: &str = "kbd_backlight";
const MAX: &str = "max_brightness";
const BRIGHT: &str = "brightness";
const ACTUAL: &str = "actual_brightness";
type Handler = unsafe extern "C" fn(Obj, Str, Str, Str, Str, Obj, Obj);
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(bus: Int, cancel: Obj, error: *mut Obj) -> Obj;
    fn g_dbus_connection_signal_subscribe(
        c: Obj,
        sender: Str,
        iface: Str,
        signal: Str,
        path: Str,
        arg: Str,
        flags: UInt,
        callback: Handler,
        data: Obj,
        release: Obj,
    ) -> UInt;
    fn g_dbus_connection_signal_unsubscribe(c: Obj, token: UInt);
    fn g_dbus_connection_call(
        c: Obj,
        destination: Str,
        path: Str,
        iface: Str,
        method: Str,
        params: Obj,
        result_type: Obj,
        flags: Int,
        timeout: Int,
        cancel: Obj,
        callback: unsafe extern "C" fn(Obj, Obj, Obj),
        data: Obj,
    );
    fn g_dbus_connection_call_finish(c: Obj, res: Obj, error: Obj) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_get_child_value(v: Obj, i: usize) -> Obj;
    fn g_variant_lookup_value(v: Obj, key: Str, ty: Str) -> Obj;
    fn g_variant_unref(v: Obj);
    fn g_variant_get_type_string(v: Obj) -> Str;
}
fn percent(n: i32, max: i32) -> Option<u32> {
    if n < 0 || max <= 0 {
        return None;
    }
    Some(((i64::from(n.min(max)) * 100 + i64::from(max) / 2) / i64::from(max)) as u32)
}
unsafe fn int(v: Obj) -> Option<Int> {
    if v.is_null() {
        return None;
    }
    let n = (CStr::from_ptr(g_variant_get_type_string(v)).to_bytes() == b"i")
        .then(|| g_variant_get_int32(v));
    g_variant_unref(v);
    n
}
unsafe extern "C" fn screen(_: Obj, _: Str, _: Str, _: Str, _: Str, args: Obj, _: Obj) {
    let dict = g_variant_get_child_value(args, 1);
    let n = int(g_variant_lookup_value(
        dict,
        cs("Brightness").as_ptr(),
        null(),
    ));
    g_variant_unref(dict);
    if let Some(p) = n.and_then(|n| percent(n, 100)) {
        changed(Level::Display(p));
    }
}
unsafe extern "C" fn keyboard(c: Obj, _: Str, _: Str, _: Str, _: Str, args: Obj, _: Obj) {
    let Some(n) = int(g_variant_get_child_value(args, 0)) else {
        return;
    };
    let generation = super::GENERATION.get();
    g_dbus_connection_call(
        c,
        cs(UPOWER).as_ptr(),
        cs(KEYBOARD_PATH).as_ptr(),
        cs(KEYBOARD_IFACE).as_ptr(),
        cs(MAXIMUM).as_ptr(),
        null_mut(),
        null_mut(),
        0,
        DBUS_TIMEOUT,
        null_mut(),
        got_max,
        Box::into_raw(Box::new((generation, n))).cast(),
    );
}
unsafe extern "C" fn got_max(c: Obj, res: Obj, data: Obj) {
    let (generation, n) = *Box::from_raw(data.cast::<(u64, i32)>());
    let reply = g_dbus_connection_call_finish(c, res, null_mut());
    if reply.is_null() {
        return;
    }
    let max = int(g_variant_get_child_value(reply, 0));
    g_variant_unref(reply);
    if generation == super::GENERATION.get() {
        if let Some(p) = max.and_then(|max| percent(n, max)) {
            changed(Level::Keyboard(p));
        }
    }
}
struct Signal(Obj, UInt);
impl Drop for Signal {
    fn drop(&mut self) {
        unsafe {
            g_dbus_connection_signal_unsubscribe(self.0, self.1);
            g_object_unref(self.0);
        }
    }
}
pub(super) struct Watch {
    _signals: Vec<Signal>,
    #[cfg(target_os = "linux")]
    _kernel: Option<kernel::Watch>,
}
impl Watch {
    pub(super) unsafe fn new() -> Self {
        let mut signals = vec![];
        for (bus, sender, iface, signal, path, arg, cb) in [
            (
                SYSTEM,
                UPOWER,
                KEYBOARD_IFACE,
                "BrightnessChanged",
                KEYBOARD_PATH,
                None,
                keyboard as Handler,
            ),
            (
                SESSION,
                GNOME,
                PROPERTIES,
                "PropertiesChanged",
                SCREEN_PATH,
                Some(SCREEN_IFACE),
                screen as Handler,
            ),
        ] {
            let c = g_bus_get_sync(bus, null_mut(), null_mut());
            if c.is_null() {
                continue;
            }
            let arg = arg.map(cs);
            let sub = g_dbus_connection_signal_subscribe(
                c,
                cs(sender).as_ptr(),
                cs(iface).as_ptr(),
                cs(signal).as_ptr(),
                cs(path).as_ptr(),
                arg.as_ref().map_or(null(), |a| a.as_ptr()),
                0,
                cb,
                null_mut(),
                null_mut(),
            );
            signals.push(Signal(c, sub));
        }
        Self {
            _signals: signals,
            #[cfg(target_os = "linux")]
            _kernel: kernel::Watch::new(),
        }
    }
}
#[cfg(any(test, target_os = "linux"))]
fn read_event(root: &Path, msg: &[u8]) -> Option<Level> {
    let fields: Vec<_> = msg
        .split(|b| *b == 0)
        .filter_map(|f| std::str::from_utf8(f).ok())
        .collect();
    let value = |prefix: &str| fields.iter().find_map(|f| f.strip_prefix(prefix));
    if value("ACTION=")? != "change" {
        return None;
    }
    let class = value("SUBSYSTEM=")?;
    let device = Path::new(value("DEVPATH=")?).file_name()?.to_str()?;
    let keyboard = class == LEDS && device.ends_with(KBD_SUFFIX);
    if class != BACKLIGHT && !keyboard {
        return None;
    }
    let dir = root.join(class).join(device);
    let read = |f: &str| {
        std::fs::read_to_string(dir.join(f))
            .ok()?
            .trim()
            .parse::<i32>()
            .ok()
    };
    let n = if keyboard {
        read(BRIGHT)
    } else {
        read(ACTUAL).or_else(|| read(BRIGHT))
    }?;
    let p = percent(n, read(MAX)?)?;
    Some(if keyboard {
        Level::Keyboard(p)
    } else {
        Level::Display(p)
    })
}
#[cfg(target_os = "linux")]
mod kernel {
    use super::*;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    const READ: Int = 1;
    const ERROR: Int = 8 | 16 | 32;
    const KERNEL_EVENTS: u32 = 1;
    const MESSAGE: usize = 8192;
    #[link(name = "glib-2.0")]
    extern "C" {
        fn g_unix_fd_add(
            fd: Int,
            condition: Int,
            callback: unsafe extern "C" fn(Int, Int, Obj) -> Int,
            data: Obj,
        ) -> UInt;
    }
    pub(super) struct Watch {
        _fd: OwnedFd,
        source: UInt,
        attached: Box<std::cell::Cell<bool>>,
    }
    impl Watch {
        pub(super) unsafe fn new() -> Option<Self> {
            let fd = libc::socket(
                libc::AF_NETLINK,
                libc::SOCK_DGRAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK,
                libc::NETLINK_KOBJECT_UEVENT,
            );
            if fd < 0 {
                return None;
            }
            let fd = OwnedFd::from_raw_fd(fd);
            let mut addr: libc::sockaddr_nl = std::mem::zeroed();
            addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
            addr.nl_groups = KERNEL_EVENTS;
            let len = std::mem::size_of_val(&addr) as libc::socklen_t;
            if libc::bind(
                fd.as_raw_fd(),
                (&addr as *const libc::sockaddr_nl).cast(),
                len,
            ) != 0
            {
                return None;
            }
            let attached = Box::new(std::cell::Cell::new(true));
            let source = g_unix_fd_add(
                fd.as_raw_fd(),
                READ | ERROR,
                ready,
                (&*attached as *const std::cell::Cell<bool>)
                    .cast_mut()
                    .cast(),
            );
            Some(Self {
                _fd: fd,
                source,
                attached,
            })
        }
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            unsafe {
                if self.attached.get() {
                    g_source_remove(self.source);
                }
            }
        }
    }
    unsafe extern "C" fn ready(fd: Int, condition: Int, data: Obj) -> Int {
        if condition & ERROR != 0 {
            (*data.cast::<std::cell::Cell<bool>>()).set(false);
            return FALSE;
        }
        let mut buf = [0u8; MESSAGE];
        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        let mut len = std::mem::size_of_val(&addr) as libc::socklen_t;
        let n = libc::recvfrom(
            fd,
            buf.as_mut_ptr().cast(),
            buf.len(),
            libc::MSG_DONTWAIT,
            (&mut addr as *mut libc::sockaddr_nl).cast(),
            &mut len,
        );
        if n > 0 && (n as usize) < buf.len() && addr.nl_pid == 0 {
            if let Some(v) = read_event(Path::new(SYSFS), &buf[..n as usize]) {
                changed(v);
            }
        }
        TRUE
    }
}
#[test]
fn kernel_backlight_and_keyboard_updates_use_driver_maximum_and_actual_level() {
    let root = std::env::temp_dir().join(format!("notch-hud-level-{}", std::process::id()));
    for (class, device, level) in [
        (BACKLIGHT, "display", Level::Display(40)),
        (LEDS, "fixture::kbd_backlight", Level::Keyboard(20)),
    ] {
        let dir = root.join(class).join(device);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, n) in [(ACTUAL, "4"), (BRIGHT, "2"), (MAX, "10")] {
            std::fs::write(dir.join(name), n).unwrap();
        }
        let msg = format!("ACTION=change\0SUBSYSTEM={class}\0DEVPATH=/fixture/{device}\0");
        assert_eq!(read_event(&root, msg.as_bytes()), Some(level));
    }
    assert_eq!(percent(-1, 10), None);
    assert_eq!(percent(2, 0), None);
    std::fs::remove_dir_all(root).unwrap();
}

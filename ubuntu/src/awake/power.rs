use super::*;
const SETTLE_MS: UInt = 250;
const SYSTEM_BUS: Int = 1;
const DO_NOT_AUTO_START: Int = 4;
const SERVICE: &str = "org.freedesktop.UPower";
const SERVICE_PATH: &str = "/org/freedesktop/UPower";
const DISPLAY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const DEVICE: &str = "org.freedesktop.UPower.Device";
const PRESENT: &str = "IsPresent";
const PERCENTAGE: &str = "Percentage";
const STATE: &str = "State";
const CHARGING: UInt = 1;
const FULL_PERCENT: f64 = 100.;
const LOW_PERCENT: f64 = 10.;
pub(super) const LID: &str = "Lid closed";
pub(super) const LOW: &str = "Battery at 10% or less";

#[link(name = "gio-2.0")]
extern "C" {
    fn g_dbus_proxy_new_for_bus_sync(
        bus: Int,
        flags: Int,
        info: Obj,
        name: Str,
        path: Str,
        interface: Str,
        cancel: Obj,
        error: Obj,
    ) -> Obj;
    fn g_dbus_proxy_get_cached_property(proxy: Obj, key: Str) -> Obj;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_variant_get_uint32(value: Obj) -> UInt;
    fn g_variant_get_boolean(value: Obj) -> Int;
    fn g_variant_get_double(value: Obj) -> f64;
    fn g_variant_unref(value: Obj);
}
pub(super) struct Power {
    session: Obj,
    battery: Obj,
}

unsafe fn proxy(path: &str, interface: &str) -> Obj {
    let p = g_dbus_proxy_new_for_bus_sync(
        SYSTEM_BUS,
        DO_NOT_AUTO_START,
        null_mut(),
        cs(SERVICE).as_ptr(),
        cs(path).as_ptr(),
        cs(interface).as_ptr(),
        null_mut(),
        null_mut(),
    );
    if !p.is_null() {
        signal!(p, "g-properties-changed", changed);
    }
    p
}
unsafe extern "C" fn changed(_: Obj, _: Obj, _: Obj, _: Obj) {
    if let Some(u) = controls() {
        cancel(&u.power_timer);
        u.power_timer
            .set(g_timeout_add(SETTLE_MS, settled, null_mut()));
    }
}
unsafe extern "C" fn settled(_: Obj) -> Int {
    if let Some(u) = controls() {
        u.power_timer.set(0);
        u.refresh_battery();
        u.check_power();
    }
    FALSE
}
unsafe fn cached<T>(p: Obj, key: &str, read: unsafe extern "C" fn(Obj) -> T) -> Option<T> {
    if p.is_null() {
        return None;
    }
    let v = g_dbus_proxy_get_cached_property(p, cs(key).as_ptr());
    if v.is_null() {
        return None;
    }
    let result = read(v);
    g_variant_unref(v);
    Some(result)
}
impl Power {
    pub(super) unsafe fn new() -> Self {
        Self {
            session: proxy(SERVICE_PATH, SERVICE),
            battery: proxy(DISPLAY_PATH, DEVICE),
        }
    }
    unsafe fn percentage(&self) -> Option<f64> {
        if cached(self.battery, PRESENT, g_variant_get_boolean) != Some(TRUE) {
            return None;
        }
        cached(self.battery, PERCENTAGE, g_variant_get_double)
            .filter(|v| (0.0..=FULL_PERCENT).contains(v))
    }
    pub(super) unsafe fn level(&self) -> Option<(u8, bool)> {
        let percent = self.percentage()?.round() as u8;
        Some((
            percent,
            cached(self.battery, STATE, g_variant_get_uint32) == Some(CHARGING),
        ))
    }
    pub(super) unsafe fn stop_reason(&self, low: bool) -> Option<&'static str> {
        if cached(self.session, "LidIsClosed", g_variant_get_boolean) == Some(TRUE) {
            return Some(LID);
        }
        let discharging = cached(self.session, "OnBattery", g_variant_get_boolean) == Some(TRUE);
        let percentage = self.percentage();
        (low && discharging && percentage.is_some_and(|v| (0.0..=LOW_PERCENT).contains(&v)))
            .then_some(LOW)
    }
}
impl Drop for Power {
    fn drop(&mut self) {
        unsafe {
            for p in [self.session, self.battery] {
                if !p.is_null() {
                    g_object_unref(p);
                }
            }
        }
    }
}

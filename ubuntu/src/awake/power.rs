use super::*;
#[path = "../../../shared/battery.rs"]
mod battery;
use battery::{Alert, History, Status};
pub(super) const SETTING: &str = "Battery notifications";
pub(super) const FILE: &str = "notch/battery-notifications";
pub(super) const OFF: &str = "off";
const ON: &str = "on";
const ON_BATTERY: &str = "OnBattery";
const CARD_ID: &str = "notch-system-battery";
const DURATION: &str = "4";
const ARG_ID: &str = "--id";
const ARG_DURATION: &str = "--duration";
const ARG_ICON: &str = "--icon";
const ARG_TONE: &str = "--tone";
const BATTERY_ICON: &str = "battery-symbolic";
const WARNING: &str = "yellow";
const CRITICAL: &str = "red";
const POWER: &str = "green";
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
    history: Cell<Option<History>>,
    ac: Cell<Option<bool>>,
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
        if u.alerts.get() {
            if let Some(power) = u.power.borrow().as_ref() {
                power.notify();
            }
        }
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
        let power = Self {
            history: Cell::default(),
            ac: Cell::default(),
            session: proxy(SERVICE_PATH, SERVICE),
            battery: proxy(DISPLAY_PATH, DEVICE),
        };
        power.baseline();
        power
    }
    unsafe fn status(&self) -> Option<Status> {
        let (percent, charging) = self.level()?;
        Some(Status {
            percent,
            charging,
            ac: cached(self.session, ON_BATTERY, g_variant_get_boolean)? == FALSE,
        })
    }
    unsafe fn baseline(&self) {
        let s = self.status();
        self.history.set(s.map(History::initial));
        self.ac.set(s.map(|s| s.ac));
    }
    unsafe fn notify(&self) {
        let Some(s) = self.status() else {
            self.baseline();
            return;
        };
        let plugged = battery::plugged(self.ac.replace(Some(s.ac)), Some(s)).is_some();
        let mut history = self.history.get().unwrap_or_else(|| History::initial(s));
        let alert = history.observe(s);
        self.history.set(Some(history));
        let (title, tone) = match alert {
            Some(Alert::Full) => ("Fully charged", POWER),
            Some(Alert::Optimized) => ("Charging paused", POWER),
            Some(Alert::Low) => ("Battery low", WARNING),
            Some(Alert::Critical) => ("Battery low", CRITICAL),
            None if plugged && s.charging => ("Charging", POWER),
            None if plugged => ("Plugged in", POWER),
            None => return,
        };
        if let Some(u) = crate::ui() {
            let title = format!("{} · {}%", text(title), s.percent);
            u.push.activity(
                &[
                    title.as_str(),
                    ARG_ID,
                    CARD_ID,
                    ARG_ICON,
                    BATTERY_ICON,
                    ARG_TONE,
                    tone,
                    ARG_DURATION,
                    DURATION,
                ]
                .map(str::to_owned),
            );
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
        let discharging = cached(self.session, ON_BATTERY, g_variant_get_boolean) == Some(TRUE);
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

pub(super) unsafe extern "C" fn toggle(item: Obj, _: Obj) {
    let Some(u) = controls() else { return };
    let on = gtk_check_menu_item_get_active(item) == TRUE;
    if u.alerts.get() == on {
        return;
    }
    if !crate::opening::save_choice(FILE, if on { ON } else { OFF }) {
        gtk_check_menu_item_set_active(item, u.alerts.get() as Int);
        return;
    }
    u.alerts.set(on);
    u.update_power_watch();
    if let Some(power) = u.power.borrow().as_ref() {
        power.baseline();
    }
}

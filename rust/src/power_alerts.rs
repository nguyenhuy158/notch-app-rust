use super::*;
use cocoa::base::BOOL;
use std::cell::Cell;

const PREF: &str = "alerts.battery";
const SETTINGS: &str = "x-apple.systempreferences:com.apple.Battery-Settings.extension";
const LOW: u8 = 20;
const CRITICAL: u8 = 10;
const OPTIMIZED: u8 = 80;
const FULL: u8 = 100;
const PLUG_SECONDS: f64 = 3.2;
const LOW_SECONDS: f64 = 6.;
const CRITICAL_SECONDS: f64 = 9.;
const FULL_SECONDS: f64 = 4.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Status {
    pub(crate) percent: u8,
    pub(crate) ac: bool,
    pub(crate) charging: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alert {
    Low,
    Critical,
    Full,
    Optimized,
}
#[derive(Clone, Copy, Default)]
struct History {
    low: bool,
    critical: bool,
    full: bool,
    charging: bool,
}
impl History {
    fn initial(s: Status) -> Self {
        Self {
            low: !s.ac && s.percent <= LOW,
            critical: !s.ac && s.percent <= CRITICAL,
            full: s.ac && (s.percent >= FULL || !s.charging),
            charging: s.charging,
        }
    }
    fn observe(&mut self, s: Status) -> Option<Alert> {
        let previous = std::mem::replace(&mut self.charging, s.charging);
        if s.ac {
            self.low = false;
            self.critical = false;
            if !self.full
                && (s.percent >= FULL || (previous && !s.charging && s.percent >= OPTIMIZED))
            {
                self.full = true;
                return Some(if s.percent >= FULL {
                    Alert::Full
                } else {
                    Alert::Optimized
                });
            }
        } else {
            self.full = false;
            if s.percent <= CRITICAL && !self.critical {
                self.critical = true;
                self.low = true;
                return Some(Alert::Critical);
            }
            if s.percent <= LOW && !self.low {
                self.low = true;
                return Some(Alert::Low);
            }
        }
        None
    }
}
thread_local! {static AC:Cell<Option<bool>>=const{Cell::new(None)};static HISTORY:Cell<Option<History>>=const{Cell::new(None)};static WATCH:Cell<id>=const{Cell::new(nil)};static WING:Cell<bool>=const{Cell::new(false)};static TARGET:Cell<id>=const{Cell::new(nil)};static ACTIVE:Cell<bool>=const{Cell::new(false)};}
unsafe fn ns(value: &str) -> id {
    let s = NSString::alloc(nil).init_str(value);
    msg_send![s, autorelease]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn enabled() -> bool {
    let value: id = msg_send![defaults(),objectForKey:ns(PREF)];
    value == nil || {
        let on: BOOL = msg_send![value, boolValue];
        on == YES
    }
}
extern "C" fn open(_: &Object, _: Sel, _: id) {
    unsafe {
        let url: id = msg_send![class!(NSURL),URLWithString:ns(SETTINGS)];
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: BOOL = msg_send![ws,openURL:url];
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let on: isize = msg_send![sender, state];
        let _: () = msg_send![defaults(),setBool:if on==0{NO}else{YES} forKey:ns(PREF)];
        HISTORY.set(None);
        if on == 0 {
            focus::clear_alert_for(target())
        }
        sync();
    }
}
unsafe fn target() -> id {
    if TARGET.get() == nil {
        let mut c = ClassDecl::new("RoostPowerAlerts", class!(NSObject)).unwrap();
        c.add_method(
            sel!(openBatterySettings:),
            open as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(
            sel!(toggleBatteryAlerts:),
            toggle as extern "C" fn(&Object, Sel, id),
        );
        TARGET.set(msg_send![c.register(), new]);
    }
    TARGET.get()
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Cảnh báo pin yếu và pin đầy","Low battery and full charge alerts") target:target() action:sel!(toggleBatteryAlerts:)];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![root,addSubview:b];
}
unsafe fn show(s: Status, alert: Alert) {
    let l = language::localized;
    let (title, body, icon, action, duration) = match alert {
        Alert::Low | Alert::Critical => (
            l(
                &format!("Pin yếu · {}%", s.percent),
                &format!("Battery low · {}%", s.percent),
            ),
            l(
                "Bật Chế độ nguồn điện thấp hoặc cắm sạc.",
                "Turn on Low Power Mode or plug in your charger.",
            ),
            "battery.25percent",
            target(),
            if alert == Alert::Critical {
                CRITICAL_SECONDS
            } else {
                LOW_SECONDS
            },
        ),
        Alert::Full => (
            l("Pin đã đầy", "Battery full"),
            l("Bạn có thể rút sạc.", "You can unplug the charger."),
            "battery.100percent",
            nil,
            FULL_SECONDS,
        ),
        Alert::Optimized => (
            l(
                &format!("Đã sạc tới {}%", s.percent),
                &format!("Charged to {}%", s.percent),
            ),
            l(
                "macOS dừng ở mức này để pin bền hơn.",
                "macOS holds the charge here to protect the battery.",
            ),
            "battery.75percent",
            nil,
            FULL_SECONDS,
        ),
    };
    focus::show_alert(
        title,
        body,
        icon,
        action,
        sel!(openBatterySettings:),
        duration,
    );
}
fn plugged(previous: Option<bool>, next: Option<Status>) -> Option<Status> {
    next.filter(|s| previous == Some(false) && s.ac)
}
unsafe fn receive(status: Option<Status>) {
    let previous = AC.replace(status.map(|s| s.ac));
    if let Some(s) = plugged(previous, status) {
        input_source::show(
            input_source::Peek::Charge {
                percent: s.percent,
                charging: s.charging,
            },
            PLUG_SECONDS,
        );
    }
    if enabled() {
        if let Some(s) = status {
            if s.ac {
                focus::clear_alert_for(target())
            }
            let mut h = HISTORY.get().unwrap_or_else(|| History::initial(s));
            let alert = h.observe(s);
            HISTORY.set(Some(h));
            if let Some(alert) = alert {
                show(s, alert)
            }
        } else {
            HISTORY.set(None);
        }
    }
    if WING.get() {
        wings::choices::power_changed(status.map(|s| (s.percent, s.ac)))
    }
}
extern "C" fn changed(_: *mut std::ffi::c_void) {
    unsafe {
        receive(system::battery_status());
    }
}
unsafe fn sync() {
    if !ACTIVE.get() {
        return;
    }
    if WATCH.get() == nil {
        WATCH.set(awake::watch_power(changed));
    }
    receive(system::battery_status());
}
pub(crate) unsafe fn wing_selected(selected: bool) {
    if WING.replace(selected) != selected {
        sync();
    }
}
pub(crate) unsafe fn start() {
    ACTIVE.set(true);
    sync();
}
#[test]
fn thresholds_once_per_discharge_and_charge() {
    let status = |percent, ac, charging| Status {
        percent,
        ac,
        charging,
    };
    let mut h = History::initial(status(16, false, false));
    for (sample, expected) in [
        (status(16, false, false), None),
        (status(10, false, false), Some(Alert::Critical)),
        (status(7, false, false), None),
        (status(37, true, true), None),
        (status(80, true, false), Some(Alert::Optimized)),
        (status(100, true, false), None),
        (status(31, false, false), None),
        (status(19, false, false), Some(Alert::Low)),
        (status(10, false, false), Some(Alert::Critical)),
        (status(99, true, true), None),
        (status(100, true, false), Some(Alert::Full)),
    ] {
        assert_eq!(h.observe(sample), expected);
    }
}

#[test]
fn charging_peek_only_on_a_new_ac_connection() {
    let s = Status {
        percent: 47,
        ac: true,
        charging: false,
    };
    assert_eq!(plugged(None, Some(s)), None);
    assert_eq!(plugged(Some(true), Some(s)), None);
    assert_eq!(plugged(Some(false), Some(s)), Some(s));
    assert_eq!(plugged(Some(false), None), None);
}

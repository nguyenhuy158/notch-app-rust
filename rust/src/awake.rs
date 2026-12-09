use crate::language::{is_vietnamese, localized};
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::NSString;
use objc::declare::ClassDecl;
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;
use std::ffi::{c_void, CStr};
use std::ptr::null_mut;

const DISPLAY_ASSERTION: &str = "PreventUserIdleDisplaySleep";
const REASON: &str = "Notch keep awake";
const LEVEL_ON: u32 = 255;
const MINUTES_PER_HOUR: i64 = 60;
const SECONDS_PER_MINUTE: f64 = 60.;
const PRESETS: [i64; 6] = [15, 30, 60, 120, 240, 480];
const EXTEND_MINUTES: i64 = 15;
const WARN_BEFORE: f64 = 120.;
const WARN_DURATION: f64 = 10.;
const OFF_DURATION: f64 = 4.;
const WARN_SYMBOL: &str = "cup.and.saucer.fill";
const OFF_SYMBOL: &str = "cup.and.saucer";
const WORK_END: &str = "awake.workEnd";
const DEFAULT_END: i64 = 18 * MINUTES_PER_HOUR;
const LOW_BATTERY: &str = "awake.stopLowBattery";
const STOP_ON_LID: &str = "awake.stopLid";
const LOW_PERCENT: i64 = 10;
const MINUTES_PER_DAY: i64 = 24 * MINUTES_PER_HOUR;
const NO_ASSERTION: u32 = 0;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(kind: id, level: u32, name: id, out: *mut u32) -> i32;
    fn IOPMAssertionRelease(assertion: u32) -> i32;
    fn IOPSNotificationCreateRunLoopSource(
        callback: extern "C" fn(*mut c_void),
        ctx: *mut c_void,
    ) -> id;
    fn IOPSCopyPowerSourcesInfo() -> id;
    fn IOPSCopyPowerSourcesList(info: id) -> id;
    fn IOPSGetPowerSourceDescription(info: id, source: id) -> id;
    fn IOPSGetProvidingPowerSourceType(info: id) -> id;
    fn IOServiceGetMatchingService(port: u32, props: id) -> u32;
    fn IOServiceMatching(name: *const libc::c_char) -> id;
    fn IORegistryEntryCreateCFProperty(service: u32, key: id, allocator: id, opts: u32) -> id;
    fn IOObjectRelease(service: u32) -> i32;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(obj: id);
    fn CFRunLoopGetMain() -> id;
    fn CFRunLoopAddSource(runloop: id, source: id, mode: id);
    fn CFRunLoopSourceInvalidate(source: id);
    static kCFRunLoopCommonModes: id;
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSWorkspaceApplicationKey: id;
    static NSWorkspaceDidTerminateApplicationNotification: id;
    static NSWorkspaceWillSleepNotification: id;
    static NSApplicationWillTerminateNotification: id;
    static NSApplicationDidChangeScreenParametersNotification: id;
}
#[derive(Clone, Copy, Default)]
struct Session {
    assertion: u32,
    end: Option<f64>,
    pid: Option<i32>,
    timer: id,
    warning: id,
    power_source: id,
}
thread_local! {
    static SESSION:Cell<Session>=Cell::new(Session::default());
    static HANDLER:Cell<id>=const{Cell::new(nil)};
}
unsafe fn string(s: &str) -> id {
    let a = NSString::alloc(nil).init_str(s);
    msg_send![a, autorelease]
}
unsafe fn rust_string(s: id) -> Option<String> {
    if s == nil {
        return None;
    }
    let ptr: *const libc::c_char = msg_send![s, UTF8String];
    if ptr.is_null() {
        None
    } else {
        Some(CStr::from_ptr(ptr).to_string_lossy().into_owned())
    }
}
unsafe fn l<'a>(vi: &'a str, en: &'a str) -> &'a str {
    if is_vietnamese() {
        vi
    } else {
        en
    }
}
unsafe fn pref(key: &str) -> id {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    msg_send![defaults,objectForKey:string(key)]
}
unsafe fn enabled(key: &str) -> bool {
    let n = pref(key);
    n == nil || {
        let value: BOOL = msg_send![n, boolValue];
        value == YES
    }
}
unsafe fn now() -> f64 {
    msg_send![class!(NSDate), timeIntervalSinceReferenceDate]
}
pub fn active() -> bool {
    SESSION.get().assertion != NO_ASSERTION
}
fn remaining(end: f64, at: f64) -> i64 {
    ((end - at).max(0.) / SECONDS_PER_MINUTE).ceil() as i64
}
pub unsafe fn status() -> String {
    let s = SESSION.get();
    if !active() {
        l("Đang tắt", "Off").into()
    } else if let Some(pid) = s.pid {
        let app: id =
            msg_send![class!(NSRunningApplication),runningApplicationWithProcessIdentifier:pid];
        let name = if app == nil {
            None
        } else {
            rust_string(msg_send![app, localizedName])
        }
        .unwrap_or_else(|| "App".into());
        if is_vietnamese() {
            format!("Giữ thức tới khi {name} thoát")
        } else {
            format!("Awake until {name} quits")
        }
    } else if let Some(end) = s.end {
        let m = remaining(end, now());
        let t = if m >= MINUTES_PER_HOUR {
            format!("{}:{:02}", m / MINUTES_PER_HOUR, m % MINUTES_PER_HOUR)
        } else {
            format!("{m}{}", l("p", "m"))
        };
        if is_vietnamese() {
            format!("Giữ thức, còn {t}")
        } else {
            format!("Awake, {t} left")
        }
    } else {
        l("Giữ thức tới khi bạn tắt", "Awake until you turn it off").into()
    }
}
unsafe fn invalidate(timer: id) {
    if timer != nil {
        let _: () = msg_send![timer, invalidate];
        let _: () = msg_send![timer, release];
    }
}
pub(crate) unsafe fn watch_power(callback: extern "C" fn(*mut c_void)) -> id {
    let source = IOPSNotificationCreateRunLoopSource(callback, null_mut());
    if source != nil {
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
    }
    source
}
pub(crate) unsafe fn unwatch_power(source: id) {
    if source != nil {
        CFRunLoopSourceInvalidate(source);
        CFRelease(source);
    }
}
unsafe fn stop() {
    let session = SESSION.replace(Session::default());
    invalidate(session.timer);
    invalidate(session.warning);
    if session.assertion != NO_ASSERTION {
        crate::focus::clear_alert_for(handler());
    }
    unwatch_power(session.power_source);
    if session.assertion != NO_ASSERTION {
        IOPMAssertionRelease(session.assertion);
        crate::tabs::refresh_awake_button();
        crate::wings::choices::refresh();
    }
}
unsafe fn stop_with_reason(reason: id) {
    if !active() {
        return;
    }
    stop();
    crate::focus::show_alert(
        localized("Đã tắt giữ máy thức", "Keep awake is off"),
        reason,
        OFF_SYMBOL,
        nil,
        sel!(awakeOff:),
        OFF_DURATION,
    );
}
unsafe fn one_shot(h: id, action: Sel, delay: f64) -> id {
    let timer: id = msg_send![class!(NSTimer),timerWithTimeInterval:delay target:h selector:action userInfo:nil repeats:NO];
    let loop_: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![loop_,addTimer:timer forMode:kCFRunLoopCommonModes];
    msg_send![timer, retain]
}
extern "C" fn warn(_: &Object, _: Sel, timer: id) {
    unsafe {
        if !active() || timer != SESSION.get().warning {
            return;
        }
        crate::focus::show_alert(
            localized("Sắp hết giữ máy thức · 2 phút", "Keep awake ends in 2 min"),
            localized(
                "Bấm vào đây để thêm 15 phút.",
                "Click here to add 15 minutes.",
            ),
            WARN_SYMBOL,
            handler(),
            sel!(awakeExtend:),
            WARN_DURATION,
        );
    }
}

unsafe fn start_session(end: Option<f64>, pid: Option<i32>) -> bool {
    if end.is_some_and(|e| e <= now()) {
        return false;
    }
    if let Some(watch) = pid {
        let app: id =
            msg_send![class!(NSRunningApplication),runningApplicationWithProcessIdentifier:watch];
        if app == nil {
            return false;
        }
    }
    let h = handler();
    let mut state = SESSION.get();
    if state.assertion == NO_ASSERTION {
        let result = IOPMAssertionCreateWithName(
            string(DISPLAY_ASSERTION),
            LEVEL_ON,
            string(REASON),
            &mut state.assertion,
        );
        if result != 0 || state.assertion == NO_ASSERTION {
            eprintln!("Unable to keep screen awake ({result})");
            return false;
        }
        state.power_source = watch_power(power_changed);
    }
    invalidate(state.timer);
    invalidate(state.warning);
    crate::focus::clear_alert_for(h);
    state.warning = nil;
    state.timer = nil;
    state.pid = pid;
    state.end = end;
    if let Some(end) = end {
        let delay = (end - now()).max(0.);
        state.timer = one_shot(h, sel!(awakeExpired:), delay);
        let warning_delay = delay - WARN_BEFORE;
        if warning_delay > 1. {
            state.warning = one_shot(h, sel!(awakeWarn:), warning_delay);
        }
    }
    SESSION.set(state);
    power_changed(null_mut());
    if active() {
        check_lid(&*h, sel!(awakeScreenChanged:), nil);
        crate::tabs::refresh_awake_button();
        crate::wings::choices::refresh();
    }
    active()
}
unsafe fn is_low_battery() -> bool {
    let info = IOPSCopyPowerSourcesInfo();
    if info == nil {
        return false;
    }
    let source = IOPSGetProvidingPowerSourceType(info);
    let ac = source != nil && {
        let matches: BOOL = msg_send![source,isEqualToString:string("AC Power")];
        matches == YES
    };
    let sources = IOPSCopyPowerSourcesList(info);
    let mut low = false;
    if !ac && sources != nil {
        let count: usize = msg_send![sources, count];
        for index in 0..count {
            let item: id = msg_send![sources,objectAtIndex:index];
            let props = IOPSGetPowerSourceDescription(info, item);
            if props == nil {
                continue;
            }
            let ty: id = msg_send![props,objectForKey:string("Type")];
            if ty == nil {
                continue;
            }
            let internal: BOOL = msg_send![ty,isEqualToString:string("InternalBattery")];
            if internal == NO {
                continue;
            }
            let cur: id = msg_send![props,objectForKey:string("Current Capacity")];
            let max: id = msg_send![props,objectForKey:string("Max Capacity")];
            if cur != nil && max != nil {
                let cur: i64 = msg_send![cur, longLongValue];
                let max: i64 = msg_send![max, longLongValue];
                low = max > 0 && cur * 100 / max <= LOW_PERCENT;
            }
            break;
        }
    }
    if sources != nil {
        CFRelease(sources);
    }
    CFRelease(info);
    low
}
extern "C" fn power_changed(_: *mut c_void) {
    unsafe {
        if active() && enabled(LOW_BATTERY) && is_low_battery() {
            stop_with_reason(localized(
                "Pin yếu, máy được phép ngủ để giữ pin.",
                "Battery is low, your Mac can sleep again.",
            ))
        }
    }
}
extern "C" fn check_lid(_: &Object, _: Sel, _: id) {
    unsafe {
        if !active() || !enabled(STOP_ON_LID) {
            return;
        }
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if service == 0 {
            return;
        }
        let state = IORegistryEntryCreateCFProperty(service, string("AppleClamshellState"), nil, 0);
        IOObjectRelease(service);
        if state == nil {
            return;
        }
        let closed: BOOL = msg_send![state, boolValue];
        CFRelease(state);
        if closed == NO {
            return;
        }
        let screens: id = msg_send![class!(NSScreen), screens];
        let count: usize = msg_send![screens, count];
        for i in 0..count {
            let screen: id = msg_send![screens,objectAtIndex:i];
            let d: id = msg_send![screen, deviceDescription];
            let n: id = msg_send![d,objectForKey:string("NSScreenNumber")];
            if n == nil {
                continue;
            }
            let num: u32 = msg_send![n, unsignedIntValue];
            if CGDisplayIsBuiltin(num) == 0 {
                return;
            }
        }
        stop_with_reason(localized("Bạn đã gập máy.", "The lid was closed."));
    }
}
extern "C" fn expired(_: &Object, _: Sel, timer: id) {
    unsafe {
        if active() && timer == SESSION.get().timer {
            stop_with_reason(localized(
                "Đã hết thời gian giữ thức.",
                "The keep awake time is up.",
            ))
        }
    }
}
extern "C" fn turn_off(_: &Object, _: Sel, _: id) {
    unsafe { stop() }
}
extern "C" fn timed(_: &Object, _: Sel, item: id) {
    unsafe {
        let duration: isize = msg_send![item, tag];
        start_session(Some(now() + duration as f64 * SECONDS_PER_MINUTE), None);
    }
}
extern "C" fn extend(_: &Object, _: Sel, _: id) {
    unsafe {
        let base = SESSION.get().end.unwrap_or_else(|| now()).max(now());
        start_session(
            Some(base + EXTEND_MINUTES as f64 * SECONDS_PER_MINUTE),
            SESSION.get().pid,
        );
    }
}
extern "C" fn indefinite(_: &Object, _: Sel, _: id) {
    unsafe {
        start_session(None, None);
    }
}
extern "C" fn until_app(_: &Object, _: Sel, item: id) {
    unsafe {
        let app: id = msg_send![item, representedObject];
        if app == nil {
            return;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        start_session(None, Some(pid));
    }
}
extern "C" fn terminated(_: &Object, _: Sel, note: id) {
    unsafe {
        let Some(watch) = SESSION.get().pid else {
            return;
        };
        let data: id = msg_send![note, userInfo];
        let app: id = msg_send![data,objectForKey:NSWorkspaceApplicationKey];
        if app != nil {
            let pid: i32 = msg_send![app, processIdentifier];
            if pid == watch {
                let name =
                    rust_string(msg_send![app, localizedName]).unwrap_or_else(|| "App".into());
                stop_with_reason(string(&if is_vietnamese() {
                    format!("{name} đã thoát.")
                } else {
                    format!("{name} quit.")
                }))
            }
        }
    }
}
unsafe fn work_end() -> (i64, Option<f64>) {
    let pref = pref(WORK_END);
    let m: i64 = if pref == nil {
        DEFAULT_END
    } else {
        msg_send![pref, longLongValue]
    };
    let m = m.clamp(0, MINUTES_PER_DAY - 1);
    let calendar: id = msg_send![class!(NSCalendar), currentCalendar];
    let today: id = msg_send![class!(NSDate), date];
    let end: id = msg_send![calendar,dateBySettingHour:(m/MINUTES_PER_HOUR) minute:(m%MINUTES_PER_HOUR) second:0isize ofDate:today options:0usize];
    if end == nil {
        return (m, None);
    }
    let same: BOOL = msg_send![calendar,isDate:today inSameDayAsDate:end];
    let stamp: f64 = msg_send![end, timeIntervalSinceReferenceDate];
    (m, (same == YES && stamp > now()).then_some(stamp))
}
extern "C" fn end_of_day(_: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(end) = work_end().1 {
            start_session(Some(end), None);
        }
    }
}
unsafe fn add(menu: id, title: id, action: Sel) -> id {
    let item: id = msg_send![menu,addItemWithTitle:title action:action keyEquivalent:string("")];
    let _: () = msg_send![item,setTarget:handler()];
    item
}
unsafe fn separator(menu: id) {
    let sep: id = msg_send![class!(NSMenuItem), separatorItem];
    let _: () = msg_send![menu,addItem:sep];
}
unsafe fn empty_menu() -> id {
    let value: id = msg_send![class!(NSMenu), new];
    let _: () = msg_send![value,setAutoenablesItems:NO];
    msg_send![value, autorelease]
}
extern "C" fn build_menu(_: &Object, _: Sel, menu: id) {
    unsafe {
        let _: () = msg_send![menu, removeAllItems];
        let status = add(menu, string(&status()), sel!(awakeOff:));
        let _: () = msg_send![status,setEnabled:NO];
        if active() {
            if SESSION.get().end.is_some() {
                add(
                    menu,
                    localized("Thêm 15 phút", "Add 15 minutes"),
                    sel!(awakeExtend:),
                );
            }
            add(
                menu,
                localized("Tắt giữ máy thức", "Turn off"),
                sel!(awakeOff:),
            );
        }
        separator(menu);
        for m in PRESETS {
            let title = if m < MINUTES_PER_HOUR {
                format!("{} {}", m, l("phút", "min"))
            } else {
                let n = m / MINUTES_PER_HOUR;
                format!("{} {}", n, l("giờ", if n == 1 { "hour" } else { "hours" }))
            };
            let item = add(menu, string(&title), sel!(awakeTimed:));
            let _: () = msg_send![item,setTag:m as isize];
        }
        add(
            menu,
            localized("Tới khi tắt", "Until turned off"),
            sel!(awakeIndefinite:),
        );
        let (mins, end) = work_end();
        let end_item = add(
            menu,
            string(&format!(
                "{} ({}:{:02})",
                l("Tới giờ hết làm", "Until end of workday"),
                mins / MINUTES_PER_HOUR,
                mins % MINUTES_PER_HOUR
            )),
            sel!(awakeWorkEnd:),
        );
        let _: () = msg_send![end_item,setEnabled:if end.is_some(){YES}else{NO}];
        let sub = empty_menu();
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let running: id = msg_send![ws, runningApplications];
        let count: usize = msg_send![running, count];
        let mut apps = Vec::new();
        for index in 0..count {
            let app: id = msg_send![running,objectAtIndex:index];
            let policy: isize = msg_send![app, activationPolicy];
            let pid: i32 = msg_send![app, processIdentifier];
            if policy == 0 && pid != std::process::id() as i32 {
                let name =
                    rust_string(msg_send![app, localizedName]).unwrap_or_else(|| "App".to_string());
                apps.push((name, app));
            }
        }
        apps.sort_by(|(a, _), (b, _)| a.cmp(b));
        for (name, app) in apps {
            let item = add(sub, string(&name), sel!(awakeUntilApp:));
            let _: () = msg_send![item,setRepresentedObject:app];
        }
        let app_item = add(
            menu,
            localized("Tới khi app thoát", "Until an app quits"),
            sel!(awakeUntilApp:),
        );
        let _: () = msg_send![app_item,setSubmenu:sub];
    }
}
unsafe fn handler() -> id {
    let existing = HANDLER.get();
    if existing != nil {
        return existing;
    }
    let mut class = ClassDecl::new("RoostRustKeepAwake", class!(NSObject)).unwrap();
    for (sel, imp) in [
        (
            sel!(menuNeedsUpdate:),
            build_menu as extern "C" fn(&Object, Sel, id),
        ),
        (sel!(awakeOff:), turn_off),
        (sel!(awakeTimed:), timed),
        (sel!(awakeExtend:), extend),
        (sel!(awakeIndefinite:), indefinite),
        (sel!(awakeWorkEnd:), end_of_day),
        (sel!(awakeUntilApp:), until_app),
        (sel!(awakeExpired:), expired),
        (sel!(awakeWarn:), warn),
        (sel!(awakeAppQuit:), terminated),
        (sel!(awakeScreenChanged:), check_lid),
    ] {
        class.add_method(sel, imp);
    }
    let obj: id = msg_send![class.register(), new];
    HANDLER.set(obj);
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let ws_center: id = msg_send![ws, notificationCenter];
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    for (center, name, sel) in [
        (
            ws_center,
            NSWorkspaceDidTerminateApplicationNotification,
            sel!(awakeAppQuit:),
        ),
        (
            ws_center,
            NSWorkspaceWillSleepNotification,
            sel!(awakeScreenChanged:),
        ),
        (
            center,
            NSApplicationDidChangeScreenParametersNotification,
            sel!(awakeScreenChanged:),
        ),
        (
            center,
            NSApplicationWillTerminateNotification,
            sel!(awakeOff:),
        ),
    ] {
        let _: () = msg_send![center,addObserver:obj selector:sel name:name object:nil];
    }
    obj
}
pub unsafe fn start() {
    handler();
}
pub unsafe fn menu() -> id {
    let menu = empty_menu();
    let obj = handler();
    let _: () = msg_send![menu,setDelegate:obj];
    build_menu(&*obj, sel!(menuNeedsUpdate:), menu);
    menu
}

#[test]
fn remaining_minutes_rounds_up() {
    assert_eq!(remaining(10., 20.), 0);
    assert_eq!(remaining(80.1, 20.), 2);
}

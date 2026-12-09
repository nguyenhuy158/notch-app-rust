use super::*;
use cocoa::base::BOOL;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Peek {
    Language(bool),
    CapsLock(bool),
    Hud(crate::hud::Level),
    Charge { percent: u8, charging: bool },
}
impl Peek {
    pub(crate) fn keyboard(self) -> Option<(bool, &'static str, &'static str)> {
        match self {
            Self::Language(true) => Some((true, "keyboard", "V")),
            Self::Language(false) => Some((false, "keyboard", "E")),
            Self::CapsLock(true) => Some((true, "capslock.fill", "ON")),
            Self::CapsLock(false) => Some((false, "capslock", "OFF")),
            Self::Charge { .. } | Self::Hud(_) => None,
        }
    }
    pub(crate) fn width(self) -> f64 {
        const CHARGE_WIDTH: f64 = 80.;
        if matches!(self, Self::Charge { .. } | Self::Hud(_)) {
            CHARGE_WIDTH
        } else {
            WIDTH
        }
    }
}
const PREF: &str = "alerts.inputSource";
const HIT_SETTINGS: &str = "com.apple.HIToolbox";
const SELECTED: &str = "AppleSelectedInputSources";
const KIND: &str = "InputSourceKind";
const NON_KEYBOARD: &str = "Non Keyboard Input Method";
const IDENTIFIERS: [&str; 3] = ["Bundle ID", "Input Mode", "KeyboardLayout Name"];
const VI_PREFIX: &str = "vi";
const VI_NAME: &str = "Vietnamese";
const SETTLE: f64 = 0.3;
const DURATION: f64 = 1.6;
pub(super) const WIDTH: f64 = 46.;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISNotifySelectedKeyboardInputSourceChanged: id;
    static kTISPropertyInputSourceLanguages: id;
    static kTISPropertyInputSourceID: id;
    fn TISCopyCurrentKeyboardInputSource() -> id;
    fn TISGetInputSourceProperty(source: id, property: id) -> id;
    fn IsSecureEventInputEnabled() -> u8;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFPreferencesAppSynchronize(app: id) -> u8;
    fn CFPreferencesCopyAppValue(key: id, app: id) -> id;
    fn CFRelease(value: id);
}
thread_local! {
 static LAST:Cell<bool>=const{Cell::new(false)};
 static PEEK:Cell<Option<Peek>>=const{Cell::new(None)};
 static PENDING:Cell<id>=const{Cell::new(nil)};
 static HIDE:Cell<id>=const{Cell::new(nil)};
 static TARGET:Cell<id>=const{Cell::new(nil)};
}
unsafe fn ns(value: &str) -> id {
    let s = NSString::alloc(nil).init_str(value);
    msg_send![s, autorelease]
}
unsafe fn kind(v: id, class: &Class) -> bool {
    v != nil && {
        let yes: BOOL = msg_send![v,isKindOfClass:class];
        yes == YES
    }
}
unsafe fn includes(v: id) -> bool {
    kind(v, class!(NSString)) && {
        let yes: BOOL = msg_send![v,containsString:ns(VI_NAME)];
        yes == YES
    }
}
unsafe fn current() -> bool {
    let source = TISCopyCurrentKeyboardInputSource();
    if source == nil {
        return false;
    }
    let langs = TISGetInputSourceProperty(source, kTISPropertyInputSourceLanguages);
    let first = if kind(langs, class!(NSArray)) {
        msg_send![langs, firstObject]
    } else {
        nil
    };
    let vi = kind(first, class!(NSString)) && {
        let b: BOOL = msg_send![first,hasPrefix:ns(VI_PREFIX)];
        b == YES
    } || includes(TISGetInputSourceProperty(source, kTISPropertyInputSourceID));
    CFRelease(source);
    vi
}
unsafe fn selected() -> Option<bool> {
    let app = ns(HIT_SETTINGS);
    CFPreferencesAppSynchronize(app);
    let prefs = CFPreferencesCopyAppValue(ns(SELECTED), app);
    if prefs == nil {
        return None;
    }
    let mut found = None;
    if kind(prefs, class!(NSArray)) {
        let count: usize = msg_send![prefs, count];
        for i in 0..count {
            let d: id = msg_send![prefs,objectAtIndex:i];
            if !kind(d, class!(NSDictionary)) {
                continue;
            }
            let get = |key: &str| -> id { msg_send![d,objectForKey:ns(key)] };
            let group = get(KIND);
            if kind(group, class!(NSString)) {
                let b: BOOL = msg_send![group,isEqualToString:ns(NON_KEYBOARD)];
                if b == YES {
                    continue;
                }
            }
            if IDENTIFIERS.iter().any(|key| includes(get(key))) {
                found = Some(true);
                break;
            }
            found = Some(false);
        }
    }
    CFRelease(prefs);
    found
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn enabled() -> bool {
    let v: id = msg_send![defaults(),objectForKey:ns(PREF)];
    v == nil || {
        let b: BOOL = msg_send![v, boolValue];
        b == YES
    }
}
pub(crate) fn peek() -> Option<Peek> {
    PEEK.get()
}
pub(crate) unsafe fn show(value: Peek, duration: f64) {
    if tabs::is_collapsed() {
        PEEK.set(Some(value));
        wings::choices::refresh();
        HIDE.with(|t| restart(t, duration, sel!(hidePeek:)));
    }
}
pub(crate) unsafe fn clear_caps() {
    if matches!(peek(), Some(Peek::CapsLock(_))) {
        PEEK.set(None);
        wings::choices::refresh();
    }
}
fn accepts(last: bool, now: bool, choice: Option<bool>, secure: bool) -> bool {
    !secure && now != last && choice.is_none_or(|v| v == now)
}
unsafe fn restart(timer: &Cell<id>, duration: f64, action: Sel) {
    let old = timer.replace(nil);
    if old != nil {
        let _: () = msg_send![old, invalidate];
    }
    let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:duration target:TARGET.get() selector:action userInfo:nil repeats:NO];
    timer.set(t);
}
extern "C" fn changed(_: &Object, _: Sel, _: id) {
    unsafe {
        PENDING.with(|t| restart(t, SETTLE, sel!(settled:)));
    }
}
extern "C" fn settled(_: &Object, _: Sel, _: id) {
    unsafe {
        PENDING.set(nil);
        if IsSecureEventInputEnabled() != 0 {
            return;
        }
        let now = current();
        if now == LAST.get() || !accepts(LAST.get(), now, selected(), false) {
            return;
        }
        LAST.set(now);
        if enabled() {
            show(Peek::Language(now), DURATION);
        }
    }
}
extern "C" fn hide(_: &Object, _: Sel, _: id) {
    unsafe {
        HIDE.set(nil);
        if PEEK.take().is_some() {
            wings::choices::refresh();
        }
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let on: isize = msg_send![sender, state];
        let _: () = msg_send![defaults(),setBool:if on==0{NO}else{YES} forKey:ns(PREF)];
        if on == 0 && matches!(peek(), Some(Peek::Language(_))) {
            PEEK.set(None);
            wings::choices::refresh();
        }
    }
}
pub(crate) unsafe fn start() {
    let mut c = ClassDecl::new("RoostInputSourcePeek", class!(NSObject)).unwrap();
    for (s, f) in [
        (
            sel!(inputChanged:),
            changed as extern "C" fn(&Object, Sel, id),
        ),
        (sel!(settled:), settled),
        (sel!(hidePeek:), hide),
        (sel!(toggleInputPeek:), toggle),
    ] {
        c.add_method(s, f)
    }
    let target: id = msg_send![c.register(), new];
    TARGET.set(target);
    LAST.set(current());
    let center: id = msg_send![class!(NSDistributedNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:target selector:sel!(inputChanged:) name:kTISNotifySelectedKeyboardInputSourceChanged object:nil];
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Đổi bộ gõ tiếng Việt","Vietnamese input switch") target:TARGET.get() action:sel!(toggleInputPeek:)];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}
#[test]
fn only_settled_user_language_changes_are_visible() {
    assert!(accepts(false, true, Some(true), false));
    assert!(accepts(true, false, None, false));
    assert!(!accepts(false, false, None, false));
    assert!(!accepts(true, false, Some(true), false));
    assert!(!accepts(true, false, None, true));
}

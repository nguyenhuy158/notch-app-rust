use crate::{focus, language::localized};
use cocoa::base::{id, nil, BOOL, NO, YES};
use objc::{
    class,
    declare::ClassDecl,
    msg_send,
    runtime::{Class, Object, Sel},
    sel, sel_impl,
};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(180);
const ESC_GAP: Duration = Duration::from_secs(2);
const ESC_COUNT: u8 = 5;
const ESC: i64 = 53;
const KEY_DOWN: u32 = 10;
const SYSTEM: u32 = 14;
const TAP_TIMEOUT: u32 = u32::MAX - 1;
const TAP_INTERRUPTED: u32 = u32::MAX;
const KEYCODE: u32 = 9;
const REPEAT: u32 = 8;
const AUX_KEYS: i16 = 8;
const AUX_DOWN: isize = 0x0a00;
const STATE_MASK: isize = 0xff00;
const SESSION_TAP: u32 = 1;
const AT_HEAD: u32 = 0;
const ACTIVE_FILTER: u32 = 0;
pub(super) const SYMBOL: &str = "keyboard";
const ERROR_SECONDS: f64 = 5.;
const HANDLER: &str = "RoostKeyboardCleaner";

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(options: id) -> bool;
    static kAXTrustedCheckOptionPrompt: id;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        location: u32,
        place: u32,
        options: u32,
        mask: u64,
        call: extern "C" fn(id, u32, id, id) -> id,
        user: id,
    ) -> id;
    fn CGEventTapEnable(tap: id, enabled: bool);
    fn CGEventGetIntegerValueField(event: id, field: u32) -> i64;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFMachPortCreateRunLoopSource(allocator: id, port: id, order: isize) -> id;
    fn CFMachPortInvalidate(port: id);
    fn CFRunLoopAddSource(run: id, source: id, mode: id);
    fn CFRunLoopRemoveSource(run: id, source: id, mode: id);
    fn CFRunLoopGetMain() -> id;
    fn CFRelease(object: id);
    static kCFRunLoopCommonModes: id;
}

#[derive(Clone, Copy)]
enum Input {
    Key { esc: bool, repeated: bool },
    Media { pressed: bool },
    Other,
    Interrupted,
}
#[derive(PartialEq, Debug)]
enum Decision {
    Pass,
    Consume,
    Reenable,
    EscapeUnlock,
    Expired,
}
struct Guard {
    deadline: Instant,
    last_escape: Option<Instant>,
    escapes: u8,
}
impl Guard {
    fn new(now: Instant) -> Self {
        Self {
            deadline: now + LIMIT,
            last_escape: None,
            escapes: 0,
        }
    }
    fn input(&mut self, now: Instant, input: Input) -> Decision {
        if now >= self.deadline {
            return Decision::Expired;
        }
        match input {
            Input::Key { esc, repeated } => {
                if esc && !repeated {
                    self.escapes = if self
                        .last_escape
                        .is_some_and(|last| now.duration_since(last) < ESC_GAP)
                    {
                        self.escapes + 1
                    } else {
                        1
                    };
                    self.last_escape = Some(now);
                    if self.escapes >= ESC_COUNT {
                        return Decision::EscapeUnlock;
                    }
                }
                Decision::Consume
            }
            Input::Media { pressed: true } => Decision::Consume,
            Input::Interrupted => Decision::Reenable,
            _ => Decision::Pass,
        }
    }
}
pub(crate) struct Tap {
    port: id,
    source: id,
}
impl Tap {
    unsafe fn create() -> Option<Self> {
        let mask = (1u64 << KEY_DOWN) | (1u64 << SYSTEM);
        Self::filtered(SESSION_TAP, mask, event)
    }
    pub(crate) unsafe fn filtered(location:u32, mask:u64, callback: extern "C" fn(id,u32,id,id)->id) -> Option<Self> {
        let port = CGEventTapCreate(location, AT_HEAD, ACTIVE_FILTER, mask, callback, nil);
        if port == nil {
            return None;
        }
        let source = CFMachPortCreateRunLoopSource(nil, port, 0);
        if source == nil {
            CFMachPortInvalidate(port);
            CFRelease(port);
            return None;
        }
        Some(Self { port, source })
    }
    pub(crate) unsafe fn resume(&self) { CGEventTapEnable(self.port,true); }
    pub(crate) unsafe fn start(&self) {
        CFRunLoopAddSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
        CGEventTapEnable(self.port, true);
    }
}
impl Drop for Tap {
    fn drop(&mut self) {
        unsafe {
            CGEventTapEnable(self.port, false);
            CFRunLoopRemoveSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.port);
            CFRelease(self.source);
            CFRelease(self.port);
        }
    }
}
struct Session {
    guard: Guard,
    tap: Option<Tap>,
    timer: id,
}
thread_local! {
    static SESSION:RefCell<Option<Session>>=const{RefCell::new(None)};
    static TARGET:id=unsafe{
        let cls=Class::get(HANDLER).unwrap_or_else(||{
            let mut cls=ClassDecl::new(HANDLER,class!(NSObject)).unwrap();
            cls.add_method(sel!(toggleCleaning:),toggle as extern "C" fn(&Object,Sel,id));
            cls.add_method(sel!(unlockCleaning:),unlock_action as extern "C" fn(&Object,Sel,id));
            cls.add_method(sel!(cleaningExpired:),expired as extern "C" fn(&Object,Sel,id));
            cls.add_method(sel!(validateMenuItem:),validate as extern "C" fn(&Object,Sel,id)->BOOL);
            cls.register()
        });
        msg_send![cls,new]
    };
}
fn target() -> id {
    TARGET.with(|t| *t)
}

unsafe fn handle(input: Input, now: Instant) -> bool {
    let action = SESSION.with_borrow_mut(|session| {
        let Some(s) = session else {
            return Decision::Pass;
        };
        let d = s.guard.input(now, input);
        if d == Decision::Reenable {
            if let Some(tap) = &s.tap {
                CGEventTapEnable(tap.port, true);
            }
        }
        d
    });
    if matches!(action, Decision::Expired | Decision::EscapeUnlock) {
        unlock();
    }
    matches!(action, Decision::Consume | Decision::EscapeUnlock)
}
extern "C" fn event(_: id, kind: u32, event: id, _: id) -> id {
    unsafe {
        let input = match kind {
            KEY_DOWN => Input::Key {
                esc: CGEventGetIntegerValueField(event, KEYCODE) == ESC,
                repeated: CGEventGetIntegerValueField(event, REPEAT) != 0,
            },
            SYSTEM => {
                let native: id = msg_send![class!(NSEvent),eventWithCGEvent:event];
                if native != nil && {
                    let st: i16 = msg_send![native, subtype];
                    st == AUX_KEYS
                } {
                    let bits: isize = msg_send![native, data1];
                    Input::Media {
                        pressed: bits & STATE_MASK == AUX_DOWN,
                    }
                } else {
                    Input::Other
                }
            }
            TAP_TIMEOUT | TAP_INTERRUPTED => Input::Interrupted,
            _ => Input::Other,
        };
        if handle(input, Instant::now()) {
            nil
        } else {
            event
        }
    }
}

unsafe fn unlock() {
    if let Some(session) = SESSION.replace(None) {
        let _: () = msg_send![session.timer, invalidate];
        drop(session);
        focus::clear_alert_for(target());
    }
}
extern "C" fn unlock_action(_: &Object, _: Sel, _: id) {
    unsafe { unlock() }
}
extern "C" fn expired(_: &Object, _: Sel, timer: id) {
    unsafe {
        if SESSION.with_borrow(|s| s.as_ref().is_some_and(|s| s.timer == timer)) {
            unlock();
        }
    }
}
pub unsafe fn repost() {
    let left = SESSION.with_borrow(|s| {
        s.as_ref()
            .map(|s| s.guard.deadline.saturating_duration_since(Instant::now()))
    });
    if let Some(left) = left {
        if left.is_zero() {
            unlock();
            return;
        }
        focus::show_alert(
            localized("Đang lau bàn phím", "Cleaning the keyboard"),
            localized(
                "Bấm hoặc Esc 5 lần để mở · Tự mở sau 3 phút",
                "Click or press Esc 5 times · Auto-unlocks in 3 min",
            ),
            SYMBOL,
            target(),
            sel!(unlockCleaning:),
            left.as_secs_f64(),
        );
    }
}
unsafe fn activate(tap: Option<Tap>) {
    let timer: id = msg_send![class!(NSTimer),timerWithTimeInterval:LIMIT.as_secs_f64() target:target() selector:sel!(cleaningExpired:) userInfo:nil repeats:NO];
    if timer == nil {
        return;
    }
    let run: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![run,addTimer:timer forMode:kCFRunLoopCommonModes];
    if let Some(tap) = &tap {
        tap.start();
    }
    SESSION.replace(Some(Session {
        guard: Guard::new(Instant::now()),
        tap,
        timer,
    }));
    repost();
}
extern "C" fn toggle(_: &Object, _: Sel, _: id) {
    unsafe {
        if SESSION.with_borrow(Option::is_some) {
            unlock();
            return;
        }
        let prompt: id = msg_send![class!(NSNumber),numberWithBool:YES];
        let options: id = msg_send![class!(NSDictionary),dictionaryWithObject:prompt forKey:kAXTrustedCheckOptionPrompt];
        if !AXIsProcessTrustedWithOptions(options) {
            return;
        }
        if let Some(tap) = Tap::create() {
            activate(Some(tap));
        } else {
            focus::show_alert(
                localized("Chưa khóa được bàn phím", "Keyboard could not be locked"),
                localized(
                    "Kiểm tra quyền Trợ năng của Notch.",
                    "Check Notch’s Accessibility permission.",
                ),
                SYMBOL,
                nil,
                sel!(unlockCleaning:),
                ERROR_SECONDS,
            );
        }
    }
}
extern "C" fn validate(_: &Object, _: Sel, item: id) -> BOOL {
    unsafe {
        let locked = SESSION.with_borrow(Option::is_some);
        let title = if locked {
            localized("Mở khóa bàn phím", "Unlock keyboard")
        } else {
            localized("Lau phím", "Clean keyboard")
        };
        let _: () = msg_send![item,setTitle:title];
        YES
    }
}
pub(crate) unsafe fn activate_from_action() {
    toggle(&*target(), sel!(toggleCleaning:), nil);
}
pub unsafe fn add_menu_item(menu: id) {
    let title = localized("Lau phím", "Clean keyboard");
    let item: id = msg_send![menu,addItemWithTitle:title action:sel!(toggleCleaning:) keyEquivalent:localized("","")];
    let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:localized(SYMBOL,SYMBOL) accessibilityDescription:title];
    let _: () = msg_send![item,setImage:image];
    let _: () = msg_send![item,setTarget:target()];
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_requires_five_distinct_presses_in_quick_succession() {
        let start = Instant::now();
        let mut guard = Guard::new(start);
        let esc = Input::Key {
            esc: true,
            repeated: false,
        };
        for _ in 0..4 {
            assert_eq!(guard.input(start, esc), Decision::Consume);
        }
        let restart = start + ESC_GAP;
        assert_eq!(guard.input(restart, esc), Decision::Consume);
        for _ in 0..8 {
            assert_eq!(
                guard.input(
                    restart,
                    Input::Key {
                        esc: true,
                        repeated: true
                    }
                ),
                Decision::Consume
            );
        }
        for _ in 0..3 {
            assert_eq!(guard.input(restart, esc), Decision::Consume);
        }
        assert_eq!(guard.input(restart, esc), Decision::EscapeUnlock);
    }
    #[test]
    fn releases_and_modifiers_pass_and_timeout_fails_open() {
        let now = Instant::now();
        let mut guard = Guard::new(now);
        for (input, d) in [
            (Input::Other, Decision::Pass),
            (Input::Media { pressed: false }, Decision::Pass),
            (Input::Media { pressed: true }, Decision::Consume),
            (
                Input::Key {
                    esc: false,
                    repeated: false,
                },
                Decision::Consume,
            ),
            (Input::Interrupted, Decision::Reenable),
        ] {
            assert_eq!(guard.input(now, input), d);
        }
        assert_eq!(
            guard.input(
                now + LIMIT,
                Input::Key {
                    esc: false,
                    repeated: false
                }
            ),
            Decision::Expired
        );
        assert_eq!(
            guard.input(now + LIMIT, Input::Interrupted),
            Decision::Expired
        );
    }
}

use super::*;
use block::ConcreteBlock;
use cocoa::base::BOOL;
use std::cell::Cell;

const PREF: &str = "alerts.capsLock";
const MODIFIER_CAPS_LOCK: usize = 1 << 16;
const FLAGS_CHANGED: u64 = 1 << 12;
const DURATION: f64 = 3.2;
thread_local! {
    static LAST:Cell<bool>=const{Cell::new(false)};
    static ENABLED:Cell<bool>=const{Cell::new(true)};
    static TARGET:Cell<id>=const{Cell::new(nil)};
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn key() -> id {
    let s = NSString::alloc(nil).init_str(PREF);
    msg_send![s, autorelease]
}
unsafe fn report(flags: usize) {
    let on = flags & MODIFIER_CAPS_LOCK != 0;
    if LAST.replace(on) != on && ENABLED.get() {
        input_source::show(input_source::Peek::CapsLock(on), DURATION);
    }
}
pub(crate) unsafe fn check() {
    let flags: usize = msg_send![class!(NSEvent), modifierFlags];
    report(flags);
}
unsafe fn event(e: id) {
    if e != nil {
        let flags: usize = msg_send![e, modifierFlags];
        report(flags);
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let state: isize = msg_send![sender, state];
        let on = state != 0;
        ENABLED.set(on);
        let _: () = msg_send![defaults(),setBool:if on{YES}else{NO} forKey:key()];
        if !on {
            input_source::clear_caps();
        }
    }
}
pub(crate) unsafe fn start() {
    if TARGET.get() != nil {
        return;
    }
    let mut c = ClassDecl::new("NotchCapsLockPreference", class!(NSObject)).unwrap();
    c.add_method(
        sel!(toggleCapsLock:),
        toggle as extern "C" fn(&Object, Sel, id),
    );
    TARGET.set(msg_send![c.register(), new]);
    let val: id = msg_send![defaults(),objectForKey:key()];
    ENABLED.set(
        val == nil || {
            let b: BOOL = msg_send![val, boolValue];
            b == YES
        },
    );
    let flags: usize = msg_send![class!(NSEvent), modifierFlags];
    LAST.set(flags & MODIFIER_CAPS_LOCK != 0);
    let local = ConcreteBlock::new(|e: id| {
        event(e);
        e
    })
    .copy();
    let global = ConcreteBlock::new(|e: id| {
        event(e);
    })
    .copy();
    let _: id = msg_send![class!(NSEvent),addLocalMonitorForEventsMatchingMask:FLAGS_CHANGED handler:&*local];
    let _: id = msg_send![class!(NSEvent),addGlobalMonitorForEventsMatchingMask:FLAGS_CHANGED handler:&*global];
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Báo phím Caps Lock","Caps Lock indicator") target:TARGET.get() action:sel!(toggleCapsLock:)];
    let _: () = msg_send![b,setState:ENABLED.get() as isize];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}

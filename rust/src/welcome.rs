use super::*;
use crate::language::localized;
use cocoa::base::BOOL;
use std::cell::Cell;

mod guide;
mod stroke;

const DONE: &str = "onboarded";
const ON_LAUNCH: &str = "welcomeOnLaunch";
const WIDTH: f64 = 320.;
const BODY: f64 = 150.;
const INITIAL: f64 = 0.7;
const RETRY: f64 = 0.5;
const HOLD: f64 = 6.8;
const HOVER: f64 = 1.;
const MAX_RETRIES: u8 = 4;
thread_local! {
    static CARD:Cell<id>=const{Cell::new(nil)};
    static TIMER:Cell<id>=const{Cell::new(nil)};
    static RETRIES:Cell<u8>=const{Cell::new(0)};
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn ns(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn has(key: &str) -> bool {
    let v: id = msg_send![defaults(),objectForKey:ns(key)];
    v != nil
}
unsafe fn flag(key: &str) -> bool {
    let x: BOOL = msg_send![defaults(),boolForKey:ns(key)];
    x == YES
}
unsafe fn save(key: &str, b: bool) {
    let _: () = msg_send![defaults(),setBool:if b{YES}else{NO} forKey:ns(key)];
}
fn needs_setup(done: bool, theme: bool, language: bool) -> bool {
    !done && !theme && !language
}
unsafe fn fresh() -> bool {
    needs_setup(flag(DONE), has("theme"), has("language"))
}
unsafe fn enabled() -> bool {
    !has(ON_LAUNCH) || flag(ON_LAUNCH)
}
unsafe fn stop_timer() {
    let t = TIMER.replace(nil);
    if t != nil {
        let _: () = msg_send![t, invalidate];
        let _: () = msg_send![t, release];
    }
}
unsafe fn later(delay: f64, action: Sel) {
    stop_timer();
    let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:target() selector:action userInfo:nil repeats:NO];
    TIMER.set(msg_send![t, retain]);
}
unsafe fn dismiss() {
    stop_timer();
    let panel = CARD.replace(nil);
    if panel != nil {
        let _: () = msg_send![panel,orderOut:nil];
        let _: () = msg_send![panel, release];
    }
}
unsafe fn after() {
    dismiss();
    if fresh() {
        guide::show()
    } else if !flag(DONE) {
        save(DONE, true)
    }
}
extern "C" fn done(_: &Class, _: Sel, _: id) {
    unsafe { after() }
}
extern "C" fn expire(_: &Class, _: Sel, _: id) {
    unsafe {
        let panel = CARD.get();
        if panel == nil {
            return;
        }
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let bounds: NSRect = msg_send![panel, frame];
        if display::contains(bounds, mouse) {
            later(HOVER, sel!(expireWelcome:))
        } else {
            after()
        }
    }
}
unsafe fn label(root: id, text: id, bounds: NSRect, size: f64) -> id {
    let l: id = msg_send![class!(NSTextField),labelWithString:text];
    let _: () = msg_send![l,setFrame:bounds];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:size];
    let _: () = msg_send![l,setFont:font];
    let _: () = msg_send![root,addSubview:l];
    l
}
unsafe fn button(root: id, title: id, action: Sel, bounds: NSRect) -> id {
    let b: id = msg_send![class!(NSButton),buttonWithTitle:title target:target() action:action];
    let _: () = msg_send![b,setFrame:bounds];
    let _: () = msg_send![root,addSubview:b];
    b
}
extern "C" fn attempt(_: &Class, _: Sel, _: id) {
    unsafe {
        let screen = display::target();
        if screen == nil
            || display::minimal::covered(screen)
            || focus::alert_visible()
            || !tabs::is_collapsed()
        {
            if RETRIES.get() < MAX_RETRIES {
                RETRIES.set(RETRIES.get() + 1);
                later(RETRY, sel!(attemptWelcome:))
            } else {
                after()
            }
            return;
        }
        dismiss();
        let frame: NSRect = msg_send![screen, frame];
        let height = BODY + collapsed(screen).height;
        let root: id = msg_send![class!(NSView), alloc];
        let root: id = msg_send![root,initWithFrame:rect(0.,0.,WIDTH,height)];
        let _: () = msg_send![root,setWantsLayer:YES];
        let layer: id = msg_send![root, layer];
        let black: id = msg_send![class!(NSColor), blackColor];
        let cg: id = msg_send![black, CGColor];
        let _: () = msg_send![layer,setBackgroundColor:cg];
        let _: () = msg_send![layer,setCornerRadius:20f64];
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduce: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        stroke::draw(root, rect(76., 68., 168., 73.), reduce == YES);
        let l = label(
            root,
            localized("Chào mừng tới Notch", "Welcome to Notch"),
            rect(0., 43., WIDTH, 20.),
            14.,
        );
        let _: () = msg_send![l,setAlignment:1isize];
        button(
            root,
            localized("Bắt đầu", "Get started"),
            sel!(closeWelcome:),
            rect(94., 7., 132., 30.),
        );
        let panel = notch_panel(
            rect(
                frame.origin.x + (frame.size.width - WIDTH) / 2.,
                frame.origin.y + frame.size.height - height,
                WIDTH,
                height,
            ),
            root,
        );
        let _: () = msg_send![root, release];
        let _: () = msg_send![panel,setLevel:ABOVE_MENU+1];
        let _: () = msg_send![panel, orderFrontRegardless];
        CARD.set(panel);
        later(HOLD, sel!(expireWelcome:));
    }
}
extern "C" fn replay(_: &Class, _: Sel, _: id) {
    unsafe {
        dismiss();
        if let Some((view, _)) = WING.get() {
            resize(&*view, false)
        }
        RETRIES.set(0);
        later(RETRY, sel!(attemptWelcome:));
    }
}
extern "C" fn open_guide(_: &Class, _: Sel, _: id) {
    unsafe {
        dismiss();
        guide::show()
    }
}
extern "C" fn toggle(_: &Class, _: Sel, sender: id) {
    unsafe {
        let next = !enabled();
        save(ON_LAUNCH, next);
        let _: () = msg_send![sender,setState:isize::from(next)];
    }
}
unsafe fn target() -> &'static Class {
    Class::get("NotchWelcomeActions").unwrap_or_else(|| {
        let mut d = ClassDecl::new("NotchWelcomeActions", class!(NSObject)).unwrap();
        for (selector, method) in [
            (
                sel!(attemptWelcome:),
                attempt as extern "C" fn(&Class, Sel, id),
            ),
            (sel!(expireWelcome:), expire),
            (sel!(closeWelcome:), done),
            (sel!(replayWelcome:), replay),
            (sel!(openGuide:), open_guide),
            (sel!(toggleWelcome:), toggle),
            (sel!(finishGuide:), guide::finish),
            (sel!(changeTheme:), guide::change_theme),
            (sel!(setupDestination:), guide::destination),
        ] {
            d.add_class_method(selector, method)
        }
        d.register()
    })
}
pub(crate) unsafe fn start() {
    if !fresh() && !flag(DONE) {
        save(DONE, true)
    }
    if fresh() || enabled() {
        RETRIES.set(0);
        later(INITIAL, sel!(attemptWelcome:));
    }
}
pub(crate) unsafe fn add_menu(menu: id) {
    let title = localized("Chào mừng", "Welcome");
    let item: id = msg_send![menu,addItemWithTitle:title action:nil keyEquivalent:ns("")];
    let sub: id = msg_send![class!(NSMenu), new];
    for (vi, en, action) in [
        (
            "Hiện khi khởi động",
            "Show welcome on launch",
            sel!(toggleWelcome:),
        ),
        ("Phát lại lời chào", "Replay welcome", sel!(replayWelcome:)),
        ("Hướng dẫn thiết lập…", "Setup guide…", sel!(openGuide:)),
    ] {
        let entry: id =
            msg_send![sub,addItemWithTitle:localized(vi,en) action:action keyEquivalent:ns("")];
        let _: () = msg_send![entry,setTarget:target()];
        if action == sel!(toggleWelcome:) {
            let _: () = msg_send![entry,setState:isize::from(enabled())];
        }
    }
    let _: () = msg_send![item,setSubmenu:sub];
    let _: () = msg_send![sub, release];
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unconfigured_first_launch_needs_setup() {
        for done in [false, true] {
            for theme in [false, true] {
                for language in [false, true] {
                    assert_eq!(
                        needs_setup(done, theme, language),
                        !(done || theme || language)
                    );
                }
            }
        }
    }
}

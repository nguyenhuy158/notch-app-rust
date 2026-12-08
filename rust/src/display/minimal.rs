use super::*;
use cocoa::base::BOOL;
use std::{cell::RefCell, collections::BTreeSet};
const PREF: &str = "autoMinimal";
const ON_SCREEN_NO_DESKTOP: u32 = 1 | 16;
const SPACE_SETTLE: f64 = 0.8;
const WORKSPACE_EVENTS: [&str; 3] = [
    "NSWorkspaceActiveSpaceDidChangeNotification",
    "NSWorkspaceDidActivateApplicationNotification",
    "NSWorkspaceDidTerminateApplicationNotification",
];
thread_local! {static COVERED:RefCell<BTreeSet<u32>>=const{RefCell::new(BTreeSet::new())};}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, relative: u32) -> id;
    fn CGRectMakeWithDictionaryRepresentation(dict: id, bounds: *mut NSRect) -> bool;
}
unsafe fn field(dict: id, key: &str) -> id {
    msg_send![dict,objectForKey:ns(key)]
}
pub(crate) unsafe fn number(screen: id) -> u32 {
    if screen == nil {
        return 0;
    }
    let d: id = msg_send![screen, deviceDescription];
    let n = field(d, "NSScreenNumber");
    msg_send![n, unsignedIntValue]
}
pub(crate) unsafe fn covered(screen: id) -> bool {
    let id = number(screen);
    COVERED.with_borrow(|c| c.contains(&id))
}
unsafe fn enabled() -> bool {
    let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let v: id = msg_send![d,objectForKey:ns(PREF)];
    v == nil || {
        let b: BOOL = msg_send![v, boolValue];
        b == YES
    }
}
fn matches(screen: NSRect, window: NSRect, primary_height: f64) -> bool {
    [
        (screen.origin.x, window.origin.x),
        (
            primary_height - screen.origin.y - screen.size.height,
            window.origin.y,
        ),
        (screen.size.width, window.size.width),
        (screen.size.height, window.size.height),
    ]
    .into_iter()
    .all(|(a, b)| (a - b).abs() < 1.)
}
unsafe fn detected() -> BTreeSet<u32> {
    let mut result = BTreeSet::new();
    if !enabled() {
        return result;
    }
    let list = CGWindowListCopyWindowInfo(ON_SCREEN_NO_DESKTOP, 0);
    if list == nil {
        return result;
    }
    let list: id = msg_send![list, autorelease];
    let screens: id = msg_send![class!(NSScreen), screens];
    let n: usize = msg_send![screens, count];
    if n == 0 {
        return result;
    }
    let first: id = msg_send![screens, firstObject];
    let primary = first.frame().size.height;
    let displays: Vec<_> = (0..n)
        .map(|i| {
            let s: id = msg_send![screens,objectAtIndex:i];
            (number(s), s.frame())
        })
        .collect();
    let count: usize = msg_send![list, count];
    for i in 0..count {
        let row: id = msg_send![list,objectAtIndex:i];
        let layer = field(row, "kCGWindowLayer");
        let owner = field(row, "kCGWindowOwnerPID");
        if layer == nil || owner == nil {
            continue;
        }
        let layer: i32 = msg_send![layer, intValue];
        let pid: u32 = msg_send![owner, unsignedIntValue];
        if layer != 0 || pid == std::process::id() {
            continue;
        }
        let alpha = field(row, "kCGWindowAlpha");
        if alpha != nil {
            let a: f64 = msg_send![alpha, doubleValue];
            if a <= 0. {
                continue;
            }
        }
        let dict = field(row, "kCGWindowBounds");
        let mut bounds = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
        if dict == nil || !CGRectMakeWithDictionaryRepresentation(dict, &mut bounds) {
            continue;
        }
        result.extend(
            displays
                .iter()
                .filter_map(|(id, frame)| matches(*frame, bounds, primary).then_some(*id)),
        );
    }
    result
}
pub(crate) extern "C" fn check(view: &Object, _: Sel, _: id) {
    unsafe {
        let next = detected();
        if COVERED.with_borrow(|set| *set == next) {
            return;
        }
        super::drag::observe(!next.is_empty());
        COVERED.replace(next);
        let win: id = msg_send![view, window];
        let screen: id = msg_send![win, screen];
        resize_selected_on(view, !tabs::is_collapsed(), screen);
    }
}
pub(crate) extern "C" fn schedule(view: &Object, _: Sel, _: id) {
    unsafe {
        check(view, sel!(checkFullscreen:), nil);
        let _: () = msg_send![class!(NSObject),cancelPreviousPerformRequestsWithTarget:view selector:sel!(checkFullscreen:) object:nil];
        let _: () = msg_send![view,performSelector:sel!(checkFullscreen:) withObject:nil afterDelay:SPACE_SETTLE];
    }
}
pub(crate) unsafe fn start(view: id) {
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let center: id = msg_send![ws, notificationCenter];
    for notification in WORKSPACE_EVENTS {
        let _: () = msg_send![center,addObserver:view selector:sel!(fullscreenChanged:) name:ns(notification) object:nil];
    }
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:view selector:sel!(fullscreenChanged:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    check(&*view, sel!(checkFullscreen:), nil);
}
pub(crate) unsafe fn preference(root: id, frame: NSRect) {
    let label = language::localized("Tối giản khi toàn màn hình", "Minimal in full screen");
    let cls = Class::get("RoostMinimalSwitch").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostMinimalSwitch", class!(NSButton)).unwrap();
        c.add_method(
            sel!(changeMinimal:),
            toggle as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let b: id = msg_send![cls, alloc];
    let b: id = msg_send![b,initWithFrame:frame];
    let _: () = msg_send![b,setButtonType:3usize];
    let _: () = msg_send![b,setTitle:label];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setTarget:b];
    let _: () = msg_send![b,setAction:sel!(changeMinimal:)];
    let _: () = msg_send![b,setToolTip:language::localized("Ẩn cánh và tắt mở bằng chuột. Phím tắt vẫn mở được.","Hide wings and disable pointer opening. The shortcut still works.")];
    let _: () = msg_send![root,addSubview:b];
    let _: () = msg_send![b, release];
}
extern "C" fn toggle(sender: &Object, _: Sel, _: id) {
    unsafe {
        let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let state: isize = msg_send![sender, state];
        let _: () = msg_send![d,setBool:if state==1{YES}else{NO} forKey:ns(PREF)];
        if let Some((view, _)) = WING.get() {
            check(&*view, sel!(checkFullscreen:), nil);
        }
    }
}
#[test]
fn quartz_frame_matches_secondary_displays_above_and_left() {
    let frame = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
    let screen = frame(-1280., 900., 1280., 720.);
    assert!(matches(screen, frame(-1280., -720., 1280., 720.), 900.));
    assert!(!matches(screen, frame(-1280., -690., 1280., 690.), 900.));
}

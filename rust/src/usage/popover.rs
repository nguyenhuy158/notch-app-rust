use super::*;
use cocoa::base::BOOL;

const SINGLE_WIDTH: f64 = 250.;
const DUAL_WIDTH: f64 = 460.;
const HEIGHT: f64 = 143.;
const TRANSIENT: isize = 1;
const MIN_Y_EDGE: usize = 1;
const MAX_Y_EDGE: usize = 3;
thread_local! {static POPOVER:Cell<id>=const{Cell::new(nil)};}
pub(crate) unsafe fn wing_button(view: id) -> id {
    let button: id = msg_send![class!(NSButton),buttonWithTitle:ns("") target:panel::target() action:sel!(openAiFromWing:)];
    let title = language::localized("Mức dùng AI", "AI usage");
    let _: () = msg_send![button,setAccessibilityLabel:title];
    let _: () = msg_send![button,setToolTip:title];
    let _: () = msg_send![button,setBordered:NO];
    let _: () = msg_send![button,setTransparent:YES];
    let _: () = msg_send![button,setHidden:YES];
    let _: () = msg_send![view,addSubview:button];
    button
}
pub(crate) unsafe fn shown() -> bool {
    let p = POPOVER.get();
    p != nil && {
        let v: BOOL = msg_send![p, isShown];
        v == YES
    }
}
pub(crate) unsafe fn close() {
    if shown() {
        let _: () = msg_send![POPOVER.get(), close];
    }
}
pub(super) extern "C" fn clicked(_: &Object, _: Sel, sender: id) {
    unsafe { toggle(sender) }
}
pub(super) extern "C" fn closed(_: &Object, _: Sel, _: id) {
    unsafe {
        embedded::hide();
    }
}
pub(crate) unsafe fn toggle(anchor: id) {
    if anchor == nil {
        return;
    }
    if shown() {
        close();
        return;
    }
    if crate::tabs::open_ai(anchor) {
        return;
    }
    let win: id = msg_send![anchor, window];
    if win == nil {
        return;
    }
    let width = if codex::installed() {
        DUAL_WIDTH
    } else {
        SINGLE_WIDTH
    };
    let size = NSSize::new(width, HEIGHT);
    if POPOVER.get() == nil {
        let p: id = msg_send![class!(NSPopover), new];
        let c: id = msg_send![class!(NSViewController), new];
        let root: id = msg_send![class!(NSView), new];
        let _: () = msg_send![c,setView:root];
        let _: () = msg_send![p,setContentViewController:c];
        let _: () = msg_send![p,setBehavior:TRANSIENT];
        let _: () = msg_send![p,setDelegate:panel::target()];
        let _: () = msg_send![root, release];
        let _: () = msg_send![c, release];
        POPOVER.set(p);
    }
    let p = POPOVER.get();
    let c: id = msg_send![p, contentViewController];
    let root: id = msg_send![c, view];
    use crate::theme::Theme;
    let theme = crate::theme::current();
    let name = if theme == Theme::Cassette {
        "NSAppearanceNameAqua"
    } else {
        "NSAppearanceNameDarkAqua"
    };
    let appearance: id = msg_send![class!(NSAppearance),appearanceNamed:ns(name)];
    let _: () = msg_send![root,setAppearance:appearance];
    let _: () = msg_send![p,setAppearance:appearance];
    let [r, g, b] = match theme {
        Theme::Cassette => [0.94f64, 0.89, 0.80],
        Theme::Pixel => [0.08, 0.06, 0.16],
        Theme::VanGogh => [0.039, 0.07, 0.21],
        _ => [0.10; 3],
    };
    let _: () = msg_send![root,setWantsLayer:YES];
    let layer: id = msg_send![root, layer];
    let paint: id = msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64];
    let cg: id = msg_send![paint, CGColor];
    let _: () = msg_send![layer,setBackgroundColor:cg];
    let _: () = msg_send![root,setFrameSize:size];
    let _: () = msg_send![p,setContentSize:size];
    embedded::show(root);
    let bounds: NSRect = msg_send![anchor, bounds];
    let flipped: BOOL = msg_send![anchor, isFlipped];
    let edge = if flipped == YES {
        MAX_Y_EDGE
    } else {
        MIN_Y_EDGE
    };
    let _: () = msg_send![p,showRelativeToRect:bounds ofView:anchor preferredEdge:edge];
    if !shown() {
        embedded::hide();
    }
}

pub(super) unsafe fn owns(view: id) -> bool {
    let pop = POPOVER.get();
    if pop == nil {
        return false;
    }
    let c: id = msg_send![pop, contentViewController];
    let root: id = msg_send![c, view];
    root == view
}

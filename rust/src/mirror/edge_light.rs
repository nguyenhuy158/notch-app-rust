use super::*;
use std::cell::Cell;

const WARM_GREEN: f64 = 0.95;
const WARM_BLUE: f64 = 0.86;
const GLOW_ALPHA: f64 = 0.55;
const GLOW_WIDTH_FACTOR: f64 = 1.6;
const BLUR_FACTOR: f64 = 0.5;
const GAUSSIAN: &str = "CIGaussianBlur";
const RADIUS: &str = "inputRadius";
const BELOW_NOTCH: isize = crate::ABOVE_MENU - 1;

thread_local! {
    static WINDOW: Cell<id> = const { Cell::new(nil) };
    static LEVEL: Cell<usize> = const { Cell::new(0) };
}

pub(super) fn level() -> usize {
    LEVEL.with(Cell::get)
}

unsafe fn camera_screen() -> id {
    let screens: id = msg_send![class!(NSScreen), screens];
    let count: usize = msg_send![screens, count];
    (0..count)
        .find_map(|index| {
            let display: id = msg_send![screens,objectAtIndex:index];
            let left: NSRect = msg_send![display, auxiliaryTopLeftArea];
            (left.size.height > 0.).then_some(display)
        })
        .unwrap_or_else(|| msg_send![class!(NSScreen), mainScreen])
}

unsafe fn make_window(frame: NSRect) -> id {
    let win: id = msg_send![class!(NSWindow), alloc];
    let win: id =
        msg_send![win,initWithContentRect:frame styleMask:BORDERLESS backing:BUFFERED defer:NO];
    let clear: id = msg_send![class!(NSColor), clearColor];
    let _: () = msg_send![win,setOpaque:NO];
    let _: () = msg_send![win,setBackgroundColor:clear];
    let _: () = msg_send![win,setHasShadow:NO];
    let _: () = msg_send![win,setIgnoresMouseEvents:YES];
    let _: () = msg_send![win,setLevel:BELOW_NOTCH];
    let _: () = msg_send![win,setCollectionBehavior:OVERLAY_SPACES];
    win
}

unsafe fn border(frame: NSRect, width: f64, alpha: f64) -> id {
    let layer: id = msg_send![class!(CALayer), layer];
    let warm: id =
        msg_send![class!(NSColor),colorWithRed:1.0f64 green:WARM_GREEN blue:WARM_BLUE alpha:alpha];
    let cg: id = msg_send![warm, CGColor];
    let _: () = msg_send![layer,setFrame:frame];
    let _: () = msg_send![layer,setBorderColor:cg];
    let _: () = msg_send![layer,setBorderWidth:width];
    layer
}

unsafe fn paint(content: id, width: f64) {
    let _: () = msg_send![content,setWantsLayer:YES];
    let root: id = msg_send![content, layer];
    let bounds: NSRect = msg_send![content, bounds];
    let solid = border(bounds, width, 1.);
    let glow = border(bounds, width * GLOW_WIDTH_FACTOR, GLOW_ALPHA);
    let blur: id = msg_send![class!(CIFilter),filterWithName:string(GAUSSIAN)];
    let radius: id = msg_send![class!(NSNumber),numberWithDouble:width*BLUR_FACTOR];
    let _: () = msg_send![blur,setValue:radius forKey:string(RADIUS)];
    let filters: id = msg_send![class!(NSArray),arrayWithObject:blur];
    let _: () = msg_send![glow,setFilters:filters];
    let layers: id = msg_send![class!(NSMutableArray),arrayWithObject:solid];
    let _: () = msg_send![layers,addObject:glow];
    let _: () = msg_send![root,setSublayers:layers];
}

pub(super) unsafe fn apply(level: usize) {
    LEVEL.with(|v| v.set(level));
    if level == 0 {
        let old = WINDOW.with(|v| v.replace(nil));
        if old != nil {
            let _: () = msg_send![old,orderOut:nil];
            let _: () = msg_send![old, release];
        }
        return;
    }
    let screen = camera_screen();
    if screen == nil {
        return;
    }
    let frame: NSRect = msg_send![screen, frame];
    let win = WINDOW.with(|v| {
        if v.get() == nil {
            v.set(make_window(frame))
        }
        v.get()
    });
    let _: () = msg_send![win,setFrame:frame display:YES];
    let content: id = msg_send![win, contentView];
    paint(content, LIGHT_WIDTHS[level]);
    let _: () = msg_send![win, orderFrontRegardless];
}

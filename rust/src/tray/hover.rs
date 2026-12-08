use super::*;
use crate::theme::{current, Theme};

const CLASS_NAME: &str = "RoostShelfRemoveButton";
const BUTTON_TAG: isize = 7261;
const BUTTON_SIZE: f64 = 15.;
const TRACKING: usize = 0x01 | 0x80 | 0x200;
const PIXEL_FONT: &str = "VT323-Regular";
const CENTERED: isize = 1;
const FONT_SIZE: f64 = 14.;
const PIXEL: [f64; 3] = [1., 0.43, 0.66];
const PIXEL_INK: [f64; 3] = [0.05, 0.04, 0.12];
const VG_YELLOW: [f64; 3] = [0.949, 0.757, 0.306];
const VG_INK: [f64; 3] = [0.043, 0.078, 0.2];
const LABEL: [f64; 3] = [0.93, 0.89, 0.78];
const WHITE: [f64; 3] = [1.; 3];
const BLACK: [f64; 3] = [0.; 3];

extern "C" fn entered(button: &Object, sel: Sel, _: id) {
    unsafe {
        let _: () = msg_send![button,setHidden:if sel==sel!(mouseEntered:){NO}else{YES}];
    }
}
unsafe fn color(rgb: [f64; 3], alpha: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:alpha]
}
unsafe fn box_fill(r: NSRect, rgb: [f64; 3], alpha: f64) {
    let _: () = msg_send![color(rgb, alpha), setFill];
    let _: () = msg_send![class!(NSBezierPath),fillRect:r];
}
extern "C" fn paint(button: &Object, _: Sel, _: NSRect) {
    unsafe {
        let r: NSRect = msg_send![button, bounds];
        if current() == Theme::Pixel {
            box_fill(r, PIXEL_INK, 1.);
            box_fill(
                rect(1., 1., r.size.width - 2., r.size.height - 2.),
                PIXEL,
                1.,
            );
            let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
            let style: id = msg_send![class!(NSMutableParagraphStyle), new];
            let _: () = msg_send![style,setAlignment:CENTERED];
            let font: id = msg_send![class!(NSFont),fontWithName:string(PIXEL_FONT) size:FONT_SIZE];
            let font = if font == nil {
                msg_send![class!(NSFont),boldSystemFontOfSize:FONT_SIZE]
            } else {
                font
            };
            let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
            let _: () = msg_send![attrs,setObject:style forKey:string("NSParagraphStyle")];
            let _: () = msg_send![style, release];
            let _: () = msg_send![attrs,setObject:color(WHITE,1.) forKey:string("NSColor")];
            let _: () = msg_send![string("X"),drawInRect:r withAttributes:attrs];
        } else {
            let (fg, bg, a) = match current() {
                Theme::VanGogh => (VG_INK, VG_YELLOW, 1.),
                Theme::Cassette => (LABEL, PIXEL_INK, 1.),
                _ => (WHITE, BLACK, 0.7),
            };
            let _: () = msg_send![color(bg, a), setFill];
            let oval: id = msg_send![class!(NSBezierPath),bezierPathWithOvalInRect:r];
            let _: () = msg_send![oval, fill];
            let inset = 4.5;
            let x = r.size.width - inset;
            let y = r.size.height - inset;
            let p: id = msg_send![class!(NSBezierPath), bezierPath];
            let _: () = msg_send![p,moveToPoint:NSPoint::new(inset,inset)];
            let _: () = msg_send![p,lineToPoint:NSPoint::new(x,y)];
            let _: () = msg_send![p,moveToPoint:NSPoint::new(inset,y)];
            let _: () = msg_send![p,lineToPoint:NSPoint::new(x,inset)];
            let _: () = msg_send![p,setLineWidth:1.6f64];
            let _: () = msg_send![color(fg, 1.), setStroke];
            let _: () = msg_send![p, stroke];
        }
    }
}
unsafe fn class() -> &'static Class {
    if let Some(c) = Class::get(CLASS_NAME) {
        return c;
    }
    let mut c = ClassDecl::new(CLASS_NAME, class!(NSButton)).unwrap();
    c.add_method(
        sel!(mouseEntered:),
        entered as extern "C" fn(&Object, Sel, id),
    );
    c.add_method(
        sel!(mouseExited:),
        entered as extern "C" fn(&Object, Sel, id),
    );
    c.add_method(
        sel!(drawRect:),
        paint as extern "C" fn(&Object, Sel, NSRect),
    );
    c.register()
}
pub(super) unsafe fn install(tile: id) {
    let previous: id = msg_send![tile,viewWithTag:BUTTON_TAG];
    if previous != nil {
        return;
    }
    let r: NSRect = msg_send![tile, bounds];
    let inset = if current() == Theme::Pixel { 5. } else { 2. };
    let b: id = msg_send![class(), alloc];
    let b: id = msg_send![b,initWithFrame:rect(r.size.width-BUTTON_SIZE-inset,r.size.height-BUTTON_SIZE-inset,BUTTON_SIZE,BUTTON_SIZE)];
    let _: () = msg_send![b,setBordered:NO];
    let _: () = msg_send![b,setTitle:string("")];
    let _: () = msg_send![b,setTag:BUTTON_TAG];
    let _: () = msg_send![b,setTarget:tile];
    let _: () = msg_send![b,setAction:sel!(removeFromShelf:)];
    let name = localized("Gỡ khỏi khay", "Remove from shelf");
    let _: () = msg_send![b,setToolTip:name];
    let _: () = msg_send![b,setAccessibilityLabel:name];
    let _: () = msg_send![b,setHidden:YES];
    let _: () = msg_send![tile,addSubview:b];
    let a: id = msg_send![class!(NSTrackingArea), alloc];
    let a: id = msg_send![a,initWithRect:r options:TRACKING owner:b userInfo:nil];
    let _: () = msg_send![tile,addTrackingArea:a];
    let _: () = msg_send![a, release];
    let window: id = msg_send![tile, window];
    if window != nil {
        let mouse: NSPoint = msg_send![window, mouseLocationOutsideOfEventStream];
        let p: NSPoint = msg_send![tile,convertPoint:mouse fromView:nil];
        if inside(r, p) {
            let _: () = msg_send![b,setHidden:NO];
        }
    }
    let _: () = msg_send![b, release];
}
fn inside(r: NSRect, p: NSPoint) -> bool {
    (r.origin.x..r.origin.x + r.size.width).contains(&p.x)
        && (r.origin.y..r.origin.y + r.size.height).contains(&p.y)
}
pub(super) unsafe fn button_at(tile: id, point: NSPoint) -> id {
    let b: id = msg_send![tile,viewWithTag:BUTTON_TAG];
    if b == nil {
        return nil;
    }
    let hidden: BOOL = msg_send![b, isHidden];
    if hidden == YES {
        return nil;
    }
    let parent: id = msg_send![tile, superview];
    let p: NSPoint = msg_send![tile,convertPoint:point fromView:parent];
    let r: NSRect = msg_send![b, frame];
    if inside(r, p) {
        b
    } else {
        nil
    }
}

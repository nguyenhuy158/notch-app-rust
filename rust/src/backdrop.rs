use crate::theme::{current, Theme};
use cocoa::base::{id, nil, NO};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::OnceCell;
use std::ffi::c_void;

const BLACK: [f64; 3] = [0.; 3];
const WHITE: [f64; 3] = [1.; 3];
const CASSETTE: [f64; 3] = [0.08, 0.07, 0.06];
const PIXEL_BORDER: [f64; 3] = [0.91, 0.88, 1.];
const NAVY: [f64; 3] = [0.055, 0.102, 0.282];
const INK: [f64; 3] = [0.043, 0.078, 0.2];
const COBALT: [f64; 3] = [0.231, 0.424, 0.769];
const YELLOW: [f64; 3] = [0.949, 0.757, 0.306];
const STEP: f64 = 6.;
const STEPS: usize = 3;
const CLOSED_INSET: f64 = 6.;
const OPEN_INSET: f64 = 14.;
const PAINTING_WIDTH: f64 = crate::EXPANDED_WIDTH;
const SOURCE_OVER: usize = 2;
const SHADOW_RADIUS: f64 = 18.;
const SHADOW_DROP: f64 = 8.;
const SHADOW_ALPHA: f64 = 0.6;
const CLOSED_RIM_WIDTH: f64 = 1.6;
const RIM_ALPHA: f64 = 0.9;
const GRADIENT_ANGLE: f64 = 0.;
const STANDARD_RIM_ALPHA: f64 = 0.08;
const PIXEL_RIM_WIDTH: f64 = 3.;
const INK_RIM_WIDTH: f64 = 2.5;
const GLOW_HEIGHT: f64 = 3.;
const GLOW_INSET: f64 = 10.;
const GLOW_DROP: f64 = 2.5;
const GLOW_RADIUS: f64 = 2.;
const GLOW_ALPHA: f64 = 0.85;
const PAINTING: &str = "vangogh-panel";
const EXTENSION: &str = "jpg";

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGContextAddPath(context: *mut c_void, path: *const c_void);
    fn CGContextSetLineWidth(context: *mut c_void, width: f64);
    fn CGContextReplacePathWithStrokedPath(context: *mut c_void);
    fn CGContextClip(context: *mut c_void);
}

thread_local! {static IMAGE: OnceCell<id> = const { OnceCell::new() };}

unsafe fn color([r, g, b]: [f64; 3], alpha: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:alpha]
}

unsafe fn pixel_shape(rect: NSRect, progress: f64) -> id {
    let inset = CLOSED_INSET + (OPEN_INSET - CLOSED_INSET) * progress;
    let (x, y) = (rect.origin.x, rect.origin.y);
    let (l, r, top) = (x + inset, x + rect.size.width - inset, y + rect.size.height);
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    let p = NSPoint::new;
    let line = |x, y| {
        let _: () = msg_send![path,lineToPoint:p(x,y)];
    };
    let _: () = msg_send![path,moveToPoint:p(x,top)];
    line(x + rect.size.width, top);
    line(r, top);
    line(r, y + STEPS as f64 * STEP);
    for k in 0..STEPS {
        let height = y + (STEPS - k - 1) as f64 * STEP;
        line(r - k as f64 * STEP, height);
        line(r - (k + 1) as f64 * STEP, height);
    }
    line(l + STEPS as f64 * STEP, y);
    for k in 0..STEPS {
        let height = y + (k + 1) as f64 * STEP;
        line(l + (STEPS - k) as f64 * STEP, height);
        line(l + (STEPS - k - 1) as f64 * STEP, height);
    }
    line(l, top);
    let _: () = msg_send![path, closePath];
    path
}

unsafe fn painting() -> id {
    IMAGE.with(|cell| {
        *cell.get_or_init(|| {
            let bundle: id = msg_send![class!(NSBundle), mainBundle];
            let name = NSString::alloc(nil).init_str(PAINTING);
            let ext = NSString::alloc(nil).init_str(EXTENSION);
            let url: id = msg_send![bundle,URLForResource:name withExtension:ext];
            let _: () = msg_send![name, release];
            let _: () = msg_send![ext, release];
            if url == nil {
                return nil;
            }
            let image: id = msg_send![class!(NSImage), alloc];
            msg_send![image,initWithContentsOfURL:url]
        })
    })
}

unsafe fn paint(path: id, bounds: NSRect, progress: f64) {
    let image = painting();
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    let _: () = msg_send![path, addClip];
    let _: () = msg_send![color(NAVY, progress), setFill];
    let _: () = msg_send![path, fill];
    if image != nil {
        let size: NSSize = msg_send![image, size];
        let ui_scale = crate::theme::expanded_size().scale();
        let final_height =
            bounds.size.height + (1. - progress) * crate::tabs::body_height() * ui_scale;
        let scale = (PAINTING_WIDTH * ui_scale / size.width).max(final_height / size.height);
        let drawn = NSSize::new(size.width * scale, size.height * scale);
        let center_x = bounds.origin.x + bounds.size.width * 0.5;
        let center_y = bounds.origin.y + bounds.size.height - final_height * 0.5;
        let origin = NSPoint::new(center_x - drawn.width * 0.5, center_y - drawn.height * 0.5);
        let full = NSRect::new(NSPoint::new(0., 0.), size);
        let _: () = msg_send![image,drawInRect:NSRect::new(origin,drawn) fromRect:full operation:SOURCE_OVER fraction:progress respectFlipped:NO hints:nil];
    }
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
}

unsafe fn glow(bounds: NSRect, alpha: f64) {
    let info: id = msg_send![class!(NSProcessInfo), processInfo];
    let low_power: cocoa::base::BOOL = msg_send![info, isLowPowerModeEnabled];
    if low_power != NO {
        return;
    }
    let origin = NSPoint::new(bounds.origin.x + GLOW_INSET, bounds.origin.y - GLOW_DROP);
    let size = NSSize::new(
        (bounds.size.width - GLOW_INSET - GLOW_INSET).max(GLOW_INSET + GLOW_INSET),
        GLOW_HEIGHT,
    );
    let capsule: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:NSRect::new(origin,size) xRadius:GLOW_HEIGHT*0.5 yRadius:GLOW_HEIGHT*0.5];
    let colors: id = msg_send![class!(NSMutableArray), array];
    for opacity in [0., GLOW_ALPHA * alpha, 0.] {
        let _: () = msg_send![colors,addObject:color(YELLOW,opacity)];
    }
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    let shadow: id = msg_send![class!(NSShadow), new];
    let _: () = msg_send![shadow,setShadowBlurRadius:GLOW_RADIUS];
    let _: () = msg_send![shadow,setShadowOffset:NSSize::new(0.,0.)];
    let _: () = msg_send![shadow,setShadowColor:color(YELLOW,alpha*GLOW_ALPHA)];
    let _: () = msg_send![shadow, set];
    let gradient: id = msg_send![class!(NSGradient), alloc];
    let gradient: id = msg_send![gradient,initWithColors:colors];
    let _: () = msg_send![gradient,drawInBezierPath:capsule angle:GRADIENT_ANGLE];
    let _: () = msg_send![gradient, release];
    let _: () = msg_send![shadow, release];
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
}

unsafe fn closed_rim(path: id, bounds: NSRect, alpha: f64) {
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    let graphics: id = msg_send![class!(NSGraphicsContext), currentContext];
    let context: *mut c_void = msg_send![graphics, CGContext];
    let outline: *const c_void = msg_send![path, CGPath];
    CGContextAddPath(context, outline);
    CGContextSetLineWidth(context, CLOSED_RIM_WIDTH);
    CGContextReplacePathWithStrokedPath(context);
    CGContextClip(context);
    let colors: id = msg_send![class!(NSMutableArray), array];
    for (rgb, opacity) in [
        (COBALT, 1.),
        (YELLOW, 1.),
        (COBALT, RIM_ALPHA),
        (YELLOW, 1.),
        (COBALT, 1.),
    ] {
        let _: () = msg_send![colors,addObject:color(rgb,opacity*alpha*RIM_ALPHA)];
    }
    let gradient: id = msg_send![class!(NSGradient), alloc];
    let gradient: id = msg_send![gradient,initWithColors:colors];
    let _: () = msg_send![gradient,drawInRect:bounds angle:GRADIENT_ANGLE];
    let _: () = msg_send![gradient, release];
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
}

pub unsafe fn draw(path: id, bounds: NSRect, progress: f64, floating: bool) {
    let theme = current();
    let path = if !floating && theme == Theme::Pixel && progress > 0. {
        pixel_shape(bounds, progress)
    } else {
        path
    };
    if theme == Theme::VanGogh && progress < 1. {
        glow(bounds, 1. - progress);
    }
    let base = if theme == Theme::Cassette {
        CASSETTE
    } else {
        BLACK
    };
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    if progress > 0. {
        let shadow: id = msg_send![class!(NSShadow), new];
        let _: () = msg_send![shadow,setShadowColor:color(BLACK,progress*SHADOW_ALPHA)];
        let _: () = msg_send![shadow,setShadowBlurRadius:progress*SHADOW_RADIUS];
        let _: () = msg_send![shadow,setShadowOffset:NSSize::new(0.,-progress*SHADOW_DROP)];
        let _: () = msg_send![shadow, set];
        let _: () = msg_send![shadow, release];
    }
    let _: () = msg_send![color(base, 1.), setFill];
    let _: () = msg_send![path, fill];
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
    if theme == Theme::VanGogh {
        if progress > 0. {
            paint(path, bounds, progress);
        }
        if progress < 1. {
            closed_rim(path, bounds, 1. - progress);
        }
    }
    if progress > 0. {
        let (rgb, width, opacity) = match theme {
            Theme::Pixel => (PIXEL_BORDER, PIXEL_RIM_WIDTH, 1.),
            Theme::VanGogh => (INK, INK_RIM_WIDTH, 1.),
            _ => (WHITE, 1., STANDARD_RIM_ALPHA),
        };
        let _: () = msg_send![color(rgb, progress * opacity), setStroke];
        let _: () = msg_send![path,setLineWidth:width];
        let _: () = msg_send![path, stroke];
    }
}

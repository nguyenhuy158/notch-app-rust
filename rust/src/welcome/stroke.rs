use super::*;
#[path = "../../../shared/welcome.rs"]
mod handwriting;
use handwriting::{CURVES, SOURCE_SIZE};
const DELAY: f64 = 0.4;
const DURATION: f64 = 1.9;
#[link(name = "QuartzCore", kind = "framework")]
extern "C" {
    fn CACurrentMediaTime() -> f64;
}
unsafe fn number(v: f64) -> id {
    msg_send![class!(NSNumber),numberWithDouble:v]
}
unsafe fn color(rgb: [f64; 3]) -> id {
    let [r, g, b] = rgb;
    let c: id = msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64];
    msg_send![c, CGColor]
}
pub(super) unsafe fn draw(view: id, r: NSRect, reduce: bool) {
    let image: id = msg_send![class!(NSView), alloc];
    let image: id = msg_send![image,initWithFrame:r];
    let _: () = msg_send![image,setWantsLayer:YES];
    let layer: id = msg_send![image, layer];
    let gradient: id = msg_send![class!(CAGradientLayer), layer];
    let bounds = rect(0., 0., r.size.width, r.size.height);
    let _: () = msg_send![gradient,setFrame:bounds];
    let palette = match theme::current() {
        theme::Theme::Cassette => [[0.92, 0.46, 0.27], [1., 0.82, 0.54], [0.92, 0.46, 0.27]],
        theme::Theme::VanGogh => [[0.57, 0.64, 0.67], [1., 0.78, 0.3], [0.97, 0.90, 0.69]],
        _ => [[0.35, 0.66, 1.], [0.65, 0.49, 1.], [1., 0.48, 0.71]],
    };
    let colors = palette.map(|rgb| color(rgb));
    let arr: id = msg_send![class!(NSArray),arrayWithObjects:colors.as_ptr() count:colors.len()];
    let _: () = msg_send![gradient,setColors:arr];
    let _: () = msg_send![gradient,setStartPoint:NSPoint::new(0.,0.5)];
    let _: () = msg_send![gradient,setEndPoint:NSPoint::new(1.,0.5)];
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    let weight = if theme::current() == theme::Theme::Pixel {
        6.
    } else {
        5.2
    };
    let scale =
        ((r.size.width - weight) / SOURCE_SIZE.0).min((r.size.height - weight) / SOURCE_SIZE.1);
    let point = |x: f64, y: f64| {
        NSPoint::new(
            (r.size.width - SOURCE_SIZE.0 * scale) / 2. + x * scale,
            (r.size.height - SOURCE_SIZE.1 * scale) / 2. + (SOURCE_SIZE.1 - y) * scale,
        )
    };
    let _: () = msg_send![path,moveToPoint:point(6.,70.)];
    for [ax, ay, bx, by, x, y] in CURVES {
        let _: () = msg_send![path,curveToPoint:point(x,y) controlPoint1:point(ax,ay) controlPoint2:point(bx,by)];
    }
    let mask: id = msg_send![class!(CAShapeLayer), layer];
    let _: () = msg_send![mask,setFrame:bounds];
    let outline: id = msg_send![path, CGPath];
    let _: () = msg_send![mask,setPath:outline];
    let _: () = msg_send![mask,setStrokeColor:colors[0]];
    let _: () = msg_send![mask,setFillColor:nil];
    let _: () = msg_send![mask,setLineWidth:weight];
    let _: () = msg_send![mask,setLineJoin:ns("round")];
    let _: () = msg_send![mask,setLineCap:ns("round")];
    let _: () = msg_send![gradient,setMask:mask];
    let _: () = msg_send![layer,addSublayer:gradient];
    if !reduce {
        let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:ns("strokeEnd")];
        let _: () = msg_send![a,setFromValue:number(0.)];
        let _: () = msg_send![a,setToValue:number(1.)];
        let _: () = msg_send![a,setDuration:DURATION];
        let _: () = msg_send![a,setBeginTime:CACurrentMediaTime()+DELAY];
        let _: () = msg_send![a,setFillMode:ns("backwards")];
        let _: () = msg_send![mask,addAnimation:a forKey:ns("welcomeStroke")];
    }
    let _: () = msg_send![view,addSubview:image];
    let _: () = msg_send![image, release];
}

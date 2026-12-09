use super::*;
const DURATION: f64 = 1.1;
const LIFETIME: f64 = 1.15;
const W: f64 = 180.;
const H: f64 = 90.;
const STEPS: usize = 26;
unsafe fn face(points: &[(f64, f64)], shade: f64) -> id {
    let p: id = msg_send![class!(NSBezierPath), bezierPath];
    for (i, &(x, y)) in points.iter().enumerate() {
        let pt = NSPoint::new(x, y);
        if i == 0 {
            let _: () = msg_send![p,moveToPoint:pt];
        } else {
            let _: () = msg_send![p,lineToPoint:pt];
        }
    }
    let _: () = msg_send![p, closePath];
    let c: id = msg_send![class!(NSColor),colorWithWhite:shade alpha:1.0f64];
    let _: () = msg_send![c, setFill];
    let _: () = msg_send![p, fill];
    p
}
unsafe fn plane(file: id) -> id {
    let img: id = msg_send![class!(NSImage), alloc];
    let img: id = msg_send![img,initWithSize:NSSize::new(W,H)];
    let _: () = msg_send![img, lockFocus];
    let tip = (W, H * 0.48);
    let wing = face(&[(2., H - 3.), tip, (W * 0.26, H * 0.43)], 0.94);
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let path: id = msg_send![file, path];
    let icon: id = msg_send![ws,iconForFile:path];
    if icon != nil {
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![wing, addClip];
        let from = NSRect::new(NSPoint::new(0., 0.), NSSize::new(0., 0.));
        let to = NSRect::new(NSPoint::new(7., 25.), NSSize::new(86., 86.));
        let _: () = msg_send![icon,drawInRect:to fromRect:from operation:2usize fraction:0.55f64];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
    }
    face(&[(W * 0.26, H * 0.43), tip, (W * 0.23, H * 0.23)], 0.48);
    face(&[(3., 5.), tip, (W * 0.33, H * 0.35)], 0.82);
    let _: () = msg_send![img, unlockFocus];
    msg_send![img, autorelease]
}
unsafe fn animate(layer: id, key: &str, values: id) {
    let a: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:ns(key)];
    let _: () = msg_send![a,setValues:values];
    let _: () = msg_send![a,setDuration:DURATION];
    let _: () = msg_send![a,setRemovedOnCompletion:NO];
    let _: () = msg_send![a,setFillMode:ns("forwards")];
    let _: () = msg_send![layer,addAnimation:a forKey:ns(key)];
}
pub(super) unsafe fn depart(file: id) {
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
    if reduced == YES {
        return;
    }
    let screen: id = msg_send![class!(NSScreen), mainScreen];
    if screen == nil {
        return;
    }
    let frame: NSRect = msg_send![screen, frame];
    let (w, h) = (frame.size.width, frame.size.height);
    let panel: id = msg_send![class!(NSPanel), alloc];
    let panel: id =
        msg_send![panel,initWithContentRect:frame styleMask:128usize backing:2usize defer:NO];
    let clear: id = msg_send![class!(NSColor), clearColor];
    let _: () = msg_send![panel,setOpaque:NO];
    let _: () = msg_send![panel,setHasShadow:NO];
    let _: () = msg_send![panel,setBackgroundColor:clear];
    let _: () = msg_send![panel,setIgnoresMouseEvents:YES];
    let _: () = msg_send![panel,setHidesOnDeactivate:NO];
    let _: () = msg_send![panel,setLevel:26isize];
    let _: () = msg_send![panel,setReleasedWhenClosed:NO];
    let root: id = msg_send![panel, contentView];
    let _: () = msg_send![root,setWantsLayer:YES];
    let view: id = msg_send![class!(NSImageView),imageViewWithImage:plane(file)];
    let _: () = msg_send![view,setFrame:NSRect::new(NSPoint::new(w+W,h),NSSize::new(W,H))];
    let _: () = msg_send![view,setWantsLayer:YES];
    let _: () = msg_send![root,addSubview:view];
    let layer: id = msg_send![view, layer];
    let positions: id = msg_send![class!(NSMutableArray), array];
    let scales: id = msg_send![class!(NSMutableArray), array];
    let rolls: id = msg_send![class!(NSMutableArray), array];
    for i in 0..=STEPS {
        let u = i as f64 / STEPS as f64;
        let k = if u < 0.5 {
            4. * u.powi(3)
        } else {
            1. - (-2. * u + 2.).powi(3) / 2.
        };
        let tail = 1. - k;
        let x = tail * tail * w * 0.5 + 2. * tail * k * w * 0.68 + k * k * (w + 220.);
        let y = tail * tail * (h - 12.) + 2. * tail * k * (h - 80.) + k * k * h * 0.55;
        let p: id = msg_send![class!(NSValue),valueWithPoint:NSPoint::new(x,y)];
        let _: () = msg_send![positions,addObject:p];
        let s: id = msg_send![class!(NSNumber),numberWithDouble:0.2+0.8*(k*1.6).min(1.)];
        let _: () = msg_send![scales,addObject:s];
        let roll: id = msg_send![class!(NSNumber),numberWithDouble:-0.35+0.20*(u*std::f64::consts::PI*1.5).sin()];
        let _: () = msg_send![rolls,addObject:roll];
    }
    animate(layer, "position", positions);
    animate(layer, "transform.scale", scales);
    animate(layer, "transform.rotation.z", rolls);
    let _: () = msg_send![panel, orderFrontRegardless];
    let _: () = msg_send![panel,performSelector:sel!(close) withObject:nil afterDelay:LIFETIME];
    let _: () = msg_send![panel, release];
}

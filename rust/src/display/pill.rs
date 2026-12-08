use super::*;

pub(crate) const SHAPE: &str = "roostPill";
const KEY: &str = "noNotchStyle";
const PILL: &str = "pill";
const NOTCH: &str = "notch";
const GAP: f64 = 5.;
const CLOSED_RADIUS: f64 = 99.;
const OPEN_RADIUS: f64 = 22.;
const STEPS: usize = 3;
const MAX_STEP: f64 = 6.;

pub(crate) unsafe fn selected() -> bool {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let value: id = msg_send![defaults,stringForKey:ns(KEY)];
    if value == nil {
        return false;
    }
    let selected: cocoa::base::BOOL = msg_send![value,isEqualToString:ns(PILL)];
    selected == YES
}

pub(crate) extern "C" fn choose(sender: &Object, _: Sel, _: id) {
    unsafe {
        let index: isize = msg_send![sender, indexOfSelectedItem];
        let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![defaults,setObject:ns(if index==1 {PILL}else{NOTCH}) forKey:ns(KEY)];
        refresh_appearance();
    }
}

pub(crate) unsafe fn layout(view: id, screen: id, size: NSSize) -> NSRect {
    let cut: NSRect = msg_send![screen, auxiliaryTopLeftArea];
    let floating = cut.size.height == 0. && selected();
    let previous = *(*view).get_ivar::<u8>(SHAPE);
    if previous != floating as u8 {
        (*view).set_ivar(SHAPE, floating as u8);
        let _: () = msg_send![view,setNeedsDisplay:YES];
    }
    let mut target = frame(screen.frame(), size);
    if floating {
        target.origin.y -= GAP;
    }
    target
}

pub(crate) unsafe fn path(bounds: NSRect, inset: f64, progress: f64, pixel: bool) -> id {
    let width = (bounds.size.width - inset * 2.).max(0.);
    let h = bounds.size.height;
    let radius = (CLOSED_RADIUS + (OPEN_RADIUS - CLOSED_RADIUS) * progress)
        .min(h / 2.)
        .min(width / 2.);
    let r = NSRect::new(NSPoint::new(inset, 0.), NSSize::new(width, h));
    if !pixel {
        return msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:r xRadius:radius yRadius:radius];
    }
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    let step = (radius / STEPS as f64).min(MAX_STEP);
    let span = STEPS as f64 * step;
    let start = NSPoint::new(inset + span, 0.);
    let _: () = msg_send![path,moveToPoint:start];
    for (x, y, dx, dy) in [
        (inset + width, 0., -1., 1.),
        (inset + width, h, -1., -1.),
        (inset, h, 1., -1.),
        (inset, 0., 1., 1.),
    ] {
        let horizontal = dx * dy < 0.;
        let point = |a: f64, b: f64| {
            if horizontal {
                NSPoint::new(x + dx * a, y + dy * b)
            } else {
                NSPoint::new(x + dx * b, y + dy * a)
            }
        };
        let _: () = msg_send![path,lineToPoint:point(span,0.)];
        for k in 0..STEPS {
            let along = (k + 1) as f64 * step;
            let _: () = msg_send![path,lineToPoint:point(span-along,k as f64*step)];
            let _: () = msg_send![path,lineToPoint:point(span-along,along)];
        }
    }
    let _: () = msg_send![path, closePath];
    path
}

#[test]
fn native_capsules_inset_both_edges_and_cut_all_four_corners() {
    unsafe {
        let _pool = NSAutoreleasePool::new(nil);
        let bounds = NSRect::new(NSPoint::new(0., 0.), NSSize::new(220., 32.));
        for pixel in [false, true] {
            let outline = path(bounds, 6., 0., pixel);
            let measured: NSRect = msg_send![outline, bounds];
            assert_eq!((measured.origin.x, measured.size.width), (6., 208.));
            for (x, y, inside) in [
                (7., 1., false),
                (213., 31., false),
                (8., 16., true),
                (110., 1., true),
            ] {
                let hit: cocoa::base::BOOL = msg_send![outline,containsPoint:NSPoint::new(x,y)];
                assert_eq!(hit == YES, inside);
            }
        }
    }
}

use super::*;
use crate::theme::{self, Theme};
const CREAM: u32 = 0xf7e7b0;
const MUTED: u32 = 0xa9bde6;
const GOLD: u32 = 0xf2c24e;
const INK: u32 = 0x0b1433;
const TILE: u32 = 0x1a1733;
const BORDER: u32 = 0xe8e0ff;
const DIM: u32 = 0x6b5ea6;
const PINK: u32 = 0xff6ea8;
const TODAY: u32 = 0xff4d4d;
const NUMBER_Y: f64 = 61.;
const NUMBER_SIDE: f64 = 22.;
const LOAD_Y: f64 = 45.;
const WHITE: u32 = 0xffffff;
const FLAG_TICKS: [f64; 4] = [0., 0.5, 0.5, 1.];
const FLAG_LEVELS: [f64; 4] = [1., 1., 0.15, 0.15];
const PIXEL_LOAD: [&str; 3] = ["pixel-monsters-1", "pixel-monsters-2", "pixel-monsters-3"];
const FLOWERS: [(&str, f64); 3] = [
    ("sunflower-11", 11.),
    ("sunflower-14", 14.),
    ("sunflower-17", 17.),
];
pub(super) struct Day {
    pub view: id,
    pub button: id,
    pub weekday: id,
    pub cal: id,
    pub date: id,
    pub items: id,
    pub x: f64,
    pub today: bool,
    pub selected: bool,
}
pub(super) fn active() -> bool {
    matches!(theme::current(), Theme::Pixel | Theme::VanGogh)
}
unsafe fn color(rgb: u32, alpha: f64) -> id {
    let c = |s: u32| f64::from((rgb >> s) & 255) / 255.;
    msg_send![class!(NSColor),colorWithSRGBRed:c(16) green:c(8) blue:c(0) alpha:alpha]
}
pub(super) unsafe fn cream() -> id {
    color(CREAM, 0.96)
}
unsafe fn cg(rgb: u32, alpha: f64) -> *const std::ffi::c_void {
    msg_send![color(rgb, alpha), CGColor]
}
const DECORATION: &str = "RoostCalendarDecoration";
extern "C" fn pass_through(_: &Object, _: Sel, _: NSPoint) -> id {
    nil
}
unsafe fn plate(parent: id, r: NSRect) -> id {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let mut class = ClassDecl::new(DECORATION, class!(NSView)).unwrap();
        class.add_method(
            sel!(hitTest:),
            pass_through as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        class.register();
    });
    let v: id = msg_send![objc::runtime::Class::get(DECORATION).unwrap(), alloc];
    let v: id = msg_send![v,initWithFrame:r];
    let _: () = msg_send![v,setWantsLayer:YES];
    let _: () = msg_send![parent,addSubview:v];
    let _: () = msg_send![v, release];
    msg_send![v, layer]
}
unsafe fn numbers(values: &[f64]) -> id {
    let a: id = msg_send![class!(NSMutableArray), array];
    for v in values {
        let n: id = msg_send![class!(NSNumber),numberWithDouble:*v];
        let _: () = msg_send![a,addObject:n];
    }
    a
}
unsafe fn art(parent: id, name: &str, r: NSRect, blink: bool) {
    let img: id = msg_send![class!(NSImage),imageNamed:string(name)];
    if img == nil {
        return;
    }
    let layer = plate(parent, r);
    let contents: id =
        msg_send![img,CGImageForProposedRect:std::ptr::null_mut::<NSRect>() context:nil hints:nil];
    let _: () = msg_send![layer,setContents:contents];
    let _: () = msg_send![layer,setContentsGravity:string("resizeAspect")];
    if theme::current() == Theme::Pixel {
        let _: () = msg_send![layer,setMagnificationFilter:string("nearest")];
        let _: () = msg_send![layer,setMinificationFilter:string("nearest")];
    }
    if blink {
        let a: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:string("opacity")];
        let _: () = msg_send![a,setValues:numbers(&FLAG_LEVELS)];
        let _: () = msg_send![a,setKeyTimes:numbers(&FLAG_TICKS)];
        let _: () = msg_send![a,setCalculationMode:string("discrete")];
        let _: () = msg_send![a,setDuration:1_f64];
        let _: () = msg_send![a,setRepeatCount:f32::INFINITY];
        let _: () = msg_send![layer,addAnimation:a forKey:string("flagBlink")];
    }
}
pub(super) unsafe fn background(view: id) {
    if theme::current() == Theme::Pixel {
        let layer = plate(view, rect(0., NUMBER_Y + NUMBER_SIDE / 2. - 1., WIDTH, 2.));
        for x in (0..WIDTH as usize).step_by(5) {
            let dot: id = msg_send![class!(CALayer), layer];
            let _: () = msg_send![dot,setFrame:rect(x as f64,0.,2.,2.)];
            let _: () = msg_send![dot,setBackgroundColor:cg(DIM,1.)];
            let _: () = msg_send![layer,addSublayer:dot];
        }
    } else {
        let host = plate(view, rect(0., 0., WIDTH, HEIGHT));
        let gradient: id = msg_send![class!(CAGradientLayer), layer];
        let _: () = msg_send![gradient,setType:string("radial")];
        let _: () = msg_send![gradient,setFrame:rect(0.,0.,WIDTH,HEIGHT)];
        let colors: id = msg_send![class!(NSMutableArray), array];
        for opacity in [0.55, 0.] {
            let _: () = msg_send![colors,addObject:cg(0x050817,opacity)];
        }
        let _: () = msg_send![gradient,setColors:colors];
        let _: () = msg_send![gradient,setStartPoint:NSPoint::new(0.5,0.5)];
        let _: () = msg_send![gradient,setEndPoint:NSPoint::new(1.,1.)];
        let _: () = msg_send![host,addSublayer:gradient];
    }
}
unsafe fn load(d: &Day) -> usize {
    if d.items == nil {
        return 0;
    }
    let a: f64 = msg_send![d.date, timeIntervalSinceReferenceDate];
    let end = add_days(d.cal, d.date, 1);
    let b: f64 = msg_send![end, timeIntervalSinceReferenceDate];
    let n: usize = msg_send![d.items, count];
    (0..n)
        .filter(|&i| {
            let e: id = msg_send![d.items,objectAtIndex:i];
            let start: id = msg_send![e, startDate];
            let end: id = msg_send![e, endDate];
            let s: f64 = msg_send![start, timeIntervalSinceReferenceDate];
            let t: f64 = msg_send![end, timeIntervalSinceReferenceDate];
            s < b && t > a
        })
        .count()
        .min(3)
}
unsafe fn foreground(b: id, rgb: u32, opacity: f64) {
    let title: id = msg_send![b, title];
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    let font: id = msg_send![b, font];
    let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
    let _: () = msg_send![attrs,setObject:color(rgb,opacity) forKey:string("NSColor")];
    let t: id = msg_send![class!(NSAttributedString), alloc];
    let t: id = msg_send![t,initWithString:title attributes:attrs];
    let _: () = msg_send![b,setAttributedTitle:t];
    let _: () = msg_send![t, release];
}
pub(super) unsafe fn day(d: Day) {
    let pixel = theme::current() == Theme::Pixel;
    let middle = d.x + DAY_WIDTH / 2.;
    let x = middle - NUMBER_SIDE / 2.;
    let b = d.button;
    let _: () = msg_send![b,setFrame:rect(x,NUMBER_Y,NUMBER_SIDE,NUMBER_SIDE)];
    let _: () = msg_send![b,setWantsLayer:YES];
    let layer: id = msg_send![b, layer];
    let base: id = msg_send![class!(NSFont),systemFontOfSize:13_f64];
    theme::set_font(b, base);
    let weekend: BOOL = msg_send![d.cal,isDateInWeekend:d.date];
    let _: () = msg_send![d.weekday,setTextColor:color(if pixel{WHITE}else{MUTED},match (pixel,weekend==YES){(true,true)=>0.3,(true,false)=>0.45,(false,true)=>0.6,(false,false)=>0.95})];
    let load = load(&d);
    if pixel {
        let fill = if d.today {
            TODAY
        } else if d.selected {
            PINK
        } else {
            TILE
        };
        let _: () = msg_send![layer,setBackgroundColor:cg(fill,1.)];
        let _: () = msg_send![layer,setBorderColor:cg(if d.today||d.selected{BORDER}else{DIM},1.)];
        let _: () = msg_send![layer,setBorderWidth:2_f64];
        foreground(b, WHITE, if d.today || d.selected { 1. } else { 0.85 });
        if d.today {
            art(
                d.view,
                "pixel-flag",
                rect(middle + 8., NUMBER_Y + 17., 10., 10.),
                true,
            );
        }
        if load > 0 {
            art(
                d.view,
                PIXEL_LOAD[load - 1],
                rect(middle - 10., LOAD_Y, 20., 14.),
                false,
            );
        }
    } else {
        if d.today {
            const HALO_SIDE: f64 = 32.;
            art(
                d.view,
                "paint-halo",
                rect(
                    middle - HALO_SIDE / 2.,
                    NUMBER_Y + (NUMBER_SIDE - HALO_SIDE) / 2.,
                    HALO_SIDE,
                    HALO_SIDE,
                ),
                false,
            );
            let subs: id = msg_send![d.view, subviews];
            let halo: id = msg_send![subs, lastObject];
            let _: () = msg_send![d.view,addSubview:b positioned:1_isize relativeTo:halo];
        } else if d.selected {
            let _: () = msg_send![layer,setBorderColor:cg(GOLD,1.)];
            let _: () = msg_send![layer,setBorderWidth:1.6_f64];
            let _: () = msg_send![layer,setCornerRadius:NUMBER_SIDE/2.];
        }
        foreground(
            b,
            if d.today { INK } else { CREAM },
            if weekend == YES && !d.today && !d.selected {
                0.65
            } else {
                1.
            },
        );
        if load > 0 {
            let (name, side) = FLOWERS[load - 1];
            art(
                d.view,
                name,
                rect(middle - side / 2., LOAD_Y + (14. - side) / 2., side, side),
                false,
            );
        }
    }
}

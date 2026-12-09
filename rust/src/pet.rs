use super::*;
use cocoa::base::BOOL;
use std::cell::Cell;
mod reactions;
pub(crate) use reactions::{headphones, react, Reaction};
const PREF: &str = "showPet";
const FRAME_COUNT: f64 = 8.;
const PAD: f64 = 3.;
const MAX_SIDE: f64 = 28.;
const BLINK_PERIOD: f64 = 4.2;
const HOP_PERIOD: f64 = 0.46;
const BREATH_PERIOD: f64 = 3.4;
const IDLE_MIN: u32 = 20;
const IDLE_RANGE: u32 = 21;
const IDLE_TOLERANCE: f64 = 3.;
const SLEEP_AFTER: f64 = 120.;
const IDLE_EVENTS: u32 = u32::MAX;
const COMBINED: i32 = 0;
const CONTENTS_RECT: &str = "contentsRect";
const ANIMATION: &str = "petPose";
const MOTION: &str = "petMotion";
const HEAD: &str = "petImage";
const BUBBLE: &str = "petHeart";
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(source: i32, event: u32) -> f64;
}
thread_local! {
 static TARGET:Cell<id>=const{Cell::new(nil)};
 static TICK:Cell<id>=const{Cell::new(nil)};
 static SLEEP:Cell<bool>=const{Cell::new(false)};
}
unsafe fn ns(s: &str) -> id {
    let n = NSString::alloc(nil).init_str(s);
    msg_send![n, autorelease]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
pub(crate) unsafe fn enabled() -> bool {
    let v: id = msg_send![defaults(),objectForKey:ns(PREF)];
    v == nil || {
        let b: BOOL = msg_send![v, boolValue];
        b == YES
    }
}
unsafe fn low() -> bool {
    let p: id = msg_send![class!(NSProcessInfo), processInfo];
    let low: BOOL = msg_send![p, isLowPowerModeEnabled];
    low == YES
}
pub(crate) unsafe fn width(h: f64) -> f64 {
    if enabled() && !low() && input_source::peek().is_none() {
        h
    } else {
        0.
    }
}
unsafe fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn set_pose(layer: id, index: usize) {
    let f = frame(index as f64 / FRAME_COUNT, 0., 1. / FRAME_COUNT, 1.);
    let _: () = msg_send![layer,setContentsRect:f];
}
unsafe fn animation(
    layer: id,
    key: &str,
    path: &str,
    values: &[id],
    times: &[f64],
    duration: f64,
    repeat: bool,
) {
    let a: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:ns(path)];
    let array: id = msg_send![class!(NSMutableArray), array];
    let t: id = msg_send![class!(NSMutableArray), array];
    for (v, time) in values.iter().zip(times) {
        let _: () = msg_send![array,addObject:*v];
        let n: id = msg_send![class!(NSNumber),numberWithDouble:*time];
        let _: () = msg_send![t,addObject:n];
    }
    let _: () = msg_send![a,setValues:array];
    let _: () = msg_send![a,setKeyTimes:t];
    let _: () = msg_send![a,setDuration:duration];
    if repeat {
        let _: () = msg_send![a,setRepeatCount:f32::INFINITY];
    }
    if path == CONTENTS_RECT {
        let _: () = msg_send![a,setCalculationMode:ns("discrete")];
    }
    let _: () = msg_send![layer,addAnimation:a forKey:ns(key)];
}
unsafe fn motion(
    layer: id,
    key: &str,
    path: &str,
    values: &[f64],
    times: &[f64],
    duration: f64,
    repeat: bool,
) {
    let nums: Vec<id> = values
        .iter()
        .map(|v| msg_send![class!(NSNumber),numberWithDouble:*v])
        .collect();
    animation(layer, key, path, &nums, times, duration, repeat);
}
extern "C" fn pet(view: &Object, _: Sel, _: id) {
    unsafe {
        let bubble: id = *view.get_ivar(BUBBLE);
        let head: id = *view.get_ivar(HEAD);
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
        reactions::paint(
            head,
            bubble,
            theme::current(),
            reduced == YES,
            Reaction::Heart,
        );
    }
}
unsafe fn schedule_tick() {
    if TICK.get() != nil || !enabled() || low() {
        return;
    }
    let delay = f64::from(IDLE_MIN + libc::arc4random_uniform(IDLE_RANGE));
    let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:target() selector:sel!(tick:) userInfo:nil repeats:NO];
    let _: () = msg_send![t,setTolerance:IDLE_TOLERANCE];
    TICK.set(t);
}
extern "C" fn tick(_: &Object, _: Sel, _: id) {
    unsafe {
        TICK.set(nil);
        if !enabled() || low() {
            return;
        }
        let sleeping = CGEventSourceSecondsSinceLastEventType(COMBINED, IDLE_EVENTS) > SLEEP_AFTER;
        if SLEEP.replace(sleeping) != sleeping {
            wings::choices::refresh();
        } else if !sleeping {
            react(reactions::idle_action(libc::arc4random_uniform(5)));
        }
        schedule_tick();
    }
}
extern "C" fn toggle(_: &Object, _: Sel, b: id) {
    unsafe {
        let on: isize = msg_send![b, state];
        let _: () = msg_send![defaults(),setBool:if on==0{NO}else{YES} forKey:ns(PREF)];
        wings::choices::refresh();
    }
}
unsafe fn target() -> id {
    if TARGET.get() == nil {
        let mut c = ClassDecl::new("RoostPetSettings", class!(NSObject)).unwrap();
        c.add_method(sel!(tick:), tick as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(togglePet:), toggle as extern "C" fn(&Object, Sel, id));
        TARGET.set(msg_send![c.register(), new]);
    }
    TARGET.get()
}
pub(crate) unsafe fn setting(root: id, r: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Thú cưng trên notch","Notch pet") target:target() action:sel!(togglePet:)];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setFrame:r];
    let _: () = msg_send![root,addSubview:b];
}
#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Idle,
    Sleep,
    Dance,
}
pub(crate) struct Mascot {
    button: id,
    head: id,
    heart: id,
    prop: id,
    style: Cell<Option<(theme::Theme, Mood, bool)>>,
}
unsafe fn atlas(t: theme::Theme) -> id {
    let bytes: &[u8] = match t {
        theme::Theme::Standard => include_bytes!("../../Resources/NotchPet/standard.png"),
        theme::Theme::Pixel => include_bytes!("../../Resources/NotchPet/pixel.png"),
        theme::Theme::Cassette => include_bytes!("../../Resources/NotchPet/cassette.png"),
        theme::Theme::VanGogh => include_bytes!("../../Resources/NotchPet/vangogh.png"),
        theme::Theme::Beret => include_bytes!("../../Resources/NotchPet/beret.png"),
    };
    let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
    let rep: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
    msg_send![rep, CGImage]
}
impl Mascot {
    pub(crate) unsafe fn new(root: id) -> Self {
        let cls = Class::get("RoostNotchMascot").unwrap_or_else(|| {
            let mut c = ClassDecl::new("RoostNotchMascot", class!(NSButton)).unwrap();
            c.add_ivar::<id>(HEAD);
            c.add_ivar::<id>(BUBBLE);
            c.add_method(sel!(pet:), pet as extern "C" fn(&Object, Sel, id));
            c.register()
        });
        let b: id = msg_send![cls, new];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setTitle:ns("")];
        let _: () = msg_send![b,setWantsLayer:YES];
        let outline: id = msg_send![b, layer];
        let head: id = msg_send![class!(CALayer), layer];
        let _: () = msg_send![outline,addSublayer:head];
        let heart: id = msg_send![class!(NSImageView), new];
        let img: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("heart.fill") accessibilityDescription:nil];
        let _: () = msg_send![heart,setImage:img];
        let red: id = msg_send![class!(NSColor), systemPinkColor];
        let _: () = msg_send![heart,setContentTintColor:red];
        let _: () = msg_send![heart,setWantsLayer:YES];
        let hl: id = msg_send![heart, layer];
        let _: () = msg_send![hl,setOpacity:0f32];
        let _: () = msg_send![b,addSubview:heart];
        let _: () = msg_send![heart, release];
        (*b).set_ivar(HEAD, head);
        (*b).set_ivar(BUBBLE, heart);
        let _: () = msg_send![b,setTarget:b];
        let _: () = msg_send![b,setAction:sel!(pet:)];
        let _: () = msg_send![b,setToolTip:language::localized("Vuốt ve","Pet me")];
        let _: () = msg_send![b,setAccessibilityLabel:language::localized("Thú cưng trên notch","Notch pet")];
        let _: () = msg_send![root,addSubview:b];
        let _: () = msg_send![b, release];
        Self {
            button: b,
            head,
            heart,
            prop: reactions::prop(head),
            style: Cell::new(None),
        }
    }
    pub(crate) unsafe fn render(
        &self,
        root: id,
        window: NSRect,
        h: f64,
        hidden: bool,
        playing: bool,
        reduced: bool,
    ) {
        let expanded = window.size.height > h;
        let active = enabled() && !low();
        if active && TICK.get() == nil {
            schedule_tick();
            SLEEP.set(CGEventSourceSecondsSinceLastEventType(COMBINED, IDLE_EVENTS) > SLEEP_AFTER)
        } else if !active && TICK.get() != nil {
            let t = TICK.replace(nil);
            let _: () = msg_send![t, invalidate];
        }
        let visible = active && !hidden && (expanded || input_source::peek().is_none());
        let _: () = msg_send![self.button,setHidden:if visible{NO}else{YES}];
        if !visible {
            if self.style.take().is_some() {
                let _: () = msg_send![self.head, removeAllAnimations];
            }
            return;
        }
        let destination = if expanded { tabs::pet_header() } else { root };
        if destination == nil {
            return;
        }
        let unit = if expanded {
            h / theme::expanded_size().scale()
        } else {
            h
        };
        let size = (unit - PAD).min(MAX_SIDE);
        let x = if expanded {
            actions::pet_x() - unit
        } else {
            window.size.width - SHOULDERS_WIDTH - unit
        };
        let y = if expanded { tabs::body_height() } else { 0. };
        let _: () = msg_send![destination,addSubview:self.button positioned:1isize relativeTo:nil];
        let _: () = msg_send![self.button,setFrame:frame(x,y,unit,unit)];
        let _: () = msg_send![self.head,setFrame:frame((unit-size)/2.,1.,size,size)];
        let _: () = msg_send![self.heart,setFrame:frame(unit*0.6,unit*0.55,unit*0.4,unit*0.4)];
        reactions::set_prop(self);
        let mood = if playing {
            Mood::Dance
        } else if SLEEP.get() {
            Mood::Sleep
        } else {
            Mood::Idle
        };
        let t = theme::current();
        if self.style.replace(Some((t, mood, reduced))) == Some((t, mood, reduced)) {
            return;
        }
        let _: () = msg_send![self.head, removeAllAnimations];
        let bubble_layer:id=msg_send![self.heart,layer];
        let _:()=msg_send![bubble_layer,removeAnimationForKey:ns(BUBBLE)];
        let _: () = msg_send![self.head,setContents:atlas(t)];
        set_pose(
            self.head,
            match mood {
                Mood::Idle => 0,
                Mood::Sleep => 4,
                Mood::Dance => 5,
            },
        );
        if reduced {
            return;
        }
        match mood {
            Mood::Idle => {
                let values: Vec<id> = [0, 1, 0]
                    .iter()
                    .map(|i| {
                        let f = frame(*i as f64 / FRAME_COUNT, 0., 1. / FRAME_COUNT, 1.);
                        msg_send![class!(NSValue),valueWithRect:f]
                    })
                    .collect();
                animation(
                    self.head,
                    ANIMATION,
                    CONTENTS_RECT,
                    &values,
                    &[0., 0.94, 1.],
                    BLINK_PERIOD,
                    true,
                )
            }
            Mood::Dance => motion(
                self.head,
                MOTION,
                "transform.translation.y",
                &[0., 3., 0.],
                &[0., 0.5, 1.],
                HOP_PERIOD,
                true,
            ),
            Mood::Sleep => motion(
                self.head,
                MOTION,
                "transform.scale.y",
                &[1., 0.92, 1.],
                &[0., 0.5, 1.],
                BREATH_PERIOD,
                true,
            ),
        }
    }
}

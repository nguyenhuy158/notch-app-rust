use super::*;
use block::ConcreteBlock;
use cocoa::base::BOOL;
use std::cell::Cell;

const ENABLED: &str = "desktopPet.enabled";
const SKIN: &str = "desktopPet.skin";
const SIZE: &str = "desktopPet.size";
const X: &str = "desktopPet.x";
const Y: &str = "desktopPet.y";
const INPUT: &str = "desktopPet.inputRequested";
const SIZES: [usize; 4] = [75, 100, 125, 150];
const WIDTH: f64 = 360.;
const HEIGHT: f64 = 320.;
const COLUMNS: f64 = 5.;
const MARGIN_X: f64 = 24.;
const MARGIN_Y: f64 = 18.;
const YAWN_AFTER: f64 = 42.;
const SLEEP_AFTER_YAWN: f64 = 3.;
const CARRY_SETTLE: f64 = 0.35;
const DRAG_THRESHOLD: f64 = 3.;
const TAP_SECONDS: f64 = 0.35;
const MOUSE: u64 = (1 << 5) | (1 << 6) | (1 << 7);
const KEY_DOWN: u64 = 1 << 10;
const SKIN_TAG: isize = 1;
const FACE_TAG: isize = 41;
const CLOCK_TAG: isize = 42;
const SHARE_ACROSS_SPACES: usize = 1 | 16 | 64;
const FLOATING: isize = 3;
const MIRROR_TOLERANCE: f64 = 0.01;
const OPTIONS_W: f64 = 355.;
const OPTIONS_H: f64 = 185.;
struct Skin {
    key: &'static str,
    title: &'static str,
    image: &'static [u8],
    motion: &'static [u8],
}
macro_rules! skin {
    ($file:literal,$key:literal,$name:literal) => {
        Skin {
            key: $key,
            title: $name,
            image: include_bytes!(concat!("../../Resources/DesktopPet/Frames/", $file, ".png")),
            motion: include_bytes!(concat!("../../Resources/DesktopPet/Motion/", $file, ".png")),
        }
    };
}
const SKINS: [Skin; 8] = [
    skin!("Classic-Black", "Classic Black", "Classic Black"),
    skin!("Ca-Phe-Sua", "Ca-Phe-Sua", "Cà phê sữa"),
    skin!("Bac-Xiu", "Bac-Xiu", "Bạc xỉu"),
    skin!("Matcha", "Matcha", "Matcha"),
    skin!("Khoai-Mon", "Khoai-Mon", "Khoai môn"),
    skin!("Tra-Sua", "Tra-Sua", "Trà sữa"),
    skin!("Me-Den", "Me-Den", "Mè đen"),
    skin!("Tam-The", "Tam-The", "Tam thể"),
];
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
enum Pose {
    Idle,
    Typing,
    Music,
    Carry,
    Sleep,
    Yawn,
    Left,
    Right,
    Lift,
    Lower,
}
impl Pose {
    fn motion(self) -> bool {
        self as usize >= Self::Yawn as usize
    }
    fn column(self) -> usize {
        if self.motion() {
            self as usize - Self::Yawn as usize
        } else {
            self as usize
        }
    }
}
#[derive(Clone, Copy)]
struct Capture {
    start: NSPoint,
    origin: NSPoint,
}
impl Capture {
    fn destination(self, point: NSPoint, carrying: bool) -> Option<NSPoint> {
        let dx = point.x - self.start.x;
        let dy = point.y - self.start.y;
        (carrying || dx.hypot(dy) >= DRAG_THRESHOLD)
            .then(|| NSPoint::new(self.origin.x + dx, self.origin.y + dy))
    }
}
fn carry_pose(dx: f64, dy: f64) -> Pose {
    if dx.abs().max(dy.abs()) < 1. {
        Pose::Carry
    } else if dx.abs() >= dy.abs() {
        if dx.is_sign_negative() {
            Pose::Left
        } else {
            Pose::Right
        }
    } else if dy.is_sign_negative() {
        Pose::Lower
    } else {
        Pose::Lift
    }
}

thread_local! {
 static PAINT:Cell<id>=const{Cell::new(nil)};static PANEL:Cell<id>=const{Cell::new(nil)};static OPTIONS:Cell<id>=const{Cell::new(nil)};static TARGET:Cell<id>=const{Cell::new(nil)};
 static MONITORS:Cell<[id;4]>=const{Cell::new([nil;4])};static BITMAP:Cell<id>=const{Cell::new(nil)};static POSE:Cell<Option<Pose>>=const{Cell::new(None)};
 static MOTION_BITMAP:Cell<id>=const{Cell::new(nil)};static YAWN:Cell<bool>=const{Cell::new(false)};static CARRY:Cell<Option<Pose>>=const{Cell::new(None)};static SETTLE:Cell<id>=const{Cell::new(nil)};static DRAG:Cell<Option<Capture>>=const{Cell::new(None)};static MUSIC:Cell<bool>=const{Cell::new(false)};static SLEEPING:Cell<bool>=const{Cell::new(false)};static PAUSED:Cell<bool>=const{Cell::new(false)};
 static IDLE:Cell<id>=const{Cell::new(nil)};static TAP:Cell<id>=const{Cell::new(nil)};static ACTIVE_SKIN:Cell<Option<usize>>=const{Cell::new(None)};
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
}
#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}
unsafe fn ns(v: &str) -> id {
    let s = NSString::alloc(nil).init_str(v);
    msg_send![s, autorelease]
}
unsafe fn def() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn enabled(key: &str) -> bool {
    let b: BOOL = msg_send![def(),boolForKey:ns(key)];
    b == YES
}
unsafe fn skin_index() -> usize {
    let s: id = msg_send![def(),stringForKey:ns(SKIN)];
    if s == nil {
        return 0;
    }
    SKINS
        .iter()
        .position(|item| {
            let b: BOOL = msg_send![s,isEqualToString:ns(item.key)];
            b == YES
        })
        .unwrap_or(0)
}
unsafe fn scale_index() -> usize {
    let s: usize = msg_send![def(),integerForKey:ns(SIZE)];
    SIZES.iter().position(|v| *v == s).unwrap_or(1)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn sub(tag: isize) -> id {
    let panel = PANEL.get();
    if panel == nil {
        return nil;
    }
    let root: id = msg_send![panel, contentView];
    msg_send![root,viewWithTag:tag]
}
unsafe fn stop(cell: &Cell<id>) {
    let t = cell.replace(nil);
    if t != nil {
        let _: () = msg_send![t, invalidate];
    }
}
unsafe fn timer(cell: &Cell<id>, delay: f64, action: Sel) {
    stop(cell);
    let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:delay target:TARGET.get() selector:action userInfo:nil repeats:NO];
    cell.set(t);
}
const SWING_KEY: &str = "catCarrySwing";
const SWING_STIFFNESS: f64 = 92.;
const SWING_DAMPING: f64 = 7.4;
const BOB_STIFFNESS: f64 = 108.;
const BOB_DAMPING: f64 = 8.4;
unsafe fn swing(from: Pose, to: Pose) {
    let layer = PAINT.get();
    if layer == nil {
        return;
    }
    let _: () = msg_send![layer,removeAnimationForKey:ns(SWING_KEY)];
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
    if reduced == YES {
        return;
    }
    let entering = matches!(to, Pose::Left | Pose::Right | Pose::Lift | Pose::Lower);
    let (path, angle, stiffness, damping) = match if entering { to } else { from } {
        Pose::Left => ("transform.rotation.z", 0.05, SWING_STIFFNESS, SWING_DAMPING),
        Pose::Right => (
            "transform.rotation.z",
            -0.05,
            SWING_STIFFNESS,
            SWING_DAMPING,
        ),
        Pose::Lift => ("transform.translation.y", -4., BOB_STIFFNESS, BOB_DAMPING),
        Pose::Lower => ("transform.translation.y", 4., BOB_STIFFNESS, BOB_DAMPING),
        _ => return,
    };
    let a: id = msg_send![class!(CASpringAnimation),animationWithKeyPath:ns(path)];
    let start: id = msg_send![class!(NSNumber),numberWithDouble:if entering{-angle}else{angle}];
    let end: id = msg_send![class!(NSNumber),numberWithDouble:0f64];
    let _: () = msg_send![a,setFromValue:start];
    let _: () = msg_send![a,setToValue:end];
    let _: () = msg_send![a,setStiffness:stiffness];
    let _: () = msg_send![a,setDamping:damping];
    let duration: f64 = msg_send![a, settlingDuration];
    let _: () = msg_send![a,setDuration:duration];
    let _: () = msg_send![layer,addAnimation:a forKey:ns(SWING_KEY)];
}
unsafe fn draw() {
    let image = sub(FACE_TAG);
    if image == nil {
        return;
    }
    let index = skin_index();
    let changed = ACTIVE_SKIN.replace(Some(index)) != Some(index);
    let layer = PAINT.get();
    if changed {
        for slot in [&BITMAP, &MOTION_BITMAP] {
            let old = slot.replace(nil);
            if old != nil {
                let _: () = msg_send![old, release];
            }
        }
    }
    let pose = if let Some(pose) = CARRY.get() {
        pose
    } else if TAP.get() != nil {
        Pose::Typing
    } else if MUSIC.get() {
        Pose::Music
    } else if YAWN.get() {
        Pose::Yawn
    } else if SLEEPING.get() {
        Pose::Sleep
    } else {
        Pose::Idle
    };
    if POSE.replace(Some(pose)) != Some(pose) || changed {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
        let (slot, bytes) = if pose.motion() {
            (&MOTION_BITMAP, SKINS[index].motion)
        } else {
            (&BITMAP, SKINS[index].image)
        };
        if slot.get() == nil {
            let data: id =
                msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
            let rep: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
            slot.set(msg_send![rep, retain]);
        }
        let rep = slot.get();
        let cg: id = msg_send![rep, CGImage];
        let _: () = msg_send![layer,setContents:cg];
        let _: () =
            msg_send![layer,setContentsRect:rect(pose.column() as f64/COLUMNS,0.,1./COLUMNS,1.)];
        let _: () = msg_send![layer,removeAnimationForKey:ns("groove")];
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
        if pose == Pose::Music && reduced == NO {
            let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:ns("transform.translation.y")];
            let v: id = msg_send![class!(NSNumber),numberWithDouble:2f64];
            let _: () = msg_send![a,setToValue:v];
            let _: () = msg_send![a,setDuration:0.31f64];
            let _: () = msg_send![a,setAutoreverses:YES];
            let _: () = msg_send![a,setRepeatCount:f32::INFINITY];
            let _: () = msg_send![layer,addAnimation:a forKey:ns("groove")];
        }
        let _: () = msg_send![class!(CATransaction), commit];
    }
}
pub(crate) unsafe fn focus_changed() {
    let f = sub(CLOCK_TAG);
    if f == nil {
        return;
    }
    let m = focus::remaining_minutes();
    let _: () = msg_send![f,setHidden:if m.is_some(){NO}else{YES}];
    if let Some(n) = m {
        let _: () = msg_send![f,setStringValue:ns(&format!("{}m",n))];
    }
}
pub(crate) unsafe fn music(on: bool) {
    if MUSIC.replace(on) != on {
        if PANEL.get() != nil {
            awake();
        }
        draw();
    }
}
unsafe fn awake() {
    SLEEPING.set(false);
    YAWN.set(false);
    IDLE.with(|c| timer(c, YAWN_AFTER, sel!(yawnCat:)));
}
extern "C" fn yawn(_: &Object, _: Sel, _: id) {
    unsafe {
        IDLE.set(nil);
        YAWN.set(true);
        draw();
        IDLE.with(|c| timer(c, SLEEP_AFTER_YAWN, sel!(sleepCat:)));
    }
}
extern "C" fn settle(_: &Object, _: Sel, _: id) {
    unsafe {
        SETTLE.set(nil);
        if let Some(previous) = CARRY.get() {
            CARRY.set(Some(Pose::Carry));
            swing(previous, Pose::Carry);
            draw();
        }
    }
}
extern "C" fn sleep(_: &Object, _: Sel, _: id) {
    unsafe {
        IDLE.set(nil);
        YAWN.set(false);
        SLEEPING.set(true);
        draw();
    }
}
extern "C" fn untap(_: &Object, _: Sel, _: id) {
    unsafe {
        TAP.set(nil);
        draw();
    }
}
unsafe fn tap() {
    if PANEL.get() == nil {
        return;
    }
    awake();
    TAP.with(|c| timer(c, TAP_SECONDS, sel!(resetTap:)));
    draw();
}
unsafe fn pointer() {
    let p = PANEL.get();
    if p == nil || DRAG.get().is_some() {
        return;
    }
    let pos: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    let f: NSRect = msg_send![p, frame];
    let u = (pos.x - f.origin.x) / f.size.width;
    let v = (pos.y - f.origin.y) / f.size.height;
    let hit = if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) && BITMAP.get() != nil {
        let pose = POSE.get().unwrap_or(Pose::Idle);
        let hit_bitmap = if pose.motion() {
            MOTION_BITMAP.get()
        } else {
            BITMAP.get()
        };
        let px = (pose.column() as f64 * WIDTH + u * WIDTH) as isize;
        let py = ((1. - v) * HEIGHT).floor().clamp(0., HEIGHT - 1.) as isize;
        let color: id = msg_send![hit_bitmap,colorAtX:px y:py];
        color != nil && {
            let a: f64 = msg_send![color, alphaComponent];
            a > MIRROR_TOLERANCE
        }
    } else {
        false
    };
    let _: () = msg_send![p,setIgnoresMouseEvents:if hit{NO}else{YES}];
    if hit && (SLEEPING.get() || YAWN.get()) {
        awake();
        draw();
    }
}
unsafe fn update_monitors() {
    let old = MONITORS.replace([nil; 4]);
    for m in old {
        if m != nil {
            let _: () = msg_send![class!(NSEvent),removeMonitor:m];
            let _: () = msg_send![m, release];
        }
    }
    if PANEL.get() == nil {
        return;
    }
    let gm = ConcreteBlock::new(|_: id| pointer()).copy();
    let lm = ConcreteBlock::new(|e: id| {
        pointer();
        e
    })
    .copy();
    let global: id =
        msg_send![class!(NSEvent),addGlobalMonitorForEventsMatchingMask:MOUSE handler:&*gm];
    let local: id =
        msg_send![class!(NSEvent),addLocalMonitorForEventsMatchingMask:MOUSE handler:&*lm];
    let mut items = [global, local, nil, nil];
    if enabled(INPUT) && CGPreflightListenEventAccess() {
        let g = ConcreteBlock::new(|_: id| {
            if IsSecureEventInputEnabled() == 0 {
                tap()
            }
        })
        .copy();
        let l = ConcreteBlock::new(|e: id| {
            if IsSecureEventInputEnabled() == 0 {
                tap()
            }
            e
        })
        .copy();
        items[2] =
            msg_send![class!(NSEvent),addGlobalMonitorForEventsMatchingMask:KEY_DOWN handler:&*g];
        items[3] =
            msg_send![class!(NSEvent),addLocalMonitorForEventsMatchingMask:KEY_DOWN handler:&*l];
    }
    for m in items {
        if m != nil {
            let _: id = msg_send![m, retain];
        }
    }
    MONITORS.set(items);
}
fn geometry(visible: NSRect, saved: Option<NSPoint>, scale: f64) -> NSRect {
    let s = scale
        .min(((visible.size.width - MARGIN_X).max(1.)) / WIDTH)
        .min(((visible.size.height - MARGIN_Y).max(1.)) / HEIGHT);
    let w = WIDTH * s;
    let h = HEIGHT * s;
    let max_x = visible.origin.x + visible.size.width - w;
    let max_y = visible.origin.y + visible.size.height - h;
    let point = saved.unwrap_or(NSPoint::new(max_x - MARGIN_X, visible.origin.y + MARGIN_Y));
    rect(
        point.x.clamp(visible.origin.x, max_x),
        point.y.clamp(visible.origin.y, max_y),
        w,
        h,
    )
}
unsafe fn place() {
    let p = PANEL.get();
    if p == nil {
        return;
    }
    let read = |key: &str| -> Option<f64> {
        let v: id = msg_send![def(),objectForKey:ns(key)];
        if v == nil {
            return None;
        }
        let n: f64 = msg_send![v, doubleValue];
        n.is_finite().then_some(n)
    };
    let mut saved = read(X).zip(read(Y)).map(|(x, y)| NSPoint::new(x, y));
    let mut screen: id = msg_send![class!(NSScreen), mainScreen];
    if screen == nil {
        return;
    }
    let scale = SIZES[scale_index()] as f64 / 100.;
    if let Some(point) = saved {
        let screens: id = msg_send![class!(NSScreen), screens];
        let count: usize = msg_send![screens, count];
        let mut best = 0f64;
        for i in 0..count {
            let s: id = msg_send![screens,objectAtIndex:i];
            let f: NSRect = msg_send![s, frame];
            let iw =
                (point.x + WIDTH * scale).min(f.origin.x + f.size.width) - point.x.max(f.origin.x);
            let ih = (point.y + HEIGHT * scale).min(f.origin.y + f.size.height)
                - point.y.max(f.origin.y);
            let area = iw.max(0.) * ih.max(0.);
            if area > best {
                best = area;
                screen = s
            }
        }
        if best == 0. {
            saved = None
        }
    }
    let visible: NSRect = msg_send![screen, visibleFrame];
    let f = geometry(visible, saved, scale);
    let _: () = msg_send![p,setFrame:f display:YES];
    let root: id = msg_send![p, contentView];
    let _: () = msg_send![root,setBoundsSize:NSSize::new(WIDTH,HEIGHT)];
    pointer();
}
extern "C" fn hit_view(this: &Object, _: Sel, _: NSPoint) -> id {
    this as *const Object as id
}
extern "C" fn down(_: &Object, _: Sel, _: id) {
    unsafe {
        let p = PANEL.get();
        if p == nil {
            return;
        }
        let pos: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let f: NSRect = msg_send![p, frame];
        DRAG.set(Some(Capture {
            start: pos,
            origin: f.origin,
        }));
        awake();
        draw();
    }
}
extern "C" fn drag(_: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(capture) = DRAG.get() {
            let pos: NSPoint = msg_send![class!(NSEvent), mouseLocation];
            let panel = PANEL.get();
            if let Some(dest) = capture.destination(pos, CARRY.get().is_some()) {
                let old: NSRect = msg_send![panel, frame];
                let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
                let reduced: BOOL = msg_send![ws, accessibilityDisplayShouldReduceMotion];
                let pose = if reduced == YES {
                    Pose::Carry
                } else {
                    carry_pose(dest.x - old.origin.x, dest.y - old.origin.y)
                };
                let previous = CARRY.replace(Some(pose)).unwrap_or(Pose::Idle);
                if previous != pose {
                    swing(previous, pose);
                }
                draw();
                let _: () = msg_send![panel,setFrameOrigin:dest];
                SETTLE.with(|c| timer(c, CARRY_SETTLE, sel!(settleCat:)));
            }
        }
    }
}
extern "C" fn up(_: &Object, _: Sel, _: id) {
    unsafe {
        DRAG.set(None);
        if let Some(previous) = CARRY.take() {
            swing(previous, Pose::Idle);
            SETTLE.with(stop_timer);
            let f: NSRect = msg_send![PANEL.get(), frame];
            let _: () = msg_send![def(),setDouble:f.origin.x forKey:ns(X)];
            let _: () = msg_send![def(),setDouble:f.origin.y forKey:ns(Y)];
            place();
            awake();
            draw();
        }
    }
}
unsafe fn refresh() {
    let want = enabled(ENABLED) && !PAUSED.get();
    if !want {
        let p = PANEL.replace(nil);
        if p != nil {
            update_monitors();
            IDLE.with(stop_timer);
            TAP.with(stop_timer);
            SETTLE.with(stop_timer);
            CARRY.set(None);
            YAWN.set(false);
            DRAG.set(None);
            SLEEPING.set(false);
            PAINT.set(nil);
            ACTIVE_SKIN.set(None);
            POSE.set(None);
            for slot in [&BITMAP, &MOTION_BITMAP] {
                let bitmap = slot.replace(nil);
                if bitmap != nil {
                    let _: () = msg_send![bitmap, release];
                }
            }

            let _: () = msg_send![p,orderOut:nil];
            let _: () = msg_send![p, release];
        }
        return;
    }
    if PANEL.get() == nil {
        let p: id = msg_send![class!(NSPanel), alloc];
        let r = rect(0., 0., WIDTH, HEIGHT);
        let p: id = msg_send![p,initWithContentRect:r styleMask:128usize backing:2usize defer:NO];
        let c = Class::get("RoostCatArt").unwrap_or_else(|| {
            let mut c = ClassDecl::new("RoostCatArt", class!(NSView)).unwrap();
            c.add_method(
                sel!(hitTest:),
                hit_view as extern "C" fn(&Object, Sel, NSPoint) -> id,
            );
            for (s, f) in [
                (sel!(mouseDown:), down as extern "C" fn(&Object, Sel, id)),
                (sel!(mouseDragged:), drag),
                (sel!(mouseUp:), up),
            ] {
                c.add_method(s, f);
            }
            c.register()
        });
        let root: id = msg_send![c, alloc];
        let root: id = msg_send![root,initWithFrame:r];
        let face: id = msg_send![class!(NSImageView), alloc];
        let face: id = msg_send![face,initWithFrame:r];
        let _: () = msg_send![face,setTag:FACE_TAG];
        let _: () = msg_send![face,setWantsLayer:YES];
        let host: id = msg_send![face, layer];
        let paint: id = msg_send![class!(CALayer), layer];
        let _: () = msg_send![paint,setFrame:r];
        let _: () = msg_send![host,addSublayer:paint];
        PAINT.set(paint);
        let _: () = msg_send![root,addSubview:face];
        let _: () = msg_send![face, release];
        let clock: id = msg_send![class!(NSTextField),labelWithString:ns("")];
        let _: () = msg_send![clock,setTag:CLOCK_TAG];
        let _: () = msg_send![clock,setFrame:rect(160.,40.,85.,23.)];
        let _: () = msg_send![root,addSubview:clock];
        let _: () = msg_send![p,setContentView:root];
        let _: () = msg_send![root, release];
        let clear: id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![p,setBackgroundColor:clear];
        let _: () = msg_send![p,setOpaque:NO];
        let _: () = msg_send![p,setHasShadow:NO];
        let _: () = msg_send![p,setHidesOnDeactivate:NO];
        let _: () = msg_send![p,setLevel:FLOATING];
        let _: () = msg_send![p,setCollectionBehavior:SHARE_ACROSS_SPACES];
        let _: () = msg_send![p,setIgnoresMouseEvents:YES];
        PANEL.set(p);
        draw();
        place();
        focus_changed();
        awake();
        update_monitors();
        let _: () = msg_send![p, orderFrontRegardless];
    } else {
        draw();
        place();
    }
}
fn stop_timer(cell: &Cell<id>) {
    unsafe {
        stop(cell);
    }
}
extern "C" fn change(_: &Object, _: Sel, b: id) {
    unsafe {
        let tag: isize = msg_send![b, tag];
        if tag == SKIN_TAG {
            let i: usize = msg_send![b, indexOfSelectedItem];
            if let Some(s) = SKINS.get(i) {
                let _: () = msg_send![def(),setObject:ns(s.key) forKey:ns(SKIN)];
            }
        } else {
            let i: usize = msg_send![b, indexOfSelectedItem];
            if let Some(s) = SIZES.get(i) {
                let _: () = msg_send![def(),setInteger:*s forKey:ns(SIZE)];
            }
        }
        refresh();
    }
}
extern "C" fn toggle(_: &Object, _: Sel, b: id) {
    unsafe {
        let on: isize = msg_send![b, state];
        let _: () = msg_send![def(),setBool:if on==0{NO}else{YES} forKey:ns(ENABLED)];
        refresh();
    }
}
extern "C" fn input(_: &Object, _: Sel, b: id) {
    unsafe {
        let desired: isize = msg_send![b, state];
        let granted =
            desired != 0 && (CGPreflightListenEventAccess() || CGRequestListenEventAccess());
        let _: () = msg_send![def(),setBool:if granted{YES}else{NO} forKey:ns(INPUT)];
        let _: () = msg_send![b,setState:granted as isize];
        update_monitors();
    }
}
extern "C" fn pause(_: &Object, _: Sel, _: id) {
    unsafe {
        PAUSED.set(true);
        refresh();
    }
}
extern "C" fn wake(_: &Object, _: Sel, _: id) {
    unsafe {
        PAUSED.set(false);
        refresh();
    }
}
extern "C" fn screen(_: &Object, _: Sel, _: id) {
    unsafe {
        place();
    }
}
extern "C" fn options(_: &Object, _: Sel, _: id) {
    unsafe {
        show_options();
    }
}
pub(crate) unsafe fn start() {
    let mut c = ClassDecl::new("RoostDesktopCat", class!(NSObject)).unwrap();
    for (s, f) in [
        (
            sel!(desktopCat:),
            options as extern "C" fn(&Object, Sel, id),
        ),
        (sel!(toggleCat:), toggle),
        (sel!(catInput:), input),
        (sel!(catChange:), change),
        (sel!(sleepCat:), sleep),
        (sel!(yawnCat:), yawn),
        (sel!(settleCat:), settle),
        (sel!(resetTap:), untap),
        (sel!(pauseCat:), pause),
        (sel!(resumeCat:), wake),
        (sel!(repositionCat:), screen),
    ] {
        c.add_method(s, f)
    }
    let t: id = msg_send![c.register(), new];
    TARGET.set(t);
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let center: id = msg_send![ws, notificationCenter];
    for (name, action) in [
        ("NSWorkspaceScreensDidSleepNotification", sel!(pauseCat:)),
        ("NSWorkspaceScreensDidWakeNotification", sel!(resumeCat:)),
        ("NSWorkspaceWillSleepNotification", sel!(pauseCat:)),
        ("NSWorkspaceDidWakeNotification", sel!(resumeCat:)),
        (
            "NSWorkspaceSessionDidResignActiveNotification",
            sel!(pauseCat:),
        ),
        (
            "NSWorkspaceSessionDidBecomeActiveNotification",
            sel!(resumeCat:),
        ),
    ] {
        let _: () = msg_send![center,addObserver:t selector:action name:ns(name) object:nil];
    }
    let c: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![c,addObserver:t selector:sel!(repositionCat:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
    refresh();
}
pub(crate) unsafe fn setting(root: id, r: NSRect) {
    let b: id = msg_send![class!(NSButton),buttonWithTitle:language::localized("Thú cưng trên desktop…","Desktop pet…") target:TARGET.get() action:sel!(desktopCat:)];
    let _: () = msg_send![b,setFrame:r];
    let _: () = msg_send![root,addSubview:b];
}
unsafe fn show_options() {
    if OPTIONS.get() == nil {
        let w: id = msg_send![class!(NSWindow), alloc];
        let w: id = msg_send![w,initWithContentRect:rect(0.,0.,OPTIONS_W,OPTIONS_H) styleMask:3usize backing:2usize defer:NO];
        let _: () = msg_send![w,setReleasedWhenClosed:NO];
        let _: () =
            msg_send![w,setTitle:language::localized("Thú cưng trên desktop","Desktop pet")];
        let root: id = msg_send![w, contentView];
        let t = TARGET.get();
        for (key, label, action, y) in [
            (
                ENABLED,
                language::localized("Hiện mèo trên desktop", "Show desktop cat"),
                sel!(toggleCat:),
                146.,
            ),
            (
                INPUT,
                language::localized("Phản ứng khi gõ phím", "React to typing"),
                sel!(catInput:),
                19.,
            ),
        ] {
            let b: id = msg_send![class!(NSButton),checkboxWithTitle:label target:t action:action];
            let _: () = msg_send![b,setFrame:rect(18.,y,OPTIONS_W-36.,24.)];
            let _: () = msg_send![b,setState:enabled(key) as isize];
            let _: () = msg_send![root,addSubview:b];
        }
        for (index, (title, y)) in [
            (language::localized("Bộ lông", "Coat"), 100.),
            (language::localized("Kích cỡ", "Size"), 62.),
        ]
        .into_iter()
        .enumerate()
        {
            let lbl: id = msg_send![class!(NSTextField),labelWithString:title];
            let _: () = msg_send![lbl,setFrame:rect(19.,y,80.,22.)];
            let _: () = msg_send![root,addSubview:lbl];
            let pop: id = msg_send![class!(NSPopUpButton), alloc];
            let pop: id = msg_send![pop,initWithFrame:rect(107.,y,226.,26.) pullsDown:NO];
            if index == 0 {
                for skin in SKINS {
                    let _: () = msg_send![pop,addItemWithTitle:ns(skin.title)];
                }
            } else {
                for size in SIZES {
                    let _: () = msg_send![pop,addItemWithTitle:ns(&format!("{size}%"))];
                }
            }
            let _: () = msg_send![pop,setTag:if index==0{SKIN_TAG}else{0isize}];
            let _: () = msg_send![pop,setTarget:t];
            let _: () = msg_send![pop,setAction:sel!(catChange:)];
            let _: () =
                msg_send![pop,selectItemAtIndex:if index==0{skin_index()}else{scale_index()}];
            let _: () = msg_send![root,addSubview:pop];
            let _: () = msg_send![pop, release];
        }
        let _: () = msg_send![w, center];
        OPTIONS.set(w);
    }
    let _: () = msg_send![OPTIONS.get(),makeKeyAndOrderFront:nil];
}
#[test]
fn position_clamps_after_screen_resize() {
    let f = geometry(
        rect(-100., 10., 500., 380.),
        Some(NSPoint::new(900., -20.)),
        1.,
    );
    assert_eq!((f.origin.x, f.origin.y), (40., 10.));
    assert_eq!((f.size.width, f.size.height), (WIDTH, HEIGHT));
}

#[test]
fn movement_threshold_and_sprite_selection() {
    let capture = Capture {
        start: NSPoint::new(90., 100.),
        origin: NSPoint::new(40., 50.),
    };
    assert!(capture
        .destination(NSPoint::new(91., 101.), false)
        .is_none());
    assert_eq!(
        capture
            .destination(NSPoint::new(96., 99.), false)
            .unwrap()
            .x,
        46.
    );
    assert_eq!(carry_pose(-6., 1.), Pose::Left);
    assert_eq!(carry_pose(4., 1.), Pose::Right);
    assert_eq!(carry_pose(-1., 5.), Pose::Lift);
    assert_eq!(carry_pose(0., -4.), Pose::Lower);
    assert_eq!(Pose::Yawn.column(), 0);
    assert_eq!(Pose::Lower.column(), 4);
}

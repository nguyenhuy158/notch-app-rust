use super::*;
use std::f64::consts::TAU;
use std::time::Instant;

const BUTTON_TAG_OFFSET: isize = 1000;
const MODE_X: f64 = 317.;
const MODE_WIDTH: f64 = 26.;
const MODE_TOP: f64 = 96.;
const MODE_STEP: f64 = 27.;
const FACE: &str = "RoostCassettePlayer";
const STATE: &str = "cassetteState";
const SHELL_W: f64 = 316.;
const SHELL_H: f64 = 150.;
const SCALE: f64 = 0.82;
const LEFT: f64 = 2.;
const BOTTOM: f64 = 3.;
const EJECT: isize = 88;
const BURST: f64 = 0.7;
const DRAG: f64 = 6.;
const REELS: [f64; 2] = [100., 216.];
const HUB: f64 = 20.;
const SHELL: u32 = 0x2b2621;
const EDGE: u32 = 0x4a4038;
const LABEL: u32 = 0xf0e3cc;
const BAND: u32 = 0xff8a5c;
const LINE: u32 = 0xbaa88a;
const WINDOW: u32 = 0x1c1714;
const TAPE: u32 = 0x593b26;
const INK: u32 = SHELL;
const MARKER: u32 = 0xe33b3b;
const PLATE: u32 = 0x241f1c;
const NOTE: u32 = 0xfff5b8;
const MECHANICAL: u32 = 0xe8dbc2;
const PRESSED: u32 = 0xcab590;
const FONT: &str = "MarkerFelt-Thin";
const SPIN: &str = "spin";
const SPIN_NORMAL: f64 = 2.4;
const SPIN_FAST: f64 = 0.35;
const TIMER_TICK: f64 = 1.;
const TOP: f64 = BOTTOM + SHELL_H * SCALE;
const KEY_X: f64 = 266.;
const KEY_W: f64 = 45.;
const KEY_H: f64 = 25.;
const KEY_PITCH: f64 = 31.;
const KEY_LABELS: [(&str, &str); 4] = [
    ("Bài trước", "Previous"),
    ("Phát hoặc tạm dừng", "Play or pause"),
    ("Bài tiếp", "Next"),
    ("Mở ứng dụng nhạc", "Open the player"),
];
const ACTIONS: [isize; 4] = [PREVIOUS, PLAY, NEXT, EJECT];

struct State {
    parent: id,
    title: String,
    artist: String,
    source: String,
    icon: id,
    playing: bool,
    duration: f64,
    position: f64,
    refreshed: Instant,
    drag: Option<(f64, f64)>,
    target: Option<f64>,
    burst: Option<Instant>,
    hubs: [id; 2],
    buttons: [id; 4],
    modes: [id; 2],
    speed: f64,
    timer: id,
}
impl State {
    fn position(&self) -> f64 {
        if let Some(v) = self.target {
            return v;
        }
        let position = self.position
            + if self.playing {
                self.refreshed.elapsed().as_secs_f64()
            } else {
                0.
            };
        if self.duration > 0. {
            position.clamp(0., self.duration)
        } else {
            position.max(0.)
        }
    }
    fn fast(&self) -> bool {
        self.target.is_some()
            || self
                .burst
                .is_some_and(|start| start.elapsed().as_secs_f64() < BURST)
    }
}

unsafe fn state<'a>(face: id) -> &'a mut State {
    &mut *(*(*face).get_ivar::<usize>(STATE) as *mut State)
}

fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
fn box_at(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    frame(
        LEFT + x * SCALE,
        TOP - (y + h) * SCALE,
        w * SCALE,
        h * SCALE,
    )
}
unsafe fn color(rgb: u32) -> id {
    let channel = |shift: u32| ((rgb >> shift) & 255) as f64 / 255.;
    msg_send![class!(NSColor),colorWithSRGBRed:channel(16) green:channel(8) blue:channel(0) alpha:1f64]
}
unsafe fn fill(area: NSRect, radius: f64, rgb: u32) {
    let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:area xRadius:radius yRadius:radius];
    let _: () = msg_send![color(rgb), setFill];
    let _: () = msg_send![path, fill];
}
unsafe fn panel(x: f64, y: f64, w: f64, h: f64, r: f64, c: u32) {
    fill(box_at(x, y, w, h), r * SCALE, c);
}
unsafe fn polygon(points: &[(f64, f64)], rgb: u32) {
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    for (i, (x, y)) in points.iter().enumerate() {
        let p = NSPoint::new(LEFT + x * SCALE, TOP - y * SCALE);
        if i == 0 {
            let _: () = msg_send![path,moveToPoint:p];
        } else {
            let _: () = msg_send![path,lineToPoint:p];
        }
    }
    let _: () = msg_send![path, closePath];
    let _: () = msg_send![color(rgb), setFill];
    let _: () = msg_send![path, fill];
}
unsafe fn text(value: id, area: NSRect, size: f64, alignment: isize) {
    let mut font: id = msg_send![class!(NSFont),fontWithName:string(FONT) size:size*SCALE];
    if font == nil {
        font = msg_send![class!(NSFont),systemFontOfSize:size*SCALE];
    }
    let style: id = msg_send![class!(NSMutableParagraphStyle), new];
    let _: () = msg_send![style,setAlignment:alignment];
    let _: () = msg_send![style,setLineBreakMode:4isize];
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    for (k, v) in [
        ("NSFont", font),
        ("NSColor", color(INK)),
        ("NSParagraphStyle", style),
    ] {
        let _: () = msg_send![attrs,setObject:v forKey:string(k)];
    }
    let _: () = msg_send![value,drawInRect:area withAttributes:attrs];
    let _: () = msg_send![style, release];
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}
unsafe fn counter(s: &State) -> id {
    if s.title.is_empty() {
        string("--:-- / --:--")
    } else if s.duration <= 0. {
        localized("● Trực tiếp", "● Live")
    } else {
        string(&format!("{} / {}", clock(s.position()), clock(s.duration)))
    }
}

extern "C" fn draw(this: &Object, _: Sel, _: NSRect) {
    unsafe {
        let s = state(this as *const _ as id);
        let ratio = if s.duration > 0. {
            (s.position() / s.duration).clamp(0., 1.)
        } else {
            0.
        };
        panel(0., 0., SHELL_W, SHELL_H, 14., EDGE);
        panel(2., 2., SHELL_W - 4., SHELL_H - 4., 12., SHELL);
        panel(14., 10., 288., 86., 6., LABEL);
        panel(14., 10., 288., 20., 6., BAND);
        panel(14., 20., 288., 10., 0., BAND);
        text(string("SIDE A"), box_at(24., 12., 60., 16.), 12., 0);
        text(counter(s), box_at(142., 12., 148., 16.), 12., 2);
        let progress = 268. * ratio;
        panel(24., 35., 268., 2., 1., LINE);
        panel(24., 34., progress.max(2.), 3., 1., MARKER);
        polygon(
            &[
                (20.5 + progress, 29.),
                (27.5 + progress, 29.),
                (24. + progress, 35.),
            ],
            INK,
        );
        let available = if s.artist.is_empty() { 268. } else { 166. };
        let title = if s.title.is_empty() {
            localized("Chưa có băng", "No tape")
        } else {
            string(&s.title)
        };
        text(title, box_at(24., 39., available, 24.), 19., 0);
        if !s.artist.is_empty() {
            text(
                string(&format!("— {}", s.artist)),
                box_at(194., 44., 98., 17.),
                12.,
                2,
            );
        }
        for y in [65., 75., 85.] {
            panel(24., y, 268., 1., 0., LINE);
        }
        panel(72., 62., 172., 38., 19., WINDOW);
        panel(118., 76., 80., 10., 0., TAPE);
        for (x, wound) in REELS.into_iter().zip([1. - ratio, ratio]) {
            let r = 10. + 7. * wound;
            panel(x - 18., 63., 36., 36., 18., 0x3b332b);
            panel(x - r, 81. - r, r * 2., r * 2., r, TAPE);
        }
        polygon(
            &[(62., 150.), (80., 114.), (236., 114.), (254., 150.)],
            PLATE,
        );
        for x in [96., 212.] {
            panel(x, 130., 8., 8., 4., SHELL);
        }
        if s.fast() {
            for i in 0..8 {
                let y = (i * 19 + 7) % 143;
                panel((i * 17 % 57) as f64, y as f64, 86., 0.6, 0., LINE);
            }
        }
        if let Some(target) = s.target {
            panel(66., 96., 184., 29., 2., NOTE);
            let base = s.drag.map(|d| d.1).unwrap_or(target);
            let arrow = if target < base { "◀◀" } else { "▶▶" };
            text(
                string(&format!(
                    "{arrow}  {} / {}",
                    clock(target),
                    clock(s.duration)
                )),
                box_at(68., 98., 180., 26.),
                20.,
                1,
            );
        }
        if s.icon != nil {
            let _: () = msg_send![s.icon,drawInRect:box_at(287.,0.,25.,25.)];
        }
    }
}

pub(crate) unsafe fn wing_tape() -> id {
    const WIDTH: f64 = 48.;
    const HEIGHT: f64 = 32.;
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithSize:NSSize::new(WIDTH,HEIGHT)];
    let _: () = msg_send![image, lockFocus];
    fill(frame(0., 0., WIDTH, HEIGHT), 3., EDGE);
    fill(frame(1., 1., 46., 30.), 3., SHELL);
    fill(frame(3., 14., 42., 15.), 2., LABEL);
    fill(frame(3., 24., 42., 5.), 1., BAND);
    fill(frame(12., 9., 24., 7.), 3., WINDOW);
    for x in [15., 28.] {
        fill(frame(x, 10., 5., 5.), 2.5, LABEL);
        fill(frame(x + 1.5, 11.5, 2., 2.), 1., INK);
    }
    let _: () = msg_send![image, unlockFocus];
    msg_send![image, autorelease]
}
pub(crate) unsafe fn hub_image() -> id {
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithSize:NSSize::new(HUB,HUB)];
    let _: () = msg_send![image, lockFocus];
    fill(frame(1., 1., 18., 18.), 9., LABEL);
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    for i in 0..6 {
        let (sin, cos) = (TAU * i as f64 / 6.).sin_cos();
        let _: () = msg_send![path,moveToPoint:NSPoint::new(10.+3.*cos,10.+3.*sin)];
        let _: () = msg_send![path,lineToPoint:NSPoint::new(10.+7.5*cos,10.+7.5*sin)];
    }
    let _: () = msg_send![path,setLineCapStyle:1usize];
    let _: () = msg_send![path,setLineWidth:2.4f64];
    let _: () = msg_send![color(INK), setStroke];
    let _: () = msg_send![path, stroke];
    let _: () = msg_send![image, unlockFocus];
    msg_send![image, autorelease]
}

unsafe fn update(face: id) {
    let s = state(face);
    let speed = if s.fast() {
        SPIN_FAST
    } else if s.playing {
        SPIN_NORMAL
    } else {
        0.
    };
    if speed != s.speed {
        for layer in s.hubs {
            let key = string(SPIN);
            let _: () = msg_send![layer,removeAnimationForKey:key];
            if speed > 0. {
                let animation: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:string("transform.rotation.z")];
                let start: id = msg_send![class!(NSNumber),numberWithDouble:0f64];
                let end: id = msg_send![class!(NSNumber),numberWithDouble:-TAU];
                let _: () = msg_send![animation,setFromValue:start];
                let _: () = msg_send![animation,setToValue:end];
                let _: () = msg_send![animation,setDuration:speed];
                let _: () = msg_send![animation,setRepeatCount:f32::INFINITY];
                let _: () = msg_send![layer,addAnimation:animation forKey:key];
            }
        }
        s.speed = speed;
    }
    for (i, (button, symbol_name)) in s
        .buttons
        .into_iter()
        .zip([
            "backward.fill",
            if s.playing { "pause.fill" } else { "play.fill" },
            "forward.fill",
            "eject.fill",
        ])
        .enumerate()
    {
        let down = (i == 1 && s.playing) || (i == 2 && s.fast());
        let layer: id = msg_send![button, layer];
        let cg: id = msg_send![color(if down { PRESSED } else { MECHANICAL }), CGColor];
        let _: () = msg_send![layer,setBackgroundColor:cg];
        let _: () = msg_send![button,setFrame:frame(KEY_X,TOP-KEY_H-i as f64*KEY_PITCH,KEY_W,KEY_H-if down {2.}else{0.})];
        let _: () = msg_send![button,setImage:symbol(symbol_name,KEY_LABELS[i].1)];
    }
    let _: () = msg_send![face,setNeedsDisplay:YES];
}

fn seek_target(base: f64, pixels: f64, duration: f64) -> f64 {
    (base + pixels / (SHELL_W * SCALE) * duration / 2.).clamp(0., duration)
}
unsafe fn local_point(this: &Object, event: id) -> NSPoint {
    let p: NSPoint = msg_send![event, locationInWindow];
    msg_send![this,convertPoint:p fromView:nil]
}
extern "C" fn down(this: &Object, _: Sel, event: id) {
    unsafe {
        let p = local_point(this, event);
        let s = state(this as *const _ as id);
        if p.x >= LEFT && p.x <= LEFT + SHELL_W * SCALE && p.y >= BOTTOM && p.y <= TOP {
            s.drag = Some((p.x, s.position()));
        }
    }
}
extern "C" fn dragged(this: &Object, _: Sel, event: id) {
    unsafe {
        let face = this as *const _ as id;
        let s = state(face);
        let p = local_point(this, event);
        if let Some((start, base)) = s.drag {
            let dx = p.x - start;
            if s.duration > 0. && (s.target.is_some() || dx.abs() >= DRAG) {
                s.target = Some(seek_target(base, dx, s.duration));
                update(face);
            }
        }
    }
}
extern "C" fn up(this: &Object, _: Sel, _: id) {
    unsafe {
        let face = this as *const _ as id;
        let s = state(face);
        if s.drag.take().is_none() {
            return;
        }
        let parent = s.parent;
        let target = s.target.take();
        update(face);
        if let Some(seconds) = target {
            seek_to(parent, seconds)
        } else {
            open_player(parent)
        }
    }
}
extern "C" fn key_action(this: &Object, _: Sel, sender: id) {
    unsafe {
        let face = this as *const _ as id;
        let raw: isize = msg_send![sender, tag];
        let tag = raw - BUTTON_TAG_OFFSET;
        let parent = state(face).parent;
        if tag == EJECT {
            open_player(parent);
            return;
        }
        if tag == NEXT {
            state(face).burst = Some(Instant::now());
            update(face);
            let _: () =
                msg_send![face,performSelector:sel!(endBurst:) withObject:nil afterDelay:BURST];
        }
        transport(parent, tag);
    }
}
extern "C" fn tick(this: &Object, _: Sel, _: id) {
    unsafe { update(this as *const _ as id) }
}
extern "C" fn dealloc(this: &mut Object, _: Sel) {
    unsafe {
        let p = *this.get_ivar::<usize>(STATE) as *mut State;
        if !p.is_null() {
            let s = Box::from_raw(p);
            if s.icon != nil {
                let _: () = msg_send![s.icon, release];
            }
        }
        let _: () = msg_send![super(this, class!(NSView)), dealloc];
    }
}
extern "C" fn hit(this: &Object, _: Sel, p: NSPoint) -> id {
    unsafe {
        let view: id = msg_send![super(this,class!(NSView)),hitTest:p];
        if view == nil {
            return nil;
        }
        let face = this as *const _ as id;
        if state(face).modes.contains(&view) {
            return view;
        }
        if p.x >= 315. {
            return nil;
        }
        if state(face).buttons.contains(&view) {
            view
        } else {
            face
        }
    }
}

pub(super) unsafe fn make(view: id) -> id {
    let cls = Class::get(FACE).unwrap_or_else(|| {
        let mut d = ClassDecl::new(FACE, class!(NSView)).unwrap();
        d.add_ivar::<usize>(STATE);
        d.add_method(sel!(drawRect:), draw as extern "C" fn(&Object, Sel, NSRect));
        d.add_method(
            sel!(hitTest:),
            hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        for (sel, f) in [
            (sel!(mouseDown:), down as extern "C" fn(&Object, Sel, id)),
            (sel!(mouseDragged:), dragged),
            (sel!(mouseUp:), up),
            (sel!(keyAction:), key_action),
            (sel!(tick:), tick),
            (sel!(endBurst:), tick),
        ] {
            d.add_method(sel, f);
        }
        d.add_method(sel!(dealloc), dealloc as extern "C" fn(&mut Object, Sel));
        d.register()
    });
    let face: id = msg_send![cls, alloc];
    let face: id = msg_send![face,initWithFrame:frame(0.,0.,WIDTH,HEIGHT)];
    let mut s = Box::new(State {
        parent: view,
        title: String::new(),
        artist: String::new(),
        source: String::new(),
        icon: nil,
        playing: false,
        duration: 0.,
        position: 0.,
        refreshed: Instant::now(),
        drag: None,
        target: None,
        burst: None,
        hubs: [nil; 2],
        buttons: [nil; 4],
        modes: [nil; 2],
        speed: 0.,
        timer: nil,
    });
    let image = hub_image();
    for (i, x) in REELS.into_iter().enumerate() {
        let v: id = msg_send![class!(NSView), new];
        let _: () = msg_send![v,setFrame:box_at(x-HUB/2.,81.-HUB/2.,HUB,HUB)];
        let _: () = msg_send![v,setWantsLayer:YES];
        let _: () = msg_send![face,addSubview:v];
        let host: id = msg_send![v, layer];
        let spinner: id = msg_send![class!(CALayer), layer];
        let _: () = msg_send![spinner,setFrame:frame(0.,0.,HUB*SCALE,HUB*SCALE)];
        let _: () = msg_send![spinner,setContents:image];
        let _: () = msg_send![host,addSublayer:spinner];
        let _: () = msg_send![v, release];
        s.hubs[i] = spinner;
    }
    for (i, tag) in ACTIONS.into_iter().enumerate() {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:face action:sel!(keyAction:)];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setImagePosition:1usize];
        let _: () = msg_send![b,setTag:(tag+BUTTON_TAG_OFFSET)];
        let _: () = msg_send![b,setContentTintColor:color(INK)];
        let _: () = msg_send![b,setWantsLayer:YES];
        let layer: id = msg_send![b, layer];
        let _: () = msg_send![layer,setCornerRadius:4f64];
        let _: () = msg_send![b,setAccessibilityLabel:localized(KEY_LABELS[i].0,KEY_LABELS[i].1)];
        let _: () = msg_send![face,addSubview:b];
        s.buttons[i] = b;
    }
    for (i, (tag, vi, en)) in [
        (SHUFFLE, "Trộn bài", "Shuffle"),
        (REPEAT, "Lặp lại", "Repeat"),
    ]
    .into_iter()
    .enumerate()
    {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:face action:sel!(keyAction:)];
        let _: () =
            msg_send![b,setFrame:frame(MODE_X,MODE_TOP-i as f64*MODE_STEP,MODE_WIDTH,KEY_H)];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setImagePosition:1usize];
        let _: () = msg_send![b,setTag:tag+BUTTON_TAG_OFFSET];
        let _: () = msg_send![b,setContentTintColor:color(INK)];
        let _: () = msg_send![b,setWantsLayer:YES];
        let _: () = msg_send![b,setHidden:YES];
        let layer: id = msg_send![b, layer];
        let _: () = msg_send![layer,setCornerRadius:4f64];
        let _: () = msg_send![b,setAccessibilityLabel:localized(vi,en)];
        let _: () = msg_send![face,addSubview:b];
        s.modes[i] = b;
    }
    (*face).set_ivar(STATE, Box::into_raw(s) as usize);
    let _: () = msg_send![face,setToolTip:localized("Bấm để mở app nhạc · kéo ngang để tua","Click to open the player · drag sideways to seek")];
    let _: () = msg_send![view,addSubview:face];
    update(face);
    let _: () = msg_send![face, release];
    face
}

pub(super) unsafe fn render(face: id, snap: &Snapshot) {
    let s = state(face);
    if s.title != snap.title {
        s.drag = None;
        s.target = None;
    }
    s.title.clone_from(&snap.title);
    s.artist.clone_from(&snap.artist);
    s.playing = snap.playing;
    s.duration = snap.duration;
    s.position = snap.position;
    s.refreshed = Instant::now();
    for (i, b) in s.modes.into_iter().enumerate() {
        let (mode, name) = if i == 0 {
            (snap.shuffle, "shuffle")
        } else {
            (
                snap.repeat_mode,
                if snap.repeat_mode == MODE_ONE {
                    "repeat.1"
                } else {
                    "repeat"
                },
            )
        };
        let _: () = msg_send![b,setHidden:if mode==0 || snap.title.is_empty(){YES}else{NO}];
        let _: () = msg_send![b,setImage:symbol(name,name)];
        let layer: id = msg_send![b, layer];
        let cg: id = msg_send![
            color(if mode > MODE_OFF { PRESSED } else { MECHANICAL }),
            CGColor
        ];
        let _: () = msg_send![layer,setBackgroundColor:cg];
    }
    if s.source != snap.source {
        s.source.clone_from(&snap.source);
        if s.icon != nil {
            let _: () = msg_send![s.icon, release];
            s.icon = nil;
        }
        if !s.source.is_empty() {
            let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let url: id = msg_send![ws,URLForApplicationWithBundleIdentifier:string(&s.source)];
            if url != nil {
                let path: id = msg_send![url, path];
                let icon: id = msg_send![ws,iconForFile:path];
                s.icon = msg_send![icon, retain];
            }
        }
    }
    if s.playing && s.timer == nil {
        s.timer = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:TIMER_TICK target:face selector:sel!(tick:) userInfo:nil repeats:YES];
    } else if !s.playing && s.timer != nil {
        let _: () = msg_send![s.timer, invalidate];
        s.timer = nil;
    }
    update(face);
}
pub(super) unsafe fn hide(face: id) {
    let s = state(face);
    s.playing = false;
    s.target = None;
    s.drag = None;
    s.burst = None;
    if s.timer != nil {
        let _: () = msg_send![s.timer, invalidate];
        s.timer = nil;
    }
    let _: () = msg_send![class!(NSObject),cancelPreviousPerformRequestsWithTarget:face selector:sel!(endBurst:) object:nil];
    update(face);
}

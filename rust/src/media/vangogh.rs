use super::*;
use std::ffi::c_void;
use std::fmt::Write;
use std::sync::OnceLock;
use std::time::Instant;

const FACE_CLASS: &str = "RoostVanGoghPlayerFace";
const SEEK_CLASS: &str = "RoostVanGoghSeek";
const DATA: &str = "vgState";
const ART_BUTTON: isize = 3210;
const SONG_BUTTON: isize = 3211;
const ELAPSED: isize = 3212;
const TOTAL: isize = 3213;
const LIVE: isize = 3214;
const SOURCE: isize = 3216;
const LABEL_X: f64 = 120.;
const RAIL_X: f64 = 155.;
const RAIL_Y: f64 = 55.;
const RAIL_WIDTH: f64 = 152.;
const RAIL_HEIGHT: f64 = 9.;
const ART_SIZE: f64 = 104.;
const RIDER_WIDTH: f64 = 15.;
const RIDER_HEIGHT: f64 = 23.;
const GOLD: [f64; 3] = [0.949, 0.757, 0.306];
const INK: [f64; 3] = [0.043, 0.078, 0.2];
const CREAM: [f64; 3] = [0.97, 0.906, 0.69];
const MUTED: [f64; 3] = [0.663, 0.741, 0.902];
const NAVY: [f64; 3] = [0.055, 0.102, 0.282];
const PROGRESS_RUN: &str = "run";
const POSITION_X: &str = "position.x";
const STEP: &str = "transform.translation.y";
const SWAY: &str = "transform.rotation.z";
const SECONDS_PER_MINUTE: u64 = 60;
const MEASURE_GAIN: f64 = 0.65;
const SECOND: f64 = 1.;
const BAR_COUNT: usize = 4;
const BAR_HEIGHT: f64 = 12.;
const BAR_WIDTH: f64 = 2.5;
const BAR_Y: f64 = 82.;
const PLAY_BACKPLATE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="84" height="84" viewBox="0 0 42 42"><defs><clipPath id="ring"><circle cx="21" cy="21" r="20"/></clipPath></defs><g clip-path="url(#ring)"><circle cx="21" cy="21" r="21" fill="#f2c14e"/><g stroke="#d99a2b" stroke-width="1.7" opacity=".67" fill="none" stroke-linecap="round"><path d="M4 9q2 2 7 0m12-7q5 1 8 0M3 25q5-2 10 0m12-14q4-2 10 0M18 35q5 2 12 0M30 23q3 2 8 0M6 32q4 2 8 1M16 14q4 1 7-1M12 5q5 1 8 0"/></g></g></svg>"##;
const COVER_TAG: isize = 3217;

struct Face {
    owner: id,
    cover: id,
    seek: id,
    revision: u64,
    rail: id,
    clip: id,
    rider: id,
    body: id,
    bars: [id; BAR_COUNT],
    timer: id,
    title: String,
    artist: String,
    source: String,
    art: id,
    position: f64,
    duration: f64,
    playing: bool,
    started: Instant,
    drag: Option<f64>,
}
unsafe fn data<'a>(view: id) -> &'a mut Face {
    let pointer = *(*view).get_ivar::<*mut c_void>(DATA);
    &mut *pointer.cast::<Face>()
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn rgba(v: [f64; 3], alpha: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:v[0] green:v[1] blue:v[2] alpha:alpha]
}
unsafe fn cg(rgb: [f64; 3], alpha: f64) -> id {
    msg_send![rgba(rgb, alpha), CGColor]
}
unsafe fn cg_image(image: id) -> id {
    if image == nil {
        return nil;
    }
    msg_send![image,CGImageForProposedRect:std::ptr::null_mut::<NSRect>() context:nil hints:nil]
}
unsafe fn layer(parent: id, frame: NSRect) -> id {
    let l: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![l,setFrame:frame];
    let _: () = msg_send![l,setContentsScale:2.0f64];
    let _: () = msg_send![parent,addSublayer:l];
    l
}
unsafe fn image_svg(s: &str) -> id {
    let bytes: id = msg_send![class!(NSData),dataWithBytes:s.as_ptr() length:s.len()];
    let i: id = msg_send![class!(NSImage), alloc];
    let i: id = msg_send![i,initWithData:bytes];
    msg_send![i, autorelease]
}
struct Pigment(u64);
impl Pigment {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    fn between(&mut self, min: f64, max: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        min + (max - min) * (self.0 % 1_000_000) as f64 / 1_000_000.
    }
}
unsafe fn brush(dark: bool) -> id {
    const PAINT: &[&str] = &["#f2c14e", "#f7d96b", "#d9992b", "#fff0b3"];
    const SHADE: &[&str] = &["#0f1a45", "#1a2961", "#0a1233"];
    const STROKES: usize = 520;
    let palette = if dark { SHADE } else { PAINT };
    let mut rng = Pigment::new(if dark { 7 } else { 11 });
    let mut s = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="720" height="30"><g fill="none" opacity=".92" stroke-linecap="round">"#,
    );
    for _ in 0..STROKES {
        let x = rng.between(4., 716.);
        let half = 15. * (0.45 + 0.55 * x.min(720. - x) / 40.).min(1.);
        let y = 15. + rng.between(4. - half, half - 4.);
        let len = rng.between(14., 34.);
        let col = palette[rng.between(0., palette.len() as f64) as usize];
        let width = rng.between(5., 9.);
        let end = rng.between(-2., 2.);
        let control = rng.between(-3., 3.);
        let _ = write!(
            s,
            r#"<path stroke="{col}" stroke-width="{width:.1}" d="M{x:.1} {y:.1}q{:.1} {control:.1} {len:.1} {end:.1}"/>"#,
            len / 2.
        );
    }
    s.push_str("</g></svg>");
    cg_image(image_svg(&s))
}
fn clock(t: f64) -> String {
    let s = t.max(0.) as u64;
    format!("{}:{:02}", s / SECONDS_PER_MINUTE, s % SECONDS_PER_MINUTE)
}
fn where_now(s: &Face) -> f64 {
    (s.position
        + if s.playing {
            s.started.elapsed().as_secs_f64()
        } else {
            0.
        })
    .clamp(0., s.duration)
}
unsafe fn number_obj(v: f64) -> id {
    msg_send![class!(NSNumber),numberWithDouble:v]
}
unsafe fn animate(l: id, key: &str, path: &str, from: f64, to: f64, time: f64, loops: bool) {
    let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:string(path)];
    let _: () = msg_send![a,setFromValue:number_obj(from)];
    let _: () = msg_send![a,setToValue:number_obj(to)];
    let _: () = msg_send![a,setDuration:time];
    let fn_: id = msg_send![class!(CAMediaTimingFunction),functionWithName:string("linear")];
    let _: () = msg_send![a,setTimingFunction:fn_];
    if loops {
        let _: () = msg_send![a,setRepeatCount:f32::MAX];
        let _: () = msg_send![a,setAutoreverses:YES];
    }
    let _: () = msg_send![l,addAnimation:a forKey:string(key)];
}
unsafe fn run_timeline(face: id) {
    let s = data(face);
    let live = s.duration <= 0.;
    let t = s.drag.unwrap_or_else(|| where_now(s));
    let ratio = if live { 0. } else { t / s.duration };
    let running = !live && s.playing && s.drag.is_none() && s.duration - t > 0.05;
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    for l in [s.rail, s.clip, s.rider] {
        let _: () = msg_send![l,setHidden:if live{YES}else{NO}];
        let _: () = msg_send![l, removeAllAnimations];
    }
    let _: () = msg_send![s.seek,setHidden:if live{YES}else{NO}];
    for tag in [ELAPSED, TOTAL] {
        let _: () = msg_send![part(face,tag),setHidden:if live{YES}else{NO}];
    }
    let _: () = msg_send![part(face,LIVE),setHidden:if live{NO}else{YES}];
    let _: () = msg_send![part(face,ELAPSED),setStringValue:string(&clock(t))];
    let _: () = msg_send![part(face,TOTAL),setStringValue:string(&clock(s.duration))];
    let at = |p: f64| {
        RAIL_X + (RAIL_WIDTH * p).clamp(RIDER_WIDTH / 2. - 4., RAIL_WIDTH - RIDER_WIDTH / 2. + 4.)
    };
    let width = RAIL_WIDTH * ratio;
    let _: () =
        msg_send![s.clip,setBounds:rect(0.,0.,if running{RAIL_WIDTH}else{width},RAIL_HEIGHT)];
    let _: () = msg_send![s.rider,setPosition:NSPoint::new(if running{at(1.)}else{at(ratio)},RAIL_Y+RAIL_HEIGHT*MEASURE_GAIN)];
    if running {
        animate(
            s.clip,
            PROGRESS_RUN,
            "bounds.size.width",
            width,
            RAIL_WIDTH,
            s.duration - t,
            false,
        );
        animate(
            s.rider,
            PROGRESS_RUN,
            POSITION_X,
            at(ratio),
            at(1.),
            s.duration - t,
            false,
        );
        animate(s.body, STEP, STEP, 0., 1.2, 0.35, true);
        animate(s.body, SWAY, SWAY, 0.06, -0.06, 0.7, true);
    } else {
        let _: () = msg_send![s.body, removeAllAnimations];
    }
    let _: () = msg_send![class!(CATransaction), commit];
}
unsafe fn stop_clock(s: &mut Face) {
    if s.timer != nil {
        let _: () = msg_send![s.timer, invalidate];
        let _: () = msg_send![s.timer, release];
        s.timer = nil;
    }
}
extern "C" fn tick(obj: &Object, _: Sel, _: id) {
    unsafe {
        let face = obj as *const _ as id;
        let s = data(face);
        if s.drag.is_some() {
            return;
        }
        let t = where_now(s);
        let _: () = msg_send![part(face,ELAPSED),setStringValue:string(&clock(t))];
        if t >= s.duration {
            stop_clock(s);
            let _: () = msg_send![s.body, removeAllAnimations];
        }
    }
}
extern "C" fn act(obj: &Object, _: Sel, b: id) {
    unsafe {
        let tag: isize = msg_send![b, tag];
        let owner = data(obj as *const _ as id).owner;
        if tag == ART_BUTTON || tag == SONG_BUTTON {
            open_player(owner);
        } else {
            transport(owner, tag);
        }
    }
}
unsafe fn seek_event(obj: &Object, e: id, release: bool) {
    let face: id = msg_send![obj, superview];
    let s = data(face);
    if s.duration <= 0. {
        return;
    }
    let win: NSPoint = msg_send![e, locationInWindow];
    let p: NSPoint = msg_send![obj,convertPoint:win fromView:nil];
    let time = (p.x / RAIL_WIDTH).clamp(0., 1.) * s.duration;
    s.drag = Some(time);
    if release {
        s.position = time;
        s.started = Instant::now();
        s.drag = None;
        seek_to(s.owner, time);
    }
    run_timeline(face);
}
extern "C" fn drag(obj: &Object, _: Sel, e: id) {
    unsafe { seek_event(obj, e, false) }
}
extern "C" fn release(obj: &Object, _: Sel, e: id) {
    unsafe { seek_event(obj, e, true) }
}
extern "C" fn dealloc(obj: &mut Object, _: Sel) {
    unsafe {
        let p = (*obj.get_ivar::<*mut c_void>(DATA)).cast::<Face>();
        if !p.is_null() {
            let mut s = Box::from_raw(p);
            stop_clock(&mut s);
            if s.art != nil {
                let _: () = msg_send![s.art, release];
            }
        }
        let _: () = msg_send![super(obj, class!(NSView)), dealloc];
    }
}
unsafe fn register() {
    static REG: OnceLock<()> = OnceLock::new();
    REG.get_or_init(|| {
        let mut c = ClassDecl::new(FACE_CLASS, class!(NSView)).unwrap();
        c.add_ivar::<*mut c_void>(DATA);
        c.add_method(sel!(vgAction:), act as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(vgPainted:), painted as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(vgTick:), tick as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(dealloc), dealloc as extern "C" fn(&mut Object, Sel));
        c.register();
        let mut c = ClassDecl::new(SEEK_CLASS, class!(NSView)).unwrap();
        for (name, func) in [
            (sel!(mouseDown:), drag as extern "C" fn(&Object, Sel, id)),
            (sel!(mouseDragged:), drag),
            (sel!(mouseUp:), release),
        ] {
            c.add_method(name, func);
        }
        c.register();
    });
}
pub(super) unsafe fn hint(face: id, tag: isize, label: id) {
    if tag == OPEN {
        for button in [ART_BUTTON, SONG_BUTTON] {
            control_hint(part(face, button), label);
        }
    } else {
        control_hint(part(face, tag), label);
    }
}
pub(super) unsafe fn refresh_language(face: id) {
    let _: () = msg_send![part(face,LIVE),setStringValue:localized("━  Trực tiếp","━  Live")];
}

unsafe fn button(
    face: id,
    tag: isize,
    frame: NSRect,
    name: Option<(&str, &str)>,
    main: bool,
) -> id {
    let b: id =
        msg_send![class!(NSButton),buttonWithTitle:string("") target:face action:sel!(vgAction:)];
    let _: () = msg_send![b,setBordered:NO];
    if let Some((sym, title)) = name {
        let _: () = msg_send![b,setImage:symbol(sym,title)];
        let _: () = msg_send![b,setWantsLayer:YES];
        let l: id = msg_send![b, layer];
        let _: () = msg_send![l,setCornerRadius:frame.size.height/2.];
        let _: () = msg_send![l,setBorderWidth:if main{2.4f64}else{1.8f64}];
        let _: () =
            msg_send![l,setBackgroundColor:cg(if main{GOLD}else{NAVY},if main{0.}else{0.94})];
        let _: () = msg_send![l,setBorderColor:cg(if main{INK}else{CREAM},0.8)];
        let _: () = msg_send![b,setContentTintColor:rgba(if main{INK}else{CREAM},1.)];
    } else {
        let _: () = msg_send![b,setTransparent:YES];
    }
    add(
        face,
        b,
        tag,
        frame.origin.x,
        frame.origin.y,
        frame.size.width,
        frame.size.height,
    );
    b
}
unsafe fn label(face: id, tag: isize, frame: NSRect, font: &str, size: f64, color: [f64; 3]) -> id {
    let l: id = msg_send![class!(NSTextField),labelWithString:string("")];
    let style: id = msg_send![class!(NSFont),fontWithName:string(font) size:size];
    let _: () = msg_send![l,setFont:style];
    let _: () = msg_send![l,setTextColor:rgba(color,1.)];
    let cell: id = msg_send![l, cell];
    let _: () = msg_send![cell,setLineBreakMode:4isize];
    let _: () = msg_send![cell,setWraps:NO];
    add(
        face,
        l,
        tag,
        frame.origin.x,
        frame.origin.y,
        frame.size.width,
        frame.size.height,
    );
    l
}
pub(super) unsafe fn make(owner: id) -> id {
    register();
    let face: id = msg_send![Class::get(FACE_CLASS).unwrap(), alloc];
    let face: id = msg_send![face,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let _: () = msg_send![face,setWantsLayer:YES];
    let root: id = msg_send![face, layer];
    let art = layer(root, rect(1., 13., ART_SIZE, ART_SIZE));
    let _: () = msg_send![art,setName:string("vg.cover")];
    let _: () = msg_send![art,setCornerRadius:10f64];
    let _: () = msg_send![art,setBorderWidth:3f64];
    let _: () = msg_send![art,setBorderColor:cg(INK,1.)];
    let _: () = msg_send![art,setBackgroundColor:cg(NAVY,1.)];
    let _: () = msg_send![art,setMasksToBounds:YES];
    let _: () = msg_send![art,setContentsGravity:string("resizeAspectFill")];
    let cover: id = msg_send![class!(NSImageView),imageViewWithImage:symbol("music.note","")];
    let _: () = msg_send![cover,setContentTintColor:rgba(MUTED,1.)];
    add(face, cover, COVER_TAG, 37., 48., 32., 32.);
    button(
        face,
        ART_BUTTON,
        rect(1., 13., ART_SIZE, ART_SIZE),
        None,
        false,
    );
    let badge: id = msg_send![class!(NSImageView), new];
    add(face, badge, SOURCE, 83., 7., 28., 28.);
    let _: () = msg_send![badge, release];
    label(
        face,
        TITLE,
        rect(LABEL_X, 97., WIDTH - LABEL_X - 33., 25.),
        "Georgia-Bold",
        17.,
        CREAM,
    );
    label(
        face,
        ARTIST,
        rect(LABEL_X, 77., WIDTH - LABEL_X - 34., 19.),
        "Georgia-Italic",
        13.,
        MUTED,
    );
    button(
        face,
        SONG_BUTTON,
        rect(LABEL_X, 77., WIDTH - LABEL_X - 34., 48.),
        None,
        false,
    );
    label(
        face,
        ELAPSED,
        rect(LABEL_X, 52., 35., 15.),
        "Georgia",
        10.,
        MUTED,
    );
    label(
        face,
        TOTAL,
        rect(311., 52., 39., 15.),
        "Georgia",
        10.,
        MUTED,
    );
    label(
        face,
        LIVE,
        rect(LABEL_X, 52., 150., 16.),
        "Georgia-Italic",
        12.,
        MUTED,
    );
    let rail = layer(root, rect(RAIL_X, RAIL_Y, RAIL_WIDTH, RAIL_HEIGHT));
    let _: () = msg_send![rail,setContents:brush(true)];
    let clip = layer(root, rect(RAIL_X, RAIL_Y, 0., RAIL_HEIGHT));
    let _: () = msg_send![clip,setAnchorPoint:NSPoint::new(0.,0.)];
    let _: () = msg_send![clip,setPosition:NSPoint::new(RAIL_X,RAIL_Y)];
    let _: () = msg_send![clip,setMasksToBounds:YES];
    let paint = layer(clip, rect(0., 0., RAIL_WIDTH, RAIL_HEIGHT));
    let _: () = msg_send![paint,setContents:brush(false)];
    let rider = layer(root, rect(0., 0., RIDER_WIDTH, RIDER_HEIGHT));
    let _: () = msg_send![rider,setAnchorPoint:NSPoint::new(0.5,0.)];
    let body = layer(rider, rect(0., 0., RIDER_WIDTH, RIDER_HEIGHT));
    let bundle: id = msg_send![class!(NSBundle), mainBundle];
    let path: id = msg_send![bundle,pathForResource:string("vangogh-painter") ofType:string("png")];
    let painter = if path != nil {
        let i: id = msg_send![class!(NSImage), alloc];
        let i: id = msg_send![i,initWithContentsOfFile:path];
        msg_send![i, autorelease]
    } else {
        nil
    };
    let _: () = msg_send![body,setContents:cg_image(painter)];
    let mut bars = [nil; BAR_COUNT];
    for (i, b) in bars.iter_mut().enumerate() {
        *b = layer(root, rect(0., BAR_Y, BAR_WIDTH, BAR_HEIGHT));
        let _: () = msg_send![*b,setBackgroundColor:cg(GOLD,1.)];
        let _: () = msg_send![*b,setCornerRadius:1f64];
        let _: () = msg_send![*b,setAnchorPoint:NSPoint::new(0.,0.)];
        let _: () = msg_send![*b,setName:string(&format!("vg.eq.{i}"))];
    }
    let seek: id = msg_send![Class::get(SEEK_CLASS).unwrap(), new];
    let _: () = msg_send![seek,setFrame:rect(RAIL_X,RAIL_Y-3.,RAIL_WIDTH,RAIL_HEIGHT+10.)];
    let _: () = msg_send![face,addSubview:seek];
    let _: () = msg_send![seek, release];
    let backplate = layer(root, rect(212., 4., 42., 42.));
    let _: () = msg_send![backplate,setContents:cg_image(image_svg(PLAY_BACKPLATE))];
    for (tag, sym, title, x, d) in [
        (SHUFFLE, "shuffle", "Shuffle", 124., 25.),
        (PREVIOUS, "backward.fill", "Previous", 164., 34.),
        (PLAY, "play.fill", "Play / Pause", 212., 42.),
        (NEXT, "forward.fill", "Next", 268., 34.),
        (REPEAT, "repeat", "Repeat", 314., 25.),
    ] {
        button(
            face,
            tag,
            rect(x, 4. + (42. - d) / 2., d, d),
            Some((sym, title)),
            tag == PLAY,
        );
    }
    let state = Face {
        owner,
        cover: art,
        seek,
        revision: 0,
        rail,
        clip,
        rider,
        body,
        bars,
        timer: nil,
        title: String::new(),
        artist: String::new(),
        source: String::new(),
        art: nil,
        position: 0.,
        duration: 0.,
        playing: false,
        started: Instant::now(),
        drag: None,
    };
    (*face).set_ivar(DATA, Box::into_raw(Box::new(state)).cast::<c_void>());
    face
}

const OIL_KERNEL: &str = r#"kernel vec4 roostKuwahara(sampler s) {
            vec2 d = destCoord();
            vec3 m0 = vec3(0.0); vec3 m1 = vec3(0.0); vec3 m2 = vec3(0.0); vec3 m3 = vec3(0.0);
            vec3 q0 = vec3(0.0); vec3 q1 = vec3(0.0); vec3 q2 = vec3(0.0); vec3 q3 = vec3(0.0);
            for (int j = -4; j <= 0; j++) {
                for (int i = -4; i <= 0; i++) {
                    vec3 c = sample(s, samplerTransform(s, d + vec2(float(i), float(j)))).rgb; m0 += c; q0 += c * c;
                    c = sample(s, samplerTransform(s, d + vec2(float(i + 4), float(j)))).rgb; m1 += c; q1 += c * c;
                    c = sample(s, samplerTransform(s, d + vec2(float(i), float(j + 4)))).rgb; m2 += c; q2 += c * c;
                    c = sample(s, samplerTransform(s, d + vec2(float(i + 4), float(j + 4)))).rgb; m3 += c; q3 += c * c;
                }
            }
            m0 /= 25.0; m1 /= 25.0; m2 /= 25.0; m3 /= 25.0;
            vec3 v0 = abs(q0 / 25.0 - m0 * m0); vec3 v1 = abs(q1 / 25.0 - m1 * m1);
            vec3 v2 = abs(q2 / 25.0 - m2 * m2); vec3 v3 = abs(q3 / 25.0 - m3 * m3);
            float s0 = v0.r + v0.g + v0.b; float s1 = v1.r + v1.g + v1.b;
            float s2 = v2.r + v2.g + v2.b; float s3 = v3.r + v3.g + v3.b;
            vec3 r = m0; float best = s0;
            if (s1 < best) { best = s1; r = m1; }
            if (s2 < best) { best = s2; r = m2; }
            if (s3 < best) { best = s3; r = m3; }
            return vec4(r, 1.0);
        }"#;
#[link(name = "CoreImage", kind = "framework")]
extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageRetain(img: id) -> id;
    fn CGImageRelease(img: id);
}
unsafe fn filter_args(key: &str, n: f64) -> id {
    msg_send![class!(NSDictionary),dictionaryWithObject:number_obj(n) forKey:string(key)]
}
unsafe fn oil(cg: id) -> id {
    const ART_RENDER_PIXELS: f64 = 208.;
    const KERNEL_RADIUS: f64 = 4.;
    let ci: id = msg_send![class!(CIImage),imageWithCGImage:cg];
    let extent: NSRect = msg_send![ci, extent];
    let short = extent.size.width.min(extent.size.height);
    if short <= 0. {
        return nil;
    }
    let scale = ART_RENDER_PIXELS / short;
    let src: id = msg_send![ci,imageByApplyingFilter:string("CILanczosScaleTransform") withInputParameters:filter_args("inputScale",scale)];
    if src == nil {
        return nil;
    }
    let extent: NSRect = msg_send![src, extent];
    let region = rect(
        extent.origin.x + (extent.size.width - ART_RENDER_PIXELS) / 2.,
        extent.origin.y + (extent.size.height - ART_RENDER_PIXELS) / 2.,
        ART_RENDER_PIXELS,
        ART_RENDER_PIXELS,
    );
    static KERNEL: OnceLock<usize> = OnceLock::new();
    let kernel = *KERNEL.get_or_init(|| {
        let k: id = msg_send![class!(CIKernel),kernelWithString:string(OIL_KERNEL)];
        if k == nil {
            return 0;
        }
        let k: id = msg_send![k, retain];
        k as usize
    }) as id;
    if kernel == nil {
        return nil;
    }
    let clamped: id = msg_send![src, imageByClampingToExtent];
    let args: id = msg_send![class!(NSArray),arrayWithObject:clamped];
    let roi = block::ConcreteBlock::new(|_: i32, r: NSRect| {
        rect(
            r.origin.x - KERNEL_RADIUS,
            r.origin.y - KERNEL_RADIUS,
            r.size.width + 2. * KERNEL_RADIUS,
            r.size.height + 2. * KERNEL_RADIUS,
        )
    })
    .copy();
    let painted: id = msg_send![kernel,applyWithExtent:region roiCallback:&*roi arguments:args];
    if painted == nil {
        return nil;
    }
    let mix: id = msg_send![class!(NSMutableDictionary), dictionary];
    let _: () = msg_send![mix,setObject:src forKey:string("inputTargetImage")];
    let _: () = msg_send![mix,setObject:number_obj(0.3) forKey:string("inputTime")];
    let final_img: id = msg_send![painted,imageByApplyingFilter:string("CIDissolveTransition") withInputParameters:mix];
    static CTX: OnceLock<usize> = OnceLock::new();
    let ctx = *CTX.get_or_init(|| {
        let ctx: id = msg_send![class!(CIContext),contextWithOptions:nil];
        if ctx == nil {
            return 0;
        }
        let ctx: id = msg_send![ctx, retain];
        ctx as usize
    }) as id;
    if ctx == nil || final_img == nil {
        return nil;
    }
    msg_send![ctx,createCGImage:final_img fromRect:region]
}
unsafe fn start_oil(face: id, art: id, rev: u64) {
    let cg = cg_image(art);
    if cg == nil {
        return;
    }
    let cg = CGImageRetain(cg) as usize;
    let target: id = msg_send![face, retain];
    let target = target as usize;
    std::thread::spawn(move || {
        let pool = NSAutoreleasePool::new(nil);
        let result = oil(cg as id);
        CGImageRelease(cg as id);
        let target = target as id;
        if result != nil {
            let img: id = msg_send![class!(NSImage), alloc];
            let img: id = msg_send![img,initWithCGImage:result size:NSSize::new(ART_SIZE,ART_SIZE)];
            CGImageRelease(result);
            let pair: id = msg_send![class!(NSMutableArray), array];
            let n: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:rev];
            let _: () = msg_send![pair,addObject:n];
            let _: () = msg_send![pair,addObject:img];
            let _: () = msg_send![img, release];
            let _: () = msg_send![target,performSelectorOnMainThread:sel!(vgPainted:) withObject:pair waitUntilDone:NO];
        }
        let _: () = msg_send![target, release];
        let _: () = msg_send![pool, drain];
    });
}
extern "C" fn painted(obj: &Object, _: Sel, pair: id) {
    unsafe {
        let n: id = msg_send![pair, firstObject];
        let rev: u64 = msg_send![n, unsignedLongLongValue];
        let s = data(obj as *const _ as id);
        if rev == s.revision {
            let img: id = msg_send![pair, lastObject];
            let _: () = msg_send![s.cover,setContents:cg_image(img)];
        }
    }
}
pub(super) unsafe fn render(face: id, snap: &Snapshot) {
    let s = data(face);
    let changed = s.title != snap.title || s.artist != snap.artist || s.source != snap.source;
    let has_art = snap.art != nil;
    if changed || (s.art != nil) != has_art {
        s.revision = s.revision.wrapping_add(1);
        if s.art != nil {
            let _: () = msg_send![s.art, release];
        }
        s.art = if has_art {
            msg_send![snap.art, retain]
        } else {
            nil
        };
        let _: () = msg_send![s.cover,setContents:cg_image(snap.art)];
        let _: () = msg_send![part(face,COVER_TAG),setHidden:if has_art{YES}else{NO}];
        if has_art {
            start_oil(face, snap.art, s.revision);
        }
        s.title.clone_from(&snap.title);
        s.artist.clone_from(&snap.artist);
        s.source.clone_from(&snap.source);
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let url: id = msg_send![ws,URLForApplicationWithBundleIdentifier:string(&snap.source)];
        let badge = part(face, SOURCE);
        let icon: id = if url != nil {
            let path: id = msg_send![url, path];
            msg_send![ws,iconForFile:path]
        } else {
            nil
        };
        let _: () = msg_send![badge,setImage:icon];
        let _: () = msg_send![badge,setHidden:if icon==nil{YES}else{NO}];
    }
    let _: () = msg_send![part(face,TITLE),setStringValue:string(&snap.title)];
    let artist = part(face, ARTIST);
    let _: () = msg_send![artist,setStringValue:string(&snap.artist)];
    let fitting: NSSize = msg_send![artist, fittingSize];
    let bar_x = LABEL_X + fitting.width.min(166.) + 6.;
    let _: () =
        msg_send![artist,setFrameSize:NSSize::new(if snap.playing{bar_x-LABEL_X-6.}else{200.},19.)];
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    for (i, &b) in s.bars.iter().enumerate() {
        let _: () = msg_send![b,setPosition:NSPoint::new(bar_x+i as f64*4.,BAR_Y)];
        let _: () = msg_send![b,setHidden:if snap.playing{NO}else{YES}];
        let existing: id = msg_send![b,animationForKey:string("beat")];
        if snap.playing && existing == nil {
            animate(
                b,
                "beat",
                "transform.scale.y",
                0.3 + i as f64 * 0.12,
                1.,
                0.31 + i as f64 * 0.09,
                true,
            );
        } else if !snap.playing {
            let _: () = msg_send![b, removeAllAnimations];
        }
    }
    let _: () = msg_send![class!(CATransaction), commit];
    let play = part(face, PLAY);
    let _: () = msg_send![play,setImage:symbol(if snap.playing{"pause.fill"}else{"play.fill"},"Play / Pause")];
    let modes = snap.shuffle > 0 && snap.repeat_mode > 0;
    for (tag, on, sym) in [
        (SHUFFLE, snap.shuffle > 1, "shuffle"),
        (
            REPEAT,
            snap.repeat_mode > 1,
            if snap.repeat_mode == 2 {
                "repeat.1"
            } else {
                "repeat"
            },
        ),
    ] {
        let b = part(face, tag);
        let _: () = msg_send![b,setHidden:if modes{NO}else{YES}];
        let _: () = msg_send![b,setImage:symbol(sym,sym)];
        let _: () = msg_send![b,setContentTintColor:rgba(if on{GOLD}else{MUTED},1.)];
    }
    s.duration = if snap.duration.is_finite() {
        snap.duration.max(0.)
    } else {
        0.
    };
    s.position = if snap.position.is_finite() {
        snap.position.clamp(0., s.duration)
    } else {
        0.
    };
    s.started = Instant::now();
    s.playing = snap.playing;
    if s.playing && s.duration > s.position && s.timer == nil {
        let t: id = msg_send![class!(NSTimer),timerWithTimeInterval:SECOND target:face selector:sel!(vgTick:) userInfo:nil repeats:YES];
        s.timer = msg_send![t, retain];
        let run: id = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () = msg_send![run,addTimer:t forMode:string("kCFRunLoopCommonModes")];
    } else if !s.playing || s.position >= s.duration {
        stop_clock(s);
    }
    run_timeline(face);
}
pub(super) unsafe fn hide(face: id) {
    let s = data(face);
    stop_clock(s);
    s.drag = None;
    for l in [s.clip, s.body, s.rider].into_iter().chain(s.bars) {
        let _: () = msg_send![l, removeAllAnimations];
    }
}

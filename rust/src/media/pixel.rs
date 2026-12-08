use super::*;
use std::cell::Cell;
use std::time::{Duration, Instant};

const STATE: &str = "pixelPlayerState";
const OPEN: isize = 100;
const SEGMENTS: usize = 20;
const COMPLETION: f64 = 0.9;
const BANNER_SECONDS: f64 = 1.2;
const FRAME_TIME: f64 = 1. / 30.;
const TICK: f64 = 1.;
const GAP: f64 = 2.;
const PROGRESS_X: f64 = 177.;
const PROGRESS_END: f64 = 269.;
const PROGRESS_Y: f64 = 66.;
const PROGRESS_HEIGHT: f64 = 6.;
const FONT_NAME: &str = "VT323-Regular";
const YELLOW: [f64; 3] = [1., 0.9, 0.43];
const GREEN: [f64; 3] = [0.45, 0.93, 0.45];
const LAVENDER: [f64; 3] = [0.91, 0.88, 1.];
const SHADOW: [f64; 3] = [0.23, 0.18, 0.4];
const PINK: [f64; 3] = [1., 0.43, 0.66];
const RED: [f64; 3] = [1., 0.27, 0.3];
const WHITE: [f64; 3] = [1.; 3];
const BLACK: [f64; 3] = [0.; 3];
const SOURCE_OVER: usize = 2;
const TRUNCATE_TAIL: isize = 4;
const BOX_SIZE: f64 = 104.;
const BOX_X: f64 = 8.;
const BOX_Y: f64 = 14.;
const COPY_X: f64 = 126.;
const KEY_Y: f64 = 12.;
const KEY_HEIGHT: f64 = 36.;
const INK: [f64; 3] = [0.05, 0.04, 0.12];
const FADE_OUT: f64 = 0.15;
const SCALE_IN: f64 = 0.25;
const LABEL_HEIGHT: f64 = 20.;
const MAIN_FONT: f64 = 24.;
const DETAIL_FONT: f64 = 19.;
const SMALL_FONT: f64 = 15.;
const BORDER: f64 = 4.;
const KEY_BORDER: f64 = 2.;
const KEY_SHADOW: f64 = 3.;
const ART_SHADOW: f64 = 4.;
const SOURCE_ICON: f64 = 19.;
const LEVEL_UP: &str = "LEVEL UP!";
const EXP: &str = "EXP";
const LIVE: &str = "LIVE";
const MINUTE: u64 = 60;
const EQUALIZER_BEAT: f64 = 0.23;
thread_local! {static LEVEL:Cell<u64>=const{Cell::new(0)};}

struct Face {
    owner: id,
    title: String,
    artist: String,
    art: id,
    source_icon: id,
    source: String,
    playing: bool,
    duration: f64,
    position: f64,
    anchor: Instant,
    shuffle: usize,
    repeat_mode: usize,
    banner: Option<Instant>,
    timer: id,
    drag: Option<f64>,
    visible: bool,
}

impl Face {
    fn elapsed(&self) -> f64 {
        self.drag.unwrap_or_else(|| {
            (self.position
                + if self.playing {
                    self.anchor.elapsed().as_secs_f64()
                } else {
                    0.
                })
            .clamp(0., self.duration)
        })
    }
    fn modes(&self) -> bool {
        self.shuffle > 0 && self.repeat_mode > 0
    }
}
unsafe fn state<'a>(view: &Object) -> &'a mut Face {
    &mut *(*view.get_ivar::<usize>(STATE) as *mut Face)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn color(rgb: [f64; 3], a: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:a]
}
unsafe fn fill(r: NSRect, rgb: [f64; 3], opacity: f64) {
    let _: () = msg_send![color(rgb, opacity), setFill];
    let _: () = msg_send![class!(NSBezierPath),fillRect:r];
}
unsafe fn label(value: id, r: NSRect, size: f64, rgb: [f64; 3], alpha: f64) {
    let font: id = msg_send![class!(NSFont),fontWithName:string(FONT_NAME) size:size];
    let font = if font == nil {
        msg_send![class!(NSFont),monospacedSystemFontOfSize:size weight:0.0f64]
    } else {
        font
    };
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
    let _: () = msg_send![attrs,setObject:color(rgb,alpha) forKey:string("NSColor")];
    let style: id = msg_send![class!(NSMutableParagraphStyle), new];
    let _: () = msg_send![style,setLineBreakMode:TRUNCATE_TAIL];
    let _: () = msg_send![attrs,setObject:style forKey:string("NSParagraphStyle")];
    let _: () = msg_send![style, release];
    let _: () = msg_send![value,drawInRect:r withAttributes:attrs];
}
fn clock(seconds: f64) -> String {
    let s = seconds as u64;
    format!("{}:{:02}", s / MINUTE, s % MINUTE)
}
fn keys(modes: bool) -> Vec<(isize, f64, f64)> {
    const NORMAL: [(isize, f64, f64); 3] =
        [(PREVIOUS, 137., 52.), (PLAY, 203., 52.), (NEXT, 269., 52.)];
    const COMPACT: [(isize, f64, f64); 5] = [
        (SHUFFLE, 125., 26.),
        (PREVIOUS, 155., 40.),
        (PLAY, 199., 40.),
        (NEXT, 243., 40.),
        (REPEAT, 287., 26.),
    ];
    if modes {
        COMPACT.to_vec()
    } else {
        NORMAL.to_vec()
    }
}
unsafe fn release_image(image: id) {
    if image != nil {
        let _: () = msg_send![image, release];
    }
}
unsafe fn retain_image(image: id) -> id {
    if image == nil {
        return nil;
    }
    msg_send![image, retain]
}
unsafe fn source_icon(source: &str) -> id {
    if source.is_empty() {
        return nil;
    }
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    if workspace == nil {
        return nil;
    }
    let url: id = msg_send![workspace,URLForApplicationWithBundleIdentifier:string(source)];
    if url == nil {
        return nil;
    }
    let file: id = msg_send![url, path];
    if file == nil {
        return nil;
    }
    let icon: id = msg_send![workspace,iconForFile:file];
    retain_image(icon)
}
unsafe fn draw_image(img: id, r: NSRect, src: NSRect) {
    if img != nil {
        let _: () = msg_send![img,drawInRect:r fromRect:src operation:SOURCE_OVER fraction:1.0f64 respectFlipped:NO hints:nil];
    }
}
unsafe fn draw(view: &Object) {
    let s = state(view);
    if s.title.is_empty() {
        let empty = localized("Không có nhạc đang phát", "Nothing playing");
        let style: id = msg_send![class!(NSMutableParagraphStyle), new];
        let _: () = msg_send![style,setAlignment:1isize];
        let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
        let _: () = msg_send![attrs,setObject:style forKey:string("NSParagraphStyle")];
        let font: id = msg_send![class!(NSFont),fontWithName:string(FONT_NAME) size:DETAIL_FONT];
        if font != nil {
            let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
        }
        let _: () = msg_send![attrs,setObject:color(WHITE,0.5) forKey:string("NSColor")];
        let _: () = msg_send![empty,drawInRect:rect(0.,(HEIGHT-LABEL_HEIGHT)*0.5,WIDTH,LABEL_HEIGHT) withAttributes:attrs];
        let _: () = msg_send![style, release];
        return;
    }
    fill(
        rect(BOX_X + ART_SHADOW, BOX_Y - ART_SHADOW, BOX_SIZE, BOX_SIZE),
        SHADOW,
        1.,
    );
    fill(rect(BOX_X, BOX_Y, BOX_SIZE, BOX_SIZE), LAVENDER, 1.);
    let inside = BOX_SIZE - BORDER * 2.;
    let cover = rect(BOX_X + BORDER, BOX_Y + BORDER, inside, inside);
    fill(cover, INK, 1.);
    if s.art != nil {
        let sz: NSSize = msg_send![s.art, size];
        let edge = sz.width.min(sz.height);
        draw_image(
            s.art,
            cover,
            rect(
                (sz.width - edge) * 0.5,
                (sz.height - edge) * 0.5,
                edge,
                edge,
            ),
        );
    } else {
        label(string("♫"), rect(38., 40., 55., 55.), 48., LAVENDER, 0.8);
    }
    draw_image(
        s.source_icon,
        rect(
            BOX_X + BOX_SIZE - SOURCE_ICON * 0.65,
            BOX_Y - SOURCE_ICON * 0.35,
            SOURCE_ICON,
            SOURCE_ICON,
        ),
        rect(0., 0., 0., 0.),
    );
    label(
        string(&s.title),
        rect(COPY_X, 98., 195., 29.),
        MAIN_FONT,
        WHITE,
        1.,
    );
    label(
        string(&s.artist),
        rect(COPY_X, 80., 167., LABEL_HEIGHT),
        DETAIL_FONT,
        WHITE,
        0.65,
    );
    if s.playing {
        let beat = (s.anchor.elapsed().as_secs_f64() / EQUALIZER_BEAT) as usize;
        let heights = [4., 10., 7., 14.];
        for index in 0..heights.len() {
            fill(
                rect(
                    296. + index as f64 * 4.,
                    84.,
                    3.,
                    heights[(index + beat) % heights.len()],
                ),
                GREEN,
                0.9,
            );
        }
    }
    if s.duration > 0. {
        let position = s.elapsed();
        label(
            string(&format!("LV{}", LEVEL.get())),
            rect(COPY_X, 55., 29., LABEL_HEIGHT),
            SMALL_FONT,
            YELLOW,
            1.,
        );
        label(
            string(EXP),
            rect(154., 55., 25., LABEL_HEIGHT),
            SMALL_FONT,
            GREEN,
            0.85,
        );
        let width = (PROGRESS_END - PROGRESS_X + GAP) / SEGMENTS as f64;
        for i in 0..SEGMENTS {
            let lit = (i as f64) / (SEGMENTS as f64) < position / s.duration;
            fill(
                rect(
                    PROGRESS_X + i as f64 * width,
                    PROGRESS_Y,
                    width - GAP,
                    PROGRESS_HEIGHT,
                ),
                if lit { GREEN } else { WHITE },
                if lit { 1. } else { 0.18 },
            );
        }
        label(
            string(&format!("{}/{}", clock(position), clock(s.duration))),
            rect(PROGRESS_END + 4., 55., 77., LABEL_HEIGHT),
            SMALL_FONT,
            WHITE,
            0.65,
        );
    } else {
        fill(rect(COPY_X, PROGRESS_Y, 8., 8.), RED, 1.);
        label(
            string(LIVE),
            rect(COPY_X + 14., 56., 38., LABEL_HEIGHT),
            DETAIL_FONT,
            RED,
            1.,
        );
        label(
            localized("TRỰC TIẾP", "ON AIR"),
            rect(COPY_X + 60., 56., 132., LABEL_HEIGHT),
            SMALL_FONT,
            LAVENDER,
            0.7,
        );
    }
    for (tag, x, w) in keys(s.modes()) {
        let active = (tag == SHUFFLE && s.shuffle > 1) || (tag == REPEAT && s.repeat_mode > 1);
        let bg = if tag == PLAY {
            YELLOW
        } else if active {
            PINK
        } else {
            LAVENDER
        };
        fill(
            rect(x + KEY_SHADOW, KEY_Y - KEY_SHADOW, w, KEY_HEIGHT),
            SHADOW,
            1.,
        );
        fill(rect(x, KEY_Y, w, KEY_HEIGHT), bg, 1.);
        fill(rect(x, KEY_Y, w, KEY_HEIGHT), BLACK, 0.25);
        fill(
            rect(
                x + KEY_BORDER,
                KEY_Y + KEY_BORDER,
                w - KEY_BORDER * 2.,
                KEY_HEIGHT - KEY_BORDER * 2.,
            ),
            bg,
            1.,
        );
    }
}
extern "C" fn draw_face(view: &Object, _: Sel, _: NSRect) {
    unsafe { draw(view) }
}
unsafe fn invalidate_timer(s: &mut Face) {
    if s.timer != nil {
        let _: () = msg_send![s.timer, invalidate];
        let _: () = msg_send![s.timer, release];
        s.timer = nil;
    }
}
unsafe fn schedule(face: id) {
    let s = state(&*face);
    invalidate_timer(s);
    if !s.visible || (!s.playing && s.banner.is_none()) {
        return;
    }
    let interval = if s.banner.is_some() { FRAME_TIME } else { TICK };
    let t: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:interval target:face selector:sel!(pixelTick:) userInfo:nil repeats:YES];
    s.timer = msg_send![t, retain];
}
extern "C" fn tick(view: &Object, _: Sel, _: id) {
    unsafe {
        let face = view as *const _ as id;
        if state(view)
            .banner
            .is_some_and(|b| b.elapsed() >= Duration::from_secs_f64(BANNER_SECONDS))
        {
            state(view).banner = None;
            schedule(face);
        }
        let banner = part(face, BANNER_TAG);
        let _: () = msg_send![banner,setHidden:if state(view).banner.is_some(){NO}else{YES}];
        let _: () = msg_send![banner,setNeedsDisplay:YES];
        let _: () = msg_send![face,setNeedsDisplay:YES];
    }
}
const BANNER_TAG: isize = 108;
const BUTTON_OFFSET: isize = 200;
extern "C" fn banner_draw(view: &Object, _: Sel, _: NSRect) {
    unsafe {
        let face: id = msg_send![view, superview];
        if face == nil {
            return;
        }
        let Some(start) = state(&*face).banner else {
            return;
        };
        let t = start.elapsed().as_secs_f64();
        let alpha = ((BANNER_SECONDS - t) / FADE_OUT).clamp(0., 1.);
        let ratio = (t / SCALE_IN).clamp(0., 1.);
        let scale = 0.4 + 0.6 * ratio + 0.15 * (ratio * std::f64::consts::PI).sin();
        let (w, h) = (150. * scale, 62. * scale);
        let (x, y) = ((350. - w) * 0.5, (130. - h) * 0.5);
        fill(rect(x, y, w, h), YELLOW, alpha);
        fill(rect(x + 3., y + 3., w - 6., h - 6.), INK, alpha);
        label(
            string(LEVEL_UP),
            rect(
                x + 14. * scale,
                y + 20. * scale,
                w - 16. * scale,
                38. * scale,
            ),
            34. * scale,
            YELLOW,
            alpha,
        );
        label(
            string(&format!("LV {}", LEVEL.get())),
            rect(x + w * 0.38, y + 2. * scale, w * 0.62, 24. * scale),
            18. * scale,
            WHITE,
            alpha,
        );
    }
}
extern "C" fn banner_tag(_: &Object, _: Sel) -> isize {
    BANNER_TAG
}
extern "C" fn ignore_hit(_: &Object, _: Sel, _: NSPoint) -> id {
    nil
}
extern "C" fn click(view: &Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        let owner = state(view).owner;
        if tag - BUTTON_OFFSET == OPEN {
            open_player(owner)
        } else {
            transport(owner, tag - BUTTON_OFFSET)
        }
    }
}
unsafe fn pos(view: &Object, event: id) -> (f64, f64) {
    let p: NSPoint = msg_send![event, locationInWindow];
    let p: NSPoint = msg_send![view,convertPoint:p fromView:nil];
    (p.x, p.y)
}
unsafe fn drag(view: &Object, x: f64) {
    let s = state(view);
    s.drag = Some(((x - PROGRESS_X) / (PROGRESS_END - PROGRESS_X)).clamp(0., 1.) * s.duration);
    let _: () = msg_send![view,setNeedsDisplay:YES];
}
extern "C" fn down(view: &Object, _: Sel, event: id) {
    unsafe {
        let (x, y) = pos(view, event);
        if (PROGRESS_X - GAP..=PROGRESS_END + GAP).contains(&x)
            && (PROGRESS_Y - 6. ..=PROGRESS_Y + 10.).contains(&y)
            && state(view).duration > 0.
        {
            drag(view, x)
        } else if x >= COPY_X && y >= 80. {
            open_player(state(view).owner)
        }
    }
}
extern "C" fn dragged(view: &Object, _: Sel, event: id) {
    unsafe {
        if state(view).drag.is_some() {
            drag(view, pos(view, event).0);
        }
    }
}
extern "C" fn up(view: &Object, _: Sel, event: id) {
    unsafe {
        if state(view).drag.is_none() {
            return;
        }
        drag(view, pos(view, event).0);
        let s = state(view);
        let position = s.drag.take().unwrap();
        s.position = position;
        s.anchor = Instant::now();
        seek_to(s.owner, position);
    }
}
extern "C" fn dispose(view: &mut Object, _: Sel) {
    unsafe {
        let raw = *view.get_ivar::<usize>(STATE) as *mut Face;
        if !raw.is_null() {
            let mut s = Box::from_raw(raw);
            invalidate_timer(&mut s);
            release_image(s.art);
            release_image(s.source_icon);
        }
        let _: () = msg_send![super(view, class!(NSView)), dealloc];
    }
}
unsafe fn classes() -> (&'static Class, &'static Class) {
    const FACE: &str = "RoostPixelPlayer";
    const BANNER: &str = "RoostPixelLevelBanner";
    let banner = Class::get(BANNER).unwrap_or_else(|| {
        let mut c = ClassDecl::new(BANNER, class!(NSView)).unwrap();
        c.add_method(
            sel!(tag),
            banner_tag as extern "C" fn(&Object, Sel) -> isize,
        );
        c.add_method(
            sel!(drawRect:),
            banner_draw as extern "C" fn(&Object, Sel, NSRect),
        );
        c.add_method(
            sel!(hitTest:),
            ignore_hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        c.register()
    });
    let face = Class::get(FACE).unwrap_or_else(|| {
        let mut c = ClassDecl::new(FACE, class!(NSView)).unwrap();
        c.add_ivar::<usize>(STATE);
        c.add_method(
            sel!(drawRect:),
            draw_face as extern "C" fn(&Object, Sel, NSRect),
        );
        c.add_method(sel!(pixelAction:), click as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(pixelTick:), tick as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(mouseDown:), down as extern "C" fn(&Object, Sel, id));
        c.add_method(
            sel!(mouseDragged:),
            dragged as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(sel!(mouseUp:), up as extern "C" fn(&Object, Sel, id));
        c.add_method(sel!(dealloc), dispose as extern "C" fn(&mut Object, Sel));
        c.register()
    });
    (face, banner)
}

pub(super) unsafe fn make(view: id) -> id {
    let (ty, banner) = classes();
    let face: id = msg_send![ty, alloc];
    let face: id = msg_send![face,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let model = Box::new(Face {
        owner: view,
        title: String::new(),
        artist: String::new(),
        art: nil,
        source_icon: nil,
        source: String::new(),
        playing: false,
        duration: 0.,
        position: 0.,
        anchor: Instant::now(),
        shuffle: 0,
        repeat_mode: 0,
        banner: None,
        timer: nil,
        drag: None,
        visible: false,
    });
    (*face).set_ivar(STATE, Box::into_raw(model) as usize);
    for (tag, name) in [
        (OPEN, "Open player"),
        (PREVIOUS, "Previous"),
        (PLAY, "Play / Pause"),
        (NEXT, "Next"),
        (SHUFFLE, "Shuffle"),
        (REPEAT, "Repeat"),
    ] {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:face action:sel!(pixelAction:)];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setTag:tag+BUTTON_OFFSET];
        let _: () = msg_send![b,setAccessibilityLabel:string(name)];
        let _: () = msg_send![b,setToolTip:string(name)];
        if tag == OPEN {
            let _: () = msg_send![b,setFrame:rect(BOX_X,BOX_Y,BOX_SIZE,BOX_SIZE)];
        }
        let _: () = msg_send![face,addSubview:b];
    }
    let b: id = msg_send![banner, alloc];
    let b: id = msg_send![b,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let _: () = msg_send![b,setHidden:YES];
    let _: () = msg_send![face,addSubview:b];
    let _: () = msg_send![b, release];
    face
}
pub(super) unsafe fn hide(face: id) {
    let s = state(&*face);
    s.visible = false;
    s.banner = None;
    s.drag = None;
    invalidate_timer(s);
    let _: () = msg_send![part(face,BANNER_TAG),setHidden:YES];
}
pub(super) unsafe fn render(face: id, snap: &Snapshot) {
    let s = state(&*face);
    if (s.title != snap.title || s.artist != snap.artist) && !s.title.is_empty() {
        if s.duration > 0. && s.elapsed() / s.duration >= COMPLETION {
            LEVEL.set(LEVEL.get() + 1);
            if s.visible && !snap.title.is_empty() {
                s.banner = Some(Instant::now());
            }
        }
        s.drag = None;
    }
    s.title.clone_from(&snap.title);
    s.artist.clone_from(&snap.artist);
    if s.source != snap.source {
        s.source.clone_from(&snap.source);
        release_image(s.source_icon);
        s.source_icon = source_icon(&s.source);
    }
    if s.art != snap.art {
        release_image(s.art);
        s.art = retain_image(snap.art);
    }
    s.playing = snap.playing;
    s.duration = snap.duration.max(0.);
    s.position = snap.position.max(0.);
    s.anchor = Instant::now();
    s.visible = !s.title.is_empty();
    s.shuffle = snap.shuffle;
    s.repeat_mode = snap.repeat_mode;
    let modes = s.modes();
    for tag in [OPEN, PREVIOUS, PLAY, NEXT] {
        let _: () = msg_send![part(face,tag+BUTTON_OFFSET),setHidden:if s.visible{NO}else{YES}];
    }
    for tag in [SHUFFLE, REPEAT] {
        let _: () =
            msg_send![part(face,tag+BUTTON_OFFSET),setHidden:if modes && s.visible{NO}else{YES}];
    }
    for (tag, x, w) in keys(modes) {
        let btn = part(face, tag + BUTTON_OFFSET);
        let glyph = match tag {
            PREVIOUS => "backward.fill",
            NEXT => "forward.fill",
            PLAY if s.playing => "pause.fill",
            PLAY => "play.fill",
            SHUFFLE => "shuffle",
            REPEAT if s.repeat_mode == 2 => "repeat.1",
            _ => "repeat",
        };
        let img = symbol(glyph, glyph);
        let size = if tag == PLAY {
            23.
        } else if tag == SHUFFLE || tag == REPEAT {
            14.
        } else {
            18.
        };
        let config: id = msg_send![class!(NSImageSymbolConfiguration),configurationWithPointSize:size weight:0.0f64];
        let img: id = if img != nil && config != nil {
            msg_send![img,imageWithSymbolConfiguration:config]
        } else {
            img
        };
        let _: () = msg_send![btn,setImage:img];
        let _: () = msg_send![btn,setContentTintColor:color(BLACK,1.)];
        let _: () = msg_send![btn,setFrame:rect(x,KEY_Y,w,KEY_HEIGHT)];
    }
    let _: () = msg_send![part(face,BANNER_TAG),setHidden:if s.banner.is_some(){NO}else{YES}];
    schedule(face);
    let _: () = msg_send![face,setNeedsDisplay:YES];
}

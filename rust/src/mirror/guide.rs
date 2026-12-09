use super::*;
use crate::theme::{current, Theme};
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::sync::Mutex;
use std::time::Instant;

const DARK_LUMA: f64 = 0.28;
const MIN_FACE: f64 = 0.2;
const MAX_FACE: f64 = 0.62;
const LEFT: f64 = 0.36;
const RIGHT: f64 = 0.64;
const HIGH: f64 = 0.72;
const LOW: f64 = 0.36;
const NO_FACE_SAMPLES: usize = 4;
const SAMPLE_MS: u64 = 500;
const STALE_MS: u64 = 1500;
const STARTING_MS: u64 = 3000;
const INTERVAL: f64 = 0.5;
const TOLERANCE: f64 = 0.2;
const READ_ONLY: u64 = 1;
const CHANNELS: usize = 4;
const STRIDE: usize = 2;
const BLUE_WEIGHT: f64 = 0.0722;
const GREEN_WEIGHT: f64 = 0.7152;
const RED_WEIGHT: f64 = 0.2126;
const TIMER: &str = "mirrorGuideTimer";
const RING: &str = "mirrorGuideRing";
const LAST_UI: &str = "mirrorGuideUiState";
const CHIP: isize = 31;
const BOOST: isize = 32;
const STATUS: isize = 33;
const WHITE: [f64; 3] = [1.; 3];
const GOLD: [f64; 3] = [1., 0.86, 0.55];
const INK: [f64; 3] = [0.12; 3];
const LILAC: [f64; 3] = [0.91, 0.88, 1.];
const STRONG: usize = 3;
const MEDIUM: usize = 2;
const CHIP_HEIGHT: f64 = 22.;
const CHIP_BOTTOM: f64 = 8.;
const SOURCE_SCALE: f64 = 255.;
const CENTER_SAMPLE: NSRect = NSRect {
    origin: NSPoint { x: 0.2, y: 0.2 },
    size: NSSize {
        width: 0.6,
        height: 0.6,
    },
};
const RING_WIDTH: f64 = 0.5;
const RING_HEIGHT: f64 = 0.66;
const RING_CENTER: f64 = 0.55;
const DIAGNOSTICS: [(&str, &str, &str); 9] = [
    ("", "", ""),
    (
        "arrow.left",
        "Dịch sang trái một chút",
        "Move a little to your left",
    ),
    (
        "arrow.right",
        "Dịch sang phải một chút",
        "Move a little to your right",
    ),
    (
        "arrow.down",
        "Mặt hơi cao trong khung",
        "Face sits high in the frame",
    ),
    (
        "arrow.up",
        "Nâng camera ngang tầm mắt",
        "Raise the camera to eye level",
    ),
    (
        "arrow.down.right.and.arrow.up.left",
        "Lùi ra xa một chút",
        "Move back a little",
    ),
    (
        "arrow.up.left.and.arrow.down.right",
        "Ngồi gần lại",
        "Move closer",
    ),
    (
        "person.crop.circle.badge.questionmark",
        "Chưa thấy mặt bạn",
        "Can't see your face",
    ),
    ("sun.min", "Mặt hơi tối", "Your face is dark"),
];
#[repr(usize)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum Hint {
    #[default]
    Clear,
    Left,
    Right,
    High,
    Low,
    Close,
    Far,
    NoFace,
    Dark,
}
const STARTING: usize = 9;
const STALLED: usize = 10;
#[link(name = "Vision", kind = "framework")]
extern "C" {}
#[link(name = "CoreVideo", kind = "framework")]
extern "C" {
    fn CVPixelBufferLockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: *mut c_void, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddress(buffer: *mut c_void) -> *const u8;
    fn CVPixelBufferGetWidth(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetHeight(buffer: *mut c_void) -> usize;
    fn CVPixelBufferGetBytesPerRow(buffer: *mut c_void) -> usize;
}
fn framing(b: NSRect) -> Hint {
    let cx = b.origin.x + b.size.width * 0.5;
    let cy = b.origin.y + b.size.height * 0.5;
    if b.size.height > MAX_FACE {
        Hint::Close
    } else if b.size.height < MIN_FACE {
        Hint::Far
    } else if cx < LEFT {
        Hint::Left
    } else if cx > RIGHT {
        Hint::Right
    } else if cy > HIGH {
        Hint::High
    } else if cy < LOW {
        Hint::Low
    } else {
        Hint::Clear
    }
}
fn mean_luma(data: &[u8], w: usize, h: usize, row: usize, r: NSRect) -> f64 {
    let x0 = (r.origin.x * w as f64).max(0.) as usize;
    let x1 = (((r.origin.x + r.size.width) * w as f64) as usize).min(w);
    let y0 = ((1. - r.origin.y - r.size.height) * h as f64).max(0.) as usize;
    let y1 = (((1. - r.origin.y) * h as f64) as usize).min(h);
    let mut sum = 0.;
    let mut n = 0;
    for y in (y0..y1).step_by(STRIDE) {
        for x in (x0..x1).step_by(STRIDE) {
            let i = y * row + x * CHANNELS;
            sum += BLUE_WEIGHT * data[i] as f64
                + GREEN_WEIGHT * data[i + 1] as f64
                + RED_WEIGHT * data[i + 2] as f64;
            n += 1;
        }
    }
    if n == 0 {
        1.
    } else {
        sum / n as f64 / SOURCE_SCALE
    }
}
unsafe fn luma(buf: *mut c_void, r: NSRect) -> f64 {
    if CVPixelBufferLockBaseAddress(buf, READ_ONLY) != 0 {
        return 1.;
    }
    let p = CVPixelBufferGetBaseAddress(buf);
    let h = CVPixelBufferGetHeight(buf);
    let w = CVPixelBufferGetWidth(buf);
    let row = CVPixelBufferGetBytesPerRow(buf);
    let value = if !p.is_null() && row >= w.saturating_mul(CHANNELS) {
        mean_luma(std::slice::from_raw_parts(p, row * h), w, h, row, r)
    } else {
        1.
    };
    CVPixelBufferUnlockBaseAddress(buf, READ_ONLY);
    value
}
unsafe fn largest_face(buf: *mut c_void) -> Option<NSRect> {
    let request: id = msg_send![class!(VNDetectFaceRectanglesRequest), new];
    let reqs: id = msg_send![class!(NSArray),arrayWithObject:request];
    let opts: id = msg_send![class!(NSDictionary), dictionary];
    let h: id = msg_send![class!(VNImageRequestHandler), alloc];
    let h: id = msg_send![h,initWithCVPixelBuffer:buf options:opts];
    let mut found = None;
    let mut area = 0.;
    if h != nil {
        let ok: BOOL = msg_send![h,performRequests:reqs error:nil];
        if ok == YES {
            let results: id = msg_send![request, results];
            if results != nil {
                let count: usize = msg_send![results, count];
                for i in 0..count {
                    let obs: id = msg_send![results,objectAtIndex:i];
                    let b: NSRect = msg_send![obs, boundingBox];
                    let size = b.size.width * b.size.height;
                    if size > area {
                        found = Some(b);
                        area = size;
                    }
                }
            }
        }
        let _: () = msg_send![h, release];
    }
    let _: () = msg_send![request, release];
    found
}
#[derive(Default)]
struct Samples {
    missing: usize,
    candidate: Option<Hint>,
    published: Hint,
    next: u64,
}
impl Samples {
    fn observe(&mut self, face: Option<NSRect>, luma: f64) -> Hint {
        let hint = if luma < DARK_LUMA {
            Hint::Dark
        } else if let Some(b) = face {
            self.missing = 0;
            framing(b)
        } else {
            self.missing = self.missing.saturating_add(1);
            if self.missing >= NO_FACE_SAMPLES {
                Hint::NoFace
            } else {
                self.published
            }
        };
        if self.candidate == Some(hint) {
            self.published = hint;
        } else {
            self.candidate = Some(hint);
        }
        self.published
    }
}
pub(super) struct Monitor {
    origin: Instant,
    frame: AtomicU64,
    hint: AtomicUsize,
    samples: Mutex<Samples>,
}
impl Monitor {
    pub(super) fn new() -> Self {
        Self {
            origin: Instant::now(),
            frame: AtomicU64::new(0),
            hint: AtomicUsize::new(0),
            samples: Mutex::new(Samples::default()),
        }
    }
    fn now(&self) -> u64 {
        1 + self.origin.elapsed().as_millis() as u64
    }
    pub(super) unsafe fn sample(&self, buf: *mut c_void) {
        if buf.is_null() {
            return;
        }
        let now = self.now();
        self.frame.store(now, Ordering::Release);
        let mut s = self.samples.lock().unwrap_or_else(|p| p.into_inner());
        if now < s.next {
            return;
        }
        s.next = now + SAMPLE_MS;
        let pool = NSAutoreleasePool::new(nil);
        let face = largest_face(buf);
        let light = luma(buf, face.unwrap_or(CENTER_SAMPLE));
        let value = s.observe(face, light);
        self.hint.store(value as usize, Ordering::Release);
        let _: () = msg_send![pool, drain];
    }
    fn ui(&self, themed: bool) -> usize {
        let now = self.now();
        let last = self.frame.load(Ordering::Acquire);
        if themed && (last == 0 || now.saturating_sub(last) >= STALE_MS) {
            if now < STARTING_MS {
                STARTING
            } else {
                STALLED
            }
        } else {
            self.hint.load(Ordering::Acquire)
        }
    }
}
fn themed() -> bool {
    matches!(current(), Theme::Cassette | Theme::VanGogh | Theme::Pixel)
}
unsafe fn tint(c: [f64; 3], a: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:c[0] green:c[1] blue:c[2] alpha:a]
}
unsafe fn overlay(control: id) {
    let _: () = msg_send![control,setWantsLayer:YES];
    let l: id = msg_send![control, layer];
    let _: () = msg_send![l,setZPosition:4.0f64];
    let _: () = msg_send![control,setHidden:YES];
}
unsafe fn paint(view: id, hint: usize) {
    let level = edge_light::level();
    let key = hint
        + level * 16
        + match current() {
            Theme::Pixel => 64,
            Theme::Cassette => 128,
            _ => 0,
        };
    if *(*view).get_ivar::<usize>(LAST_UI) == key {
        return;
    }
    (*view).set_ivar(LAST_UI, key);
    let chip = child(view, CHIP);
    let boost = child(view, BOOST);
    let status = child(view, STATUS);
    let ring: id = *(*view).get_ivar(RING);
    let shape = hint > 0 && hint < Hint::NoFace as usize;
    let _: () = msg_send![ring,setHidden:if shape{NO}else{YES}];
    let _: () = msg_send![ring,setLineWidth:if current()==Theme::Pixel{2.0f64}else{1.4f64}];
    let stalled = hint == STALLED;
    let waiting = hint >= STARTING;
    let dark = hint == Hint::Dark as usize;
    let more = dark && level < STRONG;
    let _: () = msg_send![chip,setHidden:if hint>0&&!waiting{NO}else{YES}];
    let _: () = msg_send![boost,setHidden:if more{NO}else{YES}];
    let _: () = msg_send![status,setHidden:if waiting{NO}else{YES}];
    if waiting {
        let msg = if stalled {
            title(
                "Camera chưa có hình\nMở nắp máy, hoặc tắt app khác đang dùng camera",
                "No picture from the camera\nOpen the lid, or quit other apps using the camera",
            )
        } else {
            title("Đang bật camera…", "Starting the camera…")
        };
        let _: () = msg_send![status,setStringValue:msg];
        return;
    }
    if hint == 0 {
        return;
    }
    let (glyph, vi, en) = DIAGNOSTICS[hint];
    let _: () = msg_send![chip,setTitle:title(vi,en)];
    let _: () = msg_send![chip,setImage:symbol(glyph)];
    let chip_text: NSSize = msg_send![chip, intrinsicContentSize];
    let width = (chip_text.width + 12.).min(PREVIEW_WIDTH - 12.);
    let boost_width = if more {
        let text = if level == 0 {
            title("Bật đèn viền", "Edge light")
        } else {
            title("Đèn mạnh hơn", "Brighter")
        };
        let _: () = msg_send![boost,setTitle:text];
        let fit: NSSize = msg_send![boost, intrinsicContentSize];
        fit.width + 10.
    } else {
        0.
    };
    let start = (PREVIEW_WIDTH - width - boost_width) * 0.5;
    let bottom = if current() == Theme::Cassette {
        CHIP_BOTTOM + cassette::finder().origin.y
    } else {
        CHIP_BOTTOM
    };
    let _: () = msg_send![chip,setFrame:rect(start,bottom,width,CHIP_HEIGHT)];
    let _: () = msg_send![boost,setFrame:rect(start+width,bottom,boost_width,CHIP_HEIGHT)];
    let l: id = msg_send![chip, layer];
    let pixel = current() == Theme::Pixel;
    let _: () = msg_send![l,setCornerRadius:if pixel{0.}else if current()==Theme::Cassette{3.0f64}else{CHIP_HEIGHT*0.5}];
    let _: () = msg_send![l,setBorderWidth:if pixel{2.0f64}else{0.0f64}];
}
extern "C" fn tick(v: &Object, _: Sel, _: id) {
    unsafe {
        let view = v as *const _ as id;
        if let Some(guide) = effects::monitor(view) {
            paint(view, guide.ui(themed()));
        }
    }
}
extern "C" fn brighten(v: &Object, _: Sel, _: id) {
    unsafe {
        let view = v as *const _ as id;
        let old = edge_light::level();
        set_light(view, if old == 0 { MEDIUM } else { STRONG });
        (*view).set_ivar(LAST_UI, usize::MAX);
        tick(v, sel!(guideTick:), nil);
    }
}
pub(super) unsafe fn refresh_language(view: id) {
    (*view).set_ivar(LAST_UI, usize::MAX);
    tick(&*view, sel!(guideTick:), nil);
}
pub(super) unsafe fn run(view: id) {
    if *(*view).get_ivar::<id>(TIMER) != nil {
        return;
    }
    let t: id = msg_send![class!(NSTimer),timerWithTimeInterval:INTERVAL target:view selector:sel!(guideTick:) userInfo:nil repeats:YES];
    let _: () = msg_send![t,setTolerance:TOLERANCE];
    let loop_: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![loop_,addTimer:t forMode:string("kCFRunLoopCommonModes")];
    let owned: id = msg_send![t, retain];
    (*view).set_ivar(TIMER, owned);
    tick(&*view, sel!(guideTick:), nil);
}
pub(super) unsafe fn stop(view: id) {
    let t: id = *(*view).get_ivar(TIMER);
    if t != nil {
        let _: () = msg_send![t, invalidate];
        let _: () = msg_send![t, release];
        (*view).set_ivar(TIMER, nil);
    }
    paint(view, 0);
}
pub(super) unsafe fn register(ty: &mut ClassDecl) {
    ty.add_ivar::<id>(TIMER);
    ty.add_ivar::<id>(RING);
    ty.add_ivar::<usize>(LAST_UI);
    ty.add_method(sel!(guideTick:), tick as extern "C" fn(&Object, Sel, id));
    ty.add_method(
        sel!(brightenMirror:),
        brighten as extern "C" fn(&Object, Sel, id),
    );
}
pub(super) unsafe fn setup(view: id) {
    let host = child(view, HOST);
    let host_layer: id = msg_send![host, layer];
    let ring: id = msg_send![class!(CAShapeLayer), layer];
    let w = PREVIEW_HEIGHT * RING_WIDTH;
    let h = PREVIEW_HEIGHT * RING_HEIGHT;
    let oval: id = msg_send![class!(NSBezierPath),bezierPathWithOvalInRect:rect((PREVIEW_WIDTH-w)*0.5,PREVIEW_HEIGHT*RING_CENTER-h*0.5,w,h)];
    let path: *const c_void = msg_send![oval, CGPath];
    let _: () = msg_send![ring,setPath:path];
    let _: () = msg_send![ring,setFillColor:std::ptr::null::<c_void>()];
    let c: id = msg_send![tint(WHITE, 0.55), CGColor];
    let _: () = msg_send![ring,setStrokeColor:c];
    let dash: id = msg_send![class!(NSMutableArray), array];
    for n in [5., 4.] {
        let v: id = msg_send![class!(NSNumber),numberWithDouble:n];
        let _: () = msg_send![dash,addObject:v];
    }
    let _: () = msg_send![ring,setLineDashPattern:dash];
    let _: () = msg_send![ring,setZPosition:3.0f64];
    let _: () = msg_send![ring,setHidden:YES];
    let _: () = msg_send![host_layer,addSublayer:ring];
    (*view).set_ivar(RING, ring);
    let chip = button(
        host,
        view,
        CHIP,
        string(""),
        "sun.min",
        sel!(noopMirror:),
        rect(0., 0., 1., 1.),
    );
    let _: () = msg_send![chip,setAction:std::ptr::null::<c_void>()];
    let _: () = msg_send![chip,setTarget:nil];
    overlay(chip);
    let l: id = msg_send![chip, layer];
    let bg: id = msg_send![tint([0.; 3], 0.7), CGColor];
    let border: id = msg_send![tint(LILAC, 1.), CGColor];
    let _: () = msg_send![l,setBackgroundColor:bg];
    let _: () = msg_send![l,setBorderColor:border];
    let boost = button(
        host,
        view,
        BOOST,
        string(""),
        "lightbulb.fill",
        sel!(brightenMirror:),
        rect(0., 0., 1., 1.),
    );
    let _: () = msg_send![boost,setImage:nil];
    overlay(boost);
    let l: id = msg_send![boost, layer];
    let bg: id = msg_send![tint(GOLD, 1.), CGColor];
    let _: () = msg_send![l,setBackgroundColor:bg];
    let _: () = msg_send![l,setCornerRadius:7.0f64];
    let _: () = msg_send![boost,setContentTintColor:tint(INK,1.)];
    let msg = label(
        host,
        string(""),
        rect(8., PREVIEW_HEIGHT * 0.5 - 25., PREVIEW_WIDTH - 16., 50.),
        13.,
        true,
        0.95,
    );
    let _: () = msg_send![msg,setTag:STATUS];
    let _: () = msg_send![msg,setAlignment:1isize];
    let _: () = msg_send![msg,setLineBreakMode:0isize];
    let _: () = msg_send![msg,setMaximumNumberOfLines:3isize];
    overlay(msg);
    (*view).set_ivar(LAST_UI, usize::MAX);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guides_follow_swift_thresholds_and_precedence() {
        let mut s = Samples::default();
        for (x, y, w, h, want) in [
            (0., 0., 0.4, 0.7, Hint::Close),
            (0., 0., 0.1, 0.15, Hint::Far),
            (0., 0.3, 0.2, 0.3, Hint::Left),
            (0.75, 0.3, 0.2, 0.3, Hint::Right),
            (0.4, 0.65, 0.2, 0.25, Hint::High),
            (0.4, 0.05, 0.2, 0.3, Hint::Low),
            (0.4, 0.4, 0.2, 0.3, Hint::Clear),
        ] {
            let b = Some(rect(x, y, w, h));
            s.observe(b, 1.);
            assert_eq!(s.observe(b, 1.), want);
        }
        for _ in 0..4 {
            assert_eq!(s.observe(None, 1.), Hint::Clear);
        }
        assert_eq!(s.observe(None, 1.), Hint::NoFace);
        assert_eq!(s.observe(None, 0.1), Hint::NoFace);
        assert_eq!(s.observe(None, 0.1), Hint::Dark);
    }
    #[test]
    fn vision_accepts_a_synthetic_black_frame() {
        extern "C" {
            fn CVPixelBufferCreate(
                allocator: *const c_void,
                width: usize,
                height: usize,
                format: u32,
                attrs: id,
                out: *mut *mut c_void,
            ) -> i32;
            fn CFRelease(obj: id);
        }
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let mut b = std::ptr::null_mut();
            let code = CVPixelBufferCreate(
                std::ptr::null(),
                320,
                180,
                u32::from_be_bytes(*b"BGRA"),
                nil,
                &mut b,
            );
            assert_eq!(code, 0);
            assert_eq!(CVPixelBufferLockBaseAddress(b, 0), 0);
            let data = CVPixelBufferGetBaseAddress(b) as *mut u8;
            std::ptr::write_bytes(
                data,
                0,
                CVPixelBufferGetBytesPerRow(b) * CVPixelBufferGetHeight(b),
            );
            CVPixelBufferUnlockBaseAddress(b, 0);
            assert!(largest_face(b).is_none());
            assert_eq!(luma(b, CENTER_SAMPLE), 0.);
            CFRelease(b.cast());
            let _: () = msg_send![pool, drain];
        }
    }
    #[test]
    fn luma_maps_vision_y_to_bgra_rows() {
        let w = 12;
        let h = 12;
        let row = w * 4 + 8;
        let mut p = vec![0; row * h];
        for y in 0..h / 2 {
            p[y * row..y * row + w * 4].fill(255);
        }
        assert!((mean_luma(&p, w, h, row, rect(0., 0.5, 1., 0.5)) - 1.).abs() < 0.001);
        assert!(mean_luma(&p, w, h, row, rect(0., 0., 1., 0.5)) < 0.001);
    }
}

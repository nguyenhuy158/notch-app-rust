use super::*;
use std::ffi::c_void;
use std::fmt::Write;

const GOLD: [f64; 3] = [0.949, 0.757, 0.306];
const CREAM: [f64; 3] = [0.97, 0.906, 0.69];
const MUTED: [f64; 3] = [0.663, 0.741, 0.902];
const INK: [f64; 3] = [0.043, 0.078, 0.2];
const NAVY: [f64; 3] = [0.055, 0.102, 0.282];
const WHITE: [f64; 3] = [1., 1., 1.];
const TILE_NAME: &str = "Van Gogh canvas";
const ZONE_NAME: &str = "Van Gogh drop area";
const MOVIE: &str = "public.movie";
const SHEET: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="108" viewBox="0 0 40 54"><defs><clipPath id="paper"><path d="M1 1h27l11 11v41H1z"/></clipPath></defs><path d="M1 1h27l11 11v41H1z" fill="#f5ebcc" stroke="#0b1433" stroke-width="1.6"/><g clip-path="url(#paper)" fill="none" stroke="#c0ae85" stroke-linecap="round" opacity=".38"><path d="M3 5q4-1 8 0m10 4q3 2 6 1M12 23q2 1 7 0m5 9q4-1 8 0M3 41q2 1 5 0m5 6q4 1 7-1M25 44q3-2 8 0M18 16q3 2 9 0M3 28q4-1 8 0"/></g></svg>"##;
const SHEET_WIDTH: f64 = 40.;
const SHEET_HEIGHT: f64 = 54.;
const THUMB_WIDTH: f64 = 70.;
const THUMB_HEIGHT: f64 = 54.;
const ITEM_RADIUS: f64 = 12.;
const ZONE_RADIUS: f64 = 14.;
const BRUSH_BANDS: usize = 4;
const KEYFRAMES: usize = 25;
const INSERT_TIME: f64 = 0.75;
const REMOVE_TIME: f64 = 0.42;
const BRUSH_ANGLE: f64 = 0.42;
const DELAY_BAND: f64 = 0.18;
const BAND_SWEEP: f64 = 0.46;
const ZONE_HOVER_SCALE: f64 = 1.03;
const SCALE: f64 = 2.;
const BASKET_SIZE: (f64, f64) = (104., 82.);
const TITLE_FONT: &str = "Georgia-Bold";
const CAPTION_FONT: &str = "Georgia";
const ITALIC_FONT: &str = "Georgia-Italic";
const MID: &str = "center";
const LEFT: &str = "left";

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPathCreateMutable() -> id;
    fn CGPathMoveToPoint(path: id, t: *const c_void, x: f64, y: f64);
    fn CGPathAddLineToPoint(path: id, t: *const c_void, x: f64, y: f64);
    fn CGPathCloseSubpath(path: id);
    fn CGPathRelease(path: id);
    fn CGPathCreateWithRoundedRect(rect: NSRect, rx: f64, ry: f64, t: *const c_void) -> id;
}
#[link(name = "UniformTypeIdentifiers", kind = "framework")]
extern "C" {}

unsafe fn color([r, g, b]: [f64; 3], a: f64) -> id {
    let c: id = msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:a];
    msg_send![c, CGColor]
}
unsafe fn num(v: f64) -> id {
    msg_send![class!(NSNumber),numberWithDouble:v]
}
unsafe fn attach(parent: id, class: &Class, r: NSRect) -> id {
    let l: id = msg_send![class, layer];
    let _: () = msg_send![l,setFrame:r];
    let _: () = msg_send![l,setContentsScale:SCALE];
    let _: () = msg_send![parent,addSublayer:l];
    l
}
unsafe fn contents(i: id) -> id {
    if i == nil {
        return nil;
    }
    msg_send![i,CGImageForProposedRect:std::ptr::null_mut::<NSRect>() context:nil hints:nil]
}
unsafe fn svg(src: &str) -> id {
    let b: id = msg_send![class!(NSData),dataWithBytes:src.as_ptr() length:src.len()];
    let i: id = msg_send![class!(NSImage), alloc];
    let i: id = msg_send![i,initWithData:b];
    if i == nil {
        return nil;
    }
    let i: id = msg_send![i, autorelease];
    contents(i)
}
unsafe fn artwork(parent: id, r: NSRect, ink: id) -> id {
    let layer = attach(parent, class!(CALayer), r);
    let _: () = msg_send![layer,setContents:ink];
    layer
}
unsafe fn label(
    parent: id,
    value: id,
    r: NSRect,
    font: &str,
    size: f64,
    ink: [f64; 3],
    align: &str,
) -> id {
    let l = attach(parent, class!(CATextLayer), r);
    let _: () = msg_send![l,setFont:string(font)];
    let _: () = msg_send![l,setFontSize:size];
    let _: () = msg_send![l,setAlignmentMode:string(align)];
    let _: () = msg_send![l,setForegroundColor:color(ink,1.)];
    let _: () = msg_send![l,setString:value];
    let _: () = msg_send![l,setTruncationMode:string("middle")];
    l
}
unsafe fn background(
    l: id,
    fill: [f64; 3],
    opacity: f64,
    edge: [f64; 3],
    stroke: f64,
    radius: f64,
) {
    let _: () = msg_send![l,setBackgroundColor:color(fill,opacity)];
    let _: () = msg_send![l,setCornerRadius:radius];
    let _: () = msg_send![l,setBorderColor:color(edge,opacity)];
    let _: () = msg_send![l,setBorderWidth:stroke];
}
unsafe fn decoration(view: id, name: &str) -> (id, NSRect) {
    let _: () = msg_send![view,setWantsLayer:YES];
    let root: id = msg_send![view, layer];
    let bounds: NSRect = msg_send![view, bounds];
    let layers: id = msg_send![root, sublayers];
    if layers != nil {
        let old: id = msg_send![layers, copy];
        let count: usize = msg_send![old, count];
        for i in 0..count {
            let layer: id = msg_send![old,objectAtIndex:i];
            let n: id = msg_send![layer, name];
            if n != nil {
                let same: BOOL = msg_send![n,isEqualToString:string(name)];
                if same == YES {
                    let _: () = msg_send![layer, removeFromSuperlayer];
                }
            }
        }
        let _: () = msg_send![old, release];
    }
    let deco: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![deco,setName:string(name)];
    let _: () = msg_send![deco,setFrame:bounds];
    let _: () = msg_send![root,insertSublayer:deco atIndex:0u32];
    (deco, bounds)
}
unsafe fn choose_type(url: id) -> id {
    let ext: id = msg_send![url, pathExtension];
    msg_send![class!(UTType),typeWithFilenameExtension:ext]
}
unsafe fn conforms(ty: id, uti: &str) -> bool {
    if ty == nil {
        return false;
    }
    let parent: id = msg_send![class!(UTType),typeWithIdentifier:string(uti)];
    if parent == nil {
        return false;
    }
    let b: BOOL = msg_send![ty,conformsToType:parent];
    b == YES
}
unsafe fn file_tint(ty: id, dir: bool) -> [f64; 3] {
    if dir {
        return [0.39, 0.82, 1.];
    }
    if ty == nil {
        return [0.43, 0.48, 0.85];
    }
    for (uti, ink) in [
        ("com.adobe.pdf", [1., 0.35, 0.32]),
        ("public.image", [0.19, 0.69, 0.35]),
        (MOVIE, [0.66, 0.33, 0.97]),
        ("public.audio", [1., 0.31, 0.55]),
        ("public.archive", [0.56, 0.56, 0.58]),
        ("public.text", [0.04, 0.52, 1.]),
        ("public.source-code", [0.04, 0.52, 1.]),
    ] {
        if conforms(ty, uti) {
            return ink;
        }
    }
    [1., 0.62, 0.04]
}

unsafe fn canvas(parent: id, url: id, ty: id, cx: f64, y: f64) {
    let x = cx - SHEET_WIDTH / 2.;
    artwork(parent, rect(x, y, SHEET_WIDTH, SHEET_HEIGHT), svg(SHEET));
    let dir: BOOL = msg_send![url, hasDirectoryPath];
    let ext: id = msg_send![url, pathExtension];
    let ext: id = msg_send![ext, uppercaseString];
    let n: usize = msg_send![ext, length];
    let value = if dir == YES {
        string("DIR")
    } else if n == 0 {
        string("FILE")
    } else {
        let utf: *const std::ffi::c_char = msg_send![ext, UTF8String];
        if utf.is_null() {
            string("FILE")
        } else {
            let short = std::ffi::CStr::from_ptr(utf)
                .to_string_lossy()
                .chars()
                .take(4)
                .collect::<String>();
            string(&short)
        }
    };
    let n: usize = msg_send![value, length];
    let width = 9. + 5.4 * n as f64;
    let chip = attach(parent, class!(CALayer), rect(x - 6., y + 9., width, 14.));
    background(chip, file_tint(ty, dir == YES), 1., INK, 1.2, 3.);
    label(
        chip,
        value,
        rect(0., 0.6, width, 11.),
        TITLE_FONT,
        8.5,
        WHITE,
        MID,
    );
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e3779b97f4a7c15) | 1)
    }
    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (hi - lo) * (self.0 % 1_000_000) as f64 / 1_000_000.
    }
}
unsafe fn edge_mask(bounds: NSRect, progress: f64) -> id {
    let w = bounds.size.width;
    let h = bounds.size.height;
    let span = w.hypot(h) + 24.;
    let band = span / BRUSH_BANDS as f64;
    let (sin, cos) = BRUSH_ANGLE.sin_cos();
    let xy = |x: f64, y: f64| (w / 2. + x * cos - y * sin, h / 2. + x * sin + y * cos);
    let path = CGPathCreateMutable();
    for k in 0..BRUSH_BANDS {
        let p = ((progress - k as f64 * DELAY_BAND) / BAND_SWEEP).clamp(0., 1.);
        if p <= 0. {
            continue;
        }
        let mut rng = Rng::new(17 + k as u64 * 13);
        let y0 = span / 2. - k as f64 * band + band * 0.2;
        let y1 = y0 - band * 1.4;
        let x0 = -span / 2.;
        let x1 = x0 + span * p;
        let (x, y) = xy(x0, y0);
        CGPathMoveToPoint(path, std::ptr::null(), x, y);
        let line = |a, b| {
            let (x, y) = xy(a, b);
            CGPathAddLineToPoint(path, std::ptr::null(), x, y);
        };
        let mut x = x0;
        while x < x1 {
            x = (x + 6.).min(x1);
            line(x, y0 + rng.range(-3., 3.));
        }
        for t in 0..=7 {
            line(
                x1 + if t % 2 == 0 {
                    rng.range(2., 7.)
                } else {
                    -rng.range(1., 5.)
                },
                y0 + (y1 - y0) * t as f64 / 7.,
            );
        }
        while x > x0 {
            x = (x - 6.).max(x0);
            line(x, y1 + rng.range(-3., 3.));
        }
        CGPathCloseSubpath(path);
    }
    path
}
unsafe fn basic(layer: id, path: &str, from: f64, to: f64, time: f64) {
    let a: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:string(path)];
    let _: () = msg_send![a,setFromValue:num(from)];
    let _: () = msg_send![a,setToValue:num(to)];
    let _: () = msg_send![a,setDuration:time];
    let fn_: id = msg_send![class!(CAMediaTimingFunction),functionWithName:string("easeOut")];
    let _: () = msg_send![a,setTimingFunction:fn_];
    let _: () = msg_send![layer,addAnimation:a forKey:string(path)];
}
unsafe fn reveal(layer: id, bounds: NSRect) {
    let mask: id = msg_send![class!(CAShapeLayer), layer];
    let _: () = msg_send![mask,setFrame:bounds];
    let _: () = msg_send![layer,setMask:mask];
    let paths: id = msg_send![class!(NSMutableArray), array];
    for index in 0..KEYFRAMES {
        let path = edge_mask(bounds, index as f64 / (KEYFRAMES - 1) as f64);
        let _: () = msg_send![paths,addObject:path];
        CGPathRelease(path);
    }
    let end = CGPathCreateWithRoundedRect(bounds, 0., 0., std::ptr::null());
    let _: () = msg_send![mask,setPath:end];
    CGPathRelease(end);
    let anim: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:string("path")];
    let _: () = msg_send![anim,setValues:paths];
    let _: () = msg_send![anim,setCalculationMode:string("discrete")];
    let _: () = msg_send![anim,setDuration:INSERT_TIME];
    let timing: id =
        msg_send![class!(CAMediaTimingFunction),functionWithName:string("easeInEaseOut")];
    let _: () = msg_send![anim,setTimingFunction:timing];
    let _: () = msg_send![mask,addAnimation:anim forKey:string("paint")];
    let shine = attach(layer, class!(CAGradientLayer), bounds);
    let colors: id = msg_send![class!(NSMutableArray), array];
    for alpha in [0., 0.55, 0.] {
        let _: () = msg_send![colors,addObject:color(WHITE,alpha)];
    }
    let _: () = msg_send![shine,setStartPoint:NSPoint::new(0.,1.)];
    let _: () = msg_send![shine,setEndPoint:NSPoint::new(1.,0.)];
    let _: () = msg_send![shine,setColors:colors];
    let _: () = msg_send![shine,setOpacity:0f32];
    let op: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:string("opacity")];
    let v: id = msg_send![class!(NSMutableArray), array];
    for a in [0., 0.8, 0.] {
        let _: () = msg_send![v,addObject:num(a)];
    }
    let _: () = msg_send![op,setValues:v];
    let _: () = msg_send![op,setDuration:INSERT_TIME];
    let _: () = msg_send![shine,addAnimation:op forKey:string("wet")];
}

pub(super) unsafe fn tile(view: id, url: id, selected: bool, fresh: bool) {
    let (l, bounds) = decoration(view, TILE_NAME);
    let w = bounds.size.width;
    let h = bounds.size.height;
    let inset = rect(2., 4., w - 4., h - 8.);
    let card = attach(l, class!(CALayer), inset);
    background(card, NAVY, 0.82, CREAM, 1.2, ITEM_RADIUS);
    let _: () = msg_send![card,setBorderColor:color(CREAM,0.3)];
    if selected {
        let _: () = msg_send![card,setBorderColor:color(GOLD,1.)];
        let _: () = msg_send![card,setBorderWidth:2.4f64];
    }
    let cx = inset.size.width / 2.;
    let y = (inset.size.height - SHEET_HEIGHT + 16.) / 2.;
    let ty = choose_type(url);
    let movie = conforms(ty, MOVIE);
    if conforms(ty, "public.image") || movie {
        let frame = attach(
            card,
            class!(CALayer),
            rect(
                cx - THUMB_WIDTH / 2. - 2.,
                y - 2.,
                THUMB_WIDTH + 4.,
                THUMB_HEIGHT + 4.,
            ),
        );
        background(frame, GOLD, 1., INK, 1.6, 6.);
        let inner = attach(
            frame,
            class!(CALayer),
            rect(2., 2., THUMB_WIDTH, THUMB_HEIGHT),
        );
        let _: () = msg_send![inner,setMasksToBounds:YES];
        let _: () = msg_send![inner,setCornerRadius:4f64];
        let _: () = msg_send![inner,setContentsGravity:string("resizeAspectFill")];
        let image = super::thumbnail(url);
        let _: () = msg_send![inner,setContents:contents(image)];
    } else {
        canvas(card, url, ty, cx, y);
    }
    let filename: id = msg_send![url, lastPathComponent];
    let name: id = msg_send![filename, precomposedStringWithCanonicalMapping];
    label(
        card,
        name,
        rect(3., 6., inset.size.width - 6., 15.),
        CAPTION_FONT,
        11.,
        CREAM,
        MID,
    );
    if fresh {
        reveal(l, bounds);
    }
}

fn basket() -> String {
    let mut b = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="208" height="164" viewBox="0 0 104 82"><defs><clipPath id="w"><path d="M8 44h88L84 80H20z"/></clipPath></defs><g fill="none" stroke-linecap="round"><path d="M16 40Q52 -6 88 40" stroke="#6b4521" stroke-width="5"/><path d="M18 38Q52 -4 86 38" stroke="#d9a64a" stroke-width="1.8"/></g>"##,
    );
    for (x, y, r, base, hi) in [
        (32., 36., 12., "#9eb840", "#dbe673"),
        (52., 31., 13., "#d9572b", "#fa9e4d"),
        (72., 36., 12., "#f2c14e", "#ffe68c"),
        (43., 40., 10., "#ed8029", "#f2c14e"),
    ] {
        let _ = write!(
            b,
            r##"<circle cx="{x}" cy="{y}" r="{r}" fill="{base}" stroke="#0b1433" stroke-width="1.1"/>"##
        );
        for k in 0..5 {
            let a = k as f64 * 1.25 + x * 0.1;
            let (dx, dy) = ((a.cos() * r * 0.55), (a.sin() * r * 0.55));
            let start = x + dx;
            let top = y + dy;
            let end = x + (a + 0.9).cos() * r * 0.75;
            let bottom = y + (a + 0.9).sin() * r * 0.75;
            let c = if k % 2 == 0 { hi } else { base };
            let _ = write!(
                b,
                r#"<path d="M{start:.1} {top:.1}Q{x} {y} {end:.1} {bottom:.1}" fill="none" stroke="{c}" stroke-linecap="round" stroke-width="2.4"/>"#
            );
        }
        let _ = write!(
            b,
            r##"<path d="M{} {}l3 -2" stroke="white" opacity=".7" stroke-width="2"/><path d="M{x} {}l2 -4" stroke="#6b4521" stroke-width="1.8"/>"##,
            x - r * 0.35,
            y - r * 0.4,
            y - r
        );
    }
    b.push_str(r##"<path d="M8 44h88L84 80H20z" fill="#b5822e" stroke="#0b1433" stroke-width="1.4"/><g clip-path="url(#w)" fill="none" stroke-linecap="round">"##);
    for row in 0..6 {
        for col in 0..9 {
            let y = 48 + row * 6;
            let x = 6. + col as f64 * 11. + if row % 2 == 0 { 0. } else { 5.5 };
            let c = if (row + col) % 2 == 0 {
                "#d9a64a"
            } else {
                "#6b4521"
            };
            let _ = write!(
                b,
                r#"<path d="M{x} {y}q4.5 3 9 .5" stroke="{c}" stroke-width="2.6"/>"#
            );
        }
    }
    for x in (16..=88).step_by(12) {
        let _ = write!(
            b,
            r##"<path d="M{x} 44l3 36" stroke="#6b4521" opacity=".48"/>"##
        );
    }
    b.push_str(r##"</g><g fill="none" stroke-linecap="round"><path d="M7 44Q52 49 97 44" stroke="#6b4521" stroke-width="6"/><path d="M8 42.5Q52 47.5 96 42.5" stroke="#d9a64a" stroke-width="2"/><path d="M18 81H86" stroke="#0b1433" opacity=".35" stroke-width="3"/></g></svg>"##);
    b
}

pub(super) unsafe fn zone(view: id, empty: bool, targeted: bool) {
    let (root, bounds) = decoration(view, ZONE_NAME);
    let w = bounds.size.width;
    let h = bounds.size.height;
    let base = rect(3., 3., w - 6., h - 6.);
    let fill = attach(root, class!(CAShapeLayer), bounds);
    let path = CGPathCreateWithRoundedRect(base, ZONE_RADIUS, ZONE_RADIUS, std::ptr::null());
    let _: () = msg_send![fill,setPath:path];
    CGPathRelease(path);
    let _: () = msg_send![fill,setFillColor:color(NAVY,if targeted{0.85}else{0.6})];
    let _: () = msg_send![fill,setStrokeColor:color(GOLD,if targeted{1.}else{0.85})];
    let dash: id = msg_send![class!(NSMutableArray), array];
    for d in [9., 7.] {
        let _: () = msg_send![dash,addObject:num(d)];
    }
    let _: () = msg_send![fill,setLineDashPattern:dash];
    let _: () = msg_send![fill,setLineCap:string("round")];
    let _: () = msg_send![fill,setLineWidth:3f64];
    if empty {
        let x = (w - (BASKET_SIZE.0 + 22. + 300.)) / 2.;
        let y = (h - BASKET_SIZE.1) / 2.;
        let img = artwork(
            root,
            rect(
                x,
                y + if targeted { 3. } else { 0. },
                BASKET_SIZE.0,
                BASKET_SIZE.1,
            ),
            svg(&basket()),
        );
        if targeted {
            let angle = 8f64.to_radians();
            let _: () =
                msg_send![img,setValue:num(angle) forKeyPath:string("transform.rotation.z")];
            basic(img, "transform.rotation.z", 0., angle, 0.35);
        }
        let first = if targeted {
            localized("Thả vào giỏ", "Drop it in the basket")
        } else {
            localized(
                "Kéo file lên notch để cất tạm",
                "Drag files onto the notch to keep them here",
            )
        };
        let x = x + BASKET_SIZE.0 + 22.;
        let heading = label(
            root,
            first,
            rect(x, h / 2. - 3., 300., 37.),
            TITLE_FONT,
            15.,
            CREAM,
            LEFT,
        );
        let _: () = msg_send![heading,setWrapped:YES];
        let _: () = msg_send![heading,setTruncationMode:string("none")];
        let hint = localized(
            "Kéo ra để thả vào bất cứ đâu. Chuột phải để AirDrop hoặc chia sẻ.",
            "Drag out to drop anywhere. Right-click to AirDrop or share.",
        );
        let line = label(
            root,
            hint,
            rect(x, h / 2. - 40., 300., 36.),
            ITALIC_FONT,
            12.,
            MUTED,
            LEFT,
        );
        let _: () = msg_send![line,setWrapped:YES];
        let _: () = msg_send![line,setTruncationMode:string("none")];
    } else {
        let arrow = svg(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="46" height="46" viewBox="0 0 23 23"><path d="M11.5 2v13m-5.4-5.3 5.4 5.4 5.4-5.4M3 20h17" stroke="#f2c14e" stroke-width="2.7" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"##,
        );
        artwork(root, rect((w - 23.) / 2., h / 2. + 1., 23., 23.), arrow);
        label(
            root,
            localized("Thả vào khay", "Drop here"),
            rect(5., h / 2. - 24., w - 10., 18.),
            TITLE_FONT,
            12.,
            CREAM,
            MID,
        );
    }
    if targeted {
        let _: () =
            msg_send![root,setValue:num(ZONE_HOVER_SCALE) forKeyPath:string("transform.scale")];
        basic(root, "transform.scale", 1., ZONE_HOVER_SCALE, 0.35);
    }
}
pub(super) unsafe fn remove(view: id) -> f64 {
    let l: id = msg_send![view, layer];
    if l == nil {
        return 0.;
    }
    let b: NSRect = msg_send![view, bounds];
    let w = b.size.width;
    let h = b.size.height;
    let mut src = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><g fill="none" stroke-linecap="round" opacity=".7">"#
    );
    let mut rng = Rng::new(23);
    let palette = ["#f2c14e", "#f7e7b0", "#3b6cc4", "#d99a2b"];
    for k in 0..14 {
        let y = rng.range(4., h - 4.);
        let x = rng.range(-10., w * 0.3);
        let span = rng.range(w * 0.6, w * 1.1);
        let dy = rng.range(-3., 3.);
        let bend = rng.range(-5., 5.);
        let stroke = rng.range(3., 6.);
        let c = palette[k % palette.len()];
        let _ = write!(
            src,
            r#"<path d="M{x:.1} {y:.1}q{:.1} {bend:.1} {span:.1} {dy:.1}" stroke="{c}" stroke-width="{stroke:.1}"/>"#,
            w * 0.4
        );
    }
    src.push_str("</g></svg>");
    let streak = artwork(l, b, svg(&src));
    basic(streak, "opacity", 0., 1., REMOVE_TIME / 2.2);
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    let _: () = msg_send![l,setOpacity:0f32];
    let _: () = msg_send![class!(CATransaction), commit];
    basic(l, "opacity", 1., 0., REMOVE_TIME);
    basic(l, "transform.scale.x", 1., 1.9, REMOVE_TIME);
    basic(l, "transform.scale.y", 1., 0.86, REMOVE_TIME);
    basic(
        l,
        "transform.translation.x",
        0.,
        10. + w * 0.45,
        REMOVE_TIME,
    );
    let blur: id = msg_send![class!(CIFilter),filterWithName:string("CIGaussianBlur")];
    if blur != nil {
        let _: () = msg_send![blur,setName:string("smear")];
        let _: () = msg_send![blur,setValue:num(0.) forKey:string("inputRadius")];
        let _: () = msg_send![l,setFilters:one(blur)];
        basic(l, "filters.smear.inputRadius", 0., 5., REMOVE_TIME);
    }
    REMOVE_TIME
}

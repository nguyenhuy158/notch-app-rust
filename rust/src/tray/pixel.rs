use super::*;
use std::ffi::CStr;
use std::time::Instant;

const STATE_KEY: &str = "pixelShelfState";
const CLASS_NAME: &str = "RoostPixelShelfDrawing";
const FONT: &str = "VT323-Regular";
const PANEL: [f64; 3] = [0.08, 0.07, 0.18];
const HOVER: [f64; 3] = [0.14, 0.12, 0.28];
const PINK: [f64; 3] = [1., 0.43, 0.66];
const BORDER: [f64; 3] = [0.91, 0.88, 1.];
const DIM: [f64; 3] = [0.42, 0.37, 0.65];
const SHADOW: [f64; 3] = [0.23, 0.18, 0.40];
const YELLOW: [f64; 3] = [1., 0.90, 0.43];
const WHITE: [f64; 3] = [1.; 3];
const INK: [f64; 3] = [0.05, 0.04, 0.12];
const CYAN: [f64; 3] = [0.4, 0.86, 1.];
const CLOSED: [&str; 12] = [
    "................",
    "................",
    "................",
    "..222222222222..",
    ".23333333333332.",
    "2333333333333332",
    "2222222442222222",
    "2111111441111112",
    "2111111551111112",
    "2111111111111112",
    "2111111111111112",
    "2222222222222222",
];
const OPEN: [&str; 12] = [
    "..222222222222..",
    ".23333333333332.",
    ".26666666666662.",
    "..222222222222..",
    "....7..7...7....",
    "..777.7777.777..",
    "2777777777777772",
    "2222222442222222",
    "2111111441111112",
    "2111111551111112",
    "2111111111111112",
    "2222222222222222",
];
const NEW_SECONDS: f64 = 0.9;
const REMOVE_SECONDS: f64 = 0.42;
const CLEAR_DELAY: f64 = 0.05;
const TICK: f64 = 1. / 30.;
const SLOT_SIZE: f64 = 62.;
const PREVIEW_SIZE: f64 = 42.;
const PREVIEW_PIXELS: usize = 24;
const POSTER_STEP: u8 = 51;
const DRAW_TAG: isize = 7260;
const ALIGN_LEFT: isize = 0;
const ALIGN_CENTER: isize = 1;
const WRAP: isize = 0;
const MIDDLE: isize = 5;
const TRACKING: usize = 0x01 | 0x80 | 0x200;
const SPARKS: [([f64; 2], f64, [f64; 3]); 3] = [
    ([-34., 26.], 2., YELLOW),
    ([36., 20.], 2., WHITE),
    ([8., 34.], 1., CYAN),
];
const SHARDS: usize = 5;
const CELL: f64 = 8.;
const GRAVITY: f64 = 170.;
const SEED: u64 = 41;
const MIX: u64 = 0x9E3779B97F4A7C15;
const UNIT: u64 = 1_000_000;

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
extern "C" {}

struct Item {
    name: String,
    ext: String,
    tint: [f64; 3],
    preview: id,
    visual: bool,
    selected: bool,
}
enum Style {
    Tile(Item),
    Empty,
    Zone { wide: bool, targeted: bool },
}
struct Draw {
    style: Style,
    hovered: bool,
    added: Option<Instant>,
    removed: Option<Instant>,
    timer: id,
}

unsafe fn model<'a>(view: &Object) -> &'a mut Draw {
    &mut *(*view.get_ivar::<usize>(STATE_KEY) as *mut Draw)
}
unsafe fn txt(value: id) -> String {
    if value == nil {
        return String::new();
    }
    let raw: *const std::ffi::c_char = msg_send![value, UTF8String];
    if raw.is_null() {
        String::new()
    } else {
        CStr::from_ptr(raw).to_string_lossy().into_owned()
    }
}
unsafe fn color(rgb: [f64; 3], alpha: f64) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:alpha]
}
unsafe fn block(r: NSRect, c: [f64; 3], a: f64) {
    let _: () = msg_send![color(c, a), setFill];
    let _: () = msg_send![class!(NSBezierPath),fillRect:r];
}
unsafe fn label(
    text: id,
    r: NSRect,
    size: f64,
    rgb: [f64; 3],
    alpha: f64,
    align: isize,
    mode: isize,
) {
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    let font: id = msg_send![class!(NSFont),fontWithName:string(FONT) size:size];
    let font = if font == nil {
        msg_send![class!(NSFont),monospacedSystemFontOfSize:size*0.85 weight:0.0f64]
    } else {
        font
    };
    let style: id = msg_send![class!(NSMutableParagraphStyle), new];
    let _: () = msg_send![style,setAlignment:align];
    let _: () = msg_send![style,setLineBreakMode:mode];
    let _: () = msg_send![attrs,setObject:font forKey:string("NSFont")];
    let _: () = msg_send![attrs,setObject:color(rgb,alpha) forKey:string("NSColor")];
    let _: () = msg_send![attrs,setObject:style forKey:string("NSParagraphStyle")];
    let _: () = msg_send![style, release];
    let _: () = msg_send![text,drawInRect:r withAttributes:attrs];
}
unsafe fn slot(x: f64, y: f64, selected: bool, hovered: bool, opacity: f64) {
    let edge = if selected { 3. } else { 2. };
    block(rect(x + 3., y - 3., SLOT_SIZE, SLOT_SIZE), SHADOW, opacity);
    block(
        rect(x, y, SLOT_SIZE, SLOT_SIZE),
        if selected { PINK } else { DIM },
        opacity,
    );
    block(
        rect(
            x + edge,
            y + edge,
            SLOT_SIZE - 2. * edge,
            SLOT_SIZE - 2. * edge,
        ),
        if hovered { HOVER } else { PANEL },
        opacity,
    );
    block(
        rect(x + 4., y + SLOT_SIZE - 6., 6., 2.),
        WHITE,
        opacity * 0.18,
    );
}
unsafe fn pixel_image(url: id) -> id {
    let input = super::thumbnail(url);
    if input == nil {
        return nil;
    }
    let bitmap: id = msg_send![class!(NSBitmapImageRep), alloc];
    let size = PREVIEW_PIXELS as isize;
    let stride = PREVIEW_PIXELS * 4;
    let bitmap: id = msg_send![bitmap,initWithBitmapDataPlanes:std::ptr::null_mut::<*mut u8>() pixelsWide:size pixelsHigh:size bitsPerSample:8isize samplesPerPixel:4isize hasAlpha:YES isPlanar:NO colorSpaceName:string("NSDeviceRGBColorSpace") bytesPerRow:stride as isize bitsPerPixel:32isize];
    if bitmap == nil {
        return nil;
    }
    let context: id = msg_send![class!(NSGraphicsContext),graphicsContextWithBitmapImageRep:bitmap];
    if context != nil {
        let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
        let _: () = msg_send![class!(NSGraphicsContext),setCurrentContext:context];
        let _: () = msg_send![input,drawInRect:rect(0.,0.,size as f64,size as f64)];
        let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
    }
    let data: *mut u8 = msg_send![bitmap, bitmapData];
    if !data.is_null() {
        for p in std::slice::from_raw_parts_mut(data, stride * PREVIEW_PIXELS)
            .as_chunks_mut::<4>()
            .0
        {
            let alpha = p[3];
            if alpha == 0 {
                continue;
            }
            for c in &mut p[..3] {
                let component = *c as f64 / alpha as f64;
                *c = ((component * 5.).round() * POSTER_STEP as f64 * alpha as f64 / 255.).round()
                    as u8;
            }
        }
    }
    let img: id = msg_send![class!(NSImage), alloc];
    let img: id = msg_send![img,initWithSize:NSSize::new(size as f64,size as f64)];
    let _: () = msg_send![img,addRepresentation:bitmap];
    let _: () = msg_send![bitmap, release];
    img
}
unsafe fn item(url: id, selected: bool) -> Item {
    let name: id = msg_send![url, lastPathComponent];
    let name = txt(msg_send![name, precomposedStringWithCanonicalMapping]);
    let ext: id = msg_send![url, pathExtension];
    let directory: BOOL = msg_send![url, hasDirectoryPath];
    let kind: id = msg_send![class!(UTType),typeWithFilenameExtension:ext];
    let conforms = |identifier: &str| {
        if kind == nil {
            return false;
        }
        let ty: id = msg_send![class!(UTType),typeWithIdentifier:string(identifier)];
        if ty == nil {
            return false;
        }
        let result: BOOL = msg_send![kind,conformsToType:ty];
        result == YES
    };
    let visual = conforms("public.image") || conforms("public.movie");
    let tint = if directory == YES {
        [0.39, 0.82, 1.]
    } else if kind == nil {
        [0.43, 0.48, 0.85]
    } else if conforms("com.adobe.pdf") {
        [1., 0.35, 0.32]
    } else if conforms("public.audio") {
        [1., 0.31, 0.55]
    } else if conforms("public.archive") {
        [0.56, 0.56, 0.58]
    } else if conforms("public.text") || conforms("public.source-code") {
        [0.04, 0.52, 1.]
    } else {
        [1., 0.62, 0.04]
    };
    let ext = txt(ext).to_uppercase();
    let ext = if directory == YES {
        "DIR".to_owned()
    } else if ext.is_empty() {
        "FILE".to_owned()
    } else {
        ext.chars().take(4).collect()
    };
    Item {
        name,
        ext,
        tint,
        preview: if visual { pixel_image(url) } else { nil },
        selected,
        visual,
    }
}
unsafe fn draw_tile(it: &Item, w: f64, h: f64, hovered: bool) {
    let x = (w - SLOT_SIZE) * 0.5;
    let y = (h - SLOT_SIZE) * 0.5 + 8.;
    slot(x, y, it.selected, hovered, 1.);
    let center = w * 0.5;
    let iy = y + (SLOT_SIZE - PREVIEW_SIZE) * 0.5;
    if it.visual {
        let ix = center - PREVIEW_SIZE * 0.5;
        block(rect(ix, iy, PREVIEW_SIZE, PREVIEW_SIZE), BORDER, 1.);
        let r = rect(ix + 2., iy + 2., PREVIEW_SIZE - 4., PREVIEW_SIZE - 4.);
        block(r, SHADOW, 1.);
        if it.preview != nil {
            let ctx: id = msg_send![class!(NSGraphicsContext), currentContext];
            let old: usize = msg_send![ctx, imageInterpolation];
            let _: () = msg_send![ctx,setImageInterpolation:1usize];
            let _: () = msg_send![it.preview,drawInRect:r];
            let _: () = msg_send![ctx,setImageInterpolation:old];
        }
    } else {
        let ix = center - 17.;
        let top = iy + PREVIEW_SIZE;
        block(rect(ix, iy, 34., PREVIEW_SIZE), BORDER, 1.);
        block(rect(ix + 2., iy + 2., 30., PREVIEW_SIZE - 4.), it.tint, 1.);
        block(rect(ix + 23., top - 11., 11., 11.), BORDER, 1.);
        block(rect(ix + 25., top - 9., 9., 9.), PANEL, 1.);
        label(
            string(&it.ext),
            rect(ix, iy + 2., 34., 16.),
            13.,
            WHITE,
            1.,
            ALIGN_CENTER,
            MIDDLE,
        );
    }
    label(
        string("x1"),
        rect(x + SLOT_SIZE - 21., y + 1., 20., 14.),
        14.,
        WHITE,
        1.,
        ALIGN_CENTER,
        MIDDLE,
    );
    label(
        string(&it.name),
        rect(2., y - 22., w - 4., 18.),
        14.,
        BORDER,
        1.,
        ALIGN_CENTER,
        MIDDLE,
    );
}
fn chest_color(ch: u8) -> Option<[f64; 3]> {
    Some(match ch {
        b'1' => [0.62, 0.38, 0.2],
        b'2' => [0.25, 0.13, 0.07],
        b'3' => [0.78, 0.5, 0.27],
        b'4' | b'7' => YELLOW,
        b'5' => INK,
        b'6' => [0.16, 0.08, 0.05],
        _ => return None,
    })
}
unsafe fn chest(cx: f64, cy: f64, cell: f64, targeted: bool) {
    let rows = if targeted { OPEN } else { CLOSED };
    for (row, line) in rows.iter().enumerate() {
        for (col, c) in line.bytes().enumerate() {
            if let Some(color) = chest_color(c) {
                block(
                    rect(
                        cx + (col as f64 - 8.) * cell,
                        cy + (5. - row as f64) * cell,
                        cell,
                        cell,
                    ),
                    color,
                    1.,
                );
            }
        }
    }
    if targeted {
        for ([dx, dy], s, c) in SPARKS {
            block(rect(cx + dx - 2. * s, cy + dy, 5. * s, s), c, 1.);
            block(rect(cx + dx, cy + dy - 2. * s, s, 5. * s), c, 1.);
        }
    }
}
unsafe fn draw_zone(w: f64, h: f64, wide: bool, targeted: bool) {
    let inset = if targeted { 2. } else { 5. };
    let r = rect(inset, inset, w - 2. * inset, h - 2. * inset);
    block(r, PANEL, 1.);
    let p: id = msg_send![class!(NSBezierPath),bezierPathWithRect:r];
    let pattern = [8_f64, 8.];
    let _: () = msg_send![p,setLineDash:pattern.as_ptr() count:pattern.len() as isize phase:0.0f64];
    let _: () = msg_send![p,setLineWidth:4.0f64];
    let _: () = msg_send![color(BORDER, if targeted { 1. } else { 0.8 }), setStroke];
    let _: () = msg_send![p, stroke];
    let lift = if targeted { 2. } else { 0. };
    if wide {
        let start = ((w - 418.) * 0.5).max(18.);
        chest(start + 48., h * 0.5 + lift, 5., targeted);
        let x = start + 118.;
        let width = (w - x - 24.).min(300.);
        let title = if targeted {
            localized("Thả vào rương!", "Drop it in the chest!")
        } else {
            localized(
                "Kéo file lên notch để cất vào rương",
                "Drag files onto the notch to stash them",
            )
        };
        label(
            title,
            rect(x, h * 0.5 + 1., width, 26.),
            19.6,
            YELLOW,
            1.,
            ALIGN_LEFT,
            WRAP,
        );
        label(
            localized(
                "Kéo ra để thả vào bất cứ đâu. Chuột phải để AirDrop hoặc chia sẻ.",
                "Drag out to drop anywhere. Right-click to AirDrop or share.",
            ),
            rect(x, h * 0.5 - 42., width, 42.),
            15.4,
            BORDER,
            0.8,
            ALIGN_LEFT,
            WRAP,
        );
    } else {
        chest(w * 0.5, h * 0.5 + 12. + lift, 3., targeted);
        label(
            localized("Thả vào rương", "Drop here"),
            rect(3., h * 0.5 - 33., w - 6., 24.),
            16.8,
            YELLOW,
            1.,
            ALIGN_CENTER,
            MIDDLE,
        );
    }
}
fn rng(seed: &mut u64, low: f64, high: f64) -> f64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    low + (high - low) * (*seed % UNIT) as f64 / UNIT as f64
}
unsafe fn shatter(w: f64, h: f64, t: f64) {
    let mut seed = SEED.wrapping_mul(MIX) | 1;
    for i in 0..SHARDS {
        for j in 0..SHARDS {
            let x = w * 0.5
                + (i as f64 - SHARDS as f64 * 0.5) * CELL * 1.4
                + rng(&mut seed, -55., 55.) * t;
            let y = h * 0.5 - (j as f64 - SHARDS as f64 * 0.5) * CELL * 1.4 + 8.
                - rng(&mut seed, -60., -15.) * t
                - GRAVITY * t * t;
            block(
                rect(x.floor(), y.floor() - CELL, CELL, CELL),
                [PINK, BORDER, YELLOW, DIM][(i + j) % 4],
                1. - t,
            );
        }
    }
}
extern "C" fn paint(view: &Object, _: Sel, _: NSRect) {
    unsafe {
        let r: NSRect = msg_send![view, bounds];
        let (w, h) = (r.size.width, r.size.height);
        let m = model(view);
        match &m.style {
            Style::Empty => slot(
                (w - SLOT_SIZE) * 0.5,
                (h - SLOT_SIZE) * 0.5 + 8.,
                false,
                false,
                0.45,
            ),
            Style::Zone { wide, targeted } => draw_zone(w, h, *wide, *targeted),
            Style::Tile(it) => {
                let removed = m
                    .removed
                    .map(|start| (start.elapsed().as_secs_f64() / REMOVE_SECONDS).clamp(0., 1.));
                let t = m
                    .added
                    .map(|start| (start.elapsed().as_secs_f64() / NEW_SECONDS).clamp(0., 1.))
                    .unwrap_or(1.);
                let ease = 1. - (1. - t) * (1. - t);
                if removed.unwrap_or(0.) < 0.25 {
                    let ctx: id = msg_send![class!(NSGraphicsContext), currentContext];
                    let port: *mut std::ffi::c_void = msg_send![ctx, CGContext];
                    CGContextSaveGState(port);
                    CGContextSetAlpha(port, (1. - removed.unwrap_or(0.) * 4.).max(0.));
                    CGContextBeginTransparencyLayer(port, std::ptr::null());
                    let scale = (0.7 + ease * 1.2).min(1.);
                    CGContextTranslateCTM(port, w * (1. - scale) * 0.5, h * (1. - scale) * 0.5);
                    CGContextScaleCTM(port, scale, scale);
                    draw_tile(it, w, h, m.hovered);
                    CGContextEndTransparencyLayer(port);
                    CGContextRestoreGState(port);
                }
                if let Some(t) = removed {
                    if t > 0. {
                        shatter(w, h, t);
                    }
                } else if ease < 1. {
                    label(
                        string("+1 ITEM"),
                        rect(0., h - 22. + 26. * ease, w, 18.),
                        16.,
                        YELLOW,
                        1. - ease * ease,
                        ALIGN_CENTER,
                        MIDDLE,
                    );
                }
            }
        }
    }
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGContextSaveGState(ctx: *mut std::ffi::c_void);
    fn CGContextRestoreGState(ctx: *mut std::ffi::c_void);
    fn CGContextSetAlpha(ctx: *mut std::ffi::c_void, alpha: f64);
    fn CGContextBeginTransparencyLayer(ctx: *mut std::ffi::c_void, info: *const std::ffi::c_void);
    fn CGContextEndTransparencyLayer(ctx: *mut std::ffi::c_void);
    fn CGContextTranslateCTM(ctx: *mut std::ffi::c_void, tx: f64, ty: f64);
    fn CGContextScaleCTM(ctx: *mut std::ffi::c_void, sx: f64, sy: f64);
}
unsafe fn stop(m: &mut Draw) {
    if m.timer != nil {
        let _: () = msg_send![m.timer, invalidate];
        let _: () = msg_send![m.timer, release];
        m.timer = nil;
    }
}
extern "C" fn update(view: &Object, _: Sel, _: id) {
    unsafe {
        let m = model(view);
        let running = m
            .removed
            .map(|t| t.elapsed().as_secs_f64() < REMOVE_SECONDS)
            .unwrap_or_else(|| {
                m.added
                    .is_some_and(|t| t.elapsed().as_secs_f64() < NEW_SECONDS)
            });
        if !running {
            stop(m);
        }
        let _: () = msg_send![view,setNeedsDisplay:YES];
    }
}
unsafe fn play(view: id) {
    let m = model(&*view);
    if m.timer != nil {
        return;
    }
    let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:TICK target:view selector:sel!(pixelStep:) userInfo:nil repeats:YES];
    m.timer = msg_send![timer, retain];
}
extern "C" fn free(view: &mut Object, _: Sel) {
    unsafe {
        let raw = *view.get_ivar::<usize>(STATE_KEY) as *mut Draw;
        if !raw.is_null() {
            let mut s = Box::from_raw(raw);
            stop(&mut s);
            if let Style::Tile(it) = &s.style {
                if it.preview != nil {
                    let _: () = msg_send![it.preview, release];
                }
            }
        }
        let _: () = msg_send![super(view, class!(NSView)), dealloc];
    }
}
extern "C" fn tag(_: &Object, _: Sel) -> isize {
    DRAW_TAG
}
extern "C" fn hits(_: &Object, _: Sel, _: NSPoint) -> id {
    nil
}
extern "C" fn enter(view: &Object, sel: Sel, _: id) {
    unsafe {
        model(view).hovered = sel == sel!(mouseEntered:);
        let _: () = msg_send![view,setNeedsDisplay:YES];
    }
}
unsafe fn class() -> &'static Class {
    if let Some(c) = Class::get(CLASS_NAME) {
        return c;
    }
    let mut c = ClassDecl::new(CLASS_NAME, class!(NSView)).unwrap();
    c.add_ivar::<usize>(STATE_KEY);
    c.add_method(sel!(tag), tag as extern "C" fn(&Object, Sel) -> isize);
    c.add_method(
        sel!(hitTest:),
        hits as extern "C" fn(&Object, Sel, NSPoint) -> id,
    );
    c.add_method(
        sel!(drawRect:),
        paint as extern "C" fn(&Object, Sel, NSRect),
    );
    c.add_method(sel!(pixelStep:), update as extern "C" fn(&Object, Sel, id));
    c.add_method(
        sel!(mouseEntered:),
        enter as extern "C" fn(&Object, Sel, id),
    );
    c.add_method(sel!(mouseExited:), enter as extern "C" fn(&Object, Sel, id));
    c.add_method(sel!(dealloc), free as extern "C" fn(&mut Object, Sel));
    c.register()
}
unsafe fn install(parent: id, style: Style, fresh: bool) {
    let old: id = msg_send![parent,viewWithTag:DRAW_TAG];
    if old != nil {
        stop(model(&*old));
        let _: () = msg_send![old, removeFromSuperview];
    }
    let tile = matches!(style, Style::Tile(_));
    let r: NSRect = msg_send![parent, bounds];
    let view: id = msg_send![class(), alloc];
    let view: id = msg_send![view,initWithFrame:r];
    (*view).set_ivar(
        STATE_KEY,
        Box::into_raw(Box::new(Draw {
            style,
            hovered: false,
            timer: nil,
            added: if fresh { Some(Instant::now()) } else { None },
            removed: None,
        })) as usize,
    );
    if tile {
        let a: id = msg_send![class!(NSTrackingArea), alloc];
        let a: id = msg_send![a,initWithRect:r options:TRACKING owner:view userInfo:nil];
        let _: () = msg_send![view,addTrackingArea:a];
        let _: () = msg_send![a, release];
    }
    let _: () = msg_send![parent,addSubview:view];
    if fresh {
        play(view);
    }
    let _: () = msg_send![view, release];
}
pub(super) unsafe fn tile(view: id, url: id, selected: bool, fresh: bool) {
    if url != nil {
        install(view, Style::Tile(item(url, selected)), fresh);
    }
}
pub(super) unsafe fn empty_slot(view: id) {
    install(view, Style::Empty, false);
}
pub(super) unsafe fn zone(view: id, empty: bool, targeted: bool) {
    install(
        view,
        Style::Zone {
            wide: empty,
            targeted,
        },
        false,
    );
}
pub(super) unsafe fn remove(view: id) -> f64 {
    let v: id = msg_send![view,viewWithTag:DRAW_TAG];
    if v == nil {
        return 0.;
    }
    let m = model(&*v);
    m.removed = Some(Instant::now());
    play(v);
    let _: () = msg_send![v,setNeedsDisplay:YES];
    REMOVE_SECONDS + CLEAR_DELAY
}

use super::*;
use std::f64::consts::PI;

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
extern "C" {}
const MARKER_FONT: &str = "MarkerFelt-Thin";
const HAND_FONT: &str = "BradleyHandITCTT-Bold";
const BAND: u32 = 0xff8a5c;
const KEY: u32 = 0xe8dbc2;
const MUTED: u32 = 0xa39b8d;
const SHELL: u32 = 0x2b2621;
const EDGE: u32 = 0x4a4038;
const PLATE: u32 = 0x241f1c;
const LABEL: u32 = 0xf0e3cc;
const WINDOW: u32 = 0x1c1714;
const LINE: u32 = 0xbaa88a;
const SILVER: u32 = 0xc7c7c7;
const MOVE_IN: f64 = 0.45;
const EJECT: f64 = 0.42;
const TRANSLATE: &str = "transform.translation.y";
const ROTATE: &str = "transform.rotation.z";
const OPACITY: &str = "opacity";
const PHOTO_W: f64 = 70.;
const PHOTO_H: f64 = 44.;

unsafe fn color(code: u32, opacity: f64) -> id {
    let c = |shift: u32| ((code >> shift) & 255) as f64 / 255.;
    msg_send![class!(NSColor),colorWithSRGBRed:c(16) green:c(8) blue:c(0) alpha:opacity]
}
unsafe fn paint(area: NSRect, r: f64, c: u32, alpha: f64) {
    let path: id =
        msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:area xRadius:r yRadius:r];
    let _: () = msg_send![color(c, alpha), setFill];
    let _: () = msg_send![path, fill];
}
unsafe fn shape(points: &[(f64, f64)], c: u32) {
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    for (i, &(x, y)) in points.iter().enumerate() {
        let p = NSPoint::new(x, y);
        if i == 0 {
            let _: () = msg_send![path,moveToPoint:p];
        } else {
            let _: () = msg_send![path,lineToPoint:p];
        }
    }
    let _: () = msg_send![path, closePath];
    let _: () = msg_send![color(c, 1.), setFill];
    let _: () = msg_send![path, fill];
}
unsafe fn caption(
    value: id,
    area: NSRect,
    font: &str,
    size: f64,
    ink: u32,
    align: isize,
    wrap: bool,
) {
    let mut f: id = msg_send![class!(NSFont),fontWithName:string(font) size:size];
    if f == nil {
        f = msg_send![class!(NSFont),systemFontOfSize:size];
    }
    let style: id = msg_send![class!(NSMutableParagraphStyle), new];
    let _: () = msg_send![style,setAlignment:align];
    let _: () = msg_send![style,setLineBreakMode:if wrap {0usize} else {5usize}];
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    for (k, v) in [
        ("NSFont", f),
        ("NSColor", color(ink, 1.)),
        ("NSParagraphStyle", style),
    ] {
        let _: () = msg_send![attrs,setObject:v forKey:string(k)];
    }
    let _: () = msg_send![value,drawInRect:area withAttributes:attrs];
    let _: () = msg_send![style, release];
}
unsafe fn canvas(view: id, draw: impl FnOnce(NSSize)) {
    let area: NSRect = msg_send![view, bounds];
    if area.size.width <= 0. || area.size.height <= 0. {
        return;
    }
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithSize:area.size];
    let _: () = msg_send![image, lockFocus];
    draw(area.size);
    let _: () = msg_send![image, unlockFocus];
    let child: id = msg_send![class!(NSImageView),imageViewWithImage:image];
    let _: () = msg_send![child,setFrame:area];
    let _: () = msg_send![view,addSubview:child];
    let _: () = msg_send![image, release];
}
#[derive(PartialEq)]
enum Format {
    Photo,
    Tape,
    Floppy,
}
unsafe fn kind(url: id) -> (Format, u32) {
    let directory: BOOL = msg_send![url, hasDirectoryPath];
    if directory == YES {
        return (Format::Floppy, 0x63d1ff);
    }
    let ext: id = msg_send![url, pathExtension];
    let t: id = msg_send![class!(UTType),typeWithFilenameExtension:ext];
    if t == nil {
        return (Format::Floppy, 0x6e7ad9);
    }
    for (identifier, kind, tint) in [
        ("public.image", Format::Photo, 0x30b059),
        ("public.audio", Format::Tape, 0xff4f8c),
        ("public.movie", Format::Tape, 0xa854f7),
        ("com.adobe.pdf", Format::Floppy, 0xff5952),
        ("public.archive", Format::Floppy, 0x8f8f94),
        ("public.text", Format::Floppy, 0x0a85ff),
        ("public.source-code", Format::Floppy, 0x0a85ff),
    ] {
        let kind_id: id = msg_send![class!(UTType),typeWithIdentifier:string(identifier)];
        let matches: BOOL = msg_send![t,conformsToType:kind_id];
        if matches == YES {
            return (kind, tint);
        }
    }
    (Format::Floppy, 0xff9e0a)
}
unsafe fn polaroid(url: id, name: id) {
    let transform: id = msg_send![class!(NSAffineTransform), transform];
    let utf: *const std::ffi::c_char = msg_send![name, UTF8String];
    let hash = std::ffi::CStr::from_ptr(utf)
        .to_string_lossy()
        .chars()
        .fold(0, |n, c| (n * 31 + c as u32) % 97);
    let angle = (hash % 7) as f64 - 3.;
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    let _: () = msg_send![transform,translateXBy:44f64 yBy:50f64];
    let _: () = msg_send![transform,rotateByDegrees:angle];
    let _: () = msg_send![transform,translateXBy:-44f64 yBy:-50f64];
    let _: () = msg_send![transform, concat];
    paint(rect(7., 17., 78., 66.), 0., 0x000000, 0.45);
    paint(rect(5., 20., 78., 66.), 0., 0xf7f2e6, 1.);
    let image = super::thumbnail(url);
    let size: NSSize = msg_send![image, size];
    if size.width > 0. && size.height > 0. {
        let ratio = (PHOTO_W / size.width).max(PHOTO_H / size.height);
        let (w, h) = (PHOTO_W / ratio, PHOTO_H / ratio);
        let _: () = msg_send![image,drawInRect:rect(9.,38.,PHOTO_W,PHOTO_H) fromRect:rect((size.width-w)/2.,(size.height-h)/2.,w,h) operation:2usize fraction:1f64];
    }
    caption(
        name,
        rect(8., 21., 72., 15.),
        MARKER_FONT,
        10.,
        SHELL,
        CENTER,
        false,
    );
    paint(rect(29., 81., 30., 8.), 0., 0xfff5b8, 0.72);
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
}
unsafe fn tape(name: id, tint: u32) {
    paint(rect(2., 22., 84., 59.), 5.5, EDGE, 1.);
    paint(rect(3.5, 23.5, 81., 56.), 4., SHELL, 1.);
    paint(rect(7., 48., 74., 28.), 3., LABEL, 1.);
    paint(rect(7., 68., 74., 8.), 2., tint, 1.);
    caption(
        name,
        rect(9., 49., 70., 17.),
        MARKER_FONT,
        9.5,
        SHELL,
        CENTER,
        false,
    );
    paint(rect(23., 39., 42., 13.), 6., WINDOW, 1.);
    for x in [30., 52.] {
        paint(rect(x, 40.5, 9., 9.), 4.5, LABEL, 1.);
        paint(rect(x + 3., 43.5, 3., 3.), 1.5, SHELL, 1.);
    }
}
unsafe fn floppy(name: id, ext: id, tint: u32) {
    shape(
        &[(11., 17.), (77., 17.), (77., 78.), (70., 85.), (11., 85.)],
        tint,
    );
    paint(rect(11., 17., 66., 68.), 3., 0, 0.12);
    paint(rect(28., 64., 36., 21.), 1.5, SILVER, 1.);
    paint(rect(50., 67., 7., 15.), 1., 0x525252, 1.);
    paint(rect(19., 23., 50., 34.), 2., LABEL, 1.);
    paint(rect(19., 54., 50., 3.), 0., BAND, 1.);
    caption(
        name,
        rect(21., 36., 46., 16.),
        HAND_FONT,
        10.,
        SHELL,
        CENTER,
        false,
    );
    caption(
        ext,
        rect(21., 25., 46., 12.),
        MARKER_FONT,
        9.,
        0xe33b3b,
        CENTER,
        false,
    );
    paint(rect(69., 21., 5., 5.), 0., WINDOW, 1.);
}
unsafe fn animate(layer: id, path: &str, values: &[f64], duration: f64) {
    let a: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:string(path)];
    let array: id = msg_send![class!(NSMutableArray), array];
    for &v in values {
        let n: id = msg_send![class!(NSNumber),numberWithDouble:v];
        let _: () = msg_send![array,addObject:n];
    }
    let _: () = msg_send![a,setValues:array];
    let _: () = msg_send![a,setDuration:duration];
    let _: () = msg_send![a,setFillMode:string("forwards")];
    let _: () = msg_send![a,setRemovedOnCompletion:if duration==EJECT{NO}else{YES}];
    let _: () = msg_send![layer,addAnimation:a forKey:string(path)];
}
pub(super) unsafe fn tile(view: id, url: id, selected: bool, fresh: bool) {
    let (format, tint) = kind(url);
    let base: id = msg_send![url, URLByDeletingPathExtension];
    let name: id = msg_send![base, lastPathComponent];
    canvas(view, |size| {
        if selected {
            paint(rect(0., 8., size.width, size.height - 16.), 6., BAND, 1.);
            paint(
                rect(1.5, 9.5, size.width - 3., size.height - 19.),
                5.,
                0x563729,
                1.,
            );
        }
        match format {
            Format::Photo => polaroid(url, name),
            Format::Tape => {
                let full: id = msg_send![url, lastPathComponent];
                tape(full, tint);
            }
            Format::Floppy => {
                let suffix: id = msg_send![url, pathExtension];
                let upper: id = msg_send![suffix, uppercaseString];
                floppy(name, upper, tint);
            }
        }
    });
    if fresh {
        let _: () = msg_send![view,setWantsLayer:YES];
        let layer: id = msg_send![view, layer];
        animate(layer, TRANSLATE, &[58., 12., -6., 2., 0.], MOVE_IN);
        animate(layer, ROTATE, &[-PI / 30., 0.018, 0.], MOVE_IN);
        animate(layer, OPACITY, &[0., 1., 1.], MOVE_IN);
    }
}
unsafe fn case_art(x: f64, y: f64, targeted: bool) {
    let w = 104.;
    let h = 48.;
    paint(rect(x, y, w, h), 3., 0x938f8b, 1.);
    paint(rect(x + 1.5, y + 1.5, w - 3., h - 3.), 2., 0x36322e, 1.);
    paint(rect(x + 10., y + 31., w - 20., 6.), 0., BAND, 1.);
    for dy in [26., 22., 18.] {
        paint(rect(x + 10., y + dy, w - 20., 1.), 0., LINE, 1.);
    }
    for dx in [27., 65.] {
        paint(rect(x + dx, y + 6., 12., 12.), 6., 0x97928f, 1.);
        paint(rect(x + dx + 1.5, y + 7.5, 9., 9.), 4.5, 0x36322e, 1.);
    }
    let lid_h = if targeted { 16. } else { 35. };
    let spread = if targeted { 6. } else { 3. };
    let hinge = y + h;
    shape(
        &[
            (x, hinge),
            (x - spread, hinge + lid_h),
            (x + w + spread, hinge + lid_h),
            (x + w, hinge),
        ],
        0xa6a19d,
    );
    shape(
        &[
            (x + 1.5, hinge + 1.),
            (x - spread + 1.5, hinge + lid_h - 1.5),
            (x + w + spread - 1.5, hinge + lid_h - 1.5),
            (x + w - 1.5, hinge + 1.),
        ],
        0x312e2c,
    );
    shape(
        &[
            (x + 62., hinge + 4.),
            (x + 86., hinge + lid_h - 4.),
            (x + 88., hinge + lid_h - 4.),
            (x + 65., hinge + 4.),
        ],
        0x62605c,
    );
}
pub(super) unsafe fn zone(view: id, empty: bool, targeted: bool) {
    canvas(view, |size| {
        let (w, h) = (size.width, size.height);
        let stroke = if targeted { BAND } else { EDGE };
        paint(rect(1., 1., w - 2., h - 2.), 10., stroke, 1.);
        paint(rect(3., 3., w - 6., h - 6.), 8., PLATE, 1.);
        if empty {
            let group_width = (w - 48.).min(432.);
            let x = (w - group_width) / 2.;
            case_art(x + 2., (h - 84.) / 2., targeted);
            let copy_x = x + 132.;
            let text_w = w - copy_x - 20.;
            let header = if targeted {
                localized("Thả vào hộp đi!", "Drop it in the case!")
            } else {
                localized(
                    "Nhét băng vào đây · kéo file lên notch",
                    "Slot a tape in · drag files onto the notch",
                )
            };
            caption(
                header,
                rect(copy_x, h / 2., text_w, 24.),
                MARKER_FONT,
                17.,
                KEY,
                0,
                false,
            );
            caption(
                localized(
                    "Kéo ra để thả vào bất cứ đâu. Chuột phải để AirDrop hoặc chia sẻ.",
                    "Drag out to drop anywhere. Right-click to AirDrop or share.",
                ),
                rect(copy_x, h / 2. - 31., text_w, 30.),
                MARKER_FONT,
                12.,
                MUTED,
                0,
                true,
            );
        } else {
            paint(rect(19., h - 29., w - 38., 8.), 3., 0, 1.);
            caption(
                string("↓"),
                rect(5., h / 2. - 3., w - 10., 28.),
                "HelveticaNeue-Bold",
                22.,
                KEY,
                CENTER,
                false,
            );
            caption(
                localized("Nhét băng\nvào đây", "Slot a\ntape in"),
                rect(5., h / 2. - 44., w - 10., 42.),
                MARKER_FONT,
                15.,
                KEY,
                CENTER,
                true,
            );
        }
    });
}
pub(super) unsafe fn remove(view: id) -> f64 {
    let _: () = msg_send![view,setWantsLayer:YES];
    let layer: id = msg_send![view, layer];
    animate(layer, TRANSLATE, &[0., 47., 70.], EJECT);
    animate(layer, ROTATE, &[0., -PI / 18.], EJECT);
    animate(layer, OPACITY, &[1., 0.], EJECT);
    EJECT
}

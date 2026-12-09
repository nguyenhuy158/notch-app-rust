use super::*;
use cocoa::base::BOOL;
use std::{cell::Cell, ffi::CStr};
const MODE: &str = "accentMode";
const HEX: &str = "accentHex";
const GLOW: &str = "ambientGlow";
const FIXED: &str = "fixed";
const ART: &str = "artwork";
const ORANGE: u32 = 0xFF8A3D;
const CHANNEL: u32 = 255;
const HEX_LENGTH: usize = 6;
const DIALOG_WIDTH: f64 = 420.;
const DIALOG_HEIGHT: f64 = 120.;
const PAD: f64 = 18.;
const ROW: f64 = 26.;
const WELL_WIDTH: f64 = 48.;
thread_local! {
static COLOR:Cell<id>=const{Cell::new(nil)};
static GLOW_ON:Cell<bool>=const{Cell::new(true)};
static TARGET:Cell<id>=const{Cell::new(nil)};
static WINDOW:Cell<id>=const{Cell::new(nil)};
static CONTROLS:Cell<[id;3]>=const{Cell::new([nil;3])};
}
unsafe fn ns(s: &str) -> id {
    let name = NSString::alloc(nil).init_str(s);
    msg_send![name, autorelease]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn saved(key: &str) -> Option<String> {
    let val: id = msg_send![defaults(),stringForKey:ns(key)];
    if val == nil {
        return None;
    }
    let c: *const i8 = msg_send![val, UTF8String];
    (!c.is_null()).then(|| CStr::from_ptr(c).to_string_lossy().into_owned())
}
fn parse(s: &str) -> Option<u32> {
    let s = s.strip_prefix('#').unwrap_or(s);
    (s.len() == HEX_LENGTH && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(s, 16).ok())
        .flatten()
}
unsafe fn rgb(v: u32) -> id {
    let c = |shift: u32| f64::from((v >> shift) & CHANNEL) / f64::from(CHANNEL);
    msg_send![class!(NSColor),colorWithSRGBRed:c(16) green:c(8) blue:c(0) alpha:1f64]
}
unsafe fn saved_color() -> id {
    rgb(saved(HEX).and_then(|v| parse(&v)).unwrap_or(ORANGE))
}
pub(crate) unsafe fn load() {
    let color = if saved(MODE).as_deref() == Some(FIXED) {
        msg_send![saved_color(), retain]
    } else {
        nil
    };
    let old = COLOR.replace(color);
    if old != nil {
        let _: () = msg_send![old, release];
    }
    let v: id = msg_send![defaults(),objectForKey:ns(GLOW)];
    GLOW_ON.set(
        v == nil || {
            let yes: BOOL = msg_send![v, boolValue];
            yes == YES
        },
    );
}
pub(crate) fn effective(art: id) -> id {
    let c = COLOR.get();
    if c == nil {
        art
    } else {
        c
    }
}
pub(crate) fn glow() -> bool {
    GLOW_ON.get()
}
unsafe fn save(key: &str, value: &str) {
    let _: () = msg_send![defaults(),setObject:ns(value) forKey:ns(key)];
}
unsafe fn update() {
    load();
    let [mode, well, glow] = CONTROLS.get();
    if mode != nil {
        let fixed = COLOR.get() != nil;
        let _: () = msg_send![mode,selectItemAtIndex:fixed as isize];
        let _: () = msg_send![well,setHidden:if fixed{NO}else{YES}];
        let _: () = msg_send![well,setColor:saved_color()];
        let _: () = msg_send![glow,setState:GLOW_ON.get() as isize];
    }
    wings::choices::refresh();
    tabs::refresh_accent();
}
extern "C" fn choose(_: &Object, _: Sel, sender: id) {
    unsafe {
        let i: isize = msg_send![sender, indexOfSelectedItem];
        save(MODE, if i == 0 { ART } else { FIXED });
        update();
    }
}
extern "C" fn color(_: &Object, _: Sel, sender: id) {
    unsafe {
        let c: id = msg_send![sender, color];
        let space: id = msg_send![class!(NSColorSpace), sRGBColorSpace];
        let c: id = msg_send![c,colorUsingColorSpace:space];
        if c == nil {
            return;
        }
        let r: f64 = msg_send![c, redComponent];
        let g: f64 = msg_send![c, greenComponent];
        let b: f64 = msg_send![c, blueComponent];
        let digit = |v: f64| (v.clamp(0., 1.) * f64::from(CHANNEL)).round() as u8;
        save(
            HEX,
            &format!("#{:02X}{:02X}{:02X}", digit(r), digit(g), digit(b)),
        );
        update();
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let on: isize = msg_send![sender, state];
        let _: () = msg_send![defaults(),setBool:on!=0 forKey:ns(GLOW)];
        update();
    }
}
extern "C" fn reset(_: &Object, _: Sel, _: id) {
    unsafe {
        for key in [MODE, HEX, GLOW] {
            let _: () = msg_send![defaults(),removeObjectForKey:ns(key)];
        }
        update();
    }
}
unsafe fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
extern "C" fn open(_: &Object, _: Sel, _: id) {
    unsafe {
        let old = WINDOW.get();
        if old != nil {
            let _: () = msg_send![old,makeKeyAndOrderFront:nil];
            return;
        }
        let window: id = msg_send![class!(NSPanel), alloc];
        let window: id = msg_send![window,initWithContentRect:rect(0.,0.,DIALOG_WIDTH,DIALOG_HEIGHT) styleMask:3usize backing:2usize defer:NO];
        let _: () = msg_send![window,setReleasedWhenClosed:NO];
        let _: () = msg_send![window,setTitle:language::localized("Màu nhạc","Music colors")];
        let view: id = msg_send![window, contentView];
        let target = TARGET.get();
        let title: id = msg_send![class!(NSTextField),labelWithString:language::localized("Màu nhấn","Accent color")];
        let mode: id = msg_send![class!(NSPopUpButton), alloc];
        let mode: id = msg_send![mode,initWithFrame:rect(0.,0.,0.,0.) pullsDown:NO];
        for label in [
            language::localized("Theo ảnh bìa", "From album art"),
            language::localized("Cố định", "Fixed"),
        ] {
            let _: () = msg_send![mode,addItemWithTitle:label];
        }
        let well: id = msg_send![class!(NSColorWell), new];
        let glow: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Quầng sáng khi phát nhạc","Ambient glow during playback") target:target action:sel!(toggleGlow:)];
        let reset: id = msg_send![class!(NSButton),buttonWithTitle:language::localized("Mặc định","Reset") target:target action:sel!(resetAccent:)];
        for (w, f) in [
            (title, rect(PAD, 80., 100., ROW)),
            (mode, rect(135., 77., 190., ROW)),
            (
                well,
                rect(DIALOG_WIDTH - PAD - WELL_WIDTH, 77., WELL_WIDTH, ROW),
            ),
            (glow, rect(PAD, 29., 265., ROW)),
            (reset, rect(305., 25., 95., ROW)),
        ] {
            let _: () = msg_send![w,setFrame:f];
            let _: () = msg_send![view,addSubview:w];
        }
        let _: () = msg_send![mode,setTarget:target];
        let _: () = msg_send![mode,setAction:sel!(chooseAccent:)];
        let _: () = msg_send![well,setTarget:target];
        let _: () = msg_send![well,setAction:sel!(pickAccent:)];
        let _: () = msg_send![mode, release];
        let _: () = msg_send![well, release];
        CONTROLS.set([mode, well, glow]);
        WINDOW.set(window);
        update();
        let _: () = msg_send![window, center];
        let _: () = msg_send![window,makeKeyAndOrderFront:nil];
    }
}
pub(crate) unsafe fn refresh_language() {
    let panel = WINDOW.replace(nil);
    if panel == nil {
        return;
    }
    let visible: BOOL = msg_send![panel, isVisible];
    let _: () = msg_send![panel, close];
    let _: () = msg_send![panel, release];
    CONTROLS.set([nil; 3]);
    if visible == YES {
        open(&*TARGET.get(), sel!(musicColors:), nil);
    }
}
pub(crate) unsafe fn settings(root: id, frame: NSRect) {
    if TARGET.get() == nil {
        let mut c = ClassDecl::new("NotchMusicColors", class!(NSObject)).unwrap();
        for (s, f) in [
            (sel!(musicColors:), open as extern "C" fn(&Object, Sel, id)),
            (sel!(chooseAccent:), choose),
            (sel!(pickAccent:), color),
            (sel!(toggleGlow:), toggle),
            (sel!(resetAccent:), reset),
        ] {
            c.add_method(s, f);
        }
        TARGET.set(msg_send![c.register(), new]);
    }
    let b: id = msg_send![class!(NSButton),buttonWithTitle:language::localized("Màu nhạc…","Music colors…") target:TARGET.get() action:sel!(musicColors:)];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}
extern "C" fn draw_progress(cell: &Object, _: Sel, frame: NSRect, _: BOOL) {
    unsafe {
        const THICKNESS: f64 = 3.;
        let w = frame.size.width;
        if w <= 0. {
            return;
        }
        let value: f64 = msg_send![cell, doubleValue];
        let min: f64 = msg_send![cell, minValue];
        let max: f64 = msg_send![cell, maxValue];
        let fraction = if max > min {
            ((value - min) / (max - min)).clamp(0., 1.)
        } else {
            0.
        };
        let view: id = msg_send![cell, controlView];
        if view == nil {
            return;
        }
        let fill: id = msg_send![view, trackFillColor];
        let track: id = msg_send![class!(NSColor),colorWithWhite:1f64 alpha:0.23f64];
        let y = frame.origin.y + (frame.size.height - THICKNESS) / 2.;
        for (length, color) in [(w, track), (w * fraction, fill)] {
            if color == nil || length <= 0. {
                continue;
            }
            let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:rect(frame.origin.x,y,length,THICKNESS) xRadius:THICKNESS/2. yRadius:THICKNESS/2.];
            let _: () = msg_send![color, setFill];
            let _: () = msg_send![path, fill];
        }
    }
}
pub(crate) unsafe fn seek_slider(target: id, action: Sel) -> id {
    let cls = Class::get("NotchMusicProgressCell").unwrap_or_else(|| {
        let mut decl = ClassDecl::new("NotchMusicProgressCell", class!(NSSliderCell)).unwrap();
        decl.add_method(
            sel!(drawBarInside:flipped:),
            draw_progress as extern "C" fn(&Object, Sel, NSRect, BOOL),
        );
        decl.register()
    });
    let slider: id = msg_send![class!(NSSlider), new];
    let cell: id = msg_send![cls, new];
    let _: () = msg_send![slider,setCell:cell];
    let _: () = msg_send![cell, release];
    let _: () = msg_send![slider,setMinValue:0f64];
    let _: () = msg_send![slider,setMaxValue:1f64];
    let _: () = msg_send![slider,setTarget:target];
    let _: () = msg_send![slider,setAction:action];
    msg_send![slider, autorelease]
}
#[test]
fn color_roundtrips_six_digit_rgb() {
    assert_eq!(parse("#FF8a3D"), Some(ORANGE));
    assert_eq!(parse("0055AA"), Some(0x55aa));
    assert_eq!(parse("0000zz"), None);
    assert_eq!(parse("FFFFFF00"), None);
}

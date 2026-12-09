pub(crate) mod choices;
use super::*;
use choices::Item;
use cocoa::base::BOOL;
use std::cell::{Cell, OnceCell};

const CLOCK_FONT_SIZE: f64 = 12.;
const CLOCK_FONT_WEIGHT: f64 = 0.3;
const CLOCK_LINE_HEIGHT: f64 = 18.;
const ART_INSET: f64 = 12.;
const ART_CORNER: f64 = 6.;
const BAR_WIDTH: f64 = 2.;
const BAR_GAP: f64 = 1.5;
const BAR_HEIGHT: f64 = 9.;
const PERIODS: [f64; 4] = [2.6, 3.1, 2.8, 3.4];
const LEVELS: [[f64; 7]; 4] = [
    [0.35, 0.8, 0.5, 0.95, 0.4, 0.7, 0.35],
    [0.6, 0.35, 0.9, 0.55, 0.75, 0.4, 0.6],
    [0.45, 0.95, 0.6, 0.4, 0.85, 0.5, 0.45],
    [0.7, 0.45, 0.75, 0.95, 0.5, 0.35, 0.7],
];
const HALO_DEPTH: f64 = 9.;
const HALO_ALPHA: f64 = 0.7;
const BELOW: isize = -1;
const SOURCE_OVER: usize = 2;
const SAMPLE: usize = 8;
const EIGHT_BITS: usize = 8;
const RGBA: usize = 4;
const MIN_BRIGHTNESS: f64 = 0.85;
const GRAY_LIMIT: f64 = 0.12;
const SATURATION_GAIN: f64 = 1.4;
const SATURATION_RANGE: (f64, f64) = (0.45, 0.85);
const MOTION: &str = "musicWings";
pub(crate) struct Wings {
    view: id,
    panel: id,
    sides: [Side; 2],
    pub(crate) pet: crate::pet::Mascot,
    halo: OnceCell<id>,
    color: Cell<id>,
    cover: Cell<id>,
    has: Cell<bool>,
    playing: Cell<bool>,
}
struct Side {
    art: id,
    note: id,
    bars: [(id, id); 4],
    tape: id,
    reels: [(id, id); 2],
    spinning: Cell<bool>,
    clock: id,
    status_icon: id,
    usage_button: id,
    shown_charge: Cell<Option<u8>>,
    animation: Cell<bool>,
}
thread_local! {static WINGS:OnceCell<Wings>=const{OnceCell::new()};}
unsafe fn text(s: &str) -> id {
    let n = NSString::alloc(nil).init_str(s);
    msg_send![n, autorelease]
}
unsafe fn symbol(name: &str) -> id {
    msg_send![class!(NSImage),imageWithSystemSymbolName:text(name) accessibilityDescription:nil]
}
unsafe fn accent(art: id) -> id {
    let fallback = || msg_send![class!(NSColor), whiteColor];
    if art == nil {
        return fallback();
    }
    let obj: id = msg_send![class!(NSBitmapImageRep), alloc];
    let rep: id = msg_send![obj,initWithBitmapDataPlanes:std::ptr::null_mut::<*mut u8>() pixelsWide:SAMPLE pixelsHigh:SAMPLE bitsPerSample:EIGHT_BITS samplesPerPixel:RGBA hasAlpha:YES isPlanar:NO colorSpaceName:text("NSDeviceRGBColorSpace") bytesPerRow:0usize bitsPerPixel:0usize];
    if rep == nil {
        return fallback();
    }
    let graphics: id = msg_send![class!(NSGraphicsContext),graphicsContextWithBitmapImageRep:rep];
    let _: () = msg_send![class!(NSGraphicsContext), saveGraphicsState];
    let _: () = msg_send![class!(NSGraphicsContext),setCurrentContext:graphics];
    let unit = rect(0., 0., SAMPLE as f64, SAMPLE as f64);
    let _: () = msg_send![art,drawInRect:unit fromRect:rect(0.,0.,0.,0.) operation:SOURCE_OVER fraction:1f64];
    let _: () = msg_send![class!(NSGraphicsContext), restoreGraphicsState];
    let mut sum = [0.; 3];
    for x in 0..SAMPLE {
        for y in 0..SAMPLE {
            let pixel: id = msg_send![rep,colorAtX:x as isize y:y as isize];
            if pixel != nil {
                let r: f64 = msg_send![pixel, redComponent];
                let g: f64 = msg_send![pixel, greenComponent];
                let b: f64 = msg_send![pixel, blueComponent];
                let a: f64 = msg_send![pixel, alphaComponent];
                sum[0] += r * a;
                sum[1] += g * a;
                sum[2] += b * a;
            }
        }
    }
    let [r, g, b] = sum.map(|c| c / (SAMPLE * SAMPLE) as f64);
    let sample: id = msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64];
    let hue: f64 = msg_send![sample, hueComponent];
    let sat: f64 = msg_send![sample, saturationComponent];
    let bright: f64 = msg_send![sample, brightnessComponent];
    let color = if sat < GRAY_LIMIT {
        fallback()
    } else {
        msg_send![class!(NSColor),colorWithCalibratedHue:hue saturation:(sat*SATURATION_GAIN).clamp(SATURATION_RANGE.0,SATURATION_RANGE.1) brightness:bright.max(MIN_BRIGHTNESS) alpha:1f64]
    };
    let _: () = msg_send![rep, release];
    color
}
pub(crate) unsafe fn music_color() -> id {
    WINGS.with(|slot| {
        crate::music_accent::effective(
            slot.get()
                .map_or_else(|| msg_send![class!(NSColor), whiteColor], |w| w.color.get()),
        )
    })
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
pub fn width(h: f64, focus: bool) -> f64 {
    let has = WINGS.with(|v| v.get().is_some_and(|w| w.has.get()));
    choices::content(has, focus)
        .into_iter()
        .map(|i| choices::width(i, h))
        .fold(0., f64::max)
}
pub(crate) fn focus_x(width: f64) -> f64 {
    let has = WINGS.with(|v| v.get().is_some_and(|w| w.has.get()));
    if choices::content(has, true)[0] == Item::Focus {
        SHOULDERS_WIDTH
    } else {
        width - WING_WIDTH
    }
}

pub unsafe fn install(view: id, panel: id) {
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:view selector:sel!(wingOptionsChanged:) name:text("NSProcessInfoPowerStateDidChangeNotification") object:nil];
    for name in [
        "NSWindowDidMoveNotification",
        "NSWindowDidResizeNotification",
    ] {
        let _: () = msg_send![center,addObserver:view selector:sel!(wingPanelMoved:) name:text(name) object:panel];
    }
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let center: id = msg_send![ws, notificationCenter];
    let _: () = msg_send![center,addObserver:view selector:sel!(wingOptionsChanged:) name:text("NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification") object:nil];
    WINGS.with(|w| {
        let _ = w.set(make(view, panel));
    });
}
pub(crate) unsafe fn make(view: id, panel: id) -> Wings {
    Wings {
        view,
        panel,
        sides: std::array::from_fn(|_| make_side(view)),
        pet: crate::pet::Mascot::new(view),
        halo: OnceCell::new(),
        color: Cell::new(msg_send![accent(nil), retain]),
        cover: Cell::new(nil),
        has: Cell::new(false),
        playing: Cell::new(false),
    }
}
unsafe fn make_side(view: id) -> Side {
    let image = || {
        let a: id = msg_send![class!(NSImageView), new];
        let _: () = msg_send![a,setWantsLayer:YES];
        let _: () = msg_send![a,setHidden:YES];
        let _: () = msg_send![view,addSubview:a];
        let _: () = msg_send![a, release];
        a
    };
    let tape = image();
    let _: () = msg_send![tape,setImage:media::cassette::wing_tape()];
    let hub = media::cassette::hub_image();
    let part = || {
        let host = image();
        let backing: id = msg_send![host, layer];
        let layer: id = msg_send![class!(CALayer), layer];
        let _: () = msg_send![backing,addSublayer:layer];
        (host, layer)
    };
    let reels = [part(), part()];
    for (_, layer) in reels {
        let _: () = msg_send![layer,setFrame:rect(0.,0.,REEL_SIZE,REEL_SIZE)];
        let _: () = msg_send![layer,setContents:hub];
    }
    let art = image();
    let _: () = msg_send![art,setImage:symbol("music.note.list")];
    let note = image();
    let _: () = msg_send![note,setImage:symbol("music.note")];
    let layer: id = msg_send![art, layer];
    let _: () = msg_send![layer,setCornerRadius:ART_CORNER];
    let _: () = msg_send![layer,setMasksToBounds:YES];
    let bars = PERIODS.map(|_| part());
    let clock: id = msg_send![class!(NSTextField),labelWithString:text("")];
    let font: id = msg_send![class!(NSFont),monospacedDigitSystemFontOfSize:CLOCK_FONT_SIZE weight:CLOCK_FONT_WEIGHT];
    let _: () = msg_send![clock,setFont:font];
    let _: () = msg_send![clock,setAlignment:1isize];
    let _: () = msg_send![clock,setHidden:YES];
    let _: () = msg_send![view,addSubview:clock];
    Side {
        art,
        note,
        bars,
        tape,
        reels,
        clock,
        status_icon: image(),
        usage_button: crate::usage::popover::wing_button(view),
        shown_charge: Cell::new(None),
        spinning: Cell::new(false),
        animation: Cell::new(false),
    }
}
pub extern "C" fn options_changed(view: &Object, _: Sel, _: id) {
    unsafe {
        if tabs::is_collapsed() {
            resize(view, false);
        } else {
            display::slots::refresh();
        }
    }
}
pub(crate) fn with_pets(f: impl Fn(&crate::pet::Mascot)) {
    WINGS.with(|w| { if let Some(w) = w.get() { f(&w.pet); } });
    display::slots::with_pets(f);
}
pub unsafe fn track(has: bool, playing: bool, art: id) {
    crate::desktop_pet::music(playing);
    WINGS.with(|v| {
        let Some(w) = v.get() else { return };
        let same = w.has.get() == has && w.playing.get() == playing && w.cover.get() == art;
        if same {
            return;
        }
        w.has.set(has);
        w.playing.set(playing);
        if w.cover.get() != art {
            w.cover.set(art);
            let color: id = msg_send![accent(art), retain];
            let old = w.color.replace(color);
            if old != nil {
                let _: () = msg_send![old, release];
            }
            let img = if art == nil {
                symbol("music.note.list")
            } else {
                art
            };
            for side in &w.sides {
                let _: () = msg_send![side.art,setImage:img];
            }
        }
        if tabs::is_collapsed() {
            resize(&*w.view, false);
        } else {
            let frame: NSRect = msg_send![w.panel, frame];
            let screen: id = msg_send![w.panel, screen];
            if screen != nil {
                position(w, frame, collapsed(screen).height, true, false);
            }
            display::slots::refresh();
        }
    })
}
unsafe fn motion(layer: id, index: usize, on: bool) {
    let name = text(MOTION);
    let _: () = msg_send![layer,removeAnimationForKey:name];
    if !on {
        return;
    }
    let anim: id =
        msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:text("transform.scale.y")];
    let values: id = msg_send![class!(NSMutableArray), array];
    for level in LEVELS[index] {
        let n: id = msg_send![class!(NSNumber),numberWithDouble:level];
        let _: () = msg_send![values,addObject:n];
    }
    let _: () = msg_send![anim,setValues:values];
    let _: () = msg_send![anim,setCalculationMode:text("cubic")];
    let _: () = msg_send![anim,setDuration:PERIODS[index]];
    let _: () = msg_send![anim,setRepeatCount:f32::INFINITY];
    let _: () = msg_send![layer,addAnimation:anim forKey:name];
}
unsafe fn halo(w: &Wings, target: NSRect, enabled: bool) {
    if !enabled {
        if let Some(p) = w.halo.get() {
            let parent: id = msg_send![*p, parentWindow];
            if parent != nil {
                let _: () = msg_send![parent,removeChildWindow:*p];
                let _: () = msg_send![*p,orderOut:nil];
            }
        }
        return;
    }
    let p = *w.halo.get_or_init(|| {
        let a: id = msg_send![class!(NSPanel), alloc];
        let p: id =
            msg_send![a,initWithContentRect:target styleMask:BORDERLESS backing:BUFFERED defer:NO];
        let clear: id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![p,setOpaque:NO];
        let _: () = msg_send![p,setBackgroundColor:clear];
        let _: () = msg_send![p,setHasShadow:NO];
        let _: () = msg_send![p,setIgnoresMouseEvents:YES];
        let _: () = msg_send![p,setHidesOnDeactivate:NO];
        let _: () = msg_send![p,setCollectionBehavior:ALL_SPACES_FULLSCREEN_AUXILIARY];
        let content: id = msg_send![p, contentView];
        let _: () = msg_send![content,setWantsLayer:YES];
        p
    });
    let parent: id = msg_send![p, parentWindow];
    if parent == nil {
        let _: () = msg_send![w.panel,addChildWindow:p ordered:BELOW];
    }
    align_halo(w, p);
    let inset = SHOULDERS_WIDTH;
    let content: id = msg_send![p, contentView];
    let layer: id = msg_send![content, layer];
    let base: id = msg_send![crate::music_accent::effective(w.color.get()), CGColor];
    let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:rect(HALO_DEPTH,HALO_DEPTH,target.size.width-2.*inset,target.size.height) xRadius:ART_CORNER yRadius:ART_CORNER];
    let shape: *const std::ffi::c_void = msg_send![path, CGPath];
    let _: () = msg_send![layer,setShadowPath:shape];
    let _: () = msg_send![layer,setShadowColor:base];
    let _: () = msg_send![layer,setShadowOpacity:HALO_ALPHA as f32];
    let _: () = msg_send![layer,setShadowRadius:HALO_DEPTH];
    let _: () = msg_send![layer,setShadowOffset:NSSize::new(0.,0.)];
    let _: () = msg_send![layer,setMasksToBounds:NO];
}
unsafe fn align_halo(w: &Wings, halo: id) {
    let actual: NSRect = msg_send![w.panel, frame];
    let inset = SHOULDERS_WIDTH - HALO_DEPTH;
    let f = rect(
        actual.origin.x + inset,
        actual.origin.y - HALO_DEPTH,
        actual.size.width - 2. * inset,
        actual.size.height + HALO_DEPTH,
    );
    let _: () = msg_send![halo,setFrame:f display:YES];
}
pub extern "C" fn moved(_: &Object, _: Sel, _: id) {
    unsafe {
        crate::actions::moved();
        WINGS.with(|cell| {
            if let Some(w) = cell.get() {
                if let Some(p) = w.halo.get() {
                    let parent: id = msg_send![*p, parentWindow];
                    if parent != nil {
                        align_halo(w, *p);
                    }
                }
            }
        });
    }
}
const REEL_SIZE: f64 = 13.;
const REEL_GAP: f64 = 3.;
const REEL_PERIOD: f64 = 2.4;
unsafe fn cassettes(w: &Side, right: f64, height: f64, visible: bool, animate: bool) {
    let changed = w.spinning.replace(animate) != animate;
    for (index, (reel, layer)) in w.reels.iter().copied().enumerate() {
        let x = right
            + (height - 2. * REEL_SIZE - REEL_GAP) / 2.
            + index as f64 * (REEL_SIZE + REEL_GAP);
        let _: () = msg_send![reel,setFrame:rect(x,(height-REEL_SIZE)/2.,REEL_SIZE,REEL_SIZE)];
        let _: () = msg_send![reel,setHidden:if visible{NO}else{YES}];
        if !changed {
            continue;
        }

        let key = text(MOTION);
        let _: () = msg_send![layer,removeAnimationForKey:key];
        if animate {
            let anim: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:text("transform.rotation.z")];
            let start: id = msg_send![class!(NSNumber),numberWithDouble:0f64];
            let end: id = msg_send![class!(NSNumber),numberWithDouble:-std::f64::consts::TAU];
            let _: () = msg_send![anim,setFromValue:start];
            let _: () = msg_send![anim,setToValue:end];
            let _: () = msg_send![anim,setDuration:REEL_PERIOD];
            let _: () = msg_send![anim,setRepeatCount:f32::INFINITY];
            let _: () = msg_send![layer,addAnimation:anim forKey:key];
        }
    }
}
const POWER_ICON_WIDTH: f64 = 18.;
const POWER_ICON_HEIGHT: f64 = 14.;
const LOW_BATTERY: u8 = 20;
const MEETING_COLOR: [f64; 3] = [0.45, 0.75, 1.];
const CHARGING_COLOR: [f64; 3] = [0.30, 0.85, 0.40];
const LOW_COLOR: [f64; 3] = [1., 0.35, 0.30];
unsafe fn power_color([r, g, b]: [f64; 3]) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64]
}
unsafe fn label_color() -> id {
    msg_send![class!(NSColor), labelColor]
}
unsafe fn battery_image(percent: u8) -> id {
    const BODY_WIDTH: f64 = 15.;
    const BODY_HEIGHT: f64 = 8.;
    const CORNER: f64 = 2.;
    const PADDING: f64 = 1.5;
    let img: id = msg_send![class!(NSImage), alloc];
    let img: id = msg_send![img,initWithSize:NSSize::new(POWER_ICON_WIDTH,BODY_HEIGHT+2.)];
    let _: () = msg_send![img, lockFocus];
    let path = |r: NSRect, radius: f64| -> id {
        msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:r xRadius:radius yRadius:radius]
    };
    let body = path(rect(0.5, 1., BODY_WIDTH, BODY_HEIGHT), CORNER);
    let _: () = msg_send![body, stroke];
    let fill = path(
        rect(
            PADDING,
            1. + PADDING,
            (BODY_WIDTH - 2. * PADDING) * f64::from(percent) / 100.,
            BODY_HEIGHT - 2. * PADDING,
        ),
        1.,
    );
    let _: () = msg_send![fill, fill];
    let nub = path(rect(BODY_WIDTH + 1., 3., 2., 4.), 1.);
    let _: () = msg_send![nub, fill];
    let _: () = msg_send![img, unlockFocus];
    let _: () = msg_send![img,setTemplate:YES];
    msg_send![img, autorelease]
}
unsafe fn charge_status(
    part: &Side,
    item: Item,
    left: f64,
    width: f64,
    height: f64,
    percent: u8,
    charging: bool,
) {
    let green = power_color(CHARGING_COLOR);
    let first = item == Item::InputIcon;
    let (label, image, ink) = if first {
        let title = if charging {
            language::localized("Đang sạc", "Charging")
        } else {
            language::localized("Đã cắm sạc", "Plugged in")
        };
        (title, symbol("bolt.fill"), label_color())
    } else {
        (text(&format!("{percent}%")), battery_image(percent), green)
    };
    const BOLT_WIDTH: f64 = 11.;
    let icon_width = if first { BOLT_WIDTH } else { POWER_ICON_WIDTH };
    let icon_x = if first {
        left
    } else {
        left + width - POWER_ICON_WIDTH
    };
    let text_x = if first { left + icon_width } else { left };
    let _: () = msg_send![part.status_icon,setImage:image];
    let _: () = msg_send![part.status_icon,setContentTintColor:green];
    let _: () = msg_send![part.status_icon,setFrame:rect(icon_x,(height-POWER_ICON_HEIGHT)/2.,icon_width,POWER_ICON_HEIGHT)];
    let _: () = msg_send![part.status_icon,setHidden:NO];
    let _: () = msg_send![part.clock,setStringValue:label];
    let _: () = msg_send![part.clock,setTextColor:ink];
    let _: () = msg_send![part.clock,setFrame:rect(text_x,(height-CLOCK_LINE_HEIGHT)/2.,width-icon_width,CLOCK_LINE_HEIGHT)];
    let _: () = msg_send![part.clock,setHidden:NO];
    part.shown_charge.set(None);
}
unsafe fn hud_status(
    part: &Side,
    item: Item,
    left: f64,
    width: f64,
    height: f64,
    level: crate::hud::Level,
) {
    const GLYPH: f64 = 16.;
    const BAR: f64 = 22.;
    const THICKNESS: f64 = 4.;
    const LABEL: f64 = 30.;
    const GAP: f64 = 5.;
    let t = theme::current();
    let ink = match t {
        theme::Theme::Cassette => power_color([0.94, 0.89, 0.80]),
        theme::Theme::VanGogh => power_color([0.97, 0.906, 0.69]),
        _ => msg_send![class!(NSColor), whiteColor],
    };
    let icon = item == Item::InputIcon;
    let (image, frame) = if icon {
        (
            symbol(level.symbol()),
            rect(left, (height - GLYPH) / 2., GLYPH, GLYPH),
        )
    } else {
        let x = left + width - LABEL - GAP - BAR;
        let image: id = msg_send![class!(NSImage), alloc];
        let image: id = msg_send![image,initWithSize:NSSize::new(BAR,THICKNESS)];
        let _: () = msg_send![image, lockFocus];
        let radius = if t == theme::Theme::Pixel {
            0.
        } else {
            THICKNESS / 2.
        };
        let paint = |color: id, w: f64| {
            let _: () = msg_send![color, setFill];
            let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:rect(0.,0.,w,THICKNESS) xRadius:radius yRadius:radius];
            let _: () = msg_send![path, fill];
        };
        let track = msg_send![ink,colorWithAlphaComponent:0.22f64];
        paint(track, BAR);
        if !level.muted && level.gain > 0. {
            let fill = match t {
                theme::Theme::VanGogh => power_color([1., 0.80, 0.33]),
                theme::Theme::Pixel => power_color([0.62, 0.78, 0.43]),
                _ => ink,
            };
            paint(fill, BAR * level.gain);
        }
        let _: () = msg_send![image, unlockFocus];
        let text = if level.muted {
            language::localized("Tắt", "Off")
        } else {
            text(&format!("{:.0}%", level.gain * 100.))
        };
        let _: () = msg_send![part.clock,setStringValue:text];
        let _: () = msg_send![part.clock,setTextColor:ink];
        let _: () = msg_send![part.clock,setFrame:rect(x+BAR+GAP,(height-CLOCK_LINE_HEIGHT)/2.,LABEL,CLOCK_LINE_HEIGHT)];
        (
            msg_send![image, autorelease],
            rect(x, (height - THICKNESS) / 2., BAR, THICKNESS),
        )
    };
    let _: () = msg_send![part.status_icon,setFrame:frame];
    let _: () = msg_send![part.status_icon,setImage:image];
    let _: () = msg_send![part.status_icon,setContentTintColor:if icon{ink}else{nil}];
    let _: () = msg_send![part.clock,setHidden:if icon{YES}else{NO}];
    let _: () = msg_send![part.status_icon,setHidden:NO];
    part.shown_charge.set(None);
}
unsafe fn status(part: &Side, item: Item, left: f64, width: f64, height: f64) {
    let visible = item == Item::Claude && usage::has_data();
    let _: () = msg_send![part.usage_button,setHidden:if visible{NO}else{YES}];
    if visible {
        let _: () = msg_send![part.usage_button,setFrame:rect(left,0.,width,height)];
    }
    if matches!(item, Item::LiveIcon | Item::LiveValue | Item::LiveBoth) {
        let glyph = if item == Item::LiveValue {
            0.
        } else {
            (height - ART_INSET).max(1.)
        };
        crate::live::wing(
            part.status_icon,
            part.clock,
            glyph,
            item != Item::LiveIcon,
            rect(left, 0., width, height),
        );
        part.shown_charge.set(None);
        return;
    }
    if matches!(item, Item::InputIcon | Item::InputText) {
        let Some(peek) = crate::input_source::peek() else {
            return;
        };
        if let crate::input_source::Peek::Hud(level)=peek {
            hud_status(part,item,left,width,height,level);
            return;
        }
        if let crate::input_source::Peek::Charge { percent, charging } = peek {
            charge_status(part, item, left, width, height, percent, charging);
            return;
        }
        let Some((active, icon, label)) = peek.keyboard() else {
            return;
        };
        const CASSETTE_LABEL: [f64; 3] = [0.94, 0.89, 0.80];
        const VAN_GOGH_CREAM: [f64; 3] = [0.97, 0.906, 0.69];
        let base: id = match theme::current() {
            theme::Theme::Cassette => power_color(CASSETTE_LABEL),
            theme::Theme::VanGogh => power_color(VAN_GOGH_CREAM),
            _ => msg_send![class!(NSColor), whiteColor],
        };
        let tint: id = if active {
            power_color(CHARGING_COLOR)
        } else {
            msg_send![base,colorWithAlphaComponent:0.75f64]
        };
        if item == Item::InputIcon {
            let _: () = msg_send![part.status_icon,setImage:symbol(icon)];
            let _: () = msg_send![part.status_icon,setContentTintColor:tint];
            let _: () = msg_send![part.status_icon,setFrame:rect(left,(height-POWER_ICON_HEIGHT)/2.,width,POWER_ICON_HEIGHT)];
            part.shown_charge.set(None);
        } else {
            let _: () = msg_send![part.clock,setStringValue:text(label)];
            let _: () = msg_send![part.clock,setTextColor:tint];
            let _: () = msg_send![part.clock,setFrame:rect(left,(height-CLOCK_LINE_HEIGHT)/2.,width,CLOCK_LINE_HEIGHT)];
        }
    } else if item == Item::Clock {
        let _: () = msg_send![part.clock,setStringValue:choices::clock_title()];
        let _: () = msg_send![part.clock,setTextColor:label_color()];
        let _: () = msg_send![part.clock,setFrame:rect(left,(height-CLOCK_LINE_HEIGHT)/2.,width,CLOCK_LINE_HEIGHT)];
    } else if item == Item::Chirp {
        if let Some((due,streak))=crate::chirp::summary(){
            let value=if streak>0{format!("{due} 🔥{streak}")}else{due.to_string()};
            let _:()=msg_send![part.clock,setStringValue:text(&value)];
            let _:()=msg_send![part.clock,setTextColor:label_color()];
            let _:()=msg_send![part.clock,setFrame:rect(left+POWER_ICON_WIDTH,(height-CLOCK_LINE_HEIGHT)/2.,width-POWER_ICON_WIDTH,CLOCK_LINE_HEIGHT)];
            let _:()=msg_send![part.status_icon,setImage:crate::chirp::mark(due>0)];
            let _:()=msg_send![part.status_icon,setContentTintColor:nil];part.shown_charge.set(None);
            let _:()=msg_send![part.status_icon,setFrame:rect(left,(height-POWER_ICON_HEIGHT)/2.,POWER_ICON_WIDTH,POWER_ICON_HEIGHT)];
        }
    } else if item == Item::Claude {
        if let Some((pct, bar, used)) = usage::gauge(false) {
            let _: () = msg_send![part.clock,setStringValue:text(&format!("{pct:.0}%"))];
            let _: () = msg_send![part.clock,setTextColor:label_color()];
            let _: () = msg_send![part.clock,setFrame:rect(left+POWER_ICON_WIDTH,(height-CLOCK_LINE_HEIGHT)/2.,width-POWER_ICON_WIDTH,CLOCK_LINE_HEIGHT)];
            let _: () = msg_send![part.status_icon,setImage:usage::gauge_icon(pct,bar,used)];
            let _: () = msg_send![part.status_icon,setContentTintColor:nil];
            part.shown_charge.set(None);
            let _: () = msg_send![part.status_icon,setFrame:rect(left,(height-POWER_ICON_HEIGHT)/2.,POWER_ICON_WIDTH,POWER_ICON_HEIGHT)];
        }
    } else if item == Item::Meeting {
        if let Some(slot) = choices::meeting() {
            let now: f64 = msg_send![class!(NSDate), timeIntervalSinceReferenceDate];
            let tint = if theme::current() == theme::Theme::VanGogh {
                msg_send![class!(NSColor), systemYellowColor]
            } else {
                power_color(MEETING_COLOR)
            };
            let _: () = msg_send![part.clock,setStringValue:calendar::wing::label(slot.start,now)];
            let _: () = msg_send![part.clock,setTextColor:tint];
            let _: () = msg_send![part.clock,setFrame:rect(left+POWER_ICON_WIDTH,(height-CLOCK_LINE_HEIGHT)/2.,width-POWER_ICON_WIDTH,CLOCK_LINE_HEIGHT)];
            let _: () = msg_send![part.status_icon,setImage:symbol(if slot.video{"video.fill"}else{"calendar"})];
            part.shown_charge.set(None);
            let _: () = msg_send![part.status_icon,setContentTintColor:tint];
            let _: () = msg_send![part.status_icon,setFrame:rect(left,(height-POWER_ICON_HEIGHT)/2.,POWER_ICON_WIDTH,POWER_ICON_HEIGHT)];
        }
    } else if item == Item::Coffee {
        part.shown_charge.set(None);
        let _: () = msg_send![part.status_icon,setImage:symbol("cup.and.saucer.fill")];
        let tint = tabs::tool_tint(theme::current(), true);
        let _: () = msg_send![part.status_icon,setContentTintColor:tint];
        let _: () = msg_send![part.status_icon,setFrame:rect(left,(height-POWER_ICON_HEIGHT)/2.,width,POWER_ICON_HEIGHT)];
    } else if item == Item::Battery {
        if let Some((percent, charging)) = choices::battery() {
            let tint: id = if charging {
                power_color(CHARGING_COLOR)
            } else if percent <= LOW_BATTERY {
                power_color(LOW_COLOR)
            } else {
                label_color()
            };
            let _: () = msg_send![part.clock,setTextColor:tint];
            let _: () = msg_send![part.clock,setStringValue:text(&format!("{percent}%"))];
            let _: () = msg_send![part.clock,setFrame:rect(left,(height-CLOCK_LINE_HEIGHT)/2.,width-POWER_ICON_WIDTH,CLOCK_LINE_HEIGHT)];
            if part.shown_charge.replace(Some(percent)) != Some(percent) {
                let _: () = msg_send![part.status_icon,setImage:battery_image(percent)];
            }
            let _: () = msg_send![part.status_icon,setContentTintColor:tint];
            let _: () = msg_send![part.status_icon,setFrame:rect(left+width-POWER_ICON_WIDTH,(height-POWER_ICON_HEIGHT)/2.,POWER_ICON_WIDTH,POWER_ICON_HEIGHT)];
        }
    }
    let _: () = msg_send![part.clock,setHidden:if matches!(item,Item::InputText|Item::Clock|Item::Battery|Item::Meeting|Item::Claude|Item::Chirp){NO}else{YES}];
    let _: () = msg_send![part.status_icon,setHidden:if matches!(item,Item::InputIcon|Item::Coffee|Item::Battery|Item::Meeting|Item::Claude|Item::Chirp){NO}else{YES}];
}
unsafe fn position(w: &Wings, target: NSRect, height: f64, open: bool, focus: bool) {
    let items = if open {
        [Item::None; 2]
    } else {
        choices::content(w.has.get(), focus)
    };
    choices::clock(
        w.panel,
        items.contains(&Item::Clock) || (!open && choices::watches_meetings()),
    );
    let playing = w.playing.get();
    let theme = theme::current();
    let cassette = theme == theme::Theme::Cassette;
    let painted = theme == theme::Theme::VanGogh;
    let proc: id = msg_send![class!(NSProcessInfo), processInfo];
    let low: BOOL = msg_send![proc, isLowPowerModeEnabled];
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let reduced: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
    let allowed = reduced == NO && low == NO;
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    let expanded = target.size.height > height;
    w.pet.render(
        w.view,
        target,
        height,
        open && !expanded,
        playing,
        reduced == YES,
    );
    for (i, (part, item)) in w.sides.iter().zip(items).enumerate() {
        let width = choices::width(item, height);
        let left = if i == 0 {
            SHOULDERS_WIDTH
        } else {
            target.size.width - SHOULDERS_WIDTH - width - crate::pet::width(height)
        };
        let right = left;
        let bars = item == Item::Bars && playing && !cassette;
        let side = (height - ART_INSET).max(1.);
        status(part, item, left, width, height);
        let art = rect(left, (height - side) / 2., side, side);
        let _: () = msg_send![part.art,setFrame:art];
        let _: () = msg_send![part.art,setHidden:if item==Item::Art&&!cassette{NO}else{YES}];
        let tape_width = height - 8.;
        let tape_height = tape_width * (2. / 3.);
        let _: () =
            msg_send![part.tape,setFrame:rect(left,(height-tape_height)/2.,tape_width,tape_height)];
        let _: () = msg_send![part.tape,setHidden:if item==Item::Art&&cassette{NO}else{YES}];
        let _: () = msg_send![part.note,setFrame:rect(right,0.,height,height)];
        let _: () =
            msg_send![part.note,setHidden:if item==Item::Bars&&!playing&&!cassette{NO}else{YES}];
        let animate = bars && allowed;
        let changed = part.animation.replace(animate) != animate;
        let color: id = if painted {
            msg_send![class!(NSColor), systemYellowColor]
        } else {
            crate::music_accent::effective(w.color.get())
        };
        let tint: id = msg_send![color, CGColor];
        let art_layer: id = msg_send![part.art, layer];
        let _: () = msg_send![part.note,setContentTintColor:color];
        let _: () = msg_send![art_layer,setBorderColor:tint];
        let _: () = msg_send![art_layer,setBorderWidth:if painted{1.6f64}else{0.}];
        let radius = if theme == theme::Theme::Pixel {
            0.
        } else {
            BAR_WIDTH / 2.
        };
        for (index, (bar, layer)) in part.bars.iter().copied().enumerate() {
            let offset = (height - (BAR_WIDTH * 4. + BAR_GAP * 3.)) / 2.;
            let h = if animate {
                BAR_HEIGHT
            } else {
                BAR_HEIGHT * LEVELS[index][0]
            };
            let x = right + offset + index as f64 * (BAR_WIDTH + BAR_GAP);
            let _: () = msg_send![bar,setFrame:rect(x,(height-h)/2.,BAR_WIDTH,h)];
            let _: () = msg_send![layer,setBounds:rect(0.,0.,BAR_WIDTH,h)];
            let _: () = msg_send![layer,setPosition:NSPoint::new(BAR_WIDTH/2.,h/2.)];
            let _: () = msg_send![layer,setBackgroundColor:tint];
            let _: () = msg_send![layer,setCornerRadius:radius];
            let _: () = msg_send![bar,setHidden:if bars{NO}else{YES}];
            if changed {
                motion(layer, index, animate);
            }
        }
        let reels = item == Item::Bars && cassette;
        cassettes(part, right, height, reels, reels && playing && allowed);
    }
    halo(
        w,
        target,
        crate::music_accent::glow()
            && !open
            && !expanded
            && playing
            && w.cover.get() != nil
            && low == NO,
    );
    let _: () = msg_send![class!(CATransaction), commit];
}
pub unsafe fn layout(target: NSRect, height: f64, open: bool, focus: bool) {
    WINGS.with(|v| {
        if let Some(w) = v.get() {
            position(w, target, height, open, focus);
        }
    });
}

pub(crate) unsafe fn replica(w: &Wings, frame: NSRect, height: f64, minimal: bool, focus: bool) {
    WINGS.with(|v| {
        let Some(main) = v.get() else { return };
        w.has.set(main.has.get());
        w.playing.set(main.playing.get());
        let image: id = msg_send![main.sides[0].art, image];
        for part in &w.sides {
            let _: () = msg_send![part.art,setImage:image];
        }
        w.cover.set(main.cover.get());
        let c = main.color.get();
        if w.color.get() != c {
            let keep: id = msg_send![c, retain];
            let old = w.color.replace(keep);
            let _: () = msg_send![old, release];
        }
        position(w, frame, height, minimal, focus);
    })
}
pub(crate) unsafe fn remove(w: &Wings) {
    choices::clock(w.panel, false);
    if let Some(p) = w.halo.get() {
        let parent: id = msg_send![*p, parentWindow];
        if parent != nil {
            let _: () = msg_send![parent,removeChildWindow:*p];
        }
        let _: () = msg_send![*p,orderOut:nil];
        let _: () = msg_send![*p, release];
    }
    let _: () = msg_send![w.color.get(), release];
}

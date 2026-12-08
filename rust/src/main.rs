#![allow(deprecated, unexpected_cfgs)]
use cocoa::appkit::{NSApp, NSApplication, NSApplicationActivationPolicyAccessory, NSScreen};
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::process::Command;

const FALLBACK_WIDTH: f64 = 190.;
const FALLBACK_HEIGHT: f64 = 24.;
const SHOULDERS_WIDTH: f64 = 12.;
const EXPANDED_WIDTH: f64 = 620.;
const BODY_HEIGHT: f64 = 154.;

unsafe fn collapsed(screen: id) -> NSSize {
    let bounds = screen.frame();
    let left: NSRect = msg_send![screen, auxiliaryTopLeftArea];
    let right: NSRect = msg_send![screen, auxiliaryTopRightArea];
    let visible: NSRect = msg_send![screen, visibleFrame];
    let menu_height = bounds.origin.y + bounds.size.height - visible.origin.y - visible.size.height;
    if left.size.height > 0. && right.size.height > 0. {
        NSSize::new(
            bounds.size.width - left.size.width - right.size.width + SHOULDERS_WIDTH,
            left.size.height,
        )
    } else {
        NSSize::new(
            FALLBACK_WIDTH + SHOULDERS_WIDTH,
            if menu_height > 0. {
                menu_height
            } else {
                FALLBACK_HEIGHT
            },
        )
    }
}

const BORDERLESS: usize = 0;
const BUFFERED: usize = 2;
const ABOVE_MENU: isize = 25;
const TRACK_ENTER_EXIT_ALWAYS_VISIBLE: usize = 0x01 | 0x80 | 0x200;
const ALL_SPACES_FULLSCREEN_AUXILIARY: usize = 1 | (1 << 8);
const PLAYER_SCRIPT: &str = r#"if application "Spotify" is running then
tell application "Spotify" to playpause
else if application "Music" is running then
tell application "Music" to playpause
end if"#;

fn frame(screen: NSRect, size: NSSize) -> NSRect {
    NSRect::new(
        NSPoint::new(
            screen.origin.x + (screen.size.width - size.width) / 2.,
            screen.origin.y + screen.size.height - size.height,
        ),
        size,
    )
}

extern "C" fn playback(_: &Object, _: Sel, _: id) {
    std::thread::spawn(|| {
        match Command::new("/usr/bin/osascript")
            .args(["-e", PLAYER_SCRIPT])
            .status()
        {
            Ok(status) if status.success() => (),
            result => eprintln!("Playback command failed: {result:?}"),
        }
    });
}

unsafe fn resize(view: &Object, expanded: bool) {
    let panel: id = msg_send![view, window];
    let screen: id = msg_send![panel, screen];
    if screen != nil {
        let closed = collapsed(screen);
        let size = if expanded {
            NSSize::new(EXPANDED_WIDTH, closed.height + BODY_HEIGHT)
        } else {
            closed
        };
        let children: id = msg_send![view, subviews];
        let button: id = msg_send![children, firstObject];
        let hidden = if expanded { NO } else { YES };
        let _: () = msg_send![button, setHidden:hidden];
        let bounds: NSRect = msg_send![screen, frame];
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduce_motion: cocoa::base::BOOL =
            msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        let panel: id = if reduce_motion == YES {
            panel
        } else {
            msg_send![panel, animator]
        };
        let _: () = msg_send![panel, setFrame:frame(bounds, size) display:YES];
    }
}

extern "C" fn entered(view: &Object, _: Sel, _: id) {
    unsafe { resize(view, true) }
}
extern "C" fn exited(view: &Object, _: Sel, _: id) {
    unsafe {
        let panel: id = msg_send![view, window];
        let bounds: NSRect = msg_send![panel, frame];
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        if !(bounds.origin.x..bounds.origin.x + bounds.size.width).contains(&mouse.x)
            || !(bounds.origin.y..=bounds.origin.y + bounds.size.height).contains(&mouse.y)
        {
            resize(view, false);
        }
    }
}

extern "C" fn draw_notch(view: &Object, _: Sel, _: NSRect) {
    const CLOSED_RADII: (f64, f64) = (6., 10.);
    const OPEN_RADII: (f64, f64) = (14., 24.);
    unsafe {
        let bounds: NSRect = msg_send![view, bounds];
        let (w, h) = (bounds.size.width, bounds.size.height);
        let panel: id = msg_send![view, window];
        let screen: id = msg_send![panel, screen];
        let progress = if screen == nil {
            0.
        } else {
            ((h - collapsed(screen).height) / BODY_HEIGHT).clamp(0., 1.)
        };
        let top = CLOSED_RADII.0 + progress * (OPEN_RADII.0 - CLOSED_RADII.0);
        let bottom = CLOSED_RADII.1 + progress * (OPEN_RADII.1 - CLOSED_RADII.1);
        let path: id = msg_send![class!(NSBezierPath), bezierPath];
        let point = NSPoint::new;
        let _: () = msg_send![path, moveToPoint:point(0., h)];
        let _: () = msg_send![path, curveToPoint:point(top,h-top) controlPoint:point(top,h)];
        let _: () = msg_send![path, lineToPoint:point(top,bottom)];
        let _: () = msg_send![path, curveToPoint:point(top+bottom,0.) controlPoint:point(top,0.)];
        let _: () = msg_send![path, lineToPoint:point(w-top-bottom,0.)];
        let _: () = msg_send![path, curveToPoint:point(w-top,bottom) controlPoint:point(w-top,0.)];
        let _: () = msg_send![path, lineToPoint:point(w-top,h-top)];
        let _: () = msg_send![path, curveToPoint:point(w,h) controlPoint:point(w-top,h)];
        let _: () = msg_send![path, closePath];
        let black: id = msg_send![class!(NSColor), blackColor];
        let _: () = msg_send![black, setFill];
        let _: () = msg_send![path, fill];
    }
}

fn main() {
    unsafe {
        let _pool = NSAutoreleasePool::new(nil);
        let app = NSApp();
        app.setActivationPolicy_(NSApplicationActivationPolicyAccessory);
        let mut view_class = ClassDecl::new("RoostMusicView", class!(NSView)).unwrap();
        for (selector, handler) in [
            (
                sel!(mouseEntered:),
                entered as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(mouseExited:), exited),
            (sel!(playback:), playback),
        ] {
            view_class.add_method(selector, handler);
        }
        view_class.add_method(
            sel!(drawRect:),
            draw_notch as extern "C" fn(&Object, Sel, NSRect),
        );
        let view_type: &Class = view_class.register();
        let screen = NSScreen::mainScreen(nil);
        if screen == nil {
            return;
        }
        let closed = collapsed(screen);
        let bounds = frame(screen.frame(), closed);
        let panel: id = msg_send![class!(NSPanel), alloc];
        let panel: id = msg_send![panel, initWithContentRect:bounds styleMask:BORDERLESS backing:BUFFERED defer:NO];
        let view: id = msg_send![view_type, alloc];
        let view: id = msg_send![view, initWithFrame:NSRect::new(NSPoint::new(0.,0.), closed)];
        let _: () = msg_send![panel, setContentView:view];
        let clear: id = msg_send![class!(NSColor), clearColor];
        let _: () = msg_send![panel, setOpaque:NO];
        let _: () = msg_send![panel, setHasShadow:NO];
        let _: () = msg_send![panel, setBackgroundColor:clear];
        let _: () = msg_send![panel, setHidesOnDeactivate:NO];
        let _: () = msg_send![panel, setCollectionBehavior:ALL_SPACES_FULLSCREEN_AUXILIARY];
        let _: () = msg_send![panel, setLevel:ABOVE_MENU];
        let tracking: id = msg_send![class!(NSTrackingArea), alloc];
        let tracking: id = msg_send![tracking, initWithRect:bounds options:TRACK_ENTER_EXIT_ALWAYS_VISIBLE owner:view userInfo:nil];
        let _: () = msg_send![view, addTrackingArea:tracking];
        let title = NSString::alloc(nil).init_str("▶ / Ⅱ");
        let button: id =
            msg_send![class!(NSButton), buttonWithTitle:title target:view action:sel!(playback:)];
        let button_size = NSSize::new(80., 30.);
        let _: () = msg_send![button, setFrame:NSRect::new(NSPoint::new((EXPANDED_WIDTH-button_size.width)/2., 8.), button_size)];
        let _: () = msg_send![view, addSubview:button];
        let _: () = msg_send![button, setHidden:YES];
        let _: () = msg_send![panel, orderFrontRegardless];
        app.run();
    }
}

#[test]
fn top_edge_and_center_are_stable() {
    let screen = NSRect::new(NSPoint::new(-1200., 100.), NSSize::new(1200., 800.));
    for size in [NSSize::new(197., 32.), NSSize::new(620., 186.)] {
        let rect = frame(screen, size);
        assert_eq!(rect.origin.x + rect.size.width / 2., -600.);
        assert_eq!(rect.origin.y + rect.size.height, 900.);
    }
}

#![allow(deprecated, unexpected_cfgs)]
use cocoa::appkit::{NSApp, NSApplication, NSApplicationActivationPolicyAccessory, NSScreen};
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSAutoreleasePool, NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
mod actions;
mod appearance;
mod music_accent;
mod awake;
mod backdrop;
mod biometrics;
mod pr_watch;
mod calendar;
mod desktop_pet;
mod display;
mod focus;
mod hotkey;
mod hud;
mod input_source;
mod caps_lock;
mod chirp;
mod keyboard;
mod language;
mod live;
mod media;
mod mirror;
mod opening;
mod network_alerts;
mod pet;
mod power_alerts;
mod portal;
mod push;
mod premium;
mod projects;
mod privacy;
mod screenshots;
mod sleep;
mod sound;
mod system;
mod tabs;
mod theme;
mod tray;
mod usage;
mod wings;
mod welcome;
mod update;
mod vietqr;

const WING_WIDTH: f64 = 58.;
const WING_LABEL_HEIGHT: f64 = 18.;
const WING_FONT_SIZE: f64 = 11.;
thread_local! {
    static WING: std::cell::Cell<Option<(id, id)>> = const { std::cell::Cell::new(None) };
}
fn refresh_focus_wing() {
    unsafe {
        desktop_pet::focus_changed();
    }
    let Some((view, label)) = WING.get() else {
        return;
    };
    unsafe {
        let collapsed_now = tabs::is_collapsed();
        let minutes = focus::remaining_minutes();
        if let Some(minutes) = minutes {
            let title = language::localized(&format!("{minutes}p"), &format!("{minutes}m"));
            let symbol = focus::symbol();
            let name = language::localized(symbol, symbol);
            let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:name accessibilityDescription:nil];
            let _: () = msg_send![label,setImage:image];
            let _: () = msg_send![label,setTitle:title];
            let tint: id = match symbol {
                "leaf.fill" => msg_send![class!(NSColor), systemGreenColor],
                "pause.circle.fill" => msg_send![class!(NSColor), secondaryLabelColor],
                _ => msg_send![class!(NSColor), systemBlueColor],
            };
            let _: () = msg_send![label,setContentTintColor:tint];
        }
        let _: () =
            msg_send![label, setHidden:if collapsed_now && minutes.is_some() {NO} else {YES}];
        if collapsed_now {
            resize(&*view, false);
        } else {
            display::slots::refresh();
        }
    }
}

const FALLBACK_WIDTH: f64 = 190.;
const FALLBACK_HEIGHT: f64 = 24.;
const SHOULDERS_WIDTH: f64 = 12.;
const EXPANDED_WIDTH: f64 = 620.;
const BODY_HEIGHT: f64 = 154.;

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    static NSApplicationDidChangeScreenParametersNotification: id;
}
fn preferred_display<T: Copy>(
    mut screens: impl Iterator<Item = T>,
    has_notch: impl Fn(T) -> bool,
) -> Option<T> {
    let primary = screens.next()?;
    if has_notch(primary) {
        return Some(primary);
    }
    Some(screens.find(|screen| has_notch(*screen)).unwrap_or(primary))
}
extern "C" fn displays_changed(view: &Object, _: Sel, _: id) {
    unsafe {
        display::observe();
        let panel: id = msg_send![view, window];
        let current: id = msg_send![panel, screen];
        let expanded = !tabs::is_collapsed();
        let target = if display::all() && expanded && display::slots::connected(current) {
            current
        } else {
            display::target()
        };
        resize_selected_on(view, expanded, target);
    }
}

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
const ALL_SPACES_FULLSCREEN_AUXILIARY: usize = 1 | (1 << 4) | (1 << 6) | (1 << 8);
fn frame(screen: NSRect, size: NSSize) -> NSRect {
    NSRect::new(
        NSPoint::new(
            screen.origin.x + (screen.size.width - size.width) / 2.,
            screen.origin.y + screen.size.height - size.height,
        ),
        size,
    )
}

unsafe fn resize(view: &Object, expanded: bool) {
    let panel: id = msg_send![view, window];
    let screen: id = msg_send![panel, screen];
    resize_on(view, expanded, screen);
}
unsafe fn resize_on(view: &Object, expanded: bool, screen: id) {
    let screen = if expanded { screen } else { display::target() };
    if expanded && screen != nil && tabs::is_collapsed() {
        tabs::apply_open_preference();
    }
    resize_selected_on(view, expanded, screen);
}
unsafe fn resize_selected_on(view: &Object, expanded: bool, screen: id) {
    push::panel_changed(expanded);
    let panel: id = msg_send![view, window];
    if screen != nil {
        let closed = collapsed(screen);
        let minimal = !expanded && display::minimal::covered(screen);
        let cutout: NSRect = msg_send![screen, auxiliaryTopLeftArea];
        let _: () =
            msg_send![panel,setAlphaValue:if minimal&&cutout.size.height<=0.{0f64}else{1f64}];
        tabs::set_notch_height(closed.height);
        let size = if expanded {
            let scale = theme::expanded_size().scale();
            NSSize::new(
                EXPANDED_WIDTH * scale,
                closed.height + tabs::body_height() * scale,
            )
        } else {
            let extra = if minimal {
                0.
            } else {
                wings::width(closed.height, focus::remaining_minutes().is_some()) * 2.
            };
            NSSize::new(
                closed.width
                    + extra
                    + if minimal {
                        0.
                    } else {
                        pet::width(closed.height)
                    },
                closed.height,
            )
        };
        if let Some((_, label)) = WING.get() {
            let show_wing = input_source::peek().is_none()
                && !expanded
                && !minimal
                && focus::remaining_minutes().is_some();
            let _: () = msg_send![label,setHidden:if show_wing {NO} else {YES}];
            let _: () = msg_send![label,setFrame:NSRect::new(NSPoint::new(wings::focus_x(size.width-pet::width(closed.height)),(closed.height-WING_LABEL_HEIGHT)/2.),NSSize::new(WING_WIDTH-SHOULDERS_WIDTH,WING_LABEL_HEIGHT))];
        }
        if expanded && tabs::is_collapsed() {
            opening::opened();
        }
        tabs::show(expanded);
        let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let reduce_motion: cocoa::base::BOOL =
            msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        let panel: id = if reduce_motion == YES
            || screen != {
                let current: id = msg_send![panel, screen];
                current
            } {
            panel
        } else {
            msg_send![panel, animator]
        };
        let mut target = display::pill::layout(view as *const _ as id, screen, size);
        if !expanded && !minimal {
            target.origin.x += pet::width(closed.height) / 2.;
        }
        let actual: id = msg_send![view, window];
        let current: NSRect = msg_send![actual, frame];
        if (
            current.origin.x,
            current.origin.y,
            current.size.width,
            current.size.height,
        ) != (
            target.origin.x,
            target.origin.y,
            target.size.width,
            target.size.height,
        ) {
            let _: () = msg_send![panel, setFrame:target display:YES];
        }
        wings::layout(
            target,
            closed.height,
            expanded || minimal,
            focus::remaining_minutes().is_some(),
        );
        display::slots::sync(screen);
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
            ((h - collapsed(screen).height)
                / (tabs::body_height() * theme::expanded_size().scale()))
            .clamp(0., 1.)
        };
        let top = CLOSED_RADII.0 + progress * (OPEN_RADII.0 - CLOSED_RADII.0);
        let floating = *view.get_ivar::<u8>(display::pill::SHAPE) != 0;
        if floating {
            let path = display::pill::path(
                bounds,
                top,
                progress,
                theme::current() == theme::Theme::Pixel,
            );
            backdrop::draw(path, bounds, progress, true);
            return;
        }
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
        backdrop::draw(path, bounds, progress, false);
    }
}

unsafe fn refresh_appearance() {
    tabs::refresh_theme();
    if let Some((view, _)) = WING.get() {
        theme::update_fonts(view);
        resize(&*view, !tabs::is_collapsed());
        let _: () = msg_send![view,setNeedsDisplay:YES];
    }
}

unsafe fn notch_panel(bounds: NSRect, view: id) -> id {
    extern "C" fn accepts_project_keys(panel: &Object, _: Sel) -> cocoa::base::BOOL {
        if projects::opened() {
            YES
        } else {
            unsafe { msg_send![super(panel, class!(NSPanel)), canBecomeKeyWindow] }
        }
    }
    let cls = Class::get("RoostWorkspaceNotchPanel").unwrap_or_else(|| {
        let mut d = ClassDecl::new("RoostWorkspaceNotchPanel", class!(NSPanel)).unwrap();
        d.add_method(
            sel!(canBecomeKeyWindow),
            accepts_project_keys as extern "C" fn(&Object, Sel) -> cocoa::base::BOOL,
        );
        d.register()
    });
    let panel: id = msg_send![cls, alloc];
    let panel: id =
        msg_send![panel, initWithContentRect:bounds styleMask:BORDERLESS backing:BUFFERED defer:NO];
    let appearance_name = NSString::alloc(nil).init_str("NSAppearanceNameDarkAqua");
    let appearance: id = msg_send![class!(NSAppearance),appearanceNamed:appearance_name];
    let _: () = msg_send![appearance_name, release];
    let _: () = msg_send![panel,setAppearance:appearance];
    let _: () = msg_send![panel, setContentView:view];
    let clear: id = msg_send![class!(NSColor), clearColor];
    let _: () = msg_send![panel, setOpaque:NO];
    let _: () = msg_send![panel, setHasShadow:NO];
    let _: () = msg_send![panel, setBackgroundColor:clear];
    let _: () = msg_send![panel, setHidesOnDeactivate:NO];
    let _: () = msg_send![panel, setCollectionBehavior:ALL_SPACES_FULLSCREEN_AUXILIARY];
    let _: () = msg_send![panel, setLevel:ABOVE_MENU];
    panel
}
unsafe fn focus_label(view: id) -> id {
    let label: id = msg_send![class!(NSButton),buttonWithTitle:language::localized("", "") target:view action:sel!(openFocus:)];
    const IMAGE_LEADING: usize = 2;
    const SMALL_CONTROL: usize = 1;
    let _: () = msg_send![label,setBordered:NO];
    let _: () = msg_send![label,setImagePosition:IMAGE_LEADING];
    let _: () = msg_send![label,setControlSize:SMALL_CONTROL];
    let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:WING_FONT_SIZE];
    crate::theme::set_font(label, font);
    let _: () = msg_send![label,setAlignment:1_isize];
    let _: () = msg_send![label,setHidden:YES];
    let _: () = msg_send![view,addSubview:label];
    label
}
fn main() {
    if let Some(code) = live::command::run() {
        std::process::exit(code);
    }
    push::cli();
    if usage::cli() {
        return;
    }
    unsafe {
        let _pool = NSAutoreleasePool::new(nil);
        let app = NSApp();
        theme::start();
        music_accent::load();
        chirp::start();
        app.setActivationPolicy_(NSApplicationActivationPolicyAccessory);
        let mut view_class = ClassDecl::new("RoostMusicView", class!(NSView)).unwrap();
        view_class.add_ivar::<u8>(display::pill::SHAPE);
        for (selector, handler) in [
            (
                sel!(mouseEntered:),
                opening::tracking as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(mouseExited:), opening::tracking),
            (sel!(wingOptionsChanged:), wings::options_changed),
            (sel!(wingPanelMoved:), wings::moved),
            (sel!(notchDisplaysChanged:), displays_changed),
            (sel!(fullscreenChanged:), display::minimal::schedule),
            (sel!(checkFullscreen:), display::minimal::check),
            (sel!(mouseDown:), opening::click),
            (sel!(samplePointer:), opening::tick),
            (sel!(switchTab:), tabs::switch_tab),
            (sel!(openTool:), tabs::open_tool),
            (sel!(showBiometrics:), biometrics::show),
            (sel!(openFocus:), tabs::open_focus),
        ] {
            view_class.add_method(selector, handler);
        }
        view_class.add_method(
            sel!(acceptsFirstMouse:),
            opening::first_mouse as extern "C" fn(&Object, Sel, id) -> cocoa::base::BOOL,
        );
        view_class.add_method(
            sel!(drawRect:),
            draw_notch as extern "C" fn(&Object, Sel, NSRect),
        );
        view_class.add_method(
            sel!(draggingExited:),
            tabs::drag_exit as extern "C" fn(&Object, Sel, id),
        );
        view_class.add_method(
            sel!(draggingEntered:),
            tabs::drag_enter as extern "C" fn(&Object, Sel, id) -> usize,
        );
        view_class.add_method(
            sel!(performDragOperation:),
            tabs::drop_files as extern "C" fn(&Object, Sel, id) -> cocoa::base::BOOL,
        );
        let view_type: &Class = view_class.register();
        let screen = display::target();
        if screen == nil {
            return;
        }
        let closed = collapsed(screen);
        let bounds = frame(screen.frame(), closed);
        let view: id = msg_send![view_type, alloc];
        let view: id = msg_send![view, initWithFrame:NSRect::new(NSPoint::new(0.,0.), closed)];
        let panel = notch_panel(bounds, view);
        let tracking: id = msg_send![class!(NSTrackingArea), alloc];
        let tracking: id = msg_send![tracking, initWithRect:bounds options:TRACK_ENTER_EXIT_ALWAYS_VISIBLE owner:view userInfo:nil];
        let _: () = msg_send![view, addTrackingArea:tracking];
        portal::start();
        tabs::install(view, closed.height);
        let label = focus_label(view);
        WING.set(Some((view, label)));
        wings::install(view, panel);
        focus::start();
        refresh_focus_wing();
        awake::start();
        sleep::start();
        tray::expiry::start();
        screenshots::configure();
        let _: () = msg_send![panel, orderFrontRegardless];
        let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: () = msg_send![center,addObserver:view selector:sel!(notchDisplaysChanged:) name:NSApplicationDidChangeScreenParametersNotification object:nil];
        display::observe();
        display::minimal::start(view);
        desktop_pet::start();
        power_alerts::start();
        sound::connections::start();
        premium::start();
        push::start();
        input_source::start();
        caps_lock::start();
        hud::start();
        network_alerts::start();
        pr_watch::start();
        usage::start();
        hotkey::start(view);
        welcome::start();
        update::start();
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

#[test]
fn selects_notched_display_or_primary_after_hotplug() {
    let choose = |screens: &[u32]| preferred_display(screens.iter().copied(), |screen| screen == 2);
    assert_eq!(choose(&[1, 2, 3]), Some(2));
    assert_eq!(choose(&[3, 1]), Some(3));
    assert_eq!(choose(&[2, 1]), Some(2));
    assert_eq!(choose(&[]), None);
}

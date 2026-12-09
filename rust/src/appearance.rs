use crate::language::localized;
use crate::theme::{self, ExpandedSize, Theme};
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;

const CARD_WIDTH: f64 = 142.;
const CAPTION: f64 = 32.;
const SWATCH: f64 = 74.;
const GAP: f64 = 12.;
const MARGIN: f64 = 24.;
const WIDTH: f64 = 2. * MARGIN + 4. * CARD_WIDTH + 3. * GAP;
const SHORTCUT_ROW: f64 = 40. + crate::opening::HEIGHT;
const SHORTCUT_Y: f64 = 86. + CAPTURE_ROW;
const OPEN_TAB_ROW: f64 = 40.;
const ORDER_ROW: f64 = 52.;
const LANGUAGE_ROW: f64 = 36.;
const WING_PICKER_OFFSET: f64 = 64.;
const DISPLAY_ROW: f64 = 36.;
const MINIMAL_ROW: f64 = 30.;
const SIZE_ROW: f64 =
    48. + OPEN_TAB_ROW + ORDER_ROW + LANGUAGE_ROW + 2. * DISPLAY_ROW + MINIMAL_ROW;
const SIZE_WIDTH: f64 = 210.;
const CAPTION_TAG: isize = 99;
const BADGE_TAG: isize = 100;
const BADGE: f64 = 16.;
const BADGE_INSET: f64 = 6.;
const PET_ROW: f64 = 26.;
const ALERT_ROW: f64 = 28.;
const HUD_ROW: f64=26.;
const NETWORK_ROW:f64=26.;
const PUSH_ROW: f64 = 26.;
const CAPTURE_ROW: f64 = HUD_ROW + NETWORK_ROW + PUSH_ROW + PET_ROW + ALERT_ROW + 36. + crate::tray::expiry::ROW_HEIGHT;
const HEIGHT: f64 = 234. + SIZE_ROW + SHORTCUT_ROW + CAPTURE_ROW;
const ACCENT: [f64; 3] = [0.55, 0.44, 0.9];
const BLACK: [f64; 3] = [0.; 3];
const DARK_PIXEL: [f64; 3] = [0.16, 0.13, 0.3];
const PINK: [f64; 3] = [1., 0.42, 0.62];
const NOTCH_WIDTH: f64 = 80.;
const NOTCH_HEIGHT: f64 = 22.;
const CENTER: isize = 1;
const WINDOW_STYLE: usize = 1 | 2 | 4;
const BUFFERED: usize = 2;
const ASPECT_FIT: usize = 3;
const MASCOT: &[u8] = include_bytes!("../../Resources/Beret/beret-mascot.png");
const TEAPOT: &[u8] = include_bytes!("../../Resources/Beret/beret-teapot.png");
const BUTTON_CLASS: &str = "RoostAppearanceChoice";

thread_local! {
    static WINDOW: Cell<id> = const {Cell::new(nil)};
    static SIZE_CONTROL: Cell<id> = const {Cell::new(nil)};
    static CARDS: Cell<[id;4]> = const {Cell::new([nil;4])};
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

unsafe fn rgb([r, g, b]: [f64; 3]) -> id {
    msg_send![class!(NSColor), colorWithSRGBRed:r green:g blue:b alpha:1f64]
}

unsafe fn shape(area: NSRect, radius: f64, color: id) {
    let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:area xRadius:radius yRadius:radius];
    let _: () = msg_send![color, setFill];
    let _: () = msg_send![path, fill];
}

unsafe fn gradient(area: NSRect, stops: &[[f64; 3]]) {
    let colors: id = msg_send![class!(NSMutableArray), array];
    for stop in stops {
        let _: () = msg_send![colors,addObject:rgb(*stop)];
    }
    let ramp: id = msg_send![class!(NSGradient), alloc];
    let ramp: id = msg_send![ramp,initWithColors:colors];
    let _: () = msg_send![ramp,drawInRect:area angle:-32f64];
    let _: () = msg_send![ramp, release];
}

unsafe fn beret_art(bytes: &[u8], area: NSRect) {
    let data: id = msg_send![class!(NSData),dataWithBytes:bytes.as_ptr() length:bytes.len()];
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithData:data];
    if image != nil {
        let size: NSSize = msg_send![image, size];
        let scale = (area.size.width / size.width).min(area.size.height / size.height);
        let (w, h) = (size.width * scale, size.height * scale);
        let target = rect(
            area.origin.x + (area.size.width - w) / 2.,
            area.origin.y + (area.size.height - h) / 2.,
            w,
            h,
        );
        let _: () = msg_send![image,drawInRect:target];
        let _: () = msg_send![image, release];
    }
}

unsafe fn swatch(theme: Theme) -> id {
    let image: id = msg_send![class!(NSImage), alloc];
    let image: id = msg_send![image,initWithSize:NSSize::new(CARD_WIDTH,SWATCH)];
    let _: () = msg_send![image, lockFocus];
    let area = rect(0., 0., CARD_WIDTH, SWATCH);
    let (background, surface) = match theme {
        Theme::Standard => (BLACK, BLACK),
        Theme::Pixel => ([0.11, 0.09, 0.22], DARK_PIXEL),
        Theme::Cassette => ([0.84, 0.76, 0.62], [0.2, 0.17, 0.14]),
        Theme::Beret => ([0.78, 0.86, 0.90], BLACK),
        Theme::VanGogh => ([0.12, 0.20, 0.50], BLACK),
    };
    if matches!(theme, Theme::Standard) {
        gradient(
            area,
            &[[0.36, 0.52, 0.86], [0.62, 0.46, 0.82], [0.92, 0.60, 0.62]],
        );
    } else {
        shape(area, 0., rgb(background));
    }
    let x = (CARD_WIDTH - NOTCH_WIDTH) / 2.;
    let y = SWATCH - NOTCH_HEIGHT;
    let notch = rect(x, y, NOTCH_WIDTH, NOTCH_HEIGHT);
    if matches!(theme, Theme::Pixel) {
        const STROKE: f64 = 1.5;
        shape(notch, 0., rgb(PINK));
        shape(
            rect(
                x + STROKE,
                y + STROKE,
                NOTCH_WIDTH - 2. * STROKE,
                NOTCH_HEIGHT - 2. * STROKE,
            ),
            0.,
            rgb(surface),
        );
    } else {
        const RADIUS: f64 = 7.;
        shape(notch, RADIUS, rgb(surface));
        shape(
            rect(x, y + RADIUS, NOTCH_WIDTH, NOTCH_HEIGHT - RADIUS),
            0.,
            rgb(surface),
        );
    }
    match theme {
        Theme::Cassette => {
            for offset in [27., 43.] {
                shape(
                    rect(x + offset, y + 6., 10., 10.),
                    5.,
                    rgb([0.95, 0.88, 0.75]),
                );
                shape(rect(x + offset + 2., y + 8., 6., 6.), 3., rgb(surface));
            }
        }
        Theme::Beret => {
            beret_art(MASCOT, rect(x + 6., y + 2., 20., 18.));
            beret_art(TEAPOT, rect(x + 54., y + 2., 20., 18.));
        }
        _ => {
            let pixel = matches!(theme, Theme::Pixel);
            let (ink, bars, radius) = if pixel {
                ([0.45, 0.95, 0.55], [5., 9., 6., 11.], 0.)
            } else {
                ([1., 0.55, 0.3], [6., 10., 5., 8.], 1.25)
            };
            shape(
                rect(x + 6., y + 5.5, 11., 11.),
                if pixel { 0. } else { 3. },
                rgb(if pixel { PINK } else { ink }),
            );
            for (i, h) in bars.into_iter().enumerate() {
                shape(
                    rect(x + 58. + i as f64 * 4., y + 5.5, 2.5, h),
                    radius,
                    rgb(ink),
                );
            }
        }
    }
    let _: () = msg_send![image, unlockFocus];
    msg_send![image, autorelease]
}

unsafe fn label(parent: id, text: id, frame: NSRect, size: f64, weight: f64) -> id {
    let field: id = msg_send![class!(NSTextField),labelWithString:text];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:size weight:weight];
    let _: () = msg_send![field,setFont:font];
    let _: () = msg_send![field,setFrame:frame];
    let _: () = msg_send![parent,addSubview:field];
    field
}

unsafe fn refresh() {
    if let Some(i) = ExpandedSize::ALL
        .iter()
        .position(|s| *s == theme::expanded_size())
    {
        let _: () = msg_send![SIZE_CONTROL.get(),setSelectedSegment:i as isize];
    }
    for (button, choice) in CARDS.get().into_iter().zip(Theme::SELECTABLE) {
        if button == nil {
            continue;
        }
        let active = choice == theme::current();
        let layer: id = msg_send![button, layer];
        let accent = rgb(ACCENT);
        let line: id = if active {
            accent
        } else {
            msg_send![class!(NSColor), separatorColor]
        };
        let cg: id = msg_send![line, CGColor];
        let _: () = msg_send![layer,setBorderColor:cg];
        let _: () = msg_send![layer,setBorderWidth:if active {2f64} else {1f64}];
        let badge: id = msg_send![button,viewWithTag:BADGE_TAG];
        let _: () = msg_send![badge,setHidden:if active {NO} else {YES}];
        let caption: id = msg_send![button,viewWithTag:CAPTION_TAG];
        let text_color: id = if active {
            accent
        } else {
            msg_send![class!(NSColor), labelColor]
        };
        let _: () = msg_send![caption,setTextColor:text_color];
        let _: () = msg_send![button,setState:active as isize];
    }
}

extern "C" fn picked_size(sender: &Object, _: Sel, _: id) {
    unsafe {
        let i: isize = msg_send![sender, selectedSegment];
        if let Some(size) = ExpandedSize::ALL.get(i as usize) {
            theme::select_size(*size);
        }
    }
}

extern "C" fn hit(this: &Object, _: Sel, point: NSPoint) -> id {
    unsafe {
        let view: id = msg_send![super(this,class!(NSButton)),hitTest:point];
        if view == nil {
            nil
        } else {
            this as *const _ as id
        }
    }
}

extern "C" fn picked(sender: &Object, _: Sel, _: id) {
    unsafe {
        let index: isize = msg_send![sender, tag];
        if let Some(choice) = Theme::SELECTABLE.get(index as usize) {
            theme::select(*choice);
            refresh();
        }
    }
}

unsafe fn card(parent: id, theme: Theme, index: usize) -> id {
    let cls = Class::get(BUTTON_CLASS).unwrap_or_else(|| {
        let mut decl = ClassDecl::new(BUTTON_CLASS, class!(NSButton)).unwrap();
        decl.add_method(
            sel!(hitTest:),
            hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        decl.add_method(sel!(choose:), picked as extern "C" fn(&Object, Sel, id));
        decl.register()
    });
    let button: id = msg_send![cls, alloc];
    let frame = rect(
        MARGIN + (CARD_WIDTH + GAP) * index as f64,
        48. + SIZE_ROW + SHORTCUT_ROW + CAPTURE_ROW,
        CARD_WIDTH,
        SWATCH + CAPTION,
    );
    let button: id = msg_send![button,initWithFrame:frame];
    let _: () = msg_send![button,setBordered:NO];
    let _: () = msg_send![button,setTitle:localized("","")];
    let _: () = msg_send![button,setTag:index as isize];
    let _: () = msg_send![button,setTarget:button];
    let _: () = msg_send![button,setAction:sel!(choose:)];
    let _: () = msg_send![button,setAccessibilityLabel:theme.title()];
    let _: () = msg_send![button,setWantsLayer:YES];
    let layer: id = msg_send![button, layer];
    let _: () = msg_send![layer,setCornerRadius:12f64];
    let _: () = msg_send![layer,setMasksToBounds:YES];
    let fill: id = msg_send![class!(NSColor), controlBackgroundColor];
    let cg: id = msg_send![fill, CGColor];
    let _: () = msg_send![layer,setBackgroundColor:cg];
    let preview: id = msg_send![class!(NSImageView),imageViewWithImage:swatch(theme)];
    let _: () = msg_send![preview,setImageScaling:ASPECT_FIT];
    let _: () = msg_send![preview,setFrame:rect(0.,0.,CARD_WIDTH,SWATCH)];
    let _: () = msg_send![button,addSubview:preview];
    let badge = label(
        button,
        localized("✓", "✓"),
        rect(CARD_WIDTH - BADGE - BADGE_INSET, BADGE_INSET, BADGE, BADGE),
        11.,
        0.45,
    );
    let _: () = msg_send![badge,setTag:BADGE_TAG];
    let _: () = msg_send![badge,setAlignment:CENTER];
    let white: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![badge,setTextColor:white];
    let _: () = msg_send![badge,setWantsLayer:YES];
    let badge_layer: id = msg_send![badge, layer];
    let purple: id = msg_send![rgb(ACCENT), CGColor];
    let _: () = msg_send![badge_layer,setBackgroundColor:purple];
    let _: () = msg_send![badge_layer,setCornerRadius:BADGE/2.];
    let caption = label(
        button,
        theme.title(),
        rect(0., SWATCH + 6., CARD_WIDTH, 20.),
        12.5,
        0.23,
    );
    let _: () = msg_send![caption,setTag:CAPTION_TAG];
    let _: () = msg_send![caption,setAlignment:CENTER];
    let _: () = msg_send![parent,addSubview:button];
    let _: () = msg_send![button, release];
    button
}

extern "C" fn picked_shortcut(sender: &Object, _: Sel, _: id) {
    unsafe {
        let index: isize = msg_send![sender, indexOfSelectedItem];
        if !crate::hotkey::choose(index as usize) {
            let _: () = msg_send![sender,selectItemAtIndex:crate::hotkey::current() as isize];
            let alert: id = msg_send![class!(NSAlert), new];
            let _: () = msg_send![alert,setMessageText:localized("Phím tắt này không khả dụng","This shortcut is unavailable")];
            let _: isize = msg_send![alert, runModal];
            let _: () = msg_send![alert, release];
        }
    }
}
extern "C" fn toggle_capture(_: &Object, _: Sel, sender: id) {
    unsafe {
        let checked: isize = msg_send![sender, state];
        crate::screenshots::set_enabled(checked == 1);
    }
}

extern "C" fn change_language(sender: &Object, _: Sel, _: id) {
    unsafe {
        let index: isize = msg_send![sender, indexOfSelectedItem];
        if !crate::language::choose(index as usize) {
            return;
        }
        let old = WINDOW.get();
        let frame: NSRect = msg_send![old, frame];
        let _: () = msg_send![old,orderOut:nil];
        let new = make();
        WINDOW.set(new);
        let _: () = msg_send![new,setFrameOrigin:frame.origin];
        let _: () = msg_send![new,makeKeyAndOrderFront:nil];
        let _: () = msg_send![old, close];
        let _: id = msg_send![old, autorelease];
        crate::tabs::refresh_language();
        crate::music_accent::refresh_language();
    }
}

unsafe fn make() -> id {
    let frame = rect(0., 0., WIDTH, HEIGHT);
    let window: id = msg_send![class!(NSWindow), alloc];
    let window: id = msg_send![window,initWithContentRect:frame styleMask:WINDOW_STYLE backing:BUFFERED defer:NO];
    let _: () = msg_send![window,setReleasedWhenClosed:NO];
    let _: () = msg_send![window,setTitle:localized("Cài đặt Notch","Notch Settings")];
    let root: id = msg_send![window, contentView];
    label(
        root,
        localized("Giao diện", "Appearance"),
        rect(
            MARGIN,
            185. + SIZE_ROW + SHORTCUT_ROW + CAPTURE_ROW,
            WIDTH - 2. * MARGIN,
            34.,
        ),
        24.,
        0.4,
    );
    label(
        root,
        localized("Giao diện", "Theme"),
        rect(
            MARGIN,
            158. + SIZE_ROW + SHORTCUT_ROW + CAPTURE_ROW,
            WIDTH - 2. * MARGIN,
            22.,
        ),
        15.,
        0.3,
    );
    crate::wings::choices::settings(root, WIDTH - MARGIN, HEIGHT - WING_PICKER_OFFSET);
    crate::actions::setting(root, rect(MARGIN + 150., HEIGHT - 61., 165., 28.));
    let mut cards = [nil; 4];
    for (i, t) in Theme::SELECTABLE.into_iter().enumerate() {
        cards[i] = card(root, t, i);
    }
    CARDS.set(cards);
    let title = localized("Khi mở notch", "When opening the notch");
    let y = 51. + SHORTCUT_ROW + CAPTURE_ROW + OPEN_TAB_ROW;
    label(root, title, rect(MARGIN, y + 4., WIDTH / 2., 22.), 13., 0.);
    label(
        root,
        localized("Kéo để đổi thứ tự tab", "Drag to reorder tabs"),
        rect(MARGIN, y + ORDER_ROW + 8., WIDTH - 2. * MARGIN, 22.),
        13.,
        0.,
    );
    crate::usage::embedded::setting(
        root,
        rect(WIDTH - MARGIN - 134., y + ORDER_ROW + 8., 134., 22.),
    );
    crate::tabs::order::editor(
        root,
        rect(MARGIN, y + OPEN_TAB_ROW - 7., WIDTH - 2. * MARGIN, 26.),
    );
    let lang_y = y + ORDER_ROW + LANGUAGE_ROW;
    let lang_title = localized("Ngôn ngữ", "Language");
    label(
        root,
        lang_title,
        rect(MARGIN, lang_y + 4., WIDTH / 2., 22.),
        13.,
        0.,
    );
    let cls = Class::get("RoostLanguageSetting").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostLanguageSetting", class!(NSPopUpButton)).unwrap();
        c.add_method(
            sel!(changeLanguage:),
            change_language as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let picker: id = msg_send![cls, alloc];
    let picker: id = msg_send![picker,initWithFrame:rect(WIDTH-MARGIN-SIZE_WIDTH,lang_y,SIZE_WIDTH,28.) pullsDown:NO];
    for (_, vi, en) in crate::language::CHOICES {
        let _: () = msg_send![picker,addItemWithTitle:localized(vi,en)];
    }
    let _: () = msg_send![picker,selectItemAtIndex:crate::language::choice() as isize];
    let _: () = msg_send![picker,setAccessibilityLabel:lang_title];
    let _: () = msg_send![picker,setTarget:picker];
    let _: () = msg_send![picker,setAction:sel!(changeLanguage:)];
    let _: () = msg_send![root,addSubview:picker];
    let _: () = msg_send![picker, release];
    let screen_y = lang_y + DISPLAY_ROW;
    crate::display::minimal::preference(
        root,
        rect(
            MARGIN,
            screen_y + 2. * DISPLAY_ROW,
            WIDTH - 2. * MARGIN,
            MINIMAL_ROW,
        ),
    );
    display_picker(
        root,
        screen_y,
        localized("Màn hình hiển thị Notch", "Notch display"),
        crate::display::CHOICES.map(|(_, vi, en)| (vi, en)),
        crate::display::choice(),
        sel!(chooseDisplay:),
    );
    display_picker(
        root,
        screen_y + DISPLAY_ROW,
        localized("Màn hình không có notch", "Screens without a notch"),
        [
            ("Notch vẽ", "Drawn notch"),
            (
                "Viên nổi (Dynamic Island)",
                "Floating pill (Dynamic Island)",
            ),
        ],
        crate::display::pill::selected() as usize,
        sel!(choosePill:),
    );
    let cls = Class::get("RoostOpenTabSetting").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostOpenTabSetting", class!(NSPopUpButton)).unwrap();
        c.add_method(
            sel!(pickOpenTab:),
            crate::tabs::pick_open_tab as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let open: id = msg_send![cls, alloc];
    let open: id =
        msg_send![open,initWithFrame:rect(WIDTH-MARGIN-SIZE_WIDTH,y,SIZE_WIDTH,28.) pullsDown:NO];
    crate::tabs::fill_open_tabs(open);
    let _: () = msg_send![open,setTarget:open];
    let _: () = msg_send![open,setAccessibilityLabel:title];
    let _: () = msg_send![open,setAction:sel!(pickOpenTab:)];
    let _: () = msg_send![root,addSubview:open];
    let _: () = msg_send![open, release];

    label(
        root,
        localized("Kích thước khi mở", "Expanded size"),
        rect(MARGIN, 55. + SHORTCUT_ROW + CAPTURE_ROW, WIDTH / 2., 22.),
        13.,
        0.,
    );
    let cls = Class::get("RoostAppearanceSize").unwrap_or_else(|| {
        let mut decl = ClassDecl::new("RoostAppearanceSize", class!(NSSegmentedControl)).unwrap();
        decl.add_method(
            sel!(chooseSize:),
            picked_size as extern "C" fn(&Object, Sel, id),
        );
        decl.register()
    });
    let control: id = msg_send![cls, alloc];
    let control: id = msg_send![control,initWithFrame:rect(WIDTH-MARGIN-SIZE_WIDTH,51.+SHORTCUT_ROW+CAPTURE_ROW,SIZE_WIDTH,28.)];
    let _: () = msg_send![control,setSegmentCount:ExpandedSize::ALL.len() as isize];
    for (i, size) in ExpandedSize::ALL.into_iter().enumerate() {
        let _: () = msg_send![control,setLabel:size.title() forSegment:i as isize];
        let _: () = msg_send![control,setWidth:(SIZE_WIDTH-8.)/3. forSegment:i as isize];
    }
    let _: () = msg_send![control,setAction:sel!(chooseSize:)];
    let _: () = msg_send![control,setTarget:control];
    let _: () = msg_send![root,addSubview:control];
    let _: () = msg_send![control, release];
    SIZE_CONTROL.set(control);
    crate::music_accent::settings(root, rect(WIDTH / 2. - 148., 51. + SHORTCUT_ROW + CAPTURE_ROW, 138., 28.));
    crate::opening::controls(root, WIDTH, MARGIN, SIZE_WIDTH, SHORTCUT_Y);
    let shortcut_title = localized("Phím tắt mở và đóng", "Toggle shortcut");
    label(
        root,
        shortcut_title,
        rect(MARGIN, SHORTCUT_Y + 4., WIDTH / 2., 22.),
        13.,
        0.,
    );
    let cls = Class::get("RoostToggleShortcut").unwrap_or_else(|| {
        let mut d = ClassDecl::new("RoostToggleShortcut", class!(NSPopUpButton)).unwrap();
        d.add_method(
            sel!(chooseShortcut:),
            picked_shortcut as extern "C" fn(&Object, Sel, id),
        );
        d.register()
    });
    let popup: id = msg_send![cls, alloc];
    let popup: id = msg_send![popup,initWithFrame:rect(WIDTH-MARGIN-SIZE_WIDTH,SHORTCUT_Y,SIZE_WIDTH,28.) pullsDown:NO];
    for (i, (_, title)) in crate::hotkey::CHOICES.iter().enumerate() {
        let label = if i == 0 {
            localized("Tắt", "Off")
        } else {
            localized(title, title)
        };
        let _: () = msg_send![popup,addItemWithTitle:label];
    }
    let _: () = msg_send![popup,setAccessibilityLabel:shortcut_title];
    let _: () = msg_send![popup,setTarget:popup];
    let _: () = msg_send![popup,setAction:sel!(chooseShortcut:)];
    crate::hotkey::install_recorder(root, popup, WIDTH - MARGIN - SIZE_WIDTH, SHORTCUT_Y);
    let _: () = msg_send![root,addSubview:popup];
    let _: () = msg_send![popup, release];
    let cls = Class::get("RoostScreenshotOption").unwrap_or_else(|| {
        let mut declaration = ClassDecl::new("RoostScreenshotOption", class!(NSButton)).unwrap();
        declaration.add_method(
            sel!(toggleCapture:),
            toggle_capture as extern "C" fn(&Object, Sel, id),
        );
        declaration.register()
    });
    let control: id = msg_send![cls, alloc];
    let capture_y = HUD_ROW + NETWORK_ROW + PUSH_ROW + PET_ROW + ALERT_ROW + 51. + crate::tray::expiry::ROW_HEIGHT;
    let alert_y = capture_y - ALERT_ROW;
    let integration_y = alert_y - PET_ROW - PUSH_ROW;
    let alert_width = WIDTH / 2. - MARGIN;
    crate::hud::preference(root, rect(MARGIN, integration_y - NETWORK_ROW - HUD_ROW, WIDTH - MARGIN * 2., 24.));
    crate::live::preference(root, rect(WIDTH / 2., integration_y - NETWORK_ROW, alert_width, 24.));
    crate::network_alerts::preference(root, rect(MARGIN, integration_y - NETWORK_ROW, alert_width, 24.));
    crate::push::preference(root, rect(MARGIN, integration_y, alert_width, 24.));
    crate::caps_lock::preference(root, rect(WIDTH / 2., integration_y, alert_width, 24.));
    crate::pet::setting(
        root,
        rect(MARGIN, alert_y - PET_ROW, WIDTH / 2. - MARGIN, 24.),
    );
    crate::desktop_pet::setting(
        root,
        rect(WIDTH / 2., alert_y - PET_ROW, WIDTH / 2. - MARGIN, 24.),
    );
    crate::power_alerts::preference(root, rect(MARGIN, alert_y, alert_width, 24.));
    crate::input_source::preference(root, rect(WIDTH / 2., alert_y, alert_width, 24.));
    let option_width = WIDTH / 2. - MARGIN;
    crate::media::lyrics::preference(root, rect(WIDTH / 2., capture_y, option_width, 24.));
    let control: id = msg_send![control,initWithFrame:rect(MARGIN,capture_y,option_width,24.)];
    const SWITCH: usize = 3;
    let _: () = msg_send![control,setButtonType:SWITCH];
    let _: () = msg_send![control,setTitle:localized("Đưa ảnh chụp màn hình mới vào khay","Add new screenshots to the file tray")];
    let _: () = msg_send![control,setToolTip:localized("Ảnh mới lưu vào tệp hoặc sao chép từ công cụ chụp màn hình của macOS.","Includes new files and clipboard images from the macOS screenshot tool.")];
    let _: () = msg_send![control,setState:crate::screenshots::enabled() as isize];
    let _: () = msg_send![control,setTarget:control];
    let _: () = msg_send![control,setAction:sel!(toggleCapture:)];
    let _: () = msg_send![root,addSubview:control];
    let _: () = msg_send![control, release];
    crate::tray::expiry::chooser(root, WIDTH, MARGIN);
    let note = label(
        root,
        localized(
            "Lựa chọn áp dụng ngay và được lưu cho lần mở sau.",
            "Changes apply immediately and are saved for the next launch.",
        ),
        rect(MARGIN, 18., WIDTH - 2. * MARGIN, 20.),
        12.,
        0.,
    );
    let secondary: id = msg_send![class!(NSColor), secondaryLabelColor];
    let _: () = msg_send![note,setTextColor:secondary];
    let _: () = msg_send![window, center];
    window
}

unsafe fn display_picker(
    root: id,
    y: f64,
    title: id,
    choices: impl IntoIterator<Item = (&'static str, &'static str)>,
    selected: usize,
    action: Sel,
) {
    label(root, title, rect(MARGIN, y + 4., WIDTH / 2., 22.), 13., 0.);
    let cls = Class::get("RoostScreenSetting").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostScreenSetting", class!(NSPopUpButton)).unwrap();
        c.add_method(
            sel!(chooseDisplay:),
            crate::display::choose as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(
            sel!(choosePill:),
            crate::display::pill::choose as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let picker: id = msg_send![cls, alloc];
    let picker: id =
        msg_send![picker,initWithFrame:rect(WIDTH-MARGIN-SIZE_WIDTH,y,SIZE_WIDTH,28.) pullsDown:NO];
    for (vi, en) in choices {
        let _: () = msg_send![picker,addItemWithTitle:localized(vi,en)];
    }
    let _: () = msg_send![picker,selectItemAtIndex:selected as isize];
    let _: () = msg_send![picker,setAccessibilityLabel:title];
    let _: () = msg_send![picker,setTarget:picker];
    let _: () = msg_send![picker,setAction:action];
    let _: () = msg_send![root,addSubview:picker];
    let _: () = msg_send![picker, release];
}

pub unsafe fn show() {
    if WINDOW.get() == nil {
        WINDOW.set(make());
    }
    refresh();
    let app: id = msg_send![class!(NSApplication), sharedApplication];
    let _: () = msg_send![app,activateIgnoringOtherApps:YES];
    let _: () = msg_send![WINDOW.get(),makeKeyAndOrderFront:nil];
}

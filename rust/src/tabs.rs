use crate::{calendar, media, mirror, sound, system, tray, BODY_HEIGHT, EXPANDED_WIDTH};
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;

const BODY_INSET: f64 = 20.;
const CONTENT_WIDTH: f64 = 580.;
const CONTENT_HEIGHT: f64 = 130.;
const CONTENT_BOTTOM: f64 = 10.;
const MEDIA_WIDTH: f64 = 350.;
const DIVIDER_WIDTH: f64 = 1.;
const HEADER_INSET: f64 = 18.;
const TAB_HEIGHT: f64 = 22.;
const TAB_WIDTH: f64 = 32.;
const TAB_GAP: f64 = 6.;
pub(crate) const PLAYER_TIMER_WIDTH: f64 = 26.;
const PLAYER_TIMER_TOP: f64 = 114.;

const TOOL_SPECS: [(&str, &str, &str); 3] = [
    ("cup.and.saucer", "Giữ máy thức", "Keep awake"),
    ("timer", "Đồng hồ tập trung", "Focus timer"),
    ("moon.zzz", "Hẹn giờ dừng nhạc", "Sleep timer"),
];
const AWAKE: usize = 0;
const FOCUS: usize = 1;
const SLEEP: usize = 2;

const MIRROR_BODY_HEIGHT: f64 = 190.;
const TAB_SPECS: [(Page, &str, &str, &str); 5] = [
    (
        Page::Music,
        "music.note",
        "Nhạc và lịch",
        "Music and calendar",
    ),
    (Page::Sound, "speaker.wave.2.fill", "Âm thanh", "Sound"),
    (Page::Shelf, "tray.full.fill", "Khay file", "File tray"),
    (Page::Mirror, "camera.fill", "Gương camera", "Camera mirror"),
    (Page::System, "cpu", "Hệ thống", "System"),
];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Music,
    Shelf,
    Mirror,
    Sound,
    System,
}

pub fn body_height() -> f64 {
    if SELECTED.get() == Page::Mirror {
        MIRROR_BODY_HEIGHT
    } else {
        BODY_HEIGHT
    }
}

#[derive(Clone, Copy)]
struct Tabs {
    container: id,
    media: id,
    calendar: id,
    divider: id,
    tray: id,
    mirror: id,
    sound: id,
    system: id,
    notch_height: f64,
    tools: [id; TOOL_SPECS.len()],
    buttons: [id; TAB_SPECS.len()],
}

thread_local! {
    static TABS: Cell<Option<Tabs>> = const { Cell::new(None) };
    static SELECTED: Cell<Page> = const { Cell::new(Page::Music) };
}

unsafe fn place(parent: id, child: id, x: f64, y: f64, width: f64, height: f64) {
    let rect = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
    let _: () = msg_send![child, setFrame:rect];
    let _: () = msg_send![parent, addSubview:child];
}

unsafe fn color(alpha: f64) -> id {
    msg_send![class!(NSColor), colorWithWhite:1.0_f64 alpha:alpha]
}

unsafe fn reveal(t: Tabs) {
    let selected_page = SELECTED.get();
    let height = body_height();
    let _: () =
        msg_send![t.container,setFrameSize:NSSize::new(EXPANDED_WIDTH,height+t.notch_height)];
    for (page, view) in [
        (Page::Music, t.media),
        (Page::Music, t.calendar),
        (Page::Music, t.divider),
        (Page::Shelf, t.tray),
        (Page::Mirror, t.mirror),
        (Page::Sound, t.sound),
        (Page::System, t.system),
    ] {
        let _: () = msg_send![view,setHidden:if page == selected_page {NO} else {YES}];
    }
    for ((page, _, _, _), button) in TAB_SPECS.iter().zip(t.buttons) {
        let selected = *page == selected_page;
        let rect: NSRect = msg_send![button, frame];
        let _: () = msg_send![button,setFrameOrigin:NSPoint::new(rect.origin.x,height+(t.notch_height-TAB_HEIGHT)/2.)];
        let tint = color(if selected { 0.95 } else { 0.45 });
        let _: () = msg_send![button, setContentTintColor:tint];
        let layer: id = msg_send![button, layer];
        let fill: id = msg_send![color(if selected { 0.19 } else { 0.06 }), CGColor];
        let _: () = msg_send![layer, setBackgroundColor:fill];
    }
    for (index, button) in t.tools.into_iter().enumerate() {
        let music_only = index == SLEEP && selected_page != Page::Music;
        let _: () = msg_send![button, setHidden:if music_only {YES} else {NO}];
        let rect: NSRect = msg_send![button, frame];
        let y = if index == SLEEP {
            CONTENT_BOTTOM + PLAYER_TIMER_TOP - TAB_HEIGHT
        } else {
            height + (t.notch_height - TAB_HEIGHT) / 2.
        };
        let _: () = msg_send![button,setFrameOrigin:NSPoint::new(rect.origin.x,y)];
    }
    refresh_awake_button();
    match selected_page {
        Page::Music => {
            media::refresh(t.media);
            calendar::refresh(t.calendar)
        }
        Page::Shelf => tray::refresh(t.tray),
        Page::Mirror => mirror::refresh(t.mirror, t.calendar),
        Page::Sound => sound::refresh(t.sound),
        Page::System => system::refresh(t.system),
    }
}

unsafe fn leave(t: Tabs) {
    match SELECTED.get() {
        Page::Mirror => mirror::hide(t.mirror),
        Page::Sound => sound::hide(t.sound),
        Page::System => system::hide(t.system),
        _ => (),
    }
}

unsafe fn select(view: &Object, t: Tabs, page: Page) {
    if page != SELECTED.get() {
        leave(t);
        SELECTED.set(page);
    }
    let hidden: cocoa::base::BOOL = msg_send![t.container, isHidden];
    crate::resize(view, true);
    if hidden == NO {
        reveal(t);
    }
}

pub extern "C" fn switch_tab(view: &Object, _: Sel, sender: id) {
    if let Some(t) = TABS.get() {
        if let Some(index) = t.buttons.iter().position(|button| *button == sender) {
            unsafe {
                select(view, t, TAB_SPECS[index].0);
            }
        }
    }
}

pub fn refresh_awake_button() {
    let Some(tabs) = TABS.get() else { return };
    unsafe {
        let button = tabs.tools[AWAKE];
        let active = crate::awake::active();
        let tint: id = if active {
            msg_send![class!(NSColor), systemOrangeColor]
        } else {
            msg_send![class!(NSColor), secondaryLabelColor]
        };
        let _: () = msg_send![button,setContentTintColor:tint];
        let title = if active {
            let status = crate::awake::status();
            crate::language::localized(&status, &status)
        } else {
            crate::language::localized(TOOL_SPECS[AWAKE].1, TOOL_SPECS[AWAKE].2)
        };
        let _: () = msg_send![button,setToolTip:title];
    }
}

pub extern "C" fn open_focus(_: &Object, _: Sel, sender: id) {
    unsafe { pop_menu(crate::focus::menu(), sender) }
}

unsafe fn pop_menu(menu: id, sender: id) {
    let _: cocoa::base::BOOL =
        msg_send![menu, popUpMenuPositioningItem:nil atLocation:NSPoint::new(0.,0.) inView:sender];
}

pub extern "C" fn open_tool(_: &Object, _: Sel, sender: id) {
    let Some(tabs) = TABS.get() else { return };
    unsafe {
        let menu = match tabs.tools.iter().position(|button| *button == sender) {
            Some(AWAKE) => crate::awake::menu(),
            Some(FOCUS) => crate::focus::menu(),
            Some(SLEEP) => crate::sleep::menu(),
            _ => return,
        };
        pop_menu(menu, sender);
    }
}

pub unsafe fn is_collapsed() -> bool {
    TABS.get().is_none_or(|tabs| {
        let hidden: cocoa::base::BOOL = msg_send![tabs.container, isHidden];
        hidden == YES
    })
}

pub unsafe fn show(expanded: bool) {
    if let Some(t) = TABS.get() {
        let was_hidden: cocoa::base::BOOL = msg_send![t.container, isHidden];
        let _: () = msg_send![t.container,setHidden:if expanded {NO} else {YES}];
        if expanded && was_hidden == YES {
            reveal(t)
        } else if !expanded && was_hidden == NO {
            leave(t);
        }
    }
}

pub extern "C" fn drag_enter(view: &Object, _: Sel, sender: id) -> usize {
    TABS.get().map_or(0, |t| unsafe {
        let operation: usize = msg_send![t.tray, draggingEntered:sender];
        if operation != 0 {
            select(view, t, Page::Shelf);
        }
        operation
    })
}

pub extern "C" fn drop_files(_: &Object, _: Sel, sender: id) -> cocoa::base::BOOL {
    TABS.get().map_or(NO, |t| unsafe {
        msg_send![t.tray, performDragOperation:sender]
    })
}

pub unsafe fn install(view: id, notch_height: f64) {
    let file_url = NSString::alloc(nil).init_str("public.file-url");
    let types: id = msg_send![class!(NSArray), arrayWithObject:file_url];
    let _: () = msg_send![view, registerForDraggedTypes:types];
    let container: id = msg_send![class!(NSView), new];
    place(
        view,
        container,
        0.,
        0.,
        EXPANDED_WIDTH,
        BODY_HEIGHT + notch_height,
    );
    let music = media::make();
    let dates = calendar::make();
    let shelf = tray::make();
    let divider: id = msg_send![class!(NSView), new];
    place(
        container,
        music,
        BODY_INSET,
        CONTENT_BOTTOM,
        MEDIA_WIDTH,
        CONTENT_HEIGHT,
    );
    place(
        container,
        divider,
        BODY_INSET + MEDIA_WIDTH,
        CONTENT_BOTTOM,
        DIVIDER_WIDTH,
        CONTENT_HEIGHT,
    );
    let _: () = msg_send![divider,setWantsLayer:YES];
    let layer: id = msg_send![divider, layer];
    let fill: id = msg_send![color(0.08), CGColor];
    let _: () = msg_send![layer,setBackgroundColor:fill];
    place(
        container,
        dates,
        BODY_INSET + MEDIA_WIDTH + DIVIDER_WIDTH,
        CONTENT_BOTTOM,
        CONTENT_WIDTH - MEDIA_WIDTH - DIVIDER_WIDTH,
        CONTENT_HEIGHT,
    );
    place(
        container,
        shelf,
        BODY_INSET,
        CONTENT_BOTTOM,
        CONTENT_WIDTH,
        CONTENT_HEIGHT,
    );
    let mirror = mirror::make();
    let sound = sound::make();
    let system = system::make();
    for (child, height) in [
        (mirror, CONTENT_HEIGHT + MIRROR_BODY_HEIGHT - BODY_HEIGHT),
        (sound, CONTENT_HEIGHT),
        (system, CONTENT_HEIGHT),
    ] {
        place(
            container,
            child,
            BODY_INSET,
            CONTENT_BOTTOM,
            CONTENT_WIDTH,
            height,
        );
    }
    let mut buttons = [nil; TAB_SPECS.len()];
    for (i, (_, symbol, vi, en)) in TAB_SPECS.into_iter().enumerate() {
        let title = crate::language::localized(vi, en);
        let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:NSString::alloc(nil).init_str(symbol) accessibilityDescription:title];
        let button: id =
            msg_send![class!(NSButton),buttonWithImage:image target:view action:sel!(switchTab:)];
        let _: () = msg_send![button,setBordered:NO];
        let _: () = msg_send![button,setToolTip:title];
        let _: () = msg_send![button,setWantsLayer:YES];
        let layer: id = msg_send![button, layer];
        let _: () = msg_send![layer,setCornerRadius:TAB_HEIGHT/2.];
        place(
            container,
            button,
            HEADER_INSET + (TAB_WIDTH + TAB_GAP) * i as f64,
            BODY_HEIGHT + (notch_height - TAB_HEIGHT) / 2.,
            TAB_WIDTH,
            TAB_HEIGHT,
        );
        buttons[i] = button;
    }
    let mut tools = [nil; TOOL_SPECS.len()];
    for (index, (symbol, vi, en)) in TOOL_SPECS.into_iter().enumerate() {
        let title = crate::language::localized(vi, en);
        let name = NSString::alloc(nil).init_str(symbol);
        let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:name accessibilityDescription:title];
        let _: () = msg_send![name, release];
        let button: id =
            msg_send![class!(NSButton), buttonWithImage:image target:view action:sel!(openTool:)];
        let _: () = msg_send![button,setBordered:NO];
        let _: () = msg_send![button,setToolTip:title];
        let _: () = msg_send![button,setAccessibilityLabel:title];
        let x = if index == SLEEP {
            BODY_INSET + MEDIA_WIDTH - TAB_WIDTH
        } else {
            EXPANDED_WIDTH - HEADER_INSET - TAB_WIDTH - index as f64 * (TAB_WIDTH + TAB_GAP)
        };
        place(container, button, x, BODY_HEIGHT, TAB_WIDTH, TAB_HEIGHT);
        tools[index] = button;
    }
    TABS.set(Some(Tabs {
        tools,
        container,
        media: music,
        calendar: dates,
        divider,
        tray: shelf,
        mirror,
        sound,
        system,
        notch_height,
        buttons,
    }));
    show(false);
}

use crate::{calendar, media, tray, BODY_HEIGHT, EXPANDED_WIDTH};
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

#[derive(Clone, Copy)]
struct Tabs {
    container: id,
    media: id,
    calendar: id,
    divider: id,
    tray: id,
    buttons: [id; 2],
}

thread_local! {
    static TABS: Cell<Option<Tabs>> = const { Cell::new(None) };
    static SHELF_SELECTED: Cell<bool> = const { Cell::new(false) };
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
    let shelf = SHELF_SELECTED.get();
    for view in [t.media, t.calendar, t.divider] {
        let _: () = msg_send![view, setHidden:if shelf { YES } else { NO }];
    }
    let _: () = msg_send![t.tray, setHidden:if shelf { NO } else { YES }];
    for (index, button) in t.buttons.into_iter().enumerate() {
        let selected = index == usize::from(shelf);
        let tint = color(if selected { 0.95 } else { 0.45 });
        let _: () = msg_send![button, setContentTintColor:tint];
        let layer: id = msg_send![button, layer];
        let fill: id = msg_send![color(if selected { 0.19 } else { 0.06 }), CGColor];
        let _: () = msg_send![layer, setBackgroundColor:fill];
    }
    if shelf {
        tray::refresh(t.tray)
    } else {
        media::refresh(t.media);
        calendar::refresh(t.calendar)
    }
}

pub extern "C" fn switch_tab(_: &Object, _: Sel, sender: id) {
    if let Some(t) = TABS.get() {
        SHELF_SELECTED.set(sender == t.buttons[1]);
        unsafe { reveal(t) }
    }
}

pub unsafe fn show(expanded: bool) {
    if let Some(t) = TABS.get() {
        let was_hidden: cocoa::base::BOOL = msg_send![t.container, isHidden];
        let _: () = msg_send![t.container,setHidden:if expanded {NO} else {YES}];
        if expanded && was_hidden == YES {
            reveal(t)
        }
    }
}

pub extern "C" fn drag_enter(view: &Object, _: Sel, sender: id) -> usize {
    TABS.get().map_or(0, |t| unsafe {
        let operation: usize = msg_send![t.tray, draggingEntered:sender];
        if operation != 0 {
            SHELF_SELECTED.set(true);
            crate::resize(view, true);
            reveal(t);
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
    let mut buttons = [nil; 2];
    for (i, (symbol, name)) in [
        ("music.note", "Music and calendar"),
        ("tray.full.fill", "File shelf"),
    ]
    .into_iter()
    .enumerate()
    {
        let title = NSString::alloc(nil).init_str(name);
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
    TABS.set(Some(Tabs {
        container,
        media: music,
        calendar: dates,
        divider,
        tray: shelf,
        buttons,
    }));
    show(false);
}

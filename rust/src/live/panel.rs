use super::*;

const CONTENT_W: f64 = 580.;
const SIDE: f64 = 10.;
const ROW: f64 = 39.;
const GAP: f64 = 4.;
const HEAD: f64 = 24.;
const CHIP_X: f64 = 142.;
const CHIP_W: f64 = 64.;
const CHIP_H: f64 = 22.;
const GLYPH: f64 = 24.;
const FONT: f64 = 12.;
const SMALL: f64 = 10.;
const REMOVE_W: f64 = 26.;
const VALUE_W: f64 = 76.;
thread_local! {static CHIP:Cell<id>=const{Cell::new(nil)};static PANEL:Cell<id>=const{Cell::new(nil)};}
unsafe fn put(parent: id, child: id, f: NSRect) {
    let _: () = msg_send![child,setFrame:f];
    let _: () = msg_send![parent,addSubview:child];
}
unsafe fn button(title: id, action: Sel) -> id {
    let b: id = msg_send![class!(NSButton),buttonWithTitle:title target:target() action:action];
    let _: () = msg_send![b,setBordered:NO];
    b
}
unsafe fn key_on(button: id, key: &str) {
    let c: id = msg_send![button, cell];
    let _: () = msg_send![c,setRepresentedObject:ns(key)];
}
pub(super) unsafe fn key(b: id) -> String {
    let c: id = msg_send![b, cell];
    let s: id = msg_send![c, representedObject];
    if s == nil {
        return String::new();
    }
    let bytes: *const std::ffi::c_char = msg_send![s, UTF8String];
    std::ffi::CStr::from_ptr(bytes)
        .to_string_lossy()
        .into_owned()
}
unsafe fn label(parent: id, value: id, f: NSRect, bold: bool, size: f64, color: id) {
    let l: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let _: () = msg_send![l,setTextColor:color];
    let _: () = msg_send![l,setFont:font];
    let c: id = msg_send![l, cell];
    let _: () = msg_send![c,setLineBreakMode:4usize];
    put(parent, l, f)
}
pub unsafe fn install(root: id) {
    let chip = button(ns(""), sel!(togglePanel:));
    let help = text(CHECKBOX_TITLE.0, CHECKBOX_TITLE.1);
    let _: () = msg_send![chip,setAccessibilityLabel:help];
    let _: () = msg_send![chip,setToolTip:help];
    let _: () = msg_send![chip,setImagePosition:2usize];
    let _: () = msg_send![root,addSubview:chip];
    CHIP.set(chip);
    let panel: id = msg_send![class!(NSView), new];
    let _: () = msg_send![root,addSubview:panel];
    PANEL.set(panel);
    let _: () = msg_send![panel, release];
    let _: () = msg_send![panel,setHidden:YES];
    let _: () = msg_send![chip,setHidden:YES];
}
unsafe fn row(doc: id, a: &model::Activity, y: f64) {
    let width = CONTENT_W - SIDE * 2.;
    let box_: id = msg_send![class!(NSView), new];
    put(doc, box_, rect(0., y, width, ROW));
    let _: () = msg_send![box_,setWantsLayer:YES];
    let layer: id = msg_send![box_, layer];
    let shade: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.08f64];
    let fill: id = msg_send![shade, CGColor];
    let _: () = msg_send![layer,setBackgroundColor:fill];
    let _: () = msg_send![layer,setCornerRadius:SIDE];
    if a.ended {
        let _: () = msg_send![box_,setAlphaValue:0.75f64];
    }
    let img: id = msg_send![class!(NSImageView),imageViewWithImage:activity_image(a)];
    let ink = tint(&a.tone);
    let _: () = msg_send![img,setContentTintColor:ink];
    put(box_, img, rect(SIDE, (ROW - GLYPH) / 2., GLYPH, GLYPH));
    let lead = SIDE * 2. + GLYPH;
    let right = width - REMOVE_W - VALUE_W;
    let white: id = msg_send![class!(NSColor), whiteColor];
    let grey: id = msg_send![class!(NSColor), lightGrayColor];
    let title = if a.app.is_empty() {
        a.title.clone()
    } else {
        format!("{} · {}", a.title, a.app)
    };
    label(
        box_,
        ns(&title),
        rect(lead, ROW / 2. - 1., right - lead, FONT + 5.),
        true,
        FONT,
        white,
    );
    label(
        box_,
        ns(&a.state),
        rect(lead, 2., right - lead, FONT + 3.),
        false,
        SMALL,
        grey,
    );
    label(
        box_,
        ns(&a.compact(now(), language::is_vietnamese())),
        rect(right, (ROW - FONT) / 2. - 1., VALUE_W, FONT + 5.),
        true,
        FONT,
        ink,
    );
    if !a.open.is_empty() {
        let b = button(ns(""), sel!(openActivity:));
        let c: id = msg_send![b, cell];
        let _: () = msg_send![c,setTransparent:YES];
        let _: () = msg_send![b,setAccessibilityLabel:ns(&a.title)];
        key_on(b, &a.id);
        put(box_, b, rect(0., 0., width - REMOVE_W, ROW));
    }
    let remove = button(ns("×"), sel!(clearActivity:));
    let _: () = msg_send![remove,setAccessibilityLabel:text("Gỡ khỏi notch","Remove from notch")];
    let _: () = msg_send![remove,setContentTintColor:grey];
    key_on(remove, &a.id);
    put(box_, remove, rect(width - REMOVE_W, 0., REMOVE_W, ROW));
    let _: () = msg_send![box_, release];
}
pub unsafe fn layout(baseline: f64, body: f64) {
    let chip = CHIP.get();
    if chip == nil {
        return;
    }
    let panel = PANEL.get();
    let _: () = msg_send![chip,setHidden:!active()];
    let _: () = msg_send![panel,setHidden:!opened()];
    MODEL.with_borrow(|m| {
        let Some(a) = m.primary() else { return };
        let v = a.compact(now(), language::is_vietnamese());
        let name = if m.list().len() > 1 {
            format!("{v} +{}", m.list().len() - 1)
        } else {
            v
        };
        let _: () = msg_send![chip,setTitle:ns(&name)];
        let _: () = msg_send![chip,setImage:activity_image(a)];
        let _: () = msg_send![chip,setContentTintColor:tint(&a.tone)];
        let _: () = msg_send![chip,setFrame:rect(CHIP_X,baseline,CHIP_W,CHIP_H)];
        if !opened() {
            return;
        }
        let _: () = msg_send![panel,setFrame:rect(SIDE*2.,SIDE,CONTENT_W,body-SIDE)];
        let children: id = msg_send![panel, subviews];
        let old: id = msg_send![children, copy];
        let _: () = msg_send![old,makeObjectsPerformSelector:sel!(removeFromSuperview)];
        let _: () = msg_send![old, release];
        let height = body - SIDE;
        let white: id = msg_send![class!(NSColor), whiteColor];
        label(
            panel,
            text(CHECKBOX_TITLE.0, CHECKBOX_TITLE.1),
            rect(SIDE, height - HEAD, CONTENT_W / 2., HEAD - GAP),
            true,
            FONT,
            white,
        );
        let clear = button(text("Gỡ hết", "Clear all"), sel!(clearActivity:));
        let _: () = msg_send![clear,setContentTintColor:white];
        put(
            panel,
            clear,
            rect(CONTENT_W - VALUE_W, height - HEAD, VALUE_W, HEAD),
        );
        let scroll: id = msg_send![class!(NSScrollView), new];
        let _: () = msg_send![scroll,setDrawsBackground:NO];
        let _: () = msg_send![scroll,setHasVerticalScroller:YES];
        let _: () = msg_send![scroll,setAutohidesScrollers:YES];
        put(
            panel,
            scroll,
            rect(SIDE, 0., CONTENT_W - SIDE * 2., height - HEAD),
        );
        let doc: id = msg_send![class!(NSView), new];
        let total = (m.list().len() as f64 * (ROW + GAP)).max(height - HEAD);
        let _: () = msg_send![doc,setFrame:rect(0.,0.,CONTENT_W-SIDE*2.,total)];
        for (i, item) in m.list().iter().rev().enumerate() {
            row(doc, item, total - ROW - i as f64 * (ROW + GAP))
        }
        let _: () = msg_send![scroll,setDocumentView:doc];
        let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,total)];
        let _: () = msg_send![doc, release];
        let _: () = msg_send![scroll, release];
    })
}

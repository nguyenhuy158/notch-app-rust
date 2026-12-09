use super::*;
use std::cell::Cell;
const WIDTH: f64 = 740.;
const HEIGHT: f64 = 552.;
const MARGIN: f64 = 18.;
const GAP: f64 = 6.;
const CHIP_H: f64 = 27.;
const LABEL_H: f64 = 23.;
const PASTE: &str = "dev.nguyenhuy158.roost.layout-action";
thread_local! {static WINDOW:Cell<id>=const{Cell::new(nil)};}
fn zone(slot: Area) -> NSRect {
    let half = (WIDTH - 3. * MARGIN) / 2.;
    match slot {
        Area::Left => rect(MARGIN, 335., half, 125.),
        Area::Right => rect(2. * MARGIN + half, 335., half, 125.),
        Area::Toolbar => rect(MARGIN, 184., WIDTH - 2. * MARGIN, 137.),
        Area::Unused => rect(MARGIN, 25., WIDTH - 2. * MARGIN, 145.),
    }
}
unsafe fn title(root: id, value: id, x: f64, y: f64, size: f64) {
    let t: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:size];
    let _: () = msg_send![t,setFont:font];
    let _: () = msg_send![t,setFrame:rect(x,y,WIDTH-MARGIN,LABEL_H+4.)];
    let _: () = msg_send![root,addSubview:t];
}
fn point_inside(r: NSRect, p: NSPoint) -> bool {
    crate::display::contains(r, p)
}
extern "C" fn show(_: &Object, _: Sel, _: id) {
    unsafe {
        if WINDOW.get() == nil {
            let w: id = msg_send![class!(NSWindow), alloc];
            let w: id = msg_send![w,initWithContentRect:rect(0.,0.,WIDTH,HEIGHT) styleMask:3usize backing:2usize defer:NO];
            let _: () = msg_send![w,setReleasedWhenClosed:NO];
            let root: id = msg_send![target_class(), new];
            let _: () = msg_send![w,setContentView:root];
            let _: () = msg_send![root, release];
            let list: id = msg_send![class!(NSArray),arrayWithObject:ns(PASTE)];
            let _: () = msg_send![root,registerForDraggedTypes:list];
            let _: () = msg_send![w, center];
            WINDOW.set(w);
        }
        refresh();
        let _: () = msg_send![WINDOW.get(),makeKeyAndOrderFront:nil];
    }
}
extern "C" fn reset(_: &Object, _: Sel, _: id) {
    unsafe {
        layout::save(layout::Layout::default());
    }
}
extern "C" fn down(_: &Object, _: Sel, _: id) {}
extern "C" fn dragged(chip: &Object, _: Sel, event: id) {
    unsafe {
        let index: usize = msg_send![chip, tag];
        let Some(action) = Action::ALL.get(index) else {
            return;
        };
        let pb: id = msg_send![class!(NSPasteboardItem), new];
        let _: BOOL = msg_send![pb,setString:ns(action.spec().0) forType:ns(PASTE)];
        let drag: id = msg_send![class!(NSDraggingItem), alloc];
        let drag: id = msg_send![drag,initWithPasteboardWriter:pb];
        let _: () = msg_send![pb, release];
        let bounds: NSRect = msg_send![chip, bounds];
        let rep: id = msg_send![chip,bitmapImageRepForCachingDisplayInRect:bounds];
        let _: () = msg_send![chip,cacheDisplayInRect:bounds toBitmapImageRep:rep];
        let image: id = msg_send![class!(NSImage), alloc];
        let image: id = msg_send![image,initWithSize:bounds.size];
        let _: () = msg_send![image,addRepresentation:rep];
        let _: () = msg_send![drag,setDraggingFrame:bounds contents:image];
        let items: id = msg_send![class!(NSArray),arrayWithObject:drag];
        let _: id = msg_send![chip,beginDraggingSessionWithItems:items event:event source:chip];
        let _: () = msg_send![image, release];
        let _: () = msg_send![drag, release];
    }
}
extern "C" fn operation(_: &Object, _: Sel, _: id, context: isize) -> usize {
    if context == 1 {
        16
    } else {
        0
    }
}
unsafe fn destination(root: &Object, event: id) -> Option<(Action, Area, Option<Action>)> {
    let source: id = msg_send![event, draggingSource];
    if source == nil {
        return None;
    }
    let ours: BOOL = msg_send![source,isKindOfClass:chip_class()];
    if ours != YES {
        return None;
    }
    let idx: usize = msg_send![source, tag];
    let action = *Action::ALL.get(idx)?;
    let mouse: NSPoint = msg_send![event, draggingLocation];
    let p: NSPoint = msg_send![root,convertPoint:mouse fromView:nil];
    let slot = Area::ALL.into_iter().find(|s| point_inside(zone(*s), p))?;
    let subs: id = msg_send![root, subviews];
    let count: usize = msg_send![subs, count];
    let before = (0..count).find_map(|i| {
        let v: id = msg_send![subs,objectAtIndex:i];
        let ours: BOOL = msg_send![v,isKindOfClass:chip_class()];
        if ours != YES {
            return None;
        }
        let f: NSRect = msg_send![v, frame];
        if !point_inside(f, p) {
            return None;
        }
        let idx: usize = msg_send![v, tag];
        Action::ALL.get(idx).copied()
    });
    Some((action, slot, before))
}
extern "C" fn validate(root: &Object, _: Sel, event: id) -> usize {
    unsafe {
        destination(root, event)
            .and_then(|(a, s, b)| layout::current().place(a, s, b))
            .map_or(0, |_| 16)
    }
}
extern "C" fn drop_at(root: &Object, _: Sel, event: id) -> BOOL {
    unsafe {
        if let Some(l) =
            destination(root, event).and_then(|(a, s, b)| layout::current().place(a, s, b))
        {
            layout::save(l);
            YES
        } else {
            NO
        }
    }
}
extern "C" fn menu(chip: &Object, _: Sel, _: id) {
    unsafe {
        let idx: usize = msg_send![chip, tag];
        let Some(action) = Action::ALL.get(idx) else {
            return;
        };
        let m: id = msg_send![class!(NSMenu), new];
        for slot in Area::ALL {
            let i: id = msg_send![m,addItemWithTitle:slot.title() action:sel!(moveAction:) keyEquivalent:ns("")];
            let _: () = msg_send![i,setTarget:chip];
            let _: () = msg_send![i,setTag:slot as usize];
            let enabled = layout::current().place(*action, slot, None).is_some();
            let _: () = msg_send![i,setEnabled:if enabled{YES}else{NO}];
        }
        let _: () = msg_send![m,setAutoenablesItems:NO];
        let _: BOOL =
            msg_send![m,popUpMenuPositioningItem:nil atLocation:NSPoint::new(0.,0.) inView:chip];
        let _: () = msg_send![m, release];
    }
}
extern "C" fn menu_move(chip: &Object, _: Sel, entry: id) {
    unsafe {
        let src: usize = msg_send![chip, tag];
        let dst: usize = msg_send![entry, tag];
        if let (Some(a), Some(s)) = (Action::ALL.get(src), Area::ALL.get(dst)) {
            if let Some(l) = layout::current().place(*a, *s, None) {
                layout::save(l);
            }
        }
    }
}
unsafe fn chip_class() -> &'static Class {
    Class::get("RoostActionLayoutChip").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostActionLayoutChip", class!(NSButton)).unwrap();
        for (sel, f) in [
            (sel!(mouseDown:), down as extern "C" fn(&Object, Sel, id)),
            (sel!(mouseDragged:), dragged),
            (sel!(mouseUp:), menu),
            (sel!(actionMenu:), menu),
            (sel!(moveAction:), menu_move),
        ] {
            c.add_method(sel, f);
        }
        c.add_method(
            sel!(draggingSession:sourceOperationMaskForDraggingContext:),
            operation as extern "C" fn(&Object, Sel, id, isize) -> usize,
        );
        c.register()
    })
}
unsafe fn target_class() -> &'static Class {
    Class::get("RoostActionLayoutEditor").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostActionLayoutEditor", class!(NSView)).unwrap();
        c.add_method(
            sel!(draggingEntered:),
            validate as extern "C" fn(&Object, Sel, id) -> usize,
        );
        c.add_method(
            sel!(draggingUpdated:),
            validate as extern "C" fn(&Object, Sel, id) -> usize,
        );
        c.add_method(
            sel!(performDragOperation:),
            drop_at as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        c.add_method(
            sel!(resetActions:),
            reset as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    })
}
pub(super) unsafe fn refresh() {
    let w = WINDOW.get();
    if w == nil {
        return;
    }
    let header = l("Bố trí nút", "Action layout");
    let _: () = msg_send![w,setTitle:header];
    let root: id = msg_send![w, contentView];
    let subs: id = msg_send![root, subviews];
    let count: usize = msg_send![subs, count];
    for i in (0..count).rev() {
        let sub: id = msg_send![subs,objectAtIndex:i];
        let _: () = msg_send![sub, removeFromSuperview];
    }
    title(root, header, MARGIN, HEIGHT - 44., 21.);
    let hint = l(
        "Kéo để di chuyển hoặc đổi thứ tự. Mỗi cột chứa tối đa ba nút.",
        "Drag to move or reorder. Each side column holds up to three actions.",
    );
    title(root, hint, MARGIN, HEIGHT - 78., 12.);
    let reset: id = msg_send![class!(NSButton),buttonWithTitle:l("Mặc định","Reset") target:root action:sel!(resetActions:)];
    let _: () = msg_send![reset,setFrame:rect(WIDTH-MARGIN-90.,HEIGHT-45.,90.,28.)];
    let _: () = msg_send![root,addSubview:reset];
    let saved = layout::current();
    for slot in Area::ALL {
        let r = zone(slot);
        let box_: id = msg_send![class!(NSBox), new];
        let _: () = msg_send![box_,setTitle:slot.title()];
        let _: () = msg_send![box_,setFrame:r];
        let _: () = msg_send![root,addSubview:box_];
        let _: () = msg_send![box_, release];
        let columns = if matches!(slot, Area::Left | Area::Right) {
            1
        } else {
            4
        };
        let width = (r.size.width - 2. * MARGIN - (columns - 1) as f64 * GAP) / columns as f64;
        for (j, a) in saved.items(slot).into_iter().enumerate() {
            let b: id = msg_send![chip_class(), new];
            let _: () = msg_send![b,setBezelStyle:1usize];
            let _: () = msg_send![b,setTitle:a.title()];
            let _: () = msg_send![b,setAccessibilityLabel:a.title()];
            let _: () = msg_send![b,setTag:a as usize];
            let _: () = msg_send![b,setTarget:b];
            let _: () = msg_send![b,setAction:sel!(actionMenu:)];
            let img: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns(a.spec().3) accessibilityDescription:nil];
            let _: () = msg_send![b,setImage:img];
            let _: () = msg_send![b,setImagePosition:2usize];
            if !a.supported() {
                let _: () = msg_send![b,setAlphaValue:0.55f64];
                let _: () = msg_send![b,setToolTip:l("Chưa có trong bản Rust","Not available in this Rust build")];
            }
            let x = r.origin.x + MARGIN + (j % columns) as f64 * (width + GAP);
            let y = r.origin.y + r.size.height
                - LABEL_H
                - CHIP_H
                - (j / columns) as f64 * (CHIP_H + GAP);
            let _: () = msg_send![b,setFrame:rect(x,y,width,CHIP_H)];
            let _: () = msg_send![root,addSubview:b];
            let _: () = msg_send![b, release];
        }
    }
}
pub(crate) unsafe fn setting(root: id, f: NSRect) {
    let cls = Class::get("RoostOpenActionLayout").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostOpenActionLayout", class!(NSButton)).unwrap();
        c.add_method(
            sel!(showActionLayout:),
            show as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let b: id = msg_send![cls, new];
    let _: () = msg_send![b,setBezelStyle:1usize];
    let _: () = msg_send![b,setTitle:l("Bố trí nút…","Action layout…")];
    let _: () = msg_send![b,setTarget:b];
    let _: () = msg_send![b,setAction:sel!(showActionLayout:)];
    let _: () = msg_send![b,setFrame:f];
    let _: () = msg_send![root,addSubview:b];
    let _: () = msg_send![b, release];
}

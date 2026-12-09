use super::*;
use std::{cell::RefCell, collections::BTreeMap};
thread_local! {static SLOTS:RefCell<BTreeMap<u32,Slot>>=const{RefCell::new(BTreeMap::new())};}
struct Slot {
    panel: id,
    view: id,
    label: id,
    wings: wings::Wings,
}
unsafe fn screens() -> Vec<(u32, id)> {
    let screens: id = msg_send![class!(NSScreen), screens];
    let n: usize = msg_send![screens, count];
    (0..n)
        .map(|i| {
            let screen: id = msg_send![screens,objectAtIndex:i];
            (minimal::number(screen), screen)
        })
        .collect()
}
pub(crate) unsafe fn connected(screen: id) -> bool {
    screen != nil && screens().iter().any(|(i, _)| *i == minimal::number(screen))
}
unsafe fn active(view: &Object) -> Option<id> {
    if !tabs::is_collapsed() {
        return None;
    }
    let (root, _) = WING.get()?;
    let window: id = msg_send![view, window];
    let screen: id = msg_send![window, screen];
    if screen == nil {
        return None;
    }
    resize_selected_on(&*root, false, screen);
    Some(root)
}
extern "C" fn hit(this: &Object, _: Sel, _: NSPoint) -> id {
    this as *const _ as id
}
extern "C" fn click(v: &Object, _: Sel, event: id) {
    unsafe {
        if let Some(root) = active(v) {
            opening::click(&*root, sel!(mouseDown:), event);
        }
    }
}
extern "C" fn entered(v: &Object, _: Sel, event: id) -> usize {
    unsafe {
        active(v).map_or(0, |root| {
            tabs::drag_enter(&*root, sel!(draggingEntered:), event)
        })
    }
}
impl Slot {
    unsafe fn new() -> Self {
        let cls = Class::get("RoostSecondaryDisplay").unwrap_or_else(|| {
            let mut c = ClassDecl::new("RoostSecondaryDisplay", class!(NSView)).unwrap();
            c.add_ivar::<u8>(pill::SHAPE);
            c.add_method(
                sel!(drawRect:),
                draw_notch as extern "C" fn(&Object, Sel, NSRect),
            );
            c.add_method(
                sel!(hitTest:),
                hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
            );
            c.add_method(sel!(mouseDown:), click as extern "C" fn(&Object, Sel, id));
            c.add_method(
                sel!(acceptsFirstMouse:),
                opening::first_mouse as extern "C" fn(&Object, Sel, id) -> cocoa::base::BOOL,
            );
            c.add_method(
                sel!(draggingEntered:),
                entered as extern "C" fn(&Object, Sel, id) -> usize,
            );
            c.add_method(
                sel!(draggingExited:),
                tabs::drag_exit as extern "C" fn(&Object, Sel, id),
            );
            c.add_method(
                sel!(performDragOperation:),
                tabs::drop_files as extern "C" fn(&Object, Sel, id) -> cocoa::base::BOOL,
            );
            c.add_method(
                sel!(openFocus:),
                tabs::open_focus as extern "C" fn(&Object, Sel, id),
            );
            c.register()
        });
        let view: id = msg_send![cls, new];
        let bounds: NSRect = msg_send![view, bounds];
        let panel = notch_panel(bounds, view);
        let label = focus_label(view);
        let wings = wings::make(view, panel);
        let _: () = msg_send![view,registerForDraggedTypes:tray::registered_types()];
        let _: () = msg_send![view, release];
        Self {
            panel,
            view,
            label,
            wings,
        }
    }
    unsafe fn show(&self, screen: id, main_label: id, focus: bool) {
        let minimal = minimal::covered(screen);
        let closed = collapsed(screen);
        let mut size = closed;
        if !minimal {
            size.width +=
                2. * wings::width(closed.height, focus) + crate::pet::width(closed.height);
        }
        let mut f = pill::layout(self.view, screen, size);
        if !minimal {
            f.origin.x += crate::pet::width(closed.height) / 2.;
        }
        let _: () = msg_send![self.panel,setFrame:f display:YES];
        let cut: NSRect = msg_send![screen, auxiliaryTopLeftArea];
        let _: () =
            msg_send![self.panel,setAlphaValue:if minimal&&cut.size.height<=0.{0f64}else{1f64}];
        let _: () = msg_send![self.label,setHidden:if !minimal&&focus{NO}else{YES}];
        if focus {
            let title: id = msg_send![main_label, title];
            let icon: id = msg_send![main_label, image];
            let color: id = msg_send![main_label, contentTintColor];
            let font: id = msg_send![main_label, font];
            let _: () = msg_send![self.label,setTitle:title];
            let _: () = msg_send![self.label,setImage:icon];
            let _: () = msg_send![self.label,setContentTintColor:color];
            let _: () = msg_send![self.label,setFont:font];
            let _: () = msg_send![self.label,setFrame:NSRect::new(NSPoint::new(wings::focus_x(size.width-crate::pet::width(closed.height)),(closed.height-WING_LABEL_HEIGHT)/2.),NSSize::new(WING_WIDTH-SHOULDERS_WIDTH,WING_LABEL_HEIGHT))];
        }
        let _: () = msg_send![self.view,setNeedsDisplay:YES];
        let _: () = msg_send![self.panel, orderFrontRegardless];
        wings::replica(&self.wings, f, closed.height, minimal, focus);
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        unsafe {
            wings::remove(&self.wings);
            let _: () = msg_send![self.panel,orderOut:nil];
            let _: () = msg_send![self.panel, release];
        }
    }
}
pub(crate) fn with_pets(f: impl Fn(&crate::pet::Mascot)) { SLOTS.with_borrow(|slots| { for slot in slots.values() { f(&slot.wings.pet); } }); }
pub(crate) unsafe fn refresh() {
    if let Some((view, _)) = WING.get() {
        let panel: id = msg_send![view, window];
        let screen: id = msg_send![panel, screen];
        sync(screen);
    }
}
pub(crate) unsafe fn sync(active_screen: id) {
    let Some((_, label)) = WING.get() else { return };
    if !all() {
        SLOTS.with_borrow_mut(|s| s.clear());
        return;
    }
    if active_screen == nil {
        return;
    }
    let current = minimal::number(active_screen);
    let desired: Vec<_> = screens()
        .into_iter()
        .filter(|(id, _)| *id != current)
        .collect();
    SLOTS.with_borrow_mut(|slots| {
        let mut spare = std::mem::take(slots);
        for (id, _) in &desired {
            if let Some(slot) = spare.remove(id) {
                slots.insert(*id, slot);
            }
        }
        let focus = crate::input_source::peek().is_none() && focus::remaining_minutes().is_some();
        for (id, screen) in desired {
            let s = slots.entry(id).or_insert_with(|| {
                spare
                    .pop_first()
                    .map(|(_, slot)| slot)
                    .unwrap_or_else(|| Slot::new())
            });
            s.show(screen, label, focus);
        }
    });
}

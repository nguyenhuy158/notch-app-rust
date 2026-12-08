mod drag;
pub(crate) mod minimal;
pub(crate) mod pill;
pub(crate) mod slots;
use super::*;
use block::ConcreteBlock;
use std::cell::Cell;

const KEY: &str = "displayMode";
const NOTCH: usize = 0;
const PRIMARY: usize = 3;
const POINTER: usize = 2;
const ALL: usize = 1;
const MOVE_AND_LEFT_DRAG: usize = 1 << 5 | 1 << 6;
pub const CHOICES: [(&str, &str, &str); 4] = [
    ("notch", "Màn hình có tai thỏ", "Display with a notch"),
    ("all", "Tất cả màn hình (đồng bộ)", "All screens (synced)"),
    ("mouse", "Màn hình có con trỏ", "Display with the pointer"),
    ("main", "Màn hình chính", "Main display"),
];
thread_local! {
    static MONITORS: Cell<(id,id)> = const {Cell::new((nil,nil))};
}
unsafe fn ns(s: &str) -> id {
    let value = NSString::alloc(nil).init_str(s);
    msg_send![value, autorelease]
}
pub unsafe fn choice() -> usize {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let saved: id = msg_send![defaults,stringForKey:ns(KEY)];
    if saved == nil {
        return NOTCH;
    }
    CHOICES
        .iter()
        .position(|(key, _, _)| {
            let same: cocoa::base::BOOL = msg_send![saved,isEqualToString:ns(key)];
            same == YES
        })
        .unwrap_or(NOTCH)
}
pub extern "C" fn choose(sender: &Object, _: Sel, _: id) {
    unsafe {
        let i: isize = msg_send![sender, indexOfSelectedItem];
        let Some((key, _, _)) = CHOICES.get(i as usize) else {
            return;
        };
        let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![defaults,setObject:ns(key) forKey:ns(KEY)];
        if let Some((view, _)) = WING.get() {
            displays_changed(&*view, sel!(notchDisplaysChanged:), nil);
        }
    }
}
pub fn contains(bounds: NSRect, point: NSPoint) -> bool {
    (bounds.origin.x..bounds.origin.x + bounds.size.width).contains(&point.x)
        && (bounds.origin.y..bounds.origin.y + bounds.size.height).contains(&point.y)
}
pub unsafe fn all() -> bool {
    choice() == ALL
}
pub unsafe fn target() -> id {
    let mode = choice();
    let screens: id = msg_send![class!(NSScreen), screens];
    if mode == PRIMARY {
        return msg_send![screens, firstObject];
    }
    let count: usize = msg_send![screens, count];
    let pointer: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    preferred_display(
        (0..count).map(|i| {
            let s: id = msg_send![screens,objectAtIndex:i];
            s
        }),
        |screen| {
            if mode == POINTER || mode == ALL {
                return contains(screen.frame(), pointer);
            }
            let left: NSRect = msg_send![screen, auxiliaryTopLeftArea];
            left.size.height > 0.
        },
    )
    .unwrap_or(nil)
}
unsafe fn moved() {
    let Some((view, _)) = WING.get() else { return };
    if !tabs::is_collapsed() {
        return;
    }
    let panel: id = msg_send![view, window];
    let screen: id = msg_send![panel, screen];
    let point: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    if screen != nil && contains(screen.frame(), point) {
        return;
    }
    let next = target();
    if next != screen {
        resize_selected_on(&*view, false, next);
    }
}
pub unsafe fn observe() {
    let screens: id = msg_send![class!(NSScreen), screens];
    let n: usize = msg_send![screens, count];
    let (global, local) = MONITORS.get();
    let watch = n > 1 && matches!(choice(), POINTER | ALL);
    if watch && global == nil && local == nil {
        let outside = ConcreteBlock::new(|_: id| moved()).copy();
        let inside = ConcreteBlock::new(|event: id| {
            moved();
            event
        })
        .copy();
        let global: id = msg_send![class!(NSEvent),addGlobalMonitorForEventsMatchingMask:MOVE_AND_LEFT_DRAG handler:&*outside];
        let local: id = msg_send![class!(NSEvent),addLocalMonitorForEventsMatchingMask:MOVE_AND_LEFT_DRAG handler:&*inside];
        MONITORS.set((global, local));
    } else if !watch {
        for monitor in [global, local] {
            if monitor != nil {
                let _: () = msg_send![class!(NSEvent),removeMonitor:monitor];
            }
        }
        MONITORS.set((nil, nil));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picks_pointer_screen_at_shared_edges_and_negative_origins() {
        let left = NSRect::new(NSPoint::new(-100., 0.), NSSize::new(100., 100.));
        let right = NSRect::new(NSPoint::new(0., 0.), NSSize::new(100., 100.));
        assert!(contains(left, NSPoint::new(-1., 1.)));
        assert!(!contains(left, NSPoint::new(0., 1.)));
        assert!(contains(right, NSPoint::new(0., 1.)));
    }
}

#[test]
fn persisted_display_names_still_point_to_their_original_modes() {
    assert_eq!(CHOICES[NOTCH].0, "notch");
    assert_eq!(CHOICES[PRIMARY].0, "main");
    assert_eq!(CHOICES[POINTER].0, "mouse");
    assert_eq!(CHOICES[ALL].0, "all");
}

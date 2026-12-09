use super::*;
use objc::{declare::ClassDecl, runtime::Class};

const ORDER_KEY: &str = "tabOrder";
const CHIP_CLASS: &str = "RoostTabOrderChip";
const CHIP_GAP: f64 = 4.;
const CHIP_HEIGHT: f64 = 26.;
type Order = [usize; TAB_SPECS.len()];

fn normalized(saved: impl IntoIterator<Item = usize>) -> Order {
    let mut slots = Vec::with_capacity(TAB_SPECS.len());
    for page in saved.into_iter().chain(0..TAB_SPECS.len()) {
        if page < TAB_SPECS.len() && !slots.contains(&page) {
            slots.push(page);
        }
    }
    slots.try_into().unwrap()
}

unsafe fn load() -> Order {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let values: id = msg_send![defaults,stringArrayForKey:string(ORDER_KEY)];
    if values == nil {
        return normalized([]);
    }
    let count: usize = msg_send![values, count];
    normalized((0..count).filter_map(|i| {
        let key: id = msg_send![values,objectAtIndex:i];
        TAB_SPECS.iter().position(|entry| {
            let equal: cocoa::base::BOOL = msg_send![key,isEqualToString:string(entry.0.key())];
            equal == YES
        })
    }))
}
thread_local! {
    static ORDER: Cell<Order> = Cell::new(unsafe { load() });
}
pub(super) fn current() -> Order {
    ORDER.get()
}
fn move_slot(mut slots: Order, from: usize, to: usize) -> Order {
    if from < to {
        slots[from..=to].rotate_left(1);
    } else {
        slots[to..=from].rotate_right(1);
    }
    slots
}

unsafe fn chip_title(index: usize) -> id {
    let (page, _, vi, en) = TAB_SPECS[index];
    if page == Page::Music {
        crate::language::localized("Nhạc", "Music")
    } else {
        crate::language::localized(vi, en)
    }
}

unsafe fn reorder(chip: &Object, destination: usize) {
    let parent: id = msg_send![chip, superview];
    let source: isize = msg_send![chip, tag];
    let slots = move_slot(current(), source as usize, destination);
    let values: id = msg_send![class!(NSMutableArray), array];
    let children: id = msg_send![parent, subviews];
    for (i, &index) in slots.iter().enumerate() {
        let child: id = msg_send![children,objectAtIndex:i];
        let page = TAB_SPECS[index].0;
        let _: () = msg_send![values,addObject:string(page.key())];
        let _: () = msg_send![child,setTitle:chip_title(index)];
    }
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let _: () = msg_send![defaults,setObject:values forKey:string(ORDER_KEY)];
    ORDER.set(slots);
    refresh_theme();
}

extern "C" fn mouse_down(chip: &Object, _: Sel, _: id) {
    unsafe {
        let _: () = msg_send![chip,highlight:YES];
    }
}
extern "C" fn mouse_up(chip: &Object, _: Sel, event: id) {
    unsafe {
        let _: () = msg_send![chip,highlight:NO];
        let point: NSPoint = msg_send![event, locationInWindow];
        let parent: id = msg_send![chip, superview];
        let local: NSPoint = msg_send![parent,convertPoint:point fromView:nil];
        let bounds: NSRect = msg_send![parent, bounds];
        if local.x >= 0.
            && local.x < bounds.size.width
            && local.y >= 0.
            && local.y < bounds.size.height
        {
            let slot = (local.x / (bounds.size.width / TAB_SPECS.len() as f64)) as usize;
            reorder(chip, slot);
        }
    }
}
extern "C" fn move_left(chip: &Object, _: Sel, _: id) {
    unsafe {
        let source: usize = msg_send![chip, tag];
        reorder(chip, source.saturating_sub(1));
    }
}
pub(crate) unsafe fn editor(root: id, frame: NSRect) {
    let row: id = msg_send![class!(NSView), alloc];
    let row: id = msg_send![row,initWithFrame:frame];
    let cls = Class::get(CHIP_CLASS).unwrap_or_else(|| {
        let mut c = ClassDecl::new(CHIP_CLASS, class!(NSButton)).unwrap();
        c.add_method(
            sel!(mouseDown:),
            mouse_down as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(sel!(mouseUp:), mouse_up as extern "C" fn(&Object, Sel, id));
        c.add_method(
            sel!(moveTabLeft:),
            move_left as extern "C" fn(&Object, Sel, id),
        );
        c.register()
    });
    let width = frame.size.width / TAB_SPECS.len() as f64;
    let help = crate::language::localized(
        "Kéo sang vị trí mới. Dùng phím cách để chuyển sang trái.",
        "Drag to a new position. Press Space to move left.",
    );
    for (i, index) in current().into_iter().enumerate() {
        let chip: id = msg_send![cls, new];

        let _: () = msg_send![chip,setTitle:chip_title(index)];
        let _: () = msg_send![chip,setToolTip:help];
        let _: () = msg_send![chip,setAccessibilityHelp:help];
        let _: () = msg_send![chip,setTag:i as isize];
        let _: () = msg_send![chip,setTarget:chip];
        let _: () = msg_send![chip,setAction:sel!(moveTabLeft:)];
        place(
            row,
            chip,
            width * i as f64,
            0.,
            width - CHIP_GAP,
            CHIP_HEIGHT,
        );
        let _: () = msg_send![chip, release];
    }
    let _: () = msg_send![root,addSubview:row];
    let _: () = msg_send![row, release];
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restores_unique_tabs_and_moves_in_both_directions() {
        let slots = normalized([3, 3, 99, 1]);
        assert_eq!(slots, [3, 1, 0, 2, 4, 5]);
        assert_eq!(move_slot(move_slot(slots, 0, 4), 4, 0), slots);
    }
}

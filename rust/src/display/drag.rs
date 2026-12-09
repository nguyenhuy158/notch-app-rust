use super::*;

const LEFT_DOWN: usize = 1;
const LEFT_UP: usize = 2;
const LEFT_DRAG: usize = 6;
const BUTTON_EVENTS: usize = 1 << LEFT_DOWN | 1 << LEFT_UP | 1 << LEFT_DRAG;
const HORIZONTAL_MARGIN: f64 = 40.;
const VERTICAL_MARGIN: f64 = 30.;
const DRAG_BOARD: &str = "NSDragPboard";

thread_local! {
    static WATCH:Cell<(id,id)>=const{Cell::new((nil,nil))};
    static PRESS_COUNT:Cell<Option<isize>>=const{Cell::new(None)};
}

fn near(frame: NSRect, p: NSPoint) -> bool {
    let x = frame.origin.x - HORIZONTAL_MARGIN;
    let y = frame.origin.y - VERTICAL_MARGIN;
    (x..frame.origin.x + frame.size.width + HORIZONTAL_MARGIN).contains(&p.x)
        && (y..frame.origin.y + frame.size.height + VERTICAL_MARGIN).contains(&p.y)
}

unsafe fn handle(kind: usize, board: id, pointer: NSPoint) {
    match kind {
        LEFT_DOWN => PRESS_COUNT.set(Some(msg_send![board, changeCount])),
        LEFT_UP => PRESS_COUNT.set(None),
        LEFT_DRAG => {
            let Some(start) = PRESS_COUNT.get() else {
                return;
            };
            if !tabs::is_collapsed() {
                return;
            }
            let count: isize = msg_send![board, changeCount];
            if count == start {
                return;
            }
            let screen = target();
            if screen == nil
                || !minimal::covered(screen)
                || !near(frame(screen.frame(), collapsed(screen)), pointer)
            {
                return;
            }
            let available: id = msg_send![board,availableTypeFromArray:tray::registered_types()];
            if available != nil {
                if let Some((view, _)) = WING.get() {
                    if crate::projects::board_has_folders(board) {
                        crate::projects::present();
                    } else {
                        tabs::reveal_drag_shelf(&*view, screen);
                    }
                }
                PRESS_COUNT.set(None);
            }
        }
        _ => {}
    }
}

unsafe fn event(e: id) {
    let kind: usize = msg_send![e, type];
    let board: id = msg_send![class!(NSPasteboard),pasteboardWithName:ns(DRAG_BOARD)];
    let p: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    handle(kind, board, p);
}

pub(super) unsafe fn observe(active: bool) {
    let (global, local) = WATCH.get();
    if active && global == nil && local == nil {
        let outside = ConcreteBlock::new(|e: id| event(e)).copy();
        let inside = ConcreteBlock::new(|e: id| {
            event(e);
            e
        })
        .copy();
        let global: id = msg_send![class!(NSEvent),addGlobalMonitorForEventsMatchingMask:BUTTON_EVENTS handler:&*outside];
        let local: id = msg_send![class!(NSEvent),addLocalMonitorForEventsMatchingMask:BUTTON_EVENTS handler:&*inside];
        WATCH.set((global, local));
    } else if !active {
        for monitor in [global, local] {
            if monitor != nil {
                let _: () = msg_send![class!(NSEvent),removeMonitor:monitor];
            }
        }
        WATCH.set((nil, nil));
        PRESS_COUNT.set(None);
    }
}

#[test]
fn drag_margin_matches_the_swift_drop_target() {
    let rect = NSRect::new(NSPoint::new(80., 160.), NSSize::new(200., 30.));
    assert!(near(rect, NSPoint::new(40., 130.)));
    assert!(!near(rect, NSPoint::new(39., 130.)));
    assert!(!near(rect, NSPoint::new(110., 129.)));
    assert!(!near(rect, NSPoint::new(320., 190.)));
}

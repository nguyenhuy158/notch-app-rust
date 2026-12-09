use super::*;
use std::time::Duration;

const KEYBOARD: UInt = 1 << 3;
const GRAB_SUCCESS: Int = 0;
const UNLOCK_MS: UInt = 180_000;
const ESCAPE_LIMIT: usize = 5;
const ESCAPE_INTERVAL: Duration = Duration::from_secs(2);
const LOCKED: &str = "Cleaning keyboard · Click or press Esc 5 times to unlock";
const UNAVAILABLE: &str = "Keyboard lock unavailable · Click to dismiss";

#[link(name = "gtk-3")]
extern "C" {
    fn gtk_widget_get_preferred_width(w: Obj, min: *mut Int, natural: *mut Int);
    fn gtk_widget_get_window(widget: Obj) -> Obj;
    fn gtk_button_set_label(widget: Obj, text: Str);
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_display_get_default_seat(display: Obj) -> Obj;
    fn gdk_seat_grab(
        seat: Obj,
        window: Obj,
        capabilities: UInt,
        owner_events: Int,
        cursor: Obj,
        event: Obj,
        prepare: Obj,
        data: Obj,
    ) -> Int;
    fn gdk_seat_ungrab(seat: Obj);
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(callback: Idle, data: Obj) -> UInt;
}

pub(super) struct Cleaner {
    pub card: Obj,
    seat: Cell<Obj>,
    timer: Cell<UInt>,
    taps: Cell<usize>,
    last: Cell<Option<Instant>>,
    held: Cell<bool>,
}
impl Cleaner {
    pub unsafe fn new(root: Obj) -> Self {
        let card = gtk_button_new();
        pack(root, card, true);
        signal!(card, "clicked", clicked);
        Self {
            card,
            seat: Cell::new(null_mut()),
            timer: Cell::new(0),
            taps: Cell::new(0),
            last: Cell::new(None),
            held: Cell::new(false),
        }
    }
    pub fn showing(&self) -> bool {
        self.timer.get() != 0
    }
    unsafe fn finish(&self, u: &Ui) {
        let seat = self.seat.replace(null_mut());
        if !seat.is_null() {
            gdk_seat_ungrab(seat);
        }
        cancel(&self.timer);
        gtk_widget_hide(self.card);
        u.push.visibility(u);
        u.push.resume();
        size(u, closed_size(u.window));
    }
    pub unsafe fn press(&self, event: Obj) -> bool {
        if self.seat.get().is_null() {
            return false;
        }
        let mut code = 0;
        if gdk_event_get_keyval(event, &mut code) != FALSE
            && code == ESCAPE
            && !self.held.replace(true)
        {
            let now = Instant::now();
            let count = if self
                .last
                .replace(Some(now))
                .is_some_and(|t| now.duration_since(t) < ESCAPE_INTERVAL)
            {
                self.taps.get() + 1
            } else {
                1
            };
            self.taps.set(count);
            if count >= ESCAPE_LIMIT {
                if let Some(u) = ui() {
                    self.finish(u);
                }
            }
        }
        true
    }
}
pub(super) unsafe extern "C" fn choose(_: Obj, _: Obj) {
    g_idle_add(start, null_mut());
}
unsafe extern "C" fn start(_: Obj) -> Int {
    let Some(u) = ui() else {
        return FALSE;
    };
    let c = &u.cleaner;
    if c.showing() {
        return FALSE;
    }
    set_open(u, false);
    cancel(&u.animation);
    let seat = gdk_display_get_default_seat(gtk_widget_get_display(u.window));
    let native = gtk_widget_get_window(u.window);
    let locked = x11_monitor(u.window).is_some()
        && !native.is_null()
        && !seat.is_null()
        && gdk_seat_grab(
            seat,
            native,
            KEYBOARD,
            FALSE,
            null_mut(),
            null_mut(),
            null_mut(),
            null_mut(),
        ) == GRAB_SUCCESS;
    if locked {
        c.seat.set(seat);
    }
    c.taps.set(0);
    c.last.set(None);
    c.held.set(false);
    gtk_button_set_label(
        c.card,
        cs(crate::language::text(if locked {
            LOCKED
        } else {
            UNAVAILABLE
        }))
        .as_ptr(),
    );
    info(
        c.card,
        crate::language::text(if locked {
            "Keyboard locked. Automatically unlocks in three minutes."
        } else {
            UNAVAILABLE
        }),
    );
    gtk_widget_hide(u.closed);
    gtk_widget_hide(u.push.widget);
    gtk_widget_show(c.card);
    let (_, h) = closed_size(u.window);
    let mut natural = 0;
    gtk_widget_get_preferred_width(c.card, null_mut(), &mut natural);
    c.timer.set(g_timeout_add(UNLOCK_MS, timeout, null_mut()));
    size(u, (natural, h));
    FALSE
}
unsafe extern "C" fn clicked(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.cleaner.finish(u);
    }
}
unsafe extern "C" fn timeout(_: Obj) -> Int {
    if let Some(u) = ui() {
        u.cleaner.timer.set(0);
        u.cleaner.finish(u);
    }
    FALSE
}
pub(super) unsafe extern "C" fn release(_: Obj, event: Obj, _: Obj) -> Int {
    let Some(u) = ui() else {
        return FALSE;
    };
    if u.cleaner.seat.get().is_null() {
        return FALSE;
    }
    let mut code = 0;
    if gdk_event_get_keyval(event, &mut code) != FALSE && code == ESCAPE {
        u.cleaner.held.set(false);
    }
    TRUE
}
#[repr(C)]
pub(super) struct GrabBroken {
    event_type: Int,
    window: Obj,
    send_event: i8,
    keyboard: Int,
}
pub(super) unsafe extern "C" fn broken(_: Obj, event: *const GrabBroken, _: Obj) -> Int {
    if !event.as_ref().is_some_and(|e| e.keyboard != FALSE) {
        return FALSE;
    }
    if let Some(u) = ui() {
        if !u.cleaner.seat.replace(null_mut()).is_null() {
            u.cleaner.finish(u);
        }
    }
    FALSE
}

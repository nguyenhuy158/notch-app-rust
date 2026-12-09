use crate::{
    gtk::*,
    language,
    media::{self, skin::Skin},
    opening::save_choice,
    shelf::state_file,
};
use std::{
    cell::{Cell, RefCell},
    fs,
    ptr::null_mut,
    time::{Duration, Instant},
};
const PREF: &str = "notch/show-pet";
const OFF: &str = "off";
const ON: &str = "on";
const FRAME: Int = 112;
const FRAMES: Int = 8;
const SIDE: Int = 24;
const HEART: Duration = Duration::from_millis(1150);
const SLEEP: Duration = Duration::from_secs(120);
const BLINK_MS: u64 = 4200;
const LID_MS: u64 = 165;
const BEAT_MS: u64 = 230;
const HEART_MS: u64 = 100;
const SLEEP_CHECK_MS: u64 = 3000;
const CLICK: UInt = 1;
const MOUSE: Int = (1 << 8) | (1 << 9) | (1 << 2);
const HEART_SYMBOL: &str = "♥";
const IMAGE_FILES: [&[u8]; 5] = [
    include_bytes!("../../Resources/NotchPet/standard.png"),
    include_bytes!("../../Resources/NotchPet/pixel.png"),
    include_bytes!("../../Resources/NotchPet/cassette.png"),
    include_bytes!("../../Resources/NotchPet/vangogh.png"),
    include_bytes!("../../Resources/NotchPet/beret.png"),
];
#[repr(i32)]
enum Frame {
    Neutral,
    Blink,
    Happy,
    Asleep = 4,
    Dance,
    Left,
    Right,
}
struct Mascot {
    enabled: Cell<bool>,
    views: Cell<[Obj; 2]>,
    skin: Cell<Option<Skin>>,
    sheet: Cell<Obj>,
    timer: Cell<UInt>,
    playing: Cell<bool>,
    last: Cell<Instant>,
    heart: Cell<Option<Instant>>,
    pointer: Cell<Option<(Int, Int)>>,
    epoch: Instant,
}
thread_local! {
    static PET:RefCell<Option<&'static Mascot>>=const{RefCell::new(None)};
}
fn pet() -> &'static Mascot {
    PET.with(|slot| {
        let mut current = slot.borrow_mut();
        *current.get_or_insert_with(|| {
            Box::leak(Box::new(Mascot {
                enabled: Cell::new(
                    state_file(PREF)
                        .ok()
                        .and_then(|p| fs::read_to_string(p).ok())
                        .as_deref()
                        != Some(OFF),
                ),
                views: Cell::new([null_mut(); 2]),
                skin: Cell::new(None),
                sheet: Cell::new(null_mut()),
                timer: Cell::new(0),
                playing: Cell::new(false),
                last: Cell::new(Instant::now()),
                heart: Cell::new(None),
                pointer: Cell::new(None),
                epoch: Instant::now(),
            }))
        })
    })
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_add_events(widget: Obj, events: Int);
    fn gtk_widget_get_mapped(w: Obj) -> Int;
    fn gtk_widget_set_no_show_all(w: Obj, manual: Int);
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_widget_get_settings(w: Obj) -> Obj;
}
#[link(name = "gdk-3")]
extern "C" {
    fn gdk_cairo_set_source_pixbuf(cr: Obj, p: Obj, x: f64, y: f64);
    fn gdk_event_get_button(event: Obj, out: *mut UInt) -> Int;
    fn gdk_event_get_coords(event: Obj, x: *mut f64, y: *mut f64) -> Int;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_get(obj: Obj, first: Str, ...);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_save(cr: Obj);
    fn cairo_restore(cr: Obj);
    fn cairo_translate(cr: Obj, x: f64, y: f64);
    fn cairo_scale(cr: Obj, x: f64, y: f64);
    fn cairo_rectangle(cr: Obj, x: f64, y: f64, w: f64, h: f64);
    fn cairo_clip(cr: Obj);
    fn cairo_paint(cr: Obj);
    fn cairo_set_source_rgb(cr: Obj, r: f64, g: f64, b: f64);
    fn cairo_set_font_size(cr: Obj, size: f64);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_show_text(cr: Obj, s: Str);
}
pub(crate) fn enabled() -> bool {
    pet().enabled.get()
}
pub(crate) unsafe fn set_enabled(on: bool) {
    if !save_choice(PREF, if on { ON } else { OFF }) {
        return;
    }
    pet().enabled.set(on);
    for w in pet().views.get() {
        if !w.is_null() {
            gtk_widget_set_visible(w, on as Int);
        }
    }
    redraw();
}
pub(crate) unsafe fn playback(on: bool) {
    if pet().playing.replace(on) != on {
        redraw();
    }
}
fn live() -> Option<Obj> {
    pet()
        .views
        .get()
        .into_iter()
        .find(|w| !w.is_null() && unsafe { gtk_widget_get_mapped(*w) != FALSE })
}
unsafe fn animated(w: Obj) -> bool {
    let mut on = TRUE;
    g_object_get(
        gtk_widget_get_settings(w),
        cs("gtk-enable-animations").as_ptr(),
        &mut on,
        std::ptr::null::<i8>(),
    );
    on != FALSE
}
fn millis() -> u64 {
    pet().epoch.elapsed().as_millis() as u64
}
fn timing(now: u64, playing: bool, heart: bool, asleep: bool, animate: bool) -> u64 {
    if heart {
        return HEART_MS;
    }
    if playing && animate {
        return BEAT_MS - now % BEAT_MS;
    }
    if asleep || !animate {
        return SLEEP_CHECK_MS;
    }
    let phase = now % BLINK_MS;
    if phase < LID_MS {
        LID_MS - phase
    } else {
        BLINK_MS - phase
    }
}
unsafe fn redraw() {
    let p = pet();
    crate::cancel(&p.timer);
    let Some(w) = live().filter(|_| enabled()) else {
        return;
    };
    gtk_widget_queue_draw(w);
    let delay = timing(
        millis(),
        p.playing.get(),
        p.heart.get().is_some_and(|t| t.elapsed() < HEART),
        p.last.get().elapsed() >= SLEEP,
        animated(w),
    );
    p.timer.set(g_timeout_add(delay as UInt, tick, null_mut()));
}
unsafe extern "C" fn tick(_: Obj) -> Int {
    let p = pet();
    p.timer.set(0);
    if let Some(w) = live() {
        if crate::x11_monitor(w).is_some() {
            let pointer =
                gdk_seat_get_pointer(gdk_display_get_default_seat(gtk_widget_get_display(w)));
            let (mut x, mut y) = (0, 0);
            gdk_device_get_position(pointer, null_mut(), &mut x, &mut y);
            if p.pointer.replace(Some((x, y))) != Some((x, y)) {
                p.last.set(Instant::now());
            }
        }
    }
    redraw();
    FALSE
}
unsafe extern "C" fn mapped(_: Obj, _: Obj) {
    redraw();
}
unsafe extern "C" fn touch(_: Obj, event: Obj, _: Obj) -> Int {
    let mut b = 0;
    gdk_event_get_button(event, &mut b);
    if b != CLICK {
        return FALSE;
    }
    pet().last.set(Instant::now());
    pet().heart.set(Some(Instant::now()));
    redraw();
    TRUE
}
unsafe extern "C" fn consume(_: Obj, _: Obj, _: Obj) -> Int {
    TRUE
}
unsafe extern "C" fn point(w: Obj, event: Obj, _: Obj) -> Int {
    let (mut x, mut y) = (0., 0.);
    gdk_event_get_coords(event, &mut x, &mut y);
    pet().last.set(Instant::now());
    gtk_widget_queue_draw(w);
    FALSE
}
unsafe extern "C" fn draw(w: Obj, cr: Obj, _: Obj) -> Int {
    let p = pet();
    let skin = media::current_skin();
    if p.skin.replace(Some(skin)) != Some(skin) {
        let i = match skin {
            Skin::Standard => 0,
            Skin::Pixel => 1,
            Skin::Cassette => 2,
            Skin::VanGogh => 3,
            Skin::Beret => 4,
        };
        let sheet = media::artwork(IMAGE_FILES[i], FRAME * FRAMES, FRAME);
        let old = p.sheet.replace(sheet);
        if !old.is_null() {
            g_object_unref(old);
        }
    }
    if p.sheet.get().is_null() {
        return FALSE;
    }
    let height = gtk_widget_get_allocated_height(w);
    let side = SIDE.min(height);
    let now = millis();
    let animate = animated(w);
    let heart = p.heart.get().is_some_and(|t| t.elapsed() < HEART);
    let look = if p.last.get().elapsed() < Duration::from_millis(500)
        && crate::x11_monitor(w).is_some()
    {
        let pointer = gdk_seat_get_pointer(gdk_display_get_default_seat(gtk_widget_get_display(w)));
        let (mut px, mut py) = (0, 0);
        gdk_device_get_position(pointer, null_mut(), &mut px, &mut py);
        let (mut x, mut y) = (0, 0);
        if let Some(u) = crate::ui() {
            gtk_window_get_position(u.window, &mut x, &mut y);
            if px < x {
                Some(Frame::Left)
            } else if px > x + gtk_widget_get_allocated_width(u.window) {
                Some(Frame::Right)
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let frame = if heart {
        Frame::Happy
    } else if p.playing.get() {
        Frame::Dance
    } else if p.last.get().elapsed() >= SLEEP {
        Frame::Asleep
    } else if let Some(f) = look {
        f
    } else if animate && now % BLINK_MS < LID_MS {
        Frame::Blink
    } else {
        Frame::Neutral
    };
    let lift = if p.playing.get() && animate && (now / BEAT_MS) % 2 == 0 {
        2.
    } else {
        0.
    };
    cairo_save(cr);
    cairo_translate(
        cr,
        ((gtk_widget_get_allocated_width(w) - side) / 2) as f64,
        ((height - side) / 2) as f64 - lift,
    );
    let scale = side as f64 / FRAME as f64;
    cairo_scale(cr, scale, scale);
    cairo_rectangle(cr, 0., 0., FRAME as f64, FRAME as f64);
    cairo_clip(cr);
    gdk_cairo_set_source_pixbuf(cr, p.sheet.get(), -(frame as i32 * FRAME) as f64, 0.);
    cairo_paint(cr);
    cairo_restore(cr);
    if heart {
        cairo_set_source_rgb(cr, 1., 0.3, 0.47);
        cairo_set_font_size(cr, 12.);
        cairo_move_to(cr, side as f64 * 0.6, 12.);
        cairo_show_text(cr, cs(HEART_SYMBOL).as_ptr());
    }
    TRUE
}
pub(crate) unsafe fn widget(header: bool) -> Obj {
    let w = gtk_drawing_area_new();
    let mut views = pet().views.get();
    views[usize::from(header)] = w;
    pet().views.set(views);
    gtk_widget_set_no_show_all(w, TRUE);
    gtk_widget_set_size_request(w, SIDE, SIDE);
    gtk_widget_add_events(w, MOUSE);
    language::tooltip(w, "Pet the mascot");
    signal!(w, "draw", draw);
    signal!(w, "map", mapped);
    signal!(w, "unmap", mapped);
    signal!(w, "button-press-event", touch);
    signal!(w, "button-release-event", consume);
    signal!(w, "motion-notify-event", point);
    gtk_widget_set_visible(w, enabled() as Int);
    w
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mascot_sleeps_and_respects_animation_settings() {
        assert_eq!(timing(0, false, false, false, true), LID_MS);
        assert_eq!(timing(LID_MS, false, false, false, true), BLINK_MS - LID_MS);
        assert_eq!(timing(0, true, false, false, true), BEAT_MS);
        assert_eq!(timing(0, false, false, true, true), SLEEP_CHECK_MS);
        assert_eq!(timing(0, true, false, false, false), SLEEP_CHECK_MS);
    }
}

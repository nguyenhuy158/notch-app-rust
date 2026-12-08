pub(crate) mod glow;
use super::Track;
use crate::{gtk::*, icon, info, name, pack, CLOSED};
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    time::Instant,
};

const WING: Int = 32;
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const FOCUS_WING: Int = 58;
const ART: Int = 20;
const COFFEE_WIDTH: Int = 26;
const FRAME_MS: UInt = 80;
const BAR_WIDTH: f64 = 2.;
const GAP: f64 = 1.5;
const BAR_HEIGHT: f64 = 9.;
const PERIODS: [f64; 4] = [2.6, 3.1, 2.8, 3.4];
const LEVELS: [[f64; 7]; 4] = [
    [0.35, 0.8, 0.5, 0.95, 0.4, 0.7, 0.35],
    [0.6, 0.35, 0.9, 0.55, 0.75, 0.4, 0.6],
    [0.45, 0.95, 0.6, 0.4, 0.85, 0.5, 0.45],
    [0.7, 0.45, 0.75, 0.95, 0.5, 0.35, 0.7],
];
const ROUND: Int = 1;
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_drawing_area_new() -> Obj;
    fn gtk_widget_queue_draw(w: Obj);
    fn gtk_label_set_text(w: Obj, s: Str);
}
#[link(name = "cairo")]
extern "C" {
    fn cairo_set_source_rgb(cr: Obj, r: f64, g: f64, b: f64);
    fn cairo_set_line_cap(cr: Obj, cap: Int);
    fn cairo_set_line_width(cr: Obj, width: f64);
    fn cairo_move_to(cr: Obj, x: f64, y: f64);
    fn cairo_line_to(cr: Obj, x: f64, y: f64);
    fn cairo_stroke(cr: Obj);
}
#[link(name = "gdk_pixbuf-2.0")]
extern "C" {
    fn gdk_pixbuf_read_pixels(image: Obj) -> *const u8;
}
const BILINEAR: Int = 2;
const FALLBACK_ACCENT: (f64, f64, f64) = (0.99, 0.57, 0.41);
const MIN_BRIGHTNESS: f64 = 0.65;
const COLOR_MAX: f64 = u8::MAX as f64;
struct Wings {
    left: Obj,
    right: Obj,
    cover: Obj,
    has_art: Cell<bool>,
    bars: Obj,
    note: Obj,
    badge: Obj,
    coffee: [Obj; 2],
    awake: Cell<bool>,
    track: Cell<bool>,
    playing: Cell<bool>,
    collapsed: Cell<bool>,
    focus: Cell<bool>,
    alert: Cell<bool>,
    accent: Cell<(f64, f64, f64)>,
    timer: Cell<UInt>,
    epoch: Instant,
}
thread_local! {static WINGS:Cell<*const Wings>=const{Cell::new(null())};}
fn wings() -> Option<&'static Wings> {
    unsafe { WINGS.get().as_ref() }
}
fn width(w: &Wings) -> Int {
    if w.alert.get() {
        0
    } else if w.focus.get() {
        FOCUS_WING
    } else if w.track.get() {
        WING
    } else if w.awake.get() {
        COFFEE_WIDTH
    } else {
        0
    }
}
pub(crate) fn collapsed_width(height: Int) -> Int {
    let wing = wings().map_or(0, width);
    CLOSED.0 + 2 * if wing == WING { height } else { wing }
}
fn height(index: usize, seconds: f64) -> f64 {
    let cycle = seconds / PERIODS[index];
    let phase = cycle.fract() * (LEVELS[index].len() - 1) as f64;
    let i = phase as usize;
    let t = phase.fract();
    let smooth = t * t * (3. - 2. * t);
    BAR_HEIGHT * (LEVELS[index][i] + (LEVELS[index][i + 1] - LEVELS[index][i]) * smooth)
}
unsafe extern "C" fn draw(widget: Obj, cr: Obj, _: Obj) -> Int {
    let Some(w) = wings() else { return FALSE };
    let elapsed = w.epoch.elapsed().as_secs_f64();
    let center = f64::from(gtk_widget_get_allocated_height(widget)) / 2.;
    let length = BAR_WIDTH * PERIODS.len() as f64 + GAP * (PERIODS.len() - 1) as f64;
    let start = (f64::from(gtk_widget_get_allocated_width(widget)) - length + BAR_WIDTH) / 2.;
    cairo_set_line_cap(cr, ROUND);
    cairo_set_line_width(cr, BAR_WIDTH);
    let (r, g, b) = w.accent.get();
    cairo_set_source_rgb(cr, r, g, b);
    for i in 0..PERIODS.len() {
        let x = start + i as f64 * (BAR_WIDTH + GAP);
        let half = height(i, elapsed) / 2.;
        cairo_move_to(cr, x, center - half);
        cairo_line_to(cr, x, center + half);
    }
    cairo_stroke(cr);
    FALSE
}
unsafe extern "C" fn frame(_: Obj) -> Int {
    if let Some(w) = wings() {
        gtk_widget_queue_draw(w.bars);
    }
    TRUE
}
unsafe fn sync(w: &Wings) {
    glow::refresh();
    let side = width(w);
    let show = side > 0 && w.collapsed.get();
    let (coffee_left, coffee_right) = coffee_sides(w.awake.get(), w.track.get(), w.focus.get());
    let animate = show && w.playing.get() && !w.focus.get() && !coffee_right;
    for (cup, visible) in w.coffee.into_iter().zip([coffee_left, coffee_right]) {
        gtk_widget_set_visible(cup, (show && visible) as Int);
        if show && visible {
            use super::skin::Skin;
            name(
                cup,
                match super::current_skin() {
                    Skin::Standard => "coffee-standard",
                    Skin::Pixel => "coffee-pixel",
                    Skin::Cassette => "coffee-cassette",
                    Skin::VanGogh => "coffee-vangogh",
                    Skin::Beret => "coffee-beret",
                },
            );
        }
    }
    for widget in [w.left, w.right] {
        gtk_widget_set_visible(widget, show as Int);
    }
    gtk_widget_set_visible(w.cover, (show && w.track.get()) as Int);
    gtk_widget_set_visible(w.bars, animate as Int);
    gtk_widget_set_visible(
        w.note,
        (show && w.track.get() && !w.playing.get() && !w.focus.get() && !coffee_right) as Int,
    );
    gtk_widget_set_visible(w.badge, (show && w.focus.get()) as Int);
    if show {
        for widget in [w.left, w.right] {
            gtk_widget_set_size_request(widget, side, -1);
        }
    }
    if animate && w.timer.get() == 0 {
        w.timer.set(g_timeout_add(FRAME_MS, frame, null_mut()));
    }
    if !animate {
        crate::cancel(&w.timer);
    }
}
fn has_track(t: &Track) -> bool {
    t.playing
        || !t.title.is_empty()
        || !t.artist.is_empty()
        || !t.art.is_empty()
        || (!t.track_id.is_empty() && t.track_id != NO_TRACK)
}
pub(super) unsafe fn playback(track: Option<&Track>) {
    let track = track.filter(|t| has_track(t));
    let Some(w) = wings() else { return };
    let previous = width(w);
    w.track.set(track.is_some());
    w.playing.set(track.is_some_and(|t| t.playing));
    if let Some(t) = track {
        info(w.cover, &t.title);
    }
    sync(w);
    if previous != width(w) {
        crate::resize_closed();
    }
}
fn coffee_sides(awake: bool, track: bool, focus: bool) -> (bool, bool) {
    (awake && !track, awake && track && !focus)
}
pub(crate) unsafe fn keep_awake(active: bool) {
    let Some(w) = wings() else {
        return;
    };
    let previous = width(w);
    if w.awake.replace(active) != active {
        sync(w);
        if previous != width(w) {
            crate::resize_closed();
        }
    }
}
pub(crate) unsafe fn focus(badge: Option<&str>, complete: bool) {
    let Some(w) = wings() else { return };
    let previous = width(w);
    w.focus.set(badge.is_some());
    w.alert.set(complete);
    if let Some(label) = badge {
        gtk_label_set_text(w.badge, cs(label).as_ptr());
    }
    sync(w);
    if previous != width(w) {
        crate::resize_closed();
    }
}
pub(super) unsafe fn collapsed(value: bool) {
    if let Some(w) = wings() {
        w.collapsed.set(value);
        sync(w);
    }
}
pub(super) unsafe fn artwork(image: Obj) {
    let Some(w) = wings() else { return };
    w.has_art.set(!image.is_null());
    w.accent.set(FALLBACK_ACCENT);
    if !image.is_null() {
        let swatch = super::gdk_pixbuf_scale_simple(image, 1, 1, BILINEAR);
        if !swatch.is_null() {
            let pixels = gdk_pixbuf_read_pixels(swatch);
            if !pixels.is_null() {
                let (r, g, b) = (
                    f64::from(*pixels) / COLOR_MAX,
                    f64::from(*pixels.add(1)) / COLOR_MAX,
                    f64::from(*pixels.add(2)) / COLOR_MAX,
                );
                let lift = (MIN_BRIGHTNESS - r.max(g).max(b)).max(0.);
                w.accent.set((r + lift, g + lift, b + lift));
            }
            g_object_unref(swatch);
        }
        let thumb = super::gdk_pixbuf_scale_simple(image, ART, ART, BILINEAR);
        if !thumb.is_null() {
            super::gtk_image_set_from_pixbuf(w.cover, thumb);
            g_object_unref(thumb);
            glow::refresh();
            return;
        }
    }
    super::gtk_image_set_from_icon_name(w.cover, cs(super::LOGO).as_ptr(), GTK_ICON_BUTTON);
    gtk_image_set_pixel_size(w.cover, ART);
    glow::refresh();
}
pub(crate) unsafe fn make(center: Obj) -> Obj {
    let row = gtk_box_new(HORIZONTAL, 0);
    let left = gtk_box_new(HORIZONTAL, 0);
    let right = gtk_box_new(HORIZONTAL, 0);
    let cover = icon(super::LOGO, ART);
    pack(left, cover, true);
    let coffee = [left, right].map(|side| {
        let cup = gtk_label_new(cs(crate::awake::ICON_FALLBACK).as_ptr());
        info(cup, "Keep awake is on");
        pack(side, cup, true);
        cup
    });
    let bars = gtk_drawing_area_new();
    info(bars, "Playing");
    signal!(bars, "draw", draw);
    let note = icon("emblem-music-symbolic", 14);
    info(note, "Paused");
    let badge = gtk_label_new(null());
    name(badge, "wing-focus");
    for widget in [bars, note, badge] {
        pack(right, widget, true);
    }
    pack(row, left, false);
    pack(row, center, true);
    pack(row, right, false);
    WINGS.set(Box::leak(Box::new(Wings {
        left,
        right,
        cover,
        has_art: Cell::new(false),
        bars,
        note,
        badge,
        coffee,
        awake: Cell::new(false),
        track: Cell::new(false),
        playing: Cell::new(false),
        collapsed: Cell::new(false),
        focus: Cell::new(false),
        alert: Cell::new(false),
        accent: Cell::new(FALLBACK_ACCENT),
        timer: Cell::new(0),
        epoch: Instant::now(),
    })));
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_awake_fills_the_empty_wing_before_focus_takes_priority() {
        assert_eq!(coffee_sides(true, false, false), (true, false));
        assert_eq!(coffee_sides(true, true, false), (false, true));
        assert_eq!(coffee_sides(true, false, true), (true, false));
        assert_eq!(coffee_sides(true, true, true), (false, false));
        assert_eq!(coffee_sides(false, false, false), (false, false));
    }
    #[test]
    fn a_paused_empty_player_has_no_wings() {
        let mut t = Track {
            track_id: NO_TRACK.into(),
            ..Default::default()
        };
        assert!(!has_track(&t));
        t.title = "Studio".into();
        assert!(has_track(&t));
    }
    #[test]
    fn bars_repeat_on_independent_cycles() {
        for (i, period) in PERIODS.into_iter().enumerate() {
            assert!((height(i, period) - height(i, 0.)).abs() < f64::EPSILON);
            assert!(height(i, period / 6.) > 0.);
        }
    }
}

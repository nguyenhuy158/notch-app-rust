pub(crate) mod glow;
pub(crate) mod accent;
pub(crate) mod caps;
pub(crate) mod input;
pub(crate) mod hud;
use super::Track;
use crate::{gtk::*, icon, info, name, pack, CLOSED};
use std::{
    cell::{Cell, RefCell},
    ptr::{null, null_mut},
    time::Instant,
};

const WING: Int = 32;
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const FOCUS_WING: Int = 58;
const MEETING_WIDTH: Int = 64;
const MEETING_ICON: Int = 12;
const VIDEO_ICON: &str = "camera-video-symbolic";
const EVENT_ICON: &str = "x-office-calendar-symbolic";
const BATTERY_WIDTH: Int = 58;
const BATTERY_ICON: Int = 14;
const WING_ITEM_GAP: Int = 4;
const BATTERY_LOW: u8 = 20;
const ICON_STEP: u8 = 10;
const ART: Int = 20;
const CLOCK_WIDTH: Int = 46;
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
    fn gtk_widget_get_pointer(w:Obj,x:*mut Int,y:*mut Int);
    fn gtk_widget_is_drawable(w:Obj)->Int;
    fn gtk_widget_add_events(w:Obj,mask:Int);
    fn gtk_image_new() -> Obj;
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
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Choice {
    Auto,
    Art,
    Bars,
    Clock,
    Battery,
    Meeting,
    Claude,
    Chirp,
    None,
}
pub(crate) const CHOICES: [(&str, &str, Choice); 9] = [
    ("auto", "Automatic", Choice::Auto),
    ("artwork", "Album art", Choice::Art),
    ("equalizer", "Music bars", Choice::Bars),
    ("clock", "Time", Choice::Clock),
    ("battery", "Battery", Choice::Battery),
    ("meeting", "Next meeting", Choice::Meeting),
    ("claude", crate::usage::TITLE, Choice::Claude),
    ("chirp", "Chirp", Choice::Chirp),
    ("none", "Nothing", Choice::None),
];
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Content {
    Art,
    Bars,
    Clock,
    Battery,
    Meeting,
    Claude,
    Chirp,
    Coffee,
    Focus,
    Empty,
}
impl Content {
    fn width(self, height: Int) -> Int {
        match self {
            Self::Art | Self::Bars => height,
            Self::Clock => CLOCK_WIDTH,
            Self::Claude => WING,
            Self::Chirp => MEETING_WIDTH,
            Self::Battery => BATTERY_WIDTH,
            Self::Meeting => MEETING_WIDTH,
            Self::Coffee => COFFEE_WIDTH,
            Self::Focus => FOCUS_WING,
            Self::Empty => 0,
        }
    }
}
fn chirp_choices(w:&Wings)->[Choice;2] {
 let available=crate::chirp::wing().is_some();
 w.choices.get().map(|c|if (!available && c==Choice::Chirp) || (c==Choice::Claude && crate::usage::value().is_none()) {Choice::None} else {c})
}
pub(crate) unsafe fn refresh_chirp(){
 if let Some(w)=wings(){if w.choices.get().contains(&Choice::Chirp){sync(w);crate::resize_closed();}}
}
pub(crate) unsafe fn usage_under_pointer()->Option<Obj>{
    wings()?.sides.iter().map(|side|side.claude).find(|&w|{
        if gtk_widget_is_drawable(w)==FALSE{return false}
        let (mut x,mut y)=(0,0);gtk_widget_get_pointer(w,&mut x,&mut y);
        (0..gtk_widget_get_allocated_width(w)).contains(&x) && (0..gtk_widget_get_allocated_height(w)).contains(&y)
    })
}
pub(crate) unsafe fn refresh_usage(){
    if let Some(w)=wings(){if w.choices.get().contains(&Choice::Claude){sync(w);crate::resize_closed();}}
}
fn resolve(
    choices: [Choice; 2],
    track: bool,
    awake: bool,
    focus: bool,
    battery: bool,
    meeting: bool,
) -> [Content; 2] {
    let mut slots = std::array::from_fn(|i| match choices[i] {
        Choice::Auto if track => [Content::Art, Content::Bars][i],
        Choice::Art if track => Content::Art,
        Choice::Bars if track => Content::Bars,
        Choice::Claude => Content::Claude,
        Choice::Chirp => Content::Chirp,
        Choice::Meeting if meeting => Content::Meeting,
        Choice::Battery if battery => Content::Battery,
        Choice::Clock => Content::Clock,
        _ => Content::Empty,
    });
    if awake {
        let i = usize::from(slots[0] != Content::Empty);
        slots[i] = Content::Coffee;
    }
    if focus {
        let i = usize::from(slots[0] != Content::Empty || slots[1] == Content::Empty);
        slots[i] = Content::Focus;
    }
    slots
}
struct Side {
    claude: Obj,
    chirp: Obj,
    chirp_count:Obj,
    chirp_mark:Obj,
    caps: Obj,
    hud: hud::Widget,
    live: Obj,
    container: Obj,
    cover: Obj,
    bars: Obj,
    note: Obj,
    badge: Obj,
    coffee: Obj,
    meeting: Obj,
    event_icon: Obj,
    event_text: Obj,
    clock: Obj,
    battery: Obj,
    percent: Obj,
    level: Obj,
}
struct Wings {
    live: RefCell<Option<crate::live::Wing>>,
    sides: [Side; 2],
    choices: Cell<[Choice; 2]>,
    clock_timer: Cell<UInt>,
    has_meeting: Cell<bool>,
    battery: Cell<Option<(u8, bool)>>,
    has_art: Cell<bool>,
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
    resolved_width(w, WING)
}
fn resolved_width(w: &Wings, height: Int) -> Int {
    if w.alert.get() {
        return 0;
    }
    if hud::peek().is_some() { return hud::WIDTH; }
    if caps::peek().is_some() || input::peek().is_some() { return WING; }
    resolve(
        chirp_choices(w),
        w.track.get(),
        w.awake.get(),
        w.focus.get(),
        w.battery.get().is_some(),
        w.has_meeting.get(),
    )
    .into_iter()
    .map(|slot| slot.width(height))
    .max()
    .unwrap_or_default()
    .max(if w.live.borrow().is_some() {
        MEETING_WIDTH
    } else {
        0
    })
}
pub(crate) fn collapsed_width(height: Int) -> Int {
    CLOSED.0 + 2 * wings().map_or(0, |w| resolved_width(w, height))
}
pub(crate) unsafe fn configure(choices: [Choice; 2]) {
    if let Some(w) = wings() {
        w.choices.set(choices);
        watch_meeting(w);
        crate::awake::watch_battery(choices.contains(&Choice::Battery));
        sync(w);
        crate::resize_closed();
    }
}
unsafe fn watch_meeting(w: &Wings) {
    if let Some(u) = crate::ui() {
        u.calendar
            .watch_meeting(w.collapsed.get() && w.choices.get().contains(&Choice::Meeting));
    }
}
pub(crate) unsafe fn live(value: Option<crate::live::Wing>) {
    if let Some(w) = wings() {
        if *w.live.borrow() != value {
            w.live.replace(value);
            sync(w);
        }
    }
}
pub(crate) unsafe fn meeting(value: Option<(bool, String)>) {
    let Some(w) = wings() else { return };
    let present = value.is_some();
    if let Some((video, text)) = value {
        for side in &w.sides {
            gtk_label_set_text(side.event_text, cs(&text).as_ptr());
            super::gtk_image_set_from_icon_name(
                side.event_icon,
                cs(if video { VIDEO_ICON } else { EVENT_ICON }).as_ptr(),
                GTK_ICON_BUTTON,
            );
            gtk_image_set_pixel_size(side.event_icon, MEETING_ICON);
        }
    }
    if w.has_meeting.replace(present) != present && w.collapsed.get() {
        sync(w);
        crate::resize_closed();
    }
}
pub(crate) unsafe fn battery(value: Option<(u8, bool)>) {
    let Some(w) = wings() else { return };
    if w.battery.replace(value) == value {
        return;
    }
    if let Some((percent, charging)) = value {
        let icon = format!("battery-level-{}-symbolic", percent / ICON_STEP * ICON_STEP);
        let text = cs(&format!("{percent}%"));
        for side in &w.sides {
            gtk_label_set_text(side.percent, text.as_ptr());
            super::gtk_image_set_from_icon_name(side.level, cs(&icon).as_ptr(), GTK_ICON_BUTTON);
            gtk_image_set_pixel_size(side.level, BATTERY_ICON);
            name(
                side.battery,
                if charging {
                    "wing-charging"
                } else if percent <= BATTERY_LOW {
                    "wing-low"
                } else {
                    "wing-battery"
                },
            );
        }
    }
    sync(w);
    crate::resize_closed();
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
    let (r, g, b) = accent::effective(w.accent.get());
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
        for side in &w.sides {
            gtk_widget_queue_draw(side.bars);
        }
    }
    TRUE
}
unsafe fn sync(w: &Wings) {
    glow::refresh();
    let side = width(w);
    let show = side > 0 && w.collapsed.get();
    let slots = resolve(
        chirp_choices(w),
        w.track.get(),
        w.awake.get(),
        w.focus.get(),
        w.battery.get().is_some(),
        w.has_meeting.get(),
    );
    let live = w.live.borrow();
    let split = slots[0] == Content::Empty;
    let mut slots = slots;
    let level = hud::peek();
    let input = input::peek().filter(|_| level.is_none());
    let caps = input.or_else(caps::peek).filter(|_|level.is_none());
    if caps.is_some() || level.is_some() { slots = [Content::Empty; 2]; }
    else if live.is_some() {
        slots[1] = Content::Empty;
    }
    let animate = show && w.playing.get() && slots.contains(&Content::Bars);
    for (index, (widgets, slot)) in w.sides.iter().zip(slots).enumerate() {
        widgets.hud.render(index,level.filter(|_|show));
        if let Some(on) = caps {
            let text = if input.is_some() { if index==0 {input::SYMBOL} else if on {input::VI} else {input::EN} } else if index == 0 { caps::SYMBOL } else if on { caps::LABEL_ON } else { caps::LABEL_OFF };
            gtk_label_set_text(widgets.caps, cs(text).as_ptr());
            crate::shelf_ui::class(widgets.caps, "active", on);
        }
        gtk_widget_set_visible(widgets.caps, (show && caps.is_some()) as Int);
        let live_side = show && level.is_none() && caps.is_none() && live.is_some() && (split || index == 1);
        if let Some(activity) = live.as_ref().filter(|_| live_side) {
            let (symbol, value, tone) = (activity.symbol, &activity.text, &activity.tone);
            let text = if split {
                if index == 0 {
                    symbol.to_owned()
                } else {
                    value.clone()
                }
            } else {
                format!("{symbol}   {value}")
            };
            gtk_label_set_text(widgets.live, cs(&text).as_ptr());
            gtk_widget_queue_draw(widgets.live);
            for color in ["red", "green", "blue", "yellow"] {
                crate::shelf_ui::class(widgets.live, color, tone == color);
            }
        }
        gtk_widget_set_visible(widgets.live, live_side as Int);
        gtk_widget_set_visible(widgets.container, show as Int);
        if show {
            gtk_widget_set_size_request(widgets.container, side, -1);
        }
        for (widget, visible) in [
            (widgets.cover, slot == Content::Art),
            (widgets.bars, slot == Content::Bars && w.playing.get()),
            (widgets.note, slot == Content::Bars && !w.playing.get()),
            (widgets.coffee, slot == Content::Coffee),
            (widgets.badge, slot == Content::Focus),
            (widgets.clock, slot == Content::Clock),
            (widgets.claude, slot==Content::Claude),
            (widgets.chirp,slot==Content::Chirp),
            (widgets.meeting, slot == Content::Meeting),
            (widgets.battery, slot == Content::Battery),
        ] {
            gtk_widget_set_visible(widget, (show && visible) as Int);
        }
        if show && slot==Content::Claude {gtk_widget_queue_draw(widgets.claude);}
        if show && slot==Content::Chirp {if let Some((due,streak))=crate::chirp::wing(){let value=if streak==0{format!("{due}")}else{if crate::language::vietnamese(){format!("{due} · {streak}n")}else{format!("{due} · {streak}d")}};crate::chirp::mark_due(widgets.chirp_mark,due);gtk_label_set_text(widgets.chirp_count,cs(&value).as_ptr());}}
        if show && slot == Content::Coffee {
            use super::skin::Skin;
            name(
                widgets.coffee,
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
    if show && slots.contains(&Content::Clock) {
        if w.clock_timer.get() == 0 {
            update_clock(w);
        }
    } else {
        crate::cancel(&w.clock_timer);
    }
    if animate && w.timer.get() == 0 {
        w.timer.set(g_timeout_add(FRAME_MS, frame, null_mut()));
    }
    if !animate {
        crate::cancel(&w.timer);
    }
}
const SECONDS_PER_MINUTE: u64 = 60;
const MILLIS_PER_SECOND: u64 = 1000;
unsafe fn update_clock(w: &Wings) {
    let now = crate::shelf::now();
    let clock = cs(&crate::calendar::time_label(now as i64));
    for side in &w.sides {
        gtk_label_set_text(side.clock, clock.as_ptr());
    }
    let delay = (SECONDS_PER_MINUTE - now % SECONDS_PER_MINUTE) * MILLIS_PER_SECOND;
    w.clock_timer
        .set(g_timeout_add(delay as UInt, minute, null_mut()));
}
unsafe extern "C" fn minute(_: Obj) -> Int {
    if let Some(w) = wings() {
        w.clock_timer.set(0);
        sync(w);
    }
    FALSE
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
    crate::mascot::playback(w.playing.get());
    if let Some(t) = track {
        for side in &w.sides {
            info(side.cover, &t.title);
        }
    }
    sync(w);
    if previous != width(w) {
        crate::resize_closed();
    }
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
        for side in &w.sides {
            gtk_label_set_text(side.badge, cs(label).as_ptr());
        }
    }
    sync(w);
    if previous != width(w) {
        crate::resize_closed();
    }
}
pub(super) unsafe fn collapsed(value: bool) {
    if let Some(w) = wings() {
        w.collapsed.set(value);
        hud::observe(value);
        watch_meeting(w);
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
            for side in &w.sides {
                super::gtk_image_set_from_pixbuf(side.cover, thumb);
            }
            g_object_unref(thumb);
            accent::refresh();
            return;
        }
    }
    for side in &w.sides {
        super::gtk_image_set_from_icon_name(side.cover, cs(super::LOGO).as_ptr(), GTK_ICON_BUTTON);
        gtk_image_set_pixel_size(side.cover, ART);
    }
    accent::refresh();
}
pub(crate) unsafe fn make(center: Obj) -> Obj {
    let row = gtk_box_new(HORIZONTAL, 0);
    let sides = std::array::from_fn(|_| {
        let container = gtk_box_new(HORIZONTAL, 0);
        let cover = icon(super::LOGO, ART);
        let bars = gtk_drawing_area_new();
        crate::language::tooltip(bars, "Playing");
        signal!(bars, "draw", draw);
        let note = icon("emblem-music-symbolic", 14);
        crate::language::tooltip(note, "Paused");
        let coffee = gtk_label_new(cs(crate::awake::ICON_FALLBACK).as_ptr());
        crate::language::tooltip(coffee, "Keep awake is on");
        let badge = gtk_label_new(null());
        name(badge, "wing-focus");
        let clock = gtk_label_new(null());
        crate::language::tooltip(clock, "Local time");
        let battery = gtk_box_new(HORIZONTAL, WING_ITEM_GAP);
        let percent = gtk_label_new(null());
        let level = gtk_image_new();
        pack(battery, percent, false);
        pack(battery, level, false);
        crate::language::tooltip(battery, "Battery level");
        let meeting = gtk_box_new(HORIZONTAL, WING_ITEM_GAP);
        let event_icon = gtk_image_new();
        let event_text = gtk_label_new(null());
        name(meeting, "wing-meeting");
        pack(meeting, event_icon, false);
        pack(meeting, event_text, false);
        crate::language::tooltip(meeting, "Next meeting");
        for widget in [cover, bars, note, coffee, badge, clock, battery, meeting] {
            pack(container, widget, true);
        }
        let live = gtk_label_new(null());
        name(live, "live-wing");
        signal!(live, "draw", crate::live::ring);
        pack(container, live, true);
        let claude = crate::usage::gauge();
        const BUTTON_PRESS:Int=1<<8;
        gtk_widget_add_events(claude,BUTTON_PRESS);
        signal!(claude,"button-press-event",crate::usage::popover::pressed);
        pack(container,claude,true);
        let chirp=gtk_box_new(HORIZONTAL,WING_ITEM_GAP);let chirp_mark=crate::chirp::wing_mark();let chirp_count=gtk_label_new(null());pack(chirp,chirp_mark,false);pack(chirp,chirp_count,false);pack(container,chirp,true);
        let caps = gtk_label_new(null());
        name(caps, "caps-wing");
        pack(container, caps, true);
        Side {
            claude,chirp,chirp_count,chirp_mark,
            caps,
            hud:hud::Widget::new(container),
            live,
            container,
            cover,
            bars,
            note,
            badge,
            clock,
            battery,
            meeting,
            event_icon,
            event_text,
            percent,
            level,
            coffee,
        }
    });
    pack(row, sides[0].container, false);
    pack(row, center, true);
    pack(row, sides[1].container, false);
    pack(row, crate::mascot::widget(false), false);
    WINGS.set(Box::leak(Box::new(Wings {
        live: RefCell::default(),
        sides,
        choices: Cell::new([Choice::Auto; 2]),
        clock_timer: Cell::new(0),
        has_meeting: Cell::new(false),
        battery: Cell::new(None),
        has_art: Cell::new(false),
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
    caps::start();
    input::start();
    accent::start(row);
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_awake_fills_the_empty_wing_before_focus_takes_priority() {
        let auto = [Choice::Auto; 2];
        assert_eq!(
            resolve([Choice::Battery; 2], false, false, false, true, false),
            [Content::Battery; 2]
        );
        assert_eq!(
            resolve([Choice::Battery; 2], false, false, false, false, false),
            [Content::Empty; 2]
        );
        assert_eq!(
            resolve(auto, false, true, false, false, false),
            [Content::Coffee, Content::Empty]
        );
        assert_eq!(
            resolve(auto, true, true, false, false, false),
            [Content::Art, Content::Coffee]
        );
        assert_eq!(
            resolve(auto, false, true, true, false, false),
            [Content::Coffee, Content::Focus]
        );
        assert_eq!(
            resolve(auto, true, true, true, false, false),
            [Content::Art, Content::Focus]
        );
        assert_eq!(
            resolve(
                [Choice::None, Choice::Clock],
                false,
                false,
                true,
                false,
                false
            ),
            [Content::Focus, Content::Clock]
        );
        assert_eq!(
            resolve([Choice::Bars; 2], true, false, false, false, false),
            [Content::Bars; 2]
        );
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

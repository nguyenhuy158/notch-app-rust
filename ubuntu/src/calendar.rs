mod beret;
mod dates;
mod eds;
#[path = "../../shared/lunar.rs"]
mod lunar;
mod paper;
use super::*;
use crate::media::skin::Skin;
use dates::{now, Date};
use std::cell::RefCell;
use std::sync::{
    mpsc::{self, Sender},
    Arc,
};
const HTTPS: &str = "https://";
const DAYS: usize = 7;
const MIDDLE: usize = DAYS / 2;
const MAX_WEEKS: i32 = 520;
const SECONDS_PER_MINUTE: i64 = 60;
const MINUTES_PER_HOUR: i64 = 60;
const MEETING_WINDOW: i64 = 2 * MINUTES_PER_HOUR * SECONDS_PER_MINUTE;
const REFRESH_SECONDS: u32 = 60;
const LUNAR_STYLE: &str = "calendar-lunar";
const PIXEL: &str = "pixel-week";
const PAINTED: &str = "painted-week";
const MARKS: [&str; 3] = ["light", "medium", "heavy"];
const MONTH: &str = "%B %Y";
const WEEKDAY_FORMAT: &str = "%a";
const NUMBER_FORMAT: &str = "%-d";
const TIME: &str = "%H:%M";
pub(crate) fn time_label(timestamp: i64) -> String {
    Date::at(timestamp).format(TIME)
}
const ALIGN_CENTER: Int = 3;
const SELECTED: &str = "selected";
const INDEX_KEY: &str = "calendar-index";
const JOIN_KEY: &str = "calendar-join";
pub const OPEN_CALENDAR: (i32, i32) = (530, 230);
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(callback: Idle, data: Obj) -> UInt;
    fn g_timeout_add_seconds(delay: UInt, callback: Idle, data: Obj) -> UInt;
}
struct Event {
    title: String,
    start: i64,
    end: i64,
    all_day: bool,
    join: Option<(&'static str, String)>,
}
fn next_today(events: &[Event], instant: i64, day_start: i64, day_end: i64) -> Option<&Event> {
    events
        .iter()
        .filter(|e| !e.all_day && e.end > instant && (day_start..day_end).contains(&e.start))
        .min_by_key(|e| e.start)
}
fn next_meeting(events: &[Event], instant: i64, vi: bool) -> Option<(bool, String)> {
    let event = events
        .iter()
        .filter(|e| !e.all_day && e.end > instant && e.start <= instant + MEETING_WINDOW)
        .min_by_key(|e| e.start)?;
    let seconds = event.start - instant;
    let minutes = (seconds + SECONDS_PER_MINUTE - 1) / SECONDS_PER_MINUTE;
    let label = if seconds <= 0 {
        if vi { "Bây giờ" } else { "Now" }.to_owned()
    } else if minutes < MINUTES_PER_HOUR {
        format!("{minutes}{}", if vi { "p" } else { "m" })
    } else {
        time_label(event.start)
    };
    Some((event.join.is_some(), label))
}
fn meeting(text: &str) -> Option<(&'static str, String)> {
    let lower = text.to_ascii_lowercase();
    for (pos, _) in lower.match_indices(HTTPS) {
        let url = text[pos..]
            .split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '(' | ')'))
            .next()?
            .trim_end_matches([',', '.', ']']);
        let Some((host, path)) = url[HTTPS.len()..].split_once('/') else {
            continue;
        };
        let host = host.to_ascii_lowercase();
        let route_path = path.split(['?', '#']).next().unwrap_or(path);
        let (route, rest) = route_path.split_once('/').unwrap_or((route_path, ""));
        let provider = if host == "meet.google.com"
            && !route.is_empty()
            && route
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            "Meet"
        } else if (host == "zoom.us" || host.ends_with(".zoom.us"))
            && matches!(route, "j" | "my" | "w")
            && !rest.is_empty()
        {
            "Zoom"
        } else if matches!(host.as_str(), "teams.microsoft.com" | "teams.live.com")
            && (path.starts_with("l/meetup-join/") || path.starts_with("meet/"))
        {
            "Teams"
        } else if host.ends_with(".webex.com")
            && (matches!(route, "meet" | "join") || rest.starts_with("j.php"))
        {
            "Webex"
        } else {
            continue;
        };
        if host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        {
            return Some((provider, url.to_owned()));
        }
    }
    None
}
struct Query {
    serial: u64,
    start: i64,
    end: i64,
    zone: String,
    cancellation: Arc<eds::Cancellation>,
}
struct Update {
    serial: u64,
    result: Result<Vec<Event>, ()>,
}
pub struct Panel {
    pub widget: Obj,
    title: Obj,
    lunar: Obj,
    today: Obj,
    days: [(Obj, Obj, Obj, Obj); DAYS],
    rows: Obj,
    scroll: Obj,
    paper: paper::Sheet,
    beret: beret::Month,
    bar: Obj,
    strip: Obj,
    face: Cell<Skin>,
    shown: Cell<bool>,
    wing: Cell<bool>,
    mirror: Cell<bool>,
    week: Cell<i32>,
    selected: Cell<usize>,
    serial: Cell<u64>,
    anchor: Cell<i64>,
    timer: Cell<u32>,
    events: RefCell<Result<Vec<Event>, ()>>,
    pending: Cell<bool>,
    sender: RefCell<Option<Sender<Query>>>,
    cancellation: RefCell<Option<Arc<eds::Cancellation>>>,
}
unsafe extern "C" fn received(data: Obj) -> i32 {
    let result = Box::from_raw(data.cast::<Update>());
    if let Some(u) = ui() {
        let p = &u.calendar;
        if (p.shown.get() || p.wing.get() || p.mirror.get()) && result.serial == p.serial.get() {
            p.cancellation.borrow_mut().take();
            p.pending.set(false);
            if p.shown.get() {
                *p.events.borrow_mut() = result.result;
                p.draw();
            } else if p.mirror.get() {
                *p.events.borrow_mut() = result.result;
                p.render_mirror(p.events.borrow().as_deref().ok());
            } else {
                let badge = result
                    .result
                    .ok()
                    .and_then(|events| next_meeting(&events, now(), language::vietnamese()));
                media::wings::meeting(badge);
            }
        }
    }
    FALSE
}
fn worker() -> Sender<Query> {
    let (tx, rx) = mpsc::channel::<Query>();
    std::thread::spawn(move || {
        while let Ok(mut q) = rx.recv() {
            while let Ok(new) = rx.try_recv() {
                q = new;
            }
            let out = Box::new(Update {
                serial: q.serial,
                result: eds::load(q.start, q.end, &q.zone, &q.cancellation),
            });
            unsafe {
                g_idle_add(received, Box::into_raw(out).cast());
            }
        }
    });
    tx
}
unsafe extern "C" fn refresh(_: Obj) -> i32 {
    if let Some(u) = ui() {
        if u.calendar.shown.get() || u.calendar.wing.get() || u.calendar.mirror.get() {
            if !u.calendar.pending.get() {
                u.calendar.query(false);
            }
            return TRUE;
        }
    }
    FALSE
}
unsafe extern "C" fn clicked_day(w: Obj, _: Obj) {
    if let Some(u) = ui() {
        let p = &u.calendar;
        p.selected
            .set(g_object_get_data(w, cs(INDEX_KEY).as_ptr()) as usize);
        p.draw();
    }
}
unsafe fn shift(delta: i32) {
    if let Some(u) = ui() {
        let p = &u.calendar;
        p.week
            .set((p.week.get() + delta).clamp(-MAX_WEEKS, MAX_WEEKS));
        p.selected.set(MIDDLE);
        p.query(true);
    }
}
unsafe extern "C" fn prev(_: Obj, _: Obj) {
    shift(-1);
}
unsafe extern "C" fn next(_: Obj, _: Obj) {
    shift(1);
}
unsafe extern "C" fn today(_: Obj, _: Obj) {
    if let Some(u) = ui() {
        u.calendar.week.set(0);
        u.calendar.selected.set(MIDDLE);
        u.calendar.query(true);
    }
}
pub(crate) unsafe fn connect_join(button: Obj) {
    signal!(button, "clicked", join);
}
pub(crate) unsafe fn set_join_url(button: Obj, url: Option<&str>) {
    let ptr = url.map_or(null_mut(), |url| {
        Box::into_raw(Box::new(url.to_owned())).cast()
    });
    g_object_set_data_full(button, cs(JOIN_KEY).as_ptr(), ptr, Some(free_join));
}
unsafe extern "C" fn free_join(ptr: Obj) {
    drop(Box::from_raw(ptr.cast::<String>()));
}
unsafe extern "C" fn join(w: Obj, _: Obj) {
    let p = g_object_get_data(w, cs(JOIN_KEY).as_ptr()).cast::<String>();
    if let Some(url) = p.as_ref() {
        if g_app_info_launch_default_for_uri(cs(url).as_ptr(), null_mut(), null_mut()) == FALSE {
            info(w, language::text("Could not open the meeting link"));
        }
    }
}
unsafe fn label(s: &str, n: &str) -> Obj {
    let l = gtk_label_new(cs(s).as_ptr());
    name(l, n);
    gtk_label_set_xalign(l, 0.);
    l
}
unsafe fn text_button(s: &str) -> Obj {
    let b = gtk_button_new();
    gtk_container_add(b, gtk_label_new(cs(s).as_ptr()));
    b
}
impl Panel {
    pub unsafe fn new() -> Self {
        let widget = gtk_box_new(VERTICAL, 4);
        name(widget, "calendar");
        let bar = gtk_box_new(HORIZONTAL, 3);
        name(bar, "month-binder");
        let title = label("", "calendar-month");
        pack(bar, title, true);
        let reset = text_button("");
        language::label(gtk_bin_get_child(reset), "Today");
        signal!(reset, "clicked", today);
        pack(bar, reset, false);
        let left = button("go-previous-symbolic", "Previous week");
        language::tooltip(left, "Previous week");
        signal!(left, "clicked", prev);
        pack(bar, left, false);
        let right = button("go-next-symbolic", "Next week");
        language::tooltip(right, "Next week");
        signal!(right, "clicked", next);
        pack(bar, right, false);
        pack(widget, bar, false);
        let lunar = label("", LUNAR_STYLE);
        pack(widget, lunar, false);
        let strip = gtk_box_new(HORIZONTAL, 3);
        name(strip, "week-strip");
        pack(widget, strip, false);
        let days = std::array::from_fn(|i| {
            let b = gtk_button_new();
            let box_ = gtk_box_new(VERTICAL, 0);
            let weekday = gtk_label_new(null_mut());
            let number = gtk_label_new(null_mut());
            let mark = gtk_label_new(null_mut());
            name(weekday, "week-day");
            name(number, "day-number");
            name(mark, "day-mark");
            gtk_widget_set_halign(number, ALIGN_CENTER);
            pack(box_, weekday, false);
            pack(box_, number, false);
            pack(box_, mark, false);
            gtk_container_add(b, box_);
            shelf_ui::class(b, "day", true);
            g_object_set_data_full(b, cs(INDEX_KEY).as_ptr(), i as Obj, None);
            signal!(b, "clicked", clicked_day);
            pack(strip, b, true);
            (b, weekday, number, mark)
        });
        let scroll = gtk_scrolled_window_new(null_mut(), null_mut());
        gtk_scrolled_window_set_policy(scroll, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
        let rows = gtk_box_new(VERTICAL, 3);
        gtk_container_add(scroll, rows);
        let paper = paper::Sheet::new(widget);
        let beret = beret::Month::new(widget);
        pack(widget, scroll, true);
        Self {
            widget,
            title,
            lunar,
            today: reset,
            days,
            rows,
            scroll,
            paper,
            beret,
            bar,
            strip,
            face: Cell::new(Skin::Standard),
            shown: Cell::new(false),
            wing: Cell::new(false),
            mirror: Cell::new(false),
            week: Cell::new(0),
            selected: Cell::new(MIDDLE),
            serial: Cell::new(0),
            anchor: Cell::new(0),
            timer: Cell::new(0),
            events: RefCell::new(Ok(Vec::new())),
            pending: Cell::new(false),
            sender: RefCell::new(None),
            cancellation: RefCell::new(None),
        }
    }
    pub unsafe fn display(&self, show: bool) {
        gtk_widget_set_visible(self.widget, show as i32);
        let skin = media::current_skin();
        let changed = self.face.replace(skin) != skin;
        self.paper.display(skin == Skin::Cassette);
        let beret = skin == Skin::Beret;
        self.beret.display(beret);
        shelf_ui::class(self.widget, "beret-calendar", beret);
        gtk_widget_set_visible(self.bar, (!beret) as i32);
        gtk_widget_set_visible(self.strip, (!beret) as i32);
        gtk_widget_set_visible(
            self.scroll,
            (skin != Skin::Cassette && (!beret || self.beret.agenda.get())) as i32,
        );
        self.show_lunar();
        shelf_ui::class(self.widget, "tear-calendar", skin == Skin::Cassette);
        shelf_ui::class(self.widget, PIXEL, skin == Skin::Pixel);
        shelf_ui::class(self.widget, PAINTED, skin == Skin::VanGogh);
        for &(_, weekday, _, mark) in &self.days {
            gtk_widget_set_visible(weekday, (skin != Skin::Cassette) as i32);
            gtk_widget_set_visible(mark, matches!(skin, Skin::Pixel | Skin::VanGogh) as i32);
        }
        if self.shown.replace(show) == show {
            if show && changed {
                self.query(true);
            }
            return;
        }
        self.update_watch();
    }
    pub(crate) unsafe fn watch_mirror(&self, on: bool) {
        if self.mirror.replace(on) != on && !self.shown.get() {
            self.update_watch();
        }
    }
    unsafe fn render_mirror(&self, events: Option<&[Event]>) {
        let today = Date::midnight();
        let instant = now();
        let next = events
            .and_then(|events| next_today(events, instant, today.unix(), today.offset(1).unix()));
        crate::mirror::meeting(
            next.map(|e| {
                let minutes = (e.start - instant) / SECONDS_PER_MINUTE;
                let time = if minutes <= 0 {
                    language::text("Happening now").to_owned()
                } else if language::vietnamese() {
                    format!("Sau {minutes} phút")
                } else {
                    format!("In {minutes} min")
                };
                (
                    if e.title.is_empty() {
                        language::text("Untitled event")
                    } else {
                        &e.title
                    },
                    time,
                    e.join.as_ref().map(|(p, u)| (*p, u.as_str())),
                )
            }),
            events.is_some(),
        );
    }
    pub(crate) unsafe fn watch_meeting(&self, enabled: bool) {
        let enabled = enabled && self.week.get() == 0;
        if self.wing.replace(enabled) != enabled {
            if !enabled {
                media::wings::meeting(None);
            }
            if !self.shown.get() {
                self.update_watch();
            }
        }
    }
    unsafe fn update_watch(&self) {
        if self.shown.get() || self.wing.get() || self.mirror.get() {
            self.query(true);
            if self.timer.get() != 0 {
                return;
            }
            self.timer
                .set(g_timeout_add_seconds(REFRESH_SECONDS, refresh, null_mut()));
        } else {
            cancel(&self.timer);
            if let Some(active) = self.cancellation.borrow_mut().take() {
                active.cancel();
            }
            self.serial.set(self.serial.get() + 1);
        }
    }
    unsafe fn query(&self, clear: bool) {
        let today = Date::midnight();
        if !self.shown.get() {
            let start = now();
            let end = if self.mirror.get() {
                today.offset(1).unix()
            } else {
                start + MEETING_WINDOW + 1
            };
            self.request(start, end, today.zone());
            return;
        }
        let beret = self.face.get() == Skin::Beret;
        if beret && !self.beret.agenda.get() {
            if let Some(job) = self.cancellation.borrow_mut().take() {
                job.cancel();
            }
            self.serial.set(self.serial.get() + 1);
            self.pending.set(false);
            self.beret.draw();
            return;
        }
        let start = if beret {
            self.beret.selected()
        } else {
            today.offset(self.week.get() * DAYS as i32 - MIDDLE as i32)
        };
        if self.anchor.replace(start.unix()) != start.unix() || clear {
            *self.events.borrow_mut() = Ok(Vec::new());
            self.pending.set(true);
            self.draw();
        }
        self.request(
            start.unix(),
            start.offset(if beret { 1 } else { DAYS as i32 }).unix(),
            today.zone(),
        );
    }
    unsafe fn request(&self, start: i64, end: i64, zone: String) {
        let serial = self.serial.get() + 1;
        self.serial.set(serial);
        let cancellation = Arc::new(eds::Cancellation::new());
        if let Some(old) = self.cancellation.replace(Some(cancellation.clone())) {
            old.cancel();
        }
        let q = Query {
            cancellation,
            serial,
            start,
            end,
            zone,
        };
        let result = self.sender.borrow_mut().get_or_insert_with(worker).send(q);
        self.pending.set(true);
        if result.is_err() {
            *self.sender.borrow_mut() = None;
            self.pending.set(false);
            if self.shown.get() {
                *self.events.borrow_mut() = Err(());
                self.draw();
            } else if self.mirror.get() {
                self.render_mirror(None);
            } else {
                media::wings::meeting(None);
            }
        }
    }
    unsafe fn show_lunar(&self) {
        let visible =
            language::vietnamese() && (self.face.get() != Skin::Beret || self.beret.agenda.get());
        gtk_widget_set_visible(self.lunar, visible as Int);
    }
    pub(crate) unsafe fn language_changed(&self) {
        if self.mirror.get() {
            self.render_mirror(self.events.borrow().as_deref().ok());
        }
        if self.shown.get() {
            self.draw();
        }
    }
    unsafe fn draw(&self) {
        let base = Date::at(self.anchor.get());
        let current = Date::midnight().unix();
        let day = if self.face.get() == Skin::Beret {
            self.beret.draw();
            self.beret.selected()
        } else {
            base.offset(self.selected.get() as i32)
        };
        gtk_label_set_text(self.title, cs(&day.format(MONTH)).as_ptr());
        self.show_lunar();
        if language::vietnamese() {
            gtk_label_set_text(self.lunar, cs(&day.lunar_label()).as_ptr());
        }
        gtk_widget_set_visible(self.today, (day.unix() != current) as i32);
        let result = self.events.borrow();
        let events = result.as_ref().map(Vec::as_slice).unwrap_or(&[]);
        for (i, &(b, weekday, number, _)) in self.days.iter().enumerate() {
            let date = base.offset(i as i32);
            let end = date.offset(1).unix();
            gtk_label_set_text(weekday, cs(&date.format(WEEKDAY_FORMAT)).as_ptr());
            gtk_label_set_text(number, cs(&date.format(NUMBER_FORMAT)).as_ptr());
            shelf_ui::class(b, SELECTED, i == self.selected.get());
            shelf_ui::class(b, "today", date.unix() == current);
            let count = events
                .iter()
                .filter(|e| e.start < end && e.end > date.unix())
                .count()
                .min(MARKS.len());
            shelf_ui::class(b, "busy", count > 0);
            for (level, mark) in MARKS.iter().enumerate() {
                shelf_ui::class(b, mark, level + 1 == count);
            }
        }
        let paper = self.face.get() == Skin::Cassette;
        let rows = if paper {
            self.paper.page(&day, day.unix() == current)
        } else {
            self.rows
        };
        let children = gtk_container_get_children(rows);
        let mut node = children;
        while !node.is_null() {
            gtk_widget_destroy((*node).data);
            node = (*node).next;
        }
        g_list_free(children);
        let lower = if day.unix() == current {
            now()
        } else {
            day.unix()
        };
        let upper = day.offset(1).unix();
        let mut count = 0;
        for e in events.iter().filter(|e| e.start < upper && e.end > lower) {
            let row = gtk_box_new(HORIZONTAL, 8);
            let time = if e.all_day {
                language::text("All day").to_string()
            } else {
                Date::at(e.start).format(TIME)
            };
            pack(row, label(&time, "event-time"), false);
            let title = label(
                if e.title.is_empty() {
                    language::text("Untitled event")
                } else {
                    &e.title
                },
                "event-title",
            );
            gtk_label_set_ellipsize(title, ELLIPSIZE_END);
            pack(row, title, true);
            if let Some((provider, url)) = &e.join {
                let join_label = format!("{} {provider}", language::text("Join"));
                let b = text_button(&join_label);
                info(b, &join_label);
                set_join_url(b, Some(url));
                connect_join(b);
                pack(row, b, false);
            }
            pack(rows, row, false);
            count += 1;
        }
        if count == 0 {
            let msg = if self.pending.get() {
                "Loading calendar…"
            } else if result.is_err() {
                "Calendar service unavailable"
            } else if paper {
                "Nothing planned ✌︎"
            } else if day.unix() == current {
                "No more events today"
            } else {
                "No events"
            };
            pack(rows, label(language::text(msg), "calendar-status"), false);
        }
        gtk_widget_show_all(rows);
    }
}
#[link(name = "gtk-3")]
extern "C" {
    fn gtk_bin_get_child(widget: Obj) -> Obj;
    fn gtk_widget_set_halign(widget: Obj, align: Int);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn meeting_wing_uses_timed_events_and_localized_countdowns() {
        let event = |start, end, all_day| Event {
            title: String::new(),
            start,
            end,
            all_day,
            join: None,
        };
        let events = [
            event(0, 300, true),
            event(2, 20, false),
            event(82, 180, false),
        ];
        assert_eq!(next_meeting(&events, 20, false), Some((false, "2m".into())));
        assert_eq!(next_meeting(&events, 22, true), Some((false, "1p".into())));
        assert_eq!(
            next_meeting(&events, 82, true),
            Some((false, "Bây giờ".into()))
        );
        assert_eq!(next_meeting(&events, 180, false), None);
        assert_eq!(
            next_meeting(
                &[event(MEETING_WINDOW + 1, MEETING_WINDOW + 20, false)],
                0,
                false
            ),
            None
        );
    }
    #[test]
    fn mirror_looks_through_today_after_excluding_ended_and_all_day_events() {
        let make = |start, end, all_day| Event {
            start,
            end,
            all_day,
            title: String::new(),
            join: None,
        };
        let events = [
            make(0, 10000, true),
            make(-1000, 200, false),
            make(10, 90, false),
            make(8100, 8500, false),
            make(10000, 10500, false),
        ];
        assert_eq!(
            next_today(&events, 100, 0, 10000).map(|e| e.start),
            Some(8100)
        );
        assert!(next_today(&events, 8600, 0, 10000).is_none());
    }
    #[test]
    fn recognizes_only_supported_meetings() {
        for (text, provider) in [
            ("Room <https://meet.google.com/abc-defg-hij>", Some("Meet")),
            ("https://org.zoom.us/j/123", Some("Zoom")),
            ("https://teams.live.com/meet/123", Some("Teams")),
            ("https://team.webex.com/meet/123", Some("Webex")),
            ("https://attacker.invalid@meet.google.com/test", None),
            ("https://meet.google.com.fake.invalid/abc", None),
            ("https://zoom.us/info", None),
        ] {
            assert_eq!(meeting(text).map(|m| m.0), provider);
        }
    }
}

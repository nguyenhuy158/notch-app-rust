mod beret;
mod cassette;
mod weekly;
pub(crate) mod wing;
use block::ConcreteBlock;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::ffi::CStr;
use std::sync::Once;

#[link(name = "EventKit", kind = "framework")]
extern "C" {}

const CLASS: &str = "RoostRustWeekCalendar";
const OFFSET: &str = "weekOffset";
const SELECTED: &str = "selectedOffset";
const STORE: &str = "eventStore";
const WIDTH: f64 = 229.;
const HEIGHT: f64 = 130.;
const WEEK: isize = 7;
const HALF_WEEK: isize = WEEK / 2;
const MONTH_UNIT: usize = 1 << 3;
const YEAR_UNIT: usize = 1 << 2;
const VI_LOCALE: &str = "vi_VN";
const EN_LOCALE: &str = "en_US";
const DAY_UNIT: usize = 1 << 4;
const EVENT_ENTITY: usize = 0;
const UNDETERMINED: isize = 0;
const FULL_ACCESS: isize = 3;
const PREVIOUS: isize = -101;
const NEXT: isize = -102;
const TODAY: isize = -103;
const PRIVACY_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars";
const DAY_WIDTH: f64 = WIDTH / WEEK as f64;
const ROW_HEIGHT: f64 = 16.;
const EVENTS_HEIGHT: f64 = 44.;
const EVENT_STORE_CHANGED: &str = "EKEventStoreChangedNotification";
const JOIN_WIDTH: f64 = 48.;
const MEETING_PATTERN: &str = r#"https://(?:meet\.google\.com/[a-z0-9-]+|(?:[a-z0-9-]+\.)*zoom\.us/(?:j|my|w)/[^\s<>"']+|teams\.(?:microsoft\.com|live\.com)/(?:l/meetup-join|meet)/[^\s<>"']+|(?:[a-z0-9-]+\.)+webex\.com/(?:meet|join|[a-z0-9.-]+/j\.php)[^\s<>"']*)"#;
const FONT_MONTH: f64 = 12.;
const FONT_BODY: f64 = 11.;
const FONT_WEEKDAY: f64 = 10.;

unsafe fn string(value: &str) -> id {
    let value = NSString::alloc(nil).init_str(value);
    msg_send![value, autorelease]
}

unsafe fn text(value: id) -> String {
    if value == nil {
        return String::new();
    }
    let ptr: *const i8 = msg_send![value, UTF8String];
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

unsafe fn label(parent: id, title: &str, frame: NSRect, size: f64, centered: bool) -> id {
    let field: id = msg_send![class!(NSTextField),labelWithString:string(title)];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:size];
    crate::theme::set_font(field, font);
    let color: id = if crate::theme::current() == crate::theme::Theme::VanGogh {
        weekly::cream()
    } else {
        msg_send![class!(NSColor), whiteColor]
    };
    let _: () = msg_send![field,setTextColor:color];
    if centered {
        const CENTER: isize = 1;
        let _: () = msg_send![field,setAlignment:CENTER];
    }
    let _: () = msg_send![field,setFrame:frame];
    let _: () = msg_send![parent,addSubview:field];
    field
}

unsafe fn button(parent: id, title: &str, frame: NSRect, tag: isize, action: Sel) -> id {
    let b: id =
        msg_send![class!(NSButton),buttonWithTitle:string(title) target:parent action:action];
    let _: () = msg_send![b,setTag:tag];
    let _: () = msg_send![b,setBordered:NO];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![parent,addSubview:b];
    b
}

pub(crate) unsafe fn status() -> isize {
    msg_send![class!(EKEventStore), authorizationStatusForEntityType:EVENT_ENTITY]
}

extern "C" fn permit(this: &Object, _: Sel, _: id) {
    unsafe {
        if status() != UNDETERMINED {
            let url: id = msg_send![class!(NSURL),URLWithString:string(PRIVACY_URL)];
            let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: BOOL = msg_send![workspace,openURL:url];
            return;
        }
        let store: id = *this.get_ivar(STORE);
        let view: id = msg_send![this, retain];
        let completion=ConcreteBlock::new(move |_:BOOL,_:id| {
            let _:()=msg_send![view,performSelectorOnMainThread:sel!(reloadCalendar:) withObject:nil waitUntilDone:NO];
            let _:()=msg_send![view,release];
        }).copy();
        let _: () = msg_send![store,requestFullAccessToEventsWithCompletion:&*completion];
    }
}

extern "C" fn select(this: &mut Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        let offset: isize = *this.get_ivar(OFFSET);
        let (week, day) = match tag {
            PREVIOUS => (offset - 1, 0),
            NEXT => (offset + 1, 0),
            TODAY => (0, 0),
            day => (offset, day),
        };
        let old_day: isize = *this.get_ivar(SELECTED);
        let page = if (offset, old_day) != (week, day) {
            cassette::snapshot(this)
        } else {
            nil
        };
        this.set_ivar(OFFSET, week);
        this.set_ivar(SELECTED, day);
        refresh(this);
        if offset != week {
            crate::wings::choices::calendar_changed();
        }
        if page != nil {
            cassette::tear(this, page);
        }
    }
}

unsafe fn add_days(calendar: id, date: id, days: isize) -> id {
    msg_send![calendar,dateByAddingUnit:DAY_UNIT value:days toDate:date options:0usize]
}

unsafe fn format(formatter: id, date: id, pattern: &str) -> String {
    let _: () = msg_send![formatter,setDateFormat:string(pattern)];
    text(msg_send![formatter,stringFromDate:date])
}

unsafe fn lunar_label(cal: id, selected: id) -> String {
    let day: isize = msg_send![cal,component:DAY_UNIT fromDate:selected];
    let month: isize = msg_send![cal,component:MONTH_UNIT fromDate:selected];
    let year: isize = msg_send![cal,component:YEAR_UNIT fromDate:selected];
    lunar::label(day as i32, month as i32, year as i32)
}

unsafe fn meeting(event: id) -> Option<(String, id)> {
    const CASE_INSENSITIVE_REGEX: usize = (1 << 10) | 1;
    let url: id = msg_send![event, URL];
    let direct: id = if url == nil {
        nil
    } else {
        msg_send![url, absoluteString]
    };
    let location: id = msg_send![event, location];
    let notes: id = msg_send![event, notes];
    for field in [direct, location, notes] {
        if field == nil {
            continue;
        }
        let range: cocoa::foundation::NSRange =
            msg_send![field,rangeOfString:string(MEETING_PATTERN) options:CASE_INSENSITIVE_REGEX];
        if range.length == 0 {
            continue;
        }
        let value: id = msg_send![field,substringWithRange:range];
        let url: id = msg_send![class!(NSURL),URLWithString:value];
        if url == nil {
            continue;
        }
        let host = text(msg_send![url, host]).to_lowercase();
        let provider = if host == "meet.google.com" {
            "Meet"
        } else if host == "zoom.us" || host.ends_with(".zoom.us") {
            "Zoom"
        } else if host == "teams.microsoft.com" || host == "teams.live.com" {
            "Teams"
        } else if host.ends_with(".webex.com") {
            "Webex"
        } else {
            continue;
        };
        return Some((provider.into(), url));
    }
    None
}

pub enum NextMeeting {
    PermissionRequired,
    NoneToday,
    Scheduled {
        title: String,
        when: String,
        join: Option<(String, id)>,
        color: id,
    },
}

fn meeting_time(seconds: f64, start: &str, end: &str, vi: bool) -> String {
    const SECONDS_PER_MINUTE: i64 = 60;
    const MINUTES_PER_HOUR: i64 = 60;
    let minutes = seconds as i64 / SECONDS_PER_MINUTE;
    match (minutes, vi) {
        (..=0, true) => format!("Đang diễn ra · đến {end}"),
        (..=0, false) => format!("Now · until {end}"),
        (1..MINUTES_PER_HOUR, true) => format!("Sau {minutes} phút · {start}"),
        (1..MINUTES_PER_HOUR, false) => format!("In {minutes} min · {start}"),
        _ => format!("{start} – {end}"),
    }
}

pub unsafe fn next_meeting(view: id) -> NextMeeting {
    if view == nil || status() != FULL_ACCESS {
        return NextMeeting::PermissionRequired;
    }
    let store: id = *(*view).get_ivar(STORE);
    let now: id = msg_send![class!(NSDate), date];
    let cal: id = msg_send![class!(NSCalendar), currentCalendar];
    let today: id = msg_send![cal,startOfDayForDate:now];
    let tomorrow = add_days(cal, today, 1);
    let query: id =
        msg_send![store,predicateForEventsWithStartDate:today endDate:tomorrow calendars:nil];
    let items: id = msg_send![store,eventsMatchingPredicate:query];
    let count: usize = msg_send![items, count];
    let next = (0..count)
        .filter_map(|index| {
            let event: id = msg_send![items,objectAtIndex:index];
            let all_day: BOOL = msg_send![event, isAllDay];
            let start: id = msg_send![event, startDate];
            let end: id = msg_send![event, endDate];
            let starts_today: BOOL = msg_send![cal,isDate:start inSameDayAsDate:now];
            let remaining: f64 = msg_send![end,timeIntervalSinceDate:now];
            if all_day == YES || starts_today != YES || remaining <= 0. {
                return None;
            }
            let seconds: f64 = msg_send![start,timeIntervalSinceDate:now];
            Some((seconds, event, start, end))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let Some((seconds, event, start, end)) = next else {
        return NextMeeting::NoneToday;
    };
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let start = format(formatter, start, "HH:mm");
    let end = format(formatter, end, "HH:mm");
    let _: () = msg_send![formatter, release];
    let vi = crate::language::is_vietnamese();
    let name = text(msg_send![event, title]);
    let calendar: id = msg_send![event, calendar];
    let color: id = if calendar == nil {
        nil
    } else {
        msg_send![calendar, color]
    };
    NextMeeting::Scheduled {
        title: if name.is_empty() {
            if vi {
                "(Không tiêu đề)"
            } else {
                "(No title)"
            }
            .into()
        } else {
            name
        },
        when: meeting_time(seconds, &start, &end, vi),
        join: meeting(event),
        color,
    }
}

#[cfg(test)]
mod mirror_time_tests {
    use super::meeting_time;
    #[test]
    fn mirror_meeting_time_uses_swift_minute_boundaries() {
        assert_eq!(
            meeting_time(-120., "09:00", "10:00", false),
            "Now · until 10:00"
        );
        assert_eq!(
            meeting_time(3599., "09:00", "10:00", true),
            "Sau 59 phút · 09:00"
        );
        assert_eq!(meeting_time(3600., "09:00", "10:00", true), "09:00 – 10:00");
    }
}

pub(super) extern "C" fn join(_: &Object, _: Sel, sender: id) {
    unsafe {
        let cell: id = msg_send![sender, cell];
        let url: id = msg_send![cell, representedObject];
        if url != nil {
            let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: BOOL = msg_send![workspace,openURL:url];
        }
    }
}

unsafe fn event_items(view: id, start: id, end: id) -> id {
    let store: id = *(*view).get_ivar(STORE);
    let query: id =
        msg_send![store,predicateForEventsWithStartDate:start endDate:end calendars:nil];
    msg_send![store,eventsMatchingPredicate:query]
}

unsafe fn events(
    view: id,
    items: id,
    span: (id, id),
    now: id,
    today: bool,
    formatter: id,
    vi: bool,
) {
    let lower: f64 = msg_send![
        if today { now } else { span.0 },
        timeIntervalSinceReferenceDate
    ];
    let upper: f64 = msg_send![span.1, timeIntervalSinceReferenceDate];
    let count: usize = msg_send![items, count];
    let mut rows = Vec::new();
    for index in 0..count {
        let event: id = msg_send![items,objectAtIndex:index];
        let finish: id = msg_send![event, endDate];
        let until: f64 = msg_send![finish, timeIntervalSinceReferenceDate];
        if until <= lower {
            continue;
        }
        let daylong: BOOL = msg_send![event, isAllDay];
        let begin: id = msg_send![event, startDate];
        let time: f64 = msg_send![begin, timeIntervalSinceReferenceDate];
        if time >= upper {
            continue;
        }
        let when = if daylong == YES {
            if vi { "Cả ngày" } else { "All day" }.into()
        } else {
            format(formatter, begin, "HH:mm")
        };
        let title = text(msg_send![event, title]);
        rows.push((
            daylong != YES,
            time,
            format!("{when}   {title}"),
            meeting(event),
        ));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    if rows.is_empty() {
        let message = match (vi, today) {
            (true, true) => "Hôm nay không còn sự kiện",
            (true, false) => "Không có sự kiện",
            (false, true) => "No more events today",
            (false, false) => "No events",
        };
        label(
            view,
            message,
            rect(2., EVENTS_HEIGHT - ROW_HEIGHT, WIDTH, ROW_HEIGHT),
            FONT_BODY,
            false,
        );
        return;
    }
    let scroll: id = msg_send![class!(NSScrollView), alloc];
    let scroll: id = msg_send![scroll,initWithFrame:rect(0.,0.,WIDTH,EVENTS_HEIGHT)];
    let doc: id = msg_send![class!(NSView), alloc];
    let height = (rows.len() as f64 * ROW_HEIGHT).max(EVENTS_HEIGHT);
    let doc: id = msg_send![doc,initWithFrame:rect(0.,0.,WIDTH,height)];
    for (index, (_, _, row, meeting)) in rows.iter().enumerate() {
        let y = height - (index + 1) as f64 * ROW_HEIGHT;
        let title_width = if let Some((name, url)) = meeting {
            let b = button(
                doc,
                name,
                rect(WIDTH - JOIN_WIDTH, y, JOIN_WIDTH, ROW_HEIGHT),
                0,
                sel!(joinMeeting:),
            );
            let _: () = msg_send![b,setTarget:view];
            let cell: id = msg_send![b, cell];
            let _: () = msg_send![cell,setRepresentedObject:*url];
            WIDTH - JOIN_WIDTH
        } else {
            WIDTH
        };
        label(
            doc,
            row,
            rect(2., y, title_width - 2., ROW_HEIGHT),
            FONT_BODY,
            false,
        );
    }
    let _: () = msg_send![scroll,setDrawsBackground:NO];
    let _: () = msg_send![scroll,setDocumentView:doc];
    let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,height-EVENTS_HEIGHT)];
    let _: () = msg_send![view,addSubview:scroll];
    let _: () = msg_send![doc, release];
    let _: () = msg_send![scroll, release];
}

pub unsafe fn refresh(view: id) {
    let subs: id = msg_send![view, subviews];
    let copy: id = msg_send![subs, copy];
    let count: usize = msg_send![copy, count];
    for i in 0..count {
        let child: id = msg_send![copy,objectAtIndex:i];
        let _: () = msg_send![child, removeFromSuperview];
    }
    let _: () = msg_send![copy, release];
    let offset: isize = *(*view).get_ivar(OFFSET);
    let selected: isize = *(*view).get_ivar(SELECTED);
    let cal: id = msg_send![class!(NSCalendar),calendarWithIdentifier:string("gregorian")];
    let now: id = msg_send![class!(NSDate), date];
    let today: id = msg_send![cal,startOfDayForDate:now];
    let center = add_days(cal, today, offset * WEEK);
    let selected_date = add_days(cal, center, selected);
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let _: () = msg_send![formatter, autorelease];
    let vi = crate::language::is_vietnamese();
    let locale: id = msg_send![class!(NSLocale),localeWithLocaleIdentifier:string(if vi {VI_LOCALE} else {EN_LOCALE})];
    let _: () = msg_send![formatter,setLocale:locale];
    if crate::theme::current() == crate::theme::Theme::Cassette {
        cassette::render(view, cal, center, selected_date, now, formatter, vi);
        return;
    }
    let access = status();
    let selected_end = add_days(cal, selected_date, 1);
    let decorated = weekly::active();
    let items = if access != FULL_ACCESS {
        nil
    } else if decorated {
        event_items(
            view,
            add_days(cal, center, -HALF_WEEK),
            add_days(cal, center, HALF_WEEK + 1),
        )
    } else if crate::theme::current() != crate::theme::Theme::Beret
        || *(*view).get_ivar::<BOOL>(beret::AGENDA) == YES
    {
        event_items(view, selected_date, selected_end)
    } else {
        nil
    };
    if crate::theme::current() == crate::theme::Theme::Beret {
        if beret::render(view, cal, selected_date, today, formatter, vi) {
            return;
        }
    } else {
        if decorated {
            weekly::background(view);
        }
        let month = format(
            formatter,
            selected_date,
            if vi { "'Tháng' M, yyyy" } else { "MMMM yyyy" },
        );
        label(
            view,
            &month,
            rect(2., if vi { 113. } else { 105. }, 135., 17.),
            FONT_MONTH,
            false,
        );
        if vi {
            let annotation = lunar_label(cal, selected_date);
            label(view, &annotation, rect(2., 99., 170., 14.), 9.5, false);
        }
        let nav = sel!(chooseCalendarDay:);
        if offset != 0 {
            button(
                view,
                if vi { "Hôm nay" } else { "Today" },
                rect(120., 106., 55., 22.),
                TODAY,
                nav,
            );
        }
        button(view, "‹", rect(177., 106., 23., 22.), PREVIOUS, nav);
        button(view, "›", rect(202., 106., 23., 22.), NEXT, nav);
        for day in -HALF_WEEK..=HALF_WEEK {
            let date = add_days(cal, center, day);
            let x = (day + HALF_WEEK) as f64 * DAY_WIDTH;
            let weekday = label(
                view,
                &format(formatter, date, "EEEEE"),
                rect(x, 83., DAY_WIDTH, 17.),
                FONT_WEEKDAY,
                true,
            );
            let b = button(
                view,
                &format(formatter, date, "d"),
                rect(x + 3., 55., DAY_WIDTH - 6., 25.),
                day,
                nav,
            );
            if decorated {
                weekly::day(weekly::Day {
                    view,
                    button: b,
                    weekday,
                    cal,
                    date,
                    items,
                    x,
                    today: offset == 0 && day == 0,
                    selected: day == selected,
                });
                continue;
            }
            if offset == 0 && day == 0 || day == selected {
                let _: () = msg_send![b,setWantsLayer:YES];
                let layer: id = msg_send![b, layer];
                let color: id = if offset == 0 && day == 0 {
                    msg_send![class!(NSColor), systemRedColor]
                } else {
                    msg_send![class!(NSColor), darkGrayColor]
                };
                let cg: *const std::ffi::c_void = msg_send![color, CGColor];
                let _: () = msg_send![layer,setBackgroundColor:cg];
                let _: () = msg_send![layer,setCornerRadius:12.5f64];
            }
        }
    }
    if access == FULL_ACCESS {
        events(
            view,
            items,
            (selected_date, selected_end),
            now,
            offset == 0 && selected == 0,
            formatter,
            vi,
        );
    } else {
        let title = match (vi, access == UNDETERMINED) {
            (true, true) => "Cho phép đọc lịch",
            (true, false) => "Cài đặt quyền lịch",
            (false, true) => "Allow calendar access",
            (false, false) => "Open calendar privacy settings",
        };
        button(
            view,
            title,
            rect(0., 12., WIDTH, 28.),
            0,
            sel!(allowCalendar:),
        );
    }
}

extern "C" fn reload(this: &mut Object, _: Sel, _: id) {
    unsafe {
        refresh(this);
        crate::wings::choices::calendar_changed();
    }
}
extern "C" fn changed(this: &Object, _: Sel, _: id) {
    unsafe {
        let _: () = msg_send![this,performSelectorOnMainThread:sel!(reloadCalendar:) withObject:nil waitUntilDone:NO];
    }
}

extern "C" fn dealloc(this: &mut Object, _: Sel) {
    unsafe {
        let notifications: id = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: () = msg_send![notifications,removeObserver:this as *mut Object];
        let store: id = *this.get_ivar(STORE);
        let _: () = msg_send![store, release];
        let _: () = msg_send![super(this, class!(NSView)), dealloc];
    }
}

pub unsafe fn make() -> id {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let mut c = ClassDecl::new(CLASS, class!(NSView)).unwrap();
        c.add_ivar::<BOOL>(beret::AGENDA);
        c.add_ivar::<isize>(OFFSET);
        c.add_method(
            sel!(beretNavigate:),
            beret::navigate as extern "C" fn(&mut Object, Sel, id),
        );
        c.add_ivar::<isize>(SELECTED);
        c.add_ivar::<id>(STORE);
        c.add_method(
            sel!(chooseCalendarDay:),
            select as extern "C" fn(&mut Object, Sel, id),
        );
        c.add_method(
            sel!(allowCalendar:),
            permit as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(
            sel!(reloadCalendar:),
            reload as extern "C" fn(&mut Object, Sel, id),
        );
        c.add_method(sel!(joinMeeting:), join as extern "C" fn(&Object, Sel, id));
        c.add_method(
            sel!(calendarChanged:),
            changed as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(sel!(dealloc), dealloc as extern "C" fn(&mut Object, Sel));
        c.register();
    });
    let view: id = msg_send![objc::runtime::Class::get(CLASS).unwrap(), alloc];
    let view: id = msg_send![view,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let store: id = msg_send![class!(EKEventStore), new];
    (*view).set_ivar(STORE, store);
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:view selector:sel!(calendarChanged:) name:string(EVENT_STORE_CHANGED) object:store];
    refresh(view);
    view
}

#[path = "../../shared/lunar.rs"]
mod lunar;

#[cfg(test)]
mod meeting_tests {
    use super::*;
    use cocoa::foundation::NSAutoreleasePool;

    #[test]
    fn recognizes_only_conference_urls_without_saving_any_event() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let store: id = msg_send![class!(EKEventStore), new];
            let event: id = msg_send![class!(EKEvent),eventWithEventStore:store];
            for (notes, expected) in [
                ("Link: https://meet.google.com/abc-defg-hij", Some("Meet")),
                ("<https://example.zoom.us/j/123>", Some("Zoom")),
                (
                    "https://teams.microsoft.com/l/meetup-join/example",
                    Some("Teams"),
                ),
                ("https://example.webex.com/meet/room", Some("Webex")),
                ("https://evilzoom.us/j/123", None),
                ("https://teams.microsoft.com.evil.example/meet/123", None),
            ] {
                let _: () = msg_send![event,setNotes:string(notes)];
                assert_eq!(
                    meeting(event)
                        .as_ref()
                        .map(|(provider, _)| provider.as_str()),
                    expected
                );
            }
            let _: () = msg_send![store, release];
            let _: () = msg_send![pool, drain];
        }
    }
}

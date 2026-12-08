mod beret;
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
    let color: id = msg_send![class!(NSColor), whiteColor];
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

unsafe fn status() -> isize {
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
        this.set_ivar(OFFSET, week);
        this.set_ivar(SELECTED, day);
        refresh(this);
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

unsafe fn events(view: id, start: id, end: id, now: id, today: bool, formatter: id, vi: bool) {
    let store: id = *(*view).get_ivar(STORE);
    let query: id =
        msg_send![store,predicateForEventsWithStartDate:start endDate:end calendars:nil];
    let items: id = msg_send![store,eventsMatchingPredicate:query];
    let count: usize = msg_send![items, count];
    let mut rows = Vec::new();
    for index in 0..count {
        let event: id = msg_send![items,objectAtIndex:index];
        let finish: id = msg_send![event, endDate];
        let remaining: f64 = msg_send![finish,timeIntervalSinceDate:now];
        if today && remaining <= 0. {
            continue;
        }
        let daylong: BOOL = msg_send![event, isAllDay];
        let begin: id = msg_send![event, startDate];
        let time: f64 = msg_send![begin, timeIntervalSinceReferenceDate];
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
    if crate::theme::current() == crate::theme::Theme::Beret {
        if beret::render(view, cal, selected_date, today, formatter, vi) {
            return;
        }
    } else {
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
            label(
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
    let access = status();
    if access == FULL_ACCESS {
        events(
            view,
            selected_date,
            add_days(cal, selected_date, 1),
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
    unsafe { refresh(this) }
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

mod lunar {
    use std::f64::consts::PI;

    const TZ_HOURS: f64 = 7.;
    const LUNATION: f64 = 29.530588853;
    const EPOCH: f64 = 2_415_021.;
    const GREGORIAN_REFORM: i32 = 2_299_161;

    fn julian(day: i32, month: i32, year: i32) -> i32 {
        let adjust = (14 - month) / 12;
        let y = year + 4800 - adjust;
        let m = month + 12 * adjust - 3;
        let common = day + (153 * m + 2) / 5 + 365 * y + y / 4;
        let gregorian = common - y / 100 + y / 400 - 32045;
        if gregorian < GREGORIAN_REFORM {
            common - 32083
        } else {
            gregorian
        }
    }

    fn sin(degrees: f64) -> f64 {
        degrees.to_radians().sin()
    }

    fn new_moon(k: i32) -> i32 {
        let k = f64::from(k);
        let t = k / 1236.85;
        let t2 = t * t;
        let t3 = t2 * t;
        let base = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3
            + 0.00033 * sin(166.56 + 132.87 * t - 0.009173 * t2);
        let solar_anomaly = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
        let lunar_anomaly = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
        let latitude = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
        let m = solar_anomaly;
        let n = lunar_anomaly;
        let f = latitude;
        let correction = (0.1734 - 0.000393 * t) * sin(m) + 0.0021 * sin(2. * m) - 0.4068 * sin(n)
            + 0.0161 * sin(2. * n)
            - 0.0004 * sin(3. * n)
            + 0.0104 * sin(2. * f)
            - 0.0051 * sin(m + n)
            - 0.0074 * sin(m - n)
            + 0.0004 * sin(2. * f + m)
            - 0.0004 * sin(2. * f - m)
            - 0.0006 * sin(2. * f + n)
            + 0.0010 * sin(2. * f - n)
            + 0.0005 * sin(2. * n + m);
        let delta_t = if t < -11. {
            0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00845 * t3 - 0.000000081 * t * t3
        } else {
            -0.000278 + 0.000265 * t + 0.000262 * t2
        };
        (base + correction - delta_t + 0.5 + TZ_HOURS / 24.).floor() as i32
    }

    fn solar_sector(day: i32) -> i32 {
        let t = (f64::from(day) - 0.5 - TZ_HOURS / 24. - 2451545.) / 36525.;
        let m = 357.52910 + 35999.05030 * t - 0.0001559 * t * t - 0.00000048 * t * t * t;
        let longitude = 280.46645
            + 36000.76983 * t
            + 0.0003032 * t * t
            + (1.914600 - 0.004817 * t - 0.000014 * t * t) * sin(m)
            + (0.019993 - 0.000101 * t) * sin(2. * m)
            + 0.000290 * sin(3. * m);
        (longitude.to_radians().rem_euclid(2. * PI) * 6. / PI).floor() as i32
    }

    fn lunation(day: i32) -> i32 {
        ((f64::from(day) - EPOCH) / LUNATION).floor() as i32
    }
    fn month_eleven(year: i32) -> i32 {
        let k = lunation(julian(31, 12, year));
        let nm = new_moon(k);
        if solar_sector(nm) >= 9 {
            new_moon(k - 1)
        } else {
            nm
        }
    }

    fn leap_offset(first: i32) -> i32 {
        let k = ((f64::from(first) - EPOCH) / LUNATION + 0.5).floor() as i32;
        let mut previous = solar_sector(new_moon(k + 1));
        for index in 2..14 {
            let current = solar_sector(new_moon(k + index));
            if previous == current {
                return index - 1;
            }
            previous = current;
        }
        13
    }

    fn from_julian(day: i32, year: i32) -> (i32, i32, i32, bool) {
        let k = lunation(day);
        let mut start = new_moon(k + 1);
        if start > day {
            start = new_moon(k);
        }
        let anchor = month_eleven(year);
        let (first, last, mut lunar_year) = if anchor >= start {
            (month_eleven(year - 1), anchor, year)
        } else {
            (anchor, month_eleven(year + 1), year + 1)
        };
        let diff = (start - first) / 29;
        let mut month = diff + 11;
        let mut leap = false;
        if last - first > 365 {
            let offset = leap_offset(first);
            if diff >= offset {
                month -= 1;
                leap = diff == offset;
            }
        }
        if month > 12 {
            month -= 12;
        }
        if month >= 11 && diff < 4 {
            lunar_year -= 1;
        }
        (day - start + 1, month, lunar_year, leap)
    }

    pub(super) fn label(day: i32, month: i32, year: i32) -> String {
        let jd = julian(day, month, year);
        let (d, m, y, leap) = from_julian(jd, year);
        if d == 1 && m == 1 && !leap {
            return "Mùng 1 Tết".into();
        }
        let month_text = format!("{m}{}", if leap { " nhuận" } else { "" });
        let mut text = match d {
            1 => format!("Mùng 1/{month_text}"),
            15 => format!("Rằm tháng {month_text}"),
            _ => format!("{d}/{month_text} ÂL"),
        };
        let earliest = julian(21, 1, y + 1);
        if earliest - jd <= 60 {
            if let Some(left) = (earliest..earliest + 31)
                .find(|&j| matches!(from_julian(j, y + 1), (1, 1, _, false)))
                .map(|j| j - jd)
                .filter(|n| (1..=60).contains(n))
            {
                text.push_str(&format!(" · còn {left} ngày Tết"));
            }
        }
        text
    }

    #[test]
    fn tet_full_moon_and_countdown() {
        assert_eq!(label(17, 2, 2026), "Mùng 1 Tết");
        assert_eq!(label(16, 2, 2026), "29/12 ÂL · còn 1 ngày Tết");
        assert_eq!(label(3, 3, 2026), "Rằm tháng 1");
        assert_eq!(label(25, 7, 2025), "Mùng 1/6 nhuận");
        assert_eq!(label(8, 12, 2026), "30/10 ÂL · còn 60 ngày Tết");
        assert_eq!(label(7, 12, 2026), "29/10 ÂL");
    }
}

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

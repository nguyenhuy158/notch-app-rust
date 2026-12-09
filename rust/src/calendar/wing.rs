use super::*;

const WINDOW: f64 = 2. * 60. * 60.;
const HOUR: f64 = 60. * 60.;
const MINUTE: f64 = 60.;
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Slot {
    pub(crate) start: f64,
    pub(crate) video: bool,
}

pub(crate) unsafe fn enabled(view: id) -> bool {
    view != nil && *(*view).get_ivar::<isize>(OFFSET) == 0 && status() == FULL_ACCESS
}

fn eligible(all_day: bool, start: f64, end: f64, now: f64) -> bool {
    !all_day && end > now && start <= now + WINDOW
}

unsafe fn select(items: id, now: f64) -> Option<Slot> {
    let count: usize = msg_send![items, count];
    let mut first = None;
    for i in 0..count {
        let event: id = msg_send![items,objectAtIndex:i];
        let all_day: BOOL = msg_send![event, isAllDay];
        let start_date: id = msg_send![event, startDate];
        let end_date: id = msg_send![event, endDate];
        if start_date == nil || end_date == nil {
            continue;
        }
        let start: f64 = msg_send![start_date, timeIntervalSinceReferenceDate];
        let end: f64 = msg_send![end_date, timeIntervalSinceReferenceDate];
        if eligible(all_day == YES, start, end, now) && first.is_none_or(|(s, _)| start < s) {
            first = Some((start, event));
        }
    }
    first.map(|(start, event)| Slot {
        start,
        video: meeting(event).is_some(),
    })
}

pub(crate) unsafe fn upcoming(view: id, now: f64) -> Option<Slot> {
    let store: id = *(*view).get_ivar(STORE);
    let date =
        |t: f64| -> id { msg_send![class!(NSDate),dateWithTimeIntervalSinceReferenceDate:t] };
    let predicate: id = msg_send![store,predicateForEventsWithStartDate:date(now) endDate:date(now+WINDOW) calendars:nil];
    let items: id = msg_send![store,eventsMatchingPredicate:predicate];
    select(items, now)
}
pub(crate) unsafe fn label(start: f64, now: f64) -> id {
    let delta = start - now;
    if delta <= 0. {
        return crate::language::localized("Bây giờ", "Now");
    }
    let mins = (delta / MINUTE).ceil();
    if mins < HOUR / MINUTE {
        return crate::language::localized(&format!("{mins:.0}p"), &format!("{mins:.0}m"));
    }
    let formatter: id = msg_send![class!(NSDateFormatter), new];
    let when: id = msg_send![class!(NSDate),dateWithTimeIntervalSinceReferenceDate:start];
    let value = format(formatter, when, "HH:mm");
    let _: () = msg_send![formatter, release];
    string(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsaved_eventkit_items_select_the_earliest_eligible_video_meeting() {
        unsafe {
            use cocoa::foundation::NSAutoreleasePool;
            let _pool = NSAutoreleasePool::new(nil);
            let store: id = msg_send![class!(EKEventStore), new];
            let items: id = msg_send![class!(NSMutableArray), array];
            let now = 50000.;
            let date = |t: f64| -> id {
                msg_send![class!(NSDate),dateWithTimeIntervalSinceReferenceDate:t]
            };
            for (start, end, all_day, video) in [
                (now - 500., now - 1., false, false),
                (now - 50., now + 10., true, false),
                (now + 300., now + 400., false, false),
                (now - 1., now + 300., false, true),
            ] {
                let e: id = msg_send![class!(EKEvent),eventWithEventStore:store];
                let _: () = msg_send![e,setStartDate:date(start)];
                let _: () = msg_send![e,setEndDate:date(end)];
                let _: () = msg_send![e,setAllDay:if all_day{YES}else{NO}];
                if video {
                    let _: () = msg_send![e,setNotes:string("Meeting https://meet.google.com/abc-defg-hij")];
                }
                let _: () = msg_send![items,addObject:e];
            }
            assert_eq!(
                select(items, now),
                Some(Slot {
                    start: now - 1.,
                    video: true
                })
            );
            let _: () = msg_send![store, release];
        }
    }
    #[test]
    fn selection_includes_an_ongoing_or_exactly_two_hour_event() {
        assert!(eligible(false, -5., 5., 0.));
        assert!(eligible(false, WINDOW, WINDOW + 10., 0.));
        assert!(!eligible(true, 0., 10., 0.));
        assert!(!eligible(false, WINDOW + 1., WINDOW + 10., 0.));
        assert!(!eligible(false, -10., 0., 0.));
    }
}

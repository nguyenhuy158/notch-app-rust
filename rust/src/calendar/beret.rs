use super::*;

pub(super) const AGENDA: &str = "beretAgenda";
const WEEKDAY: usize = 1 << 9;
const TOGGLE: isize = -104;
const TITLE_HEIGHT: f64 = 20.;
const CELL_HEIGHT: f64 = 15.;
const INSET: f64 = 8.;
const STAMPS: [&str; 20] = [
    "boots",
    "leaf",
    "teapot",
    "hedgehog",
    "acorn",
    "mug",
    "bun",
    "mushroom",
    "boat",
    "lantern",
    "books",
    "fox",
    "kite",
    "apple",
    "scarf",
    "moon",
    "cat",
    "watering-can",
    "house",
    "berries",
];

const HOVER_OPTIONS: usize = 0x01 | 0x80 | 0x200;
const IMAGE_ONLY: usize = 1;
const NO_IMAGE: usize = 0;

extern "C" fn day_hovered(this: &Object, sel: Sel, _: id) {
    unsafe {
        let day: isize = msg_send![this, tag];
        let entering = sel == sel!(mouseEntered:);
        let past: BOOL = *this.get_ivar("stamped");
        let title = if entering || past == YES {
            day.to_string()
        } else {
            "•".into()
        };
        let _: () = msg_send![this,setTitle:string(&title)];
        let _: () =
            msg_send![this,setImagePosition:if !entering && past==YES {IMAGE_ONLY}else{NO_IMAGE}];
    }
}

unsafe fn day_button(view: id, frame: NSRect, day: isize) -> id {
    const CLASS: &str = "RoostBeretDay";
    let class = objc::runtime::Class::get(CLASS).unwrap_or_else(|| {
        let mut decl = ClassDecl::new(CLASS, class!(NSButton)).unwrap();
        decl.add_ivar::<BOOL>("stamped");
        for sel in [sel!(mouseEntered:), sel!(mouseExited:)] {
            decl.add_method(sel, day_hovered as extern "C" fn(&Object, Sel, id));
        }
        decl.register()
    });
    let control: id = msg_send![class, alloc];
    let control: id = msg_send![control,initWithFrame:frame];
    let _: () = msg_send![control,setTarget:view];
    let _: () = msg_send![control,setAction:sel!(beretNavigate:)];
    let _: () = msg_send![control,setBordered:NO];
    let _: () = msg_send![control,setTag:day];
    let base: id = msg_send![class!(NSFont),systemFontOfSize:11_f64];
    crate::theme::set_font(control, base);
    let tracker: id = msg_send![class!(NSTrackingArea), alloc];
    let tracker: id =
        msg_send![tracker,initWithRect:frame options:HOVER_OPTIONS owner:control userInfo:nil];
    let _: () = msg_send![control,addTrackingArea:tracker];
    let _: () = msg_send![tracker, release];
    let _: () = msg_send![view,addSubview:control];
    let _: () = msg_send![control, release];
    control
}

unsafe fn navigation(
    view: id,
    title: &str,
    x: f64,
    y: f64,
    width: f64,
    tag: isize,
    help: &str,
) -> id {
    let control = button(
        view,
        title,
        rect(x, y, width, TITLE_HEIGHT),
        tag,
        sel!(beretNavigate:),
    );
    let _: () = msg_send![control,setToolTip:string(help)];
    let _: () = msg_send![control,setAccessibilityLabel:string(help)];
    let base: id = msg_send![class!(NSFont),systemFontOfSize:12.0_f64];
    crate::theme::set_font(control, base);
    control
}
unsafe fn month_start(cal: id, date: id) -> id {
    let day: isize = msg_send![cal,component:DAY_UNIT fromDate:date];
    add_days(cal, date, 1 - day)
}
pub(super) extern "C" fn navigate(this: &mut Object, _: Sel, sender: id) {
    unsafe {
        let action: isize = msg_send![sender, tag];
        let agenda = *this.get_ivar::<BOOL>(AGENDA) == YES;
        let cal: id = msg_send![class!(NSCalendar),calendarWithIdentifier:string("gregorian")];
        let now: id = msg_send![class!(NSDate), date];
        let today: id = msg_send![cal,startOfDayForDate:now];
        let days = *this.get_ivar::<isize>(OFFSET) * WEEK + *this.get_ivar::<isize>(SELECTED);
        let selected = add_days(cal, today, days);
        let date = match action {
            TOGGLE => {
                this.set_ivar(AGENDA, if agenda { NO } else { YES });
                selected
            }
            PREVIOUS | NEXT => {
                let unit = if agenda { DAY_UNIT } else { MONTH_UNIT };
                let delta: isize = if action == PREVIOUS { -1 } else { 1 };
                msg_send![cal,dateByAddingUnit:unit value:delta toDate:selected options:0usize]
            }
            TODAY => today,
            day => {
                this.set_ivar(AGENDA, YES);
                add_days(cal, month_start(cal, selected), day - 1)
            }
        };
        if date != nil {
            let components: id =
                msg_send![cal,components:DAY_UNIT fromDate:today toDate:date options:0usize];
            let delta: isize = msg_send![components, day];
            let week = (delta + HALF_WEEK).div_euclid(WEEK);
            this.set_ivar(OFFSET, week);
            this.set_ivar(SELECTED, delta - week * WEEK);
        }
        refresh(this);
    }
}
pub(super) unsafe fn render(
    view: id,
    cal: id,
    selected: id,
    today: id,
    formatter: id,
    vi: bool,
) -> bool {
    let agenda = *(*view).get_ivar::<BOOL>(AGENDA) == YES;
    let title = format(
        formatter,
        selected,
        if vi { "'Tháng' M, yyyy" } else { "MMMM yyyy" },
    );
    let action = if agenda {
        if vi {
            "Về lịch tháng"
        } else {
            "Back to month"
        }
    } else if vi {
        "Xem sự kiện"
    } else {
        "Show events"
    };
    navigation(
        view,
        &title,
        DAY_WIDTH,
        HEIGHT - TITLE_HEIGHT,
        WIDTH - DAY_WIDTH * 2.,
        TOGGLE,
        action,
    );
    let arrows = match (agenda, vi) {
        (true, true) => ["Ngày trước", "Ngày sau"],
        (true, false) => ["Previous day", "Next day"],
        (false, true) => ["Tháng trước", "Tháng sau"],
        (false, false) => ["Previous month", "Next month"],
    };
    navigation(
        view,
        "‹",
        0.,
        HEIGHT - TITLE_HEIGHT,
        DAY_WIDTH,
        PREVIOUS,
        arrows[0],
    );
    navigation(
        view,
        "›",
        WIDTH - DAY_WIDTH,
        HEIGHT - TITLE_HEIGHT,
        DAY_WIDTH,
        NEXT,
        arrows[1],
    );
    if agenda {
        let date = format(
            formatter,
            selected,
            if vi { "EEEE, dd/MM" } else { "EEEE, MMM d" },
        );
        label(
            view,
            &date,
            rect(INSET, 76., WIDTH - INSET, 22.),
            14.,
            false,
        );
        if vi {
            const LUNAR_Y: f64 = 59.;
            const LUNAR_HEIGHT: f64 = 14.;
            const LUNAR_FONT: f64 = 9.;
            const SAGE: [f64; 3] = [0.75, 0.82, 0.69];
            let annotation = label(
                view,
                &lunar_label(cal, selected),
                rect(INSET, LUNAR_Y, WIDTH - INSET, LUNAR_HEIGHT),
                LUNAR_FONT,
                false,
            );
            let sage: id = msg_send![class!(NSColor),colorWithSRGBRed:SAGE[0] green:SAGE[1] blue:SAGE[2] alpha:1_f64];
            let _: () = msg_send![annotation,setTextColor:sage];
        }
        let is_today: BOOL = msg_send![cal,isDate:selected inSameDayAsDate:today];
        if is_today == NO {
            navigation(
                view,
                if vi { "Hôm nay" } else { "Today" },
                WIDTH - 57.,
                80.,
                57.,
                TODAY,
                if vi { "Hôm nay" } else { "Today" },
            );
        }
        return false;
    }
    let start = month_start(cal, selected);
    let weekday: isize = msg_send![cal,component:WEEKDAY fromDate:start];
    let leading = (weekday + 5) % WEEK;
    let range: cocoa::foundation::NSRange =
        msg_send![cal,rangeOfUnit:DAY_UNIT inUnit:MONTH_UNIT forDate:start];
    let weekdays = if vi {
        ["T2", "T3", "T4", "T5", "T6", "T7", "CN"]
    } else {
        ["M", "T", "W", "T", "F", "S", "S"]
    };
    for (index, day) in weekdays.iter().enumerate() {
        label(
            view,
            day,
            rect(index as f64 * DAY_WIDTH, 93., DAY_WIDTH, 16.),
            9.,
            true,
        );
    }
    for index in 0..range.length as isize {
        let day = index + 1;
        let date = add_days(cal, start, index);
        let cell = leading + index;
        let day_label = format(formatter, date, "EEEE, d MMMM yyyy");
        let frame = rect(
            (cell % WEEK) as f64 * DAY_WIDTH,
            78. - (cell / WEEK) as f64 * CELL_HEIGHT,
            DAY_WIDTH,
            CELL_HEIGHT,
        );
        let is_past: isize = msg_send![date,compare:today];
        let glyph = if is_past <= 0 {
            day.to_string()
        } else {
            "•".into()
        };
        let control = day_button(view, frame, day);
        let _: () = msg_send![control,setTitle:string(&glyph)];
        if is_past <= 0 {
            let name = format!("beret-{}", STAMPS[index as usize % STAMPS.len()]);
            let image: id = msg_send![class!(NSImage),imageNamed:string(&name)];
            if image != nil {
                let _: () = msg_send![control,setImage:image];
                let _: () = msg_send![control,setImagePosition:IMAGE_ONLY];
                (*control).set_ivar("stamped", YES);
                let cell: id = msg_send![control, cell];
                let _: () = msg_send![cell,setImageScaling:0_usize];
            }
        }
        if is_past == 0 {
            let _: () = msg_send![control,setWantsLayer:YES];
            let layer: id = msg_send![control, layer];
            let accent: id = msg_send![class!(NSColor),colorWithSRGBRed:0.53_f64 green:0.75_f64 blue:0.93_f64 alpha:1_f64];
            let cg: id = msg_send![accent, CGColor];
            let _: () = msg_send![layer,setBorderColor:cg];
            let _: () = msg_send![layer,setBorderWidth:1_f64];
            let _: () = msg_send![layer,setCornerRadius:CELL_HEIGHT/2.];
        }
        let _: () = msg_send![control,setAccessibilityLabel:string(&day_label)];
        let _: () = msg_send![control,setToolTip:string(&day_label)];
    }
    true
}

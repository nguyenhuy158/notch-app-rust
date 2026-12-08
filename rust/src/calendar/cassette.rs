use super::*;
const PAGE_ID: &str = "tearOffPage";
const PAPER: u32 = 0xf7f2e0;
const STOCK: u32 = 0xd6c9ad;
const INK: u32 = 0x382e26;
const FADED: u32 = 0x8a7a5c;
const RED: u32 = 0x9e2924;
const MARKER: u32 = 0xe33b3b;
const WEEKEND: u32 = 0xb07a5c;
const NOTE: u32 = 0xfff5b8;
const LABEL: u32 = 0xf0e3cc;
const RINGS: u32 = 0xbfbfbf;
const EDGE: u32 = 0x736e68;
const X: f64 = 3.;
const W: f64 = 223.;
const PAGE_Y: f64 = 5.;
const PAGE_H: f64 = 83.;
const STRIP_Y: f64 = PAGE_Y + PAGE_H;
const STRIP_H: f64 = 22.;
const BINDER_H: f64 = 18.;
const NAV_W: f64 = 15.;
const DAY_W: f64 = (W - NAV_W * 2.) / WEEK as f64;
const LIST_H: f64 = 48.;
const ROW: f64 = 16.;
const INSET: f64 = 8.;
const TIME_W: f64 = 36.;
const JOIN_W: f64 = 38.;
const TEAR: f64 = 0.55;
const FONT: &str = "MarkerFelt-Thin";
const START: isize = 0;
const CENTER: isize = 1;

unsafe fn ink(rgb: u32, alpha: f64) -> id {
    let n = |shift: u32| f64::from((rgb >> shift) & 255) / 255.;
    msg_send![class!(NSColor),colorWithSRGBRed:n(16) green:n(8) blue:n(0) alpha:alpha]
}
unsafe fn font(size: f64) -> id {
    let f: id = msg_send![class!(NSFont),fontWithName:string(FONT) size:size];
    if f == nil {
        msg_send![class!(NSFont),systemFontOfSize:size]
    } else {
        f
    }
}
unsafe fn fill(parent: id, r: NSRect, rgb: u32, radius: f64) {
    let host: id = msg_send![parent, layer];
    let block: id = msg_send![class!(CALayer), layer];
    let cg: *const std::ffi::c_void = msg_send![ink(rgb, 1.), CGColor];
    let _: () = msg_send![block,setFrame:r];
    let _: () = msg_send![block,setBackgroundColor:cg];
    let _: () = msg_send![block,setCornerRadius:radius];
    let _: () = msg_send![host,addSublayer:block];
}
unsafe fn surface(parent: id, r: NSRect) -> id {
    let area: id = msg_send![class!(NSView), alloc];
    let area: id = msg_send![area,initWithFrame:r];
    let _: () = msg_send![area,setWantsLayer:YES];
    let _: () = msg_send![parent,addSubview:area];
    let _: () = msg_send![area, release];
    area
}
unsafe fn caption(parent: id, s: &str, r: NSRect, size: f64, rgb: u32, align: isize) -> id {
    let f = label(parent, s, r, size, false);
    let _: () = msg_send![f,setFont:font(size)];
    let _: () = msg_send![f,setTextColor:ink(rgb,1.)];
    let _: () = msg_send![f,setAlignment:align];
    let _: () = msg_send![f,setLineBreakMode:4isize];
    f
}
#[allow(clippy::too_many_arguments)]
unsafe fn control(
    parent: id,
    target: id,
    s: &str,
    r: NSRect,
    size: f64,
    rgb: u32,
    tag: isize,
    sel: Sel,
) -> id {
    let b = button(parent, s, r, tag, sel);
    let _: () = msg_send![b,setTarget:target];
    let attrs: id = msg_send![class!(NSMutableDictionary), dictionary];
    let _: () = msg_send![attrs,setObject:ink(rgb,1.) forKey:string("NSColor")];
    let _: () = msg_send![attrs,setObject:font(size) forKey:string("NSFont")];
    let a: id = msg_send![class!(NSAttributedString), alloc];
    let a: id = msg_send![a,initWithString:string(s) attributes:attrs];
    let _: () = msg_send![b,setAttributedTitle:a];
    let _: () = msg_send![a, release];
    b
}
struct Item {
    start: f64,
    end: f64,
    all_day: bool,
    event: id,
}
unsafe fn time(date: id) -> f64 {
    msg_send![date, timeIntervalSinceReferenceDate]
}
unsafe fn week_items(view: id, cal: id, center: id) -> Vec<Item> {
    let items = event_items(
        view,
        add_days(cal, center, -HALF_WEEK),
        add_days(cal, center, HALF_WEEK + 1),
    );
    let count: usize = msg_send![items, count];
    let mut rows: Vec<_> = (0..count)
        .map(|i| {
            let event: id = msg_send![items,objectAtIndex:i];
            let all_day: BOOL = msg_send![event, isAllDay];
            Item {
                start: time(msg_send![event, startDate]),
                end: time(msg_send![event, endDate]),
                all_day: all_day == YES,
                event,
            }
        })
        .collect();
    rows.sort_by(|a, b| a.start.total_cmp(&b.start));
    rows
}
struct Week {
    view: id,
    cal: id,
    center: id,
    selected: id,
    now: id,
    formatter: id,
    vi: bool,
}
pub(super) unsafe fn render(
    view: id,
    cal: id,
    center: id,
    selected: id,
    now: id,
    formatter: id,
    vi: bool,
) {
    let week = Week {
        view,
        cal,
        center,
        selected,
        now,
        formatter,
        vi,
    };
    let access = status();
    let items = if access == FULL_ACCESS {
        week_items(view, cal, center)
    } else {
        vec![]
    };
    let sheet = surface(view, rect(X, 0., W, HEIGHT));
    let _: () = msg_send![sheet,setFrameCenterRotation:-1.5f64];
    week.header(sheet, &items);
    for (i, rgb) in [0xc7beaa, 0xd8cdb6, 0xede6d1].into_iter().enumerate() {
        fill(sheet, rect(0., i as f64 * 2., W, PAGE_H), rgb, 0.);
    }
    let page = surface(sheet, rect(0., PAGE_Y, W, PAGE_H));
    let _: () = msg_send![page,setIdentifier:string(PAGE_ID)];
    fill(page, rect(0., 0., W, PAGE_H), PAPER, 0.);
    for n in 0..30 {
        fill(
            page,
            rect(4. + n as f64 * 7.3, PAGE_H - 4., 2.5, 2.5),
            STOCK,
            1.25,
        );
    }
    week.page(page, access, &items);
}
impl Week {
    unsafe fn header(&self, sheet: id, items: &[Item]) {
        let Self {
            view,
            cal,
            center,
            selected,
            formatter,
            vi,
            ..
        } = *self;
        let top = STRIP_Y + STRIP_H;
        fill(sheet, rect(0., top, W, BINDER_H), RED, 0.);
        for x in [46., 170.] {
            fill(sheet, rect(x, top + 3., 7., 15.), EDGE, 3.);
            fill(sheet, rect(x + 1., top + 4., 5., 14.), RINGS, 2.5);
        }
        let title = format(
            formatter,
            selected,
            if vi { "'Tháng' M, yyyy" } else { "MMMM yyyy" },
        );
        caption(
            sheet,
            &title,
            rect(0., top + 1., W, 15.),
            11.,
            LABEL,
            CENTER,
        );
        fill(sheet, rect(0., STRIP_Y, W, STRIP_H), STOCK, 0.);
        let nav = sel!(chooseCalendarDay:);
        control(
            sheet,
            view,
            "‹",
            rect(0., STRIP_Y, NAV_W, STRIP_H),
            14.,
            FADED,
            PREVIOUS,
            nav,
        );
        control(
            sheet,
            view,
            "›",
            rect(W - NAV_W, STRIP_Y, NAV_W, STRIP_H),
            14.,
            FADED,
            NEXT,
            nav,
        );
        for d in -HALF_WEEK..=HALF_WEEK {
            let date = add_days(cal, center, d);
            let end = add_days(cal, date, 1);
            let x = NAV_W + (d + HALF_WEEK) as f64 * DAY_W;
            let is_selected: BOOL = msg_send![cal,isDate:date inSameDayAsDate:selected];
            if is_selected == YES {
                fill(sheet, rect(x, STRIP_Y + 1., DAY_W, STRIP_H - 2.), NOTE, 0.);
            }
            let weekend: BOOL = msg_send![cal,isDateInWeekend:date];
            let color = if weekend == YES { WEEKEND } else { INK };
            let b = control(
                sheet,
                view,
                &format(formatter, date, "d"),
                rect(x, STRIP_Y + 1., DAY_W, STRIP_H - 1.),
                12.,
                color,
                d,
                nav,
            );
            let _: () = msg_send![b,setAccessibilityLabel:string(&format(formatter,date,"EEEE, d MMMM yyyy"))];
            let (a, b) = (time(date), time(end));
            if items.iter().any(|i| i.start < b && i.end > a) {
                fill(
                    sheet,
                    rect(x + (DAY_W - 3.) / 2., STRIP_Y, 3., 3.),
                    MARKER,
                    1.5,
                );
            }
        }
    }
    unsafe fn page(&self, page: id, access: isize, items: &[Item]) {
        let Self {
            view,
            cal,
            selected,
            now,
            formatter,
            vi,
            ..
        } = *self;
        let weekend: BOOL = msg_send![cal,isDateInWeekend:selected];
        let today: BOOL = msg_send![cal,isDate:selected inSameDayAsDate:now];
        caption(
            page,
            &format(formatter, selected, "d"),
            rect(INSET, LIST_H + 1., 37., 30.),
            25.,
            if weekend == YES { MARKER } else { INK },
            START,
        );
        let weekday = format(formatter, selected, "EEEE");
        caption(
            page,
            &weekday,
            rect(45., LIST_H + 4., 105., 21.),
            14.,
            INK,
            START,
        );
        if today == YES {
            caption(
                page,
                if vi { "hôm nay" } else { "today" },
                rect(151., LIST_H + 5., 64., 17.),
                11.,
                MARKER,
                START,
            );
        }
        if access != FULL_ACCESS {
            control(
                page,
                view,
                if vi {
                    "Bấm để cho phép đọc lịch"
                } else {
                    "Click to allow calendar access"
                },
                rect(INSET, LIST_H - 22., W - 2. * INSET, 23.),
                13.,
                INK,
                0,
                sel!(allowCalendar:),
            );
            return;
        }
        let lower = if today == YES {
            time(now)
        } else {
            time(selected)
        };
        let upper = time(add_days(cal, selected, 1));
        let rows: Vec<_> = items
            .iter()
            .filter(|i| i.start < upper && i.end > lower)
            .collect();
        if rows.is_empty() {
            caption(
                page,
                if vi {
                    "Trống trơn ✌︎"
                } else {
                    "Nothing planned ✌︎"
                },
                rect(INSET, LIST_H - 21., W - 2. * INSET, 21.),
                13.,
                FADED,
                START,
            );
            return;
        }
        let scroll: id = msg_send![class!(NSScrollView), alloc];
        let scroll: id = msg_send![scroll,initWithFrame:rect(INSET,0.,W-2.*INSET,LIST_H)];
        let doc: id = msg_send![class!(NSView), alloc];
        let h = (rows.len() as f64 * ROW).max(LIST_H);
        let doc: id = msg_send![doc,initWithFrame:rect(0.,0.,W-2.*INSET,h)];
        let mut offered = false;
        let current = time(now);
        for (i, item) in rows.iter().enumerate() {
            let y = h - (i + 1) as f64 * ROW;
            let when = if item.all_day {
                if vi {
                    "cả ngày".into()
                } else {
                    "all day".into()
                }
            } else {
                format(formatter, msg_send![item.event, startDate], "H:mm")
            };
            let time_field = caption(doc, &when, rect(0., y, TIME_W, ROW), 11.5, MARKER, START);
            let width = W - 2. * INSET;
            let mut title_w = width - TIME_W;
            if let Some((provider, url)) = meeting(item.event) {
                title_w -= JOIN_W;
                if !offered && item.end > current {
                    let join = control(
                        doc,
                        view,
                        &provider,
                        rect(width - JOIN_W, y, JOIN_W, ROW),
                        11.,
                        RED,
                        0,
                        sel!(joinMeeting:),
                    );
                    let cell: id = msg_send![join, cell];
                    let _: () = msg_send![cell,setRepresentedObject:url];
                    offered = true;
                } else {
                    caption(
                        doc,
                        "▸",
                        rect(width - JOIN_W, y, JOIN_W, ROW),
                        10.,
                        FADED,
                        CENTER,
                    );
                }
            }
            let title = caption(
                doc,
                &text(msg_send![item.event, title]),
                rect(TIME_W, y, title_w, ROW),
                12.,
                INK,
                START,
            );
            if !item.all_day && item.end < current {
                let _: () = msg_send![time_field,setAlphaValue:0.5f64];
                let _: () = msg_send![title,setAlphaValue:0.5f64];
            }
        }
        let _: () = msg_send![scroll,setDrawsBackground:NO];
        let _: () = msg_send![scroll,setDocumentView:doc];
        let _: () = msg_send![doc,scrollPoint:NSPoint::new(0.,h-LIST_H)];
        let _: () = msg_send![page,addSubview:scroll];
        let _: () = msg_send![doc, release];
        let _: () = msg_send![scroll, release];
        let more = rows.len().saturating_sub(3);
        if more > 0 {
            caption(
                page,
                &format!("+{more}"),
                rect(W - 29., 0., 24., 12.),
                10.,
                FADED,
                CENTER,
            );
        }
    }
}
pub(super) unsafe fn snapshot(view: id) -> id {
    if crate::theme::current() != crate::theme::Theme::Cassette {
        return nil;
    }
    let children: id = msg_send![view, subviews];
    let sheet: id = msg_send![children, lastObject];
    if sheet == nil {
        return nil;
    }
    let subs: id = msg_send![sheet, subviews];
    let page: id = msg_send![subs, lastObject];
    if page == nil {
        return nil;
    }
    let ident: id = msg_send![page, identifier];
    if text(ident) != PAGE_ID {
        return nil;
    }
    let bounds: NSRect = msg_send![page, bounds];
    let rep: id = msg_send![page,bitmapImageRepForCachingDisplayInRect:bounds];
    if rep == nil {
        return nil;
    }
    let _: () = msg_send![page,cacheDisplayInRect:bounds toBitmapImageRep:rep];
    let image: id = msg_send![rep, CGImage];
    if image == nil {
        return nil;
    }
    let layer: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![layer,setContents:image];
    layer
}
unsafe fn torn_edge(depth: f64) -> id {
    const TOOTH: f64 = 6.;
    let outline: id = msg_send![class!(NSBezierPath), bezierPath];
    let _: () = msg_send![outline,moveToPoint:NSPoint::new(0.,0.)];
    let mut x = 0.;
    let mut high = true;
    while x < W {
        let _: () = msg_send![outline,lineToPoint:NSPoint::new(x,PAGE_H-if high {0.}else{depth})];
        high = !high;
        x += TOOTH;
    }
    let _: () = msg_send![outline,lineToPoint:NSPoint::new(W,PAGE_H)];
    let _: () = msg_send![outline,lineToPoint:NSPoint::new(W,0.)];
    let _: () = msg_send![outline, closePath];
    msg_send![outline, CGPath]
}

pub(super) unsafe fn tear(view: id, layer: id) {
    let children: id = msg_send![view, subviews];
    let sheet: id = msg_send![children, lastObject];
    if sheet == nil {
        return;
    }
    let host: id = msg_send![sheet, layer];
    let _: () = msg_send![layer,setFrame:rect(0.,PAGE_Y,W,PAGE_H)];
    const DEPTH: f64 = 5.;
    let mask: id = msg_send![class!(CAShapeLayer), layer];
    let _: () = msg_send![mask,setFrame:rect(0.,0.,W,PAGE_H)];
    let torn = torn_edge(DEPTH);
    let _: () = msg_send![mask,setPath:torn];
    let _: () = msg_send![layer,setMask:mask];
    let rip: id = msg_send![class!(CABasicAnimation),animationWithKeyPath:string("path")];
    let _: () = msg_send![rip,setFromValue:torn_edge(0.)];
    let _: () = msg_send![rip,setToValue:torn];
    let _: () = msg_send![rip,setDuration:TEAR/6.];
    let _: () = msg_send![mask,addAnimation:rip forKey:string("tearEdge")];
    let _: () = msg_send![host,addSublayer:layer];
    for (key, values) in [
        ("transform.rotation.z", [0., -0.03, -0.12, -0.279]),
        ("transform.translation.x", [0., 16., 57., 130.]),
        ("transform.translation.y", [0., 5., 0., -14.]),
        ("opacity", [1., 0.96, 0.73, 0.]),
    ] {
        let a: id = msg_send![class!(CAKeyframeAnimation),animationWithKeyPath:string(key)];
        let list: id = msg_send![class!(NSMutableArray), array];
        for v in values {
            let n: id = msg_send![class!(NSNumber),numberWithDouble:v];
            let _: () = msg_send![list,addObject:n];
        }
        let _: () = msg_send![a,setValues:list];
        let _: () = msg_send![a,setDuration:TEAR];
        let _: () = msg_send![a,setFillMode:string("forwards")];
        let _: () = msg_send![a,setRemovedOnCompletion:NO];
        let _: () = msg_send![layer,addAnimation:a forKey:string(key)];
    }
    let _: () =
        msg_send![layer,performSelector:sel!(removeFromSuperlayer) withObject:nil afterDelay:TEAR];
}

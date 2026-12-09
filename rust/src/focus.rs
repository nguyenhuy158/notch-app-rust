use crate::language::{is_vietnamese, localized};
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::Cell;

const STORAGE_KEY: &str = "focus.session.v1";
const CLASS: &str = "RoostRustFocusTimer";
const RUNNING: &str = "running";
const PAUSED: &str = "paused";
const PHASE: &str = "_0";
const UNTIL: &str = "until";
const REMAINING: &str = "remaining";
const SECONDS_PER_MINUTE: u64 = 60;
const FOCUS_MINUTES: [isize; 3] = [15, 25, 50];
const BREAK_MINUTES: isize = 5;
const CARD_WIDTH: f64 = 420.;
const CARD_HEIGHT: f64 = 62.;
const CARD_SECONDS: f64 = 6.;
const CORNER: f64 = 18.;
const NONACTIVATING: usize = 1 << 7;
const BUFFERED: usize = 2;
const ALL_SPACES_FULL_SCREEN: usize = 1 | (1 << 8);
const MENU_OVERLAY_LEVEL: isize = 26;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Focus,
    Break,
}

impl Phase {
    fn key(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::Break => "rest",
        }
    }
    fn symbol(self) -> &'static str {
        match self {
            Self::Focus => "timer",
            Self::Break => "leaf.fill",
        }
    }
    fn name(self, vi: bool) -> &'static str {
        match (self, vi) {
            (Self::Focus, true) => "Tập trung",
            (Self::Focus, false) => "Focus",
            (Self::Break, true) => "Nghỉ giải lao",
            (Self::Break, false) => "Break",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Session {
    Running(Phase, f64),
    Paused(Phase, f64),
}

impl Session {
    fn remaining(self, now: f64) -> f64 {
        match self {
            Self::Running(_, until) => (until - now).max(0.),
            Self::Paused(_, remaining) => remaining,
        }
    }
    fn phase(self) -> Phase {
        match self {
            Self::Running(p, _) | Self::Paused(p, _) => p,
        }
    }
    fn paused(self) -> bool {
        matches!(self, Self::Paused(..))
    }
    fn status(self, now: f64, vi: bool) -> String {
        let seconds = self.remaining(now).ceil() as u64;
        let time = format!(
            "{}:{:02}",
            seconds / SECONDS_PER_MINUTE,
            seconds % SECONDS_PER_MINUTE
        );
        let phase = self.phase().name(vi);
        match (self.paused(), vi) {
            (true, true) => format!("{phase} đã tạm dừng ({time})"),
            (true, false) => format!("{phase} paused ({time})"),
            (false, true) => format!("{phase} còn {time}"),
            (false, false) => format!("{phase} ({time} left)"),
        }
    }
    fn toggle(self, now: f64) -> Option<Self> {
        match self {
            Self::Running(p, until) if until > now => Some(Self::Paused(p, until - now)),
            Self::Running(..) => None,
            Self::Paused(p, left) => Some(Self::Running(p, now + left)),
        }
    }
    fn json(self) -> String {
        let (kind, key, time) = match self {
            Self::Running(_, until) => (RUNNING, UNTIL, until),
            Self::Paused(_, left) => (PAUSED, REMAINING, left),
        };
        format!(
            r#"{{"{kind}":{{"{PHASE}":"{}","{key}":{time}}}}}"#,
            self.phase().key()
        )
    }
}

thread_local! {
    static TARGET:Cell<id>=const{Cell::new(nil)};
    static SESSION:Cell<Option<Session>>=const{Cell::new(None)};
    static ALARM:Cell<id>=const{Cell::new(nil)};
    static ALERT_ACTION:Cell<Option<(id,Sel)>>=const{Cell::new(None)};
    static CARD:Cell<id>=const{Cell::new(nil)};
    static DISMISS:Cell<id>=const{Cell::new(nil)};
}

unsafe fn string(s: &str) -> id {
    let text = NSString::alloc(nil).init_str(s);
    msg_send![text, autorelease]
}
unsafe fn now() -> f64 {
    msg_send![class!(NSDate), timeIntervalSinceReferenceDate]
}
unsafe fn ns_kind(value: id, kind: &Class) -> bool {
    value != nil && {
        let yes: BOOL = msg_send![value,isKindOfClass:kind];
        yes == YES
    }
}
unsafe fn field(map: id, name: &str) -> id {
    if ns_kind(map, class!(NSDictionary)) {
        msg_send![map,objectForKey:string(name)]
    } else {
        nil
    }
}
unsafe fn decode(data: id) -> Option<Session> {
    if !ns_kind(data, class!(NSData)) {
        return None;
    }
    let value: id =
        msg_send![class!(NSJSONSerialization),JSONObjectWithData:data options:0usize error:nil];
    if !ns_kind(value, class!(NSDictionary)) {
        return None;
    }
    let count: usize = msg_send![value, count];
    if count != 1 {
        return None;
    }
    for (kind, time_key) in [(RUNNING, UNTIL), (PAUSED, REMAINING)] {
        let body = field(value, kind);
        if body == nil {
            continue;
        }
        let phase = field(body, PHASE);
        if !ns_kind(phase, class!(NSString)) {
            return None;
        }
        let phase = [Phase::Focus, Phase::Break].into_iter().find(|p| {
            let same: BOOL = msg_send![phase,isEqualToString:string(p.key())];
            same == YES
        })?;
        let time = field(body, time_key);
        if !ns_kind(time, class!(NSNumber)) {
            return None;
        }
        let time: f64 = msg_send![time, doubleValue];
        if !time.is_finite() {
            return None;
        }
        return if kind == RUNNING {
            Some(Session::Running(phase, time))
        } else if time >= 0. {
            Some(Session::Paused(phase, time))
        } else {
            None
        };
    }
    None
}
unsafe fn store(session: Option<Session>) {
    SESSION.set(session);
    let prefs: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let key = string(STORAGE_KEY);
    if let Some(session) = session {
        let json = session.json();
        let data: id = msg_send![class!(NSData),dataWithBytes:json.as_ptr() length:json.len()];
        let _: () = msg_send![prefs,setObject:data forKey:key];
    } else {
        let _: () = msg_send![prefs,removeObjectForKey:key];
    }
}
unsafe fn invalidate(timer: id) {
    if timer != nil {
        let _: () = msg_send![timer, invalidate];
        let _: () = msg_send![timer, release];
    }
}
unsafe fn schedule(until: f64, selector: Sel) -> id {
    let date: id = msg_send![class!(NSDate),dateWithTimeIntervalSinceReferenceDate:until];
    let timer: id = msg_send![class!(NSTimer), alloc];
    let timer: id = msg_send![timer,initWithFireDate:date interval:0.0f64 target:TARGET.get() selector:selector userInfo:nil repeats:NO];
    let runloop: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![runloop,addTimer:timer forMode:string("kCFRunLoopCommonModes")];
    timer
}
unsafe fn clear_card() {
    invalidate(DISMISS.replace(nil));
    let owner = ALERT_ACTION.get().map(|(target, _)| target).unwrap_or(nil);
    if let Some((target, _)) = ALERT_ACTION.take() {
        let _: () = msg_send![target, release];
    }
    let panel = CARD.replace(nil);
    if panel != nil {
        let _: () = msg_send![panel,orderOut:nil];
        let _: () = msg_send![panel, release];
        crate::push::closed(owner);
    }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn card_label(view: id, title: id, frame: NSRect, bold: bool) -> id {
    let label: id = msg_send![class!(NSTextField),labelWithString:title];
    let (font, color): (id, id) = if bold {
        (
            msg_send![class!(NSFont),boldSystemFontOfSize:15.0f64],
            msg_send![class!(NSColor), whiteColor],
        )
    } else {
        (
            msg_send![class!(NSFont),systemFontOfSize:12.0f64],
            msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.65f64],
        )
    };
    let _: () = msg_send![label,setFrame:frame];
    let _: () = msg_send![label,setFont:font];
    let _: () = msg_send![label,setTextColor:color];
    let _: () = msg_send![view,addSubview:label];
    label
}
pub unsafe fn alert_visible() -> bool {
    CARD.get() != nil
}
pub unsafe fn style_push(tint: id, progress: Option<f64>) {
    const TRACK_X: f64 = 66.;
    const TRACK_Y: f64 = 6.;
    const TRACK_WIDTH: f64 = CARD_WIDTH - TRACK_X - 18.;
    const TRACK_HEIGHT: f64 = 3.;
    let panel = CARD.get();
    if panel == nil {
        return;
    }
    let content: id = msg_send![panel, contentView];
    let children: id = msg_send![content, subviews];
    let icon: id = msg_send![children, firstObject];
    let _: () = msg_send![icon,setContentTintColor:tint];
    if let Some(fraction) = progress {
        let background: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.18f64];
        let root: id = msg_send![content, layer];
        for (width, color) in [(TRACK_WIDTH, background), (TRACK_WIDTH * fraction, tint)] {
            let layer: id = msg_send![class!(CALayer), layer];
            let cg: id = msg_send![color, CGColor];
            let _: () = msg_send![layer,setFrame:rect(TRACK_X,TRACK_Y,width,TRACK_HEIGHT)];
            let _: () = msg_send![layer,setBackgroundColor:cg];
            let _: () = msg_send![layer,setCornerRadius:TRACK_HEIGHT/2.];
            let _: () = msg_send![root,addSublayer:layer];
        }
    }
}
pub unsafe fn clear_alert_for(target: id) {
    if ALERT_ACTION.get().is_some_and(|(owner, _)| owner == target) {
        clear_card()
    }
}

extern "C" fn activate_alert(_: &Object, _: Sel, sender: id) {
    unsafe {
        let action = ALERT_ACTION.take();
        let sender: id = msg_send![sender, retain];
        clear_card();
        if let Some((target, selector)) = action {
            let app: id = msg_send![class!(NSApplication), sharedApplication];
            let _: BOOL = msg_send![app,sendAction:selector to:target from:sender];
            let _: () = msg_send![target, release];
        }
        let _: () = msg_send![sender, release];
    }
}

enum CardLayout {
    PullRequest {button:id},
    Standard,
    Device { battery: Option<u8> },
}
pub(crate) unsafe fn show_device(name: &str, symbol: &str, level: Option<u8>) {
    const DEVICE_SECONDS: f64 = 3.5;
    create_card(
        string(name),
        crate::language::localized("Đã kết nối", "Connected"),
        symbol,
        nil,
        sel!(dismissFocusCard:),
        DEVICE_SECONDS,
        CardLayout::Device { battery: level },
    );
}
unsafe fn device_ring(view: id, level: u8) {
    const SIDE: f64 = 34.;
    const LINE: f64 = 3.;
    const WARN: u8 = 20;
    const PERCENT: f64 = 100.;
    const START: f64 = 90.;
    let size = NSSize::new(SIDE, SIDE);
    let im: id = msg_send![class!(NSImage), alloc];
    let im: id = msg_send![im,initWithSize:size];
    let _: () = msg_send![im, lockFocus];
    let center = NSPoint::new(SIDE / 2., SIDE / 2.);
    let radius = SIDE / 2. - LINE;
    let ellipse = rect(
        center.x - radius,
        center.y - radius,
        radius * 2.,
        radius * 2.,
    );
    let back: id = msg_send![class!(NSBezierPath),bezierPathWithOvalInRect:ellipse];
    let bg: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.15f64];
    let _: () = msg_send![bg, setStroke];
    let _: () = msg_send![back,setLineWidth:LINE];
    let _: () = msg_send![back, stroke];
    let color: id = if level <= WARN {
        msg_send![class!(NSColor), systemRedColor]
    } else {
        msg_send![class!(NSColor), systemGreenColor]
    };
    let path: id = msg_send![class!(NSBezierPath), bezierPath];
    let _: () = msg_send![path,appendBezierPathWithArcWithCenter:center radius:radius startAngle:START endAngle:START-360.*f64::from(level)/PERCENT clockwise:YES];
    let _: () = msg_send![path,setLineWidth:LINE];
    let _: () = msg_send![color, setStroke];
    let _: () = msg_send![path, stroke];
    let _: () = msg_send![im, unlockFocus];
    let ring: id = msg_send![class!(NSImageView),imageViewWithImage:im];
    let _: () = msg_send![im, release];
    let x = CARD_WIDTH - SIDE - 18.;
    let y = (CARD_HEIGHT - SIDE) / 2.;
    let _: () = msg_send![ring,setFrame:rect(x,y,SIDE,SIDE)];
    let _: () = msg_send![view,addSubview:ring];
    let field = card_label(
        view,
        string(&level.to_string()),
        rect(x, y + 8., SIDE, 17.),
        false,
    );
    let _: () = msg_send![field,setAlignment:1isize];
    let _: () = msg_send![field,setTextColor:color];
}
pub unsafe fn show_alert(
    heading: id,
    body: id,
    symbol: &str,
    target: id,
    action: Sel,
    seconds: f64,
) {
    create_card(
        heading,
        body,
        symbol,
        target,
        action,
        seconds,
        CardLayout::Standard,
    );
}

pub(crate) unsafe fn show_pr_alert(heading:id,body:id,button:id,target:id,seconds:f64){
create_card(heading,body,"arrow.triangle.branch",target,sel!(openAlertPR:),seconds,CardLayout::PullRequest{button});
}

unsafe fn create_card(
    heading: id,
    body: id,
    symbol: &str,
    target: id,
    action: Sel,
    seconds: f64,
    layout: CardLayout,
) {
    start();
    clear_card();
    let screen: id = msg_send![class!(NSScreen), mainScreen];
    if screen == nil {
        return;
    }
    let bounds: NSRect = msg_send![screen, frame];
    let top_left: NSRect = msg_send![screen, auxiliaryTopLeftArea];
    let visible: NSRect = msg_send![screen, visibleFrame];
    let max_y = bounds.origin.y + bounds.size.height;
    let menu_height = if top_left.size.height > 0. {
        top_left.size.height
    } else {
        (max_y - visible.origin.y - visible.size.height).max(0.)
    };
    let frame = rect(
        bounds.origin.x + (bounds.size.width - CARD_WIDTH) / 2.,
        max_y - menu_height - CARD_HEIGHT,
        CARD_WIDTH,
        CARD_HEIGHT,
    );
    let panel: id = msg_send![class!(NSPanel), alloc];
    let panel: id = msg_send![panel,initWithContentRect:frame styleMask:NONACTIVATING backing:BUFFERED defer:NO];
    let clear: id = msg_send![class!(NSColor), clearColor];
    let _: () = msg_send![panel,setOpaque:NO];
    let _: () = msg_send![panel,setBackgroundColor:clear];
    let _: () = msg_send![panel,setHidesOnDeactivate:NO];
    let _: () = msg_send![panel,setIgnoresMouseEvents:if target==nil {YES}else{NO}];
    let _: () = msg_send![panel,setCollectionBehavior:ALL_SPACES_FULL_SCREEN];
    let _: () = msg_send![panel,setLevel:MENU_OVERLAY_LEVEL];
    let content: id = msg_send![panel, contentView];
    let _: () = msg_send![content,setWantsLayer:YES];
    let layer: id = msg_send![content, layer];
    let black: id = msg_send![class!(NSColor), blackColor];
    let cg: id = msg_send![black, CGColor];
    let _: () = msg_send![layer,setBackgroundColor:cg];
    let _: () = msg_send![layer,setCornerRadius:CORNER];
    let icon: id = msg_send![class!(NSImage),imageWithSystemSymbolName:string(symbol) accessibilityDescription:heading];
    let image: id = msg_send![class!(NSImageView),imageViewWithImage:icon];
    let tint: id = if matches!(layout, CardLayout::Device { .. }) {
        msg_send![class!(NSColor), whiteColor]
    } else if target != nil && (symbol.starts_with("battery.") || symbol == crate::network_alerts::LOST) {
        msg_send![class!(NSColor), systemRedColor]
    } else if symbol == crate::keyboard::SYMBOL {
        msg_send![class!(NSColor), systemBlueColor]
    } else if target == nil {
        msg_send![class!(NSColor), systemGreenColor]
    } else {
        msg_send![class!(NSColor), systemYellowColor]
    };
    let _: () = msg_send![image,setContentTintColor:tint];
    let _: () = msg_send![image,setFrame:rect(16.,12.,38.,38.)];
    let _: () = msg_send![content,addSubview:image];
    if let CardLayout::Device { battery: level } = layout {
        let left = 58.;
        let width = CARD_WIDTH - 2. * left;
        for (text, y, h, bold) in [(heading, 9., 21., true), (body, 31., 17., false)] {
            let field = card_label(content, text, rect(left, y, width, h), bold);
            let _: () = msg_send![field,setAlignment:1isize];
            let cell: id = msg_send![field, cell];
            let _: () = msg_send![cell,setLineBreakMode:4isize];
        }
        if let Some(level) = level {
            device_ring(content, level);
        }
    } else {
        let label_width=if matches!(layout,CardLayout::PullRequest{..}){216.}else{336.};
        card_label(content, heading, rect(66., 30., label_width, 20.), true);
        let subtitle=card_label(content, body, rect(66., 11., label_width, 18.), false);
        if matches!(layout,CardLayout::PullRequest{..}) {
            let cell:id=msg_send![subtitle,cell];
            let _:()=msg_send![cell,setLineBreakMode:4isize];
        }
    }
    if target != nil {
        let handler: id = msg_send![target, retain];
        ALERT_ACTION.set(Some((handler, action)));
        let hit: id = msg_send![class!(NSButton),buttonWithTitle:string("") target:TARGET.get() action:sel!(activateAlert:)];
        let cell: id = msg_send![hit, cell];
        let _: () = msg_send![cell,setTransparent:YES];
        let _: () = msg_send![hit,setBordered:NO];
        let _: () = msg_send![hit,setAccessibilityLabel:heading];
        let _: () = msg_send![hit,setAccessibilityHelp:body];
        let _: () = msg_send![hit,setFrame:rect(0.,0.,CARD_WIDTH,CARD_HEIGHT)];
        let _: () = msg_send![content,addSubview:hit];
    }
    if let CardLayout::PullRequest{button}=layout {
      const ACTION_WIDTH:f64=120.;
      let action:id=msg_send![class!(NSButton),buttonWithTitle:button target:target action:sel!(moveAlertPR:)];
      let _:()=msg_send![action,setFrame:rect(CARD_WIDTH-ACTION_WIDTH-10.,16.,ACTION_WIDTH,28.)];let _:()=msg_send![content,addSubview:action];
    }
    let _: () = msg_send![panel, orderFrontRegardless];
    CARD.set(panel);
    DISMISS.set(schedule(now() + seconds, sel!(dismissFocusCard:)));
}
unsafe fn completion_card(phase: Phase) {
    let (heading, body) = match phase {
        Phase::Focus => (
            localized("Hết giờ tập trung", "Focus session complete"),
            localized("Đến lúc nghỉ một chút.", "Time for a short break."),
        ),
        Phase::Break => (
            localized("Hết giờ nghỉ", "Break complete"),
            localized("Sẵn sàng tập trung tiếp?", "Ready to get back to it?"),
        ),
    };
    show_alert(
        heading,
        body,
        phase.symbol(),
        nil,
        sel!(dismissFocusCard:),
        CARD_SECONDS,
    )
}
pub fn remaining_minutes() -> Option<u64> {
    SESSION.get().map(|session| {
        (session.remaining(unsafe { now() }) / SECONDS_PER_MINUTE as f64).ceil() as u64
    })
}

pub fn symbol() -> &'static str {
    match SESSION.get() {
        Some(Session::Paused(..)) => "pause.circle.fill",
        Some(Session::Running(phase, _)) => phase.symbol(),
        None => Phase::Focus.symbol(),
    }
}

fn next_wing_update(now: f64, until: f64) -> f64 {
    let minute = SECONDS_PER_MINUTE as f64;
    let remainder = (until - now).rem_euclid(minute);
    (now + if remainder == 0. { minute } else { remainder }).min(until)
}

unsafe fn reschedule() {
    invalidate(ALARM.replace(nil));
    if let Some(Session::Running(phase, until)) = SESSION.get() {
        let current = now();
        if until <= current {
            store(None);
            completion_card(phase);
        } else {
            ALARM.set(schedule(
                next_wing_update(current, until),
                sel!(focusAlarm:),
            ))
        }
    }
    crate::refresh_focus_wing();
}

extern "C" fn alarm(_: &Object, _: Sel, _: id) {
    unsafe { reschedule() }
}
extern "C" fn dismiss(_: &Object, _: Sel, _: id) {
    unsafe {
        const HOVER_GRACE: f64 = 1.;
        if ALERT_ACTION
            .get()
            .is_some_and(|(owner, _)| crate::push::owner(owner))
        {
            let bounds: NSRect = msg_send![CARD.get(), frame];
            let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
            if crate::display::contains(bounds, mouse) {
                invalidate(DISMISS.replace(nil));
                DISMISS.set(schedule(now() + HOVER_GRACE, sel!(dismissFocusCard:)));
                return;
            }
        }
        clear_card()
    }
}
extern "C" fn begin(_: &Object, _: Sel, sender: id) {
    unsafe {
        if SESSION.get().is_some() {
            return;
        }
        let minutes: isize = msg_send![sender, tag];
        let phase = if minutes == BREAK_MINUTES {
            Phase::Break
        } else if FOCUS_MINUTES.contains(&minutes) {
            Phase::Focus
        } else {
            return;
        };
        store(Some(Session::Running(
            phase,
            now() + minutes as f64 * SECONDS_PER_MINUTE as f64,
        )));
        reschedule();
    }
}
extern "C" fn toggle(_: &Object, _: Sel, _: id) {
    unsafe {
        if let Some(previous) = SESSION.get() {
            let next = previous.toggle(now());
            store(next);
            reschedule();
            if next.is_none() {
                completion_card(previous.phase())
            }
        }
    }
}
extern "C" fn cancel(_: &Object, _: Sel, _: id) {
    unsafe {
        store(None);
        reschedule()
    }
}
pub unsafe fn start() {
    if TARGET.get() != nil {
        return;
    }
    let ty = Class::get(CLASS).unwrap_or_else(|| {
        let mut t = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        for (sel, method) in [
            (sel!(focusAlarm:), alarm as extern "C" fn(&Object, Sel, id)),
            (sel!(dismissFocusCard:), dismiss),
            (sel!(activateAlert:), activate_alert),
            (sel!(beginFocus:), begin),
            (sel!(toggleFocus:), toggle),
            (sel!(cancelFocus:), cancel),
        ] {
            t.add_method(sel, method)
        }
        t.register()
    });
    let target: id = msg_send![ty, new];
    TARGET.set(target);
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let center: id = msg_send![workspace, notificationCenter];
    let _: () = msg_send![center,addObserver:target selector:sel!(focusAlarm:) name:string("NSWorkspaceDidWakeNotification") object:nil];
    let prefs: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let data: id = msg_send![prefs,dataForKey:string(STORAGE_KEY)];
    SESSION.set(decode(data));
    reschedule()
}
unsafe fn item(menu: id, title: id, icon: Option<&str>, selector: Option<Sel>, tag: isize) {
    let row: id = msg_send![class!(NSMenuItem), new];
    let _: () = msg_send![row,setTitle:title];
    if let Some(symbol) = icon {
        let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:string(symbol) accessibilityDescription:nil];
        let _: () = msg_send![row,setImage:image];
    }
    if let Some(action) = selector {
        let _: () = msg_send![row,setTarget:TARGET.get()];
        let _: () = msg_send![row,setAction:action];
        let _: () = msg_send![row,setTag:tag];
    }
    let _: () = msg_send![row,setEnabled:if selector.is_some(){YES}else{NO}];
    let _: () = msg_send![menu,addItem:row];
    let _: () = msg_send![row, release];
}
pub unsafe fn menu() -> id {
    start();
    reschedule();
    let out: id = msg_send![class!(NSMenu), alloc];
    let out: id = msg_send![out,initWithTitle:localized("Tập trung","Focus")];
    let _: () = msg_send![out,setAutoenablesItems:NO];
    let vi = is_vietnamese();
    if let Some(session) = SESSION.get() {
        let symbol = if session.paused() {
            "pause.circle.fill"
        } else {
            session.phase().symbol()
        };
        item(
            out,
            string(&session.status(now(), vi)),
            Some(symbol),
            None,
            0,
        );
        let (toggle, symbol) = if session.paused() {
            (localized("Tiếp tục", "Resume"), "play.fill")
        } else {
            (localized("Tạm dừng", "Pause"), "pause.fill")
        };
        item(out, toggle, Some(symbol), Some(sel!(toggleFocus:)), 0);
        item(
            out,
            localized("Huỷ phiên", "Cancel session"),
            Some("xmark"),
            Some(sel!(cancelFocus:)),
            0,
        );
    } else {
        item(out, localized("Tập trung", "Focus"), Some("timer"), None, 0);
        for minutes in FOCUS_MINUTES {
            let label = if vi {
                format!("{minutes} phút")
            } else {
                format!("{minutes} min")
            };
            item(out, string(&label), None, Some(sel!(beginFocus:)), minutes);
        }
        let separator: id = msg_send![class!(NSMenuItem), separatorItem];
        let _: () = msg_send![out,addItem:separator];
        item(
            out,
            localized("Nghỉ 5 phút", "Take a 5-minute break"),
            Some("leaf.fill"),
            Some(sel!(beginFocus:)),
            BREAK_MINUTES,
        );
    }
    msg_send![out, autorelease]
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa::foundation::NSAutoreleasePool;
    unsafe fn parse(json: &str) -> Option<Session> {
        let data: id = msg_send![class!(NSData),dataWithBytes:json.as_ptr() length:json.len()];
        decode(data)
    }
    #[test]
    fn swift_codable_snapshots_round_trip_and_invalid_records_are_ignored() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            for (fixture, session) in [
                (
                    r#"{"running":{"_0":"focus","until":123}}"#,
                    Session::Running(Phase::Focus, 123.),
                ),
                (
                    r#"{"paused":{"_0":"rest","remaining":12.125}}"#,
                    Session::Paused(Phase::Break, 12.125),
                ),
            ] {
                assert_eq!(parse(fixture), Some(session));
                assert_eq!(parse(&session.json()), Some(session));
            }
            assert!(parse("truncated").is_none());
            assert!(parse(r#"{"paused":{"_0":"rest","remaining":-5}}"#).is_none());
            let _: () = msg_send![pool, drain];
        }
    }
    #[test]
    fn wing_wakes_on_the_next_display_change_or_expiry() {
        assert_eq!(next_wing_update(100., 230.), 110.);
        assert_eq!(next_wing_update(110., 230.), 170.);
        assert_eq!(next_wing_update(220., 230.), 230.);
    }

    #[test]
    fn pausing_preserves_remaining_time_and_expired_sessions_finish() {
        let session = Session::Running(Phase::Focus, 160.25);
        let paused = session.toggle(100.).unwrap();
        assert_eq!(paused.status(900., false), "Focus paused (1:01)");
        assert_eq!(
            paused.toggle(1000.),
            Some(Session::Running(Phase::Focus, 1060.25))
        );
        assert_eq!(session.toggle(161.), None);
    }
}

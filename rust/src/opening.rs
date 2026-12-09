use crate::language::localized;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::{
    class,
    declare::ClassDecl,
    msg_send,
    runtime::{Class, Object, Sel},
    sel, sel_impl,
};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::{Duration, Instant},
};

const MODE: &str = "openMode";
const HOVER: &str = "hover";
const CLICK: &str = "click";
const DELAY: &str = "hoverDelay2";
const HAPTICS: &str = "haptics";
const SMART: f64 = -1.;
const DELAYS: [f64; 5] = [SMART, 0., 0.15, 0.3, 0.5];
const SAMPLE_WINDOW: Duration = Duration::from_millis(100);
const MIN_SAMPLE: Duration = Duration::from_millis(25);
const DWELL: Duration = Duration::from_millis(120);
const MAX_DWELL: Duration = Duration::from_millis(450);
const CLOSE_GRACE: Duration = Duration::from_millis(80);
const SLOW: f64 = 320.;
const MEDIUM: f64 = 900.;
const TICK: f64 = 1. / 60.;
const LEFT_BUTTON: usize = 1;
const NOW: usize = 1;
const OPEN_PATTERN: isize = 2;
const DROP_PATTERN: isize = 1;
const MODE_TAG: isize = 8111;
const DELAY_TAG: isize = 8112;
const HAPTIC_TAG: isize = 8113;
const CONTROL_CLASS: &str = "RoostOpeningControls";

#[derive(Clone, Copy)]
struct Settings {
    hover: bool,
    delay: f64,
    haptics: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            hover: true,
            delay: SMART,
            haptics: true,
        }
    }
}
#[derive(Default)]
struct Motion {
    entered: Option<Instant>,
    left: Option<Instant>,
    samples: VecDeque<(Instant, NSPoint)>,
}
#[derive(Debug, PartialEq)]
enum Action {
    Idle,
    Wait,
    Open,
    Close,
}
impl Motion {
    fn drive(&mut self, input: Input, settings: Settings) -> Action {
        let Input {
            now,
            p,
            inside,
            open,
            click,
            held,
            pinned,
        } = input;
        if !inside {
            self.entered = None;
            self.samples.clear();
            if !open || pinned {
                self.left = None;
                return Action::Idle;
            }
            let left = *self.left.get_or_insert(now);
            return if !held && now.duration_since(left) >= CLOSE_GRACE {
                self.left = None;
                Action::Close
            } else {
                Action::Wait
            };
        }
        self.left = None;
        if open {
            self.entered = None;
            self.samples.clear();
            return Action::Idle;
        }
        if !settings.hover {
            self.entered = None;
            self.samples.clear();
            return if click { Action::Open } else { Action::Idle };
        }
        let start = *self.entered.get_or_insert(now);
        let dwell = now.duration_since(start);
        let ready = if settings.delay >= 0. {
            dwell.as_secs_f64() >= settings.delay
        } else {
            while self
                .samples
                .front()
                .is_some_and(|(t, _)| now.duration_since(*t) > SAMPLE_WINDOW)
            {
                self.samples.pop_front();
            }
            self.samples.push_back((now, p));
            let speed = self.samples.front().and_then(|(t, first)| {
                let dt = now.duration_since(*t);
                (dt >= MIN_SAMPLE).then(|| (p.x - first.x).hypot(p.y - first.y) / dt.as_secs_f64())
            });
            speed.is_some_and(|s| s < SLOW)
                || (dwell >= DWELL && speed.unwrap_or(0.) < MEDIUM)
                || dwell >= MAX_DWELL
        };
        if ready {
            self.entered = None;
            self.samples.clear();
            Action::Open
        } else {
            Action::Wait
        }
    }
}
struct Input {
    now: Instant,
    p: NSPoint,
    inside: bool,
    open: bool,
    click: bool,
    held: bool,
    pinned: bool,
}

thread_local! {
    static PREFS:Cell<Settings>=Cell::new(unsafe{load()});
    static MOTION:RefCell<Motion>=RefCell::default();
    static PENDING:Cell<bool>=const{Cell::new(false)};
    static TARGET:id=unsafe{
        let cls=Class::get(CONTROL_CLASS).unwrap_or_else(||{
            let mut c=ClassDecl::new(CONTROL_CLASS,class!(NSObject)).unwrap();
            c.add_method(sel!(settingChanged:),changed as extern "C" fn(&Object,Sel,id));c.register()
        });
        msg_send![cls,new]
    };
}
unsafe fn string(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn load() -> Settings {
    let mut s = Settings::default();
    let d = defaults();
    let mode: id = msg_send![d,stringForKey:string(MODE)];
    if mode != nil {
        let click: BOOL = msg_send![mode,isEqualToString:string(CLICK)];
        s.hover = click == NO;
    }
    let delay: id = msg_send![d,objectForKey:string(DELAY)];
    if delay != nil {
        let val: f64 = msg_send![delay, doubleValue];
        if DELAYS.contains(&val) {
            s.delay = val;
        }
    }
    let h: id = msg_send![d,objectForKey:string(HAPTICS)];
    if h != nil {
        let v: BOOL = msg_send![h, boolValue];
        s.haptics = v == YES;
    }
    s
}

unsafe fn pointer(view: &Object, click: bool) {
    crate::caps_lock::check();
    let p: NSPoint = msg_send![class!(NSEvent), mouseLocation];
    let buttons: usize = msg_send![class!(NSEvent), pressedMouseButtons];
    pointer_at(view, click, p, buttons & LEFT_BUTTON != 0);
}
unsafe fn pointer_at(view: &Object, click: bool, p: NSPoint, held: bool) {
    if crate::usage::popover::shown() {
        MOTION.with_borrow_mut(|m| *m = Motion::default());
        return;
    }
    let panel: id = msg_send![view, window];
    if panel == nil {
        return;
    }
    let screen: id = msg_send![panel, screen];
    if crate::tabs::is_collapsed() && crate::display::minimal::covered(screen) {
        MOTION.with_borrow_mut(|m| *m = Motion::default());
        return;
    }
    let f: NSRect = msg_send![panel, frame];
    if crate::projects::opened() {
        return;
    }
    let inside = p.x >= f.origin.x
        && p.x < f.origin.x + f.size.width
        && p.y >= f.origin.y
        && p.y <= f.origin.y + f.size.height
        || (!crate::tabs::is_collapsed() && crate::actions::hot(f, p));
    if inside {
        crate::hotkey::PINNED.set(false);
    }
    let input = Input {
        now: Instant::now(),
        p,
        inside,
        open: !crate::tabs::is_collapsed(),
        click,
        held,
        pinned: crate::hotkey::PINNED.get(),
    };
    let action = MOTION.with_borrow_mut(|motion| motion.drive(input, PREFS.get()));
    match action {
        Action::Open => crate::resize(view, true),
        Action::Close => crate::resize(view, false),
        Action::Wait => {
            if !PENDING.replace(true) {
                let _: () = msg_send![view,performSelector:sel!(samplePointer:) withObject:nil afterDelay:TICK];
            }
        }
        Action::Idle => {}
    }
}
pub extern "C" fn tracking(view: &Object, _: Sel, _: id) {
    unsafe {
        pointer(view, false);
    }
}
pub extern "C" fn click(view: &Object, _: Sel, _: id) {
    unsafe {
        pointer(view, true);
    }
}
pub extern "C" fn tick(view: &Object, _: Sel, _: id) {
    PENDING.set(false);
    unsafe {
        pointer(view, false);
    }
}
pub extern "C" fn first_mouse(_: &Object, _: Sel, _: id) -> BOOL {
    YES
}

unsafe fn haptic(pattern: isize) {
    if PREFS.get().haptics {
        let performer: id = msg_send![class!(NSHapticFeedbackManager), defaultPerformer];
        let _: () = msg_send![performer,performFeedbackPattern:pattern performanceTime:NOW];
    }
}
pub unsafe fn opened() {
    haptic(OPEN_PATTERN);
}
pub unsafe fn dropped() {
    haptic(DROP_PATTERN);
}

extern "C" fn changed(_: &Object, _: Sel, sender: id) {
    unsafe {
        let d = defaults();
        let tag: isize = msg_send![sender, tag];
        let mut s = PREFS.get();
        match tag {
            MODE_TAG => {
                let i: isize = msg_send![sender, indexOfSelectedItem];
                s.hover = i == 0;
                let _: () =
                    msg_send![d,setObject:string(if s.hover{HOVER}else{CLICK}) forKey:string(MODE)];
                let root: id = msg_send![sender, superview];
                let picker: id = msg_send![root,viewWithTag:DELAY_TAG];
                let _: () = msg_send![picker,setEnabled:if s.hover {YES}else{NO}];
            }
            DELAY_TAG => {
                let i: isize = msg_send![sender, indexOfSelectedItem];
                let Some(&delay) = DELAYS.get(i as usize) else {
                    return;
                };
                s.delay = delay;
                let _: () = msg_send![d,setDouble:delay forKey:string(DELAY)];
            }
            HAPTIC_TAG => {
                let on: isize = msg_send![sender, state];
                s.haptics = on != 0;
                let _: () = msg_send![d,setBool:if s.haptics{YES}else{NO} forKey:string(HAPTICS)];
            }
            _ => return,
        }
        PREFS.set(s);
        MOTION.replace(Motion::default());
    }
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn label(root: id, text: id, area: NSRect, size: f64, bold: bool) {
    let l: id = msg_send![class!(NSTextField),labelWithString:text];
    let font: id =
        msg_send![class!(NSFont),systemFontOfSize:size weight:if bold{0.35f64}else{0f64}];
    let _: () = msg_send![l,setFont:font];
    let _: () = msg_send![l,setFrame:area];
    let _: () = msg_send![root,addSubview:l];
}
const ROW: f64 = 35.;
const SECTION: f64 = 39.;
pub const HEIGHT: f64 = 3. * ROW + SECTION;
pub unsafe fn controls(root: id, width: f64, margin: f64, picker_width: f64, shortcut_y: f64) {
    let settings = PREFS.get();
    let x = width - margin - picker_width;
    let top = shortcut_y + 2. * ROW;
    label(
        root,
        localized("Mở notch", "Opening the notch"),
        rect(margin, top + ROW + 4., width - 2. * margin, 22.),
        15.,
        true,
    );
    for (tag, title, values, selected, y) in [
        (
            MODE_TAG,
            localized("Mở notch khi", "Open the notch on"),
            vec![
                localized("Rê chuột vào", "Hover"),
                localized("Bấm vào notch", "Click the notch"),
            ],
            (!settings.hover) as usize,
            top,
        ),
        (
            DELAY_TAG,
            localized("Độ trễ khi rê chuột", "Hover delay"),
            vec![
                localized("Thông minh", "Smart"),
                localized("Không", "None"),
                string("0.15 s"),
                string("0.3 s"),
                string("0.5 s"),
            ],
            DELAYS
                .iter()
                .position(|v| *v == settings.delay)
                .unwrap_or(0),
            top - ROW,
        ),
    ] {
        label(
            root,
            title,
            rect(margin, y + 4., x - margin, 22.),
            13.,
            false,
        );
        let picker: id = msg_send![class!(NSPopUpButton), alloc];
        let picker: id = msg_send![picker,initWithFrame:rect(x,y,picker_width,28.) pullsDown:NO];
        for item in values {
            let _: () = msg_send![picker,addItemWithTitle:item];
        }
        let _: () = msg_send![picker,setTag:tag];
        let _: () = msg_send![picker,setTarget:TARGET.with(|t|*t)];
        let _: () = msg_send![picker,setAction:sel!(settingChanged:)];
        let _: () = msg_send![picker,selectItemAtIndex:selected as isize];
        let _: () = msg_send![picker,setAccessibilityLabel:title];
        if tag == DELAY_TAG {
            let _: () = msg_send![picker,setEnabled:if settings.hover{YES}else{NO}];
            let _: () = msg_send![picker,setToolTip:localized("Chỉ dùng khi mở bằng cách rê chuột.","Only used when opening on hover.")];
        }
        let _: () = msg_send![root,addSubview:picker];
        let _: () = msg_send![picker, release];
    }
    let title = localized("Rung nhẹ trên trackpad", "Trackpad haptics");
    label(
        root,
        title,
        rect(margin, shortcut_y - ROW + 4., x - margin, 22.),
        13.,
        false,
    );
    let toggle: id = msg_send![class!(NSSwitch), alloc];
    let toggle: id = msg_send![toggle,initWithFrame:rect(width-margin-42.,shortcut_y-ROW,42.,26.)];
    let _: () = msg_send![toggle,setTag:HAPTIC_TAG];
    let _: () = msg_send![toggle,setTarget:TARGET.with(|t|*t)];
    let _: () = msg_send![toggle,setAction:sel!(settingChanged:)];
    let _: () = msg_send![toggle,setAccessibilityLabel:title];
    let _: () = msg_send![toggle,setState:settings.haptics as isize];
    let _: () = msg_send![toggle,setToolTip:localized("Một nhịp rung khi notch mở và khi bạn thả file vào khay.","A tap when the notch opens and when you drop a file.")];
    let _: () = msg_send![root,addSubview:toggle];
    let _: () = msg_send![toggle, release];
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample(t: Instant, millis: u64, x: f64, inside: bool) -> Input {
        Input {
            now: t + Duration::from_millis(millis),
            p: NSPoint::new(x, 0.),
            inside,
            click: false,
            open: false,
            held: false,
            pinned: false,
        }
    }
    #[test]
    fn smart_ignores_fast_pass_and_opens_after_slow_or_stationary_samples() {
        let t = Instant::now();
        let mut m = Motion::default();
        let s = Settings::default();
        for (i, x) in [(0, 0.), (25, 50.), (50, 100.)] {
            assert_eq!(m.drive(sample(t, i, x, true), s), Action::Wait);
        }
        assert_eq!(m.drive(sample(t, 54, 120., false), s), Action::Idle);
        assert_eq!(m.drive(sample(t, 100, 80., true), s), Action::Wait);
        assert_eq!(m.drive(sample(t, 130, 82., true), s), Action::Open);
    }
    #[test]
    fn grace_cancels_on_return_and_held_drag_and_shortcut_pin_keep_it_open() {
        let t = Instant::now();
        let mut m = Motion::default();
        let s = Settings::default();
        let outside = |ms| Input {
            open: true,
            ..sample(t, ms, 0., false)
        };
        assert_eq!(m.drive(outside(0), s), Action::Wait);
        assert_eq!(
            m.drive(
                Input {
                    inside: true,
                    ..outside(60)
                },
                s
            ),
            Action::Idle
        );
        assert_eq!(m.drive(outside(100), s), Action::Wait);
        assert_eq!(
            m.drive(
                Input {
                    held: true,
                    ..outside(200)
                },
                s
            ),
            Action::Wait
        );
        assert_eq!(m.drive(outside(220), s), Action::Close);
        assert_eq!(
            m.drive(
                Input {
                    pinned: true,
                    ..outside(300)
                },
                s
            ),
            Action::Idle
        );
    }
    #[test]
    fn fixed_delays_and_click_mode() {
        let t = Instant::now();
        let mut m = Motion::default();
        for delay in [0.15, 0.3, 0.5] {
            let s = Settings {
                delay,
                ..Settings::default()
            };
            assert_eq!(m.drive(sample(t, 0, 0., true), s), Action::Wait);
            assert_eq!(
                m.drive(sample(t, (delay * 1000.) as u64, 0., true), s),
                Action::Open
            );
        }
        assert_eq!(
            m.drive(
                sample(t, 0, 0., true),
                Settings {
                    delay: 0.,
                    ..Settings::default()
                }
            ),
            Action::Open
        );
        let s = Settings {
            hover: false,
            ..Settings::default()
        };
        assert_eq!(m.drive(sample(t, 1000, 0., true), s), Action::Idle);
        assert_eq!(
            m.drive(
                Input {
                    click: true,
                    ..sample(t, 1100, 0., true)
                },
                s
            ),
            Action::Open
        );
    }
}

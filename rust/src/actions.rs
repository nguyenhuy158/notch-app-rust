mod editor;
mod layout;
use super::*;
use cocoa::base::BOOL;
use layout::Area;
use std::cell::RefCell;

const ORB: f64 = 30.;
const GAP: f64 = 10.;
const SPACING: f64 = 8.;
const PAD: f64 = 4.;
const TOOL_WIDTH: f64 = 32.;
const TOOL_GAP: f64 = 6.;
const TOOL_HEIGHT: f64 = 22.;
const HEADER_INSET: f64 = 18.;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Rai,
    Team,
    Projects,
    Awake,
    Focus,
    Usage,
    Qr,
    Chirp,
    Lyrics,
    Headphones,
    Clean,
    Quit,
}
impl Action {
    const ALL: [Self; 12] = [
        Self::Rai,
        Self::Team,
        Self::Projects,
        Self::Awake,
        Self::Focus,
        Self::Usage,
        Self::Qr,
        Self::Chirp,
        Self::Lyrics,
        Self::Headphones,
        Self::Clean,
        Self::Quit,
    ];
    fn find(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.spec().0 == key)
    }
    fn spec(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Rai => ("rai", "Hỏi Rái", "Ask Rái", "text.bubble"),
            Self::Team => ("team", "TeamLink", "TeamLink", "person.2"),
            Self::Projects => (
                "projects",
                "Bàn làm việc theo dự án",
                "Project workspaces",
                "folder",
            ),
            Self::Awake => ("keepAwake", "Giữ máy thức", "Keep awake", "cup.and.saucer"),
            Self::Focus => ("focusTimer", "Đồng hồ tập trung", "Focus timer", "timer"),
            Self::Usage => (
                "usage",
                "Mức dùng Claude và Codex",
                "Claude and Codex usage",
                "gauge.with.dots.needle.33percent",
            ),
            Self::Qr => ("vietQR", "Mã QR nhận tiền", "Bank QR", "qrcode"),
            Self::Chirp => ("chirp", "Ôn từ Chirp", "Chirp review", "book"),
            Self::Lyrics => ("lyrics", "Lời bài hát", "Lyrics", "quote.bubble"),
            Self::Headphones => (
                "headphones",
                "Pin tai nghe",
                "Headphone battery",
                "headphones",
            ),
            Self::Clean => ("cleanKeyboard", "Lau phím", "Clean keyboard", "keyboard"),
            Self::Quit => ("quit", "Thoát", "Quit", "power"),
        }
    }
    fn supported(self) -> bool {
        matches!(
            self,
            Self::Qr | Self::Chirp | Self::Focus | Self::Awake | Self::Clean | Self::Lyrics | Self::Quit | Self::Usage
        )
    }
    unsafe fn available(self) -> bool {
        self.supported() && (self!=Self::Chirp || crate::chirp::connected()) && (self != Self::Lyrics || media::action_lyrics_available())
    }
    unsafe fn title(self) -> id {
        let (_, vi, en, _) = self.spec();
        l(vi, en)
    }
}
unsafe fn l(vi: &str, en: &str) -> id {
    language::localized(vi, en)
}
unsafe fn ns(s: &str) -> id {
    let v = NSString::alloc(nil).init_str(s);
    msg_send![v, autorelease]
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
struct Native {
    root: id,
    container: id,
    tools: Vec<(Action, id)>,
    orbs: Vec<(Area, usize, id)>,
    key: Option<(bool, layout::Layout, theme::Theme, bool, bool, bool, bool)>,
}
thread_local! {static NATIVE:RefCell<Option<Native>>=const{RefCell::new(None)};}
extern "C" fn perform(this: &Object, _: Sel, _: id) {
    unsafe {
        let index: usize = msg_send![this, tag];
        let Some(action) = Action::ALL.get(index) else {
            return;
        };
        match action {
            Action::Focus | Action::Awake => {
                let menu = if *action == Action::Awake {
                    awake::menu()
                } else {
                    focus::menu()
                };
                let pt: NSPoint = NSPoint::new(0., 0.);
                let _: BOOL =
                    msg_send![menu,popUpMenuPositioningItem:nil atLocation:pt inView:this];
            }
            Action::Projects => crate::projects::toggle(),
            Action::Qr => crate::vietqr::show(),
            Action::Chirp => crate::chirp::toggle(),
            Action::Usage => {
                usage::popover::toggle(this as *const Object as id);
            }
            Action::Lyrics => tabs::open_action_lyrics(),
            Action::Clean => keyboard::activate_from_action(),
            Action::Quit => {
                let _: () = msg_send![NSApp(),terminate:nil];
            }
            _ => {}
        }
    }
}
unsafe fn button(action: Action, orb: bool) -> id {
    let cls = Class::get("RoostLayoutAction").unwrap_or_else(|| {
        let mut d = ClassDecl::new("RoostLayoutAction", class!(NSButton)).unwrap();
        d.add_method(
            sel!(invokeAction:),
            perform as extern "C" fn(&Object, Sel, id),
        );
        d.register()
    });
    let b: id = msg_send![cls, new];
    let image:id=if action==Action::Chirp {crate::chirp::mark(crate::chirp::summary().is_some_and(|(due,_)|due>0))}else{msg_send![class!(NSImage),imageWithSystemSymbolName:ns(action.spec().3) accessibilityDescription:action.title()]};
    let _: () = msg_send![b,setBordered:NO];
    let _: () = msg_send![b,setImage:image];
    let _: () = msg_send![b,setImagePosition:1isize];
    let _: () = msg_send![b,setTarget:b];
    let _: () = msg_send![b,setAction:sel!(invokeAction:)];
    let _: () = msg_send![b,setTag:action as isize];
    let _: () = msg_send![b,setToolTip:action.title()];
    let _: () = msg_send![b,setAccessibilityLabel:action.title()];
    let tint = tabs::tool_tint(theme::current(), action == Action::Awake && awake::active());
    let _: () = msg_send![b,setContentTintColor:tint];
    if action == Action::Usage {
        if let Some((percent, bar, used)) = usage::gauge(!orb) {
            let _: () = msg_send![b,setImage:usage::gauge_icon(percent,bar,used)];
            let _: () = msg_send![b,setContentTintColor:nil];
            if !orb {
                let _: () = msg_send![b,setTitle:ns(&format!("{percent:.0}%"))];
                let _: () = msg_send![b,setImagePosition:2usize];
            }
        }
    }
    if orb {
        let _: () = msg_send![b,setWantsLayer:YES];
        let layer: id = msg_send![b, layer];
        let theme = theme::current();
        let bg: id = match theme {
            theme::Theme::Pixel => {
                msg_send![class!(NSColor),colorWithSRGBRed:0.15f64 green:0.12f64 blue:0.25f64 alpha:1f64]
            }
            theme::Theme::Cassette => {
                msg_send![class!(NSColor),colorWithSRGBRed:0.37f64 green:0.28f64 blue:0.20f64 alpha:1f64]
            }
            theme::Theme::VanGogh => {
                msg_send![class!(NSColor),colorWithSRGBRed:0.10f64 green:0.16f64 blue:0.28f64 alpha:1f64]
            }
            _ => msg_send![class!(NSColor), blackColor],
        };
        let cg: id = msg_send![bg, CGColor];
        let border: id = msg_send![tint, CGColor];
        let _: () = msg_send![layer,setBackgroundColor:cg];
        let _: () = msg_send![layer,setBorderColor:border];
        let _: () = msg_send![layer,setBorderWidth:1f64];
        let _: () = msg_send![layer,setCornerRadius:if theme==theme::Theme::Pixel{0.}else{ORB/2.}];
    }
    b
}
pub(crate) unsafe fn install(root: id, container: id) {
    NATIVE.replace(Some(Native {
        root,
        container,
        tools: Vec::new(),
        orbs: Vec::new(),
        key: None,
    }));
}
impl Native {
    unsafe fn clear(&mut self, w: id) {
        for (_, b) in self.tools.drain(..) {
            let _: () = msg_send![b, removeFromSuperview];
            let _: () = msg_send![b, release];
        }
        for (_, _, p) in self.orbs.drain(..) {
            let _: () = msg_send![w,removeChildWindow:p];
            let _: () = msg_send![p,orderOut:nil];
            let _: () = msg_send![p, release];
        }
    }
    unsafe fn align(&self) {
        let window: id = msg_send![self.root, window];
        if window == nil {
            return;
        }
        let screen: NSRect = msg_send![window, frame];
        let y = tabs::tool_baseline();
        let mut x = EXPANDED_WIDTH - HEADER_INSET - TOOL_WIDTH;
        for (action, b) in self.tools.iter().rev() {
            let width = if *action == Action::Usage && usage::has_data() {
                64.
            } else {
                TOOL_WIDTH
            };
            x -= width + TOOL_GAP;
            let _: () = msg_send![*b,setFrame:rect(x,y,width,TOOL_HEIGHT)];
        }
        let scale = theme::expanded_size().scale();
        let top = screen.origin.y + screen.size.height - PAD * scale;
        for (side, index, p) in &self.orbs {
            let x = if *side == Area::Left {
                screen.origin.x - (ORB + GAP) * scale
            } else {
                screen.origin.x + screen.size.width + GAP * scale
            };
            let f = rect(
                x,
                top - (ORB + *index as f64 * (ORB + SPACING)) * scale,
                ORB * scale,
                ORB * scale,
            );
            let _: () = msg_send![*p,setFrame:f display:YES];
            let b: id = msg_send![*p, contentView];
            let _: () = msg_send![b,setBoundsSize:NSSize::new(ORB,ORB)];
        }
    }
}
pub(crate) unsafe fn pet_x() -> f64 {
    let fallback = EXPANDED_WIDTH - HEADER_INSET - TOOL_WIDTH;
    NATIVE
        .try_with(|cell| {
            cell.try_borrow()
                .ok()
                .and_then(|n| {
                    n.as_ref().and_then(|items| {
                        items.tools.first().map(|(_, b)| {
                            let f: NSRect = msg_send![*b, frame];
                            f.origin.x
                        })
                    })
                })
                .filter(|x| *x > 0.)
                .unwrap_or(fallback)
        })
        .unwrap_or(fallback)
}
pub(crate) unsafe fn usage_changed() {
    NATIVE.with_borrow_mut(|n| {
        if let Some(n) = n {
            n.key = None;
        }
    });
    refresh();
}
pub(crate) unsafe fn moved() {
    NATIVE.with_borrow(|n| {
        if let Some(n) = n {
            n.align();
        }
    });
}
pub(crate) unsafe fn hot(frame: NSRect, p: NSPoint) -> bool {
    NATIVE.with_borrow(|n| {
        let Some(n) = n else { return false };
        let mut left = frame.origin.x;
        let mut right = left + frame.size.width;
        for (area, _, _) in &n.orbs {
            let inset = (ORB + GAP) * theme::expanded_size().scale();
            if *area == Area::Left {
                left = frame.origin.x - inset
            } else {
                right = frame.origin.x + frame.size.width + inset
            }
        }
        p.x >= left
            && p.x <= right
            && p.y >= frame.origin.y
            && p.y <= frame.origin.y + frame.size.height
    })
}
pub(crate) unsafe fn refresh() {
    NATIVE.with_borrow_mut(|state| {
        if let Some(native) = state {
            native.refresh();
        }
    });
}
impl Native {
    unsafe fn refresh(&mut self) {
        let window: id = msg_send![self.root, window];
        if window == nil {
            return;
        }
        let expanded = !tabs::is_collapsed();
        let layout = layout::current();
        let awake = awake::active();
        let display: id = msg_send![window, screen];
        let covered = display != nil && display::minimal::covered(display);
        let key = (
            expanded,
            layout.clone(),
            theme::current(),
            awake,
            media::action_lyrics_available(),
            language::is_vietnamese(),
            covered,
        );
        if self.key.as_ref() == Some(&key) {
            self.align();
            return;
        }
        self.key = Some(key);
        self.clear(window);
        if !expanded {
            return;
        }
        for area in [Area::Left, Area::Right, Area::Toolbar] {
            if covered && area != Area::Toolbar {
                continue;
            }
            let mut items = layout.items(area);
            if area == Area::Toolbar && awake && items.contains(&Action::Awake) {
                items.retain(|a| *a != Action::Awake);
                items.push(Action::Awake);
            }
            for (index, action) in items.into_iter().filter(|a| a.available()).enumerate() {
                let b = button(action, area != Area::Toolbar);
                if area == Area::Toolbar {
                    let _: () = msg_send![self.container,addSubview:b];
                    self.tools.push((action, b));
                } else {
                    let panel = notch_panel(rect(0., 0., ORB, ORB), b);
                    let tracking: id = msg_send![class!(NSTrackingArea), alloc];
                    let tracking: id = msg_send![tracking,initWithRect:rect(0.,0.,ORB,ORB) options:TRACK_ENTER_EXIT_ALWAYS_VISIBLE owner:self.root userInfo:nil];
                    let _: () = msg_send![b,addTrackingArea:tracking];
                    let _: () = msg_send![tracking, release];
                    let _: () = msg_send![b, release];
                    let _: () = msg_send![window,addChildWindow:panel ordered:1isize];
                    self.orbs.push((area, index, panel));
                }
            }
        }
        self.align();
    }
}
pub(crate) use editor::setting;

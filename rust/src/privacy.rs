use super::*;
use crate::language::localized;
use cocoa::base::BOOL;
use std::cell::Cell;
use std::ffi::c_void;

const TITLE: (&str, &str) = ("Quyền riêng tư", "Privacy permissions");
const ROWS: [(&str, &str, &str, &str, &str); 5] = [
    (
        "Lịch",
        "Calendars",
        "Lịch tuần và cuộc họp sắp tới",
        "Weekly calendar and upcoming meetings",
        "Privacy_Calendars",
    ),
    (
        "Camera",
        "Camera",
        "Xem trước trong tab Gương",
        "Preview in the Mirror tab",
        "Privacy_Camera",
    ),
    (
        "Trợ năng",
        "Accessibility",
        "Điều khiển âm lượng và độ sáng",
        "Volume and brightness controls",
        "Privacy_Accessibility",
    ),
    (
        "Tự động hóa",
        "Automation",
        "Điều khiển Apple Music và Spotify",
        "Control Apple Music and Spotify",
        "Privacy_Automation",
    ),
    (
        "Âm thanh hệ thống",
        "System audio recording",
        "macOS sẽ hỏi khi tính năng cần sử dụng.",
        "macOS prompts when a feature needs it.",
        "Privacy_AudioCapture",
    ),
];
const WIDTH: f64 = 620.;
const HEIGHT: f64 = 450.;
const ROW_HEIGHT: f64 = 63.;
const AUTOMATION: usize = 3;
const PLAYERS: [&str; 2] = ["com.apple.Music", "com.spotify.client"];
const WILDCARD: u32 = u32::from_be_bytes(*b"****");
const DENIED: i32 = -1743;
const NOT_DETERMINED: isize = 0;
const RESTRICTED: isize = 1;
const ACCESS_DENIED: isize = 2;
const AUTHORIZED: isize = 3;
const WRITE_ONLY: isize = 4;
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AEDeterminePermissionToAutomateTarget(
        target: *const c_void,
        event_class: u32,
        event_id: u32,
        ask: u8,
    ) -> i32;
}
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Status {
    Allowed,
    Denied,
    Undecided,
    PlayerClosed,
    Manual,
    Checking,
}
impl Status {
    unsafe fn name(self) -> id {
        let (vi, en) = match self {
            Self::Allowed => ("Đã cấp", "Allowed"),
            Self::Denied => ("Chưa cấp", "Access off"),
            Self::Undecided => ("Chưa xác định", "Not determined"),
            Self::PlayerClosed => ("Mở trình phát trước", "Open a player first"),
            Self::Manual => ("Khi sử dụng", "On first use"),
            Self::Checking => ("Đang kiểm tra…", "Checking…"),
        };
        localized(vi, en)
    }
}
fn tcc(value: isize) -> Status {
    match value {
        AUTHORIZED => Status::Allowed,
        RESTRICTED | ACCESS_DENIED | WRITE_ONLY => Status::Denied,
        _ => Status::Undecided,
    }
}
thread_local! {static WINDOW:Cell<id>=const{Cell::new(nil)};static LABELS:Cell<[id;5]>=const{Cell::new([nil;5])};static GENERATION:Cell<u64>=const{Cell::new(0)};}
unsafe fn ns(s: &str) -> id {
    let s = NSString::alloc(nil).init_str(s);
    msg_send![s, autorelease]
}
unsafe fn title() -> id {
    localized(TITLE.0, TITLE.1)
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn visible() -> bool {
    let w = WINDOW.get();
    w != nil && {
        let showing: BOOL = msg_send![w, isVisible];
        showing == YES
    }
}
unsafe fn players() -> Vec<&'static str> {
    PLAYERS.into_iter().filter(|bundle|{let apps:id=msg_send![class!(NSRunningApplication),runningApplicationsWithBundleIdentifier:ns(bundle)];let count:usize=msg_send![apps,count];count>0}).collect()
}
fn automation(statuses: impl IntoIterator<Item = i32>) -> Status {
    let mut state = Status::Undecided;
    for status in statuses {
        match status {
            0 => return Status::Allowed,
            DENIED => state = Status::Denied,
            _ => {}
        }
    }
    state
}
unsafe fn current() -> [Status; 5] {
    [
        tcc(calendar::status()),
        tcc(mirror::status()),
        if AXIsProcessTrusted() {
            Status::Allowed
        } else {
            Status::Denied
        },
        Status::Checking,
        Status::Manual,
    ]
}
unsafe fn display_status(row: usize, status: Status) {
    let label = LABELS.get()[row];
    let _: () = msg_send![label,setStringValue:status.name()];
    let color: id = match status {
        Status::Allowed => msg_send![class!(NSColor), systemGreenColor],
        Status::Denied => msg_send![class!(NSColor), systemOrangeColor],
        _ => msg_send![class!(NSColor), secondaryLabelColor],
    };
    let _: () = msg_send![label,setTextColor:color];
}
extern "C" fn refresh(_: &Class, _: Sel, _: id) {
    unsafe {
        if !visible() {
            return;
        }
        for (i, status) in current().into_iter().enumerate() {
            display_status(i, status)
        }
        let generation = GENERATION.get().wrapping_add(1);
        GENERATION.set(generation);
        let players = players();
        if players.is_empty() {
            display_status(AUTOMATION, Status::PlayerClosed);
            return;
        }
        std::thread::spawn(move || {
            let pool = NSAutoreleasePool::new(nil);
            let status=automation(players.into_iter().map(|bundle|{let d:id=msg_send![class!(NSAppleEventDescriptor),descriptorWithBundleIdentifier:ns(bundle)];let ptr:*const c_void=msg_send![d,aeDesc];AEDeterminePermissionToAutomateTarget(ptr,WILDCARD,WILDCARD,0)}));
            let raw = match status {
                Status::Allowed => AUTHORIZED,
                Status::Denied => ACCESS_DENIED,
                _ => NOT_DETERMINED,
            };
            let n: id = msg_send![class!(NSNumber),numberWithUnsignedLongLong:generation];
            let st: id = msg_send![class!(NSNumber),numberWithInteger:raw];
            let fields = [n, st];
            let args: id =
                msg_send![class!(NSArray),arrayWithObjects:fields.as_ptr() count:fields.len()];
            let _: () = msg_send![target(),performSelectorOnMainThread:sel!(privacyResult:) withObject:args waitUntilDone:NO];
            let _: () = msg_send![pool, drain];
        });
    }
}
extern "C" fn result(_: &Class, _: Sel, args: id) {
    unsafe {
        let g: id = msg_send![args, firstObject];
        let generation: u64 = msg_send![g, unsignedLongLongValue];
        if visible() && generation == GENERATION.get() {
            let v: id = msg_send![args, lastObject];
            let status: isize = msg_send![v, integerValue];
            display_status(AUTOMATION, tcc(status));
        }
    }
}
unsafe fn open_pane(pane: &str) {
    let url: id = msg_send![class!(NSURL),URLWithString:ns(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))];
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let _: BOOL = msg_send![ws,openURL:url];
}
extern "C" fn settings(_: &Class, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        if let Some(row) = usize::try_from(tag).ok().and_then(|i| ROWS.get(i)) {
            open_pane(row.4)
        }
    }
}
unsafe fn text(root: id, value: id, frame: NSRect, size: f64, bold: bool) -> id {
    let field: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let _: () = msg_send![field,setFrame:frame];
    let _: () = msg_send![field,setFont:font];
    let _: () = msg_send![root,addSubview:field];
    field
}
unsafe fn button(root: id, value: id, action: Sel, frame: NSRect) -> id {
    let b: id = msg_send![class!(NSButton),buttonWithTitle:value target:target() action:action];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
    b
}
extern "C" fn show(_: &Class, _: Sel, _: id) {
    unsafe {
        let mut window = WINDOW.get();
        if window != nil && !visible() {
            WINDOW.set(nil);
            let _: () = msg_send![window, release];
            window = nil;
        }
        if window == nil {
            let bounds = rect(0., 0., WIDTH, HEIGHT);
            let alloc: id = msg_send![class!(NSWindow), alloc];
            const TITLED_CLOSABLE: usize = 3;
            window = msg_send![alloc,initWithContentRect:bounds styleMask:TITLED_CLOSABLE backing:BUFFERED defer:NO];
            let _: () = msg_send![window,setReleasedWhenClosed:NO];
            let _: () = msg_send![window,setTitle:title()];
            let root: id = msg_send![window, contentView];
            text(root, title(), rect(24., 394., 560., 35.), 24., true);
            text(
                root,
                localized(
                    "Xem quyền macOS hiện tại của Notch.",
                    "View current macOS access for Notch.",
                ),
                rect(24., 366., 560., 22.),
                14.,
                false,
            );
            let mut labels = [nil; 5];
            for (i, (vi, en, why_vi, why_en, _)) in ROWS.iter().enumerate() {
                let y = 322. - i as f64 * ROW_HEIGHT;
                text(root, localized(vi, en), rect(24., y, 260., 24.), 15., true);
                let desc = text(
                    root,
                    localized(why_vi, why_en),
                    rect(24., y - 21., 300., 21.),
                    12.,
                    false,
                );
                let secondary: id = msg_send![class!(NSColor), secondaryLabelColor];
                let _: () = msg_send![desc,setTextColor:secondary];
                labels[i] = text(root, ns(""), rect(325., y - 4., 150., 22.), 13., false);
                let b = button(
                    root,
                    localized("Mở Cài đặt…", "Open Settings…"),
                    sel!(openPrivacyPane:),
                    rect(467., y - 8., 134., 29.),
                );
                let name = localized(vi, en);
                let _: () = msg_send![b,setAccessibilityHelp:name];
                let _: () = msg_send![b,setTag:i as isize];
            }
            button(
                root,
                localized("Kiểm tra lại", "Check again"),
                sel!(refreshPrivacy:),
                rect(457., 14., 145., 30.),
            );
            LABELS.set(labels);
            WINDOW.set(window);
            let _: () = msg_send![window,setDelegate:target()];
            let _: () = msg_send![window, center];
        }
        let was_key: BOOL = msg_send![window, isKeyWindow];
        let _: () = msg_send![NSApp(),activateIgnoringOtherApps:YES];
        let _: () = msg_send![window,makeKeyAndOrderFront:nil];
        if was_key == YES {
            refresh(target(), sel!(refreshPrivacy:), nil);
        }
    }
}
unsafe fn target() -> &'static Class {
    Class::get("NotchPrivacyActions").unwrap_or_else(|| {
        let mut d = ClassDecl::new("NotchPrivacyActions", class!(NSObject)).unwrap();
        for (s, f) in [
            (sel!(showPrivacy:), show as extern "C" fn(&Class, Sel, id)),
            (sel!(windowDidBecomeKey:), refresh),
            (sel!(refreshPrivacy:), refresh),
            (sel!(privacyResult:), result),
            (sel!(openPrivacyPane:), settings),
        ] {
            d.add_class_method(s, f);
        }
        d.register()
    })
}
pub(crate) unsafe fn add_menu(menu: id) {
    let item: id =
        msg_send![menu,addItemWithTitle:title() action:sel!(showPrivacy:) keyEquivalent:ns("")];
    let _: () = msg_send![item,setTarget:target()];
}
#[test]
fn permission_states() {
    assert_eq!(tcc(0), Status::Undecided);
    assert_eq!(tcc(3), Status::Allowed);
    for code in [1, 2, 4] {
        assert_eq!(tcc(code), Status::Denied)
    }
    assert_eq!(automation([-600, DENIED]), Status::Denied);
    assert_eq!(automation([DENIED, 0]), Status::Allowed);
    assert_eq!(automation([-1744]), Status::Undecided);
}

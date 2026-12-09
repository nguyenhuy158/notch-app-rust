use super::*;
thread_local! {static WINDOW:Cell<id>=const{Cell::new(nil)};}
const GUIDE_WIDTH: f64 = 600.;
const GUIDE_HEIGHT: f64 = 580.;
const PRIVACY: [(&str, &str, &str); 5] = [
    ("Lịch", "Calendars", "Privacy_Calendars"),
    ("Camera", "Camera", "Privacy_Camera"),
    ("Trợ năng", "Accessibility", "Privacy_Accessibility"),
    ("Tự động hóa", "Automation", "Privacy_Automation"),
    (
        "Âm thanh hệ thống",
        "System audio recording",
        "Privacy_AudioCapture",
    ),
];
const TOUCH_ID: isize = 5;
const STATS: isize = 6;
pub(super) extern "C" fn finish(_: &Class, _: Sel, _: id) {
    unsafe {
        save(DONE, true);
        let _: () = msg_send![WINDOW.get(), close];
    }
}
pub(super) extern "C" fn change_theme(_: &Class, _: Sel, sender: id) {
    unsafe {
        let index: isize = msg_send![sender, indexOfSelectedItem];
        if let Some(style) = usize::try_from(index)
            .ok()
            .and_then(|i| theme::Theme::SELECTABLE.get(i))
        {
            theme::select(*style)
        }
    }
}
pub(super) extern "C" fn destination(_: &Class, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        if tag == TOUCH_ID {
            biometrics::show(&*sender, sel!(setupDestination:), sender)
        } else if tag == STATS {
            usage::show()
        } else if let Some((_, _, pane)) = usize::try_from(tag).ok().and_then(|i| PRIVACY.get(i)) {
            let url: id = msg_send![class!(NSURL),URLWithString:ns(&format!("x-apple.systempreferences:com.apple.preference.security?{pane}"))];
            let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: BOOL = msg_send![ws,openURL:url];
        }
    }
}
unsafe fn section(root: id, y: f64, title: id, subtitle: id) {
    let header = label(root, title, rect(32., y, 536., 25.), 17.);
    let font: id = msg_send![class!(NSFont),boldSystemFontOfSize:17f64];
    let _: () = msg_send![header,setFont:font];
    let detail = label(root, subtitle, rect(32., y - 24., 536., 20.), 13.);
    let color: id = msg_send![class!(NSColor), secondaryLabelColor];
    let _: () = msg_send![detail,setTextColor:color];
}
pub(super) unsafe fn show() {
    let mut w = WINDOW.get();
    if w != nil {
        let visible: BOOL = msg_send![w,isVisible];
        if visible == NO {
            WINDOW.set(nil);
            let _: () = msg_send![w,release];
            w = nil;
        }
    }
    if w == nil {
        let root: id = msg_send![class!(NSView), alloc];
        let bounds = rect(0., 0., GUIDE_WIDTH, GUIDE_HEIGHT);
        let root: id = msg_send![root,initWithFrame:bounds];
        let window: id = msg_send![class!(NSWindow), alloc];
        const TITLED_CLOSABLE: usize = 3;
        w = msg_send![window,initWithContentRect:bounds styleMask:TITLED_CLOSABLE backing:BUFFERED defer:NO];
        let _: () = msg_send![w,setReleasedWhenClosed:NO];
        let _: () = msg_send![w,setContentView:root];
        let _: () = msg_send![root, release];
        let _: () = msg_send![w,setTitle:localized("Hướng dẫn thiết lập","Setup guide")];
        let head = label(
            root,
            localized("Chào mừng tới Notch", "Welcome to Notch"),
            rect(32., 527., 536., 36.),
            25.,
        );
        let f: id = msg_send![class!(NSFont),boldSystemFontOfSize:25f64];
        let _: () = msg_send![head,setFont:f];
        label(
            root,
            localized(
                "Bạn có thể mở lại hướng dẫn này từ menu Chào mừng.",
                "You can reopen this guide anytime from the Welcome menu.",
            ),
            rect(32., 499., 536., 22.),
            14.,
        );
        section(
            root,
            451.,
            localized("Quyền riêng tư", "Permissions"),
            localized(
                "Mở mục tương ứng trong Cài đặt hệ thống khi cần dùng tính năng.",
                "Open the matching System Settings pane when you need a feature.",
            ),
        );
        for (i, (vi, en, _)) in PRIVACY.iter().enumerate() {
            let x = 32. + (i % 3) as f64 * 178.;
            let y = 385. - (i / 3) as f64 * 34.;
            let b = button(
                root,
                localized(vi, en),
                sel!(setupDestination:),
                rect(x, y, 175., 30.),
            );
            let _: () = msg_send![b,setTag:i as isize];
        }
        section(
            root,
            302.,
            localized("Giao diện", "Theme"),
            localized(
                "Chọn kiểu hiển thị cho notch.",
                "Choose how the notch looks.",
            ),
        );
        let pop: id = msg_send![class!(NSPopUpButton), alloc];
        let pop: id = msg_send![pop,initWithFrame:rect(32.,235.,232.,32.) pullsDown:NO];
        let _: () = msg_send![pop,setAccessibilityLabel:localized("Giao diện","Theme")];
        for (i, style) in theme::Theme::SELECTABLE.iter().enumerate() {
            let _: () = msg_send![pop,addItemWithTitle:style.title()];
            if *style == theme::current() {
                let _: () = msg_send![pop,selectItemAtIndex:i as isize];
            }
        }
        let _: () = msg_send![pop,setTarget:target()];
        let _: () = msg_send![pop,setAction:sel!(changeTheme:)];
        let _: () = msg_send![root,addSubview:pop];
        let _: () = msg_send![pop, release];
        section(
            root,
            182.,
            localized("Thiết lập khác", "More setup"),
            localized(
                "Kiểm tra Touch ID hoặc xem mức sử dụng Claude và Codex.",
                "Check Touch ID availability or view Claude and Codex usage.",
            ),
        );
        for (i, title) in [
            (
                TOUCH_ID,
                localized("Mở khóa sinh trắc học…", "Biometric unlock…"),
            ),
            (STATS, localized("Mức sử dụng AI…", "AI usage…")),
        ] {
            let b = button(
                root,
                title,
                sel!(setupDestination:),
                rect(32. + (i - TOUCH_ID) as f64 * 200., 108., 194., 30.),
            );
            let _: () = msg_send![b,setTag:i];
        }
        let finish = button(
            root,
            localized("Bắt đầu", "Get started"),
            sel!(finishGuide:),
            rect(GUIDE_WIDTH - 172., 24., 140., 34.),
        );
        let _: () = msg_send![finish,setKeyEquivalent:ns("\r")];
        let _: () = msg_send![w, center];
        WINDOW.set(w);
    }
    let app = NSApp();
    let _: () = msg_send![app,activateIgnoringOtherApps:YES];
    let _: () = msg_send![w,makeKeyAndOrderFront:nil];
}

use super::*;
use cocoa::base::BOOL;
pub(super) const W: f64 = 420.;
const H: f64 = 285.;
pub(super) const M: f64 = 20.;
pub(super) const LINE: f64 = 24.;
thread_local! {static CODEX:Cell<bool>=const{Cell::new(false)};static WINDOW:Cell<id>=const{Cell::new(nil)};static TARGET:Cell<id>=const{Cell::new(nil)};}
pub(super) fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
pub(super) unsafe fn l(vi: &str, en: &str) -> id {
    language::localized(vi, en)
}
pub(super) unsafe fn label(root: id, value: id, f: NSRect, bold: bool, size: f64) {
    let t: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let _: () = msg_send![t,setFont:font];
    let _: () = msg_send![t,setFrame:f];
    let _: () = msg_send![root,addSubview:t];
}
unsafe fn tint(used: f64) -> id {
    let [r, g, b] = if used >= 80. {
        [1., 0.33, 0.27]
    } else if used >= 50. {
        [1., 0.80, 0.30]
    } else {
        [0.32, 0.83, 0.56]
    };
    msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64]
}
pub(crate) unsafe fn gauge_icon(pct: f64, bar: bool, used: f64) -> id {
    const SIZE: f64 = 16.;
    const THICKNESS: f64 = 2.;
    let img: id = msg_send![class!(NSImage), alloc];
    let img: id = msg_send![img,initWithSize:NSSize::new(SIZE,SIZE)];
    let _: () = msg_send![img, lockFocus];
    let track: id = msg_send![class!(NSColor),colorWithWhite:0.7f64 alpha:0.45f64];
    let color = tint(used);
    let fraction = pct.clamp(0., 100.) / 100.;
    if bar {
        for (height, c) in [(SIZE, track), (SIZE * fraction, color)] {
            if height > 0. {
                let _: () = msg_send![c, setFill];
                let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:rect(4.,0.,8.,height) xRadius:2f64 yRadius:2f64];
                let _: () = msg_send![path, fill];
            }
        }
    } else {
        for (progress, c) in [(1., track), (fraction, color)] {
            if progress > 0. {
                let _: () = msg_send![c, setStroke];
                let path: id = msg_send![class!(NSBezierPath), bezierPath];
                let _: () = msg_send![path,setLineWidth:THICKNESS];
                let _: () = msg_send![path,appendBezierPathWithArcWithCenter:NSPoint::new(SIZE/2.,SIZE/2.) radius:(SIZE-THICKNESS)/2. startAngle:90f64 endAngle:90.-360.*progress clockwise:YES];
                let _: () = msg_send![path, stroke];
            }
        }
    }
    let _: () = msg_send![img, unlockFocus];
    msg_send![img, autorelease]
}
extern "C" fn open(_: &Object, _: Sel, _: id) {
    unsafe {
        show();
    }
}
extern "C" fn copy(_: &Object, _: Sel, _: id) {
    unsafe {
        if let Ok(exe) = std::env::current_exe() {
            let entry =
                serde_json::json!({"statusLine":{"type":"command","command":command(&exe)}});
            let text = serde_json::to_string_pretty(&entry).unwrap();
            let b: id = msg_send![class!(NSPasteboard), generalPasteboard];
            let _: isize = msg_send![b, clearContents];
            let _: BOOL = msg_send![b,setString:ns(&text) forType:ns("public.utf8-plain-text")];
        }
    }
}
extern "C" fn notice(_: &Object, _: Sel, sender: id) {
    unsafe {
        let value: isize = msg_send![sender, state];
        let _: () = msg_send![defaults(),setBool:if value!=0{YES}else{NO} forKey:ns(NOTICE)];
    }
}
extern "C" fn change(_: &Object, _: Sel, sender: id) {
    unsafe {
        let i: isize = msg_send![sender, indexOfSelectedItem];
        let tag: isize = msg_send![sender, tag];
        let (key, v) = if tag == 0 {
            (STYLE, if i == 0 { "ring" } else { BAR })
        } else {
            (SHOW, if i == 0 { "used" } else { REMAINING })
        };
        let _: () = msg_send![defaults(),setObject:ns(v) forKey:ns(key)];
        refresh_ui();
    }
}
extern "C" fn switch_source(_: &Object, _: Sel, sender: id) {
    unsafe {
        let index: isize = msg_send![sender, selectedSegment];
        let codex = index == 1;
        CODEX.set(codex);
        if codex && stats::mode() == stats::Mode::Quota {
            codex::start()
        } else {
            codex::stop()
        }
        draw();
    }
}
extern "C" fn switch_mode(_: &Object, _: Sel, sender: id) {
    unsafe {
        let index: isize = msg_send![sender, selectedSegment];
        let mode = match index {
            1 => stats::Mode::Tokens,
            2 => stats::Mode::Cost,
            _ => stats::Mode::Quota,
        };
        stats::set(mode);
        if mode == stats::Mode::Quota && CODEX.get() {
            codex::start()
        } else {
            codex::stop();
            if mode != stats::Mode::Quota {
                stats::refresh();
            }
        }
        draw();
    }
}
extern "C" fn refresh_stats(_: &Object, _: Sel, _: id) {
    unsafe {
        stats::refresh();
        draw();
    }
}
pub(super) unsafe fn target() -> id {
    if TARGET.get() == nil {
        let mut c = ClassDecl::new("RoostLocalClaudeUsage", class!(NSObject)).unwrap();
        for (selector, f) in [
            (
                sel!(usageChanged:),
                receive as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(usageDeadline:), deadline),
            (sel!(codexReady:), codex::ready),
            (sel!(codexExpired:), codex::expired),
            (sel!(switchSource:), switch_source),
            (sel!(toggleAiTab:), embedded::toggle),
            (sel!(inlineMode:), embedded::switch),
            (sel!(openAiFromWing:), popover::clicked),
            (sel!(popoverDidClose:), popover::closed),
            (sel!(inlineRefresh:), embedded::refresh),
            (sel!(switchMode:), switch_mode),
            (sel!(statsReady:), stats::ready),
            (sel!(refreshStats:), refresh_stats),
            (sel!(windowWillClose:), codex::close),
            (sel!(showUsage:), open),
            (sel!(copyUsageCommand:), copy),
            (sel!(changeUsage:), change),
            (sel!(noticeReset:), notice),
        ] {
            c.add_method(selector, f);
        }
        TARGET.set(msg_send![c.register(), new]);
    }
    TARGET.get()
}
unsafe fn picker(root: id, x: f64, tag: isize, choices: [id; 2], selected: bool) {
    let p: id = msg_send![class!(NSPopUpButton), alloc];
    let p: id = msg_send![p,initWithFrame:rect(x,78.,150.,LINE) pullsDown:NO];
    for t in choices {
        let _: () = msg_send![p,addItemWithTitle:t];
    }
    let _: () = msg_send![p,setTag:tag];
    let _: () = msg_send![p,selectItemAtIndex:selected as isize];
    let _: () = msg_send![p,setTarget:target()];
    let _: () = msg_send![p,setAction:sel!(changeUsage:)];
    let _: () = msg_send![root,addSubview:p];
    let _: () = msg_send![p, release];
}
pub(super) unsafe fn draw() {
    let w = WINDOW.get();
    if w == nil {
        return;
    }
    let visible: BOOL = msg_send![w, isVisible];
    if visible == NO {
        return;
    }
    let root: id = msg_send![w, contentView];
    let subs: id = msg_send![root, subviews];
    let n: usize = msg_send![subs, count];
    for i in (0..n).rev() {
        let v: id = msg_send![subs,objectAtIndex:i];
        let _: () = msg_send![v, removeFromSuperview];
    }
    let remaining = option(SHOW, REMAINING);
    let bar = option(STYLE, BAR);
    label(
        root,
        if CODEX.get() {
            l("Mức dùng Codex", "Codex usage")
        } else {
            l("Mức dùng Claude", "Claude usage")
        },
        rect(M, H - 50., W - 2. * M, 32.),
        true,
        22.,
    );
    if codex::installed() {
        let names = [ns("Claude"), ns("Codex")];
        let arr: id = msg_send![class!(NSArray),arrayWithObjects:names.as_ptr() count:names.len()];
        let source: id = msg_send![class!(NSSegmentedControl),segmentedControlWithLabels:arr trackingMode:0usize target:target() action:sel!(switchSource:)];
        let _: () = msg_send![source,setSelectedSegment:CODEX.get() as isize];
        let _: () = msg_send![source,setFrame:rect(W-168.,H-47.,148.,25.)];
        let _: () = msg_send![root,addSubview:source];
    }
    let names = [l("Hạn mức", "Limits"), ns("Tokens"), l("Chi phí", "Cost")];
    let arr: id = msg_send![class!(NSArray),arrayWithObjects:names.as_ptr() count:names.len()];
    let modes: id = msg_send![class!(NSSegmentedControl),segmentedControlWithLabels:arr trackingMode:0usize target:target() action:sel!(switchMode:)];
    let _: () = msg_send![modes,setSelectedSegment:stats::mode() as isize];
    let _: () = msg_send![modes,setFrame:rect(M,8.,230.,25.)];
    let _: () = msg_send![root,addSubview:modes];
    if stats::mode() != stats::Mode::Quota {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:l("Làm mới","Refresh") target:target() action:sel!(refreshStats:)];
        let _: () = msg_send![b,setFrame:rect(W-110.,8.,90.,26.)];
        let _: () = msg_send![root,addSubview:b];
        stats::draw(root, CODEX.get());
        return;
    }
    let snapshot = codex::snapshot();
    let limits = if CODEX.get() {
        let values = snapshot
            .as_ref()
            .map(|v| [v.five_hour, v.weekly])
            .unwrap_or_default();
        values.map(|v| {
            v.map(|limit| store::Limit {
                used: limit.used,
                reset: limit.reset,
            })
        })
    } else {
        STATE.with_borrow(|s| s.limits)
    };
    let at = now();
    if limits.iter().all(Option::is_none) {
        let hint = if CODEX.get() {
            l(
                "Chưa có dữ liệu. Gửi một tin nhắn trong Codex rồi quay lại.",
                "No data yet. Send one message in Codex, then come back.",
            )
        } else {
            l("Chép cấu hình statusLine vào cài đặt Claude Code, sau đó gửi một tin nhắn trong Terminal.","Copy the statusLine entry into Claude Code settings, then send a message in Terminal.")
        };
        let field: id = msg_send![class!(NSTextField),wrappingLabelWithString:hint];
        let _: () = msg_send![field,setFrame:rect(M,125.,W-2.*M,62.)];
        let _: () = msg_send![root,addSubview:field];
    } else {
        for (i, (limit, name)) in limits
            .into_iter()
            .zip([
                l("Giới hạn 5 giờ", "5-hour limit"),
                l("Giới hạn tuần", "Weekly limit"),
            ])
            .enumerate()
        {
            let y = H - 85. - i as f64 * 57.;
            label(root, name, rect(M, y, 130., LINE), true, 13.);
            if let Some(limit) = limit {
                let used = limit.current(at);
                let pct = if remaining { 100. - used } else { used };
                let icon: id = msg_send![class!(NSImageView), new];
                let _: () = msg_send![icon,setImage:gauge_icon(pct,bar,used)];
                let _: () = msg_send![icon,setFrame:rect(160.,y+4.,16.,16.)];
                let _: () = msg_send![root,addSubview:icon];
                let _: () = msg_send![icon, release];
                label(
                    root,
                    ns(&format!("{pct:.0}%")),
                    rect(184., y, 80., LINE),
                    true,
                    14.,
                );
                let date: id = msg_send![class!(NSDate),dateWithTimeIntervalSince1970:limit.reset];
                let date: id = msg_send![class!(NSDateFormatter),localizedStringFromDate:date dateStyle:1usize timeStyle:1usize];
                let fmt = l("Đặt lại ", "Resets ");
                let reset: id = msg_send![fmt,stringByAppendingString:date];
                label(root, reset, rect(M, y - 19., W - 2. * M, LINE), false, 11.);
            } else {
                label(root, ns("—"), rect(160., y, 60., LINE), false, 12.);
            }
        }
    }
    picker(root, M, 0, [l("Vòng", "Ring"), l("Thanh", "Bar")], bar);
    picker(
        root,
        190.,
        1,
        [l("Phần đã dùng", "Used"), l("Phần còn lại", "Remaining")],
        remaining,
    );
    if CODEX.get() {
        if let Some(s) = snapshot {
            let mut parts = Vec::new();
            if let Some(plan) = s.plan {
                parts.push(plan);
            }
            if let Some(at) = s.updated {
                let date: id = msg_send![class!(NSDate),dateWithTimeIntervalSince1970:at];
                let text: id = msg_send![class!(NSDateFormatter),localizedStringFromDate:date dateStyle:1usize timeStyle:1usize];
                let chars: *const std::ffi::c_char = msg_send![text, UTF8String];
                if !chars.is_null() {
                    parts.push(
                        std::ffi::CStr::from_ptr(chars)
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
            label(
                root,
                ns(&parts.join(" · ")),
                rect(M, 42., W - 2. * M, LINE),
                false,
                11.,
            );
        }
        return;
    }
    let cb: id = msg_send![class!(NSButton),checkboxWithTitle:l("Báo khi hạn mức đặt lại","Notify when a limit resets") target:target() action:sel!(noticeReset:)];
    let state: id = msg_send![defaults(),objectForKey:ns(NOTICE)];
    let checked = state == nil || {
        let value: BOOL = msg_send![state, boolValue];
        value == YES
    };
    let _: () = msg_send![cb,setState:checked as isize];
    let _: () = msg_send![cb,setFrame:rect(M,46.,208.,LINE)];
    let _: () = msg_send![root,addSubview:cb];
    let b: id = msg_send![class!(NSButton),buttonWithTitle:l("Chép cấu hình statusLine","Copy statusLine entry") target:target() action:sel!(copyUsageCommand:)];
    let _: () = msg_send![b,setFrame:rect(W-194.,43.,180.,LINE+3.)];
    let _: () = msg_send![root,addSubview:b];
}
pub(crate) unsafe fn show() {
    if WINDOW.get() == nil {
        let w: id = msg_send![class!(NSWindow), alloc];
        let w: id = msg_send![w,initWithContentRect:rect(0.,0.,W,H) styleMask:3usize backing:2usize defer:NO];
        let _: () = msg_send![w,setReleasedWhenClosed:NO];
        let _: () = msg_send![w,setDelegate:target()];
        let _: () = msg_send![w,setTitle:l("Mức dùng","Usage")];
        let _: () = msg_send![w, center];
        WINDOW.set(w);
    }
    if stats::mode() != stats::Mode::Quota {
        stats::refresh();
    } else if CODEX.get() && codex::installed() {
        codex::start();
    } else {
        CODEX.set(false);
    }
    let _: () = msg_send![WINDOW.get(),makeKeyAndOrderFront:nil];
    draw();
}

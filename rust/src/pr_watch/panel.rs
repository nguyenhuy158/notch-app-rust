use super::*;
const W: f64 = 490.;
const H: f64 = 364.;
const PAD: f64 = 18.;
const ROW: f64 = 42.;
const LIST_H: f64 = 156.;
#[derive(Clone, Copy)]
struct Panel {
    window: id,
    toggle: id,
    org: id,
    base: id,
    status: id,
    check: id,
    scroll: id,
}
thread_local! {static UI:Cell<Option<Panel>>=const{Cell::new(None)};}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn put(root: id, v: id, area: NSRect) {
    let _: () = msg_send![v,setFrame:area];
    let _: () = msg_send![root,addSubview:v];
}
unsafe fn label(root: id, value: id, area: NSRect) -> id {
    let f: id = msg_send![class!(NSTextField),labelWithString:value];
    put(root, f, area);
    f
}
unsafe fn button(root: id, value: id, action: Sel, area: NSRect) -> id {
    let b: id = msg_send![class!(NSButton),buttonWithTitle:value target:TARGET.get() action:action];
    put(root, b, area);
    b
}
unsafe fn field(root: id, key: &str, default: &str, area: NSRect) -> id {
    let f: id = msg_send![class!(NSTextField),textFieldWithString:ns(&option(key,default))];
    put(root, f, area);
    let _: () = msg_send![f,setDelegate:TARGET.get()];
    f
}
unsafe fn title() -> id {
    l("Theo dõi nhánh nền PR", "PR base watcher")
}
unsafe fn make() -> Panel {
    let w: id = msg_send![class!(NSWindow), alloc];
    let w: id =
        msg_send![w,initWithContentRect:rect(0.,0.,W,H) styleMask:3usize backing:2usize defer:NO];
    let _: () = msg_send![w,setReleasedWhenClosed:NO];
    let _: () = msg_send![w,setTitle:title()];
    let _: () = msg_send![w, center];
    let root: id = msg_send![w, contentView];
    let toggle: id = msg_send![class!(NSButton),checkboxWithTitle:l("Báo khi PR mở vào nhánh khác","Notify when my PR targets another base") target:TARGET.get() action:sel!(watchToggle:)];
    put(root, toggle, rect(PAD, H - 40., W - 2. * PAD, 22.));
    label(
        root,
        l("Tổ chức GitHub", "GitHub organization"),
        rect(PAD, H - 76., 220., 20.),
    );
    label(
        root,
        l("Nhánh nền đúng", "Expected base branch"),
        rect(250., H - 76., 220., 20.),
    );
    let org = field(root, ORG, "", rect(PAD, H - 105., 210., 24.));
    let base = field(root, BASE, MAIN, rect(250., H - 105., 220., 24.));
    let status = label(root, ns(""), rect(PAD, H - 178., 310., 55.));
    let check = button(
        root,
        l("Kiểm tra ngay", "Check now"),
        sel!(checkWatcher:),
        rect(W - 132., H - 152., 115., 28.),
    );
    let scroll: id = msg_send![class!(NSScrollView), new];
    let _: () = msg_send![scroll,setHasVerticalScroller:YES];
    let _: () = msg_send![scroll,setAutohidesScrollers:YES];
    let _: () = msg_send![scroll,setDrawsBackground:NO];
    put(root, scroll, rect(PAD, PAD, W - 2. * PAD, LIST_H));
    let _: () = msg_send![scroll, release];
    Panel {
        window: w,
        toggle,
        org,
        base,
        status,
        check,
        scroll,
    }
}
pub(super) extern "C" fn show(_: &Object, _: Sel, _: id) {
    unsafe {
        let p = UI.get().unwrap_or_else(|| {
            let p = make();
            UI.set(Some(p));
            p
        });
        refresh();
        let _: () = msg_send![p.window,makeKeyAndOrderFront:nil];
    }
}
pub(super) extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let value: isize = msg_send![sender, state];
        let _: () = msg_send![defaults(),setBool:if value==0{NO}else{YES} forKey:ns(ENABLED)];
        schedule();
        refresh();
        if enabled() {
            after(sel!(checkWatcher:), DEBOUNCE);
        }
    }
}
pub(super) extern "C" fn edit(_: &Object, _: Sel, note: id) {
    unsafe {
        let Some(ui) = UI.get() else { return };
        let f: id = msg_send![note, object];
        let k = if f == ui.org {
            ORG
        } else if f == ui.base {
            BASE
        } else {
            return;
        };
        let v: id = msg_send![f, stringValue];
        let _: () = msg_send![defaults(),setObject:v forKey:ns(k)];
        schedule();
        cancel(sel!(checkWatcher:));
        if enabled() {
            after(sel!(checkWatcher:), DEBOUNCE);
        }
        refresh();
    }
}
unsafe fn selected(sender: id) -> Option<Pr> {
    let i: isize = msg_send![sender, tag];
    STATE.with_borrow(|s| s.report.wrong.get(usize::try_from(i).ok()?).cloned())
}
pub(super) extern "C" fn open(_: &Object, _: Sel, sender: id) {
    unsafe {
        if let Some(p) = selected(sender) {
            open_url(&p.url);
        }
    }
}
pub(super) extern "C" fn retarget(_: &Object, _: Sel, sender: id) {
    unsafe {
        if let Some(p) = selected(sender) {
            move_pr(p)
        }
    }
}
pub(super) unsafe fn refresh() {
    let Some(p) = UI.get() else { return };
    let active = enabled();
    let on = if active { YES } else { NO };
    let _: () = msg_send![p.toggle,setState:if active{1isize}else{0isize}];
    for f in [p.org, p.base] {
        let _: () = msg_send![f,setEnabled:on];
    }
    STATE.with_borrow(|s| {
        let base = option(BASE, MAIN);
        let message = status(s, active, &base);
        let _: () = msg_send![p.status,setStringValue:ns(&message)];
        let can_check =
            active && !s.checking && !option(ORG, "").trim().is_empty() && !base.trim().is_empty();
        let _: () = msg_send![p.check,setEnabled:if can_check{YES}else{NO}];
        let height = (s.report.wrong.len() as f64 * ROW).max(LIST_H);
        let list: id = msg_send![class!(NSView), alloc];
        let list: id = msg_send![list,initWithFrame:rect(0.,0.,W-2.*PAD-15.,height)];
        for (i, pr) in s.report.wrong.iter().enumerate() {
            let y = height - (i + 1) as f64 * ROW;
            let name = format!("{} #{} · {}", pr.repository.name, pr.number, pr.base);
            let link = button(
                list,
                ns(&name),
                sel!(openWatcherPR:),
                rect(0., y + 18., 270., 23.),
            );
            let _: () = msg_send![link,setBordered:NO];
            let _: () = msg_send![link,setAlignment:0isize];
            let _: () = msg_send![link,setTag:i as isize];
            label(list, ns(&pr.title), rect(4., y, 265., 18.));
            let b = button(
                list,
                l(&format!("Đổi sang {base}"), &format!("Move to {base}")),
                sel!(moveWatcherPR:),
                rect(274., y + 6., 154., 28.),
            );
            let _: () = msg_send![b,setTag:i as isize];
            let _: () = msg_send![b,setEnabled:if s.moving.contains(&pr.key()){NO}else{YES}];
        }
        let _: () = msg_send![p.scroll,setDocumentView:list];
        let _: () = msg_send![list, release];
    });
}
unsafe fn status(s: &State, active: bool, base: &str) -> String {
    if !active {
        return language("Đã tắt theo dõi.", "Monitoring is off.");
    }
    if s.checking {
        return language("Đang hỏi GitHub…", "Checking GitHub…");
    }
    if let Some(e) = &s.problem {
        return e.clone();
    }
    if !s.checked {
        return language("Chưa kiểm tra lần nào.", "Not checked yet.");
    }
    match s.report.wrong.len() {
        0 => language(
            &format!("{} PR đang mở, tất cả vào {base}.", s.report.open),
            &format!("Open PRs: {}. All on {base}.", s.report.open),
        ),
        1 => language("1 PR vào nhầm nhánh.", "1 PR on the wrong base."),
        n => language(
            &format!("{n} PR vào nhầm nhánh."),
            &format!("{n} PRs on the wrong base."),
        ),
    }
}

pub(super) unsafe fn open_url(url: &str) {
    let u: id = msg_send![class!(NSURL),URLWithString:ns(url)];
    if u != nil {
        let w: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: BOOL = msg_send![w,openURL:u];
    }
}

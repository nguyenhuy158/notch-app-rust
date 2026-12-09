use super::*;
use objc::runtime::Object;
use std::sync::Mutex;
const WIDTH: f64 = 580.;
const SIDE: f64 = 176.;
const DETAIL: f64 = 188.;
const LINE: f64 = 23.;
const ADD: isize = 1;
const EDIT: isize = 2;
const SAVE: isize = 3;
const CANCEL: isize = 4;
const REMOVE: isize = 5;
const EDITOR: isize = 6;
const TERM: isize = 7;
const LINK: isize = 8;
const TASK: isize = 9;

const ROW_BASE: isize = 100;
const DESTINATIONS: [isize; 4] = [EDITOR, TERM, LINK, TASK];
thread_local! {static DEST:Cell<isize>=const{Cell::new(EDITOR)};}
const NAME: isize = 10;
const WEB: isize = 11;
const NOTE: isize = 12;
const TASK_URL: isize = 13;
const PICKER: isize = 14;
thread_local! {static PANEL:Cell<id>=const{Cell::new(nil)};static SEARCH:Cell<id>=const{Cell::new(nil)};static BODY:Cell<id>=const{Cell::new(nil)};static TARGET:Cell<id>=const{Cell::new(nil)};static SHOW:Cell<bool>=const{Cell::new(false)};}
thread_local! {static DRAFT:RefCell<Option<Project>>=const{RefCell::new(None)};}
static LAUNCHED: Mutex<Option<(String, bool)>> = Mutex::new(None);
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn put(parent: id, v: id, r: NSRect) {
    let _: () = msg_send![v,setFrame:r];
    let _: () = msg_send![parent,addSubview:v];
}
unsafe fn target() -> id {
    if TARGET.get() == nil {
        let mut c = ClassDecl::new("RoostProjectsController", class!(NSObject)).unwrap();
        for (sel, method) in [
            (sel!(projectAct:), act as extern "C" fn(&Object, Sel, id)),
            (sel!(controlTextDidChange:), typed),
            (sel!(finishProjectLaunch:), completed),
        ] {
            c.add_method(sel, method);
        }
        c.add_method(
            sel!(control:textView:doCommandBySelector:),
            key_command as extern "C" fn(&Object, Sel, id, id, Sel) -> BOOL,
        );
        TARGET.set(msg_send![c.register(), new]);
    }
    TARGET.get()
}
pub fn opened() -> bool {
    SHOW.get()
}
pub unsafe fn install(parent: id) {
    let p: id = msg_send![class!(NSView), new];
    put(parent, p, rect(20., 0., WIDTH, 150.));
    let _: () = msg_send![p,setHidden:YES];
    PANEL.set(p);
    let search: id = msg_send![class!(NSSearchField), new];
    let _: () = msg_send![search,setDelegate:target()];
    put(p, search, rect(0., 117., SIDE - 32., LINE));
    SEARCH.set(search);
    let body: id = msg_send![class!(NSView), new];
    put(p, body, rect(0., 0., WIDTH, 115.));
    BODY.set(body);
    let _: () = msg_send![body, release];
    let _: () = msg_send![search, release];
    let _: () = msg_send![p, release];
}
pub unsafe fn layout(height: f64) {
    if PANEL.get() != nil {
        let _: () = msg_send![PANEL.get(),setFrame:rect(20.,0.,WIDTH,height)];
        let _: () = msg_send![PANEL.get(),setHidden:if opened(){NO}else{YES}];
    }
}
pub unsafe fn toggle() {
    if opened() {
        close();
        crate::tabs::live_changed(true)
    } else {
        present()
    }
}
pub unsafe fn present() {
    if PANEL.get() == nil {
        return;
    }
    if crate::tabs::is_collapsed() {
        if let Some((v, _)) = crate::WING.get() {
            crate::resize(&*v, true);
        }
    }
    crate::live::close();
    crate::chirp::close();
    SHOW.set(true);
    crate::tabs::live_changed(false);
    draw();
    let w: id = msg_send![PANEL.get(), window];
    if w != nil {
        let _: () = msg_send![w, makeKeyWindow];
        let first = if STATE.with_borrow(|s| s.draft) {
            control(NAME)
        } else {
            SEARCH.get()
        };
        let _: BOOL = msg_send![w,makeFirstResponder:first];
    }
}
pub unsafe fn close() {
    if !SHOW.replace(false) {
        return;
    }
    stash_draft();
    let _: () = msg_send![PANEL.get(),setHidden:YES];
    if !STATE.with_borrow(|s| s.draft) {
        STATE.with_borrow_mut(|s| {
            s.query.clear();
            s.message.clear();
        });
        let _: () = msg_send![SEARCH.get(),setStringValue:ns("")];
    }
}
unsafe fn button(parent: id, name: id, tag: isize, frame: NSRect) -> id {
    let b: id =
        msg_send![class!(NSButton),buttonWithTitle:name target:target() action:sel!(projectAct:)];
    let _: () = msg_send![b,setTag:tag];
    if DEST.get() == tag && DESTINATIONS.contains(&tag) {
        let c: id = msg_send![class!(NSColor), controlAccentColor];
        let _: () = msg_send![b,setBezelColor:c];
    }
    let key = match tag {
        EDIT => "e",
        EDITOR => "1",
        TERM => "2",
        LINK => "3",
        TASK => "4",
        _ => "",
    };
    if !key.is_empty() {
        let _: () = msg_send![b,setKeyEquivalent:ns(key)];
    }
    put(parent, b, frame);
    b
}
unsafe fn label(parent: id, name: id, frame: NSRect, bold: bool) {
    let v: id = msg_send![class!(NSTextField),labelWithString:name];
    let f: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:14f64]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:11f64]
    };
    crate::theme::set_font(v, f);
    let color: id = msg_send![class!(NSColor),colorWithWhite:if bold{1f64}else{0.78f64} alpha:1f64];
    let _: () = msg_send![v,setTextColor:color];
    let cell: id = msg_send![v, cell];
    let _: () = msg_send![cell,setLineBreakMode:4isize];
    put(parent, v, frame)
}
unsafe fn field(name: id, value: &str, tag: isize, frame: NSRect) {
    let v: id = msg_send![class!(NSTextField), new];
    let _: () = msg_send![v,setStringValue:ns(value)];
    let _: () = msg_send![v,setPlaceholderString:name];
    let _: () = msg_send![v,setAccessibilityLabel:name];
    let _: () = msg_send![v,setTag:tag];
    let _: () = msg_send![v,setDelegate:target()];
    put(BODY.get(), v, frame);
    let _: () = msg_send![v, release];
}
unsafe fn control(tag: isize) -> id {
    msg_send![BODY.get(),viewWithTag:tag]
}
unsafe fn stash_draft() {
    if !STATE.with_borrow(|s| s.draft) || BODY.get() == nil || control(NAME) == nil {
        return;
    }
    if let Some(mut draft) = selected() {
        draft.name = value(NAME);
        draft.link = Some(value(WEB));
        draft.task = Some(value(NOTE));
        draft.task_link = Some(value(TASK_URL));
        let item: id = msg_send![control(PICKER), selectedItem];
        let represented: id = msg_send![item, representedObject];
        draft.editor_id = model::optional(&text(represented));
        DRAFT.replace(Some(draft));
    }
}
unsafe fn value(tag: isize) -> String {
    let v = control(tag);
    let s: id = msg_send![v, stringValue];
    text(s)
}
fn message(vi: &str, en: &str) {
    unsafe {
        STATE.with_borrow_mut(|s| s.message = text(l(vi, en)));
        draw_message();
    }
}
unsafe fn draw_message() {
    let body = BODY.get();
    let m = STATE.with_borrow(|s| s.message.clone());
    const MSG: isize = 99;
    let last: id = msg_send![body,viewWithTag:MSG];
    if last != nil {
        let _: () = msg_send![last, removeFromSuperview];
    }
    if !m.is_empty() {
        let v: id = msg_send![class!(NSTextField),labelWithString:ns(&m)];
        let _: () = msg_send![v,setTag:MSG];
        let clr: id = msg_send![class!(NSColor), systemOrangeColor];
        let _: () = msg_send![v,setTextColor:clr];
        let f: id = msg_send![class!(NSFont),systemFontOfSize:10f64];
        let _: () = msg_send![v,setFont:f];
        put(body, v, rect(DETAIL, 0., WIDTH - DETAIL, 15.));
    }
}
unsafe fn rows() -> Vec<(usize, Project)> {
    STATE.with_borrow(|s| {
        s.projects
            .iter()
            .enumerate()
            .filter(|(_, p)| model::matches(p, &path(url(&p.folder)), &s.query))
            .map(|(i, p)| (i, p.clone()))
            .collect()
    })
}
unsafe fn clear(v: id) {
    let a: id = msg_send![v, subviews];
    let n: usize = msg_send![a, count];
    for i in (0..n).rev() {
        let child: id = msg_send![a,objectAtIndex:i];
        let _: () = msg_send![child, removeFromSuperview];
    }
}
pub unsafe fn draw() {
    if !opened() {
        return;
    }
    let p = PANEL.get();
    let b = BODY.get();
    stash_draft();
    clear(b);
    let extras: id = msg_send![p, subviews];
    let total: usize = msg_send![extras, count];
    for i in (0..total).rev() {
        let v: id = msg_send![extras,objectAtIndex:i];
        if v != SEARCH.get() && v != b {
            let _: () = msg_send![v, removeFromSuperview];
        }
    }
    let draft = STATE.with_borrow(|s| s.draft);
    let search = SEARCH.get();
    let query = STATE.with_borrow(|s| s.query.clone());
    let shown: id = msg_send![search, stringValue];
    if text(shown) != query {
        let _: () = msg_send![search,setStringValue:ns(&query)];
    }
    let _: () = msg_send![search,setPlaceholderString:l("Tìm dự án","Find a project")];
    let _: () = msg_send![search,setEnabled:if draft{NO}else{YES}];
    let plus = button(p, ns("+"), ADD, rect(SIDE - 30., 117., 30., LINE));
    let _: () = msg_send![plus,setEnabled:if draft{NO}else{YES}];
    let _: () = msg_send![plus,setAccessibilityLabel:l("Thêm thư mục","Add folders")];
    let rows = rows();
    let sc: id = msg_send![class!(NSScrollView), new];
    let _: () = msg_send![sc,setDrawsBackground:NO];
    let _: () = msg_send![sc,setHasVerticalScroller:YES];
    let h = (rows.len() as f64 * LINE).max(88.);
    let list: id = msg_send![class!(NSView), new];
    let _: () = msg_send![list,setFrame:rect(0.,0.,SIDE-12.,h)];
    let selected = selected();
    for (row, (index, entry)) in rows.iter().enumerate() {
        let btn = button(
            list,
            ns(&entry.name),
            ROW_BASE + *index as isize,
            rect(0., h - (row + 1) as f64 * LINE, SIDE - 12., LINE),
        );
        let _: () = msg_send![btn,setEnabled:if draft{NO}else{YES}];
        let _: () = msg_send![btn,setToolTip:ns(&path(url(&entry.folder)))];
        let is = selected.as_ref().is_some_and(|s| s.id == entry.id);
        let _: () = msg_send![btn,setAccessibilitySelected:if is{YES}else{NO}];
        if is {
            let c: id = msg_send![class!(NSColor), controlAccentColor];
            let _: () = msg_send![btn,setBezelColor:c];
        }
    }
    let _: () = msg_send![sc,setDocumentView:list];
    put(b, sc, rect(0., 12., SIDE, 101.));
    let clip: id = msg_send![sc, contentView];
    let selected_y = rows
        .iter()
        .position(|(_, p)| selected.as_ref().is_some_and(|s| s.id == p.id))
        .unwrap_or_default() as f64
        * LINE;
    let _: () = msg_send![clip,scrollToPoint:NSPoint::new(0.,(h-101.-selected_y).max(0.))];
    let _: () = msg_send![sc,reflectScrolledClipView:clip];
    let _: () = msg_send![list, release];
    let _: () = msg_send![sc, release];
    label(
        b,
        if draft {
            l("Tab Đổi ô · ↩ Lưu", "Tab Field · ↩ Save")
        } else {
            l(
                "↑↓ Chọn · Tab · ↩ Mở",
                "↑↓ Select · Tab · ↩ Open",
            )
        },
        rect(0., 3., SIDE, 15.),
        false,
    );
    let Some(mut s) = selected.filter(|p| rows.iter().any(|(_, r)| r.id == p.id)) else {
        label(
            p,
            l("Bàn làm việc", "Project workspaces"),
            rect(DETAIL, 117., 300., LINE),
            true,
        );
        label(
            b,
            if rows.is_empty() && STATE.with_borrow(|st| st.projects.is_empty()) {
                l(
                    "Kéo thư mục lên notch hoặc bấm +.",
                    "Drop a folder onto the notch or click +.",
                )
            } else {
                l("Không thấy dự án phù hợp.", "No matching projects.")
            },
            rect(DETAIL, 55., WIDTH - DETAIL, LINE),
            false,
        );
        return;
    };
    if draft {
        if let Some(copy) = DRAFT
            .with_borrow(Clone::clone)
            .filter(|copy| copy.id == s.id)
        {
            s = copy;
        }
        label(
            p,
            l("Sửa dự án", "Edit workspace"),
            rect(DETAIL, 117., 160., LINE),
            true,
        );
        button(
            p,
            l("Hủy", "Cancel"),
            CANCEL,
            rect(WIDTH - 139., 117., 65., LINE),
        );
        button(
            p,
            l("Lưu", "Save"),
            SAVE,
            rect(WIDTH - 72., 117., 72., LINE),
        );
        field(
            l("Tên dự án", "Project name"),
            &s.name,
            NAME,
            rect(DETAIL, 85., 186., LINE),
        );
        let picker: id = msg_send![class!(NSPopUpButton), new];
        let _: () = msg_send![picker,addItemWithTitle:l("Chọn editor","Choose editor")];
        for (identifier, title) in EDITORS {
            if app(identifier) != nil || s.editor_id.as_deref() == Some(identifier) {
                let _: () = msg_send![picker,addItemWithTitle:ns(title)];
                let item: id = msg_send![picker, lastItem];
                let _: () = msg_send![item,setRepresentedObject:ns(identifier)];
                if s.editor_id.as_deref() == Some(identifier) {
                    let _: () = msg_send![picker,selectItem:item];
                }
            }
        }
        let _: () = msg_send![picker,setTag:PICKER];
        put(
            b,
            picker,
            rect(DETAIL + 188., 85., WIDTH - DETAIL - 188., LINE),
        );
        let _: () = msg_send![picker, release];
        field(
            l("Link dự án", "Project link"),
            s.link.as_deref().unwrap_or_default(),
            WEB,
            rect(DETAIL, 61., WIDTH - DETAIL, LINE),
        );
        field(
            l("Việc đang làm", "Current task"),
            s.task.as_deref().unwrap_or_default(),
            NOTE,
            rect(DETAIL, 37., WIDTH - DETAIL, LINE),
        );
        field(
            l("Link công việc", "Task link"),
            s.task_link.as_deref().unwrap_or_default(),
            TASK_URL,
            rect(DETAIL, 13., WIDTH - DETAIL, LINE),
        );
    } else {
        label(
            p,
            ns(&s.name),
            rect(DETAIL, 117., WIDTH - DETAIL - 110., LINE),
            true,
        );
        button(
            p,
            l("Sửa", "Edit"),
            EDIT,
            rect(WIDTH - 110., 117., 54., LINE),
        );
        let rm = button(p, ns("−"), REMOVE, rect(WIDTH - 54., 117., 50., LINE));
        let _: () =
            msg_send![rm,setAccessibilityLabel:l("Gỡ khỏi bàn làm việc","Remove from workspaces")];
        label(
            b,
            ns(&path(folder(&s))),
            rect(DETAIL, 92., WIDTH - DETAIL, LINE),
            false,
        );
        for (i, (tag, title)) in [
            (EDITOR, ns("Editor")),
            (TERM, ns("Terminal")),
            (LINK, l("Link dự án", "Project link")),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                b,
                title,
                tag,
                rect(DETAIL + i as f64 * 115., 65., 110., LINE),
            );
        }
        label(
            b,
            l("Đang làm", "In progress"),
            rect(DETAIL, 39., 105., LINE),
            true,
        );
        label(
            b,
            ns(s.task.as_deref().or(s.task_link.as_deref()).unwrap_or("—")),
            rect(DETAIL, 16., WIDTH - DETAIL - 63., LINE),
            false,
        );
        if s.task_link.is_some() {
            button(b, l("Mở", "Open"), TASK, rect(WIDTH - 60., 18., 60., LINE));
        }
    }
    draw_message();
}
fn choose(index: usize) {
    DEST.set(EDITOR);
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s.projects.get(index) {
            s.selected = Some(p.id.clone());
            s.draft = false;
            s.message.clear();
        }
    });
    unsafe { draw() }
}
unsafe fn edit(tag: isize) {
    DRAFT.replace(None);
    STATE.with_borrow_mut(|s| {
        s.draft = true;
        s.message.clear();
    });
    draw();
    let w: id = msg_send![PANEL.get(), window];
    if w != nil {
        let _: BOOL = msg_send![w,makeFirstResponder:control(tag)];
    }
}
unsafe fn save() {
    let name = value(NAME);
    let Some(name) = model::optional(&name) else {
        message("Nhập tên dự án.", "Enter a project name.");
        return;
    };
    let web = value(WEB);
    let task_url = value(TASK_URL);
    if !valid_link(web.trim()) || !valid_link(task_url.trim()) {
        message(
            "Dùng link http:// hoặc https://.",
            "Use a valid http:// or https:// link.",
        );
        return;
    }
    let note = value(NOTE);
    let item: id = msg_send![control(PICKER), selectedItem];
    let editor: id = msg_send![item, representedObject];
    let edit = model::optional(&text(editor));
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s
            .projects
            .iter_mut()
            .find(|p| Some(&p.id) == s.selected.as_ref())
        {
            p.name = name;
            p.link = model::optional(&web);
            p.task = model::optional(&note);
            p.task_link = model::optional(&task_url);
            p.editor_id = edit;
        }
        s.draft = false;
        s.query.clear();
        s.message.clear();
        persist(s);
    });
    let _: () = msg_send![SEARCH.get(),setStringValue:ns("")];
    draw()
}
unsafe fn finish(key: String, ok: bool) {
    if !ok {
        message("Không mở được mục này.", "Couldn't open this item.");
        return;
    }
    STATE.with_borrow_mut(|s| {
        model::promote(&mut s.projects, &key);
        persist(s);
    });
    if opened() && STATE.with_borrow(|s| s.selected.as_ref() == Some(&key) && !s.draft) {
        close();
        crate::tabs::live_changed(true);
    }
}
extern "C" fn completed(_: &Object, _: Sel, _: id) {
    unsafe {
        STATE.with_borrow_mut(|s| s.launching = false);
        if let Some((key, ok)) = LAUNCHED.lock().unwrap().take() {
            finish(key, ok)
        }
    }
}
unsafe fn launch(tag: isize) {
    let Some(p) = selected() else { return };
    if STATE.with_borrow(|s| s.launching) {
        return;
    }
    if tag == LINK || tag == TASK {
        let link = if tag == LINK {
            p.link.as_ref()
        } else {
            p.task_link.as_ref()
        };
        if let Some(v) = link {
            if !valid_link(v) {
                message("Link không hợp lệ.", "Invalid link.");
                return;
            }
            let ok: BOOL = msg_send![workspace(),openURL:url(v)];
            finish(p.id, ok == YES)
        } else {
            edit(if tag == LINK { WEB } else { TASK_URL })
        }
        return;
    }
    let u = folder(&p);
    if !valid_folder(u) {
        message(
            "Không tìm thấy thư mục dự án.",
            "Project folder is unavailable.",
        );
        return;
    }
    let editor = if tag == TERM {
        Some(TERMINAL)
    } else {
        p.editor_id.as_deref()
    };
    let application = editor.map(|i| app(i)).unwrap_or(nil);
    if application == nil {
        edit(NAME);
        message("Chọn editor đã cài.", "Choose an installed editor.");
        return;
    };
    let path = path(u);
    let application = super::path(application);
    let target = target() as usize;
    STATE.with_borrow_mut(|s| {
        s.launching = true;
        if let Some(row) = s.projects.iter_mut().find(|r| r.id == p.id) {
            let current = uri(u);
            if row.folder != current {
                row.folder = current;
                row.bookmark = bookmark(u);
                persist(s);
            }
        }
    });
    std::thread::spawn(move || {
        let succeeded = std::process::Command::new(OPEN)
            .arg("-a")
            .arg(application)
            .arg(path)
            .status()
            .is_ok_and(|v| v.success());
        *LAUNCHED.lock().unwrap() = Some((p.id, succeeded));
        let pool: id = msg_send![class!(NSAutoreleasePool), new];
        let _: () = msg_send![target as id,performSelectorOnMainThread:sel!(finishProjectLaunch:) withObject:nil waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    });
}
extern "C" fn act(_: &Object, _: Sel, b: id) {
    unsafe {
        let tag: isize = msg_send![b, tag];
        match tag {
            ADD => {
                let picker: id = msg_send![class!(NSOpenPanel), openPanel];
                let _: () = msg_send![picker,setCanChooseDirectories:YES];
                let _: () = msg_send![picker,setCanChooseFiles:NO];
                let _: () = msg_send![picker,setAllowsMultipleSelection:YES];
                let response: isize = msg_send![picker, runModal];
                if response == 1 {
                    let chosen: id = msg_send![picker, URLs];
                    add_folders(chosen);
                }
            }
            EDIT => edit(NAME),
            SAVE => save(),
            CANCEL => {
                STATE.with_borrow_mut(|s| {
                    s.draft = false;
                    s.message.clear();
                });
                draw();
            }
            REMOVE => {
                STATE.with_borrow_mut(|s| {
                    s.projects.retain(|p| Some(&p.id) != s.selected.as_ref());
                    s.selected = s.projects.first().map(|p| p.id.clone());
                    s.message.clear();
                    persist(s);
                });
                draw();
            }
            EDITOR | TERM | LINK | TASK => launch(tag),
            n if n >= ROW_BASE => choose((n - ROW_BASE) as usize),
            _ => {}
        }
    }
}
extern "C" fn typed(_: &Object, _: Sel, notification: id) {
    unsafe {
        let v: id = msg_send![notification, object];
        if v != SEARCH.get() {
            return;
        }
        let t: id = msg_send![v, stringValue];
        STATE.with_borrow_mut(|s| s.query = text(t));
        let filtered = rows();
        STATE.with_borrow_mut(|s| {
            if !filtered
                .iter()
                .any(|(_, p)| Some(&p.id) == s.selected.as_ref())
            {
                s.selected = filtered.first().map(|(_, p)| p.id.clone());
            }
        });
        draw()
    }
}
extern "C" fn key_command(_: &Object, _: Sel, field: id, _: id, cmd: Sel) -> BOOL {
    unsafe {
        if cmd == sel!(cancelOperation:) {
            if STATE.with_borrow(|s| s.draft) {
                STATE.with_borrow_mut(|s| s.draft = false);
                draw()
            } else {
                toggle()
            }
            return YES;
        }
        if field == SEARCH.get() {
            let list = rows();
            if list.is_empty() {
                return NO;
            }
            if cmd == sel!(moveDown:) || cmd == sel!(moveUp:) {
                let ix = list
                    .iter()
                    .position(|(_, p)| STATE.with_borrow(|s| Some(&p.id) == s.selected.as_ref()))
                    .unwrap_or_default();
                let ix = if cmd == sel!(moveDown:) {
                    (ix + 1).min(list.len() - 1)
                } else {
                    ix.saturating_sub(1)
                };
                choose(list[ix].0);
                return YES;
            }
            if cmd == sel!(insertTab:) || cmd == sel!(insertBacktab:) {
                let available = if selected().is_some_and(|p| p.task_link.is_some()) {
                    &DESTINATIONS[..]
                } else {
                    &DESTINATIONS[..3]
                };
                let i = available
                    .iter()
                    .position(|t| *t == DEST.get())
                    .unwrap_or_default();
                let next = if cmd == sel!(insertBacktab:) {
                    (i + available.len() - 1) % available.len()
                } else {
                    (i + 1) % available.len()
                };
                DEST.set(available[next]);
                draw();
                return YES;
            }
            if cmd == sel!(insertNewline:) {
                launch(DEST.get());
                return YES;
            }
        } else if cmd == sel!(insertTab:) || cmd == sel!(insertBacktab:) {
            let fields = [NAME, WEB, NOTE, TASK_URL];
            let current: isize = msg_send![field, tag];
            let i = fields
                .iter()
                .position(|t| *t == current)
                .unwrap_or_default();
            let ix = if cmd == sel!(insertBacktab:) {
                (i + fields.len() - 1) % fields.len()
            } else {
                (i + 1) % fields.len()
            };
            let w: id = msg_send![PANEL.get(), window];
            let _: BOOL = msg_send![w,makeFirstResponder:control(fields[ix])];
            return YES;
        } else if cmd == sel!(insertNewline:) {
            save();
            return YES;
        }
        NO
    }
}

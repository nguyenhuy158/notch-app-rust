mod ipc;
#[path = "../../shared/push.rs"]
mod request;
use crate::{display, focus, language, tabs};
use cocoa::base::{id, nil, BOOL, YES};
use cocoa::foundation::{NSRect, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use request::{Card, Request};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

const KEY: &str = "alerts.push";
const CLASS: &str = "NotchScriptPush";
const DELAY: f64 = 0.4;
const HELP:&str="notch push TITLE [--body TEXT] [--id ID] [--progress 0-100] [--icon SYMBOL] [--tone red|green|yellow|blue] [--duration SECONDS] [--urgent] [--open URL]\nnotch push --clear --id ID";
const COMPLETE: f64 = 100.;
const DEFAULT_ICON: &str = "bell.fill";
const WORK_ICON: &str = "arrow.triangle.2.circlepath";
const DONE_ICON: &str = "checkmark.circle.fill";

thread_local! {
    static OWNER:Cell<id>=const{Cell::new(nil)};
    static CARDS:RefCell<Cards>=const{RefCell::new(Cards{current:None,pending:VecDeque::new()})};
    static PAINTING:Cell<bool>=const{Cell::new(false)};
    static SCHEDULED:Cell<bool>=const{Cell::new(false)};
}
struct Cards {
    current: Option<Card>,
    pending: VecDeque<Card>,
}
impl Cards {
    fn submit(&mut self, card: Card) -> bool {
        if let Some(key) = card.id.as_ref() {
            self.pending.retain(|x| x.id.as_ref() != Some(key))
        }
        if let Some(active) = self.current.as_ref() {
            if card.id.is_some() && active.id == card.id {
                self.current = Some(card);
                return true;
            }
            if card.urgent && !active.urgent {
                self.pending.push_front(self.current.replace(card).unwrap());
                return true;
            }
        }
        if card.urgent {
            let i = self
                .pending
                .iter()
                .position(|v| !v.urgent)
                .unwrap_or(self.pending.len());
            self.pending.insert(i, card)
        } else {
            self.pending.push_back(card)
        }
        false
    }
}
unsafe fn ns(v: &str) -> id {
    let s = NSString::alloc(nil).init_str(v);
    msg_send![s, autorelease]
}
pub fn cli() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("push") {
        return;
    }
    let args = args.collect::<Vec<_>>();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        std::process::exit(0)
    }
    if let Err(err) = ipc::send(&args) {
        eprintln!("{err}");
        std::process::exit(1)
    }
    std::process::exit(0);
}
unsafe fn enabled() -> bool {
    let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let v: id = msg_send![d,objectForKey:ns(KEY)];
    v == nil || {
        let state: BOOL = msg_send![v, boolValue];
        state == YES
    }
}
unsafe fn queue_next() {
    if OWNER.get() != nil
        && CARDS.with_borrow(|q| !q.pending.is_empty() && q.current.is_none())
        && !SCHEDULED.replace(true)
    {
        let _: () =
            msg_send![OWNER.get(),performSelector:sel!(nextPush:) withObject:nil afterDelay:DELAY];
    }
}
pub fn owner(target: id) -> bool {
    target != nil && target == OWNER.get()
}
pub unsafe fn closed(target: id) {
    if OWNER.get() == nil || PAINTING.get() {
        return;
    }
    if owner(target) {
        CARDS.with_borrow_mut(|q| q.current = None)
    }
    queue_next()
}
unsafe fn render() {
    PAINTING.set(true);
    CARDS.with_borrow(|queue| {
        let Some(card) = queue.current.as_ref() else { return };
        let fallback = match card.progress {
            Some(COMPLETE) => DONE_ICON,
            Some(_) => WORK_ICON,
            None => DEFAULT_ICON,
        };
        let symbol = card.icon.as_deref().filter(|name| {
            let image: id = msg_send![class!(NSImage), imageWithSystemSymbolName:ns(name) accessibilityDescription:nil];
            image != nil
        }).unwrap_or(fallback);
        let tint: id = match card.tone.as_str() {
            "red" => msg_send![class!(NSColor), systemRedColor],
            "green" => msg_send![class!(NSColor), systemGreenColor],
            "yellow" => msg_send![class!(NSColor), systemYellowColor],
            _ => msg_send![class!(NSColor), systemBlueColor],
        };
        let title = card.progress.map_or_else(|| card.title.clone(), |p|format!("{}  {p:.0}%",card.title));
        focus::show_alert(ns(&title), ns(&card.body), symbol, OWNER.get(), sel!(openPush:), card.duration.as_secs_f64());
        focus::style_push(tint,card.progress.map(|p|p/COMPLETE));
    });
    PAINTING.set(false);
}
unsafe fn next() {
    if !tabs::is_collapsed() || focus::alert_visible() {
        return;
    }
    let show = CARDS.with_borrow_mut(|q| {
        let screen = display::target();
        let full = screen != nil && display::minimal::covered(screen);
        if q.current.is_none() && q.pending.front().is_some_and(|c| c.urgent || !full) {
            q.current = q.pending.pop_front();
            true
        } else {
            false
        }
    });
    if show {
        render()
    }
}
pub unsafe fn panel_changed(expanded: bool) {
    if OWNER.get() == nil {
        return;
    }
    if expanded {
        focus::clear_alert_for(OWNER.get())
    } else {
        queue_next()
    }
}
extern "C" fn next_action(_: &Object, _: Sel, _: id) {
    unsafe {
        SCHEDULED.set(false);
        next()
    }
}
extern "C" fn open(_: &Object, _: Sel, _: id) {
    unsafe {
        let open = CARDS.with_borrow_mut(|q| q.current.take().and_then(|c| c.open));
        if let Some(s) = open {
            let url: id = msg_send![class!(NSURL),URLWithString:ns(&s)];
            let scheme: id = msg_send![url, scheme];
            if scheme != nil {
                let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
                let _: BOOL = msg_send![ws,openURL:url];
            }
        }
        queue_next()
    }
}
pub(crate) fn send(action: &str, json: &str) -> Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let bytes =
        serde_json::to_vec(&serde_json::json!({action:value})).map_err(|e| e.to_string())?;
    ipc::transmit(&bytes)
}
fn valid(bytes: &[u8]) -> bool {
    if let Ok(args) = serde_json::from_slice::<Vec<String>>(bytes) {
        return request::parse(&args).is_ok();
    }
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .is_some_and(|msg| {
            matches!(
                msg["live"]["action"].as_str(),
                Some("start" | "update" | "clear" | "end")
            )
        })
}
extern "C" fn receive(_: &Object, _: Sel, text: id) {
    unsafe {
        let c: *const std::ffi::c_char = msg_send![text, UTF8String];
        let bytes = std::ffi::CStr::from_ptr(c).to_bytes();
        if let Ok(args) = serde_json::from_slice::<Vec<String>>(bytes) {
            if enabled() {
                script_card(&args)
            }
        } else if let Ok(msg) = serde_json::from_slice::<serde_json::Value>(bytes) {
            crate::live::handle(msg["live"].clone())
        }
    }
}
pub(crate) unsafe fn script_card(args: &[String]) {
    match request::parse(args) {
        Ok(Request::Clear(key)) => {
            let active = CARDS.with_borrow_mut(|q| {
                q.pending.retain(|v| v.id.as_ref() != Some(&key));
                q.current
                    .as_ref()
                    .is_some_and(|v| v.id.as_ref() == Some(&key))
            });
            if active {
                focus::clear_alert_for(OWNER.get())
            }
        }
        Ok(Request::Show(card)) => {
            if CARDS.with_borrow_mut(|q| q.submit(card)) {
                render()
            } else {
                next()
            }
        }
        Err(_) => (),
    }
}
extern "C" fn toggle(_: &Object, _: Sel, sender: id) {
    unsafe {
        let state: isize = msg_send![sender, state];
        let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![d,setBool:state!=0 forKey:ns(KEY)];
        if state == 0 {
            CARDS.with_borrow_mut(|q| q.pending.clear());
            focus::clear_alert_for(OWNER.get())
        }
    }
}
pub unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:language::localized("Thông báo từ lệnh notch push","Alerts from notch push") target:OWNER.get() action:sel!(togglePush:)];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![root,addSubview:b];
}
pub unsafe fn start() {
    let ty = Class::get(CLASS).unwrap_or_else(|| {
        let mut c = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        for (selector, method) in [
            (
                sel!(receivePush:),
                receive as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(nextPush:), next_action),
            (sel!(openPush:), open),
            (sel!(togglePush:), toggle),
        ] {
            c.add_method(selector, method)
        }
        c.register()
    });
    let target: id = msg_send![ty, new];
    OWNER.set(target);
    ipc::start(target as usize);
}

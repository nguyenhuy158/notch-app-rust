#[path = "../../shared/live/cli.rs"]
pub(crate) mod command;
#[path = "../../shared/live.rs"]
mod model;
mod panel;
use crate::{language, push, tabs, wings};
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::time::{SystemTime, UNIX_EPOCH};

const KEY: &str = "alerts.live";
const BEACON: &str = "dot.radiowaves.left.and.right";
const MINUTE: f64 = 60.;
const CLOCK_LINE: f64 = 18.;
const TICK_FLOOR: f64 = 0.05;
const CHECKBOX_TITLE: (&str, &str) = ("Hoạt động trực tiếp", "Live activities");
thread_local! {
    static MODEL:RefCell<model::Activities>=RefCell::new(model::Activities::default());
    static TARGET:Cell<id>=const{Cell::new(nil)};
    static TIMER:Cell<id>=const{Cell::new(nil)};
    static OPEN:Cell<bool>=const{Cell::new(false)};
}
fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64()
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn ns(s: &str) -> id {
    let s = NSString::alloc(nil).init_str(s);
    msg_send![s, autorelease]
}
unsafe fn text(a: &str, b: &str) -> id {
    language::localized(a, b)
}
unsafe fn enabled() -> bool {
    let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let v: id = msg_send![d,objectForKey:ns(KEY)];
    v == nil || {
        let on: BOOL = msg_send![v, boolValue];
        on == YES
    }
}
pub fn active() -> bool {
    MODEL.with_borrow(|m| m.primary().is_some())
}
pub fn opened() -> bool {
    OPEN.get()
}
pub fn close() {
    OPEN.set(false)
}
unsafe fn symbol(name: &str) -> id {
    let img: id =
        msg_send![class!(NSImage),imageWithSystemSymbolName:ns(name) accessibilityDescription:nil];
    if img == nil {
        msg_send![class!(NSImage),imageWithSystemSymbolName:ns(BEACON) accessibilityDescription:nil]
    } else {
        img
    }
}
unsafe fn tint(name: &str) -> id {
    match name {
        "green" => msg_send![class!(NSColor), systemGreenColor],
        "yellow" => msg_send![class!(NSColor), systemYellowColor],
        "red" => msg_send![class!(NSColor), systemRedColor],
        _ => msg_send![class!(NSColor), systemBlueColor],
    }
}
unsafe fn activity_image(a: &model::Activity) -> id {
    let icon = symbol(&a.icon);
    let Some(p) = a.progress else { return icon };
    const SIDE: f64 = 24.;
    const STROKE: f64 = 2.;
    const ICON: f64 = 12.;
    const INSET: f64 = (SIDE - ICON) / 2.;
    const START: f64 = 90.;
    const CIRCLE: f64 = 360.;
    let result: id = msg_send![class!(NSImage), alloc];
    let result: id = msg_send![result,initWithSize:NSSize::new(SIDE,SIDE)];
    let _: () = msg_send![result, lockFocus];
    let ink = tint(&a.tone);
    let faint: id = msg_send![ink,colorWithAlphaComponent:0.25f64];
    for (fraction, color) in [(1., faint), (p / 100., ink)] {
        let path: id = msg_send![class!(NSBezierPath), bezierPath];
        let _: () = msg_send![path,appendBezierPathWithArcWithCenter:NSPoint::new(SIDE/2.,SIDE/2.) radius:(SIDE-STROKE)/2. startAngle:START endAngle:START-CIRCLE*fraction clockwise:YES];
        let _: () = msg_send![path,setLineWidth:STROKE];
        let _: () = msg_send![color, setStroke];
        let _: () = msg_send![path, stroke];
    }
    let _: () = msg_send![icon,drawInRect:rect(INSET,INSET,ICON,ICON)];
    let _: () = msg_send![result, unlockFocus];
    let _: () = msg_send![result,setTemplate:YES];
    msg_send![result, autorelease]
}
fn notify_id(id: &str) -> String {
    format!("live:{id}")
}
unsafe fn clear_card(id: &str) {
    push::script_card(&["--clear".into(), "--id".into(), notify_id(id)])
}
unsafe fn sync() {
    let was_open = OPEN.get();
    if !active() {
        close()
    }
    tabs::live_changed(was_open && !opened());
    wings::choices::refresh();
    let old = TIMER.replace(nil);
    if old != nil {
        let _: () = msg_send![old, invalidate];
        let _: () = msg_send![old, release];
    }
    let time = now();
    let next = MODEL.with_borrow(|m| {
        m.list()
            .iter()
            .map(|a| {
                let ticks = a.value.is_empty()
                    && !a.ended
                    && (a.eta.is_some() || (a.progress.is_none() && a.since.is_some()));
                let next_change = if !ticks {
                    f64::INFINITY
                } else if let Some(eta) = a.eta {
                    let left = eta - time;
                    if left > MINUTE {
                        let rem = left % MINUTE;
                        if rem > TICK_FLOOR {
                            rem
                        } else {
                            MINUTE
                        }
                    } else if left > 30. {
                        left - 30.
                    } else {
                        f64::INFINITY
                    }
                } else {
                    MINUTE - (time - a.since.unwrap_or(time)).max(0.) % MINUTE
                };
                (a.expires - time).min(next_change)
            })
            .reduce(f64::min)
    });
    if let Some(secs) = next {
        let t: id = msg_send![class!(NSTimer),timerWithTimeInterval:secs.max(TICK_FLOOR) target:target() selector:sel!(liveTick:) userInfo:nil repeats:NO];
        let r: id = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () = msg_send![r,addTimer:t forMode:ns("kCFRunLoopCommonModes")];
        TIMER.set(msg_send![t, retain]);
    }
}
extern "C" fn tick(_: &Object, _: Sel, _: id) {
    unsafe {
        MODEL.with_borrow_mut(|m| m.sweep(now()));
        sync()
    }
}
pub unsafe fn handle(mut msg: Value) {
    if !enabled() {
        return;
    }
    let time = now();
    let action = msg["action"].as_str().unwrap_or_default().to_owned();
    let key = msg["id"].as_str().unwrap_or("").to_owned();
    if let Some(code) = msg["exit_code"].as_i64().filter(|_| msg["state"].is_null()) {
        let duration = msg["elapsed"].as_f64().unwrap_or_default().round();
        let vi = language::is_vietnamese();
        msg["state"] = json!(match (code, vi) {
            (0, true) => format!("Xong sau {duration}s"),
            (0, false) => format!("Done in {duration}s"),
            (_, true) => format!("Lỗi {code} sau {duration}s"),
            _ => format!("Exit {code} after {duration}s"),
        });
        msg["value"] = json!(match (code, vi) {
            (0, true) => "Xong",
            (0, false) => "Done",
            (_, true) => "Lỗi",
            _ => "Failed",
        });
    }
    let is_new = MODEL.with_borrow(|m| {
        m.list()
            .iter()
            .find(|a| a.id == key && a.expires > time)
            .is_none_or(|a| a.ended && action == "start")
    });
    let before = MODEL.with_borrow(|m| m.list().iter().map(|a| a.id.clone()).collect::<Vec<_>>());
    MODEL.with_borrow_mut(|m| {
        m.sweep(time);
        m.handle(&msg, time);
        m.sweep(time)
    });
    MODEL.with_borrow(|m| {
        for id in before
            .iter()
            .filter(|id| !m.list().iter().any(|a| a.id.as_str() == id.as_str()))
        {
            clear_card(id)
        }
        let Some(a) = m.list().iter().find(|a| a.id == key) else {
            return;
        };
        let fresh = is_new;
        if (action == "end" || fresh) && msg["quiet"] != true
            || (!fresh && action != "end" && msg["alert"] == true)
        {
            let mut args = vec![
                if a.progress.is_none() {
                    let compact = a.compact(time, language::is_vietnamese());
                    if compact.is_empty() {
                        a.title.clone()
                    } else {
                        format!("{}  {compact}", a.title)
                    }
                } else {
                    a.title.clone()
                },
                "--body".into(),
                a.state.clone(),
                "--id".into(),
                notify_id(&key),
                "--icon".into(),
                a.icon.clone(),
                "--tone".into(),
                a.tone.clone(),
                "--duration".into(),
                if fresh { "4" } else { "5" }.into(),
            ];
            if let Some(p) = a.progress {
                args.extend(["--progress".into(), p.to_string()])
            }
            if !a.open.is_empty() {
                args.extend(["--open".into(), a.open.clone()])
            }
            push::script_card(&args)
        }
    });
    sync()
}
pub unsafe fn wing(image: id, label: id, glyph: f64, show_value: bool, b: NSRect) {
    MODEL.with_borrow(|m|{if let Some(a)=m.primary(){let ink=tint(&a.tone);let mut v=a.compact(now(),language::is_vietnamese());if m.list().len()>1{v.push_str(&format!(" +{}",m.list().len()-1))}
        let _:()=msg_send![image,setImage:activity_image(a)];let _:()=msg_send![image,setContentTintColor:ink];let _:()=msg_send![image,setHidden:glyph==0.];let _:()=msg_send![image,setFrame:rect(b.origin.x,(b.size.height-glyph)/2.,glyph,glyph)];
        let _:()=msg_send![label,setHidden:!show_value];let _:()=msg_send![label,setStringValue:ns(&v)];let _:()=msg_send![label,setTextColor:ink];let _:()=msg_send![label,setFrame:rect(b.origin.x+glyph,(b.size.height-CLOCK_LINE)/2.,b.size.width-glyph,CLOCK_LINE)];
    }})
}
extern "C" fn switch(_: &Object, _: Sel, _: id) {
    unsafe {
        let open = !OPEN.get();
        if open {
            crate::chirp::close();
            crate::projects::close();
        }
        OPEN.set(open);
        tabs::live_changed(!open)
    }
}
extern "C" fn remove(_: &Object, _: Sel, sender: id) {
    unsafe {
        let id = panel::key(sender);
        handle(json!({"action":"clear","id":id}))
    }
}
extern "C" fn open_url(_: &Object, _: Sel, sender: id) {
    unsafe {
        let key = panel::key(sender);
        MODEL.with_borrow(|m| {
            if let Some(a) = m.list().iter().find(|a| a.id == key && !a.open.is_empty()) {
                let u: id = msg_send![class!(NSURL),URLWithString:ns(&a.open)];
                let scheme: id = msg_send![u, scheme];
                if scheme != nil {
                    let w: id = msg_send![class!(NSWorkspace), sharedWorkspace];
                    let _: BOOL = msg_send![w,openURL:u];
                }
            }
        })
    }
}
extern "C" fn toggle(_: &Object, _: Sel, b: id) {
    unsafe {
        let state: isize = msg_send![b, state];
        if state == 0 {
            handle(json!({"action":"clear"}))
        }
        let d: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![d,setBool:state!=0 forKey:ns(KEY)];
    }
}
unsafe fn target() -> id {
    if TARGET.get() == nil {
        const NAME: &str = "NotchLiveActivities";
        let ty = Class::get(NAME).unwrap_or_else(|| {
            let mut c = ClassDecl::new(NAME, class!(NSObject)).unwrap();
            for (s, f) in [
                (sel!(liveTick:), tick as extern "C" fn(&Object, Sel, id)),
                (sel!(togglePanel:), switch),
                (sel!(clearActivity:), remove),
                (sel!(openActivity:), open_url),
                (sel!(toggleLive:), toggle),
            ] {
                c.add_method(s, f)
            }
            c.register()
        });
        TARGET.set(msg_send![ty, new])
    }
    TARGET.get()
}
pub unsafe fn preference(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:text(CHECKBOX_TITLE.0,CHECKBOX_TITLE.1) target:target() action:sel!(toggleLive:)];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}
pub use panel::{install, layout};

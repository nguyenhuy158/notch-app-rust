use super::*;
use cocoa::base::BOOL;
use panel::{l, rect};
use stats::Mode;
const SHOW_AI: &str = "tab.ai";
const HEIGHT: f64 = 130.;
const GAP: f64 = 22.;
const PAD: f64 = 8.;
const HEADER: f64 = 105.;
const ROW: f64 = 21.;
const FOOTER: f64 = 24.;
const FULL: f64 = 100.;
thread_local! {
 static ROOT:Cell<id>=const{Cell::new(nil)};
 static MODE:Cell<Mode>=const{Cell::new(Mode::Quota)};
}
pub(crate) unsafe fn enabled() -> bool {
    let value: id = msg_send![defaults(),objectForKey:ns(SHOW_AI)];
    value == nil || {
        let v: BOOL = msg_send![value, boolValue];
        v == YES
    }
}
pub(crate) unsafe fn setting(root: id, frame: NSRect) {
    let b: id = msg_send![class!(NSButton),checkboxWithTitle:l("Hiện tab AI","Show AI tab") target:panel::target() action:sel!(toggleAiTab:)];
    let _: () = msg_send![b,setState:enabled() as isize];
    let _: () = msg_send![b,setFrame:frame];
    let _: () = msg_send![root,addSubview:b];
}
pub(super) extern "C" fn toggle(_: &Object, _: Sel, b: id) {
    unsafe {
        let on: isize = msg_send![b, state];
        let _: () = msg_send![defaults(),setBool:(on!=0) as BOOL forKey:ns(SHOW_AI)];
        crate::tabs::ai_setting_changed();
    }
}
pub(crate) unsafe fn show(root: id) {
    let changed = ROOT.replace(root) != root;
    if changed {
        activate();
    }
    draw();
}
pub(crate) unsafe fn hide() {
    ROOT.set(nil);
    codex::embedded(false);
}
unsafe fn activate() {
    let quota = MODE.get() == Mode::Quota;
    codex::embedded(quota && codex::installed());
    if !quota {
        stats::refresh();
    }
}
pub(super) extern "C" fn switch(_: &Object, _: Sel, b: id) {
    unsafe {
        let i: isize = msg_send![b, selectedSegment];
        MODE.set(match i {
            1 => Mode::Tokens,
            2 => Mode::Cost,
            _ => Mode::Quota,
        });
        activate();
        draw();
    }
}
pub(super) extern "C" fn refresh(_: &Object, _: Sel, _: id) {
    unsafe {
        if MODE.get() != Mode::Quota {
            stats::refresh();
        }
        draw();
    }
}
unsafe fn text(root: id, title: id, frame: NSRect, size: f64, bold: bool) {
    let label: id = msg_send![class!(NSTextField),labelWithString:title];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    crate::theme::set_font(label, font);
    use crate::theme::Theme;
    const CASSETTE_LABEL: [f64; 3] = [0.94, 0.89, 0.80];
    const CASSETTE_LINE: [f64; 3] = [0.73, 0.66, 0.54];
    const PAINT_CREAM: [f64; 3] = [0.97, 0.906, 0.69];
    const PAINT_MUTED: [f64; 3] = [0.663, 0.741, 0.902];
    let [r, g, b] = match (crate::theme::current(), bold) {
        (Theme::Cassette, strong) if popover::owns(root) => {
            if strong {
                [0.17, 0.15, 0.13]
            } else {
                [0.38, 0.34, 0.28]
            }
        }
        (Theme::Cassette, true) => CASSETTE_LABEL,
        (Theme::Cassette, false) => CASSETTE_LINE,
        (Theme::VanGogh, true) => PAINT_CREAM,
        (Theme::VanGogh, false) => PAINT_MUTED,
        (_, true) => [1.; 3],
        (_, false) => [0.74; 3],
    };
    let color: id = msg_send![class!(NSColor),colorWithSRGBRed:r green:g blue:b alpha:1f64];
    let _: () = msg_send![label,setTextColor:color];
    let _: () = msg_send![label,setFrame:frame];
    let _: () = msg_send![root,addSubview:label];
}
unsafe fn quota(root: id, x: f64, w: f64, is_codex: bool, s: &Option<codex::Snapshot>) {
    let at = now();
    let limits = if is_codex {
        s.as_ref()
            .map(|s| [s.five_hour, s.weekly].map(|l| l.map(|l| (l.current(at), l.reset))))
            .unwrap_or_default()
    } else {
        STATE.with_borrow(|s| s.limits.map(|l| l.map(|l| (l.current(at), l.reset))))
    };
    if limits.iter().all(Option::is_none) {
        text(
            root,
            if is_codex {
                l("Chưa có số liệu Codex.", "No Codex usage yet.")
            } else {
                l("Chưa có số liệu Claude.", "No Claude usage yet.")
            },
            rect(x, 62., w, ROW),
            12.,
            false,
        );
        return;
    }
    let gauge_w = w / 2.;
    for (i, limit) in limits.into_iter().enumerate() {
        let gx = x + gauge_w * i as f64;
        let title = if i == 0 {
            l("5 giờ", "5 hours")
        } else {
            l("7 ngày", "7 days")
        };
        text(root, title, rect(gx, 76., gauge_w, ROW), 12., false);
        if let Some((used, reset)) = limit {
            let value = if option(SHOW, REMAINING) {
                FULL - used
            } else {
                used
            };
            let img: id = msg_send![class!(NSImageView), new];
            let _: () = msg_send![img,setImage:gauge_icon(value,option(STYLE,BAR),used)];
            let _: () = msg_send![img,setFrame:rect(gx,56.,20.,20.)];
            let _: () = msg_send![root,addSubview:img];
            let _: () = msg_send![img, release];
            text(
                root,
                ns(&format!("{value:.0}%")),
                rect(gx + 25., 55., gauge_w - 25., ROW),
                15.,
                true,
            );
            let dt: id = msg_send![class!(NSDate),dateWithTimeIntervalSince1970:reset];
            let when: id = msg_send![class!(NSDateFormatter),localizedStringFromDate:dt dateStyle:1usize timeStyle:1usize];
            text(root, when, rect(gx, 35., gauge_w, ROW), 10., false);
        } else {
            text(
                root,
                l("Không có", "None"),
                rect(gx, 54., gauge_w, ROW),
                12.,
                false,
            );
        }
    }
}
unsafe fn summary(root: id, x: f64, w: f64, s: Option<&stats::Summary>, codex: bool, mode: Mode) {
    let Some(s) = s.filter(|s| s.week.total() > 0) else {
        text(
            root,
            if stats::loading() {
                l("Đang đọc file phiên…", "Reading session files…")
            } else {
                l(
                    "Chưa dùng trong 7 ngày qua.",
                    "Not used in the last 7 days.",
                )
            },
            rect(x, 66., w, ROW),
            12.,
            false,
        );
        return;
    };
    if mode == Mode::Cost && s.cost_week.is_none() {
        text(
            root,
            if codex {
                l(
                    "Chưa có bảng giá cho model của Codex.",
                    "No price table for Codex models yet.",
                )
            } else {
                l("Chưa có bảng giá.", "No known model price.")
            },
            rect(x, 66., w, ROW),
            12.,
            false,
        );
        return;
    }
    let vi = language::is_vietnamese();
    for (i, (title, t, cost)) in [
        (l("Hôm nay", "Today"), s.today, s.cost_today),
        (l("7 ngày", "7 days"), s.week, s.cost_week),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 81. - i as f64 * 34.;
        let v = if mode == Mode::Tokens {
            stats::compact(t.total(), vi)
        } else {
            stats::money(cost.unwrap_or_default())
        };
        text(root, title, rect(x, y, w * 0.50, ROW), 12., false);
        text(
            root,
            ns(&v),
            rect(x + w * 0.55, y, w * 0.44, ROW),
            13.,
            true,
        );
        if mode == Mode::Tokens {
            text(
                root,
                ns(&stats::breakdown(t, vi)),
                rect(x, y - 15., w, ROW - 2.),
                10.,
                false,
            );
        }
    }
    if mode == Mode::Cost {
        text(
            root,
            if s.partial {
                l(
                    "Bỏ qua model chưa biết giá.",
                    "Excludes models without known prices.",
                )
            } else {
                l("Ước tính theo giá API.", "Estimated at API prices.")
            },
            rect(x, 29., w, ROW),
            10.,
            false,
        );
    }
}
pub(crate) unsafe fn draw() {
    let root = ROOT.get();
    if root == nil {
        return;
    }
    render(root);
}
unsafe fn render(root: id) {
    let bounds: NSRect = msg_send![root, bounds];
    let width = bounds.size.width;
    let subs: id = msg_send![root, subviews];
    let n: usize = msg_send![subs, count];
    for i in (0..n).rev() {
        let v: id = msg_send![subs,objectAtIndex:i];
        let _: () = msg_send![v, removeFromSuperview];
    }
    let mode = MODE.get();
    let show_codex = codex::installed();
    let both = show_codex as usize + 1;
    let col = if show_codex {
        (width - 2. * PAD - GAP) / 2.
    } else {
        width - 2. * PAD
    };
    let limits = codex::snapshot();
    let stats = stats::snapshot();
    for i in 0..both {
        let x = PAD + i as f64 * (col + GAP);
        let name = if i == 0 {
            "Claude".into()
        } else {
            match limits.as_ref().and_then(|l| l.plan.as_ref()) {
                Some(p) => {
                    let mut chars = p.chars();
                    let first = chars
                        .next()
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default();
                    format!("Codex · {first}{}", chars.as_str())
                }
                None => "Codex".into(),
            }
        };
        text(root, ns(&name), rect(x, HEADER, col, ROW), 15., true);
        if mode == Mode::Quota {
            quota(root, x, col, i != 0, &limits)
        } else {
            summary(root, x, col, stats.as_ref().map(|v| &v[i]), i != 0, mode)
        }
    }
    if show_codex {
        let divider: id = msg_send![class!(NSBox), new];
        let _: () = msg_send![divider,setBoxType:2usize];
        let _: () = msg_send![divider,setFrame:rect(width/2.,FOOTER+8.,1.,HEIGHT-FOOTER-18.)];
        let _: () = msg_send![root,addSubview:divider];
        let _: () = msg_send![divider, release];
    }
    let help = l("Cài đặt mức dùng", "Usage settings");
    let icon: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("gearshape") accessibilityDescription:help];
    let options: id = msg_send![class!(NSButton),buttonWithImage:icon target:panel::target() action:sel!(showUsage:)];
    let _: () = msg_send![options,setBordered:NO];
    let _: () = msg_send![options,setAccessibilityLabel:help];
    let _: () = msg_send![options,setFrame:rect(0.,0.,FOOTER,FOOTER)];
    let _: () = msg_send![root,addSubview:options];
    let labels = [l("Hạn mức", "Limits"), ns("Tokens"), l("Chi phí", "Cost")];
    let names: id = msg_send![class!(NSArray),arrayWithObjects:labels.as_ptr() count:labels.len()];
    let tabs: id = msg_send![class!(NSSegmentedControl),segmentedControlWithLabels:names trackingMode:0usize target:panel::target() action:sel!(inlineMode:)];
    let tab_width = if width < 420. { 176. } else { 214. };
    let _: () = msg_send![tabs,setFrame:rect((width-tab_width)/2.,0.,tab_width,FOOTER)];
    let _: () = msg_send![tabs,setSelectedSegment:mode as isize];
    let _: () = msg_send![root,addSubview:tabs];
    if mode != Mode::Quota {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:l("Làm mới","Refresh") target:panel::target() action:sel!(inlineRefresh:)];
        if width < 420. {
            let help = l("Làm mới", "Refresh");
            let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("arrow.clockwise") accessibilityDescription:help];
            let _: () = msg_send![b,setTitle:ns("")];
            let _: () = msg_send![b,setImage:image];
            let _: () = msg_send![b,setBordered:NO];
            let _: () = msg_send![b,setAccessibilityLabel:help];
            let _: () = msg_send![b,setFrame:rect(width-FOOTER,0.,FOOTER,FOOTER)];
        } else {
            let _: () = msg_send![b,setFrame:rect(width-90.,0.,85.,FOOTER)];
        }
        let _: () = msg_send![root,addSubview:b];
    }
}

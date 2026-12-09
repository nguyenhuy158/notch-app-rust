use super::*;
use crate::language::localized as l;
const CONNECT: isize = 1;
const SYNC: isize = 2;
const LEAVE: isize = 3;
const FLIP: isize = 4;
const FORGOT: isize = 5;
const REMEMBER: isize = 6;
const BACK: isize = 7;
const OPEN: isize = 8;
const WEB: isize = 9;
const WIDTH: f64 = 580.;
thread_local! {
static PANEL:Cell<id>=const{Cell::new(nil)};
static SHOW:Cell<bool>=const{Cell::new(false)};
static FLIPPED:Cell<bool>=const{Cell::new(false)};
static CARD:Cell<Option<i64>>=const{Cell::new(None)};
static SHOWN:Cell<Option<Instant>>=const{Cell::new(None)};
static REACTION:Cell<Option<(bool,Instant)>>=const{Cell::new(None)};
static DONE:Cell<usize>=const{Cell::new(0)};
}
pub fn opened() -> bool {
    SHOW.get()
}
pub unsafe fn close() {
    SHOW.set(false);
    if PANEL.get() != nil {
        let _: () = msg_send![PANEL.get(),setHidden:YES];
    }
}
pub unsafe fn toggle() {
    if opened() {
        close();
        crate::tabs::live_changed(true);
        return;
    }
    crate::live::close();
    crate::projects::close();
    SHOW.set(true);
    FLIPPED.set(false);
    CARD.set(None);
    DONE.set(0);
    REACTION.set(None);
    crate::tabs::live_changed(false);
    draw();
    sync(false);
}
pub unsafe fn install(root: id) {
    let p: id = msg_send![class!(NSView), new];
    let _: () = msg_send![root,addSubview:p];
    let _: () = msg_send![p,setHidden:YES];
    PANEL.set(p);
    let _: () = msg_send![p, release];
}
pub unsafe fn layout(height: f64) {
    if PANEL.get() != nil {
        let _: () = msg_send![PANEL.get(),setFrame:rect(16.,0.,WIDTH,height)];
        let _: () = msg_send![PANEL.get(),setHidden:if opened(){NO}else{YES}];
    }
}
pub(crate) unsafe fn menu(menu: id) {
    let item: id = msg_send![menu,addItemWithTitle:l("Ôn từ Chirp","Chirp review") action:sel!(chirpAct:) keyEquivalent:ns("")];
    let _: () = msg_send![item,setTarget:TARGET.get()];
    let _: () = msg_send![item,setTag:OPEN];
}
unsafe fn add(v: id, x: f64, y: f64, w: f64, h: f64) {
    let _: () = msg_send![v,setFrame:rect(x,y,w,h)];
    let _: () = msg_send![PANEL.get(),addSubview:v];
}
unsafe fn label(text: id, x: f64, y: f64, w: f64, h: f64, size: f64, bold: bool) {
    let v: id = msg_send![class!(NSTextField),labelWithString:text];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let _: () = msg_send![v,setFont:font];
    let foreground: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![v,setTextColor:foreground];
    let _: () = msg_send![v,setToolTip:text];
    add(v, x, y, w, h);
}
unsafe fn button(text: id, tag: isize, x: f64, y: f64, w: f64) {
    let v: id =
        msg_send![class!(NSButton),buttonWithTitle:text target:TARGET.get() action:sel!(chirpAct:)];
    let _: () = msg_send![v,setTag:tag];
    let _: () = msg_send![v,setBezelStyle:1usize];
    if tag == FORGOT || tag == REMEMBER {
        let tint: id = if tag == FORGOT {
            msg_send![class!(NSColor), systemRedColor]
        } else {
            msg_send![class!(NSColor), systemGreenColor]
        };
        let _: () = msg_send![v,setBezelColor:tint];
    }
    add(v, x, y, w, 26.);
}
unsafe fn mascot(x: f64, y: f64, pose: &str) {
    let data: &[u8] = match pose {
        "think" => include_bytes!("../../../Resources/Chirp/think.png"),
        "card" => include_bytes!("../../../Resources/Chirp/card.png"),
        "yay" => include_bytes!("../../../Resources/Chirp/yay.png"),
        "oops" => include_bytes!("../../../Resources/Chirp/oops.png"),
        _ => include_bytes!("../../../Resources/Chirp/sleep.png"),
    };
    let bytes: id = msg_send![class!(NSData),dataWithBytes:data.as_ptr() length:data.len()];
    let img: id = msg_send![class!(NSImage), alloc];
    let img: id = msg_send![img,initWithData:bytes];
    let v: id = msg_send![class!(NSImageView),imageViewWithImage:img];
    add(v, x, y, 52., 52.);
    let _: () = msg_send![img, release];
}
unsafe fn card_background(y: f64) {
    let v: id = msg_send![class!(NSView), new];
    let _: () = msg_send![v,setWantsLayer:YES];
    let layer: id = msg_send![v, layer];
    let bg: id = msg_send![class!(NSColor),colorWithWhite:1f64 alpha:0.09f64];
    let cg: *const std::ffi::c_void = msg_send![bg, CGColor];
    let _: () = msg_send![layer,setCornerRadius:10f64];
    let _: () = msg_send![layer,setBackgroundColor:cg];
    add(v, 64., y, 505., 70.);
    let _: () = msg_send![v, release];
}
unsafe fn face_line(text: id, y: f64, size: f64, bold: bool, color: id) {
    let v: id = msg_send![class!(NSTextField),labelWithString:text];
    let font: id = if bold {
        msg_send![class!(NSFont),boldSystemFontOfSize:size]
    } else {
        msg_send![class!(NSFont),systemFontOfSize:size]
    };
    let _: () = msg_send![v,setFont:font];
    let _: () = msg_send![v,setTextColor:color];
    let _: () = msg_send![v,setAlignment:1isize];
    add(v, 75., y, 484., size + 7.);
}
pub(super) extern "C" fn reaction_ended(_: &Object, _: Sel, _: id) {
    unsafe { draw() }
}
fn status_text(message: &str, vi: bool) -> String {
    if !vi {
        return message.to_owned();
    }
    if let Some(code) = message.strip_prefix("Chirp returned HTTP ") {
        return format!("Chirp trả về lỗi HTTP {code}");
    }
    match message {
        "The token is invalid or revoked." | "Invalid Chirp token." => {
            "Token không đúng hoặc đã bị thu hồi."
        }
        "Could not reach Chirp." => "Không kết nối được tới Chirp. Kiểm tra địa chỉ và mạng.",
        "Could not read the offline cache." => "Không đọc được dữ liệu ôn tập ngoại tuyến.",
        "Could not save Chirp data." | "Could not save the review." => {
            "Không lưu được kết quả ôn tập."
        }
        "Sync pending reviews before disconnecting." => {
            "Đồng bộ các kết quả đang chờ trước khi ngắt kết nối."
        }
        "Enter an HTTPS server address (HTTP is allowed on localhost)." => {
            "Nhập địa chỉ HTTPS. HTTP chỉ dùng được trên máy này."
        }
        "Invalid token in Keychain." | "Chirp token unavailable in Keychain." => {
            "Không đọc được token Chirp trong Keychain."
        }
        "Could not update the Chirp token in Keychain." => {
            "Không lưu được token Chirp trong Keychain."
        }
        "Could not start the network client." | "Missing request stream." => {
            "Không khởi động được kết nối mạng."
        }
        _ => "Chirp trả về phản hồi không hợp lệ.",
    }
    .to_owned()
}
pub(crate) unsafe fn draw() {
    if !opened() || PANEL.get() == nil {
        return;
    }
    let p = PANEL.get();
    let kids: id = msg_send![p, subviews];
    let kids: id = msg_send![kids, copy];
    let n: usize = msg_send![kids, count];
    for i in 0..n {
        let v: id = msg_send![kids,objectAtIndex:i];
        let _: () = msg_send![v, removeFromSuperview];
    }
    let _: () = msg_send![kids, release];
    let _: () = msg_send![p,setHidden:NO];
    let st = state();
    let card = st.cache.cards.first();
    let vi = crate::language::is_vietnamese();
    let count = st.cache.cards.len();
    let bounds: NSRect = msg_send![p, bounds];
    let top = bounds.size.height.min(165.) - 24.;
    let title = if vi { "Ôn từ" } else { "Review" };
    let heading = if st.connected {
        let streak = st.cache.summary.as_ref().map_or(0, |s| s.streak);
        if vi {
            format!("{title}   {count} thẻ còn lại   ·   🔥 {streak}")
        } else {
            format!("{title}   {count} left   ·   🔥 {streak}")
        }
    } else {
        title.to_owned()
    };
    let logo: id = msg_send![class!(NSImageView),imageViewWithImage:mark(st.cache.summary.as_ref().is_some_and(|s|s.due>0))];
    add(logo, 4., top + 4., 16., 13.);
    label(ns(&heading), 25., top, 238., 22., 13., true);
    if st.connected && count > 0 {
        let bar: id = msg_send![class!(NSProgressIndicator), new];
        let _: () = msg_send![bar,setIndeterminate:NO];
        let _: () = msg_send![bar,setMaxValue:(DONE.get()+count) as f64];
        let _: () = msg_send![bar,setDoubleValue:DONE.get() as f64];
        add(bar, 264., top + 7., 49., 8.);
        let _: () = msg_send![bar, release];
    }
    button(l("Đóng", "Close"), BACK, 500., top, 70.);
    if st.connected {
        button(l("Đồng bộ", "Sync"), SYNC, 321., top, 70.);
        button(l("Ngắt kết nối", "Disconnect"), LEAVE, 395., top, 103.);
    }
    if !st.connected {
        label(
            if st.busy {
                l("Đang kết nối…", "Connecting…")
            } else {
                l("Chưa kết nối Chirp.", "Chirp isn’t connected.")
            },
            4.,
            top - 39.,
            WIDTH - 8.,
            25.,
            16.,
            true,
        );
        button(l("Kết nối…", "Connect…"), CONNECT, 4., top - 79., 105.);
        button(l("Mở Chirp", "Open Chirp"), WEB, 114., top - 79., 100.);
    } else if let Some(card) = card {
        if CARD.replace(Some(card.card_id)) != Some(card.card_id) {
            FLIPPED.set(false);
            SHOWN.set(Some(Instant::now()));
        }
        let head = if let Some(ipa) = &card.ipa {
            format!("{}    {}", card.lemma, ipa)
        } else {
            card.lemma.clone()
        };
        let recent = REACTION
            .get()
            .filter(|(_, at)| at.elapsed() < Duration::from_millis(1200));
        let pose = match recent {
            Some((true, _)) => "yay",
            Some((false, _)) => "oops",
            None if FLIPPED.get() => "card",
            _ => "think",
        };
        mascot(4., top - 65., pose);
        card_background(top - 74.);
        let white: id = msg_send![class!(NSColor), whiteColor];
        let gray: id = msg_send![white,colorWithAlphaComponent:0.76f64];
        let yellow: id = msg_send![class!(NSColor), systemYellowColor];
        face_line(ns(&head), top - 33., 18., true, white);
        face_line(
            ns(card.sentence.as_deref().unwrap_or("")),
            top - 51.,
            11.,
            false,
            gray,
        );
        if FLIPPED.get() {
            face_line(ns(&card.meaning_vi), top - 71., 12., true, yellow);
        }
        let tags = [
            if card.hard == Some(true) {
                if vi {
                    "Khó"
                } else {
                    "Hard"
                }
            } else {
                ""
            },
            card.stage_label.as_deref().unwrap_or(""),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
        label(ns(&tags), 483., top - 25., 82., 16., 9., true);
        let cover: id = msg_send![class!(NSButton),buttonWithTitle:ns("") target:TARGET.get() action:sel!(chirpAct:)];
        let _: () = msg_send![cover,setTransparent:YES];
        let _: () = msg_send![cover,setTag:FLIP];
        let _: () = msg_send![cover,setAccessibilityLabel:l("Lật thẻ","Flip card")];
        add(cover, 64., top - 74., 505., 70.);
        if FLIPPED.get() {
            button(l("Quên", "Forgot"), FORGOT, 64., top - 101., 247.);
            button(l("Nhớ", "Remembered"), REMEMBER, 315., top - 101., 254.);
        } else {
            button(l("Xem nghĩa", "Show meaning"), FLIP, 64., top - 101., 505.);
        }
    } else {
        let q = st.cache.queue.len();
        let text = if q > 0 {
            if vi {
                format!("Hết thẻ. {q} kết quả chờ gửi.")
            } else {
                format!("All done. {q} results waiting to sync.")
            }
        } else if vi {
            "Hết thẻ cần ôn. Giỏi lắm!".into()
        } else {
            "No cards due. Nice work!".into()
        };
        mascot(4., top - 69., "yay");
        label(ns(&text), 66., top - 50., WIDTH - 76., 34., 17., true);
    }
    if !st.status.is_empty() {
        label(
            ns(&status_text(&st.status, vi)),
            4.,
            0.,
            WIDTH - 8.,
            18.,
            10.,
            false,
        );
    }
}
unsafe fn configuration() {
    if state().busy {
        return;
    }
    let alert: id = msg_send![class!(NSAlert), new];
    let _: () = msg_send![alert,setMessageText:l("Kết nối Chirp","Connect Chirp")];
    let _: () = msg_send![alert,setInformativeText:l("Nhập địa chỉ máy chủ và token Chirp.","Enter the server address and Chirp token.")];
    let root: id = msg_send![class!(NSView), new];
    let _: () = msg_send![root,setFrame:rect(0.,0.,360.,63.)];
    let url: id = msg_send![class!(NSTextField), new];
    let pass: id = msg_send![class!(NSSecureTextField), new];
    let _: () = msg_send![url,setStringValue:ns(&state().base)];
    let _: () = msg_send![pass,setPlaceholderString:ns("chirp_…")];
    for (v, y) in [(url, 34.), (pass, 3.)] {
        let _: () = msg_send![v,setFrame:rect(0.,y,360.,24.)];
        let _: () = msg_send![root,addSubview:v];
    }
    let _: () = msg_send![alert,setAccessoryView:root];
    let _: id = msg_send![alert,addButtonWithTitle:l("Kết nối","Connect")];
    let _: id = msg_send![alert,addButtonWithTitle:l("Hủy","Cancel")];
    let response: isize = msg_send![alert, runModal];
    if response == 1000 {
        connect(
            s(msg_send![url, stringValue]),
            s(msg_send![pass, stringValue]).trim().to_owned(),
        );
    }
    for v in [pass, url, root, alert] {
        let _: () = msg_send![v, release];
    }
}
pub(super) extern "C" fn act(_: &Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        match tag {
            CONNECT => configuration(),
            SYNC => sync(true),
            LEAVE => disconnect(),
            BACK | OPEN => toggle(),
            WEB => {
                if let Ok(u) = model::endpoint(&state().base, "/settings") {
                    let url: id = msg_send![class!(NSURL),URLWithString:ns(&u)];
                    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
                    let _: BOOL = msg_send![ws,openURL:url];
                }
            }
            FLIP => {
                FLIPPED.set(!FLIPPED.get());
                draw();
            }
            FORGOT | REMEMBER => {
                let Some(id) = CARD.get() else { return };
                let seconds = SHOWN
                    .get()
                    .map(|t| t.elapsed().as_secs().min(u32::MAX as u64) as u32);
                let mut st = state();
                let mut copy = st.cache.clone();
                if copy.answer(id, tag == REMEMBER, stamp(), seconds) {
                    if copy.save(&st.path).is_ok() {
                        st.cache = copy;
                        st.again |= st.busy;
                        DONE.set(DONE.get() + 1);
                        REACTION.set(Some((tag == REMEMBER, Instant::now())));
                        let _: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:1.21f64 target:TARGET.get() selector:sel!(chirpReaction:) userInfo:nil repeats:NO];
                    } else {
                        st.status = "Could not save the review.".into();
                    }
                }
                drop(st);
                draw();
                sync(true);
            }
            _ => (),
        }
    }
}

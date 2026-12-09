use super::*;
use crate::language::localized;
use std::ffi::CStr;
#[path = "../../shared/vietqr.rs"]
mod transfer;
const FIRST: isize = 1000;
const FORM_WIDTH: f64 = 390.;
const FORM_HEIGHT: f64 = 158.;
const FIELD_X: f64 = 137.;
const FIELD_H: f64 = 25.;
const QUICK: [(&str, i64); 4] = [
    ("50K", 50_000),
    ("100K", 100_000),
    ("200K", 200_000),
    ("500K", 500_000),
];
const QR_EDGE: f64 = 236.;
const QUIET_MODULES: f64 = 4.;
const COPY: usize = 1;
const NO_INTERPOLATION: usize = 1;
const UTF8: usize = 4;
#[link(name = "CoreImage", kind = "framework")]
extern "C" {}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageRelease(image: id);
}
unsafe fn ns(value: &str) -> id {
    let value = NSString::alloc(nil).init_str(value);
    msg_send![value, autorelease]
}
unsafe fn value(field: id) -> String {
    let s: id = msg_send![field, stringValue];
    let p: *const i8 = msg_send![s, UTF8String];
    if p.is_null() {
        return String::new();
    }
    CStr::from_ptr(p).to_string_lossy().into_owned()
}
fn frame(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn add(parent: id, v: id, r: NSRect) {
    let _: () = msg_send![v,setFrame:r];
    let _: () = msg_send![parent,addSubview:v];
}
unsafe fn label(parent: id, s: id, r: NSRect) -> id {
    let v: id = msg_send![class!(NSTextField),labelWithString:s];
    add(parent, v, r);
    v
}
unsafe fn entry(parent: id, vi: &str, en: &str, y: f64) -> id {
    let title = localized(vi, en);
    label(parent, title, frame(0., y, FIELD_X, FIELD_H));
    let v: id = msg_send![class!(NSTextField),textFieldWithString:ns("")];
    let _: () = msg_send![v,setAccessibilityLabel:title];
    add(parent, v, frame(FIELD_X, y, FORM_WIDTH - FIELD_X, FIELD_H));
    v
}
extern "C" fn quick(field: &Object, _: Sel, button: id) {
    unsafe {
        let n: isize = msg_send![button, tag];
        let _: () = msg_send![field,setStringValue:ns(&n.to_string())];
    }
}
unsafe fn form() -> (id, id, id, id, id) {
    let root: id = msg_send![class!(NSView), alloc];
    let root: id = msg_send![root,initWithFrame:frame(0.,0.,FORM_WIDTH,FORM_HEIGHT)];
    let bank_title = localized("Ngân hàng", "Bank");
    label(root, bank_title, frame(0., 128., FIELD_X, FIELD_H));
    let bank: id = msg_send![class!(NSPopUpButton), alloc];
    let bank: id =
        msg_send![bank,initWithFrame:frame(FIELD_X,128.,FORM_WIDTH-FIELD_X,FIELD_H) pullsDown:NO];
    let _: () = msg_send![bank,setAccessibilityLabel:bank_title];
    for (title, _) in transfer::BANKS {
        let _: () = msg_send![bank,addItemWithTitle:ns(title)];
    }
    let _: () = msg_send![root,addSubview:bank];
    let _: () = msg_send![bank, release];
    let account = entry(root, "Số tài khoản", "Account number", 93.);
    let amount_title = localized("Số tiền (VND)", "Amount (VND)");
    label(root, amount_title, frame(0., 58., FIELD_X, FIELD_H));
    let cls = Class::get("NotchVietQRAmount").unwrap_or_else(|| {
        let mut d = ClassDecl::new("NotchVietQRAmount", class!(NSTextField)).unwrap();
        d.add_method(sel!(pickAmount:), quick as extern "C" fn(&Object, Sel, id));
        d.register()
    });
    let amount: id = msg_send![cls, alloc];
    let amount: id = msg_send![amount,initWithFrame:frame(FIELD_X,58.,FORM_WIDTH-FIELD_X,FIELD_H)];
    let _: () = msg_send![amount,setAccessibilityLabel:amount_title];
    let _: () = msg_send![amount,setPlaceholderString:localized("Để trống để người gửi tự nhập","Leave blank for sender")];
    let _: () = msg_send![root,addSubview:amount];
    let _: () = msg_send![amount, release];
    let step = (FORM_WIDTH - FIELD_X) / QUICK.len() as f64;
    for (i, (text, n)) in QUICK.iter().enumerate() {
        let b: id = msg_send![class!(NSButton),buttonWithTitle:ns(text) target:amount action:sel!(pickAmount:)];
        let _: () = msg_send![b,setTag:*n as isize];
        add(
            root,
            b,
            frame(FIELD_X + i as f64 * step, 28., step, FIELD_H),
        );
    }
    let hint = label(root, ns(""), frame(0., 0., FORM_WIDTH, 23.));
    let red: id = msg_send![class!(NSColor), systemRedColor];
    let _: () = msg_send![hint,setTextColor:red];
    (root, bank, account, amount, hint)
}
unsafe fn image(text: &str) -> id {
    let filter: id = msg_send![class!(CIFilter),filterWithName:ns("CIQRCodeGenerator")];
    let data: id = msg_send![ns(text),dataUsingEncoding:UTF8];
    let _: () = msg_send![filter,setValue:data forKey:ns("inputMessage")];
    let _: () = msg_send![filter,setValue:ns("M") forKey:ns("inputCorrectionLevel")];
    let ci: id = msg_send![filter, outputImage];
    if ci == nil {
        return nil;
    }
    let bounds: NSRect = msg_send![ci, extent];
    let scale = (QR_EDGE / (bounds.size.width + 2. * QUIET_MODULES)).floor();
    if !scale.is_finite() || scale < 1. {
        return nil;
    }
    let ctx: id = msg_send![class!(CIContext),contextWithOptions:nil];
    let cg: id = msg_send![ctx,createCGImage:ci fromRect:bounds];
    if cg == nil {
        return nil;
    }
    let source: id = msg_send![class!(NSImage), alloc];
    let source: id = msg_send![source,initWithCGImage:cg size:bounds.size];
    CGImageRelease(cg);
    let output: id = msg_send![class!(NSImage), alloc];
    let output: id = msg_send![output,initWithSize:NSSize::new(QR_EDGE,QR_EDGE)];
    let _: () = msg_send![output, lockFocus];
    let white: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![white, setFill];
    let _: () = msg_send![class!(NSBezierPath),fillRect:frame(0.,0.,QR_EDGE,QR_EDGE)];
    let gc: id = msg_send![class!(NSGraphicsContext), currentContext];
    let _: () = msg_send![gc,setImageInterpolation:NO_INTERPOLATION];
    let square = bounds.size.width * scale;
    let inset = ((QR_EDGE - square) / 2.).floor();
    let _: () = msg_send![source,drawInRect:frame(inset,inset,square,square) fromRect:bounds operation:COPY fraction:1f64];
    let _: () = msg_send![output, unlockFocus];
    let _: () = msg_send![source, release];
    msg_send![output, autorelease]
}
unsafe fn dialog(title: id, detail: id) -> id {
    let alert: id = msg_send![class!(NSAlert), new];
    let icon: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns("qrcode") accessibilityDescription:nil];
    let _: () = msg_send![alert,setIcon:icon];
    let _: () = msg_send![alert,setMessageText:title];
    let _: () = msg_send![alert,setInformativeText:detail];
    alert
}
unsafe fn preview(qr: id, bank: &str, account: &str, amount: &str) -> bool {
    let details = if amount.is_empty() {
        localized("Người gửi tự nhập số tiền", "Amount chosen by sender")
    } else {
        ns(&format!("{amount} VND"))
    };
    let info: id = msg_send![ns(&format!("{bank} · {account}\n")),stringByAppendingString:details];
    let alert = dialog(ns("VietQR"), info);
    let root: id = msg_send![class!(NSImageView), alloc];
    let root: id = msg_send![root,initWithFrame:frame(0.,0.,QR_EDGE,QR_EDGE)];
    let _: () = msg_send![root,setImage:qr];
    let _: () = msg_send![root,setAccessibilityLabel:localized("Mã QR chuyển khoản","Bank transfer QR code")];
    let _: () = msg_send![alert,setAccessoryView:root];
    let _: () = msg_send![root, release];
    let _: id = msg_send![alert,addButtonWithTitle:localized("Xong","Done")];
    let _: id = msg_send![alert,addButtonWithTitle:localized("Chỉnh sửa","Edit")];
    let answer: isize = msg_send![alert, runModal];
    let _: () = msg_send![alert, release];
    answer != FIRST
}
pub(crate) unsafe fn show() {
    let form_title = ns("VietQR");
    let alert = dialog(
        form_title,
        localized(
            "Tạo mã QR nhận chuyển khoản ngay trên máy.",
            "Create a bank transfer QR code on this Mac.",
        ),
    );
    let (root, bank, account, amount, hint) = form();
    let _: () = msg_send![alert,setAccessoryView:root];
    let _: () = msg_send![root, release];
    let _: id = msg_send![alert,addButtonWithTitle:localized("Tạo mã QR","Generate QR")];
    let _: id = msg_send![alert,addButtonWithTitle:localized("Đóng","Close")];
    loop {
        let response: isize = msg_send![alert, runModal];
        if response != FIRST {
            break;
        }
        let index: isize = msg_send![bank, indexOfSelectedItem];
        let Some((name, bin)) = usize::try_from(index)
            .ok()
            .and_then(|i| transfer::BANKS.get(i))
        else {
            break;
        };
        let account_text = value(account);
        let amount_text = value(amount);
        let Some(payload) = transfer::payload(bin, &account_text, &amount_text) else {
            let _: () = msg_send![hint,setStringValue:localized("Kiểm tra số tài khoản và số tiền nguyên dương.","Check the account number and positive whole amount.")];
            continue;
        };
        let qr = image(&payload);
        if qr == nil {
            let _: () = msg_send![hint,setStringValue:localized("Không thể hiển thị mã QR.","Could not display QR code.")];
            continue;
        }
        let _: () = msg_send![hint,setStringValue:ns("")];
        if !preview(qr, name, &account_text, &amount_text) {
            break;
        }
    }
    let _: () = msg_send![alert, release];
}
extern "C" fn choose(_: &Class, _: Sel, _: id) {
    unsafe { show() }
}
pub(crate) unsafe fn add_menu_item(menu: id) {
    let cls = Class::get("NotchVietQR").unwrap_or_else(|| {
        let mut d = ClassDecl::new("NotchVietQR", class!(NSObject)).unwrap();
        d.add_class_method(sel!(bankQR:), choose as extern "C" fn(&Class, Sel, id));
        d.register()
    });
    let item: id = msg_send![menu,addItemWithTitle:localized("Mã QR nhận tiền…","Bank QR…") action:sel!(bankQR:) keyEquivalent:ns("")];
    let _: () = msg_send![item,setTarget:cls];
}

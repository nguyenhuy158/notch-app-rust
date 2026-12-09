use super::*;
use crate::language::localized;
use cocoa::base::BOOL;

#[link(name = "LocalAuthentication", kind = "framework")]
extern "C" {}
const BIOMETRICS_ONLY: isize = 1;
const NOT_ENROLLED: isize = -7;
const LOCKED_OUT: isize = -8;
const FIRST_BUTTON: isize = 1000;
const TOUCH_ID_SETTINGS: &str = "x-apple.systempreferences:com.apple.Touch-ID-Settings.extension";

unsafe fn status() -> (bool, id) {
    let context: id = msg_send![class!(LAContext), new];
    let mut error: id = nil;
    let ready: BOOL = msg_send![context,canEvaluatePolicy:BIOMETRICS_ONLY error:&mut error];
    let code: isize = if error == nil {
        0
    } else {
        msg_send![error, code]
    };
    let _: () = msg_send![context, release];
    if ready == YES {
        (true, localized("Touch ID khả dụng. Trong cài đặt hệ thống, bật “Dùng Touch ID để mở khóa máy Mac”. Sau khi khởi động lại, macOS yêu cầu mật khẩu.", "Touch ID is available. In System Settings, enable “Use Touch ID to unlock your Mac”. After a restart, macOS requires your password."))
    } else if code == NOT_ENROLLED {
        (
            true,
            localized(
                "Thêm dấu vân tay trong cài đặt Touch ID rồi bật mở khóa máy Mac.",
                "Add a fingerprint in Touch ID settings, then enable unlocking your Mac.",
            ),
        )
    } else if code == LOCKED_OUT {
        (
            true,
            localized(
                "Touch ID đang tạm khóa. Làm theo hướng dẫn xác thực của macOS.",
                "Touch ID is temporarily locked. Follow the macOS authentication prompt.",
            ),
        )
    } else {
        (false, localized("Touch ID hiện không khả dụng trong phiên này. Mở khóa bằng phương thức macOS cung cấp trên màn hình khóa.", "Touch ID is unavailable in this session. Use an unlock method offered on the macOS lock screen."))
    }
}
pub extern "C" fn show(_: &Object, _: Sel, _: id) {
    unsafe {
        let (supported, detail) = status();
        let alert: id = msg_send![class!(NSAlert), new];
        let _: () = msg_send![alert,setMessageText:localized("Mở khóa bằng sinh trắc học", "Biometric unlock")];
        let _: () = msg_send![alert,setInformativeText:detail];
        if supported {
            let _: id = msg_send![alert,addButtonWithTitle:localized("Cài đặt Touch ID", "Touch ID Settings")];
        }
        let _: id = msg_send![alert,addButtonWithTitle:localized("Đóng", "Close")];
        let choice: isize = msg_send![alert, runModal];
        let _: () = msg_send![alert, release];
        if supported && choice == FIRST_BUTTON {
            let url: id = msg_send![class!(NSURL),URLWithString:localized(TOUCH_ID_SETTINGS,TOUCH_ID_SETTINGS)];
            let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let _: BOOL = msg_send![ws,openURL:url];
        }
    }
}

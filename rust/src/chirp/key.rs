use std::ffi::c_void;
use std::ptr::{null, null_mut};
const SERVICE: &[u8] = b"io.github.nguyenhuy158.notch.chirp";
const ACCOUNT: &[u8] = b"account";
const MISSING: i32 = -25300;
#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SecKeychainFindGenericPassword(
        keychain: *const c_void,
        sl: u32,
        s: *const u8,
        al: u32,
        a: *const u8,
        length: *mut u32,
        data: *mut *mut c_void,
        item: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainAddGenericPassword(
        keychain: *const c_void,
        sl: u32,
        s: *const u8,
        al: u32,
        a: *const u8,
        n: u32,
        v: *const u8,
        item: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainItemModifyAttributesAndData(
        item: *mut c_void,
        attrs: *const c_void,
        n: u32,
        data: *const u8,
    ) -> i32;
    fn SecKeychainItemDelete(item: *mut c_void) -> i32;
    fn SecKeychainItemFreeContent(attrs: *const c_void, data: *mut c_void) -> i32;
    fn CFRelease(item: cocoa::base::id);
}
fn found(len: *mut u32, data: *mut *mut c_void, item: *mut *mut c_void) -> i32 {
    unsafe {
        SecKeychainFindGenericPassword(
            null(),
            SERVICE.len() as _,
            SERVICE.as_ptr(),
            ACCOUNT.len() as _,
            ACCOUNT.as_ptr(),
            len,
            data,
            item,
        )
    }
}
pub fn read() -> Result<String, String> {
    let mut len = 0;
    let mut data = null_mut();
    let code = found(&mut len, &mut data, null_mut());
    if code != 0 || data.is_null() {
        return Err("Chirp token unavailable in Keychain.".into());
    }
    unsafe {
        let result = std::str::from_utf8(std::slice::from_raw_parts(data.cast(), len as usize))
            .map(str::to_owned)
            .map_err(|_| "Invalid token in Keychain.".into());
        SecKeychainItemFreeContent(null(), data);
        result
    }
}
pub fn write(value: Option<&str>) -> Result<(), String> {
    let mut item = null_mut();
    let old = found(null_mut(), null_mut(), &mut item);
    let code = unsafe {
        match (old, value) {
            (0, Some(v)) => {
                SecKeychainItemModifyAttributesAndData(item, null(), v.len() as _, v.as_ptr())
            }
            (0, None) => SecKeychainItemDelete(item),
            (MISSING, Some(v)) => SecKeychainAddGenericPassword(
                null(),
                SERVICE.len() as _,
                SERVICE.as_ptr(),
                ACCOUNT.len() as _,
                ACCOUNT.as_ptr(),
                v.len() as _,
                v.as_ptr(),
                null_mut(),
            ),
            (MISSING, None) => 0,
            _ => old,
        }
    };
    if !item.is_null() {
        unsafe { CFRelease(item.cast()) }
    }
    if code == 0 {
        Ok(())
    } else {
        Err("Could not update the Chirp token in Keychain.".into())
    }
}

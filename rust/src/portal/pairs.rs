use serde::Deserialize;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
const VAULT: (&[u8], &[u8]) = (b"io.github.letoan1.roost.vault", b"secrets");
const LEGACY: (&[u8], &[u8]) = (b"io.github.letoan1.roost.portal", b"devices");
const MISSING: i32 = -25300;
const DIGEST_LEN: usize = 64;
#[derive(Clone, Deserialize)]
pub(super) struct Pair {
    pub id: String,
    #[serde(rename = "tokenHash")]
    pub key: String,
    kind: String,
}
#[derive(Deserialize)]
struct Vault {
    #[serde(default, rename = "io.github.letoan1.roost.portal")]
    portal: String,
}
#[link(name = "Security", kind = "framework")]
extern "C" {
    fn SecKeychainFindGenericPassword(
        keychain: *const c_void,
        sl: u32,
        service: *const u8,
        al: u32,
        account: *const u8,
        len: *mut u32,
        data: *mut *mut c_void,
        item: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainItemFreeContent(attr: *const c_void, data: *mut c_void) -> i32;
}
fn read((service, account): (&[u8], &[u8])) -> Result<Option<Vec<u8>>, ()> {
    let mut len = 0;
    let mut ptr = null_mut();
    unsafe {
        let status = SecKeychainFindGenericPassword(
            null(),
            service.len() as _,
            service.as_ptr(),
            account.len() as _,
            account.as_ptr(),
            &mut len,
            &mut ptr,
            null_mut(),
        );
        if status == MISSING {
            return Ok(None);
        }
        if status != 0 || ptr.is_null() {
            return Err(());
        }
        let bytes = std::slice::from_raw_parts(ptr.cast(), len as usize).to_vec();
        SecKeychainItemFreeContent(null(), ptr);
        Ok(Some(bytes))
    }
}
pub(super) fn load() -> Result<Vec<Pair>, ()> {
    let data = if let Some(b) = read(VAULT)? {
        serde_json::from_slice::<Vault>(&b)
            .map_err(|_| ())?
            .portal
            .into_bytes()
    } else {
        read(LEGACY)?.unwrap_or_default()
    };
    parse(&data)
}
fn parse(data: &[u8]) -> Result<Vec<Pair>, ()> {
    if data.is_empty() {
        return Ok(Vec::new());
    }
    let pairs: Vec<Pair> = serde_json::from_slice(data).map_err(|_| ())?;
    Ok(pairs
        .into_iter()
        .filter(|p| {
            p.kind == "app"
                && !p.id.is_empty()
                && p.key.len() == DIGEST_LEN
                && p.key.bytes().all(|b| b.is_ascii_hexdigit())
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_includes_paired_apps_with_valid_psk_material() {
        let key = "f".repeat(64);
        let data = serde_json::json!([{"id":"app","tokenHash":key,"kind":"app"},{"id":"shortcut","tokenHash":key,"kind":"shortcut"},{"id":"invalid","tokenHash":"invalid","kind":"app"}]);
        let list = parse(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "app");
    }
}

use base64::{
    alphabet,
    engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD},
    engine::DecodePaddingMode,
    Engine,
};
use ring::signature::{UnparsedPublicKey, ED25519};

const PUBLIC_KEY: &str = "TLrf2JUE7j5OeWg+tTsJsJ+GWTF08PWzb29wxmpgdEM=";
const PREFIX: &str = "ROOST-";
const DOMAIN: &str = "roost-premium-v1:";
const SEPARATOR: char = '.';
const DECODER: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

fn decode(part: &str) -> Option<Vec<u8>> {
    DECODER
        .decode(part.replace('-', "+").replace('_', "/"))
        .ok()
}
fn verify_with(key: &str, public: &[u8]) -> Option<String> {
    let (name, signature) = key.trim().strip_prefix(PREFIX)?.split_once(SEPARATOR)?;
    let name = String::from_utf8(decode(name)?)
        .ok()
        .filter(|name| !name.is_empty())?;
    let msg = format!("{DOMAIN}{name}");
    UnparsedPublicKey::new(&ED25519, public)
        .verify(msg.as_bytes(), &decode(signature)?)
        .ok()?;
    Some(name)
}
pub fn owner(key: &str) -> Option<String> {
    verify_with(key, &STANDARD.decode(PUBLIC_KEY).ok()?)
}
#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ring::{
        rand::SystemRandom,
        signature::{Ed25519KeyPair, KeyPair},
    };
    fn pair() -> Ed25519KeyPair {
        let generated = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        Ed25519KeyPair::from_pkcs8(generated.as_ref()).unwrap()
    }
    #[test]
    fn verifies_swift_payload_and_binds_the_authority_and_exact_name() {
        let issuer = pair();
        let name = "Bé Ngọc 🌿";
        let encoded = URL_SAFE_NO_PAD.encode(name);
        let sig = issuer.sign(format!("{DOMAIN}{name}").as_bytes());
        let key = format!("{PREFIX}{encoded}.{s}", s = URL_SAFE_NO_PAD.encode(sig));
        assert_eq!(
            verify_with(&format!(" \n{key}\t"), issuer.public_key().as_ref()).as_deref(),
            Some(name)
        );
        assert!(owner(&key).is_none());
        assert!(verify_with(&key, pair().public_key().as_ref()).is_none());
        for invalid in [
            key.replace(&encoded, &URL_SAFE_NO_PAD.encode("Another name")),
            key.replacen(PREFIX, "NOTCH-", 1),
            format!("{key}."),
            format!("{PREFIX}.{}", URL_SAFE_NO_PAD.encode(sig)),
        ] {
            assert!(verify_with(&invalid, issuer.public_key().as_ref()).is_none())
        }
    }
}

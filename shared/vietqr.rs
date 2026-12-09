pub const QUICK: [(&str, i64); 4] = [
    ("50K", 50_000),
    ("100K", 100_000),
    ("200K", 200_000),
    ("500K", 500_000),
];

pub const BANKS: &[(&str, &str)] = &[
    ("Vietcombank", "970436"),
    ("VietinBank", "970415"),
    ("BIDV", "970418"),
    ("Agribank", "970405"),
    ("Techcombank", "970407"),
    ("MB Bank", "970422"),
    ("ACB", "970416"),
    ("VPBank", "970432"),
    ("TPBank", "970423"),
    ("Sacombank", "970403"),
    ("VIB", "970441"),
    ("HDBank", "970437"),
    ("SHB", "970443"),
    ("MSB", "970426"),
    ("OCB", "970448"),
    ("SeABank", "970440"),
    ("Eximbank", "970431"),
    ("LPBank", "970449"),
    ("Nam A Bank", "970428"),
    ("BVBank (Timo)", "970454"),
    ("Cake by VPBank", "546034"),
    ("PVcomBank", "970412"),
];

const MAX_FIELD_BYTES: usize = 99;
const MAX_AMOUNT_DIGITS: usize = 13;
const QR_FORMAT: &str = "000201";
const STATIC: &str = "010211";
const DYNAMIC: &str = "010212";
const BANK_ID: &str = "00";
const ACCOUNT_ID: &str = "01";
const BENEFICIARY_ID: &str = "01";
const TRANSFER_ID: &str = "38";
const NAPAS: &str = "0010A000000727";
const TRANSFER_TO_ACCOUNT: &str = "0208QRIBFTTA";
const VND: &str = "5303704";
const AMOUNT_ID: &str = "54";
const COUNTRY_AND_CHECKSUM: &str = "5802VN6304";
const CRC_POLYNOMIAL: u16 = 0x1021;
const CRC_HIGH_BIT: u16 = 0x8000;

fn field(tag: &str, value: &str) -> Option<String> {
    (value.len() <= MAX_FIELD_BYTES).then(|| format!("{tag}{:02}{value}", value.len()))
}

pub fn payload(bank: &str, account: &str, amount: &str) -> Option<String> {
    if !BANKS.iter().any(|(_, bin)| *bin == bank)
        || account.is_empty()
        || !account.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let recipient = field(BANK_ID, bank)? + &field(ACCOUNT_ID, account)?;
    let merchant = format!(
        "{NAPAS}{}{TRANSFER_TO_ACCOUNT}",
        field(BENEFICIARY_ID, &recipient)?
    );
    let (method, amount) = if amount.is_empty() {
        (STATIC, String::new())
    } else {
        if amount.len() > MAX_AMOUNT_DIGITS || !amount.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number = amount.parse::<u64>().ok()?;
        if number == 0 {
            return None;
        }
        (DYNAMIC, field(AMOUNT_ID, &number.to_string())?)
    };
    let text = format!(
        "{QR_FORMAT}{method}{}{VND}{amount}{COUNTRY_AND_CHECKSUM}",
        field(TRANSFER_ID, &merchant)?
    );
    let crc = text.bytes().fold(u16::MAX, |mut crc, byte| {
        crc ^= u16::from(byte) << u8::BITS;
        for _ in 0..u8::BITS {
            crc = if crc & CRC_HIGH_BIT != 0 {
                (crc << 1) ^ CRC_POLYNOMIAL
            } else {
                crc << 1
            };
        }
        crc
    });
    Some(format!("{text}{crc:04X}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reproduces_swift_and_rejects_invalid_fields() {
        assert_eq!(payload("970436","0012345678","").unwrap(), "00020101021138540010A00000072701240006970436011000123456780208QRIBFTTA53037045802VN63046FD0");
        assert_eq!(payload("970436","0012345678","050000").unwrap(), "00020101021238540010A00000072701240006970436011000123456780208QRIBFTTA53037045405500005802VN63046CED");
        for (acc, amount) in [
            ("", ""),
            ("12A", ""),
            ("12", "0"),
            ("12", "-2"),
            ("12", "1.5"),
            ("12", "99999999999999"),
        ] {
            assert!(payload("970436", acc, amount).is_none());
        }
        assert!(payload("970436", &"1".repeat(MAX_FIELD_BYTES), "").is_none());
        assert!(payload("000000", "12", "").is_none());
    }
}

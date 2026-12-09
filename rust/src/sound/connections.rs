use super::*;
use serde_json::Value;
use std::process::Command;

const TRANSPORT: u32 = u32::from_be_bytes(*b"tran");
const BLUETOOTH: u32 = u32::from_be_bytes(*b"blue");
const BLUETOOTH_LE: u32 = u32::from_be_bytes(*b"blea");
const USB: u32 = u32::from_be_bytes(*b"usb ");
const PROFILER: &str = "/usr/sbin/system_profiler";
const POWER: &str = "/usr/bin/pmset";
const CONTROLLERS: &str = "SPBluetoothDataType";
const CONNECTED: &str = "device_connected";
const MAIN_LEVEL: &str = "device_batteryLevelMain";
const LEFT_LEVEL: &str = "device_batteryLevelLeft";
const RIGHT_LEVEL: &str = "device_batteryLevelRight";
const PERCENT_MAX: u8 = 100;
struct Connection {
    device: u32,
    name: String,
    symbol: &'static str,
    level: Option<u8>,
}
thread_local! {static LAST:Cell<u32>=const{Cell::new(0)};}
pub(crate) unsafe fn start() {
    let device = default_device(OUTPUT);
    LAST.set(device);
    update_pet_route(device);
    AudioObjectAddPropertyListener(SYSTEM, &default_addr(OUTPUT), changed, null_mut());
}
extern "C" fn changed(_: u32, _: u32, _: *const Address, _: *mut c_void) -> i32 {
    unsafe {
        dispatch_async_f((&raw const _dispatch_main_q).cast(), null_mut(), observe);
    }
    0
}
fn symbol(transport: u32, name: &str) -> Option<&'static str> {
    if name.is_empty() || !matches!(transport, BLUETOOTH | BLUETOOTH_LE | USB) {
        return None;
    }
    let name = name.to_lowercase();
    Some(if name.contains("airpods max") {
        "airpodsmax"
    } else if name.contains("airpods pro") {
        "airpodspro"
    } else if name.contains("airpods") {
        "airpods"
    } else if name.contains("beats") {
        "beats.headphones"
    } else if transport == USB {
        "hifispeaker.fill"
    } else {
        "headphones"
    })
}
fn headphones(transport: u32, name: &str) -> bool {
    const SPEAKERS: [&str; 18] = [
        "speaker",
        "loa",
        "soundlink",
        "flip",
        "charge",
        "boombox",
        "boom",
        "xtreme",
        "go 3",
        "go 4",
        "pulse",
        "homepod",
        "sonos",
        "soundbar",
        "partybox",
        "megaboom",
        "wonderboom",
        "clip",
    ];
    const HEADSETS: [&str; 4] = ["headset", "headphone", "earphone", "tai nghe"];
    let n = name.to_lowercase();
    !n.is_empty()
        && !SPEAKERS.iter().any(|s| n.contains(s))
        && (matches!(transport, BLUETOOTH | BLUETOOTH_LE)
            || (transport == USB && HEADSETS.iter().any(|s| n.contains(s))))
}
unsafe fn update_pet_route(device: u32) {
    let transport = read::<u32>(device, Address::global(TRANSPORT)).unwrap_or_default();
    crate::pet::headphones(headphones(transport, &name(device)));
}
#[test]
fn speaker_and_headphone_props_follow_default_route() {
    assert!(headphones(BLUETOOTH, "AirPods"));
    assert!(!headphones(BLUETOOTH, "JBL Flip"));
    assert!(headphones(USB, "USB headset"));
    assert!(!headphones(USB, "audio interface"));
}
extern "C" fn observe(_: *mut c_void) {
    unsafe {
        let device = default_device(OUTPUT);
        if LAST.replace(device) == device {
            return;
        }
        let transport = read::<u32>(device, Address::global(TRANSPORT)).unwrap_or_default();
        let name = name(device);
        crate::pet::headphones(headphones(transport, &name));
        let Some(symbol) = symbol(transport, &name) else {
            return;
        };
        crate::pet::react(crate::pet::Reaction::Headphones);
        let mut connection = Connection {
            device,
            name,
            symbol,
            level: None,
        };
        std::thread::spawn(move || {
            connection.level = battery(&connection.name);
            dispatch_async_f(
                (&raw const _dispatch_main_q).cast(),
                Box::into_raw(Box::new(connection)).cast(),
                deliver,
            );
        });
    }
}
extern "C" fn deliver(context: *mut c_void) {
    unsafe {
        let connection = Box::from_raw(context.cast::<Connection>());
        if LAST.get() == connection.device && default_device(OUTPUT) == connection.device {
            crate::focus::show_device(&connection.name, connection.symbol, connection.level);
        }
    }
}
fn percent(value: &str) -> Option<u8> {
    value
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| *n <= PERCENT_MAX)
}
fn matching(a: &str, b: &str) -> bool {
    let a = a.trim().to_lowercase();
    let b = b.trim().to_lowercase();
    !a.is_empty() && !b.is_empty() && (a.contains(&b) || b.contains(&a))
}
fn profiler(bytes: &[u8], wanted: &str) -> Option<u8> {
    let root: Value = serde_json::from_slice(bytes).ok()?;
    for controller in root.get(CONTROLLERS)?.as_array()? {
        for device in controller
            .get(CONNECTED)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            for (name, props) in device.as_object().into_iter().flatten() {
                if matching(name, wanted) {
                    let read = |key: &str| props.get(key).and_then(Value::as_str).and_then(percent);
                    return read(MAIN_LEVEL).or_else(|| {
                        [read(LEFT_LEVEL), read(RIGHT_LEVEL)]
                            .into_iter()
                            .flatten()
                            .min()
                    });
                }
            }
        }
    }
    None
}
fn accessories(text: &str, wanted: &str) -> Option<u8> {
    for line in text.lines() {
        if let Some((name, rest)) = line
            .trim()
            .strip_prefix('-')
            .and_then(|l| l.split_once(" (id="))
        {
            if matching(name, wanted) {
                return rest
                    .split_once(')')
                    .and_then(|(_, s)| s.split_once('%'))
                    .and_then(|(s, _)| percent(s));
            }
        }
    }
    None
}
fn battery(name: &str) -> Option<u8> {
    Command::new(PROFILER)
        .args([
            CONTROLLERS,
            "-json",
            "-detailLevel",
            "basic",
            "-timeout",
            "5",
        ])
        .output()
        .ok()
        .filter(|r| r.status.success())
        .and_then(|r| profiler(&r.stdout, name))
        .or_else(|| {
            let r = Command::new(POWER).args(["-g", "accps"]).output().ok()?;
            accessories(std::str::from_utf8(&r.stdout).ok()?, name)
        })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connection_alerts_require_external_output_and_pick_the_correct_symbol() {
        assert_eq!(symbol(BLUETOOTH, "AirPods Pro"), Some("airpodspro"));
        assert_eq!(symbol(USB, "DAC"), Some("hifispeaker.fill"));
        assert_eq!(symbol(0, "Internal"), None);
    }
    #[test]
    fn battery_prefers_main_then_lower_ear_and_skips_charging_case() {
        let json=br#"{"SPBluetoothDataType":[{"device_connected":[{"Fixture AirPods":{"device_batteryLevelLeft":"23%","device_batteryLevelRight":"42%","device_batteryLevelCase":"1%"}}]}]}"#;
        assert_eq!(profiler(json, "fixture airpods"), Some(23));
        assert_eq!(
            accessories(" -Desk (id=123) 72%; present: true", "Desk"),
            Some(72)
        );
        assert_eq!(
            accessories(" -Desk (id=123) 72%; present: true", "Other"),
            None
        );
    }
}

use super::OutputDevice;
use crate::{gtk::*, language, push, ui};
use serde_json::Value;
use std::{process::Command, time::Duration};
const BLUETOOTH: &str = "bluetooth";
const USB: &str = "usb";
const BLUEZ: &str = "/org/bluez/";
const HEADPHONES: &str = "headphone";
const HEADSET: &str = "headset";
const BLUEZ_INTERFACE: &str = "org.bluez.Battery1";
const DURATION: Duration = Duration::from_millis(3500);
#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) struct Accessory {
    port: String,
    icon: &'static str,
    bluez: Option<String>,
}
pub(crate) fn accessory(item: &Value) -> Option<Accessory> {
    let props = &item["properties"];
    let id = item["name"].as_str().unwrap_or_default();
    let bus = props["device.bus"].as_str().unwrap_or_default();
    let api = props["device.api"].as_str().unwrap_or_default();
    let port = item["active_port"]
        .as_str()
        .or_else(|| item["active_port"]["name"].as_str())
        .unwrap_or_default();
    let wireless = bus == BLUETOOTH
        || api.starts_with("bluez")
        || id.starts_with("bluez_output.")
        || id.starts_with("bluez_sink.");
    let usb = bus == USB || id.starts_with("alsa_output.usb-");
    let wired = port.contains(HEADPHONES) || port.contains(HEADSET);
    if !wireless && !usb && !wired {
        return None;
    }
    let description = item["description"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    let headset =
        wired || wireless || description.contains(HEADSET) || description.contains(HEADPHONES);
    let bluez = ["api.bluez5.path", "bluez.path"]
        .iter()
        .filter_map(|k| props[k].as_str())
        .find(|s| s.starts_with(BLUEZ))
        .map(str::to_owned);
    Some(Accessory {
        port: port.to_owned(),
        icon: if headset {
            "audio-headphones-symbolic"
        } else {
            "audio-speakers-symbolic"
        },
        bluez,
    })
}
pub(crate) struct Event {
    label: String,
    icon: &'static str,
    battery: Option<f64>,
}
fn battery(path: &str) -> Option<f64> {
    let output = Command::new("busctl")
        .args([
            "--system",
            "--timeout=1s",
            "get-property",
            "org.bluez",
            path,
            BLUEZ_INTERFACE,
            "Percentage",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .strip_prefix("y ")?
        .parse::<u8>()
        .ok()?;
    (value <= 100).then_some(f64::from(value))
}
pub(crate) fn change(old: &OutputDevice, new: &OutputDevice) -> Option<Event> {
    let accessory = new.accessory.as_ref()?;
    if old.id == new.id && old.accessory.as_ref() == Some(accessory) {
        return None;
    }
    Some(Event {
        label: new.label.clone(),
        icon: accessory.icon,
        battery: accessory.bluez.as_deref().and_then(battery),
    })
}
extern "C" {
    fn g_idle_add(f: Idle, data: Obj) -> UInt;
}
pub(crate) fn queue(event: Event) {
    unsafe {
        g_idle_add(deliver, Box::into_raw(Box::new(event)).cast());
    }
}
unsafe extern "C" fn deliver(data: Obj) -> Int {
    let event = *Box::from_raw(data.cast::<Event>());
    if let Some(u) = ui() {
        let body = if language::vietnamese() {
            "Đã kết nối"
        } else {
            "Connected"
        };
        u.push.device(push::Card {
            id: Some("audio-device".into()),
            title: event.label,
            body: body.into(),
            icon: Some(event.icon.into()),
            tone: "blue".into(),
            progress: event.battery,
            open: None,
            urgent: false,
            duration: DURATION,
        });
    }
    FALSE
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn distinguishes_wired_ports_and_usb_from_internal_speakers() {
        assert!(accessory(&json!({"active_port":"analog-output-speaker"})).is_none());
        assert!(accessory(&json!({"active_port":{"name":"analog-output-headphones"}})).is_some());
        assert!(accessory(&json!({"name":"alsa_output.usb-fixture"})).is_some());
        assert!(accessory(&json!({"name":"bluez_output.fixture"})).is_some());
    }
}

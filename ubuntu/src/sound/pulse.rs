use serde_json::Value;
use std::io::{BufRead, BufReader};
#[cfg(target_os = "linux")]
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

const PACTL: &str = "pactl";
const RETRY: Duration = Duration::from_secs(3);
const JSON: [&str; 2] = ["--format", "json"];
const FULL_VOLUME: f64 = 65536.0;
pub(super) const MAX_PERCENT: u32 = 100;

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Device {
    pub accessory: Option<super::headphones::Accessory>,
    pub id: String,
    pub label: String,
    pub volume: u32,
    pub muted: bool,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Mixer {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub apps: Vec<Device>,
    pub default_output: String,
    pub default_input: String,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Output,
    Input,
    App,
}

impl Kind {
    fn target(self) -> &'static str {
        match self {
            Self::Output => "sink",
            Self::Input => "source",
            Self::App => "sink-input",
        }
    }
}

pub(super) enum Change {
    Select(Kind, String),
    Volume(Kind, String, u32),
    Mute(Kind, String, bool),
}

impl Change {
    fn apply(self) {
        let args = match self {
            Self::Select(Kind::App, _) => return,
            Self::Select(kind, id) => vec![format!("set-default-{}", kind.target()), id],
            Self::Volume(kind, id, value) => vec![
                format!("set-{}-volume", kind.target()),
                id,
                format!("{}%", value.min(MAX_PERCENT)),
            ],
            Self::Mute(kind, id, value) => vec![
                format!("set-{}-mute", kind.target()),
                id,
                u8::from(value).to_string(),
            ],
        };
        let _ = command().args(args).stdout(Stdio::null()).status();
    }
}

fn command() -> Command {
    let mut command = Command::new(PACTL);
    command.env("LC_ALL", "C").stderr(Stdio::null());
    command
}

fn query(args: &[&str]) -> Option<Value> {
    let result = command().args(JSON).args(args).output().ok()?;
    result.status.success().then_some(())?;
    serde_json::from_slice(&result.stdout).ok()
}

fn list(items: &Value, kind: Kind) -> Vec<Device> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let props = &item["properties"];
            if kind == Kind::Input
                && (props["device.class"] == "monitor"
                    || item["name"].as_str()?.ends_with(".monitor"))
            {
                return None;
            }
            let id = if kind == Kind::App {
                item["index"].as_u64()?.to_string()
            } else {
                item["name"].as_str()?.to_owned()
            };
            let label = if kind == Kind::App {
                props["application.name"]
                    .as_str()
                    .or(props["media.name"].as_str())
            } else {
                item["description"].as_str()
            }
            .unwrap_or(&id)
            .to_owned();
            let peak = item["volume"]
                .as_object()?
                .values()
                .filter_map(|v| v["value"].as_f64())
                .reduce(f64::max)?;
            Some(Device {
                accessory: if kind == Kind::Output { super::headphones::accessory(item) } else { None },
                id,
                label,
                volume: (peak * f64::from(MAX_PERCENT) / FULL_VOLUME).round() as u32,
                muted: item["mute"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

fn snapshot() -> Option<Mixer> {
    let devices = query(&["list"])?;
    let server = query(&["info"])?;
    Some(Mixer {
        outputs: list(&devices["sinks"], Kind::Output),
        inputs: list(&devices["sources"], Kind::Input),
        apps: list(&devices["sink_inputs"], Kind::App),
        default_output: server["default_sink_name"]
            .as_str()
            .unwrap_or_default()
            .into(),
        default_input: server["default_source_name"]
            .as_str()
            .unwrap_or_default()
            .into(),
    })
}

enum Event {
    Refresh,
    Disconnect,
    Apply(Change),
    Stop,
}

fn relevant(line: &str) -> bool {
    [
        " on sink #",
        " on source #",
        " on sink-input #",
        " on server #",
        " on card #",
    ]
    .iter()
    .any(|fragment| line.contains(fragment))
}

fn subscribe(tx: Sender<Event>, outputs_only: bool) -> Option<Child> {
    let mut subscribe = command();
    #[cfg(target_os = "linux")]
    unsafe {
        let parent = libc::getpid();
        subscribe.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            Ok(())
        });
    }
    let mut child = subscribe
        .arg("subscribe")
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let pipe = child.stdout.take()?;
    thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            let change = if outputs_only { line.contains(" on sink #") || line.contains(" on server #") } else { relevant(&line) };
            if change && tx.send(Event::Refresh).is_err() {
                return;
            }
        }
        let _ = tx.send(Event::Disconnect);
    });
    Some(child)
}

pub(crate) struct Connection {
    tx: Sender<Event>,
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.tx.send(Event::Stop);
    }
}

impl Connection {
    pub(super) fn apply(&self, change: Change) {
        let _ = self.tx.send(Event::Apply(change));
    }

    pub(super) fn open(update: impl Fn(Option<Mixer>) + Send + 'static) -> Self {
        Self::watch(update,false,snapshot)
    }
    pub(super) fn output(mut update:impl FnMut(Option<Device>)+Send+'static)->Self {
        Self::watch(move |state:Option<Mixer>| {
            let value=state.and_then(|m|m.outputs.into_iter().find(|d|d.id==m.default_output));
            update(value)
        },true,||{
            let sinks=query(&["list","sinks"])?;
            let server=query(&["info"])?;
            Some(Mixer{outputs:list(&sinks,Kind::Output),default_output:server["default_sink_name"].as_str()?.to_owned(),..Mixer::default()})
        })
    }
    fn watch(mut update:impl FnMut(Option<Mixer>)+Send+'static,outputs_only:bool,load:impl Fn()->Option<Mixer>+Send+'static)->Self{
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        thread::spawn(move || {
            let mut listener = subscribe(events.clone(),outputs_only);
            let mut refresh = true;
            loop {
                if refresh {
                    update(load());
                }
                refresh = false;
                let first = if listener.is_some() {
                    rx.recv().ok()
                } else {
                    match rx.recv_timeout(RETRY) {
                        Ok(event) => Some(event),
                        Err(mpsc::RecvTimeoutError::Disconnected) => None,
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            listener = subscribe(events.clone(),outputs_only);
                            refresh = true;
                            continue;
                        }
                    }
                };
                let Some(first) = first else { break };
                let mut batch = std::iter::once(first).chain(rx.try_iter()).peekable();
                let mut stop = false;
                while let Some(event) = batch.next() {
                    match event {
                        Event::Stop => {
                            stop = true;
                            break;
                        }
                        Event::Refresh => refresh = true,
                        Event::Apply(change) => {
                            if let (
                                Change::Volume(kind, id, _),
                                Some(Event::Apply(Change::Volume(next_kind, next_id, _))),
                            ) = (&change, batch.peek())
                            {
                                if kind == next_kind && id == next_id {
                                    continue;
                                }
                            }
                            change.apply();
                            refresh = true;
                        }
                        Event::Disconnect => {
                            if let Some(mut child) = listener.take() {
                                let _ = child.wait();
                            }
                            refresh = true;
                        }
                    }
                }
                if stop {
                    break;
                }
            }
            if let Some(mut child) = listener {
                let _ = child.kill();
                let _ = child.wait();
            }
        });
        Self { tx }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitors_and_client_probes_are_excluded() {
        let items = serde_json::json!([{"name":"speaker.monitor"}, {"name":"mic", "description":"Desk Mic","volume":{"mono":{"value":32768}}}]);
        let input = list(&items, Kind::Input);
        assert_eq!(input.len(), 1);
        assert_eq!(input[0].volume, 50);
        assert!(!relevant("Event 'new' on client #499"));
        assert!(relevant("Event 'change' on sink-input #28"));
    }
}

use super::{model, now};
use serde_json::{json, Value};
use std::{
    os::unix::process::ExitStatusExt,
    path::Path,
    process::Command,
    sync::atomic::{AtomicI32, Ordering},
};

pub(super) const ACTION: &str = "live";
const RUN: &str = "run";
const CHILD_ID: &str = "ROOST_LIVE_ID";
const USAGE: &str = "notch live start TITLE [--id ID] [--state TEXT] [--value TEXT] [--progress N] [--eta TIME] [--open URL]\nnotch live update|end --id ID [OPTIONS]\nnotch live clear [--id ID]\nnotch live run [TITLE] [OPTIONS] -- COMMAND [ARGS...]";
const MISSING_EXECUTABLE: i32 = 127;
const SIGNAL_EXIT: i32 = 128;
const RUN_STALE_SECONDS: u32 = 12 * 3600;
static CHILD: AtomicI32 = AtomicI32::new(0);

extern "C" fn forward(signal: i32) {
    let pid = CHILD.load(Ordering::Relaxed);
    if pid > 0 {
        unsafe {
            libc::kill(pid, signal);
        }
    }
}
fn ident() -> String {
    format!(
        "{:x}-{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}
fn send(msg: &Value) -> Result<(), String> {
    crate::push::send(ACTION, &msg.to_string())
}
fn wrap(args: &[String]) -> Result<i32, String> {
    let split = args
        .iter()
        .position(|s| s == "--")
        .ok_or("live run needs -- COMMAND")?;
    let command = &args[split + 1..];
    let executable = command.first().ok_or("live run needs a command after --")?;
    let begin = now();
    let mut msg = model::command::parse("start", &args[..split], begin).or_else(|e| {
        if e != "live start needs a title" {
            return Err(e);
        }
        let title = Path::new(executable)
            .file_name()
            .and_then(|p| p.to_str())
            .unwrap_or(executable);
        let mut opts = vec![title.to_string()];
        opts.extend_from_slice(&args[..split]);
        model::command::parse("start", &opts, begin)
    })?;
    let id = msg["id"].as_str().map(str::to_owned).unwrap_or_else(ident);
    msg["id"] = json!(id);
    msg["since"] = json!(begin);
    if msg["icon"].is_null() {
        msg["icon"] = json!("terminal.fill");
    }
    if msg["stale"].is_null() {
        msg["stale"] = json!(RUN_STALE_SECONDS);
    }
    if msg["state"].is_null() {
        msg["state"] = json!(command.join(" "));
    }
    let _ = send(&msg);
    let status = match Command::new(executable)
        .args(&command[1..])
        .env(CHILD_ID, &id)
        .spawn()
    {
        Ok(mut process) => {
            CHILD.store(process.id() as i32, Ordering::Relaxed);
            for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                unsafe {
                    libc::signal(sig, forward as *const () as libc::sighandler_t);
                }
            }
            let status = process.wait().map_err(|e| e.to_string())?;
            CHILD.store(0, Ordering::Relaxed);
            status
                .code()
                .unwrap_or_else(|| SIGNAL_EXIT + status.signal().unwrap_or(0))
        }
        Err(e) => {
            eprintln!("{executable}: {e}");
            MISSING_EXECUTABLE
        }
    };
    let _ = send(
        &json!({"action":"end","id":id,"exit_code":status,"elapsed":now()-begin,
                        "tone":if status == 0 {"green"} else {"red"}}),
    );
    Ok(status)
}
fn execute(args: &[String]) -> Result<i32, String> {
    let Some((action, opts)) = args.split_first() else {
        println!("{USAGE}");
        return Ok(0);
    };
    if action == "--help" {
        println!("{USAGE}");
        return Ok(0);
    }
    if action == RUN {
        return wrap(opts);
    }
    let mut msg = model::command::parse(action, opts, now())?;
    let generated = action == "start" && msg["id"].as_str().unwrap_or("").is_empty();
    if generated {
        msg["id"] = json!(ident());
    }
    send(&msg)?;
    if generated {
        println!("{}", msg["id"].as_str().unwrap_or_default());
    }
    Ok(0)
}
pub(crate) fn run() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    (args.next().as_deref() == Some(ACTION)).then(|| {
        execute(&args.collect::<Vec<_>>()).unwrap_or_else(|error| {
            eprintln!("{error}");
            1
        })
    })
}

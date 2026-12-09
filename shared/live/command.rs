use serde_json::{json, Value};

const MINUTE: f64 = 60.;
const HOUR: f64 = 3600.;
const UNIX_THRESHOLD: f64 = 1_000_000_000.;
const CLOCK_GRACE: f64 = 60.;

fn finite(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}
fn eta(input: &str, now: f64) -> Option<f64> {
    let text = input.trim().to_lowercase();
    if text.is_empty() || text == "none" {
        return Some(0.);
    }
    if let Some(n) = finite(&text).filter(|n| *n >= 0.) {
        return Some(if n > UNIX_THRESHOLD {
            n
        } else {
            now + n * MINUTE
        });
    }
    if let Some((hour, minute)) = text.split_once(':') {
        let h: i32 = hour.parse().ok()?;
        let m: i32 = minute.parse().ok()?;
        if !(0..24).contains(&h) || !(0..60).contains(&m) {
            return None;
        }
        unsafe {
            let seconds = now as libc::time_t;
            let mut local = std::mem::MaybeUninit::<libc::tm>::uninit();
            if libc::localtime_r(&seconds, local.as_mut_ptr()).is_null() {
                return None;
            }
            let mut t = local.assume_init();
            t.tm_hour = h;
            t.tm_min = m;
            t.tm_sec = 0;
            t.tm_isdst = -1;
            let mut epoch = libc::mktime(&mut t);
            if (epoch as f64) < now - CLOCK_GRACE {
                t.tm_mday += 1;
                t.tm_isdst = -1;
                epoch = libc::mktime(&mut t);
            }
            return (epoch >= 0).then_some(epoch as f64);
        }
    }
    let mut total = 0.;
    let mut start = 0;
    for (offset, ch) in text.char_indices() {
        if ch.is_ascii_digit() || ch == '.' {
            continue;
        }
        let n = finite(&text[start..offset])?;
        total += n * match ch {
            'h' | 'g' => HOUR,
            'm' | 'p' => MINUTE,
            's' => 1.,
            _ => return None,
        };
        start = offset + ch.len_utf8();
    }
    (start == text.len() && total.is_finite()).then_some(now + total)
}

pub fn parse(action: &str, args: &[String], now: f64) -> Result<Value, String> {
    if !matches!(action, "start" | "update" | "end" | "clear") {
        return Err(format!("unknown live action {action}"));
    }
    let mut msg = json!({"action":action});
    let mut words = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let Some(flag) = arg.strip_prefix("--").filter(|s| !s.is_empty()) else {
            words.push(arg.as_str());
            continue;
        };
        let (key, inline) = flag
            .split_once('=')
            .map_or((flag, None), |(k, v)| (k, Some(v)));
        if matches!(key, "quiet" | "alert") {
            msg[key] = true.into();
            continue;
        }
        if !matches!(
            key,
            "id" | "state"
                | "value"
                | "progress"
                | "eta"
                | "icon"
                | "tone"
                | "open"
                | "app"
                | "stale"
                | "dismiss"
        ) {
            return Err(format!("unknown option --{key}"));
        }
        let v = inline
            .or_else(|| it.next().map(String::as_str))
            .ok_or_else(|| format!("--{key} needs a value"))?;
        msg[key] = match key {
            "eta" => eta(v, now)
                .filter(|n| n.is_finite())
                .ok_or("invalid ETA")?
                .into(),
            "progress" if v == "none" || v.is_empty() => (-1.).into(),
            "progress" => finite(v.trim_end_matches('%'))
                .ok_or("invalid progress")?
                .clamp(0., 100.)
                .into(),
            "stale" | "dismiss" => finite(v)
                .filter(|n| *n >= 0.)
                .ok_or("invalid duration")?
                .into(),
            "tone" if !matches!(v, "green" | "blue" | "yellow" | "red") => {
                return Err("invalid tone".into())
            }
            _ => v.into(),
        };
    }
    let title = words.join(" ");
    if !title.trim().is_empty() {
        msg["title"] = title.trim().into();
    }
    if action == "start" && msg["title"].is_null() {
        return Err("live start needs a title".into());
    }
    if matches!(action, "update" | "end") && msg["id"].as_str().unwrap_or_default().is_empty() {
        return Err("live update and end need --id".into());
    }
    Ok(msg)
}

#[test]
fn parses_eta_and_explicit_clears() {
    assert_eq!(eta("1h30m", 100.), Some(5500.));
    assert_eq!(eta("4p", 100.), Some(340.));
    assert_eq!(eta("18:65", 100.), None);
    let args = ["--id", "build", "--progress=none", "--eta", "none"].map(str::to_owned);
    let msg = parse("update", &args, 123.).unwrap();
    assert_eq!(msg["progress"], -1.);
    assert_eq!(msg["eta"], 0.);
}

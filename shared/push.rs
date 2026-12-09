use std::time::Duration;

const MAX_DURATION: f64 = 3600.;
const PROGRESS_DURATION: f64 = 30.;
const DEFAULT_DURATION: f64 = 6.;
const COMPLETE: f64 = 100.;
const TITLE_LIMIT: usize = 120;
const BODY_LIMIT: usize = 300;
const ID_LIMIT: usize = 80;

#[derive(Debug, PartialEq)]
pub(super) enum Request {
    Clear(String),
    Show(Card),
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Card {
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub icon: Option<String>,
    pub tone: String,
    pub progress: Option<f64>,
    pub open: Option<String>,
    pub urgent: bool,
    pub duration: Duration,
}

fn number(flag: &str, value: &str) -> Result<f64, String> {
    value
        .trim_end_matches('%')
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{flag} requires a finite number"))
}

pub(super) fn parse(args: &[String]) -> Result<Request, String> {
    let mut args = args.iter();
    let mut card = Card::default();
    let mut words = Vec::new();
    let mut clear = false;
    let mut duration = None;
    while let Some(arg) = args.next() {
        let Some(option) = arg.strip_prefix("--").filter(|s| !s.is_empty()) else {
            words.push(arg.as_str());
            continue;
        };
        let (flag, inline) = option
            .split_once('=')
            .map_or((option, None), |(f, v)| (f, Some(v)));
        let mut value = || {
            inline
                .or_else(|| args.next().map(String::as_str))
                .ok_or_else(|| format!("missing value for --{flag}"))
        };
        match flag {
            "clear" => clear = true,
            "urgent" => card.urgent = true,
            "body" => card.body = value()?.chars().take(BODY_LIMIT).collect(),
            "id" => {
                card.id = Some(value()?.chars().take(ID_LIMIT).collect())
                    .filter(|s: &String| !s.is_empty())
            }
            "icon" => card.icon = Some(value()?.to_owned()),
            "open" => card.open = Some(value()?.to_owned()),
            "progress" => card.progress = Some(number(flag, value()?)?.clamp(0., COMPLETE)),
            "duration" => duration = Some(number(flag, value()?)?),
            "tone" => {
                let tone = value()?;
                if !matches!(tone, "red" | "green" | "yellow" | "blue") {
                    return Err("tone must be red, green, yellow or blue".into());
                }
                card.tone = tone.to_owned();
            }
            _ => return Err(format!("unknown option --{flag}")),
        }
    }
    if clear {
        return card
            .id
            .map(Request::Clear)
            .ok_or_else(|| "--clear requires --id".into());
    }
    card.title = words.join(" ").trim().chars().take(TITLE_LIMIT).collect();
    if card.title.is_empty() {
        return Err("a push notification needs a title".into());
    }
    let done = card.progress == Some(COMPLETE);
    if card.tone.is_empty() {
        card.tone = if done { "green" } else { "blue" }.into();
    }
    let seconds = duration.unwrap_or(if card.progress.is_some() && !done {
        PROGRESS_DURATION
    } else {
        DEFAULT_DURATION
    });
    card.duration = Duration::from_secs_f64(if seconds <= 0. {
        MAX_DURATION
    } else {
        seconds.min(MAX_DURATION)
    });
    Ok(Request::Show(card))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(args: &str) -> Result<Request, String> {
        parse(
            &args
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }
    #[test]
    fn follows_swift_progress_clear_and_expiry() {
        let Request::Show(card) = request("Build complete --progress=120% --id job").unwrap()
        else {
            panic!()
        };
        assert_eq!(
            (
                card.title.as_str(),
                card.tone.as_str(),
                card.duration.as_secs()
            ),
            ("Build complete", "green", 6)
        );
        assert_eq!(
            request("--clear --id job"),
            Ok(Request::Clear("job".into()))
        );
        assert!(request("--clear").is_err());
        assert!(request("Build --progress NaN").is_err());
        assert!(request("Build --tone pink").is_err());
        let Request::Show(card) = request("Build --duration 0 --urgent").unwrap() else {
            panic!()
        };
        assert!(card.urgent);
        assert_eq!(card.duration.as_secs(), 3600);
    }
}

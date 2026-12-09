use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

pub const DEFAULT_URL: &str = "https://chirp-two-bay.vercel.app";
const STATUS: &str = "/api/roost/status";
const CARDS: &str = "/api/roost/cards?limit=20";
const REVIEWS: &str = "/api/roost/review";
const MAX_BATCH: usize = 100;
const PRIVATE: u32 = 0o600;
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub card_id: i64,
    pub due: Option<String>,
    pub lemma: String,
    pub ipa: Option<String>,
    pub meaning_vi: String,
    pub sentence: Option<String>,
    pub stage_label: Option<String>,
    pub hard: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub card_id: i64,
    pub remembered: bool,
    pub reviewed_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub due: u32,
    pub streak: u32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Offline {
    pub summary: Option<Summary>,
    pub cards: Vec<Card>,
    pub queue: Vec<Review>,
}
pub fn load(path: &Path) -> io::Result<Offline> {
    match File::open(path) {
        Ok(f) => Ok(serde_json::from_reader(f)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Offline::default()),
        Err(e) => Err(e),
    }
}
impl Offline {
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let temp = parent.join(format!(
            ".chirp.{}.{}.tmp",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE)
            .open(&temp)?;
        let outcome = (|| {
            serde_json::to_writer(&mut f, self)?;
            f.sync_all()?;
            fs::rename(&temp, path)?;
            File::open(parent)?.sync_all()
        })();
        if outcome.is_err() {
            let _ = fs::remove_file(temp);
        }
        outcome
    }
    pub fn answer(
        &mut self,
        id: i64,
        remembered: bool,
        reviewed_at: String,
        seconds: Option<u32>,
    ) -> bool {
        if !self.cards.iter().any(|c| c.card_id == id) {
            return false;
        }
        self.cards.retain(|c| c.card_id != id);
        self.queue.push(Review {
            card_id: id,
            remembered,
            reviewed_at,
            seconds,
        });
        if let Some(s) = &mut self.summary {
            s.due = s.due.saturating_sub(1)
        }
        true
    }
}
pub fn endpoint(base: &str, path: &str) -> Result<String, String> {
    let bad = || "Enter an HTTPS server address (HTTP is allowed on localhost).".to_owned();
    let base = base.trim().trim_end_matches('/');
    if !base.is_ascii()
        || base
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
        || base.contains(['\\', '?', '#', '"', '@'])
    {
        return Err(bad());
    }
    let (scheme, rest) = base.split_once("://").ok_or_else(bad)?;
    let authority = rest.split('/').next().ok_or_else(bad)?;
    let (host, port) = authority.split_once(':').unwrap_or((authority, ""));
    if host.is_empty()
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        || authority.contains(':') && port.parse::<u16>().is_err()
    {
        return Err(bad());
    }
    if scheme != "https" && !(scheme == "http" && (host == "localhost" || host == "127.0.0.1")) {
        return Err(bad());
    }
    Ok(format!("{base}{path}"))
}
fn request(base: &str, token: &str, path: &str, data: Option<Value>) -> Result<Value, String> {
    let url = endpoint(base, path)?;
    if token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
    {
        return Err("Invalid Chirp token.".into());
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args([
        "--disable",
        "--silent",
        "--globoff",
        "--max-time",
        "10",
        "--max-filesize",
        "4194304",
        "--write-out",
        "\n%{http_code}",
        "--config",
        "-",
        "--url",
        &url,
    ]);
    if let Some(body) = &data {
        cmd.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            &body.to_string(),
        ]);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Could not start the network client.")?;
    let write = child
        .stdin
        .take()
        .ok_or("Missing request stream.")?
        .write_all(
            format!(
            "header = \"Authorization: Bearer {token}\"\nheader = \"Accept: application/json\"\n"
        )
            .as_bytes(),
        );
    let out = child
        .wait_with_output()
        .map_err(|_| "Could not reach Chirp.")?;
    write.map_err(|_| "Could not reach Chirp.")?;
    if !out.status.success() {
        return Err("Could not reach Chirp.".into());
    }
    let split = out
        .stdout
        .iter()
        .rposition(|&b| b == b'\n')
        .ok_or("Invalid server response.")?;
    let code = std::str::from_utf8(&out.stdout[split + 1..])
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or("Invalid HTTP status.")?;
    match code {
        200..=299 => serde_json::from_slice(&out.stdout[..split])
            .map_err(|_| "Invalid Chirp response.".into()),
        401 | 403 => Err("The token is invalid or revoked.".into()),
        _ => Err(format!("Chirp returned HTTP {code}.")),
    }
}
#[derive(Deserialize)]
struct Cards {
    cards: Vec<Card>,
}
#[derive(Deserialize)]
struct Reply {
    results: Vec<Ack>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Ack {
    card_id: i64,
    ok: bool,
}
pub fn synchronize(
    base: &str,
    token: &str,
    state: &mut Offline,
    mut persist: impl FnMut(&Offline) -> io::Result<()>,
) -> Result<(), String> {
    let invalid = |_: serde_json::Error| "Invalid Chirp response.".to_owned();
    let save = |_: io::Error| "Could not save Chirp data.".to_owned();
    while !state.queue.is_empty() {
        let batch = &state.queue[..MAX_BATCH.min(state.queue.len())];
        let reply: Reply = serde_json::from_value(request(
            base,
            token,
            REVIEWS,
            Some(json!({"results":batch})),
        )?)
        .map_err(invalid)?;
        let accepted: HashSet<_> = reply
            .results
            .into_iter()
            .filter(|r| r.ok && batch.iter().any(|q| q.card_id == r.card_id))
            .map(|r| r.card_id)
            .collect();
        if accepted.is_empty() {
            break;
        }
        let mut next = state.clone();
        next.queue.retain(|q| !accepted.contains(&q.card_id));
        persist(&next).map_err(save)?;
        *state = next;
    }
    let summary: Summary =
        serde_json::from_value(request(base, token, STATUS, None)?).map_err(invalid)?;
    let fresh: Cards =
        serde_json::from_value(request(base, token, CARDS, None)?).map_err(invalid)?;
    let mut seen: HashSet<_> = state.queue.iter().map(|q| q.card_id).collect();
    let cards = fresh
        .cards
        .into_iter()
        .filter(|c| seen.insert(c.card_id))
        .collect();
    let next = Offline {
        summary: Some(summary),
        cards,
        queue: state.queue.clone(),
    };
    persist(&next).map_err(save)?;
    *state = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::thread;
    #[test]
    fn private_endpoints_require_local_http_or_https() {
        for invalid in [
            "http://example.org",
            "http://localhost.example",
            "http://localhost@public",
            "https://example.org/?q=x",
            "https://127.0.0.1:bad",
            "http://localhost\\@outside",
            "file:///etc",
        ] {
            assert!(endpoint(invalid, STATUS).is_err());
        }
        assert_eq!(
            endpoint(" http://127.0.0.1:8732/ ", CARDS).unwrap(),
            "http://127.0.0.1:8732/api/roost/cards?limit=20"
        );
    }
    #[test]
    fn cached_answers_survive_restart_and_only_acknowledged_results_leave() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let fixture = |id| json!({"cardId":id,"lemma":"forest","meaningVi":"rừng"});
        let cards = json!({"cards":[fixture(1),fixture(2)]});
        let server = thread::spawn(move || {
            for (method, path, payload) in [
                ("GET", STATUS, json!({"due":2,"streak":3})),
                ("GET", CARDS, cards.clone()),
                (
                    "POST",
                    REVIEWS,
                    json!({"results":[{"cardId":1,"ok":true},{"cardId":2,"ok":false}]}),
                ),
                ("POST", REVIEWS, json!({"results":[]})),
                ("GET", STATUS, json!({"due":1,"streak":4})),
                ("GET", CARDS, json!({"cards":[cards["cards"][1]]})),
            ] {
                let (mut sock, _) = listener.accept().unwrap();
                let mut r = BufReader::new(sock.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                assert!(line.starts_with(&format!("{method} {path} ")));
                let mut headers = Vec::new();
                loop {
                    line.clear();
                    r.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    headers.push(line.trim().to_owned());
                }
                assert!(headers
                    .iter()
                    .any(|h| h == "Authorization: Bearer chirp_fake"));
                if method == "POST" {
                    let n = headers
                        .iter()
                        .find_map(|h| {
                            h.to_lowercase()
                                .strip_prefix("content-length: ")?
                                .parse::<usize>()
                                .ok()
                        })
                        .unwrap();
                    let mut body = vec![0; n];
                    r.read_exact(&mut body).unwrap();
                    let decoded: Value = serde_json::from_slice(&body).unwrap();
                    assert_eq!(decoded["results"][0]["reviewedAt"], "2026-12-09T01:02:03Z");
                }
                let data = payload.to_string();
                write!(
                    sock,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{data}",
                    data.len()
                )
                .unwrap();
            }
        });
        let dir = std::env::temp_dir().join(format!(
            "notch-chirp-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let path = dir.join("cache.json");
        let mut c = load(&path).unwrap();
        synchronize(&base, "chirp_fake", &mut c, |u| u.save(&path)).unwrap();
        assert_eq!(c.cards.len(), 2);
        for id in [1, 2] {
            assert!(c.answer(id, id == 1, "2026-12-09T01:02:03Z".into(), Some(5)));
        }
        assert!(!c.answer(1, false, "ignored".into(), None));
        c.save(&path).unwrap();
        let mut reloaded = load(&path).unwrap();
        assert_eq!(reloaded.queue, c.queue);
        synchronize(&base, "chirp_fake", &mut reloaded, |u| u.save(&path)).unwrap();
        server.join().unwrap();
        let final_state = load(&path).unwrap();
        assert_eq!(final_state.queue.len(), 1);
        assert_eq!(final_state.queue[0].card_id, 2);
        assert!(final_state.cards.is_empty());
        assert_eq!(final_state.summary.unwrap().streak, 4);
        fs::remove_dir_all(dir).unwrap();
    }
}

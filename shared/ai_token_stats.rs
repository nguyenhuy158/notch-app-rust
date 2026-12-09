use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Copy, Clone, Default, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}
impl Tokens {
    pub fn total(self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_write)
            .saturating_add(self.cache_read)
    }
    fn add(&mut self, t: Self) {
        self.input = self.input.saturating_add(t.input);
        self.output = self.output.saturating_add(t.output);
        self.cache_write = self.cache_write.saturating_add(t.cache_write);
        self.cache_read = self.cache_read.saturating_add(t.cache_read);
    }
}
#[derive(Copy, Clone, Eq, PartialEq)]
pub enum Provider {
    Claude,
    Codex,
}
#[derive(Default, Clone, Debug)]
pub struct Summary {
    pub today: Tokens,
    pub week: Tokens,
    pub cost_today: Option<f64>,
    pub cost_week: Option<f64>,
    pub partial: bool,
}
const TYPE: &str = "type";
const ASSISTANT: &str = "assistant";
const MESSAGE: &str = "message";
const MODEL: &str = "model";
const USAGE: &str = "usage";
const INPUT_TOKENS: &str = "input_tokens";
const OUTPUT_TOKENS: &str = "output_tokens";
const CACHE_WRITE_TOKENS: &str = "cache_creation_input_tokens";
const CACHE_READ_TOKENS: &str = "cache_read_input_tokens";
const CACHED_INPUT_TOKENS: &str = "cached_input_tokens";
const ID: &str = "id";
const REQUEST_ID: &str = "requestId";
const PAYLOAD: &str = "payload";
const INFO: &str = "info";
const TOTAL_USAGE: &str = "total_token_usage";
const TIMESTAMP: &str = "timestamp";
const DEFAULT_CODEX_MODEL: &str = "gpt";
const UNKNOWN_MODEL: &str = "?";
const TURN_CONTEXT: &str = "turn_context";
const ONE_MILLION: f64 = 1_000_000.;
const CACHE_WRITE_MULTIPLIER: f64 = 1.25;
const WEEK_DAYS: i32 = 7;
const SESSION_EXT: &str = "jsonl";
const SYNTHETIC: &str = "<synthetic>";
const PRICE_TABLE: &[(&str, [f64; 3])] = &[
    ("fable-5-2", [8., 40., 0.2]),
    ("mythos-5-2", [8., 40., 0.2]),
    ("fable", [10., 50., 1.]),
    ("mythos", [10., 50., 1.]),
    ("opus-5-5", [4., 20., 0.2]),
    ("opus-5", [5., 25., 0.5]),
    ("opus-4-8", [5., 25., 0.5]),
    ("opus-4-7", [5., 25., 0.5]),
    ("opus-4-6", [5., 25., 0.5]),
    ("opus-4-5", [5., 25., 0.5]),
    ("opus-4", [15., 75., 1.5]),
    ("sonnet-5-5", [2., 10., 0.1]),
    ("sonnet-5", [2., 10., 0.2]),
    ("sonnet-4", [3., 15., 0.3]),
    ("haiku-5-5", [0.1, 0.5, 0.01]),
    ("haiku-4-5", [1., 5., 0.1]),
    ("haiku-3-5", [0.8, 4., 0.08]),
];
type Buckets = HashMap<(i32, String), Tokens>;
type Parser = fn(&str) -> Option<f64>;
fn local_time(at: i64) -> Option<libc::tm> {
    unsafe {
        let mut tm = std::mem::zeroed();
        (!libc::localtime_r(&at, &mut tm).is_null()).then_some(tm)
    }
}
fn day(tm: &libc::tm) -> i32 {
    tm.tm_year * 1000 + tm.tm_yday
}
fn date(record: &Value, parse: Parser) -> Option<i32> {
    local_time(parse(record.get(TIMESTAMP)?.as_str()?)? as i64).map(|tm| day(&tm))
}
fn num(v: &Value, key: &str) -> u64 {
    v[key].as_u64().unwrap_or_default()
}
fn parse_file(file: File, provider: Provider, parse: Parser) -> Buckets {
    let mut buckets = Buckets::new();
    let mut latest = HashMap::new();
    let mut previous = Tokens::default();
    let mut model = DEFAULT_CODEX_MODEL.to_string();
    let mut input = BufReader::new(file);
    let mut line = Vec::new();
    loop {
        line.clear();
        if !matches!(input.read_until(b'\n', &mut line), Ok(n) if n>0) {
            break;
        }
        let needles: &[&[u8]] = match provider {
            Provider::Claude => &[br#""usage""#],
            Provider::Codex => &[br#""turn_context""#, br#""total_token_usage""#],
        };
        if !needles
            .iter()
            .any(|n| line.windows(n.len()).any(|w| w == *n))
        {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        match provider {
            Provider::Claude => {
                if v[TYPE] != ASSISTANT {
                    continue;
                }
                let m = &v[MESSAGE];
                let model = m[MODEL].as_str().unwrap_or(UNKNOWN_MODEL);
                let Some(at) = date(&v, parse) else { continue };
                if !m[USAGE].is_object() || model == SYNTHETIC {
                    continue;
                }
                let u = &m[USAGE];
                let t = Tokens {
                    input: num(u, INPUT_TOKENS),
                    output: num(u, OUTPUT_TOKENS),
                    cache_write: num(u, CACHE_WRITE_TOKENS),
                    cache_read: num(u, CACHE_READ_TOKENS),
                };
                let k = (at, model.to_ascii_lowercase());
                if let Some(id) = m[ID].as_str() {
                    latest.insert(
                        (
                            id.to_owned(),
                            v[REQUEST_ID].as_str().unwrap_or_default().to_owned(),
                        ),
                        (k, t),
                    );
                } else {
                    buckets.entry(k).or_default().add(t);
                }
            }
            Provider::Codex => {
                let p = &v[PAYLOAD];
                if v[TYPE] == TURN_CONTEXT {
                    if let Some(m) = p[MODEL].as_str() {
                        model = m.to_owned();
                    }
                    continue;
                }
                let u = &p[INFO][TOTAL_USAGE];
                let Some(at) = date(&v, parse) else { continue };
                if !u.is_object() {
                    continue;
                }
                let cached = num(u, CACHED_INPUT_TOKENS);
                let curr = Tokens {
                    input: num(u, INPUT_TOKENS).saturating_sub(cached),
                    output: num(u, OUTPUT_TOKENS),
                    cache_read: cached,
                    ..Default::default()
                };
                let delta = Tokens {
                    input: curr.input.saturating_sub(previous.input),
                    output: curr.output.saturating_sub(previous.output),
                    cache_read: curr.cache_read.saturating_sub(previous.cache_read),
                    ..Default::default()
                };
                previous = curr;
                if delta.total() > 0 {
                    buckets.entry((at, model.clone())).or_default().add(delta);
                }
            }
        }
    }
    for (k, t) in latest.into_values() {
        buckets.entry(k).or_default().add(t);
    }
    buckets
}
#[derive(Default)]
pub struct Cache {
    files: HashMap<PathBuf, (u64, SystemTime, Buckets)>,
}
impl Cache {
    pub fn scan(&mut self, root: &Path, provider: Provider, now: i64, parse: Parser) -> Summary {
        let mut result = Summary::default();
        let Some(mut tm) = local_time(now) else {
            return result;
        };
        let today = day(&tm);
        let mut week = HashSet::new();
        tm.tm_hour = 0;
        tm.tm_min = 0;
        tm.tm_sec = 0;
        tm.tm_isdst = -1;
        let mut cutoff = now;
        for _ in 0..WEEK_DAYS {
            tm.tm_isdst = -1;
            cutoff = unsafe { libc::mktime(&mut tm) };
            week.insert(day(&tm));
            tm.tm_mday -= 1;
        }
        let mut dirs = vec![root.to_owned()];
        let mut seen = HashSet::new();
        while let Some(dir) = dirs.pop() {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for e in entries.flatten() {
                if e.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let Ok(kind) = e.file_type() else { continue };
                let p = e.path();
                if kind.is_dir() {
                    dirs.push(p);
                    continue;
                }
                if !kind.is_file() || !p.extension().is_some_and(|s| s == SESSION_EXT) {
                    continue;
                }
                let Ok(meta) = e.metadata() else { continue };
                let Ok(modified) = meta.modified() else {
                    continue;
                };
                if modified
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    < cutoff.max(0) as u64
                {
                    continue;
                }
                seen.insert(p.clone());
                if !self
                    .files
                    .get(&p)
                    .is_some_and(|(n, t, _)| *n == meta.len() && *t == modified)
                {
                    let Ok(f) = File::open(&p) else { continue };
                    let data = parse_file(f, provider, parse);
                    self.files.insert(p.clone(), (meta.len(), modified, data));
                }
                for ((at, model), tokens) in &self.files[&p].2 {
                    if !week.contains(at) {
                        continue;
                    }
                    result.week.add(*tokens);
                    if *at == today {
                        result.today.add(*tokens);
                    }
                    let price = (provider == Provider::Claude)
                        .then(|| PRICE_TABLE.iter().find(|(k, _)| model.contains(k)))
                        .flatten();
                    if let Some((_, [input, output, read])) = price {
                        let cost = (tokens.input as f64 * input
                            + tokens.output as f64 * output
                            + tokens.cache_write as f64 * input * CACHE_WRITE_MULTIPLIER
                            + tokens.cache_read as f64 * read)
                            / ONE_MILLION;
                        *result.cost_week.get_or_insert(0.) += cost;
                        *result.cost_today.get_or_insert(0.) +=
                            if *at == today { cost } else { 0. };
                    } else if tokens.total() > 0 {
                        result.partial = true;
                    }
                }
            }
        }
        self.files
            .retain(|p, _| !p.starts_with(root) || seen.contains(p));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;
    fn epoch(s: &str) -> Option<f64> {
        s.parse().ok()
    }
    #[test]
    fn aggregates_local_days_prices_and_refreshes_a_changed_file() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let path =
            std::env::temp_dir().join(format!("notch-ai-token-stats-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        let f = path.join("fixture.jsonl");
        let msg = |at: i64, id: &str, model: &str, input: u64| {
            json!({"timestamp":at.to_string(),"type":"assistant","requestId":"req","message":{"id":id,"model":model,"usage":{"input_tokens":input,"output_tokens":2,"cache_read_input_tokens":3,"cache_creation_input_tokens":4}}}).to_string()
        };
        let dump = |records: Vec<String>| fs::write(&f, records.join("\n")).unwrap();
        dump(vec![
            msg(now, "a", "claude-sonnet-4", 10),
            msg(now, "a", "CLAUDE-SONNET-4", 100),
            msg(now - 86400, "b", "unknown", 7),
            msg(now, "c", "<synthetic>", 1000),
            msg(now - 9 * 86400, "old", "claude-sonnet-4", 987),
        ]);
        let mut c = Cache::default();
        let s = c.scan(&path, Provider::Claude, now, epoch);
        assert_eq!(s.today.total(), 109);
        assert_eq!(s.week.total(), 125);
        assert!(s.partial);
        let cost = (100. * 3. + 2. * 15. + 3. * 0.3 + 4. * 3. * 1.25) / 1_000_000.;
        assert!((s.cost_today.unwrap() - cost).abs() < 1e-12);
        let usage = |at: i64, input: u64, cached: u64, out: u64| {
            json!({"timestamp":at.to_string(),"payload":{"info":{"total_token_usage":{"input_tokens":input,"cached_input_tokens":cached,"output_tokens":out}}}}).to_string()
        };
        dump(vec![
            usage(now - 86400, 10, 3, 2),
            usage(now, 50, 8, 10),
            usage(now, 50, 8, 10),
        ]);
        let s = c.scan(&path, Provider::Codex, now, epoch);
        assert_eq!(
            s.today,
            (Tokens {
                input: 35,
                cache_read: 5,
                output: 8,
                ..Default::default()
            })
        );
        assert_eq!(s.week.total(), 60);
        assert_eq!(s.cost_week, None);
        File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(UNIX_EPOCH + Duration::from_secs(1))
            .unwrap();
        assert_eq!(c.scan(&path, Provider::Codex, now, epoch).week.total(), 0);
        assert!(c.files.is_empty());
        fs::remove_file(f).unwrap();
        fs::remove_dir(path).unwrap();
    }
}

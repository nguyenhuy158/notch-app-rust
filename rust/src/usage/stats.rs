use super::*;
use std::sync::Mutex;

#[path = "../../../shared/ai_token_stats.rs"]
mod core;
use core::{Cache, Provider};
pub(super) use core::{Summary, Tokens};
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Mode {
    #[default]
    Quota,
    Tokens,
    Cost,
}
const CLAUDE_PROJECTS: &str = ".claude/projects";
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
static RESULT: Mutex<Option<[Summary; 2]>> = Mutex::new(None);
thread_local! {
 static BUSY:Cell<bool>=const{Cell::new(false)};
 static MODE:Cell<Mode>=const{Cell::new(Mode::Quota)};
}
pub(super) fn mode() -> Mode {
    MODE.get()
}
pub(super) fn set(m: Mode) {
    MODE.set(m)
}
pub(super) unsafe fn refresh() {
    if BUSY.replace(true) {
        return;
    }
    let target = panel::target() as usize;
    let paths = [home().map(|p| p.join(CLAUDE_PROJECTS)), codex::sessions()];
    std::thread::spawn(move || {
        let mut cache = CACHE.lock().unwrap();
        let cache = cache.get_or_insert_with(Default::default);
        let at = now() as i64;
        let summaries = std::array::from_fn(|i| {
            let provider = [Provider::Claude, Provider::Codex][i];
            paths[i]
                .as_ref()
                .map(|p| cache.scan(p, provider, at, codex::timestamp))
                .unwrap_or_default()
        });
        *RESULT.lock().unwrap() = Some(summaries);
        let pool: id = msg_send![class!(NSAutoreleasePool), new];
        let _: () = msg_send![target as id,performSelectorOnMainThread:sel!(statsReady:) withObject:nil waitUntilDone:NO];
        let _: () = msg_send![pool, drain];
    });
}
pub(super) extern "C" fn ready(_: &Object, _: Sel, _: id) {
    BUSY.set(false);
    unsafe {
        panel::draw();
        embedded::draw();
    }
}
pub(super) fn compact(n: u64, vi: bool) -> String {
    for (base, suffix) in [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")] {
        if n >= base {
            let value = n as f64 / base as f64;
            let formatted = if value >= 100. {
                format!("{value:.0}{suffix}")
            } else {
                format!("{value:.1}{suffix}")
            };
            return if vi {
                formatted.replace('.', ",")
            } else {
                formatted
            };
        }
    }
    n.to_string()
}
pub(super) fn breakdown(t: Tokens, vi: bool) -> String {
    let [i, o, c] = [
        t.input,
        t.output,
        t.cache_write.saturating_add(t.cache_read),
    ]
    .map(|v| compact(v, vi));
    if vi {
        format!("vào {i}, ra {o}, cache {c}")
    } else {
        format!("in {i}, out {o}, cache {c}")
    }
}
pub(super) fn money(v: f64) -> String {
    if v >= 100. {
        format!("${v:.0}")
    } else {
        format!("${v:.2}")
    }
}
pub(super) fn snapshot() -> Option<[Summary; 2]> {
    RESULT.lock().unwrap().clone()
}
pub(super) fn loading() -> bool {
    BUSY.get()
}
pub(super) unsafe fn draw(root: id, codex: bool) {
    use panel::{l, label, rect, LINE, M, W};
    let data = RESULT.lock().unwrap();
    let s = data.as_ref().map(|ss| &ss[codex as usize]);
    let note = |text: id| label(root, text, rect(M, 96., W - 2. * M, LINE), false, 12.);
    let Some(s) = s.filter(|sum| sum.week.total() > 0) else {
        note(if BUSY.get() {
            l("Đang đọc file phiên…", "Reading session files…")
        } else {
            l(
                "Chưa dùng trong 7 ngày qua.",
                "Not used in the last 7 days.",
            )
        });
        return;
    };
    let vi = language::is_vietnamese();
    for (index, (title, tokens, cost)) in [
        (l("Hôm nay", "Today"), s.today, s.cost_today),
        (l("7 ngày", "7 days"), s.week, s.cost_week),
    ]
    .into_iter()
    .enumerate()
    {
        let y = 186. - index as f64 * 55.;
        let text = match mode() {
            Mode::Tokens => {
                label(
                    root,
                    ns(&breakdown(tokens, vi)),
                    rect(M, y - 21., W - 2. * M, LINE),
                    false,
                    11.,
                );
                compact(tokens.total(), vi)
            }
            Mode::Cost => {
                let Some(cost) = cost else { break };
                money(cost)
            }
            Mode::Quota => return,
        };
        label(root, title, rect(M, y, 120., LINE), true, 13.);
        label(root, ns(&text), rect(245., y, 140., LINE), true, 14.);
    }
    if mode() == Mode::Cost {
        let text = if s.cost_week.is_none() {
            if codex {
                l(
                    "Chưa có bảng giá cho model của Codex.",
                    "No price table for Codex models yet.",
                )
            } else {
                l(
                    "Chưa có bảng giá cho model đã dùng.",
                    "No price available for the models used.",
                )
            }
        } else if s.partial {
            l(
                "Ước tính giá API, bỏ qua model chưa biết giá.",
                "API-price estimate, skipping models without a known price.",
            )
        } else {
            l(
                "Ước tính theo giá API, tách biệt với phí thuê bao.",
                "API-price estimate, separate from your subscription.",
            )
        };
        note(text);
    }
}

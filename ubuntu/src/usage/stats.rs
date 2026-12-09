#[path = "../../../shared/ai_token_stats.rs"]
mod model;
use super::*;
use std::sync::{Mutex, OnceLock};
const PROJECTS: &str = ".claude/projects";
const MILLION: f64 = 1_000_000.;
const THOUSAND: f64 = 1_000.;
const BILLION: f64 = 1_000_000_000.;
#[derive(Copy, Clone, Eq, PartialEq)]
pub(super) enum Mode {
    Limits,
    Tokens,
    Cost,
}
#[derive(Copy, Clone, PartialEq)]
struct Selection {
    mode: Mode,
    codex: bool,
}
impl Default for Selection {
    fn default() -> Self {
        Self {
            mode: Mode::Limits,
            codex: false,
        }
    }
}
thread_local! {
 static SELECT:Cell<Selection>=Cell::default();
 static EPOCH:Cell<usize>=const{Cell::new(0)};
 static ACTIVE:Cell<bool>=const{Cell::new(false)};
 static PENDING:Cell<bool>=const{Cell::new(false)};
 static DATA:RefCell<Option<model::Summary>>=const{RefCell::new(None)};
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_idle_add(f: Idle, d: Obj) -> UInt;
}
fn compact(n: u64) -> String {
    let v = n as f64;
    for (scale, suffix) in [(BILLION, "B"), (MILLION, "M"), (THOUSAND, "K")] {
        if v >= scale {
            return format!("{:.1}{suffix}", v / scale);
        }
    }
    n.to_string()
}
fn money(v: f64) -> String {
    if v >= 100. {
        format!("${v:.0}")
    } else {
        format!("${v:.2}")
    }
}
fn split(t: model::Tokens) -> String {
    format!(
        "{} {}, {} {}, cache {}",
        tr("in", "vào"),
        compact(t.input),
        tr("out", "ra"),
        compact(t.output),
        compact(t.cache_write.saturating_add(t.cache_read))
    )
}
pub(super) fn mode() -> Mode {
    SELECT.get().mode
}
pub(super) fn codex_source() -> bool {
    SELECT.get().codex
}
pub(super) unsafe fn select(mode: Mode, codex: bool) {
    let prior = SELECT.replace(Selection { mode, codex });
    codex::select(mode == Mode::Limits && codex);
    if prior.codex != codex || (prior.mode == Mode::Limits) != (mode == Mode::Limits) {
        EPOCH.set(EPOCH.get().wrapping_add(1));
        DATA.replace(None);
        if mode != Mode::Limits {
            load();
        } else {
            PENDING.set(false);
        }
    }
    panel::refresh();
}
pub(super) unsafe fn load() {
    let sel = SELECT.get();
    if sel.mode == Mode::Limits {
        return;
    }
    if ACTIVE.replace(true) {
        PENDING.set(true);
        return;
    }
    let epoch = EPOCH.get();
    let root = if sel.codex {
        codex::root()
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(PROJECTS))
    };
    let provider = if sel.codex {
        model::Provider::Codex
    } else {
        model::Provider::Claude
    };
    std::thread::spawn(move || {
        static CACHE: OnceLock<Mutex<model::Cache>> = OnceLock::new();
        let value = root.map_or_else(model::Summary::default, |p| {
            CACHE
                .get_or_init(Default::default)
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .scan(&p, provider, time() as i64, codex::reader::date)
        });
        let result = Box::new((epoch, value));
        unsafe {
            g_idle_add(ready, Box::into_raw(result).cast());
        }
    });
}
unsafe extern "C" fn ready(ptr: Obj) -> Int {
    let (epoch, value) = *Box::from_raw(ptr.cast::<(usize, model::Summary)>());
    ACTIVE.set(false);
    if epoch == EPOCH.get() && mode() != Mode::Limits {
        DATA.replace(Some(value));
        panel::refresh();
    }
    if PENDING.replace(false) {
        load();
    }
    FALSE
}
pub(super) fn text() -> (String, String) {
    DATA.with(|d| {
        let d = d.borrow();
        let Some(s) = d.as_ref() else {
            return (
                tr("Reading session files…", "Đang đọc tệp phiên…").into(),
                String::new(),
            );
        };
        let days = [tr("Today", "Hôm nay"), tr("7 days", "7 ngày")];
        if s.week.total() == 0 {
            return (
                tr(
                    "Not used in the last 7 days.",
                    "Chưa dùng trong 7 ngày qua.",
                )
                .into(),
                String::new(),
            );
        }
        if mode() == Mode::Tokens {
            let rows = days
                .into_iter()
                .zip([s.today, s.week])
                .map(|(day, t)| format!("{day}    {}\n{}", compact(t.total()), split(t)))
                .collect::<Vec<_>>()
                .join("\n\n");
            return (rows, String::new());
        }
        let (Some(today), Some(week)) = (s.cost_today, s.cost_week) else {
            return (
                tr(
                    "No API price available for these models.",
                    "Chưa có giá API cho các model này.",
                )
                .into(),
                String::new(),
            );
        };
        let rows = format!(
            "{}    {}\n\n{}    {}",
            days[0],
            money(today),
            days[1],
            money(week)
        );
        let note = if s.partial {
            tr(
                "API-price estimate excludes models without a known price.",
                "Ước tính theo giá API, bỏ qua model chưa biết giá.",
            )
        } else {
            tr(
                "API-price estimate. A subscription is billed separately.",
                "Ước tính theo giá API. Gói thuê bao tính riêng.",
            )
        };
        (rows, note.into())
    })
}

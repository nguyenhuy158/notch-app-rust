use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const PROC: &str = "/proc";
const POWER: &str = "/sys/class/power_supply";
const THERMAL: &str = "/sys/class/thermal";
const HWMON: &str = "/sys/class/hwmon";
const GIB: f64 = 1_073_741_824.;
const KIB: f64 = 1024.;
const MICRO: f64 = 1_000_000.;
const MILLI: f64 = 1000.;

pub struct Metric(pub String, pub String, pub f64);
impl Metric {
    pub fn missing(detail: &str) -> Self {
        Self("—".into(), detail.into(), 0.)
    }
}
type Links = BTreeMap<String, (u64, u64)>;
#[derive(Default)]
pub struct History {
    cpu: Option<(u64, u64)>,
    net: Option<(Instant, Links)>,
}
fn cpu(text: &str) -> Option<((u64, u64), usize)> {
    let mut lines = text.lines();
    let mut fields = lines.next()?.split_whitespace();
    if fields.next()? != "cpu" {
        return None;
    }
    let ticks = fields
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let idle = ticks.get(3)? + ticks.get(4).unwrap_or(&0);
    let total = ticks.iter().sum();
    let cores = lines
        .filter_map(|l| {
            l.split_whitespace()
                .next()?
                .strip_prefix("cpu")?
                .parse::<u32>()
                .ok()
        })
        .count();
    Some(((total, idle), cores))
}
fn net(text: &str) -> Links {
    text.lines()
        .filter_map(|line| {
            let (name, fields) = line.split_once(':')?;
            let name = name.trim();
            if name == "lo" {
                return None;
            }
            let mut fields = fields.split_whitespace();
            let rx = fields.next()?.parse().ok()?;
            let tx = fields.nth(7)?.parse().ok()?;
            Some((name.into(), (rx, tx)))
        })
        .collect()
}
fn rate(bytes: f64) -> String {
    for (scale, unit) in [
        (KIB * KIB * KIB, "GiB/s"),
        (KIB * KIB, "MiB/s"),
        (KIB, "KiB/s"),
    ] {
        if bytes >= scale {
            return format!("{:.1} {unit}", bytes / scale);
        }
    }
    format!("{bytes:.0} B/s")
}
impl History {
    pub fn collect(&mut self) -> [Metric; 3] {
        let proc = Path::new(PROC);
        self.update(
            &read(proc, "stat"),
            &read(proc, "meminfo"),
            &read(proc, "net/dev"),
            Instant::now(),
        )
    }
    fn update(&mut self, stat: &str, mem: &str, dev: &str, now: Instant) -> [Metric; 3] {
        let cpu = if let Some((current, cores)) = cpu(stat) {
            let label = format!("{cores} logical cores");
            let previous = self.cpu.replace(current);
            previous
                .and_then(|(total, idle)| {
                    let delta = current.0.checked_sub(total)?;
                    let idle = current.1.checked_sub(idle)?;
                    (delta > 0 && idle <= delta).then(|| (delta - idle) as f64 / delta as f64)
                })
                .map_or_else(
                    || Metric::missing(&label),
                    |load| Metric(format!("{:.0}%", load * 100.), label.clone(), load),
                )
        } else {
            self.cpu = None;
            Metric::missing("Unavailable")
        };
        let field = |key: &str| {
            mem.lines().find_map(|l| {
                l.strip_prefix(key)?
                    .split_whitespace()
                    .next()?
                    .parse::<f64>()
                    .ok()
            })
        };
        let memory = match (field("MemTotal:"), field("MemAvailable:")) {
            (Some(total), Some(avail)) if total > 0. && avail <= total => {
                let used = total - avail;
                Metric(
                    format!("{:.0}%", 100. * used / total),
                    format!("{:.1} / {:.1} GiB", used * KIB / GIB, total * KIB / GIB),
                    used / total,
                )
            }
            _ => Metric::missing("Unavailable"),
        };
        let links = net(dev);
        let network = if links.is_empty() {
            self.net = None;
            Metric::missing("No interface")
        } else {
            let previous = self.net.replace((now, links));
            let rates = previous.and_then(|(time, old)| {
                let elapsed = now.checked_duration_since(time)?.as_secs_f64();
                if elapsed <= 0. {
                    return None;
                }
                let mut deltas = self
                    .net
                    .as_ref()?
                    .1
                    .iter()
                    .filter_map(|(name, (rx, tx))| {
                        let (a, b) = old.get(name)?;
                        Some((rx.checked_sub(*a)?, tx.checked_sub(*b)?))
                    })
                    .peekable();
                deltas.peek()?;
                let (rx, tx) = deltas.fold((0., 0.), |(a, b), (x, y)| (a + x as f64, b + y as f64));
                Some((rx / elapsed, tx / elapsed))
            });
            rates.map_or_else(
                || Metric::missing("Sampling…"),
                |(rx, tx)| {
                    Metric(
                        format!("↓ {}", rate(rx)),
                        format!("↑ {}", rate(tx)),
                        ((rx + tx + 1.).log10() / 8.).min(1.),
                    )
                },
            )
        };
        [cpu, memory, network]
    }
}
fn read(dir: &Path, key: &str) -> String {
    fs::read_to_string(dir.join(key))
        .unwrap_or_default()
        .trim()
        .into()
}
fn dirs(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path())
        .collect()
}
fn number(dir: &Path, key: &str) -> Option<f64> {
    read(dir, key).parse::<f64>().ok().filter(|v| v.is_finite())
}
pub fn power() -> Metric {
    battery(Path::new(POWER))
}
fn battery(root: &Path) -> Metric {
    let batteries: Vec<_> = dirs(root)
        .into_iter()
        .filter(|d| {
            read(d, "type") == "Battery"
                && read(d, "scope") != "Device"
                && read(d, "present") != "0"
        })
        .collect();
    if batteries.is_empty() {
        return Metric::missing("No battery");
    }
    let mut fractions = Vec::new();
    let mut watts = 0.;
    let mut has_watts = false;
    let mut states = Vec::new();
    for d in &batteries {
        let frac = [("energy_now", "energy_full"), ("charge_now", "charge_full")]
            .into_iter()
            .find_map(|(n, f)| {
                let full = number(d, f)?;
                (full > 0.).then(|| number(d, n).map(|x| x / full))?
            })
            .or_else(|| number(d, "capacity").map(|x| x / 100.));
        if let Some(f) = frac {
            fractions.push(f.clamp(0., 1.))
        }
        let state = read(d, "status");
        let draw = number(d, "power_now").map(|p| p / MICRO).or_else(|| {
            Some(number(d, "current_now")? / MICRO * number(d, "voltage_now")? / MICRO)
        });
        if let Some(w) = draw {
            let sign = match state.as_str() {
                "Charging" => 1.,
                "Discharging" => -1.,
                _ => 0.,
            };
            watts += w.abs() * sign;
            has_watts = true;
        }
        states.push(state);
    }
    let detail = if has_watts {
        format!("{watts:+.1} W")
    } else if states.windows(2).all(|p| p[0] == p[1]) {
        states[0].clone()
    } else {
        "Multiple batteries".into()
    };
    if fractions.is_empty() {
        return Metric::missing("Unavailable");
    }
    let level = fractions.iter().sum::<f64>() / fractions.len() as f64;
    Metric(format!("{:.0}%", level * 100.), detail, level)
}
pub fn temperature() -> Metric {
    thermal(Path::new(THERMAL), Path::new(HWMON))
}
fn thermal(thermal: &Path, hwmon: &Path) -> Metric {
    let mut values = Vec::new();
    for d in dirs(thermal) {
        let kind = read(&d, "type").to_ascii_lowercase();
        if kind.contains("cpu") || kind == "x86_pkg_temp" {
            values.extend(number(&d, "temp"))
        }
    }
    for d in dirs(hwmon) {
        if !matches!(
            read(&d, "name").as_str(),
            "coretemp" | "k10temp" | "zenpower" | "cpu_thermal" | "cpu-thermal"
        ) {
            continue;
        }
        for f in dirs(&d) {
            let Some(key) = f.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if key.starts_with("temp") && key.ends_with("_input") {
                values.extend(number(&d, key))
            }
        }
    }
    values
        .into_iter()
        .filter(|v| (-40_000.0..=150_000.0).contains(v))
        .reduce(f64::max)
        .map_or_else(
            || Metric::missing("No CPU sensor"),
            |m| {
                let c = m / MILLI;
                Metric(
                    format!("{c:.0} °C"),
                    "CPU sensor".into(),
                    (c / 100.).clamp(0., 1.),
                )
            },
        )
}
pub fn disk(total: u64, free: u64) -> Metric {
    if total == 0 || free > total {
        return Metric::missing("Unavailable");
    }
    let used = (total - free) as f64 / total as f64;
    Metric(
        format!("{:.0}%", 100. * used),
        format!("{:.1} GiB free", free as f64 / GIB),
        used,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const FIRST: &str = "cpu 10 0 8 80 2 0 0 0 7 0\ncpu0 0";
    const NEXT: &str = "cpu 30 0 8 110 2 0 0 0 7 0\ncpu0 0";
    const MEM: &str = "MemTotal: 4096 kB\nMemAvailable: 1024 kB";
    #[test]
    fn samples_cpu_available_memory_and_matching_network_counters() {
        let mut history = History::default();
        let now = Instant::now();
        let dev = "lo: 444 0 0 0 0 0 0 0 999\neth0: 100 0 0 0 0 0 0 0 200";
        let next = "eth0: 150 0 0 0 0 0 0 0 300\nwlan0: 9999 0 0 0 0 0 0 0 8888";
        let [cpu, memory, network] = history.update(FIRST, MEM, dev, now);
        assert_eq!(cpu.0, "—");
        assert_eq!(memory.0, "75%");
        assert_eq!(network.0, "—");
        let [cpu, _, network] = history.update(NEXT, MEM, next, now + Duration::from_secs(2));
        assert_eq!(cpu.0, "40%");
        assert_eq!(network.0, "↓ 25 B/s");
        assert_eq!(network.1, "↑ 50 B/s");
        let [cpu, _, network] = history.update(FIRST, "", dev, now + Duration::from_secs(4));
        assert_eq!(cpu.0, "—");
        assert_eq!(network.0, "—");
    }
    #[test]
    fn reads_battery_and_cpu_sensor_ignoring_peripherals() {
        let root =
            std::env::temp_dir().join(format!("notch-system-fixture-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let sensor = |name: &str, fields: &[(&str, &str)]| {
            let dir = root.join(name);
            fs::create_dir_all(&dir).unwrap();
            for (key, val) in fields {
                fs::write(dir.join(key), val).unwrap()
            }
        };
        assert_eq!(battery(&root).0, "—");
        assert_eq!(thermal(&root, &root).0, "—");
        sensor(
            "BAT0",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("energy_now", "200"),
                ("energy_full", "400"),
                ("power_now", "7500000"),
            ],
        );
        sensor(
            "mouse",
            &[("type", "Battery"), ("scope", "Device"), ("capacity", "99")],
        );
        sensor("hwmon0", &[("name", "coretemp"), ("temp1_input", "56000")]);
        sensor("hwmon1", &[("name", "amdgpu"), ("temp1_input", "77000")]);
        let batt = battery(&root);
        assert_eq!(batt.0, "50%");
        assert_eq!(batt.1, "-7.5 W");
        assert_eq!(thermal(&root, &root).0, "56 °C");
        assert_eq!(disk(400, 100).0, "75%");
        assert_eq!(disk(0, 0).0, "—");
        fs::remove_dir_all(root).unwrap();
    }
}

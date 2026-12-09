const LOW: u8 = 20;
const CRITICAL: u8 = 10;
const OPTIMIZED: u8 = 80;
const FULL: u8 = 100;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Status {
    pub(crate) percent: u8,
    pub(crate) ac: bool,
    pub(crate) charging: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Alert {
    Low,
    Critical,
    Full,
    Optimized,
}
#[derive(Clone, Copy, Default)]
pub(crate) struct History {
    low: bool,
    critical: bool,
    full: bool,
    charging: bool,
}
impl History {
    pub(crate) fn initial(s: Status) -> Self {
        Self {
            low: !s.ac && s.percent <= LOW,
            critical: !s.ac && s.percent <= CRITICAL,
            full: s.ac && (s.percent >= FULL || !s.charging),
            charging: s.charging,
        }
    }
    pub(crate) fn observe(&mut self, s: Status) -> Option<Alert> {
        let previous = std::mem::replace(&mut self.charging, s.charging);
        if s.ac {
            self.low = false;
            self.critical = false;
            if !self.full
                && (s.percent >= FULL || (previous && !s.charging && s.percent >= OPTIMIZED))
            {
                self.full = true;
                return Some(if s.percent >= FULL {
                    Alert::Full
                } else {
                    Alert::Optimized
                });
            }
        } else {
            self.full = false;
            if s.percent <= CRITICAL && !self.critical {
                self.critical = true;
                self.low = true;
                return Some(Alert::Critical);
            }
            if s.percent <= LOW && !self.low {
                self.low = true;
                return Some(Alert::Low);
            }
        }
        None
    }
}
pub(crate) fn plugged(previous: Option<bool>, next: Option<Status>) -> Option<Status> {
    next.filter(|s| previous == Some(false) && s.ac)
}
#[test]
fn thresholds_once_per_discharge_and_charge() {
    let status = |percent, ac, charging| Status {
        percent,
        ac,
        charging,
    };
    let mut h = History::initial(status(16, false, false));
    for (sample, expected) in [
        (status(16, false, false), None),
        (status(10, false, false), Some(Alert::Critical)),
        (status(7, false, false), None),
        (status(37, true, true), None),
        (status(80, true, false), Some(Alert::Optimized)),
        (status(100, true, false), None),
        (status(31, false, false), None),
        (status(19, false, false), Some(Alert::Low)),
        (status(10, false, false), Some(Alert::Critical)),
        (status(99, true, true), None),
        (status(100, true, false), Some(Alert::Full)),
    ] {
        assert_eq!(h.observe(sample), expected);
    }
}

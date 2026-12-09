#[path = "live/command.rs"]
pub mod command;
use serde_json::Value;
const MAX_ACTIVITIES: usize = 6;
const DEFAULT_STALE: f64 = 4. * 3600.;
const MAX_STALE: f64 = 12. * 3600.;
const MIN_STALE: f64 = 60.;
const DEFAULT_LINGER: f64 = 8.;
const MAX_LINGER: f64 = 3600.;
const COMPLETE: f64 = 100.;

#[derive(Default, Debug)]
pub struct Activities(Vec<Activity>);

#[derive(Default, Debug)]
pub struct Activity {
    pub id: String,
    pub title: String,
    pub state: String,
    pub value: String,
    pub app: String,
    pub icon: String,
    pub tone: String,
    pub open: String,
    pub progress: Option<f64>,
    pub eta: Option<f64>,
    pub since: Option<f64>,
    pub ended: bool,
    pub expires: f64,
}

fn text(value: &Value, limit: usize) -> Option<String> {
    value
        .as_str()
        .map(|s| s.trim().chars().take(limit).collect())
}
impl Activity {
    fn update(&mut self, msg: &Value, now: f64) {
        if let Some(s) = text(&msg["title"], 80).filter(|s| !s.is_empty()) {
            self.title = s;
        }
        for (target, key, limit) in [
            (&mut self.state, "state", 160),
            (&mut self.value, "value", 10),
            (&mut self.app, "app", 30),
            (&mut self.icon, "icon", 120),
            (&mut self.tone, "tone", 10),
            (&mut self.open, "open", 4096),
        ] {
            if let Some(s) = text(&msg[key], limit) {
                *target = s;
            }
        }
        if let Some(n) = msg["progress"].as_f64() {
            self.progress = (n >= 0.).then_some(n.min(COMPLETE));
        }
        for (target, key) in [(&mut self.eta, "eta"), (&mut self.since, "since")] {
            if let Some(n) = msg[key].as_f64() {
                *target = (n > 0.).then_some(n);
            }
        }
        self.ended = false;
        self.expires = now
            + msg["stale"]
                .as_f64()
                .unwrap_or(DEFAULT_STALE)
                .clamp(MIN_STALE, MAX_STALE);
    }

    pub fn compact(&self, now: f64, vietnamese: bool) -> String {
        if !self.value.is_empty() {
            return self.value.clone();
        }
        let eta = self.eta.filter(|_| !self.ended);
        if eta.is_none() {
            if let Some(p) = self.progress {
                return format!("{p:.0}%");
            }
        }
        let minutes = if let Some(at) = eta {
            if at - now <= 30. {
                return if vietnamese { "Tới nơi" } else { "Now" }.into();
            }
            ((at - now) / 60.).ceil()
        } else if let Some(at) = self.since.filter(|_| !self.ended) {
            ((now - at).max(0.) / 60.).floor()
        } else {
            return String::new();
        };
        let m = minutes as u64;
        if m < 60 {
            format!("{m}{}", if vietnamese { "p" } else { "m" })
        } else {
            format!(
                "{}{}{:02}",
                m / 60,
                if vietnamese { "g" } else { "h" },
                m % 60
            )
        }
    }
}
impl Activities {
    pub fn list(&self) -> &[Activity] {
        &self.0
    }
    pub fn primary(&self) -> Option<&Activity> {
        self.0
            .iter()
            .rev()
            .find(|a| !a.ended)
            .or_else(|| self.0.last())
    }
    pub fn sweep(&mut self, now: f64) {
        self.0.retain(|a| a.expires > now);
    }
    pub fn handle(&mut self, msg: &Value, now: f64) {
        let id = text(&msg["id"], 80).unwrap_or_default();
        let action = msg["action"].as_str().unwrap_or("update");
        let index = self.0.iter().position(|a| a.id == id);
        match action {
            "clear" => self.0.retain(|a| !id.is_empty() && a.id != id),
            "end" => {
                if let Some(i) = index {
                    let a = &mut self.0[i];
                    a.update(msg, now);
                    if msg["tone"].is_null() {
                        a.tone = "green".into();
                    }
                    if msg["icon"].is_null() {
                        a.icon = if a.tone == "red" {
                            "xmark.circle.fill"
                        } else {
                            "checkmark.circle.fill"
                        }
                        .into();
                    }
                    if msg["progress"].is_null() && a.progress.is_some() && a.tone != "red" {
                        a.progress = Some(COMPLETE);
                    }
                    a.ended = true;
                    a.expires = now
                        + msg["dismiss"]
                            .as_f64()
                            .unwrap_or(DEFAULT_LINGER)
                            .clamp(0., MAX_LINGER);
                }
            }
            "start" | "update" if !id.is_empty() => {
                if let Some(i) = index {
                    if action != "start" || !self.0[i].ended {
                        self.0[i].update(msg, now);
                        return;
                    }
                    self.0.remove(i);
                }
                let mut a = Activity {
                    id,
                    icon: "dot.radiowaves.left.and.right".into(),
                    tone: "blue".into(),
                    ..Default::default()
                };
                a.update(msg, now);
                if a.title.is_empty() {
                    return;
                }
                self.0.push(a);
                if self.0.len() > MAX_ACTIVITIES {
                    self.0
                        .remove(self.0.iter().position(|a| a.ended).unwrap_or(0));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn update_end_expire_and_keep_the_newest_active() {
        let mut list = Activities::default();
        list.handle(
            &json!({"action":"start","id":"a","title":"Delivery","eta":201.}),
            100.,
        );
        list.handle(&json!({"action":"update","id":"a","progress":35}), 100.);
        assert_eq!(list.primary().unwrap().compact(100., false), "2m");
        list.handle(
            &json!({"action":"start","id":"b","title":"Build","progress":20}),
            100.,
        );
        list.handle(&json!({"action":"end","id":"b"}), 101.);
        assert_eq!(list.list()[1].compact(102., false), "100%");
        assert_eq!(list.primary().unwrap().id, "a");
        list.sweep(109.);
        assert_eq!(list.list().len(), 1);
        list.handle(&json!({"action":"clear"}), 109.);
        assert!(list.primary().is_none());
    }
    #[test]
    fn evicts_ended_first_and_restarts_stale_countdown() {
        let mut list = Activities::default();
        for i in 0..MAX_ACTIVITIES {
            list.handle(
                &json!({"action":"start","id":i.to_string(),"title":"Job","stale":60}),
                0.,
            );
        }
        list.handle(&json!({"action":"end","id":"2"}), 1.);
        list.handle(
            &json!({"action":"start","id":"last","title":"Next","stale":60}),
            2.,
        );
        assert_eq!(list.list().len(), MAX_ACTIVITIES);
        assert!(!list.list().iter().any(|a| a.id == "2"));
        list.handle(
            &json!({"action":"update","id":"0","state":"waiting","stale":60}),
            30.,
        );
        list.sweep(62.);
        assert_eq!(list.list().len(), 1);
        assert_eq!(list.primary().unwrap().id, "0");
        list.sweep(90.);
        assert!(list.primary().is_none());
    }
}

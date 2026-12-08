use super::super::{bus, Track};
use std::time::{Duration, SystemTime};

pub(super) const MINUTE: u64 = 60;
pub(super) const EXTEND: u64 = 15;
const TIMED_FADE: Duration = Duration::from_secs(30);
const SONG_FADE: Duration = Duration::from_secs(6);
const STEP: Duration = Duration::from_millis(250);
const RESTORE: Duration = Duration::from_millis(1200);
const SEEK_SLOP: Duration = Duration::from_secs(1);
const VOLUME_SLOP: f64 = 0.03;
const MIN_VOLUME: f64 = 0.01;

#[derive(Clone)]
pub(super) struct Song {
    source: String,
    id: String,
    remaining: Option<Duration>,
}
impl From<&Track> for Song {
    fn from(t: &Track) -> Self {
        let id = if t.track_id.is_empty() {
            &t.title
        } else {
            &t.track_id
        };
        let remaining = if t.playing && t.length > 0 && t.rate.is_finite() && t.rate > 0. {
            Duration::try_from_secs_f64(
                (t.length.saturating_sub(t.position).max(0) as f64 / super::super::MICRO) / t.rate,
            )
            .ok()
        } else {
            None
        };
        Self {
            source: t.source.clone(),
            id: id.clone(),
            remaining,
        }
    }
}
pub(super) enum Action {
    Set(u64),
    Extend,
    End(Song),
    Cancel,
    Track(Option<Song>),
    Wake,
    Quit(std::sync::mpsc::Sender<()>),
}
#[derive(Clone, Copy, Default)]
pub(super) struct Status {
    pub active: bool,
    pub song: bool,
    pub fading: bool,
    pub end: Option<SystemTime>,
    pub next: Option<SystemTime>,
}
struct Fade {
    source: String,
    original: f64,
    last: f64,
    start: SystemTime,
    end: SystemTime,
}
impl Fade {
    fn restore(self) {
        if bus::volume(&self.source).is_some_and(|v| (v - self.last).abs() <= VOLUME_SLOP) {
            bus::set_volume(&self.source, self.original);
        }
    }
}
#[derive(Default)]
pub(super) struct Timer {
    timed: bool,
    song: Option<Song>,
    end: Option<SystemTime>,
    next: Option<SystemTime>,
    fade: Option<Fade>,
    wait_restore: bool,
    skip_fade: bool,
}
impl Timer {
    fn status(&self) -> Status {
        Status {
            active: self.timed || self.song.is_some(),
            song: self.song.is_some(),
            fading: self.fade.is_some() && !self.wait_restore,
            end: self.end,
            next: self.next,
        }
    }
    fn reset(&mut self) {
        if let Some(f) = self.fade.take() {
            f.restore();
        }
        *self = Self::default();
    }
    fn plan(&mut self, end: Option<SystemTime>) {
        self.end = end;
        self.skip_fade = false;
        self.next = end.map(|e| {
            e.checked_sub(if self.song.is_some() {
                SONG_FADE
            } else {
                TIMED_FADE
            })
            .unwrap_or(e)
        });
    }
    fn song_update(&mut self, update: Option<Song>, now: SystemTime) {
        let Some(armed) = &self.song else { return };
        let Some(song) = update.filter(|s| s.source == armed.source) else {
            self.reset();
            return;
        };
        if armed.id != song.id {
            self.finish(now);
            return;
        }
        let new = song.remaining.and_then(|left| now.checked_add(left));
        if new == self.end {
            return;
        }
        if let (Some(new), Some(old)) = (new, self.end) {
            if new
                .duration_since(old)
                .or_else(|_| old.duration_since(new))
                .unwrap_or_default()
                < SEEK_SLOP
            {
                return;
            }
        }
        if let Some(f) = self.fade.take() {
            f.restore();
        }
        self.plan(new);
    }
    fn finish(&mut self, now: SystemTime) {
        let preferred = self.song.as_ref().map_or("", |s| s.source.as_str());
        if let Some(t) = bus::read(preferred)
            .filter(|t| t.playing && t.toggle && (preferred.is_empty() || preferred == t.source))
        {
            bus::pause(&t.source);
        }
        self.timed = false;
        self.song = None;
        self.end = None;
        self.wait_restore = self.fade.is_some();
        self.next = self.wait_restore.then_some(now + RESTORE);
    }
    fn tick(&mut self, now: SystemTime) {
        if !self.next.is_some_and(|when| when <= now) {
            return;
        }
        if self.wait_restore {
            self.reset();
            return;
        }
        let Some(end) = self.end else { return };
        if now >= end {
            if self.fade.as_ref().is_some_and(|f| {
                bus::volume(&f.source).is_some_and(|v| (v - f.last).abs() > VOLUME_SLOP)
            }) {
                self.fade = None;
                self.reset();
                return;
            }
            self.finish(now);
            return;
        }
        if self.fade.is_none() && !self.skip_fade {
            let preferred = self.song.as_ref().map_or("", |s| s.source.as_str());
            self.fade = bus::read(preferred)
                .filter(|t| {
                    t.playing && t.toggle && (preferred.is_empty() || preferred == t.source)
                })
                .and_then(|t| bus::owner(&t.source))
                .and_then(|source| {
                    let volume = bus::volume(&source)?;
                    (volume > MIN_VOLUME).then_some(Fade {
                        source,
                        original: volume,
                        last: volume,
                        start: now,
                        end,
                    })
                });
            self.skip_fade = self.fade.is_none();
        }
        let Some(f) = self.fade.as_mut() else {
            self.next = Some(end);
            return;
        };
        let Some(actual) = bus::volume(&f.source) else {
            self.fade = None;
            self.next = Some(end);
            self.skip_fade = true;
            return;
        };
        if (actual - f.last).abs() > VOLUME_SLOP {
            self.fade = None;
            self.reset();
            return;
        }
        let remaining = f.end.duration_since(now).unwrap_or_default().as_secs_f64();
        let span = f
            .end
            .duration_since(f.start)
            .unwrap_or_default()
            .as_secs_f64();
        let value = f.original * (remaining / span).clamp(0., 1.).powi(2);
        if !bus::set_volume(&f.source, value) {
            if let Some(f) = self.fade.take() {
                f.restore();
            }
            self.skip_fade = true;
            self.next = Some(end);
            return;
        }
        f.last = value;
        self.next = Some((now + STEP).min(end));
    }
    pub fn apply(&mut self, action: Action, now: SystemTime) -> Option<Status> {
        match action {
            Action::Set(minutes) => {
                self.reset();
                self.timed = true;
                self.plan(Some(now + Duration::from_secs(minutes * MINUTE)));
            }
            Action::Extend => {
                let end = if self.timed {
                    self.end.unwrap_or(now).max(now)
                } else {
                    now
                };
                self.reset();
                self.timed = true;
                self.plan(Some(end + Duration::from_secs(EXTEND * MINUTE)));
            }
            Action::End(song) => {
                self.reset();
                self.song = Some(song.clone());
                self.song_update(Some(song), now);
            }
            Action::Cancel => self.reset(),
            Action::Track(t) => {
                self.song.as_ref()?;
                self.song_update(t, now);
            }
            Action::Wake => self.tick(now),
            Action::Quit(ack) => {
                self.reset();
                let _ = ack.send(());
                return None;
            }
        }
        Some(self.status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_extend_and_cancel_without_touching_players() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(3600);
        let mut sleep = Timer::default();
        let s = sleep.apply(Action::Set(15), now).unwrap();
        assert_eq!(s.next, Some(now + Duration::from_secs(870)));
        assert_eq!(
            sleep.apply(Action::Extend, now).unwrap().end,
            Some(now + Duration::from_secs(1800))
        );
        assert!(!sleep.apply(Action::Cancel, now).unwrap().active);
    }
    #[test]
    fn paused_track_waits_and_seeks_move_the_deadline() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(3600);
        let mut timer = Timer::default();
        let mut song = Song {
            source: "fixture".into(),
            id: "song1".into(),
            remaining: None,
        };
        assert!(timer
            .apply(Action::End(song.clone()), now)
            .unwrap()
            .next
            .is_none());
        song.remaining = Some(Duration::from_secs(20));
        assert_eq!(
            timer.apply(Action::Track(Some(song)), now).unwrap().next,
            Some(now + Duration::from_secs(14))
        );
    }
}

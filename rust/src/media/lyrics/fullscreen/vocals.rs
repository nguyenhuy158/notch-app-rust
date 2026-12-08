use super::*;
use crate::sound::{
    self,
    vocals::{
        model::{self, Model},
        DELAY,
    },
};
use std::sync::Arc;
const GUIDE: &str = "karaoke.guideHard";
const GUIDE_LEVEL: f32 = 0.45;
const MIN_LETTERS: usize = 15;
const FAST: f64 = 12.;
const MAX_LINE: f64 = 8.;
const SEEK_JUMP: f64 = 1.5;
const SYSTEM_AUDIO: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_AudioCapture";
static GENERATION: AtomicU64 = AtomicU64::new(0);
enum State {
    Closed,
    Missing,
    Loading,
    Ready(Arc<Model>),
    Failed,
}
pub(super) struct Vocals {
    slider: id,
    toggle: id,
    guide: id,
    download: id,
    note: id,
    settings: id,
    state: State,
    denied: bool,
    source: String,
    applied: Option<f32>,
    level: f32,
    hard: Vec<bool>,
    guide_on: bool,
    last: Option<(String, bool, f64, Instant)>,
}
unsafe fn knob(root: id, media: id, frame: NSRect) -> id {
    let s: id = msg_send![class!(NSSlider),sliderWithValue:1f64 minValue:0f64 maxValue:1f64 target:media action:sel!(vocalChanged:)];
    let _: () = msg_send![s,setAccessibilityLabel:localized("Mức giọng ca sĩ","Vocal level")];
    let _: () = msg_send![s,setContinuous:YES];
    place(root, s, frame);
    s
}
impl Vocals {
    pub(super) unsafe fn new(root: id, media: id, left: f64, y: f64, width: f64) -> Self {
        let slider = knob(root, media, area(left + 75., y, width - 82., 24.));
        let toggle = button(
            media,
            symbol("mic.fill", ""),
            sel!(toggleVocals:),
            localized("Giọng ca sĩ (V)", "Vocals (V)"),
        );
        place(root, toggle, area(left, y, 72., 24.));
        let _: () = msg_send![toggle,setTitle:localized("Giọng","Vocals")];
        let _: () = msg_send![toggle,setImagePosition:2usize];
        shortcut(toggle, "v");
        let guide: id = msg_send![class!(NSButton),checkboxWithTitle:localized("Giọng dẫn ở câu khó","Guide vocals on hard lines") target:media action:sel!(vocalGuide:)];
        place(root, guide, area(left, y - 30., width, 28.));
        let download: id = msg_send![class!(NSButton),buttonWithTitle:localized("Tải model","Download model") target:media action:sel!(downloadVocals:)];
        place(root, download, area(left, y - 36., width, 25.));
        let note: id = msg_send![class!(NSTextField),wrappingLabelWithString:string("")];
        place(root, note, area(left, y - 8., width, 46.));
        let settings: id = msg_send![class!(NSButton),buttonWithTitle:localized("Mở Cài đặt hệ thống","Open System Settings") target:media action:sel!(vocalSettings:)];
        place(root, settings, area(left, y - 43., width, 26.));
        let previous: id = msg_send![defaults(),objectForKey:string(GUIDE)];
        let guide_on = previous == nil || {
            let b: BOOL = msg_send![previous, boolValue];
            b == YES
        };
        let v = Self {
            slider,
            toggle,
            guide,
            download,
            note,
            settings,
            state: State::Closed,
            denied: false,
            source: String::new(),
            applied: None,
            level: 1.,
            hard: vec![],
            guide_on,
            last: None,
        };
        v.draw();
        v
    }
    unsafe fn draw(&self) {
        let ready = matches!(self.state, State::Ready(_));
        let missing = matches!(self.state, State::Missing | State::Failed);
        let loading = matches!(self.state, State::Loading);
        for (view, visible) in [
            (self.slider, ready && !self.denied),
            (self.toggle, ready && !self.denied),
            (self.guide, ready && !self.denied),
            (self.download, missing),
            (self.note, missing || loading || self.denied),
            (self.settings, self.denied),
        ] {
            let _: () = msg_send![view,setHidden:if visible{NO}else{YES}];
        }
        let message = if self.denied {
            localized(
                "Cần quyền Ghi âm thanh hệ thống hoặc một ứng dụng đang phát.",
                "System Audio Recording permission and an active music source are required.",
            )
        } else if matches!(self.state, State::Failed) {
            localized(
                "Không tải được model. Thử lại.",
                "Couldn't prepare the model. Try again.",
            )
        } else if loading {
            localized("Đang chuẩn bị model AI…", "Preparing the AI model…")
        } else {
            localized(
                "Tách giọng cần model 33 MB từ huggingface.co. Model chạy trên máy.",
                "Removing vocals needs a 33 MB model from huggingface.co. It runs on this Mac.",
            )
        };
        let _: () = msg_send![self.note,setStringValue:message];
        let _: () = msg_send![self.slider,setFloatValue:self.level];
        let _: () = msg_send![self.guide,setState:self.guide_on as isize];
        let _: () = msg_send![self.toggle,setImage:symbol(if self.level<1.{"mic.slash.fill"}else{"mic.fill"},"")];
    }
    pub(super) unsafe fn switch(&mut self, on: bool, media: id) {
        self.stop(media);
        if on {
            if model::path().is_some_and(|p| p.is_dir()) {
                self.begin(media, false)
            } else {
                self.state = State::Missing;
                self.draw();
            }
        }
    }
    pub(super) unsafe fn stop(&mut self, media: id) {
        GENERATION.fetch_add(1, Ordering::AcqRel);
        if self.applied.take().is_some() && sound::vocal_active(&self.source) {
            let resume = LAST.with_borrow(|(s, t)| {
                s.playing.then_some(
                    (s.position + t.elapsed().as_secs_f64()
                        - DELAY
                        - sound::VOCAL_HANDOFF.as_secs_f64())
                    .max(0.),
                )
            });
            if let Some(t) = resume {
                seek_to(media, t);
                sound::defer_vocal_release();
            } else {
                sound::vocal_route("", None, 0.);
            }
        }
        self.state = State::Closed;
        self.level = 1.;
        self.denied = false;
        self.source.clear();
        self.last = None;
        self.draw();
    }
    unsafe fn begin(&mut self, media: id, download: bool) {
        if matches!(self.state, State::Loading) {
            return;
        }
        self.state = State::Loading;
        self.draw();
        let token = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        let address = media as usize;
        std::thread::spawn(move || {
            let pool = NSAutoreleasePool::new(nil);
            let model = (|| {
                let p = model::path()?;
                if !p.is_dir() && (!download || !model::install()) {
                    return None;
                }
                if GENERATION.load(Ordering::Acquire) != token {
                    return None;
                }
                let model = Model::load(&p)?;
                let silence = vec![0.; model::FRAMES];
                model.estimate(&[silence.clone(), silence])?;
                Some(Arc::new(model))
            })();
            if token == GENERATION.load(Ordering::Acquire) {
                let value = Box::into_raw(Box::new((token, model))) as usize;
                let n: id = msg_send![class!(NSNumber),numberWithUnsignedInteger:value];
                let target = address as id;
                let _: () = msg_send![target,performSelectorOnMainThread:sel!(vocalsReady:) withObject:n waitUntilDone:NO];
            }
            let _: () = msg_send![pool, drain];
        });
    }
    pub(super) fn lines(&mut self, lines: &[Line]) {
        self.hard = lines
            .iter()
            .enumerate()
            .map(|(i, l)| hard(&l.words, l.at, lines.get(i + 1).and_then(|l| l.at)))
            .collect();
    }
    pub(super) unsafe fn sync(&mut self, index: Option<usize>) {
        let State::Ready(model) = &self.state else {
            return;
        };
        let source = LAST.with_borrow(|(s, _)| {
            if song(s).supported() {
                s.source.clone()
            } else {
                String::new()
            }
        });
        if self.source != source {
            if self.applied.take().is_some() {
                sound::vocal_route("", None, 0.);
            }
            self.source = source;
            self.denied = false;
        }
        if self.denied || self.source.is_empty() {
            return;
        }
        if self.applied.is_some() && !sound::vocal_active(&self.source) {
            self.applied = None;
            self.denied = true;
            self.level = 1.;
            self.draw();
            return;
        }
        if self.level == 1. && self.applied.is_none() {
            return;
        }
        let guide = self.guide_on && index.and_then(|i| self.hard.get(i)) == Some(&true);
        let cut = 1.
            - if guide {
                self.level.max(GUIDE_LEVEL)
            } else {
                self.level
            };
        if self.applied == Some(cut) {
            return;
        }
        if sound::vocal_route(&self.source, Some(model.clone()), cut) {
            self.applied = Some(cut)
        } else {
            self.applied = None;
            self.level = 1.;
            self.denied = true;
        }
        self.draw();
    }
    pub(super) fn track(&mut self, s: &Snapshot) {
        if self.applied.is_none() {
            self.last = None;
            return;
        }
        let now = Instant::now();
        if let Some((title, playing, pos, at)) = self.last.take() {
            let expected = pos
                + if playing {
                    now.duration_since(at).as_secs_f64()
                } else {
                    0.
                };
            if title != s.title
                || playing && !s.playing
                || (s.position - expected).abs() > SEEK_JUMP
            {
                sound::flush_vocals(&self.source);
            }
        }
        self.last = Some((s.title.clone(), s.playing, s.position, now));
    }
}
fn hard(words: &str, start: Option<f64>, next: Option<f64>) -> bool {
    let Some((start, next)) = start.zip(next) else {
        return false;
    };
    let n = words.chars().filter(|c| c.is_alphabetic()).count();
    n >= MIN_LETTERS && next > start && n as f64 / (next - start).min(MAX_LINE) >= FAST
}
pub(crate) extern "C" fn ready(_: &Object, _: Sel, sender: id) {
    unsafe {
        let p: usize = msg_send![sender, unsignedIntegerValue];
        let (token, model) = *Box::from_raw(p as *mut (u64, Option<Arc<Model>>));
        if GENERATION.load(Ordering::Acquire) == token {
            READER.with_borrow_mut(|r| {
                if let Some(r) = r {
                    r.vocals.state = model.map_or(State::Failed, State::Ready);
                    r.vocals.draw();
                }
            });
        }
    }
}
pub(crate) extern "C" fn download(_: &Object, _: Sel, _: id) {
    unsafe {
        READER.with_borrow_mut(|r| {
            if let Some(r) = r {
                r.vocals.begin(r.media, true);
            }
        })
    }
}
pub(crate) extern "C" fn change(_: &Object, sel: Sel, sender: id) {
    unsafe {
        READER.with_borrow_mut(|r| {
            let Some(r) = r else { return };
            let v = &mut r.vocals;
            if sel == sel!(vocalGuide:) {
                v.guide_on = !v.guide_on;
                save(GUIDE, v.guide_on);
            } else if sel == sel!(toggleVocals:) {
                v.level = if v.level < 1. { 1. } else { 0. };
            } else {
                let level: f32 = msg_send![sender, floatValue];
                v.level = level.clamp(0., 1.);
            }
            v.denied = false;
            v.sync(r.selected);
            v.draw();
        });
        super::super::resync();
    }
}
pub(crate) extern "C" fn settings(_: &Object, _: Sel, _: id) {
    unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let url: id = msg_send![class!(NSURL),URLWithString:string(SYSTEM_AUDIO)];
        let _: BOOL = msg_send![ws,openURL:url];
    }
}
#[test]
fn fast_dense_lines_restore_some_voice() {
    assert!(hard("abcdefghijklmnopqrstuvwx", Some(1.), Some(3.)));
    assert!(!hard("Oh oh", Some(0.), Some(0.1)));
    assert!(!hard("abcdefghijklmnopqrstuvwx", Some(1.), None));
}

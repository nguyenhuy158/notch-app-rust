pub(crate) mod model;
use model::{Model, FRAMES, RATE};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

pub const DELAY: f64 = 1.2;
const HOP: f64 = 0.4;
const MARGIN: f64 = 0.35;
const BLEND: f64 = 0.1;
const POLL: Duration = Duration::from_millis(50);
const RAMP: f64 = 0.2;
const FADE_IN: f64 = 0.15;
const RATE_MIN: f64 = 8000.;
const RATE_MAX: f64 = 384000.;
type Stereo = [f32; 2];
fn pack([l, r]: Stereo) -> u64 {
    (u64::from(l.to_bits()) << 32) | u64::from(r.to_bits())
}
fn unpack(v: u64) -> Stereo {
    [f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32)]
}
struct Ring {
    dry: Vec<AtomicU64>,
    stamp: Vec<AtomicU64>,
    vocals: Vec<AtomicU64>,
    written: AtomicU64,
    valid: AtomicU64,
    discard: AtomicU64,
    stop: AtomicBool,
    delay: usize,
    win: usize,
    hop: usize,
    margin: usize,
    blend: usize,
    rate: f64,
}
impl Ring {
    fn new(rate: f64) -> Self {
        let win = (FRAMES as f64 * rate / RATE).round() as usize;
        let delay = (rate * DELAY) as usize;
        let hop = (rate * HOP) as usize;
        let size = win + delay + hop * 2;
        let ring = || (0..size).map(|_| AtomicU64::new(0)).collect();
        Self {
            dry: ring(),
            stamp: ring(),
            vocals: ring(),
            written: 0.into(),
            valid: 0.into(),
            discard: 0.into(),
            stop: false.into(),
            delay,
            win,
            hop,
            margin: (rate * MARGIN) as usize,
            blend: (rate * BLEND) as usize,
            rate,
        }
    }
    fn read(&self, index: u64, vocals: bool) -> Stereo {
        let buf = if vocals { &self.vocals } else { &self.dry };
        unpack(buf[index as usize % buf.len()].load(Ordering::Relaxed))
    }
    fn write(&self, index: u64, s: Stereo, vocal: bool) {
        let buf = if vocal { &self.vocals } else { &self.dry };
        buf[index as usize % buf.len()].store(pack(s), Ordering::Relaxed);
    }
    fn worker(&self, model: Arc<Model>) {
        let mut next = 0;
        while !self.stop.load(Ordering::Acquire) {
            let written = self.written.load(Ordering::Acquire);
            let discard = self.discard.load(Ordering::Acquire);
            if next < discard
                || next + (self.hop as u64) < written.saturating_sub(self.delay as u64)
            {
                next = written
                    .saturating_sub((self.margin + self.hop) as u64)
                    .max(discard);
            }
            let end = next + (self.hop + self.margin) as u64;
            if end > written {
                std::thread::sleep(POLL);
                continue;
            }
            let mut input = [vec![0.; FRAMES], vec![0.; FRAMES]];
            let [left, right] = &mut input;
            for (j, (l, r)) in left.iter_mut().zip(right).enumerate() {
                let x = (j as f64 * (self.win - 1) as f64 / (FRAMES - 1) as f64) + end as f64
                    - self.win as f64;
                if x < discard as f64 {
                    continue;
                }
                let k = x as u64;
                let a = self.read(k, false);
                let b = self.read((k + 1).min(end - 1), false);
                let f = (x - k as f64) as f32;
                *l = a[0] + (b[0] - a[0]) * f;
                *r = a[1] + (b[1] - a[1]) * f;
            }
            let result = model.estimate(&input);
            if self.stop.load(Ordering::Acquire) {
                return;
            }
            if self.discard.load(Ordering::Acquire) == discard {
                if let Some(stem) = result {
                    let first = next.saturating_sub(self.blend as u64).max(discard);
                    for t in first..next + self.hop as u64 {
                        let pos = (self.win as f64 + t as f64 - end as f64) * (FRAMES - 1) as f64
                            / (self.win - 1) as f64;
                        let j = (pos as usize).min(FRAMES - 1);
                        let f = (pos - j as f64) as f32;
                        let mix = if t < next {
                            1. - (next - t) as f32 / self.blend as f32
                        } else {
                            1.
                        };
                        let same = self.stamp[t as usize % self.stamp.len()]
                            .load(Ordering::Acquire)
                            == t + 1;
                        let old = if same { self.read(t, true) } else { [0.; 2] };
                        let mix = if same { mix } else { 1. };
                        let sample = std::array::from_fn(|ch| {
                            let x =
                                stem[ch][j] + (stem[ch][(j + 1).min(FRAMES - 1)] - stem[ch][j]) * f;
                            old[ch] + (x - old[ch]) * mix
                        });
                        self.write(t, sample, true);
                        self.stamp[t as usize % self.stamp.len()].store(t + 1, Ordering::Release);
                    }
                    self.valid.store(next + self.hop as u64, Ordering::Release);
                }
            }
            next += self.hop as u64;
        }
    }
}
pub struct Stream {
    ring: Arc<Ring>,
    target: AtomicU32,
    previous: AtomicU32,
}
pub struct Block<'a> {
    stream: &'a Stream,
    start: u64,
    valid: u64,
    discard: u64,
    from: f32,
    step: f32,
}
impl Stream {
    pub fn new(model: Arc<Model>, rate: f64, cut: f32) -> Option<Self> {
        if !(RATE_MIN..=RATE_MAX).contains(&rate) {
            return None;
        }
        let ring = Arc::new(Ring::new(rate));
        let worker = ring.clone();
        std::thread::Builder::new()
            .name("Notch vocal separation".into())
            .spawn(move || worker.worker(model))
            .ok()?;
        Some(Self {
            ring,
            target: cut.to_bits().into(),
            previous: 0.into(),
        })
    }
    pub fn set(&self, cut: f32) {
        self.target.store(cut.to_bits(), Ordering::Relaxed)
    }
    pub fn flush(&self) {
        self.ring
            .discard
            .store(self.ring.written.load(Ordering::Acquire), Ordering::Release);
    }
    pub fn block(&self, n: usize, mut input: impl FnMut(usize) -> Stereo) -> Block<'_> {
        let r = &self.ring;
        let start = r.written.load(Ordering::Relaxed);
        for i in 0..n {
            r.write(start + i as u64, input(i), false);
        }
        r.written.store(start + n as u64, Ordering::Release);
        let from = f32::from_bits(self.previous.load(Ordering::Relaxed));
        let to = f32::from_bits(self.target.load(Ordering::Relaxed));
        let diff = to - from;
        let step = (1. / (r.rate * RAMP)) as f32;
        let change = diff.clamp(-step * n as f32, step * n as f32);
        self.previous
            .store((from + change).to_bits(), Ordering::Relaxed);
        Block {
            stream: self,
            start,
            valid: r.valid.load(Ordering::Acquire),
            discard: r.discard.load(Ordering::Acquire),
            from,
            step: change / n.max(1) as f32,
        }
    }
}
impl Block<'_> {
    pub fn sample(&self, i: usize) -> Stereo {
        let r = &self.stream.ring;
        let Some(t) = (self.start + i as u64).checked_sub(r.delay as u64) else {
            return [0.; 2];
        };
        if t < self.discard {
            return [0.; 2];
        }
        let fade = ((t - self.discard) as f64 / (r.rate * FADE_IN)).min(1.) as f32;
        let original = r.read(t, false);
        let cut = if t < self.valid
            && r.stamp[t as usize % r.stamp.len()].load(Ordering::Acquire) == t + 1
        {
            self.from + self.step * (i + 1) as f32
        } else {
            0.
        };
        let vocal = r.read(t, true);
        std::array::from_fn(|ch| (original[ch] - cut * vocal[ch]) * fade)
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.ring.stop.store(true, Ordering::Release)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ring_does_not_replay_old_stems_after_wrapping() {
        let r = Arc::new(Ring::new(100.));
        let t = (r.dry.len() + 5) as u64;
        r.write(t, [1., -1.], false);
        r.write(t, [0.5, -0.5], true);
        let stream = Stream {
            ring: r.clone(),
            target: 1f32.to_bits().into(),
            previous: 1f32.to_bits().into(),
        };
        let block = Block {
            stream: &stream,
            start: t + r.delay as u64,
            valid: t + 1,
            discard: 0,
            from: 1.,
            step: 0.,
        };
        assert_eq!(block.sample(0), [1., -1.]);
        r.stamp[t as usize % r.stamp.len()].store(t + 1, Ordering::Release);
        assert_eq!(block.sample(0), [0.5, -0.5]);
        r.written.store(t + 1, Ordering::Release);
        stream.flush();
        assert_eq!(
            r.discard.load(Ordering::Acquire),
            r.written.load(Ordering::Acquire)
        );
    }
    #[test]
    #[ignore = "requires the pinned model and a speech fixture as 44.1 kHz mono little-endian f32 PCM"]
    fn streaming_model_reduces_generated_voice_while_preserving_side_channel() {
        use cocoa::{base::nil, foundation::NSAutoreleasePool};
        use objc::{msg_send, sel, sel_impl};
        let package = std::env::var_os("NOTCH_TEST_MDX_PACKAGE").unwrap();
        let samples = std::fs::read(std::env::var_os("NOTCH_TEST_SPEECH_PCM").unwrap()).unwrap();
        let speech: Vec<_> = samples
            .as_chunks::<4>()
            .0
            .iter()
            .map(|x| f32::from_le_bytes(*x))
            .collect();
        assert!(!speech.is_empty());
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let compiled = model::compile(std::path::Path::new(&package)).unwrap();
            let model = Arc::new(Model::load(&compiled).unwrap());
            let silence = vec![0.; FRAMES];
            model.estimate(&[silence.clone(), silence]).unwrap();
            let stream = Stream::new(model, RATE, 1.).unwrap();
            let start = std::time::Instant::now();
            let mut original = 0.;
            let mut processed = 0.;
            let mut side_error = 0.;
            let mut side_total = 0.;
            const CHUNK: usize = 882;
            let frames = (RATE * 9.) as usize;
            let sample = |i: usize| {
                let voice = speech[i % speech.len()];
                let side = 0.15 * (std::f32::consts::TAU * 300. * i as f32 / RATE as f32).sin();
                [voice + side, voice - side]
            };
            for offset in (0..frames).step_by(CHUNK) {
                let n = (frames - offset).min(CHUNK);
                let block = stream.block(n, |i| sample(i + offset));
                for i in 0..n {
                    let Some(at) = (offset + i).checked_sub(stream.ring.delay) else {
                        continue;
                    };
                    if at < RATE as usize {
                        continue;
                    }
                    let dry = sample(at);
                    let out = block.sample(i);
                    original += (dry[0] + dry[1]).powi(2);
                    processed += (out[0] + out[1]).powi(2);
                    side_total += (dry[0] - dry[1]).powi(2);
                    side_error += ((dry[0] - dry[1]) - (out[0] - out[1])).powi(2);
                }
                std::thread::sleep(
                    Duration::from_secs_f64((offset + n) as f64 / RATE)
                        .saturating_sub(start.elapsed()),
                );
            }
            let ratio = (processed / original).sqrt();
            let side = (side_error / side_total).sqrt();
            println!(
                "Synthetic speech RMS remaining {ratio:.3}; side-channel RMS difference {side:.3}"
            );
            assert!(ratio < 0.95, "no measurable vocal reduction");
            assert!(side < 0.3, "side channel changed substantially");
            drop(stream);
            std::fs::remove_dir_all(compiled).unwrap();
            let _: () = msg_send![pool, drain];
        }
    }
}

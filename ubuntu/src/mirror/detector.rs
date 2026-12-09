use std::{fs, sync::OnceLock};

const CASCADE_FILE: &str = "/usr/share/opencv4/lbpcascades/lbpcascade_frontalface.xml";
const WINDOW: usize = 24;
const SCALE: f64 = 1.16;
const MATCHES: usize = 3;
const MIN_IOU: f64 = 0.35;
const MASK_WORDS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Face {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
struct Stump {
    rect: [usize; 4],
    mask: [u32; MASK_WORDS],
    leaves: [f32; 2],
}
struct Stage {
    threshold: f32,
    stumps: Vec<Stump>,
}
struct Cascade(Vec<Stage>);
fn tag<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.split_once(&format!("<{key}>"))?
        .1
        .split_once(&format!("</{key}>"))
        .map(|p| p.0.trim())
}
fn parse(text: &str) -> Option<Cascade> {
    let rects = tag(text, "features")?
        .split("<rect>")
        .skip(1)
        .map(|item| {
            item.split_once("</rect>")?
                .0
                .split_whitespace()
                .map(|v| v.parse::<usize>().ok())
                .collect::<Option<Vec<_>>>()?
                .try_into()
                .ok()
        })
        .collect::<Option<Vec<[usize; 4]>>>()?;
    let mut stages = Vec::new();
    for stage in tag(text, "stages")?.split("<stageThreshold>").skip(1) {
        let threshold = stage.split_once("</stageThreshold>")?.0.parse().ok()?;
        let mut stumps = Vec::new();
        for node in tag(stage, "weakClassifiers")?
            .split("<internalNodes>")
            .skip(1)
        {
            let fields = node
                .split_once("</internalNodes>")?
                .0
                .split_whitespace()
                .map(|v| v.parse::<i32>().ok())
                .collect::<Option<Vec<_>>>()?;
            if fields.len() != 3 + MASK_WORDS || fields[..2] != [0, -1] {
                return None;
            }
            let rect = *rects.get(usize::try_from(fields[2]).ok()?)?;
            if rect[2] == 0
                || rect[3] == 0
                || rect[0] + 3 * rect[2] > WINDOW
                || rect[1] + 3 * rect[3] > WINDOW
            {
                return None;
            }
            let leaves = tag(node, "leafValues")?
                .split_whitespace()
                .map(|v| v.parse().ok())
                .collect::<Option<Vec<f32>>>()?
                .try_into()
                .ok()?;
            stumps.push(Stump {
                rect,
                mask: std::array::from_fn(|idx| fields[idx + 3] as u32),
                leaves,
            });
        }
        if stumps.is_empty() {
            return None;
        }
        stages.push(Stage { threshold, stumps });
    }
    (!stages.is_empty()).then_some(Cascade(stages))
}
fn intersection_over_union(a: Face, b: Face) -> f64 {
    let intersection = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let vertical = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    let area = intersection.max(0.) * vertical.max(0.);
    area / (a.w * a.h + b.w * b.h - area)
}
struct Plane {
    sum: Vec<u32>,
    pitch: usize,
}
impl Plane {
    fn passes(&self, x: usize, y: usize, cascade: &Cascade) -> bool {
        cascade.0.iter().all(|stage| {
            let mut score = 0.;
            for stump in &stage.stumps {
                let [dx, dy, w, h] = stump.rect;
                let base = (y + dy) * self.pitch + x + dx;
                let block = |col: usize, row: usize| {
                    let corner = base + row * h * self.pitch + col * w;
                    self.sum[corner] + self.sum[corner + h * self.pitch + w]
                        - self.sum[corner + h * self.pitch]
                        - self.sum[corner + w]
                };
                let center = block(1, 1);
                let code = [
                    (0, 0),
                    (1, 0),
                    (2, 0),
                    (2, 1),
                    (2, 2),
                    (1, 2),
                    (0, 2),
                    (0, 1),
                ]
                .into_iter()
                .fold(0usize, |bits, (col, row)| {
                    (bits << 1) | usize::from(block(col, row) >= center)
                });
                let left = stump.mask[code / 32] & (1 << (code % 32)) != 0;
                score += stump.leaves[usize::from(!left)];
            }
            score >= stage.threshold
        })
    }
}
fn detect(image: &[u8], width: usize, height: usize, cascade: &Cascade) -> Option<Face> {
    let mut groups: Vec<(Face, usize)> = Vec::new();
    let mut factor = 1.;
    loop {
        let (w, h) = (
            (width as f64 / factor) as usize,
            (height as f64 / factor) as usize,
        );
        if w < WINDOW || h < WINDOW {
            break;
        }
        let pitch = w + 1;
        let mut plane = Plane {
            sum: vec![0; pitch * (h + 1)],
            pitch,
        };
        for y in 0..h {
            let source = (y as f64 * factor) as usize * width;
            let mut line = 0;
            for x in 0..w {
                line += u32::from(image[source + (x as f64 * factor) as usize]);
                plane.sum[(y + 1) * pitch + x + 1] = line + plane.sum[y * pitch + x + 1];
            }
        }
        for y in 0..=h - WINDOW {
            for x in 0..=w - WINDOW {
                if !plane.passes(x, y, cascade) {
                    continue;
                }
                let candidate = Face {
                    x: x as f64 / w as f64,
                    y: y as f64 / h as f64,
                    w: WINDOW as f64 / w as f64,
                    h: WINDOW as f64 / h as f64,
                };
                if let Some((face, n)) = groups
                    .iter_mut()
                    .find(|(f, _)| intersection_over_union(*f, candidate) > MIN_IOU)
                {
                    *n += 1;
                    let k = 1. / (*n as f64);
                    face.x += (candidate.x - face.x) * k;
                    face.y += (candidate.y - face.y) * k;
                    face.w += (candidate.w - face.w) * k;
                    face.h += (candidate.h - face.h) * k;
                } else {
                    groups.push((candidate, 1));
                }
            }
        }
        factor *= SCALE;
    }
    groups
        .into_iter()
        .filter(|(_, n)| *n >= MATCHES)
        .map(|(face, _)| face)
        .max_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
}
pub(super) fn largest(data: &[u8], width: usize, height: usize) -> Option<Face> {
    static MODEL: OnceLock<Option<Cascade>> = OnceLock::new();
    let model = MODEL
        .get_or_init(|| {
            fs::read_to_string(CASCADE_FILE)
                .ok()
                .and_then(|s| parse(&s))
        })
        .as_ref()?;
    detect(data, width, height, model)
}

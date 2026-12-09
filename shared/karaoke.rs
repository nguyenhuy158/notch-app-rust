const EDGE: f64 = 3.;
const UNSUNG: f64 = 0.38;
const SECONDS_PER_CHARACTER: f64 = 0.085;
const LINE_TAIL: f64 = 0.6;
const LAST_GAP: f64 = 6.;
const MIN_SPAN: f64 = 0.3;
const GAP_FRACTION: f64 = 0.92;
pub(super) fn duration(start: f64, end: Option<f64>, count: usize) -> f64 {
    let gap = end.map_or(LAST_GAP, |end| end - start);
    (gap * GAP_FRACTION)
        .min(count as f64 * SECONDS_PER_CHARACTER + LINE_TAIL)
        .max(MIN_SPAN)
}
pub(super) fn frontier(position: f64, start: f64, span: f64, count: usize) -> f64 {
    ((position - start) / span).clamp(0., 1.) * (count as f64 + EDGE)
}
pub(super) fn for_each_run(lit: f64, count: usize, mut visit: impl FnMut(usize, usize, f64)) {
    let solid = (lit - EDGE + 1.).floor().clamp(0., count as f64) as usize;
    let edge = lit.ceil().clamp(0., count as f64) as usize;
    if solid > 0 {
        visit(0, solid, 1.);
    }
    for i in solid..edge {
        let fraction = ((lit - i as f64) / EDGE).clamp(0., 1.);
        visit(i, i + 1, UNSUNG + (1. - UNSUNG) * fraction);
    }
    if edge < count {
        visit(edge, count, UNSUNG);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_swift_line_timing() {
        assert_eq!(duration(4., Some(4.), 12), MIN_SPAN);
        assert_eq!(duration(4., Some(5.), 12), 0.92);
        assert_eq!(frontier(7., 4., 2., 6), 9.);
        assert_eq!(frontier(3., 4., 2., 6), 0.);
    }
    #[test]
    fn sung_and_unsung_ranges_cover_all_characters_once() {
        let mut alpha = Vec::new();
        for_each_run(2., 4, |start, end, opacity| {
            assert_eq!(start, alpha.len());
            alpha.resize(end, opacity);
        });
        assert_eq!(alpha.len(), 4);
        assert!(alpha[0] > alpha[1] && alpha[1] > alpha[2]);
        assert_eq!(alpha[2], UNSUNG);
        assert_eq!(alpha[3], UNSUNG);
    }
}

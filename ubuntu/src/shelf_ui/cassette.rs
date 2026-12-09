use crate::language;
use super::themed::{self, Item, Kind};
use crate::media::TapeCanvas;

const LABEL: u32 = 0xf0e3cc;
const INK: u32 = 0x2b2621;
const EDGE: u32 = 0x4a4038;
const BAND: u32 = 0xff8a5c;
const DARK: u32 = 0x1c1714;
const RULE: u32 = 0xbaa88a;
const CENTER: i32 = 1;
pub(super) unsafe fn paint_tile(c: &TapeCanvas, i: &Item) {
    match i.kind {
        Kind::Photo => {
            let tilt = i
                .stem
                .chars()
                .fold(0, |n, ch| (n * 31 + u32::from(ch)) % 97)
                % 7;
            themed::cairo_translate(c.0, 56., 38.);
            themed::cairo_rotate(c.0, (f64::from(tilt) - 3.).to_radians());
            themed::cairo_translate(c.0, -56., -38.);
            c.box_at(11., 6., 94., 68., 0., DARK);
            c.box_at(9., 3., 94., 68., 0., 0xf7f2e6);
            c.box_at(14., 8., 84., 49., 0., DARK);
            themed::photo(c, i, 14., 8., 84., 49.);
            c.text(&i.stem, (14., 57., 84.), 10., CENTER, INK);
            c.box_at(38., 0., 34., 7., 0., 0xffedad);
        }
        Kind::Audio | Kind::Video => {
            c.box_at(2., 5., 108., 68., 6., EDGE);
            c.box_at(4., 7., 104., 64., 5., INK);
            c.box_at(9., 11., 94., 34., 3., LABEL);
            c.box_at(9., 11., 94., 9., 2., i.tint);
            c.text(&i.title, (12., 22., 88.), 11., CENTER, INK);
            c.box_at(28., 41., 56., 16., 8., DARK);
            for x in [38., 74.] {
                c.circle(x, 49., 6., LABEL);
                c.circle(x, 49., 2.1, INK);
            }
        }
        Kind::Document => {
            c.polygon(
                &[(20., 3.), (82., 3.), (92., 13.), (92., 73.), (20., 73.)],
                i.tint,
            );
            c.box_at(37., 3., 39., 23., 2., 0xc7c7c7);
            c.box_at(60., 6., 8., 16., 1., 0x525252);
            c.box_at(26., 33., 60., 34., 2., LABEL);
            c.box_at(26., 33., 60., 3., 0., BAND);
            c.text(&i.stem, (27., 37., 58.), 11., CENTER, INK);
            c.text(&i.ext, (27., 52., 58.), 9., CENTER, 0xad2827);
            c.box_at(85., 66., 4., 4., 0., DARK);
        }
    }
}
pub(super) unsafe fn paint_zone(c: &TapeCanvas, w: f64, h: f64, wide: bool, targeted: bool) {
    if !wide {
        c.box_at(15., h * 0.17, w - 30., 8., 3., 0);
        c.text("↓", (5., h * 0.29, w - 10.), 22., CENTER, LABEL);
        c.text(language::text("Slot a tape in"), (3., h * 0.62, w - 6.), 15., CENTER, LABEL);
        return;
    }
    let x = (w - 425.).max(12.) / 2.;
    let y = (h - 84.) / 2.;
    let lid = if targeted { 17. } else { 35. };
    c.box_at(x, y + 35., 104., 48., 3., 0x938f8b);
    c.box_at(x + 2., y + 37., 100., 44., 2., 0x36322e);
    c.box_at(x + 10., y + 44., 84., 6., 0., BAND);
    for d in [54., 58., 62.] {
        c.box_at(x + 10., y + d, 84., 1., 0., RULE);
    }
    for d in [32., 70.] {
        c.circle(x + d, y + 72., 6., 0x97928f);
        c.circle(x + d, y + 72., 4., 0x36322e);
    }
    let top = y + 35. - lid;
    c.polygon(
        &[
            (x, y + 36.),
            (x - 4., top),
            (x + 108., top),
            (x + 104., y + 36.),
        ],
        0xa6a19d,
    );
    c.polygon(
        &[
            (x + 2., y + 34.),
            (x - 2., top + 2.),
            (x + 106., top + 2.),
            (x + 102., y + 34.),
        ],
        0x312e2c,
    );
    c.polygon(
        &[
            (x + 59., y + 32.),
            (x + 81., top + 4.),
            (x + 85., top + 4.),
            (x + 63., y + 32.),
        ],
        0x62605c,
    );
    let tx = x + 119.;
    let tw = (w - tx - 12.).max(1.);
    c.text(
        if targeted {
            language::text("Drop it in the case!")
        } else {
            language::text("Slot a tape in · drag files onto the notch")
        },
        (tx, h / 2. - 18., tw),
        14.,
        0,
        LABEL,
    );
    c.text(
        language::text("Drag items out to use them elsewhere."),
        (tx, h / 2. + 6., tw),
        11.,
        0,
        0xb7aea1,
    );
}

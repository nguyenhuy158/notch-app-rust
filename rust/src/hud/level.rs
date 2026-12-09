#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Volume,
    Display,
    Keyboard,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Level {
    pub(super) kind: Kind,
    pub(crate) gain: f64,
    pub(crate) muted: bool,
}
const VOLUME_UP: u16 = 0;
const VOLUME_DOWN: u16 = 1;
const MUTE: u16 = 7;
const DISPLAY_UP: u16 = 2;
const DISPLAY_DOWN: u16 = 3;
const KEYBOARD_UP: u16 = 21;
const KEYBOARD_DOWN: u16 = 22;
const KEYBOARD_TOGGLE: u16 = 23;
const FULL_STEP: f64 = 1. / 16.;
const FINE_STEP: f64 = 1. / 64.;
const RESTORE_LIGHT: f64 = 0.5;
pub(super) fn kind(key: u16) -> Option<Kind> {
    match key {
        VOLUME_UP | VOLUME_DOWN | MUTE => Some(Kind::Volume),
        DISPLAY_UP | DISPLAY_DOWN => Some(Kind::Display),
        KEYBOARD_UP | KEYBOARD_DOWN | KEYBOARD_TOGGLE => Some(Kind::Keyboard),
        _ => None,
    }
}
impl Level {
    pub(super) fn adjust(self, key: u16, fine: bool) -> Self {
        if key == MUTE {
            return Self {
                muted: !self.muted,
                ..self
            };
        }
        let step = if fine { FINE_STEP } else { FULL_STEP };
        let gain = match key {
            KEYBOARD_TOGGLE if self.gain > 0. => 0.,
            KEYBOARD_TOGGLE => RESTORE_LIGHT,
            _ => {
                let sign = if matches!(key, VOLUME_UP | DISPLAY_UP | KEYBOARD_UP) {
                    1.
                } else {
                    -1.
                };
                ((self.gain / step + sign).round() * step).clamp(0., 1.)
            }
        };
        Self {
            gain,
            muted: false,
            ..self
        }
    }
    pub(crate) fn symbol(self) -> &'static str {
        const LOW_VOLUME: f64 = 0.34;
        const HIGH_VOLUME: f64 = 0.67;
        match self.kind {
            Kind::Volume if self.muted || self.gain <= 0.001 => "speaker.slash.fill",
            Kind::Volume if self.gain < LOW_VOLUME => "speaker.wave.1.fill",
            Kind::Volume if self.gain < HIGH_VOLUME => "speaker.wave.2.fill",
            Kind::Volume => "speaker.wave.3.fill",
            Kind::Display if self.gain < RESTORE_LIGHT => "sun.min.fill",
            Kind::Display => "sun.max.fill",
            Kind::Keyboard if self.gain < RESTORE_LIGHT => "light.min",
            Kind::Keyboard => "light.max",
        }
    }
}
#[test]
fn steps_mute_and_backlight_restore_follow_media_key_semantics() {
    let vol = Level {
        kind: Kind::Volume,
        gain: 0.5,
        muted: true,
    };
    assert_eq!(vol.adjust(VOLUME_UP, false).gain, 0.5625);
    assert!(!vol.adjust(VOLUME_DOWN, true).muted);
    assert_eq!(vol.adjust(VOLUME_DOWN, true).gain, 0.484375);
    assert!(!vol.adjust(MUTE, false).muted);
    let keyboard = Level {
        kind: Kind::Keyboard,
        gain: 0.,
        muted: false,
    };
    assert_eq!(
        keyboard
            .adjust(KEYBOARD_TOGGLE, false)
            .adjust(KEYBOARD_TOGGLE, false),
        keyboard
    );
    assert_eq!(kind(19), None);
}

use super::*;
const PROP_COLUMNS: f64 = 4.;
const REACTION_FACE: &str = "petReactionFace";
const REACTION_MOVE: &str = "petReactionMove";
const PROP: &[u8] = include_bytes!("../../../Resources/NotchPet/headphones.png");
thread_local! {static WEARING:Cell<bool>=const{Cell::new(false)};}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Reaction {
    Heart,
    Happy,
    Charge,
    Surprise,
    Headphones,
    Yawn,
    Stretch,
    Look,
    Special,
}
impl Reaction {
    fn symbol(self, t: theme::Theme) -> Option<(&'static str, f64)> {
        match self {
            Self::Heart => Some(("heart.fill", 1.5)),
            Self::Happy => Some(("music.note", 1.)),
            Self::Charge => Some(("bolt.fill", 1.5)),
            Self::Surprise => Some(("exclamationmark", 1.3)),
            Self::Headphones => Some(("music.note.list", 4.)),
            Self::Look => Some(("questionmark", 2.3)),
            Self::Special => match t {
                theme::Theme::Cassette => Some(("forward.fill", 1.6)),
                theme::Theme::Pixel => Some(("waveform", 1.4)),
                theme::Theme::Standard => Some(("exclamationmark", 1.7)),
                _ => None,
            },
            _ => None,
        }
    }
}
pub(super) unsafe fn prop(parent: id) -> id {
    let data: id = msg_send![class!(NSData),dataWithBytes:PROP.as_ptr() length:PROP.len()];
    let rep: id = msg_send![class!(NSBitmapImageRep),imageRepWithData:data];
    let image: id = msg_send![rep, CGImage];
    let layer: id = msg_send![class!(CALayer), layer];
    let _: () = msg_send![layer,setContents:image];
    let _: () = msg_send![layer,setHidden:YES];
    let _: () = msg_send![parent,addSublayer:layer];
    layer
}
fn prop_index(t: theme::Theme) -> Option<usize> {
    match t {
        theme::Theme::Standard => Some(0),
        theme::Theme::Pixel => Some(1),
        theme::Theme::VanGogh => Some(2),
        theme::Theme::Beret => Some(3),
        theme::Theme::Cassette => None,
    }
}
pub(super) unsafe fn set_prop(m: &Mascot) {
    let theme = theme::current();
    let index = prop_index(theme);
    let _: () = msg_send![class!(CATransaction), begin];
    let _: () = msg_send![class!(CATransaction),setDisableActions:YES];
    let bounds: NSRect = msg_send![m.head, bounds];
    let _: () = msg_send![m.prop,setFrame:bounds];
    let _: () = msg_send![m.prop,setHidden:if WEARING.get()&&index.is_some(){NO}else{YES}];
    if let Some(i) = index {
        let _: () =
            msg_send![m.prop,setContentsRect:frame(i as f64/PROP_COLUMNS,0.,1./PROP_COLUMNS,1.)];
    }
    let _: () = msg_send![class!(CATransaction), commit];
}
pub(crate) unsafe fn headphones(on: bool) {
    if WEARING.replace(on) != on {
        wings::with_pets(|m| set_prop(m));
    }
}
pub(crate) unsafe fn react(kind: Reaction) {
    wings::with_pets(|m| {
        let Some((t, mood, reduced)) = m.style.get() else {
            return;
        };
        if matches!(
            kind,
            Reaction::Yawn | Reaction::Stretch | Reaction::Look | Reaction::Special
        ) && mood != Mood::Idle
        {
            return;
        }
        paint(m.head, m.heart, t, reduced, kind);
    });
}
pub(super) unsafe fn paint(head: id, bubble: id, t: theme::Theme, reduced: bool, kind: Reaction) {
    for key in [REACTION_FACE, REACTION_MOVE] {
        let _: () = msg_send![head,removeAnimationForKey:ns(key)];
    }
    let bubble_layer: id = msg_send![bubble, layer];
    let _: () = msg_send![bubble_layer,removeAnimationForKey:ns(BUBBLE)];
    if let Some((name, duration)) = kind.symbol(t) {
        let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns(name) accessibilityDescription:nil];
        let _: () = msg_send![bubble,setImage:image];
        let color: id = match kind {
            Reaction::Heart => msg_send![class!(NSColor), systemPinkColor],
            Reaction::Surprise | Reaction::Charge => msg_send![class!(NSColor), systemYellowColor],
            _ => msg_send![class!(NSColor), whiteColor],
        };
        let _: () = msg_send![bubble,setContentTintColor:color];
        motion(
            bubble_layer,
            BUBBLE,
            "opacity",
            &[1., 1., 0.],
            &[0., 0.82, 1.],
            duration,
            false,
        );
    }
    if reduced {
        return;
    }
    let (poses, times, duration): (&[usize], &[f64], f64) = match kind {
        Reaction::Look => (&[6, 7, 0], &[0., 0.5, 1.], 1.6),
        Reaction::Yawn => (&[4, 4], &[0., 1.], 1.9),
        Reaction::Stretch => (&[2, 2], &[0., 1.], 1.4),
        Reaction::Charge | Reaction::Surprise | Reaction::Special => (&[3, 3], &[0., 1.], 1.4),
        Reaction::Headphones => (&[2, 2], &[0., 1.], 3.6),
        _ => (&[2, 2], &[0., 1.], 1.),
    };
    let boxes: Vec<id> = poses
        .iter()
        .map(|i| {
            let f = frame(*i as f64 / FRAME_COUNT, 0., 1. / FRAME_COUNT, 1.);
            msg_send![class!(NSValue),valueWithRect:f]
        })
        .collect();
    animation(
        head,
        REACTION_FACE,
        CONTENTS_RECT,
        &boxes,
        times,
        duration,
        false,
    );
    let (path, values, times, duration): (&str, &[f64], &[f64], f64) = match kind {
        Reaction::Headphones => (
            "transform.rotation.z",
            &[0., -0.12, 0.12, -0.12, 0.12, 0.],
            &[0., 0.2, 0.4, 0.6, 0.8, 1.],
            3.6,
        ),
        Reaction::Yawn | Reaction::Stretch => (
            "transform.scale.y",
            &[1., 0.82, 1.1, 1.],
            &[0., 0.3, 0.7, 1.],
            duration,
        ),
        Reaction::Look => return,
        Reaction::Special => match t {
            theme::Theme::Pixel => (
                "transform.translation.x",
                &[0., 1., -1., 1., -1., 1., 0.],
                &[0., 0.15, 0.3, 0.45, 0.6, 0.8, 1.],
                1.4,
            ),
            theme::Theme::Cassette => (
                "transform.translation.x",
                &[0., -0.6, 0.6, -0.6, 0.6, 0.],
                &[0., 0.2, 0.4, 0.6, 0.8, 1.],
                1.4,
            ),
            theme::Theme::Standard => (
                "transform.translation.y",
                &[0., -2., -2., 6., 0.],
                &[0., 0.3, 0.55, 0.8, 1.],
                1.4,
            ),
            theme::Theme::VanGogh => (
                "transform.rotation.z",
                &[0., -0.18, 0.],
                &[0., 0.3, 1.],
                0.6,
            ),
            theme::Theme::Beret => return,
        },
        Reaction::Charge | Reaction::Surprise => (
            "transform.translation.y",
            &[0., 5., 0.],
            &[0., 0.45, 1.],
            0.4,
        ),
        _ => (
            "transform.translation.y",
            &[0., 4., 0., 4., 0.],
            &[0., 0.22, 0.5, 0.72, 1.],
            0.72,
        ),
    };
    motion(head, REACTION_MOVE, path, values, times, duration, false);
}
pub(super) fn idle_action(n: u32) -> Reaction {
    match n {
        0 => Reaction::Yawn,
        1 => Reaction::Stretch,
        2 => Reaction::Look,
        _ => Reaction::Special,
    }
}
#[test]
fn props_and_idle_tricks() {
    assert_eq!(prop_index(theme::Theme::Cassette), None);
    assert_eq!(prop_index(theme::Theme::Pixel), Some(1));
    assert_eq!(idle_action(3), idle_action(4));
    assert_eq!(idle_action(2), Reaction::Look);
}

use super::*;
use objc::declare::ClassDecl;
use objc::runtime::Class;
use std::cell::RefCell;
use std::collections::BTreeSet;

const KEYS: [&str; 2] = ["wing.left", "wing.right"];
const MINUTE: f64 = 60.;
const CLOCK_WIDTH: f64 = 46.;
const PICKER_WIDTH: f64 = 130.;
const FIELD_HEIGHT: f64 = 24.;
const SPACE: f64 = 8.;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Item {
    Auto,
    Art,
    Bars,
    Clock,
    Meeting,
    Claude,
    Chirp,
    Battery,
    Coffee,
    None,
    Focus,
    LiveIcon,
    LiveValue,
    LiveBoth,
    InputIcon,
    InputText,
}
const CHOICES: [(Item, &str, &str, &str); 9] = [
    (Item::Auto, "auto", "Tự động", "Automatic"),
    (Item::Art, "artwork", "Ảnh bìa", "Album art"),
    (Item::Bars, "equalizer", "Sóng nhạc", "Music bars"),
    (Item::Meeting, "meeting", "Cuộc họp kế tiếp", "Next meeting"),
    (Item::Battery, "battery", "Pin", "Battery"),
    (Item::Clock, "clock", "Giờ", "Time"),
    (Item::Claude, "claude", "Mức dùng Claude", "Claude usage"),
    (Item::Chirp, "chirp", "Thẻ Chirp đến hạn", "Chirp cards due"),
    (Item::None, "none", "Trống", "Nothing"),
];
thread_local! {
 static MEETING:Cell<Option<calendar::wing::Slot>>=const{Cell::new(None)};
 static CHECKED:Cell<Option<i64>>=const{Cell::new(None)};
 static BATTERY:Cell<Option<(u8,bool)>>=const{Cell::new(None)};
 static PICKS:Cell<Option<[Item;2]>>=const{Cell::new(None)};
 static CLOCKS:RefCell<BTreeSet<usize>>=const{RefCell::new(BTreeSet::new())};
 static TIMER:Cell<id>=const{Cell::new(nil)};
}
const MEETING_WIDTH: f64 = 64.;
const COFFEE_WIDTH: f64 = 26.;
pub(super) fn battery() -> Option<(u8, bool)> {
    BATTERY.get()
}
pub(crate) unsafe fn power_changed(now: Option<(u8, bool)>) {
    if BATTERY.replace(now) != now
        && PICKS
            .get()
            .is_some_and(|items| items.contains(&Item::Battery))
    {
        refresh();
    }
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn picks() -> [Item; 2] {
    if let Some(items) = PICKS.get() {
        return items;
    }
    let items = KEYS.map(|key| {
        let value: id = msg_send![defaults(),stringForKey:text(key)];
        if value == nil {
            return Item::Auto;
        }
        CHOICES
            .iter()
            .find_map(|(kind, name, _, _)| {
                let yes: BOOL = msg_send![value,isEqualToString:text(name)];
                (yes == YES).then_some(*kind)
            })
            .unwrap_or(Item::Auto)
    });
    PICKS.set(Some(items));
    crate::power_alerts::wing_selected(items.contains(&Item::Battery));
    items
}
fn resolve(picked: [Item; 2], has: bool, focus: bool, battery: bool, awake: bool) -> [Item; 2] {
    let mut out = std::array::from_fn(|i| match (picked[i], has) {
        (Item::Auto, true) => [Item::Art, Item::Bars][i],
        (Item::Auto | Item::Art | Item::Bars, false) => Item::None,
        (Item::Battery, _) if !battery => Item::None,
        (c, _) => c,
    });
    if awake {
        let slot = usize::from(out[0] != Item::None);
        out[slot] = Item::Coffee;
    }
    if focus {
        let slot = usize::from(out[0] != Item::None || out[1] == Item::None);
        out[slot] = Item::Focus;
    }
    out
}
pub(super) unsafe fn watches_meetings() -> bool {
    picks().contains(&Item::Meeting) && calendar::wing::enabled(tabs::calendar_view())
}
pub(super) unsafe fn meeting() -> Option<calendar::wing::Slot> {
    if !watches_meetings() {
        return None;
    }
    let now: f64 = msg_send![class!(NSDate), timeIntervalSinceReferenceDate];
    let minute = (now / MINUTE).floor() as i64;
    if CHECKED.replace(Some(minute)) != Some(minute) {
        MEETING.set(calendar::wing::upcoming(tabs::calendar_view(), now));
    }
    MEETING.get()
}
pub(crate) unsafe fn calendar_changed() {
    CHECKED.set(None);
    if picks().contains(&Item::Meeting) {
        refresh();
    }
}
pub(super) fn content(has: bool, focus: bool) -> [Item; 2] {
    if crate::input_source::peek().is_some() {
        return [Item::InputIcon, Item::InputText];
    }
    unsafe {
        let out = resolve(
            picks().map(|item| {
                if (item == Item::Meeting && meeting().is_none())
                    || (item == Item::Claude && !usage::has_data()) || (item==Item::Chirp && crate::chirp::summary().is_none())
                {
                    Item::None
                } else {
                    item
                }
            }),
            has,
            focus,
            BATTERY.get().is_some(),
            awake::active(),
        );
        if crate::live::active() {
            if out[0] == Item::None {
                [Item::LiveIcon, Item::LiveValue]
            } else {
                [out[0], Item::LiveBoth]
            }
        } else {
            out
        }
    }
}
pub(super) fn width(item: Item, h: f64) -> f64 {
    match item {
        Item::InputIcon | Item::InputText => crate::input_source::peek().map_or(0., |p| p.width()),
        Item::LiveIcon => h,
        Item::LiveValue => 56.,
        Item::LiveBoth => 76.,
        Item::Clock => CLOCK_WIDTH,
        Item::Claude => 52.,
        Item::Chirp => 64.,
        Item::Meeting => MEETING_WIDTH,
        Item::Focus | Item::Battery => WING_WIDTH,
        Item::Coffee => COFFEE_WIDTH,
        Item::Art | Item::Bars => h,
        _ => 0.,
    }
}
extern "C" fn change(sender: &Object, _: Sel, _: id) {
    unsafe {
        let slot: usize = msg_send![sender, tag];
        let selected: usize = msg_send![sender, indexOfSelectedItem];
        if let (Some(key), Some((_, raw, _, _))) = (KEYS.get(slot), CHOICES.get(selected)) {
            let _: () = msg_send![defaults(),setObject:text(raw) forKey:text(key)];
            PICKS.set(None);
            CHECKED.set(None);
            refresh();
        }
    }
}
pub(crate) unsafe fn refresh() {
    if let Some((root, _)) = WING.get() {
        options_changed(&*root, sel!(wingOptionsChanged:), nil);
    }
}
extern "C" fn tick(_: &Class, _: Sel, _: id) {
    unsafe {
        TIMER.set(nil);
        refresh();
    }
}
unsafe fn control() -> &'static Class {
    Class::get("RoostWingPicker").unwrap_or_else(|| {
        let mut c = ClassDecl::new("RoostWingPicker", class!(NSPopUpButton)).unwrap();
        c.add_method(sel!(chooseWing:), change as extern "C" fn(&Object, Sel, id));
        c.add_class_method(sel!(minute:), tick as extern "C" fn(&Class, Sel, id));
        c.register()
    })
}
pub(super) unsafe fn clock(panel: id, visible: bool) {
    let any = CLOCKS.with_borrow_mut(|set| {
        if visible {
            set.insert(panel as usize);
        } else {
            set.remove(&(panel as usize));
        }
        !set.is_empty()
    });
    let timer = TIMER.get();
    if any && timer == nil {
        let now: f64 = msg_send![class!(NSDate), timeIntervalSinceReferenceDate];
        let timer: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:MINUTE-now.rem_euclid(MINUTE) target:control() selector:sel!(minute:) userInfo:nil repeats:NO];
        TIMER.set(timer);
    } else if !any && timer != nil {
        let _: () = msg_send![timer, invalidate];
        TIMER.set(nil);
    }
}
pub(super) unsafe fn clock_title() -> id {
    let fmt: id = msg_send![class!(NSDateFormatter), new];
    let _: () = msg_send![fmt,setDateFormat:text("HH:mm")];
    let now: id = msg_send![class!(NSDate), date];
    let result: id = msg_send![fmt,stringFromDate:now];
    let _: () = msg_send![fmt, release];
    result
}
pub(crate) unsafe fn settings(root: id, right: f64, y: f64) {
    let titles = [("Cánh trái", "Left wing"), ("Cánh phải", "Right wing")];
    let saved = picks();
    for (index, (vi, en)) in titles.into_iter().enumerate() {
        let x = right - (2 - index) as f64 * (PICKER_WIDTH + SPACE);
        let label = language::localized(vi, en);
        let caption: id = msg_send![class!(NSTextField),labelWithString:label];
        let _: () = msg_send![caption,setFrame:rect(x,y+FIELD_HEIGHT,PICKER_WIDTH,FIELD_HEIGHT)];
        let _: () = msg_send![root,addSubview:caption];
        let picker: id = msg_send![control(), alloc];
        let picker: id =
            msg_send![picker,initWithFrame:rect(x,y,PICKER_WIDTH,FIELD_HEIGHT) pullsDown:NO];
        for (_, _, vi, en) in CHOICES {
            let _: () = msg_send![picker,addItemWithTitle:language::localized(vi,en)];
        }
        let selected = CHOICES
            .iter()
            .position(|c| c.0 == saved[index])
            .unwrap_or(0);
        let _: () = msg_send![picker,selectItemAtIndex:selected];
        let _: () = msg_send![picker,setTag:index];
        let _: () = msg_send![picker,setAccessibilityLabel:label];
        let _: () = msg_send![picker,setTarget:picker];
        let _: () = msg_send![picker,setAction:sel!(chooseWing:)];
        let _: () = msg_send![root,addSubview:picker];
        let _: () = msg_send![picker, release];
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wings_preserve_explicit_duplicates_and_focus_precedence() {
        use Item::*;
        assert_eq!(
            resolve([None, Battery], false, false, false, true),
            [Coffee, None]
        );
        assert_eq!(
            resolve([Battery, Bars], true, true, true, true),
            [Battery, Focus]
        );
        assert_eq!(resolve([Auto, Auto], true, false, true, false), [Art, Bars]);
        assert_eq!(
            resolve([Bars, Art], false, false, true, false),
            [None, None]
        );
        assert_eq!(resolve([Art, Art], true, false, true, false), [Art, Art]);
        assert_eq!(
            resolve([None, Clock], false, true, true, false),
            [Focus, Clock]
        );
        assert_eq!(
            resolve([Clock, Bars], true, true, true, false),
            [Clock, Focus]
        );
    }
}

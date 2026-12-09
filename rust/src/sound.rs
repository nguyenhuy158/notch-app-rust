pub(crate) mod connections;
pub(crate) mod vocals;
use cocoa::base::{id, nil, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{c_void, CStr};
use std::mem::{size_of, MaybeUninit};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

const SYSTEM: u32 = 1;
const MAIN: u32 = 0;
const GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const OUTPUT: u32 = u32::from_be_bytes(*b"outp");
const INPUT: u32 = u32::from_be_bytes(*b"inpt");
const DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const OUTPUT_DEVICE: u32 = u32::from_be_bytes(*b"dOut");
const INPUT_DEVICE: u32 = u32::from_be_bytes(*b"dIn ");
const ALERT_DEVICE: u32 = u32::from_be_bytes(*b"sOut");
const NAME: u32 = u32::from_be_bytes(*b"lnam");
const STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const VIRTUAL_VOLUME: u32 = u32::from_be_bytes(*b"vmvc");
const SCALAR_VOLUME: u32 = u32::from_be_bytes(*b"volm");
const MUTE: u32 = u32::from_be_bytes(*b"mute");
const PROCESSES: u32 = u32::from_be_bytes(*b"prs#");
const PROCESS_PID: u32 = u32::from_be_bytes(*b"ppid");
const PROCESS_ACTIVE: u32 = u32::from_be_bytes(*b"piro");
const STEREO: [u32; 2] = [1, 2];
const FULL: f32 = 1.;
const WIDTH: f64 = 580.;
const HEIGHT: f64 = 130.;
const CLASS: &str = "RoostRustSoundMixer";

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}
impl Address {
    const fn new(selector: u32, scope: u32, element: u32) -> Self {
        Self {
            selector,
            scope,
            element,
        }
    }
    const fn global(selector: u32) -> Self {
        Self::new(selector, GLOBAL, MAIN)
    }
}

type Callback = extern "C" fn(u32, u32, *const Address, *mut c_void) -> i32;
#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        o: u32,
        a: *const Address,
        q: u32,
        qual: *const c_void,
        n: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        o: u32,
        a: *const Address,
        q: u32,
        qual: *const c_void,
        n: *mut u32,
        data: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        o: u32,
        a: *const Address,
        q: u32,
        qual: *const c_void,
        n: u32,
        data: *const c_void,
    ) -> i32;
    fn AudioObjectIsPropertySettable(o: u32, a: *const Address, w: *mut u8) -> i32;
    fn AudioObjectAddPropertyListener(
        o: u32,
        a: *const Address,
        cb: Callback,
        user: *mut c_void,
    ) -> i32;
    fn AudioObjectRemovePropertyListener(
        o: u32,
        a: *const Address,
        cb: Callback,
        user: *mut c_void,
    ) -> i32;
}
extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: *const c_void, ctx: *mut c_void, work: extern "C" fn(*mut c_void));
}

fn read<T: Copy>(dev: u32, a: Address) -> Option<T> {
    let mut t = MaybeUninit::<T>::uninit();
    let mut n = size_of::<T>() as u32;
    let result =
        unsafe { AudioObjectGetPropertyData(dev, &a, 0, null(), &mut n, t.as_mut_ptr().cast()) };
    if result == 0 && n as usize == size_of::<T>() {
        Some(unsafe { t.assume_init() })
    } else {
        None
    }
}
fn size(dev: u32, a: Address) -> usize {
    let mut n = 0;
    if unsafe { AudioObjectGetPropertyDataSize(dev, &a, 0, null(), &mut n) } == 0 {
        n as usize
    } else {
        0
    }
}
fn ids(dev: u32, sel: u32) -> Vec<u32> {
    ids_at(dev, Address::global(sel))
}
fn ids_at(dev: u32, a: Address) -> Vec<u32> {
    let mut n = size(dev, a) as u32;
    let mut v = vec![0; n as usize / size_of::<u32>()];
    if v.is_empty() || n as usize != size_of_val(v.as_slice()) {
        return vec![];
    }
    if unsafe { AudioObjectGetPropertyData(dev, &a, 0, null(), &mut n, v.as_mut_ptr().cast()) } != 0
    {
        return vec![];
    }
    v.truncate(n as usize / size_of::<u32>());
    v
}
fn writable(dev: u32, a: Address) -> bool {
    let mut w = 0;
    unsafe { AudioObjectIsPropertySettable(dev, &a, &mut w) == 0 && w != 0 }
}
fn write<T: Copy>(dev: u32, a: Address, value: T) -> bool {
    writable(dev, a)
        && unsafe {
            AudioObjectSetPropertyData(
                dev,
                &a,
                0,
                null(),
                size_of::<T>() as u32,
                (&value as *const T).cast(),
            ) == 0
        }
}

fn volume_addrs(scope: u32) -> [Address; 4] {
    [
        Address::new(VIRTUAL_VOLUME, scope, MAIN),
        Address::new(SCALAR_VOLUME, scope, MAIN),
        Address::new(SCALAR_VOLUME, scope, STEREO[0]),
        Address::new(SCALAR_VOLUME, scope, STEREO[1]),
    ]
}

fn volume(dev: u32, scope: u32) -> Option<f32> {
    let [virt, main, left, right] = volume_addrs(scope);
    read(dev, virt).or_else(|| read(dev, main)).or_else(|| {
        let samples: Vec<f32> = [left, right].iter().filter_map(|a| read(dev, *a)).collect();
        if samples.is_empty() {
            None
        } else {
            Some(samples.iter().sum::<f32>() / samples.len() as f32)
        }
    })
}
fn set_volume(dev: u32, scope: u32, requested: f32) -> bool {
    if !requested.is_finite() {
        return false;
    }
    let value = requested.clamp(0., FULL);
    let [virt, main, left, right] = volume_addrs(scope);
    if write(dev, virt, value) || write(dev, main, value) {
        return true;
    }
    let l = write(dev, left, value);
    let r = write(dev, right, value);
    l || r
}
fn default_addr(scope: u32) -> Address {
    Address::global(if scope == OUTPUT {
        OUTPUT_DEVICE
    } else {
        INPUT_DEVICE
    })
}
fn default_device(scope: u32) -> u32 {
    read(SYSTEM, default_addr(scope)).unwrap_or(0)
}
fn mute_addr(scope: u32) -> Address {
    Address::new(MUTE, scope, MAIN)
}

pub(crate) fn output_state() -> (u32, Option<f32>, bool) {
    let device = default_device(OUTPUT);
    (
        device,
        volume(device, OUTPUT),
        read::<u32>(device, mute_addr(OUTPUT)).unwrap_or_default() != 0,
    )
}

pub(crate) fn set_output_mute(device:u32, muted:bool) -> bool {
    device != 0 && write(device,mute_addr(OUTPUT),u32::from(muted))
}

pub(crate) fn set_output_volume(device: u32, gain: f32) -> bool {
    device != 0 && set_volume(device, OUTPUT, gain)
}

unsafe fn ns(s: &str) -> id {
    let t = NSString::alloc(nil).init_str(s);
    msg_send![t, autorelease]
}
unsafe fn string(s: id) -> String {
    if s == nil {
        return String::new();
    }
    let p: *const i8 = msg_send![s, UTF8String];
    if p.is_null() {
        return String::new();
    }
    CStr::from_ptr(p).to_string_lossy().into_owned()
}
unsafe fn name(dev: u32) -> String {
    let val: id = read(dev, Address::global(NAME)).unwrap_or(nil);
    if val == nil {
        return String::new();
    }
    let s = string(val);
    let _: () = msg_send![val, release];
    s
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn label(parent: id, s: &str, frame: NSRect, center: bool) {
    let field: id = msg_send![class!(NSTextField),labelWithString:ns(s)];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:11f64];
    let color: id = msg_send![class!(NSColor),colorWithWhite:1f64 alpha:0.8f64];
    crate::theme::set_font(field, font);
    let _: () = msg_send![field,setTextColor:color];
    if center {
        const CENTER: isize = 1;
        let _: () = msg_send![field,setAlignment:CENTER];
    }
    let _: () = msg_send![field,setFrame:frame];
    let _: () = msg_send![parent,addSubview:field];
}
thread_local! {
    static ACTIVE:Cell<id>=const{Cell::new(nil)};
    static WATCH:RefCell<BTreeSet<(u32,Address)>>=const{RefCell::new(BTreeSet::new())};
}
thread_local! {
    static MIX:RefCell<BTreeMap<String,Channel>>=const{RefCell::new(BTreeMap::new())};
    static MIX_ERROR:Cell<Option<(&'static str, &'static str)>>=const{Cell::new(None)};
}
static SCHEDULED: AtomicBool = AtomicBool::new(false);

extern "C" fn changed(_: u32, _: u32, _: *const Address, _: *mut c_void) -> i32 {
    if !SCHEDULED.swap(true, Ordering::AcqRel) {
        unsafe {
            dispatch_async_f(
                (&raw const _dispatch_main_q).cast(),
                null_mut(),
                update_active,
            );
        }
    }
    0
}
extern "C" fn update_active(_: *mut c_void) {
    SCHEDULED.store(false, Ordering::Release);
    let view = ACTIVE.get();
    unsafe {
        if view != nil {
            refresh(view);
        } else if MIX.with_borrow(|m| !m.is_empty()) {
            sync_hidden();
        }
    }
}
fn watch(properties: BTreeSet<(u32, Address)>) {
    WATCH.with_borrow_mut(|existing| unsafe {
        let remove: Vec<_> = existing.difference(&properties).copied().collect();
        for (dev, a) in remove {
            AudioObjectRemovePropertyListener(dev, &a, changed, null_mut());
            existing.remove(&(dev, a));
        }
        for (dev, a) in properties {
            if !existing.contains(&(dev, a))
                && AudioObjectAddPropertyListener(dev, &a, changed, null_mut()) == 0
            {
                existing.insert((dev, a));
            }
        }
    });
}

extern "C" fn choose(this: &Object, _: Sel, sender: id) {
    unsafe {
        let scope: isize = msg_send![sender, tag];
        let item: id = msg_send![sender, selectedItem];
        if item == nil {
            return;
        }
        let dev: isize = msg_send![item, tag];
        if dev > 0
            && write(SYSTEM, default_addr(scope as u32), dev as u32)
            && scope as u32 == OUTPUT
        {
            write(SYSTEM, Address::global(ALERT_DEVICE), dev as u32);
        }
        refresh(this as *const _ as id);
    }
}
extern "C" fn adjust(this: &Object, _: Sel, sender: id) {
    unsafe {
        let scope: isize = msg_send![sender, tag];
        let scope = scope as u32;
        let dev = default_device(scope);
        let gain: f32 = msg_send![sender, floatValue];
        if set_volume(dev, scope, gain)
            && gain > 0.
            && read::<u32>(dev, mute_addr(scope)) == Some(1)
        {
            write(dev, mute_addr(scope), 0u32);
        }
        refresh(this as *const _ as id);
    }
}
extern "C" fn toggle(this: &Object, _: Sel, sender: id) {
    unsafe {
        let scope: isize = msg_send![sender, tag];
        let scope = scope as u32;
        let dev = default_device(scope);
        if let Some(value) = read::<u32>(dev, mute_addr(scope)) {
            write(dev, mute_addr(scope), u32::from(value == 0));
        }
        refresh(this as *const _ as id);
    }
}

unsafe fn device_menu(view: id, scope: u32, current: u32, devices: &[u32], x: f64) {
    let popup: id = msg_send![class!(NSPopUpButton), alloc];
    let popup: id = msg_send![popup,initWithFrame:rect(x,106.,180.,23.) pullsDown:NO];
    let _: () = msg_send![popup,setTag:scope as isize];
    let _: () = msg_send![popup,setTarget:view];
    let _: () = msg_send![popup,setAction:sel!(selectDevice:)];
    let menu: id = msg_send![popup, menu];
    for &dev in devices {
        if size(dev, Address::new(STREAMS, scope, MAIN)) == 0 {
            continue;
        }
        let item: id = msg_send![class!(NSMenuItem), alloc];
        let item: id = msg_send![item,initWithTitle:ns(&name(dev)) action:std::ptr::null::<c_void>() keyEquivalent:ns("")];
        let _: () = msg_send![item,setTag:dev as isize];
        let _: () = msg_send![menu,addItem:item];
        if dev == current {
            let _: () = msg_send![popup,selectItem:item];
        }
        let _: () = msg_send![item, release];
    }
    let _: () = msg_send![view,addSubview:popup];
    let _: () = msg_send![popup, release];
}

unsafe fn volume_column(view: id, scope: u32, dev: u32, x: f64) {
    let vol = volume(dev, scope);
    let muted = read::<u32>(dev, mute_addr(scope)).unwrap_or(0) != 0;
    let symbol = match (scope == OUTPUT, muted) {
        (true, false) => "speaker.wave.2.fill",
        (true, true) => "speaker.slash.fill",
        (false, false) => "mic.fill",
        (false, true) => "mic.slash.fill",
    };
    let image: id = msg_send![class!(NSImage),imageWithSystemSymbolName:ns(symbol) accessibilityDescription:nil];
    let b: id =
        msg_send![class!(NSButton),buttonWithImage:image target:view action:sel!(muteSound:)];
    let _: () = msg_send![b,setBordered:NO];
    let _: () = msg_send![b,setTag:scope as isize];
    let color: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![b,setContentTintColor:color];
    let _: () = msg_send![b,setEnabled:if writable(dev,mute_addr(scope)){YES}else{NO}];
    let (mute_label, gain_label) = if scope == OUTPUT {
        (
            crate::language::localized("Tắt tiếng đầu ra", "Output mute"),
            crate::language::localized("Âm lượng đầu ra", "Output volume"),
        )
    } else {
        (
            crate::language::localized("Tắt micrô", "Input mute"),
            crate::language::localized("Độ nhạy micrô", "Microphone gain"),
        )
    };
    let _: () = msg_send![b,setAccessibilityLabel:mute_label];
    let _: () = msg_send![b,setToolTip:mute_label];
    let _: () = msg_send![b,setFrame:rect(x,80.,46.,24.)];
    let _: () = msg_send![view,addSubview:b];
    let slider: id = msg_send![class!(NSSlider),sliderWithValue:f64::from(vol.unwrap_or(0.)) minValue:0f64 maxValue:1f64 target:view action:sel!(changeVolume:)];
    let _: () = msg_send![slider,setVertical:YES];
    let _: () = msg_send![slider,setContinuous:NO];
    let _: () = msg_send![slider,setTag:scope as isize];
    let available = vol.is_some() && volume_addrs(scope).iter().any(|a| writable(dev, *a));
    let _: () = msg_send![slider,setEnabled:if available{YES}else{NO}];
    let _: () = msg_send![slider,setAccessibilityLabel:gain_label];
    let _: () = msg_send![slider,setToolTip:gain_label];
    let _: () = msg_send![slider,setFrame:rect(x+14.,19.,18.,60.)];
    let _: () = msg_send![view,addSubview:slider];
    let percent = vol
        .map(|v| format!("{:.0}%", v * 100.))
        .unwrap_or_else(|| "—".into());
    label(view, &percent, rect(x, 0., 46., 17.), true);
}

pub unsafe fn refresh(view: id) {
    ACTIVE.set(view);
    let children: id = msg_send![view, subviews];
    let copy: id = msg_send![children, copy];
    let n: usize = msg_send![copy, count];
    for i in 0..n {
        let child: id = msg_send![copy,objectAtIndex:i];
        let _: () = msg_send![child, removeFromSuperview];
    }
    let _: () = msg_send![copy, release];
    let devices = ids(SYSTEM, DEVICES);
    let mut watches: BTreeSet<_> = [DEVICES, INPUT_DEVICE, OUTPUT_DEVICE, PROCESSES]
        .map(|p| (SYSTEM, Address::global(p)))
        .into();
    for (scope, x, menu_x) in [(OUTPUT, 0., 0.), (INPUT, 58., 188.)] {
        let current = default_device(scope);
        device_menu(view, scope, current, &devices, menu_x);
        volume_column(view, scope, current, x);
        if current != 0 {
            for addr in volume_addrs(scope).into_iter().chain([mute_addr(scope)]) {
                if size(current, addr) > 0 {
                    watches.insert((current, addr));
                }
            }
        }
    }
    let apps = applications(&mut watches);
    reconcile(&apps);
    app_columns(view, &apps);
    watch(watches);
}
pub unsafe fn hide(view: id) {
    if ACTIVE.get() == view {
        ACTIVE.set(nil);
        sync_hidden();
    }
}
extern "C" fn drop_view(this: &mut Object, _: Sel) {
    unsafe {
        hide(this);
        let _: () = msg_send![super(this, class!(NSView)), dealloc];
    }
}

pub unsafe fn make() -> id {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let mut decl = ClassDecl::new(CLASS, class!(NSView)).unwrap();
        decl.add_method(
            sel!(selectDevice:),
            choose as extern "C" fn(&Object, Sel, id),
        );
        decl.add_method(
            sel!(changeVolume:),
            adjust as extern "C" fn(&Object, Sel, id),
        );
        decl.add_method(sel!(muteSound:), toggle as extern "C" fn(&Object, Sel, id));
        decl.add_method(
            sel!(appVolume:),
            app_volume as extern "C" fn(&Object, Sel, id),
        );
        decl.add_method(sel!(appMute:), app_mute as extern "C" fn(&Object, Sel, id));
        decl.add_method(
            sel!(appReset:),
            app_reset as extern "C" fn(&Object, Sel, id),
        );
        decl.add_method(sel!(dealloc), drop_view as extern "C" fn(&mut Object, Sel));
        decl.register();
    });
    let view: id = msg_send![Class::get(CLASS).unwrap(), alloc];
    msg_send![view,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)]
}

const TAP_CHECK_MS: u64 = 2500;
const MAX_GAIN: f32 = 2.;
const UNITY_SNAP: f32 = 0.02;
const COLUMN: f64 = 62.;
const APPS_X: f64 = 125.;
const PROCESS_BUNDLE: u32 = u32::from_be_bytes(*b"pbid");

#[derive(Default)]
struct App {
    name: String,
    pid: i32,
    processes: Vec<u32>,
    active: bool,
}
struct Channel {
    gain: f32,
    muted: bool,
    vocals: Option<(std::sync::Arc<vocals::model::Model>, f32)>,
    tap: Option<process_tap::Tap>,
}
impl Default for Channel {
    fn default() -> Self {
        Self {
            gain: FULL,
            muted: false,
            vocals: None,
            tap: None,
        }
    }
}

unsafe fn applications(watches: &mut BTreeSet<(u32, Address)>) -> BTreeMap<String, App> {
    let mut result = BTreeMap::<String, App>::new();
    let workspace: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let running: id = msg_send![workspace, runningApplications];
    let count: usize = msg_send![running, count];
    let mut owners = Vec::new();
    for i in 0..count {
        let app: id = msg_send![running,objectAtIndex:i];
        let policy: isize = msg_send![app, activationPolicy];
        let pid: i32 = msg_send![app, processIdentifier];
        if policy == 0 && pid != std::process::id() as i32 {
            let bundle = string(msg_send![app, bundleIdentifier]);
            if !bundle.is_empty() {
                owners.push((pid, bundle, string(msg_send![app, localizedName])));
            }
        }
    }
    for proc in ids(SYSTEM, PROCESSES) {
        let active = Address::global(PROCESS_ACTIVE);
        let Some(pid) = read::<i32>(proc, Address::global(PROCESS_PID)) else {
            continue;
        };
        let bundle = read::<id>(proc, Address::global(PROCESS_BUNDLE))
            .filter(|p| *p != nil)
            .map(|s| {
                let text = string(s);
                let _: () = msg_send![s, release];
                text
            })
            .unwrap_or_default();
        let owner = owners.iter().find(|(p, _, _)| *p == pid).or_else(|| {
            owners
                .iter()
                .filter(|(_, bid, _)| {
                    bundle == *bid || bundle.strip_prefix(bid).is_some_and(|s| s.starts_with('.'))
                })
                .max_by_key(|(_, id, _)| id.len())
        });
        let Some((owner_pid, bid, title)) = owner else {
            continue;
        };
        watches.insert((proc, active));
        let row = result.entry(bid.clone()).or_default();
        row.name.clone_from(title);
        row.pid = *owner_pid;
        row.processes.push(proc);
        row.active |= read::<u32>(proc, active).unwrap_or(0) != 0;
    }
    result
}

extern "C" {
    fn dispatch_time(when: u64, delta: i64) -> u64;
    fn dispatch_after_f(
        when: u64,
        q: *const c_void,
        ctx: *mut c_void,
        f: extern "C" fn(*mut c_void),
    );
}

unsafe fn reconcile(apps: &BTreeMap<String, App>) {
    let output = default_device(OUTPUT);
    MIX.with_borrow_mut(|mix| {
        mix.retain(|bid, ch| {
            let Some(app) = apps.get(bid) else {
                return false;
            };
            if output == 0 {
                ch.tap = None;
                return true;
            }
            let gain = if ch.muted { 0. } else { ch.gain };
            if gain == FULL && ch.vocals.is_none() {
                return false;
            }
            if let Some(tap) = &mut ch.tap {
                if tap.output == output
                    && tap.processes == app.processes
                    && tap.separating() == ch.vocals.is_some()
                {
                    if app.active
                        && !tap.heard()
                        && tap.created.elapsed() >= std::time::Duration::from_millis(TAP_CHECK_MS)
                    {
                        MIX_ERROR.set(Some((
                            "Chưa nhận được âm thanh. Kiểm tra quyền ghi âm thanh hệ thống.",
                            "No audio received. Check System Audio Recording permission.",
                        )));
                        return false;
                    }
                    tap.set(gain);
                    if let Some((_, cut)) = &ch.vocals {
                        tap.cut(*cut);
                    }
                    return true;
                }
            }
            ch.tap = None;
            match process_tap::Tap::open(app.processes.clone(), output, gain, ch.vocals.clone()) {
                Ok(tap) => {
                    ch.tap = Some(tap);
                    const NANOS_PER_MILLI: i64 = 1_000_000;
                    let when = dispatch_time(0, TAP_CHECK_MS as i64 * NANOS_PER_MILLI);
                    dispatch_after_f(
                        when,
                        (&raw const _dispatch_main_q).cast(),
                        null_mut(),
                        update_active,
                    );
                    true
                }
                Err(err) => {
                    MIX_ERROR.set(Some(err));
                    false
                }
            }
        })
    });
}

unsafe fn sync_hidden() {
    let mut watches = BTreeSet::new();
    if MIX.with_borrow(|m| !m.is_empty()) {
        watches.extend([PROCESSES, OUTPUT_DEVICE].map(|sel| (SYSTEM, Address::global(sel))));
        let apps = applications(&mut watches);
        reconcile(&apps);
        if MIX.with_borrow(|m| m.is_empty()) {
            watches.clear();
        }
    }
    watch(watches);
}

pub(crate) const VOCAL_HANDOFF: std::time::Duration = std::time::Duration::from_millis(250);
thread_local! {static VOCAL_ROUTE_GENERATION:Cell<usize>=const{Cell::new(1)};}
pub(crate) unsafe fn defer_vocal_release() {
    extern "C" fn expire(ctx: *mut c_void) {
        if VOCAL_ROUTE_GENERATION.get() == ctx as usize {
            unsafe {
                vocal_route("", None, 0.);
            }
        }
    }
    let now = dispatch_time(0, VOCAL_HANDOFF.as_nanos() as i64);
    dispatch_after_f(
        now,
        (&raw const _dispatch_main_q).cast(),
        VOCAL_ROUTE_GENERATION.get() as *mut c_void,
        expire,
    );
}
pub(crate) unsafe fn vocal_route(
    source: &str,
    model: Option<std::sync::Arc<vocals::model::Model>>,
    cut: f32,
) -> bool {
    VOCAL_ROUTE_GENERATION.set(VOCAL_ROUTE_GENERATION.get().wrapping_add(1));
    MIX.with_borrow_mut(|m| {
        for (bid, ch) in m.iter_mut() {
            if bid != source || model.is_none() {
                ch.vocals = None;
            }
        }
        if let Some(model) = model {
            if !source.is_empty() {
                m.entry(source.to_owned()).or_default().vocals = Some((model, cut));
            }
        }
    });
    let view = ACTIVE.get();
    if view == nil {
        sync_hidden()
    } else {
        refresh(view)
    }
    vocal_active(source)
}
pub(crate) fn vocal_active(source: &str) -> bool {
    MIX.with_borrow(|m| {
        m.get(source)
            .and_then(|ch| ch.tap.as_ref())
            .is_some_and(|t| t.separating())
    })
}
pub(crate) fn vocal_delay() -> f64 {
    MIX.with_borrow(|m| {
        m.values()
            .filter_map(|c| c.tap.as_ref())
            .map(|t| t.latency)
            .fold(0., f64::max)
    })
}
fn separation_latency(output: u32, rate: f64) -> f64 {
    const LATENCY: u32 = u32::from_be_bytes(*b"ltnc");
    const SAFETY: u32 = u32::from_be_bytes(*b"saft");
    const BUFFER: u32 = u32::from_be_bytes(*b"fsiz");
    const STREAMS: u32 = u32::from_be_bytes(*b"stm#");
    const AGGREGATE_FRAMES: f64 = 2048.;
    let device_frames: f64 = [LATENCY, SAFETY, BUFFER]
        .into_iter()
        .filter_map(|k| read::<u32>(output, Address::new(k, OUTPUT, MAIN)))
        .map(f64::from)
        .sum();
    let stream_frames = ids_at(output, Address::new(STREAMS, OUTPUT, MAIN))
        .first()
        .and_then(|s| read::<u32>(*s, Address::global(LATENCY)))
        .unwrap_or(0);
    vocals::DELAY + (AGGREGATE_FRAMES + device_frames + f64::from(stream_frames)) / rate
}
pub(crate) fn flush_vocals(source: &str) {
    MIX.with_borrow(|m| {
        if let Some(t) = m.get(source).and_then(|ch| ch.tap.as_ref()) {
            t.flush();
        }
    });
}
unsafe fn key(sender: id) -> String {
    let cell: id = msg_send![sender, cell];
    string(msg_send![cell, representedObject])
}
extern "C" fn app_volume(this: &Object, _: Sel, sender: id) {
    unsafe {
        let value: f32 = msg_send![sender, floatValue];
        if !value.is_finite() {
            return;
        }
        let value = if (value - FULL).abs() < UNITY_SNAP {
            FULL
        } else {
            value.clamp(0., MAX_GAIN)
        };
        MIX.with_borrow_mut(|mix| {
            let ch = mix.entry(key(sender)).or_default();
            ch.gain = value;
            if value > 0. {
                ch.muted = false;
            }
        });
        MIX_ERROR.set(None);
        refresh(this as *const _ as id);
    }
}
extern "C" fn app_mute(this: &Object, _: Sel, sender: id) {
    unsafe {
        MIX.with_borrow_mut(|mix| {
            let ch = mix.entry(key(sender)).or_default();
            ch.muted = !ch.muted;
        });
        MIX_ERROR.set(None);
        refresh(this as *const _ as id);
    }
}
extern "C" fn app_reset(this: &Object, _: Sel, sender: id) {
    unsafe {
        MIX.with_borrow_mut(|mix| mix.remove(&key(sender)));
        MIX_ERROR.set(None);
        refresh(this as *const _ as id);
    }
}
unsafe fn app_control(doc: id, control: id, bid: &str, frame: NSRect) {
    let cell: id = msg_send![control, cell];
    let _: () = msg_send![cell,setRepresentedObject:ns(bid)];
    let _: () = msg_send![control,setFrame:frame];
    let _: () = msg_send![doc,addSubview:control];
}

unsafe fn app_columns(view: id, apps: &BTreeMap<String, App>) {
    if let Some((vi, en)) = MIX_ERROR.get() {
        let message = if crate::language::is_vietnamese() {
            vi
        } else {
            en
        };
        label(view, message, rect(APPS_X, 77., WIDTH - APPS_X, 24.), false);
    }
    let mut shown: Vec<_> = apps
        .iter()
        .filter(|(k, a)| a.active || MIX.with_borrow(|m| m.contains_key(*k)))
        .collect();
    shown.sort_by_key(|(_, a)| (!a.active, &a.name));
    if shown.is_empty() {
        if MIX_ERROR.get().is_none() {
            let msg = if crate::language::is_vietnamese() {
                "Chưa có app nào đang phát âm thanh."
            } else {
                "No app is playing audio."
            };
            label(view, msg, rect(APPS_X, 39., WIDTH - APPS_X, 23.), false);
        }
        return;
    }
    let scroll: id = msg_send![class!(NSScrollView), alloc];
    let height = if MIX_ERROR.get().is_some() { 78. } else { 103. };
    let scroll: id = msg_send![scroll,initWithFrame:rect(APPS_X,0.,WIDTH-APPS_X,height)];
    let _: () = msg_send![scroll,setDrawsBackground:NO];
    let doc: id = msg_send![class!(NSView), alloc];
    let doc: id = msg_send![doc,initWithFrame:rect(0.,0.,COLUMN*shown.len() as f64,height)];
    for (i, (bid, app)) in shown.into_iter().enumerate() {
        let x = i as f64 * COLUMN;
        let (gain, muted) =
            MIX.with_borrow(|m| m.get(bid).map_or((FULL, false), |ch| (ch.gain, ch.muted)));
        let mute: id = msg_send![class!(NSButton),buttonWithTitle:ns(&app.name) target:view action:sel!(appMute:)];
        let running: id =
            msg_send![class!(NSRunningApplication),runningApplicationWithProcessIdentifier:app.pid];
        if running != nil {
            let image: id = msg_send![running, icon];
            if image != nil {
                const IMAGE_ONLY: usize = 1;
                let _: () = msg_send![mute,setImage:image];
                let _: () = msg_send![mute,setImagePosition:IMAGE_ONLY];
            }
        }
        let _: () = msg_send![mute,setAccessibilityLabel:ns(&app.name)];
        let _: () = msg_send![mute,setBordered:NO];
        let _: () = msg_send![mute,setToolTip:ns(&app.name)];
        app_control(doc, mute, bid, rect(x, height - 22., COLUMN, 22.));
        let slider: id = msg_send![class!(NSSlider),sliderWithValue:if muted{0.}else{f64::from(gain)} minValue:0f64 maxValue:1f64 target:view action:sel!(appVolume:)];
        let _: () = msg_send![slider,setVertical:YES];
        let _: () = msg_send![slider,setContinuous:NO];
        let _: () = msg_send![slider,setAccessibilityLabel:ns(&app.name)];
        app_control(
            doc,
            slider,
            bid,
            rect(x + (COLUMN - 18.) / 2., 18., 18., height - 40.),
        );
        if muted || gain != FULL {
            let title = if muted {
                if crate::language::is_vietnamese() {
                    "Tắt ↺"
                } else {
                    "Off ↺"
                }
                .into()
            } else {
                format!("{:.0}% ↺", 100. * gain)
            };
            let reset: id = msg_send![class!(NSButton),buttonWithTitle:ns(&title) target:view action:sel!(appReset:)];
            let _: () = msg_send![reset,setBordered:NO];
            app_control(doc, reset, bid, rect(x, 0., COLUMN, 18.));
        } else {
            label(doc, "100%", rect(x, 0., COLUMN, 17.), true);
        }
    }
    let _: () = msg_send![scroll,setDocumentView:doc];
    let _: () = msg_send![view,addSubview:scroll];
    let _: () = msg_send![doc, release];
    let _: () = msg_send![scroll, release];
}

mod process_tap {
    use super::*;
    use std::ffi::c_char;
    use std::sync::atomic::{AtomicBool, AtomicU32};

    const DEVICE_UID: u32 = u32::from_be_bytes(*b"uid ");
    const STREAM_FORMAT: u32 = u32::from_be_bytes(*b"sfmt");
    const BIG_ENDIAN: u32 = 1 << 1;
    const FORMAT: u32 = u32::from_be_bytes(*b"tfmt");
    const PCM: u32 = u32::from_be_bytes(*b"lpcm");
    const NON_INTERLEAVED: u32 = 1 << 5;
    const FLOAT: u32 = 1;
    const MUTED_WHEN_TAPPED: isize = 2;
    const SIGNAL_FLOOR: f32 = 1e-6;
    const FLOAT_BITS: u32 = 32;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Format {
        rate: f64,
        format: u32,
        flags: u32,
        packet_bytes: u32,
        frames_per_packet: u32,
        bytes_per_frame: u32,
        channels: u32,
        bits: u32,
        reserved: u32,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Buffer {
        channels: u32,
        bytes: u32,
        data: *mut f32,
    }
    #[repr(C)]
    struct BufferList {
        count: u32,
        first: [Buffer; 1],
    }

    type Proc = unsafe extern "C" fn(
        u32,
        *const c_void,
        *const BufferList,
        *const c_void,
        *mut BufferList,
        *const c_void,
        *mut c_void,
    ) -> i32;
    type CreateTap = unsafe extern "C" fn(id, *mut u32) -> i32;
    type DestroyTap = unsafe extern "C" fn(u32) -> i32;
    extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn AudioHardwareCreateAggregateDevice(config: id, result: *mut u32) -> i32;
        fn AudioHardwareDestroyAggregateDevice(dev: u32) -> i32;
        fn AudioDeviceCreateIOProcID(
            dev: u32,
            proc: Proc,
            data: *mut c_void,
            proc_id: *mut *mut c_void,
        ) -> i32;
        fn AudioDeviceDestroyIOProcID(dev: u32, proc_id: *mut c_void) -> i32;
        fn AudioDeviceStart(dev: u32, proc_id: *mut c_void) -> i32;
        fn AudioDeviceStop(dev: u32, proc_id: *mut c_void) -> i32;
    }
    const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
    fn api() -> Option<(CreateTap, DestroyTap)> {
        unsafe {
            let create = dlsym(RTLD_DEFAULT, c"AudioHardwareCreateProcessTap".as_ptr());
            let destroy = dlsym(RTLD_DEFAULT, c"AudioHardwareDestroyProcessTap".as_ptr());
            if create.is_null() || destroy.is_null() {
                None
            } else {
                Some((
                    std::mem::transmute::<*mut c_void, CreateTap>(create),
                    std::mem::transmute::<*mut c_void, DestroyTap>(destroy),
                ))
            }
        }
    }
    struct RenderState {
        target: AtomicU32,
        previous: AtomicU32,
        heard: AtomicBool,
        channels: u32,
        planar: bool,
        vocals: Option<vocals::Stream>,
    }

    impl RenderState {
        fn new(gain: f32, channels: u32, planar: bool) -> Self {
            Self {
                target: AtomicU32::new(gain.to_bits()),
                previous: AtomicU32::new(gain.to_bits()),
                heard: AtomicBool::new(false),
                channels,
                planar,
                vocals: None,
            }
        }
        unsafe fn render(&self, input: &[Buffer], out: &[Buffer]) {
            for b in out {
                if !b.data.is_null() {
                    std::ptr::write_bytes(b.data.cast::<u8>(), 0, b.bytes as usize);
                }
            }
            let needed = if self.planar {
                self.channels as usize
            } else {
                1
            };
            if input.len() < needed || needed == 0 {
                return;
            }
            let tap = &input[input.len() - needed..];
            let l = tap[0];
            let r = if self.planar && needed > 1 { tap[1] } else { l };
            if l.data.is_null() || r.data.is_null() || l.channels == 0 || r.channels == 0 {
                return;
            }
            let l_stride = l.channels as usize;
            let r_stride = r.channels as usize;
            let src_frames = (l.bytes as usize / size_of::<f32>() / l_stride)
                .min(r.bytes as usize / size_of::<f32>() / r_stride);
            let right = if !self.planar && l_stride > 1 {
                r.data.add(1)
            } else {
                r.data
            };
            let target = f32::from_bits(self.target.load(Ordering::Relaxed));
            let start = f32::from_bits(self.previous.swap(target.to_bits(), Ordering::Relaxed));
            let mono = out.len() == 1 && out[0].channels == 1;
            let block = self.vocals.as_ref().filter(|_| !mono).map(|v| {
                v.block(src_frames, |i| {
                    [*l.data.add(i * l_stride), *right.add(i * r_stride)]
                })
            });
            let mut channel = 0;
            let mut heard = false;
            for b in out {
                if b.data.is_null() || b.channels == 0 || channel >= 2 {
                    continue;
                }
                let stride = b.channels as usize;
                let frames = src_frames.min(b.bytes as usize / size_of::<f32>() / stride);
                for lane in 0..stride.min(2 - channel) {
                    for i in 0..frames {
                        let left = *l.data.add(i * l_stride);
                        let right = *right.add(i * r_stride);
                        let value = if let Some(block) = &block {
                            block.sample(i)[channel + lane]
                        } else if mono {
                            (left + right) * 0.5
                        } else if channel + lane == 0 {
                            left
                        } else {
                            right
                        };
                        heard |= left.abs().max(right.abs()) > SIGNAL_FLOOR;
                        let gain = start + (target - start) * (i + 1) as f32 / frames as f32;
                        *b.data.add(i * stride + lane) = (value * gain).clamp(-1., 1.);
                    }
                }
                channel += stride;
            }
            if heard {
                self.heard.store(true, Ordering::Relaxed);
            }
        }
    }

    unsafe extern "C" fn render(
        _: u32,
        _: *const c_void,
        input: *const BufferList,
        _: *const c_void,
        output: *mut BufferList,
        _: *const c_void,
        context: *mut c_void,
    ) -> i32 {
        if input.is_null() || output.is_null() || context.is_null() {
            return 0;
        }
        let input = std::slice::from_raw_parts(
            std::ptr::addr_of!((*input).first).cast::<Buffer>(),
            (*input).count as usize,
        );
        let output = std::slice::from_raw_parts(
            std::ptr::addr_of!((*output).first).cast::<Buffer>(),
            (*output).count as usize,
        );
        (&*context.cast::<RenderState>()).render(input, output);
        0
    }

    unsafe fn dictionary(pairs: &[(&str, id)]) -> id {
        let d: id = msg_send![class!(NSMutableDictionary),dictionaryWithCapacity:pairs.len()];
        for &(k, v) in pairs {
            let _: () = msg_send![d,setObject:v forKey:ns(k)];
        }
        d
    }

    pub(super) struct Tap {
        tap: u32,
        aggregate: u32,
        proc_id: *mut c_void,
        started: bool,
        destroy: DestroyTap,
        state: Box<RenderState>,
        pub(super) processes: Vec<u32>,
        pub(super) output: u32,
        pub(super) created: std::time::Instant,
        pub(super) latency: f64,
    }

    impl Tap {
        pub(super) unsafe fn open(
            processes: Vec<u32>,
            output: u32,
            gain: f32,
            vocals: Option<(std::sync::Arc<vocals::model::Model>, f32)>,
        ) -> Result<Self, (&'static str, &'static str)> {
            let (create, destroy) =
                api().ok_or(("Cần macOS 14.2 trở lên", "Requires macOS 14.2"))?;
            let desc = Class::get("CATapDescription").ok_or((
                "CoreAudio chưa hỗ trợ thu âm theo ứng dụng",
                "Missing CoreAudio process taps",
            ))?;
            let owner: id = read(output, Address::global(DEVICE_UID))
                .filter(|p: &id| *p != nil)
                .ok_or(("Thiết bị đầu ra chưa sẵn sàng", "Output device unavailable"))?;
            let uid: id = msg_send![owner, autorelease];
            let numbers: id = msg_send![class!(NSMutableArray), array];
            for p in &processes {
                let value: id = msg_send![class!(NSNumber), numberWithUnsignedInt:*p];
                let _: () = msg_send![numbers,addObject:value];
            }
            let desc: id = msg_send![desc, alloc];
            let desc: id = msg_send![desc,initStereoMixdownOfProcesses:numbers];
            if desc == nil {
                return Err((
                    "Tiến trình âm thanh chưa sẵn sàng",
                    "Audio process unavailable",
                ));
            }
            let desc: id = msg_send![desc, autorelease];
            let uuid: id = msg_send![class!(NSUUID), UUID];
            let _: () = msg_send![desc,setUUID:uuid];
            let _: () = msg_send![desc,setPrivate:YES];
            let _: () = msg_send![desc,setMuteBehavior:MUTED_WHEN_TAPPED];
            let mut tap = Self {
                tap: 0,
                aggregate: 0,
                proc_id: null_mut(),
                started: false,
                destroy,
                state: Box::new(RenderState::new(gain, 2, false)),
                processes,
                output,
                created: std::time::Instant::now(),
                latency: 0.,
            };
            if create(desc, &mut tap.tap) != 0 {
                return Err((
                    "Cần quyền ghi âm thanh hệ thống",
                    "System Audio Recording access required",
                ));
            }
            let fmt: Format = read(tap.tap, Address::global(FORMAT)).ok_or((
                "Không tìm thấy định dạng âm thanh nguồn",
                "Missing tap audio format",
            ))?;
            if fmt.format != PCM
                || fmt.flags & FLOAT == 0
                || fmt.flags & BIG_ENDIAN != 0
                || fmt.bits != FLOAT_BITS
                || fmt.channels == 0
                || fmt.channels > 2
            {
                return Err((
                    "Định dạng âm thanh nguồn chưa được hỗ trợ",
                    "Unsupported tap format",
                ));
            }
            if let Some((model, level)) = vocals {
                tap.latency = separation_latency(output, fmt.rate);
                if fmt.channels != 2 {
                    return Err((
                        "Cần âm thanh stereo để tách giọng",
                        "Vocal separation needs stereo audio",
                    ));
                }
                tap.state.vocals = Some(
                    vocals::Stream::new(model, fmt.rate, level)
                        .ok_or(("Tần số lấy mẫu chưa được hỗ trợ", "Unsupported sample rate"))?,
                );
            }
            tap.state.channels = fmt.channels;
            tap.state.planar = fmt.flags & NON_INTERLEAVED != 0;
            let yes: id = msg_send![class!(NSNumber),numberWithBool:YES];
            let no: id = msg_send![class!(NSNumber),numberWithBool:NO];
            let device = dictionary(&[("uid", uid)]);
            let tap_uid: id = msg_send![uuid, UUIDString];
            let subtap = dictionary(&[("uid", tap_uid), ("drift", yes)]);
            let outputs: id = msg_send![class!(NSArray),arrayWithObject:device];
            let taps: id = msg_send![class!(NSArray),arrayWithObject:subtap];
            let aggregate_uuid: id = msg_send![class!(NSUUID), UUID];
            let aggregate_uid: id = msg_send![aggregate_uuid, UUIDString];
            let config = dictionary(&[
                ("name", ns("Notch Volume")),
                ("uid", aggregate_uid),
                ("master", uid),
                ("private", yes),
                ("stacked", no),
                ("tapautostart", yes),
                ("subdevices", outputs),
                ("taps", taps),
            ]);
            if AudioHardwareCreateAggregateDevice(config, &mut tap.aggregate) != 0 {
                return Err(("Chưa thể định tuyến âm thanh", "Audio routing unavailable"));
            }
            let streams = ids_at(tap.aggregate, Address::new(STREAMS, OUTPUT, MAIN));
            if streams.is_empty()
                || !streams.iter().all(|&s| {
                    read::<Format>(s, Address::global(STREAM_FORMAT)).is_some_and(|f| {
                        f.format == PCM
                            && f.flags & FLOAT != 0
                            && f.flags & BIG_ENDIAN == 0
                            && f.bits == FLOAT_BITS
                    })
                })
            {
                return Err((
                    "Định dạng đầu ra chưa được hỗ trợ",
                    "Unsupported output format",
                ));
            }
            let context = (&mut *tap.state as *mut RenderState).cast();
            if AudioDeviceCreateIOProcID(tap.aggregate, render, context, &mut tap.proc_id) != 0 {
                return Err(("Đầu ra âm thanh chưa sẵn sàng", "Audio output unavailable"));
            }
            if AudioDeviceStart(tap.aggregate, tap.proc_id) != 0 {
                return Err((
                    "Không thể khởi động tuyến âm thanh",
                    "Could not start the audio route",
                ));
            }
            tap.started = true;
            Ok(tap)
        }
        pub(super) fn set(&mut self, gain: f32) {
            self.state.target.store(gain.to_bits(), Ordering::Relaxed);
        }
        pub(super) fn separating(&self) -> bool {
            self.state.vocals.is_some()
        }
        pub(super) fn cut(&self, level: f32) {
            if let Some(v) = &self.state.vocals {
                v.set(level);
            }
        }
        pub(super) fn flush(&self) {
            if let Some(v) = &self.state.vocals {
                v.flush();
            }
        }
        pub(super) fn heard(&self) -> bool {
            self.state.heard.load(Ordering::Relaxed)
        }
    }
    impl Drop for Tap {
        fn drop(&mut self) {
            unsafe {
                if self.started {
                    AudioDeviceStop(self.aggregate, self.proc_id);
                }
                if !self.proc_id.is_null() {
                    AudioDeviceDestroyIOProcID(self.aggregate, self.proc_id);
                }
                if self.aggregate != 0 {
                    AudioHardwareDestroyAggregateDevice(self.aggregate);
                }
                if self.tap != 0 {
                    (self.destroy)(self.tap);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn buffer(samples: &mut [f32], channels: u32) -> Buffer {
            Buffer {
                channels,
                bytes: size_of_val(samples) as u32,
                data: samples.as_mut_ptr(),
            }
        }
        #[test]
        fn interleaved_and_planar_samples_are_scaled() {
            let mut samples = [0.8, -0.4, 1., 0.2];
            let mut sink = [0.; 4];
            let state = RenderState::new(0.5, 2, false);
            unsafe { state.render(&[buffer(&mut samples, 2)], &[buffer(&mut sink, 2)]) };
            assert_eq!(sink, [0.4, -0.2, 0.5, 0.1]);
            assert!(state.heard.load(Ordering::Relaxed));
            let (mut l, mut r) = ([1., 0.5], [-0.5, 1.]);
            let state = RenderState::new(0.5, 2, true);
            unsafe {
                state.render(
                    &[buffer(&mut l, 1), buffer(&mut r, 1)],
                    &[buffer(&mut sink, 2)],
                )
            };
            assert_eq!(sink, [0.5, -0.25, 0.25, 0.5]);
        }
    }
}

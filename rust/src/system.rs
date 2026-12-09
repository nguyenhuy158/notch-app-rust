use cocoa::base::{id, nil, BOOL, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::collections::BTreeMap;
use std::ffi::CStr;
use std::mem::zeroed;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::Instant;

const PANEL_W: f64 = 580.;
const PANEL_H: f64 = 130.;
const COLS: usize = 3;
const ROWS: usize = 2;
const METRICS: usize = COLS * ROWS;
const INTERVAL: f64 = 1.5;
const TOLERANCE: f64 = 0.3;
const FIRST_DELTA_DELAY: f64 = 0.6;
const DISK_STRIDE: usize = 10;
const PERCENT: f64 = 100.;
const GIB: f64 = 1_073_741_824.;
const GB: f64 = 1_000_000_000.;
const KILO: f64 = 1000.;
const MEGA: f64 = 1_000_000.;
const MISSING: &str = "--";
const DATA_IVAR: &str = "systemState";
const CORE_COLOR: [f64; 3] = [0.32, 0.85, 0.62];
const MEMORY_COLOR: [f64; 3] = [0.42, 0.65, 1.0];
const POWER_COLOR: [f64; 3] = [0.68, 0.88, 0.32];
const NETWORK_COLOR: [f64; 3] = [0.32, 0.80, 0.95];
const DISK_COLOR: [f64; 3] = [0.70, 0.60, 1.0];
const HOT_COLOR: [f64; 3] = [1.0, 0.36, 0.33];
const RING_SIZE: f64 = 40.;
const TICKS: usize = 30;
const UNUSED: [f64; 3] = [0.14; 3];
const LOCAL_DISK: &str = "/";
const CAPACITY: &str = "NSURLVolumeTotalCapacityKey";
const AVAILABLE: &str = "NSURLVolumeAvailableCapacityForImportantUsageKey";

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPSGetProvidingPowerSourceType(info: id) -> id;
    fn IOPSCopyPowerSourcesInfo() -> id;
    fn IOPSCopyPowerSourcesList(info: id) -> id;
    fn IOPSGetPowerSourceDescription(info: id, source: id) -> id;
    fn IOServiceMatching(name: *const libc::c_char) -> id;
    fn IOServiceGetMatchingService(port: u32, dict: id) -> u32;
    fn IORegistryEntryCreateCFProperty(entry: u32, key: id, allocator: id, options: u32) -> id;
    fn IOObjectRelease(obj: u32) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(obj: id);
}

type Traffic = BTreeMap<Vec<u8>, (u32, u32)>;
type Disk = (u64, u64);
struct State {
    cpu: Option<[u32; 4]>,
    net: Option<(Traffic, Instant)>,
    disk: Option<Disk>,
    tick: usize,
    timer: id,
    tiles: [Tile; METRICS],
    values: [Metric; METRICS],
}
#[derive(Clone, Copy)]
struct Tile {
    symbol: id,
    title: id,
    value: id,
    detail: id,
}
#[derive(Default)]
struct Metric {
    symbol: &'static str,
    title: &'static str,
    value: String,
    detail: String,
    level: f64,
    color: [f64; 3],
}
struct Battery {
    fraction: f64,
    ac: bool,
    charging: bool,
}
fn host() -> u32 {
    static HOST: OnceLock<u32> = OnceLock::new();
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}
unsafe fn cpu_ticks() -> Option<[u32; 4]> {
    let mut stats: libc::host_cpu_load_info = zeroed();
    let mut size = libc::HOST_CPU_LOAD_INFO_COUNT;
    (libc::host_statistics(
        host(),
        libc::HOST_CPU_LOAD_INFO,
        (&raw mut stats).cast(),
        &mut size,
    ) == libc::KERN_SUCCESS)
        .then_some(stats.cpu_ticks)
}
fn cpu_load(prev: [u32; 4], cur: [u32; 4]) -> Option<f64> {
    let delta = std::array::from_fn::<_, 4, _>(|i| u64::from(cur[i].wrapping_sub(prev[i])));
    let total = delta.iter().sum::<u64>();
    (total > 0).then(|| (total - delta[libc::CPU_STATE_IDLE as usize]) as f64 / total as f64)
}
unsafe fn used_memory() -> Option<u64> {
    let mut stats: libc::vm_statistics64 = zeroed();
    let mut size = libc::HOST_VM_INFO64_COUNT;
    if libc::host_statistics64(
        host(),
        libc::HOST_VM_INFO64,
        (&raw mut stats).cast(),
        &mut size,
    ) != libc::KERN_SUCCESS
    {
        return None;
    }
    let pages = u64::from(
        stats
            .internal_page_count
            .saturating_sub(stats.purgeable_count),
    ) + u64::from(stats.wire_count)
        + u64::from(stats.compressor_page_count);
    let page = libc::sysconf(libc::_SC_PAGESIZE);
    (page > 0).then(|| pages * page as u64)
}
unsafe fn network() -> Option<Traffic> {
    let mut head = null_mut();
    if libc::getifaddrs(&mut head) != 0 {
        return None;
    }
    let mut totals = Traffic::new();
    let mut next = head;
    while let Some(ifa) = next.as_ref() {
        next = ifa.ifa_next;
        let flags = ifa.ifa_flags as i32;
        let active = libc::IFF_UP | libc::IFF_RUNNING;
        if flags & active != active
            || flags & libc::IFF_LOOPBACK != 0
            || ifa.ifa_addr.is_null()
            || (*ifa.ifa_addr).sa_family as i32 != libc::AF_LINK
            || ifa.ifa_data.is_null()
        {
            continue;
        }
        let name = CStr::from_ptr(ifa.ifa_name).to_bytes();
        if name.starts_with(b"en") || name.starts_with(b"pdp_ip") {
            let data = &*ifa.ifa_data.cast::<libc::if_data>();
            totals.insert(name.to_vec(), (data.ifi_ibytes, data.ifi_obytes));
        }
    }
    libc::freeifaddrs(head);
    Some(totals)
}
fn rates(prev: &Traffic, cur: &Traffic, dt: f64) -> Option<(f64, f64)> {
    if dt <= 0.2 {
        return None;
    }
    let (mut down, mut up) = (0u64, 0u64);
    for (name, (rx, tx)) in cur {
        if let Some((old_rx, old_tx)) = prev.get(name) {
            down += u64::from(rx.wrapping_sub(*old_rx));
            up += u64::from(tx.wrapping_sub(*old_tx));
        }
    }
    Some((down as f64 / dt, up as f64 / dt))
}
unsafe fn string(s: &str) -> id {
    let value = NSString::alloc(nil).init_str(s);
    msg_send![value, autorelease]
}
unsafe fn matches(s: id, value: &str) -> bool {
    s != nil && {
        let eq: BOOL = msg_send![s,isEqualToString:string(value)];
        eq == YES
    }
}
unsafe fn vietnamese() -> bool {
    let defaults: id = msg_send![class!(NSUserDefaults), standardUserDefaults];
    let pref: id = msg_send![defaults,stringForKey:string("language")];
    if matches(pref, "vi") {
        return true;
    }
    if matches(pref, "en") {
        return false;
    }
    let langs: id = msg_send![class!(NSLocale), preferredLanguages];
    let lang: id = msg_send![langs, firstObject];
    lang != nil && {
        let vi: BOOL = msg_send![lang,hasPrefix:string("vi")];
        vi == YES
    }
}
unsafe fn disk() -> Option<Disk> {
    let url: id = msg_send![class!(NSURL),fileURLWithPath:string(LOCAL_DISK)];
    let number = |key: &str| -> Option<u64> {
        let mut value: id = nil;
        let ok: BOOL =
            msg_send![url,getResourceValue:&mut value forKey:string(key) error:null_mut::<id>()];
        if ok == YES && value != nil {
            Some(msg_send![value, unsignedLongLongValue])
        } else {
            None
        }
    };
    Some((number(AVAILABLE)?, number(CAPACITY)?))
}
unsafe fn property(d: id, key: &str) -> id {
    msg_send![d,objectForKey:string(key)]
}
unsafe fn watts() -> Option<f64> {
    let service = IOServiceGetMatchingService(0, IOServiceMatching(c"AppleSmartBattery".as_ptr()));
    if service == 0 {
        return None;
    }
    let read = |key: &str| -> Option<i64> {
        let number = IORegistryEntryCreateCFProperty(service, string(key), nil, 0);
        if number == nil {
            return None;
        }
        let value: i64 = msg_send![number, longLongValue];
        CFRelease(number);
        Some(value)
    };
    let voltage = read("Voltage");
    let current = read("Amperage");
    IOObjectRelease(service);
    Some(voltage? as f64 * current? as f64 / MEGA)
}
unsafe fn battery() -> Option<Battery> {
    let info = IOPSCopyPowerSourcesInfo();
    if info == nil {
        return None;
    }
    let sources = IOPSCopyPowerSourcesList(info);
    let mut result = None;
    if sources != nil {
        let n: usize = msg_send![sources, count];
        for i in 0..n {
            let src: id = msg_send![sources,objectAtIndex:i];
            let desc = IOPSGetPowerSourceDescription(info, src);
            if desc == nil || !matches(property(desc, "Type"), "InternalBattery") {
                continue;
            }
            let current = property(desc, "Current Capacity");
            let maximum = property(desc, "Max Capacity");
            if current == nil || maximum == nil {
                continue;
            }
            let now: f64 = msg_send![current, doubleValue];
            let max: f64 = msg_send![maximum, doubleValue];
            if max > 0. {
                result = Some(Battery {
                    fraction: (now / max).clamp(0., 1.),
                    ac: matches(IOPSGetProvidingPowerSourceType(info), "AC Power"),
                    charging: {
                        let value = property(desc, "Is Charging");
                        value != nil && {
                            let b: cocoa::base::BOOL = msg_send![value, boolValue];
                            b == YES
                        }
                    },
                });
                break;
            }
        }
        CFRelease(sources);
    }
    CFRelease(info);
    result
}
pub(crate) unsafe fn battery_status() -> Option<crate::power_alerts::Status> {
    const FULL_PERCENT: f64 = 100.;
    battery().map(|b| crate::power_alerts::Status {
        percent: (b.fraction * FULL_PERCENT).round() as u8,
        ac: b.ac,
        charging: b.charging,
    })
}
fn rate(x: f64) -> String {
    if x >= MEGA {
        let v = x / MEGA;
        if v >= 100. {
            format!("{v:.0} MB/s")
        } else {
            format!("{v:.1} MB/s")
        }
    } else if x >= KILO {
        format!("{:.0} KB/s", x / KILO)
    } else {
        format!("{x:.0} B/s")
    }
}
fn pct(f: Option<f64>) -> String {
    f.map_or_else(|| MISSING.into(), |x| format!("{:.0} %", x * PERCENT))
}
fn tile(
    symbol: &'static str,
    title: &'static str,
    color: [f64; 3],
    level: Option<f64>,
    detail: String,
) -> Metric {
    Metric {
        symbol,
        title,
        color,
        level: level.unwrap_or_default().clamp(0., 1.),
        value: pct(level),
        detail,
    }
}
unsafe fn sample(st: &mut State) {
    let vi = vietnamese();
    let l = |a, b| if vi { a } else { b };
    let process: id = msg_send![class!(NSProcessInfo), processInfo];
    let cores: usize = msg_send![process, processorCount];
    let ram: u64 = msg_send![process, physicalMemory];
    let cpu = cpu_ticks().and_then(|cur| st.cpu.replace(cur).and_then(|prev| cpu_load(prev, cur)));
    let used = used_memory();
    let mem = used.filter(|_| ram > 0).map(|v| v as f64 / ram as f64);
    let net = network().and_then(|cur| {
        let now = Instant::now();
        let result = st
            .net
            .as_ref()
            .and_then(|(prev, t)| rates(prev, &cur, (now - *t).as_secs_f64()));
        st.net = Some((cur, now));
        result
    });
    if st.tick.is_multiple_of(DISK_STRIDE) {
        st.disk = disk()
    }
    st.tick = st.tick.wrapping_add(1);
    let core = tile(
        "cpu",
        "CPU",
        CORE_COLOR,
        cpu,
        format!("{} {}", cores, l("nhân", "cores")),
    );
    let memory = tile(
        "memorychip",
        l("Bộ nhớ", "Memory"),
        MEMORY_COLOR,
        mem,
        used.map(|u| format!("{:.1} / {:.1} GB", u as f64 / GIB, ram as f64 / GIB))
            .unwrap_or_default(),
    );
    let battery = if let Some(b) = battery() {
        let detail = match watts() {
            Some(w) if w.abs() >= 0.1 => format!("{w:+.1} W"),
            _ if b.ac => l("Đang cắm sạc", "Plugged in").into(),
            _ => "0 W".into(),
        };
        tile(
            if b.ac {
                "battery.100.bolt"
            } else {
                "battery.75"
            },
            l("Pin", "Battery"),
            if b.fraction <= 0.2 && !b.ac {
                HOT_COLOR
            } else {
                POWER_COLOR
            },
            Some(b.fraction),
            detail,
        )
    } else {
        tile(
            "powerplug",
            l("Pin", "Battery"),
            POWER_COLOR,
            None,
            l("Không có pin", "No battery").into(),
        )
    };
    let mut network = tile(
        "arrow.up.arrow.down",
        l("Mạng", "Network"),
        NETWORK_COLOR,
        net.map(|(d, _)| (1. + d / KILO).log10() / 100001_f64.log10()),
        format!("↑ {}", net.map_or_else(|| MISSING.into(), |(_, u)| rate(u))),
    );
    network.value = net.map_or_else(|| MISSING.into(), |(d, _)| rate(d));
    let fraction = st
        .disk
        .filter(|(_, total)| *total > 0)
        .map(|(free, total)| 1. - (free as f64 / total as f64).min(1.));
    let storage = tile(
        "internaldrive",
        l("Ổ đĩa", "Disk"),
        if fraction.is_some_and(|f| f >= 0.9) {
            HOT_COLOR
        } else {
            DISK_COLOR
        },
        fraction,
        st.disk
            .map(|(free, _)| {
                let gb = free as f64 / GB;
                let size = if gb >= KILO {
                    format!("{:.1} TB", gb / KILO)
                } else {
                    format!("{gb:.0} GB")
                };
                format!("{} {}", size, l("trống", "free"))
            })
            .unwrap_or_default(),
    );
    let thermal: isize = msg_send![process, thermalState];
    let (name, detail, fraction, color) = match thermal {
        0 => (
            l("Bình thường", "Normal"),
            l("Tốc độ tối đa", "Full speed"),
            0.25,
            CORE_COLOR,
        ),
        1 => (
            l("Ấm", "Warm"),
            l("Gần như tối đa", "Nearly full speed"),
            0.5,
            [0.98, 0.8, 0.3],
        ),
        2 => (
            l("Nóng", "Hot"),
            l("Đang giảm tốc", "Throttling"),
            0.75,
            [1., 0.58, 0.25],
        ),
        3 => (
            l("Rất nóng", "Very hot"),
            l("Giảm tốc mạnh", "Heavy throttling"),
            1.,
            HOT_COLOR,
        ),
        _ => (MISSING, "", 0., CORE_COLOR),
    };
    let mut heat = tile(
        "thermometer.medium",
        l("Nhiệt độ", "Temperature"),
        color,
        Some(fraction),
        detail.into(),
    );
    heat.value = name.into();
    st.values = [core, memory, battery, network, storage, heat];
}
fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
fn origin(idx: usize) -> (f64, f64) {
    const MARGIN: f64 = 8.;
    let cell = (PANEL_W - MARGIN * 2.) / COLS as f64;
    (
        MARGIN + cell * (idx % COLS) as f64,
        PANEL_H / ROWS as f64 * (ROWS - 1 - idx / COLS) as f64,
    )
}
unsafe fn color(rgb: [f64; 3]) -> id {
    msg_send![class!(NSColor),colorWithSRGBRed:rgb[0] green:rgb[1] blue:rgb[2] alpha:1.0_f64]
}
unsafe fn label(view: id, frame: NSRect, size: f64, weight: f64, alpha: f64) -> id {
    let field: id = msg_send![class!(NSTextField),labelWithString:string("")];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:size weight:weight];
    let white: id = msg_send![class!(NSColor),colorWithWhite:1.0_f64 alpha:alpha];
    let _: () = msg_send![field,setFrame:frame];
    crate::theme::set_font(field, font);
    let _: () = msg_send![field,setTextColor:white];
    let _: () = msg_send![view,addSubview:field];
    field
}
unsafe fn setup_tile(view: id, index: usize) -> Tile {
    let (x, y) = origin(index);
    let symbol: id = msg_send![class!(NSImageView), new];
    let _: () = msg_send![symbol,setFrame:rect(x+13.,y+26.,14.,14.)];
    let _: () = msg_send![view,addSubview:symbol];
    let _: () = msg_send![symbol, release];
    let content = x + RING_SIZE + 9.;
    Tile {
        symbol,
        title: label(view, rect(content, y + 40., 129., 16.), 10.5, 0.3, 0.5),
        value: label(
            view,
            rect(content, y + 17., 129., 24.),
            if index == METRICS - 1 { 15. } else { 19. },
            0.4,
            1.,
        ),
        detail: label(view, rect(content, y + 4., 129., 15.), 10., 0., 0.5),
    }
}
fn state(this: &Object) -> *mut State {
    unsafe { *this.get_ivar::<*mut std::ffi::c_void>(DATA_IVAR) as *mut State }
}
extern "C" fn update(this: &Object, _: Sel, _: id) {
    unsafe {
        let st = &mut *state(this);
        sample(st);
        for (tile, m) in st.tiles.iter().zip(&st.values) {
            let symbol: id = msg_send![class!(NSImage),imageWithSystemSymbolName:string(m.symbol) accessibilityDescription:nil];
            let _: () = msg_send![tile.symbol,setImage:symbol];
            let _: () = msg_send![tile.symbol,setContentTintColor:color(m.color)];
            for (field, s) in [
                (tile.title, m.title),
                (tile.value, &m.value),
                (tile.detail, &m.detail),
            ] {
                let _: () = msg_send![field,setStringValue:string(s)];
            }
        }
        let _: () = msg_send![this,setNeedsDisplay:YES];
    }
}
unsafe fn line(path: id, x: f64, y: f64, u: f64, v: f64) {
    let _: () = msg_send![path,moveToPoint:NSPoint::new(x,y)];
    let _: () = msg_send![path,lineToPoint:NSPoint::new(u,v)];
}
extern "C" fn draw(this: &Object, _: Sel, _: NSRect) {
    unsafe {
        let path: id = msg_send![class!(NSBezierPath), bezierPath];
        line(path, 8., PANEL_H / 2., PANEL_W - 8., PANEL_H / 2.);
        for col in 1..COLS {
            let x = origin(col).0 - 6.;
            for row in 0..ROWS {
                let y = row as f64 * PANEL_H / ROWS as f64;
                line(path, x, y + 10., x, y + PANEL_H / ROWS as f64 - 10.)
            }
        }
        let _: () = msg_send![color([0.08; 3]), setStroke];
        let _: () = msg_send![path, stroke];
        for (i, m) in (*state(this)).values.iter().enumerate() {
            let (x, y) = origin(i);
            let (cx, cy) = (x + RING_SIZE / 2., y + PANEL_H / ROWS as f64 / 2.);
            let r = RING_SIZE / 2. - 1.5;
            let lit = (m.level * TICKS as f64).round() as usize;
            for (start, end, rgb) in [(0, lit, m.color), (lit, TICKS, UNUSED)] {
                let p: id = msg_send![class!(NSBezierPath), bezierPath];
                let _: () = msg_send![p,setLineWidth:2.2_f64];
                let _: () = msg_send![p,setLineCapStyle:1isize];
                for tick in start..end {
                    let a = tick as f64 * std::f64::consts::TAU / TICKS as f64;
                    let (dx, dy) = (a.sin() * r, a.cos() * r);
                    line(p, cx + dx * 0.74, cy + dy * 0.74, cx + dx, cy + dy)
                }
                let _: () = msg_send![color(rgb), setStroke];
                let _: () = msg_send![p, stroke];
            }
        }
    }
}
extern "C" fn dealloc(this: &mut Object, _: Sel) {
    unsafe {
        if !state(this).is_null() {
            drop(Box::from_raw(state(this)));
        }
        let _: () = msg_send![super(this, class!(NSView)), dealloc];
    }
}
pub unsafe fn make() -> id {
    static CLASS: OnceLock<&Class> = OnceLock::new();
    let class = *CLASS.get_or_init(|| {
        let mut c = ClassDecl::new("RoostRustSystemStats", class!(NSView)).unwrap();
        c.add_ivar::<*mut std::ffi::c_void>(DATA_IVAR);
        c.add_method(
            sel!(sampleStats:),
            update as extern "C" fn(&Object, Sel, id),
        );
        c.add_method(sel!(drawRect:), draw as extern "C" fn(&Object, Sel, NSRect));
        c.add_method(sel!(dealloc), dealloc as extern "C" fn(&mut Object, Sel));
        c.register()
    });
    let v: id = msg_send![class, alloc];
    let v: id = msg_send![v,initWithFrame:rect(0.,0.,PANEL_W,PANEL_H)];
    let st = Box::new(State {
        cpu: None,
        net: None,
        tick: 0,
        disk: None,
        timer: nil,
        tiles: std::array::from_fn(|i| setup_tile(v, i)),
        values: std::array::from_fn(|_| Metric::default()),
    });
    (*v).set_ivar(DATA_IVAR, Box::into_raw(st).cast::<std::ffi::c_void>());
    v
}
pub unsafe fn hide(view: id) {
    let st = &mut *state(&*view);
    if st.timer != nil {
        let _: () = msg_send![st.timer, invalidate];
        let _: () = msg_send![st.timer, release];
        st.timer = nil;
    }
    st.cpu = None;
    st.net = None;
}
pub unsafe fn refresh(view: id) {
    if (*state(&*view)).timer != nil {
        return;
    }
    (*state(&*view)).tick = 0;
    update(&*view, sel!(sampleStats:), nil);
    let timer: id = msg_send![class!(NSTimer),timerWithTimeInterval:INTERVAL target:view selector:sel!(sampleStats:) userInfo:nil repeats:YES];
    let first: id = msg_send![class!(NSDate),dateWithTimeIntervalSinceNow:FIRST_DELTA_DELAY];
    let _: () = msg_send![timer,setFireDate:first];
    let _: () = msg_send![timer,setTolerance:TOLERANCE];
    let _: id = msg_send![timer, retain];
    let loop_: id = msg_send![class!(NSRunLoop), mainRunLoop];
    let _: () = msg_send![loop_,addTimer:timer forMode:string("kCFRunLoopCommonModes")];
    (*state(&*view)).timer = timer;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deltas_handle_idle_wrap_and_new_adapters() {
        assert_eq!(cpu_load([1, 2, 3, 4], [1, 2, 13, 4]), Some(0.));
        assert_eq!(cpu_load([0; 4], [0; 4]), None);
        let old = Traffic::from([(b"en0".to_vec(), (u32::MAX - 1, 12))]);
        let new = Traffic::from([(b"en0".to_vec(), (2, 18)), (b"en1".to_vec(), (999, 999))]);
        assert_eq!(rates(&old, &new, 2.), Some((2., 3.)));
        assert_eq!(rate(2_400_000.), "2.4 MB/s");
    }
}

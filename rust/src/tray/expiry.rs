use super::*;
use std::cell::Cell;
thread_local! {static PREVIOUS:Cell<isize>=const{Cell::new(0)};}

const ENTRIES: &str = "roost.rust.tray.entries";
const DAYS: &str = "trayExpiryDays";
const PATH: &str = "path";
const BOOKMARK: &str = "bookmark";
const ADDED: &str = "addedAt";
const OPTIONS: [isize; 4] = [0, 1, 7, 30];
const SECOND_PER_DAY: f64 = 86_400.;
const HOUR: f64 = 3_600.;
const CLASS: &str = "RoostShelfRetention";
const CONTROL_CLASS: &str = "RoostShelfRetentionPicker";
pub(crate) const ROW_HEIGHT: f64 = 34.;
const PICKER_Y: f64 = 48.;
const PICKER_H: f64 = 28.;
const PICKER_W: f64 = 164.;

pub(super) unsafe fn row(bookmark: id, added: id) -> id {
    let r: id = msg_send![class!(NSMutableDictionary),dictionaryWithObject:bookmark forKey:string(BOOKMARK)];
    let _: () = msg_send![r,setObject:added forKey:string(ADDED)];
    r
}
pub(super) unsafe fn bookmark(entry: id) -> id {
    msg_send![entry,objectForKey:string(BOOKMARK)]
}

pub(super) unsafe fn set_path(entry: id, url: id) {
    let path: id = msg_send![url,path];
    let _: () = msg_send![entry,setObject:path forKey:string(PATH)];
}
pub(super) unsafe fn refresh_location(saved: id, index: usize, entry: id, url: id, stale: BOOL) -> bool {
    let previous: id = msg_send![entry,objectForKey:string(PATH)];
    let path: id = msg_send![url,path];
    if previous != nil && stale == NO {
        let same: BOOL = msg_send![previous,isEqual:path];
        if same == YES { return false; }
    }
    let data = bookmark_data(url);
    if data == nil { return false; }
    let updated: id = msg_send![entry,mutableCopy];
    let _: () = msg_send![updated,setObject:data forKey:string(BOOKMARK)];
    set_path(updated,url);
    let _: () = msg_send![saved,replaceObjectAtIndex:index withObject:updated];
    let _: () = msg_send![updated,release];
    true
}

unsafe fn entries_in(store: id, now: id) -> id {
    let saved: id = msg_send![store,arrayForKey:string(ENTRIES)];
    if saved != nil {
        return msg_send![class!(NSMutableArray),arrayWithArray:saved];
    }
    let list: id = msg_send![class!(NSMutableArray), array];
    let legacy: id = msg_send![store,arrayForKey:string(BOOKMARKS)];
    if legacy != nil {
        let n: usize = msg_send![legacy, count];
        for i in 0..n {
            let b: id = msg_send![legacy,objectAtIndex:i];
            let valid: BOOL = msg_send![b,isKindOfClass:class!(NSData)];
            if valid == YES {
                let _: () = msg_send![list,addObject:row(b,now)];
            }
        }
        write(store, list);
    }
    list
}
pub(super) unsafe fn entries() -> id {
    entries_in(defaults(), msg_send![class!(NSDate), date])
}
unsafe fn write(store: id, entries: id) {
    let _: () = msg_send![store,setObject:entries forKey:string(ENTRIES)];
}
pub(super) unsafe fn save(entries: id) {
    write(defaults(), entries);
}
fn days(value: isize) -> isize {
    if OPTIONS.contains(&value) {
        value
    } else {
        0
    }
}
unsafe fn preference(store: id) -> isize {
    days(msg_send![store,integerForKey:string(DAYS)])
}
unsafe fn prune_in(store: id, now: id) -> bool {
    let entries = entries_in(store, now);
    let max = preference(store);
    if max == 0 {
        return false;
    }
    let n: usize = msg_send![entries, count];
    let limit = max as f64 * SECOND_PER_DAY;
    let mut changed = false;
    for i in (0..n).rev() {
        let entry: id = msg_send![entries,objectAtIndex:i];
        let added: id = msg_send![entry,objectForKey:string(ADDED)];
        if added != nil {
            let age: f64 = msg_send![now,timeIntervalSinceDate:added];
            if age > limit {
                let _: () = msg_send![entries,removeObjectAtIndex:i];
                changed = true;
            }
        }
    }
    if changed {
        write(store, entries);
    }
    changed
}
pub(super) unsafe fn prune() -> bool {
    if !prune_in(defaults(), msg_send![class!(NSDate), date]) {
        return false;
    }
    if FRESH.with_borrow(|set| !set.is_empty()) || SELECTION.with_borrow(|set| !set.is_empty()) {
        let paths = kept_paths();
        for key in [&FRESH, &SELECTION] {
            key.with_borrow_mut(|set| set.retain(|p| paths.contains(std::path::Path::new(p))));
        }
    }
    true
}
extern "C" fn hourly(_: &Object, _: Sel, _: id) {
    unsafe {
        if prune() {
            crate::tabs::refresh_visible_shelf();
        }
    }
}
extern "C" fn changed(target: &Object, selector: Sel, notification: id) {
    unsafe {
        let value = preference(defaults());
        if PREVIOUS.replace(value) != value {
            hourly(target, selector, notification);
        }
    }
}
pub(crate) unsafe fn start() {
    PREVIOUS.set(preference(defaults()));
    prune();
    let class = Class::get(CLASS).unwrap_or_else(|| {
        let mut d = ClassDecl::new(CLASS, class!(NSObject)).unwrap();
        d.add_method(
            sel!(checkShelfAge:),
            hourly as extern "C" fn(&Object, Sel, id),
        );
        d.add_method(
            sel!(shelfDefaultsChanged:),
            changed as extern "C" fn(&Object, Sel, id),
        );
        d.register()
    });
    let target: id = msg_send![class, new];
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:target selector:sel!(shelfDefaultsChanged:) name:string("NSUserDefaultsDidChangeNotification") object:defaults()];
    let _: id = msg_send![class!(NSTimer),scheduledTimerWithTimeInterval:HOUR target:target selector:sel!(checkShelfAge:) userInfo:nil repeats:YES];
    let _: () = msg_send![target, release];
}
unsafe fn choose_in(store: id, popup: id) -> bool {
    let item: id = msg_send![popup, selectedItem];
    if item == nil {
        return false;
    }
    let day: isize = msg_send![item, tag];
    if !OPTIONS.contains(&day) {
        return false;
    }
    let _: () = msg_send![store,setInteger:day forKey:string(DAYS)];
    true
}
extern "C" fn choose(p: &Object, _: Sel, _: id) {
    unsafe {
        if choose_in(defaults(), p as *const _ as id) && prune() {
            crate::tabs::refresh_visible_shelf();
        }
    }
}
pub(crate) unsafe fn chooser(root: id, width: f64, margin: f64) {
    let label: id = msg_send![class!(NSTextField),labelWithString:localized("Tự dọn khay","Auto-clear the tray")];
    let _: () = msg_send![label,setFrame:rect(margin,PICKER_Y+4.,width-PICKER_W-margin*3.,20.)];
    let _: () = msg_send![root,addSubview:label];
    let class = Class::get(CONTROL_CLASS).unwrap_or_else(|| {
        let mut t = ClassDecl::new(CONTROL_CLASS, class!(NSPopUpButton)).unwrap();
        t.add_method(
            sel!(chooseShelfAge:),
            choose as extern "C" fn(&Object, Sel, id),
        );
        t.register()
    });
    let popup: id = msg_send![class, alloc];
    let popup: id = msg_send![popup,initWithFrame:rect(width-margin-PICKER_W,PICKER_Y,PICKER_W,PICKER_H) pullsDown:NO];
    for (day, choice) in OPTIONS.into_iter().zip([
        localized("Không bao giờ", "Never"),
        localized("Sau 1 ngày", "After 1 day"),
        localized("Sau 7 ngày", "After 7 days"),
        localized("Sau 30 ngày", "After 30 days"),
    ]) {
        let _: () = msg_send![popup,addItemWithTitle:choice];
        let item: id = msg_send![popup, lastItem];
        let _: () = msg_send![item,setTag:day];
    }
    let _: BOOL = msg_send![popup,selectItemWithTag:preference(defaults())];
    let _: () =
        msg_send![popup,setAccessibilityLabel:localized("Tự dọn khay","Auto-clear the tray")];
    let _: () = msg_send![popup,setTarget:popup];
    let _: () = msg_send![popup,setAction:sel!(chooseShelfAge:)];
    let _: () = msg_send![root,addSubview:popup];
    let _: () = msg_send![popup, release];
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa::foundation::NSAutoreleasePool;

    #[test]
    fn legacy_files_start_their_clock_at_migration_and_keep_their_originals() {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let uuid: id = msg_send![class!(NSUUID), UUID];
            let suite: id = msg_send![uuid, UUIDString];
            let store: id = msg_send![class!(NSUserDefaults), alloc];
            let store: id = msg_send![store,initWithSuiteName:suite];
            let name: *const std::ffi::c_char = msg_send![suite, UTF8String];
            let folder =
                std::env::temp_dir().join(std::ffi::CStr::from_ptr(name).to_str().unwrap());
            std::fs::create_dir(&folder).unwrap();
            let source = folder.join("Legacy fixture.txt");
            std::fs::write(&source, b"legacy fixture").unwrap();
            let url: id = msg_send![class!(NSURL),fileURLWithPath:string(source.to_str().unwrap())];
            let data: id = msg_send![url,bookmarkDataWithOptions:0usize includingResourceValuesForKeys:nil relativeToURL:nil error:std::ptr::null_mut::<id>()];
            let _: () = msg_send![store,setObject:one(data) forKey:string(BOOKMARKS)];
            let migrated =
                msg_send![class!(NSDate),dateWithTimeIntervalSinceReferenceDate:10000.0f64];
            let entries = entries_in(store, migrated);
            let first: id = msg_send![entries, firstObject];
            let same: BOOL = msg_send![bookmark(first),isEqual:data];
            assert_eq!(same, YES);
            let after_day: id = msg_send![migrated,dateByAddingTimeInterval:SECOND_PER_DAY];
            let after_month: id = msg_send![migrated,dateByAddingTimeInterval:31.*SECOND_PER_DAY];
            assert!(!prune_in(store, after_month));
            let _: () = msg_send![store,setInteger:1isize forKey:string(DAYS)];
            assert!(!prune_in(store, after_day));
            for keep in [7isize, 30] {
                let _: () = msg_send![store,setInteger:keep forKey:string(DAYS)];
                assert!(!prune_in(store, after_day));
            }
            assert!(prune_in(store, after_month));
            let n: usize = msg_send![entries_in(store, after_month), count];
            assert_eq!(n, 0);
            assert_eq!(std::fs::read(&source).unwrap(), b"legacy fixture");
            std::fs::remove_file(source).unwrap();
            std::fs::remove_dir(folder).unwrap();
            let _: () = msg_send![store,removePersistentDomainForName:suite];
            let _: () = msg_send![store, release];
            let _: () = msg_send![pool, drain];
        }
    }
}

#[test]
fn moving_a_shelf_file_refreshes_its_saved_location_and_preserves_age() {
    use cocoa::foundation::NSAutoreleasePool;
    use std::fs;
    let dir = std::env::temp_dir().join(format!("notch-moved-shelf-{}",std::process::id()));
    fs::create_dir(&dir).unwrap();
    let before = dir.join("initial.txt");
    let after = dir.join("renamed.txt");
    fs::write(&before, "fixture").unwrap();
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let saved: id = msg_send![class!(NSMutableArray),array];
        let url: id = msg_send![class!(NSURL),fileURLWithPath:string(before.to_str().unwrap())];
        assert!(add_files(saved,one(url)));
        let original: id = msg_send![saved,firstObject];
        let added: id = msg_send![original,objectForKey:string(ADDED)];
        fs::rename(before,&after).unwrap();
        let (files,changed) = resolved_files(saved);
        assert!(changed);
        let resolved: id = msg_send![files,firstObject];
        let new_url: id = msg_send![class!(NSURL),fileURLWithPath:string(after.to_str().unwrap())];
        let equal: BOOL = msg_send![file_path(resolved),isEqual:file_path(new_url)];
        assert_eq!(equal,YES);
        let entry: id = msg_send![saved,firstObject];
        let date: id = msg_send![entry,objectForKey:string(ADDED)];
        let same: BOOL = msg_send![date,isEqual:added];
        assert_eq!(same,YES);
        assert!(!resolved_files(saved).1);
        let _: () = msg_send![pool,drain];
    }
    fs::remove_file(after).unwrap();
    fs::remove_dir(dir).unwrap();
}

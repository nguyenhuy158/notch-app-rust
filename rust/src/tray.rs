pub(crate) mod expiry;
mod cassette;
mod dropped;
mod files;
pub(crate) use dropped::registered_types;
mod hover;
mod pixel;
mod vangogh;
use crate::theme::{self, Theme};
use files::{file_kind, path_key, thumbnail, ALL, DOCUMENTS, IMAGES, OTHER};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
const THUMBNAIL_READY: &str = "RoostShelfThumbnailReady";
const TILE_HEIGHT: f64 = 100.;
const FILTER_ROW: f64 = 23.;
const FILTERS: [(&str, &str); 4] = [
    ("Tất cả", "All"),
    ("Ảnh", "Images"),
    ("Tài liệu", "Docs"),
    ("Khác", "Other"),
];
const COMMAND: usize = 1 << 20;
const IMAGES_PER_DRAG: usize = 12;
const MIN_DRAG: f64 = 3.;
const DROP_TARGET: &str = "dropTargeted";
const FILE: &str = "fileURL";
const SHELF: &str = "shelf";
thread_local! {
    static SELECTION:RefCell<HashSet<String>>=RefCell::default();
    static FRESH:RefCell<HashSet<String>>=RefCell::default();
    static FILTER:Cell<usize>=const {Cell::new(ALL)};
    static TILES:RefCell<Vec<id>>=const {RefCell::new(Vec::new())};
    static STYLED:Cell<Option<Theme>>=const {Cell::new(None)};
}
use crate::language::localized;
use cocoa::base::{id, nil, BOOL, NO, YES};
use cocoa::foundation::{NSPoint, NSRect, NSSize, NSString};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel};
use objc::{class, msg_send, sel, sel_impl};
use std::sync::OnceLock;

#[link(name = "Quartz", kind = "framework")]
extern "C" {}

const SPACE: &str = " ";
const WIDTH: f64 = 580.;
const HEIGHT: f64 = 130.;
const DROP_WIDTH: f64 = 150.;
const GAP: f64 = 16.;
const TILE: f64 = 88.;
const ICON: f64 = 50.;
const COPY: usize = 1;
const BOOKMARKS: &str = "roost.rust.tray.bookmarks";
const FILE_URL: &str = "public.file-url";
const NO_MOUNT_OR_UI: usize = (1 << 8) | (1 << 9);
const CENTER: isize = 1;
const TRUNCATE_MIDDLE: usize = 5;

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}
unsafe fn string(s: &str) -> id {
    let text = NSString::alloc(nil).init_str(s);
    msg_send![text, autorelease]
}
unsafe fn one(obj: id) -> id {
    msg_send![class!(NSArray),arrayWithObject:obj]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
pub(crate) unsafe fn add_url(url: id) -> bool {
    let saved = bookmarks();
    let added = add_files(saved, one(url));
    if added {
        save(saved);
    }
    added
}
unsafe fn bookmarks() -> id { expiry::entries() }
unsafe fn bookmark_data(url: id) -> id {
    msg_send![url,bookmarkDataWithOptions:0usize includingResourceValuesForKeys:nil relativeToURL:nil error:std::ptr::null_mut::<id>()]
}
unsafe fn resolve(entry: id, stale: &mut BOOL) -> id {
    let data = expiry::bookmark(entry);
    if data == nil { return nil; }
    msg_send![class!(NSURL),URLByResolvingBookmarkData:data options:NO_MOUNT_OR_UI relativeToURL:nil bookmarkDataIsStale:stale as *mut BOOL error:std::ptr::null_mut::<id>()]
}
unsafe fn resolved_files(saved: id) -> (id, bool) {
    let items: id = msg_send![class!(NSMutableArray), array];
    let count: usize = msg_send![saved, count];
    let mut changed = false;
    for i in 0..count {
        let entry: id = msg_send![saved,objectAtIndex:i];
        let mut stale = NO;
        let url = resolve(entry, &mut stale);
        if url != nil {
            let _: () = msg_send![items,addObject:url];
            changed |= expiry::refresh_location(saved, i, entry, url, stale);
        }
    }
    (items, changed)
}
unsafe fn shelf_urls() -> id {
    let saved = bookmarks();
    let (files, changed) = resolved_files(saved);
    if changed { save(saved); }
    files
}
pub(crate) unsafe fn kept_paths() -> HashSet<std::path::PathBuf> {
    let items = shelf_urls();
    let count: usize = msg_send![items, count];
    (0..count)
        .map(|i| {
            let url: id = msg_send![items,objectAtIndex:i];
            std::path::PathBuf::from(path_key(url))
        })
        .collect()
}

unsafe fn file_path(url: id) -> id {
    let resolved: id = msg_send![url, URLByResolvingSymlinksInPath];
    msg_send![resolved, path]
}
unsafe fn save(data: id) {
    expiry::save(data);
}
unsafe fn absorb(pasteboard: id) -> bool {
    let incoming: id = msg_send![pasteboard,readObjectsForClasses:one(class!(NSURL) as *const Class as id) options:nil];
    if incoming == nil {
        return false;
    }
    let saved = bookmarks();
    let before:usize=msg_send![saved,count];
    let accepted = add_files(saved, incoming);
    if accepted {
        save(saved);
        let after:usize=msg_send![saved,count];
        if after>before { crate::pet::react(crate::pet::Reaction::Happy); }
    }
    accepted
}
unsafe fn add_files(saved: id, incoming: id) -> bool {
    let (known, _) = resolved_files(saved);
    let paths: id = msg_send![class!(NSMutableSet), set];
    let total: usize = msg_send![known, count];
    for i in 0..total {
        let item: id = msg_send![known,objectAtIndex:i];
        let _: () = msg_send![paths,addObject:file_path(item)];
    }
    let mut accepted = false;
    let count: usize = msg_send![incoming, count];
    for i in 0..count {
        let url: id = msg_send![incoming,objectAtIndex:i];
        let file: BOOL = msg_send![url, isFileURL];
        if file == NO {
            continue;
        }
        let url: id = msg_send![url, URLByStandardizingPath];
        let exists: BOOL = msg_send![paths,containsObject:file_path(url)];
        if exists == YES {
            accepted = true;
            continue;
        }
        let data = bookmark_data(url);
        if data != nil {
            let now:id=msg_send![class!(NSDate),date];
            let entry = expiry::row(data,now);
            expiry::set_path(entry,url);
            let _: () = msg_send![saved,addObject:entry];
            FRESH.with_borrow_mut(|fresh| fresh.insert(path_key(url)));
            let _: () = msg_send![paths,addObject:file_path(url)];
            accepted = true;
        }
    }
    accepted
}
unsafe fn text(view: id, value: id, frame: NSRect, size: f64) {
    let label: id = msg_send![class!(NSTextField),labelWithString:value];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:size];
    let color: id = msg_send![class!(NSColor), whiteColor];
    crate::theme::set_font(label, font);
    let _: () = msg_send![label,setTextColor:color];
    let _: () = msg_send![label,setAlignment:CENTER];
    let _: () = msg_send![label,setLineBreakMode:TRUNCATE_MIDDLE];
    let _: () = msg_send![label,setFrame:frame];
    let _: () = msg_send![view,addSubview:label];
}
unsafe fn add_view(class: &Class, frame: NSRect) -> id {
    let view: id = msg_send![class, alloc];
    let view: id = msg_send![view,initWithFrame:frame];
    msg_send![view, autorelease]
}
extern "C" fn drag_enter(this: &Object, _: Sel, info: id) -> usize {
    unsafe {
        let board: id = msg_send![info, draggingPasteboard];
        let typ: id = msg_send![board,availableTypeFromArray:registered_types()];
        if typ == nil {
            return 0;
        }
        set_target(this as *const _ as id, true);
        COPY
    }
}
pub unsafe fn set_target(view: id, active: bool) {
    let flag = if active { YES } else { NO };
    if *(*view).get_ivar::<BOOL>(DROP_TARGET) != flag {
        (*view).set_ivar(DROP_TARGET, flag);
        update_zone(view);
    }
}
extern "C" fn drag_exit(this: &Object, _: Sel, _: id) {
    unsafe {
        set_target(this as *const _ as id, false);
    }
}
extern "C" fn drop_files(this: &Object, _: Sel, sender: id) -> BOOL {
    unsafe {
        let board: id = msg_send![sender, draggingPasteboard];
        set_target(this as *const _ as id, false);
        if dropped::accept(board) {
            crate::opening::dropped();
            refresh(this as *const _ as id);
            YES
        } else {
            NO
        }
    }
}
extern "C" fn first_mouse(_: &Object, _: Sel, _: id) -> BOOL {
    YES
}
extern "C" fn mouse_down(this: &Object, _: Sel, event: id) {
    unsafe {
        let window: id = msg_send![this, window];
        let _: BOOL = msg_send![window,makeFirstResponder:this];
        let clicks: isize = msg_send![event, clickCount];
        let url: id = *this.get_ivar(FILE);
        if clicks == 2 {
            open_file(this, sel!(openFile:), nil);
            return;
        }
        let key = path_key(url);
        let flags: usize = msg_send![event, modifierFlags];
        let collapse = SELECTION.with_borrow_mut(|selection| {
            if flags & COMMAND != 0 {
                if !selection.remove(&key) {
                    selection.insert(key);
                }
            } else if selection.contains(&key) {
                return selection.len() > 1;
            } else {
                selection.clear();
                selection.insert(key);
            }
            false
        });
        let tile = this as *const _ as id;
        (*tile).set_ivar("collapseOnUp", if collapse { YES } else { NO });
        (*tile).set_ivar("dragged", NO);
        let point: NSPoint = msg_send![event, locationInWindow];
        (*tile).set_ivar("downX", point.x);
        (*tile).set_ivar("downY", point.y);
        update_selection();
        update_count(*this.get_ivar(SHELF));
    }
}
extern "C" fn mouse_up(this: &Object, _: Sel, _: id) {
    unsafe {
        if *this.get_ivar::<BOOL>("collapseOnUp") == YES && *this.get_ivar::<BOOL>("dragged") == NO
        {
            let key = path_key(*this.get_ivar(FILE));
            SELECTION.with_borrow_mut(|selection| {
                selection.clear();
                selection.insert(key);
            });
            update_selection();
            update_count(*this.get_ivar(SHELF));
        }
    }
}
unsafe fn targets(tile: &Object) -> id {
    let url: id = *tile.get_ivar(FILE);
    if !SELECTION.with_borrow(|sel| sel.contains(&path_key(url))) {
        return one(url);
    }
    let items: id = msg_send![class!(NSMutableArray), array];
    TILES.with_borrow(|tiles| {
        for t in tiles {
            let candidate: id = *(**t).get_ivar(FILE);
            if SELECTION.with_borrow(|sel| sel.contains(&path_key(candidate))) {
                let _: () = msg_send![items,addObject:candidate];
            }
        }
    });
    items
}
extern "C" fn open_file(this: &Object, _: Sel, _: id) {
    unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: BOOL = msg_send![ws,openURL:*this.get_ivar::<id>(FILE)];
    }
}
extern "C" fn hit(this: &Object, _: Sel, point: NSPoint) -> id {
    unsafe {
        let frame: NSRect = msg_send![this, frame];
        if (frame.origin.x..frame.origin.x + frame.size.width).contains(&point.x)
            && (frame.origin.y..frame.origin.y + frame.size.height).contains(&point.y)
        {
            let button = hover::button_at(this as *const _ as id, point);
            if button != nil {
                return button;
            }
            this as *const _ as id
        } else {
            nil
        }
    }
}
extern "C" fn dragged(this: &Object, _: Sel, event: id) {
    unsafe {
        if *this.get_ivar::<BOOL>("dragged") == YES {
            return;
        }
        let point: NSPoint = msg_send![event, locationInWindow];
        if (point.x - *this.get_ivar::<f64>("downX"))
            .hypot(point.y - *this.get_ivar::<f64>("downY"))
            <= MIN_DRAG
        {
            return;
        }
        let tile = this as *const _ as id;
        (*tile).set_ivar("dragged", YES);
        let urls = targets(this);
        let items: id = msg_send![class!(NSMutableArray), array];
        let n: usize = msg_send![urls, count];
        for i in 0..n {
            let url: id = msg_send![urls,objectAtIndex:i];
            let obj: id = msg_send![class!(NSDraggingItem), alloc];
            let obj: id = msg_send![obj,initWithPasteboardWriter:url];
            let (frame, img) = if i < IMAGES_PER_DRAG {
                (
                    rect(20. + i as f64 * 6., 32. - i as f64 * 6., ICON, ICON),
                    icon(url),
                )
            } else {
                (rect(0., 0., 1., 1.), nil)
            };
            let _: () = msg_send![obj,setDraggingFrame:frame contents:img];
            let _: () = msg_send![items,addObject:obj];
            let _: () = msg_send![obj, release];
        }
        let _: id = msg_send![this,beginDraggingSessionWithItems:items event:event source:this];
    }
}
extern "C" fn operation(_: &Object, _: Sel, _: id, _: isize) -> usize {
    COPY
}
extern "C" fn remove(this: &Object, _: Sel, _: id) {
    unsafe {
        let target: id = *this.get_ivar("fileURL");
        let saved = bookmarks();
        let count: usize = msg_send![saved, count];
        for i in (0..count).rev() {
            let data: id = msg_send![saved,objectAtIndex:i];
            let mut stale = NO;
            let item = resolve(data, &mut stale);
            if item == nil {
                continue;
            }
            let equal: BOOL = msg_send![file_path(item),isEqual:file_path(target)];
            if equal == YES {
                let _: () = msg_send![saved,removeObjectAtIndex:i];
            }
        }
        save(saved);
        let shelf: id = *this.get_ivar("shelf");
        SELECTION.with_borrow_mut(|sel| sel.remove(&path_key(target)));
        let tile = this as *const _ as id;
        (*tile).set_ivar(REMOVING, YES);
        let view: id = *this.get_ivar(ART);
        let delay = match theme::current() {
            Theme::Pixel => pixel::remove(view),
            Theme::Cassette => cassette::remove(view),
            Theme::VanGogh => vangogh::remove(view),
            _ => 0.,
        };
        let _: () =
            msg_send![shelf,performSelector:sel!(refreshShelf:) withObject:nil afterDelay:delay];
    }
}
extern "C" fn preview_count(this: &Object, _: Sel, _: id) -> isize {
    unsafe {
        let items: id = *this.get_ivar("previewURL");
        if items == nil {
            0
        } else {
            msg_send![items, count]
        }
    }
}
extern "C" fn preview_item(this: &Object, _: Sel, _: id, index: isize) -> id {
    if index >= 0 && index < preview_count(this, sel!(count), nil) {
        unsafe {
            let items: id = *this.get_ivar("previewURL");
            msg_send![items,objectAtIndex:index as usize]
        }
    } else {
        nil
    }
}
fn preview_source() -> id {
    thread_local! {
        static SOURCE:id=unsafe {
            let mut class=ClassDecl::new("RoostRustPreviewDataSource",class!(NSObject)).unwrap();
            class.add_ivar::<id>("previewURL");
            class.add_method(sel!(numberOfPreviewItemsInPreviewPanel:),preview_count as extern "C" fn(&Object,Sel,id)->isize);
            class.add_method(sel!(previewPanel:previewItemAtIndex:),preview_item as extern "C" fn(&Object,Sel,id,isize)->id);
            msg_send![class.register(),new]
        };
    }
    SOURCE.with(|source| *source)
}
extern "C" fn preview(this: &Object, _: Sel, _: id) {
    unsafe {
        let Some(panel_type) = Class::get("QLPreviewPanel") else {
            return;
        };
        let url = targets(this);
        let source = preview_source();
        let panel: id = msg_send![panel_type, sharedPreviewPanel];
        if panel == nil {
            return;
        }
        let old: id = *(*source).get_ivar("previewURL");
        let visible: BOOL = msg_send![panel, isVisible];
        let same: BOOL = msg_send![url,isEqual:old];
        if visible == YES && same == YES {
            let _: () = msg_send![panel,orderOut:nil];
            return;
        }
        let retained: id = msg_send![url, retain];
        (*source).set_ivar("previewURL", retained);
        if old != nil {
            let _: () = msg_send![old, release];
        }
        let application: id = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![application,activateIgnoringOtherApps:YES];
        let _: () = msg_send![panel,setDataSource:source];
        let _: () = msg_send![panel, reloadData];
        let _: () = msg_send![panel,setCurrentPreviewItemIndex:0isize];
        let _: () = msg_send![panel,makeKeyAndOrderFront:nil];
    }
}
extern "C" fn accepts_focus(_: &Object, _: Sel) -> BOOL {
    YES
}
extern "C" fn key_down(this: &Object, _: Sel, event: id) {
    unsafe {
        let key: id = msg_send![event, charactersIgnoringModifiers];
        let space: BOOL = msg_send![key,isEqualToString:string(SPACE)];
        if space == YES {
            preview(this, sel!(previewFile:), nil)
        } else {
            let _: () = msg_send![super(this,class!(NSView)),keyDown:event];
        }
    }
}

extern "C" fn drop_tile(this: &mut Object, _: Sel) {
    unsafe {
        let url: id = *this.get_ivar("fileURL");
        let _: () = msg_send![url, release];
        let _: () = msg_send![super(this, class!(NSView)), dealloc];
    }
}
unsafe fn classes() -> (&'static Class, &'static Class, &'static Class) {
    static TYPES: OnceLock<(&Class, &Class, &Class)> = OnceLock::new();
    *TYPES.get_or_init(|| {
        let mut shelf = ClassDecl::new("RoostRustTrayShelf", class!(NSView)).unwrap();
        shelf.add_method(
            sel!(draggingEntered:),
            drag_enter as extern "C" fn(&Object, Sel, id) -> usize,
        );
        shelf.add_method(
            sel!(performDragOperation:),
            drop_files as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        shelf.add_ivar::<BOOL>(DROP_TARGET);
        shelf.add_ivar::<id>("zone");
        shelf.add_ivar::<BOOL>("empty");
        shelf.add_method(
            sel!(draggingExited:),
            drag_exit as extern "C" fn(&Object, Sel, id),
        );
        for (sel, action) in [
            (
                sel!(refreshShelf:),
                reload as extern "C" fn(&Object, Sel, id),
            ),
            (sel!(filterFiles:), filter_files),
            (sel!(thumbnailReady:), thumbnail_ready),
            (sel!(clearTray:), clear_tray),
            (sel!(airdropAll:), airdrop_all),
        ] {
            shelf.add_method(sel, action);
        }
        let mut tile = ClassDecl::new("RoostRustTrayFile", class!(NSView)).unwrap();
        tile.add_ivar::<BOOL>("collapseOnUp");
        tile.add_ivar::<BOOL>("dragged");
        tile.add_ivar::<f64>("downX");
        tile.add_ivar::<f64>("downY");
        for (sel, action) in [
            (sel!(mouseUp:), mouse_up as extern "C" fn(&Object, Sel, id)),
            (sel!(openFile:), open_file),
            (sel!(finder:), finder),
            (sel!(airDrop:), airdrop),
            (sel!(shareFile:), share),
        ] {
            tile.add_method(sel, action);
        }
        tile.add_ivar::<BOOL>(REMOVING);
        tile.add_ivar::<BOOL>(INSERTED);
        tile.add_method(
            sel!(finishInsertion:),
            finish_insertion as extern "C" fn(&Object, Sel, id),
        );
        tile.add_ivar::<id>(ART);
        tile.add_ivar::<BOOL>(SELECTED);
        tile.add_ivar::<id>("fileURL");
        tile.add_ivar::<id>("shelf");
        tile.add_method(
            sel!(acceptsFirstResponder),
            accepts_focus as extern "C" fn(&Object, Sel) -> BOOL,
        );
        tile.add_method(sel!(keyDown:), key_down as extern "C" fn(&Object, Sel, id));
        tile.add_method(
            sel!(previewFile:),
            preview as extern "C" fn(&Object, Sel, id),
        );
        tile.add_method(sel!(dealloc), drop_tile as extern "C" fn(&mut Object, Sel));
        tile.add_method(
            sel!(hitTest:),
            hit as extern "C" fn(&Object, Sel, NSPoint) -> id,
        );
        tile.add_method(
            sel!(acceptsFirstMouse:),
            first_mouse as extern "C" fn(&Object, Sel, id) -> BOOL,
        );
        tile.add_method(
            sel!(mouseDown:),
            mouse_down as extern "C" fn(&Object, Sel, id),
        );
        tile.add_method(
            sel!(mouseDragged:),
            dragged as extern "C" fn(&Object, Sel, id),
        );
        tile.add_method(
            sel!(draggingSession:sourceOperationMaskForDraggingContext:),
            operation as extern "C" fn(&Object, Sel, id, isize) -> usize,
        );
        tile.add_method(
            sel!(removeFromShelf:),
            remove as extern "C" fn(&Object, Sel, id),
        );
        let mut zone = ClassDecl::new("RoostRustTrayDropZone", class!(NSView)).unwrap();
        zone.add_method(
            sel!(drawRect:),
            draw_zone as extern "C" fn(&Object, Sel, NSRect),
        );
        (shelf.register(), tile.register(), zone.register())
    })
}
extern "C" fn draw_zone(this: &Object, _: Sel, _: NSRect) {
    unsafe {
        if !matches!(theme::current(), Theme::Standard | Theme::Beret) {
            return;
        }
        let bounds: NSRect = msg_send![this, bounds];
        let path: id = msg_send![class!(NSBezierPath),bezierPathWithRoundedRect:rect(1.,1.,bounds.size.width-2.,bounds.size.height-2.) xRadius:14.0f64 yRadius:14.0f64];
        let fill: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.07f64];
        let _: () = msg_send![fill, setFill];
        let _: () = msg_send![path, fill];
        let stroke: id = msg_send![class!(NSColor),colorWithWhite:1.0f64 alpha:0.6f64];
        let _: () = msg_send![stroke, setStroke];
        let _: () = msg_send![path,setLineWidth:1.6f64];
        let dash = [7.0f64, 5.0];
        let _: () = msg_send![path,setLineDash:dash.as_ptr() count:dash.len() phase:0.0f64];
        let _: () = msg_send![path, stroke];
    }
}
unsafe fn icon(url: id) -> id {
    let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
    let path: id = msg_send![url, path];
    msg_send![ws,iconForFile:path]
}
fn icon_frame() -> NSRect {
    rect((TILE - ICON) / 2., 48., ICON, ICON)
}
const ART: &str = "tileArt";
const REMOVING: &str = "removing";
const INSERTED: &str = "insertionActive";
const INSERT_DURATION: f64 = 0.95;
const SELECTED: &str = "tileSelected";
const AIRDROP: &str = "com.apple.share.AirDrop.send";
unsafe fn menu_item(menu: id, target: id, title: id, selector: Sel) {
    let item: id = msg_send![menu,addItemWithTitle:title action:selector keyEquivalent:string("")];
    let _: () = msg_send![item,setTarget:target];
}
extern "C" fn finder(this: &Object, _: Sel, _: id) {
    unsafe {
        let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
        let _: () = msg_send![ws,activateFileViewerSelectingURLs:one(*this.get_ivar(FILE))];
    }
}
unsafe fn send_airdrop(items: id) {
    let service: id = msg_send![class!(NSSharingService),sharingServiceNamed:string(AIRDROP)];
    if service != nil {
        let _: () = msg_send![service,performWithItems:items];
    }
}
extern "C" fn airdrop(this: &Object, _: Sel, _: id) {
    unsafe {
        send_airdrop(one(*this.get_ivar(FILE)));
    }
}
extern "C" fn airdrop_all(_: &Object, _: Sel, _: id) {
    unsafe {
        send_airdrop(shelf_urls());
    }
}
extern "C" fn share(this: &Object, _: Sel, _: id) {
    unsafe {
        let picker: id = msg_send![class!(NSSharingServicePicker), alloc];
        let picker: id = msg_send![picker,initWithItems:one(*this.get_ivar(FILE))];
        let bounds: NSRect = msg_send![this, bounds];
        let _: () = msg_send![picker,showRelativeToRect:bounds ofView:this preferredEdge:1usize];
        let _: id = msg_send![picker, autorelease];
    }
}
extern "C" fn reload(this: &Object, _: Sel, _: id) {
    unsafe {
        refresh(this as *const _ as id);
    }
}
extern "C" fn clear_tray(this: &Object, cmd: Sel, obj: id) {
    unsafe {
        let empty: id = msg_send![class!(NSArray), array];
        save(empty);
        FRESH.with_borrow_mut(HashSet::clear);
        SELECTION.with_borrow_mut(HashSet::clear);
        reload(this, cmd, obj);
    }
}
extern "C" fn finish_insertion(this: &Object, _: Sel, _: id) {
    unsafe {
        let tile = this as *const _ as id;
        (*tile).set_ivar(INSERTED, NO);
        if *this.get_ivar::<BOOL>(REMOVING) == NO && TILES.with_borrow(|t| t.contains(&tile)) {
            paint_tile(tile, *this.get_ivar::<BOOL>(SELECTED) == YES, false);
        }
    }
}
unsafe fn paint_tile(tile: id, selected: bool, fresh: bool) {
    if fresh {
        (*tile).set_ivar(INSERTED, YES);
        let _: () = msg_send![tile,performSelector:sel!(finishInsertion:) withObject:nil afterDelay:INSERT_DURATION];
    }
    let old: id = *(*tile).get_ivar(ART);
    if old != nil {
        let _: () = msg_send![old, removeFromSuperview];
    }
    let bounds: NSRect = msg_send![tile, bounds];
    let art = add_view(class!(NSView), bounds);
    let url: id = *(*tile).get_ivar(FILE);
    (*tile).set_ivar(ART, art);
    (*tile).set_ivar(SELECTED, if selected { YES } else { NO });
    let _: () = msg_send![tile,addSubview:art positioned:-1isize relativeTo:nil];
    match theme::current() {
        Theme::Pixel => pixel::tile(art, url, selected, fresh),
        Theme::VanGogh => vangogh::tile(art, url, selected, fresh),
        Theme::Cassette => cassette::tile(art, url, selected, fresh),
        _ => {
            let image: id = msg_send![class!(NSImageView),imageViewWithImage:thumbnail(url)];
            let _: () = msg_send![image,setFrame:icon_frame()];
            let _: () = msg_send![art,addSubview:image];
            let name: id = msg_send![url, lastPathComponent];
            text(art, name, rect(1., 22., TILE - 2., 20.), 11.);
            if selected {
                let _: () = msg_send![art,setWantsLayer:YES];
                let layer: id = msg_send![art, layer];
                let color: id = msg_send![class!(NSColor), selectedContentBackgroundColor];
                let cg: id = msg_send![color, CGColor];
                let _: () = msg_send![layer,setBorderColor:cg];
                let _: () = msg_send![layer,setCornerRadius:8f64];
                let _: () = msg_send![layer,setBorderWidth:2f64];
            }
        }
    }
}
unsafe fn update_selection() {
    TILES.with_borrow(|tiles| {
        for &tile in tiles {
            let url: id = *(*tile).get_ivar(FILE);
            let selected = SELECTION.with_borrow(|items| items.contains(&path_key(url)));
            if selected != (*(*tile).get_ivar::<BOOL>(SELECTED) == YES) {
                paint_tile(tile, selected, false);
            }
        }
    });
}
extern "C" fn thumbnail_ready(_: &Object, _: Sel, note: id) {
    unsafe {
        let url: id = msg_send![note, object];
        TILES.with_borrow(|tiles| {
            for &tile in tiles {
                if *(*tile).get_ivar::<BOOL>(REMOVING) == NO
                    && *(*tile).get_ivar::<BOOL>(INSERTED) == NO
                    && path_key(*(*tile).get_ivar(FILE)) == path_key(url)
                {
                    paint_tile(tile, *(*tile).get_ivar::<BOOL>(SELECTED) == YES, false);
                }
            }
        });
    }
}
unsafe fn install_file(parent: id, shelf: id, url: id, i: usize) {
    let tile = add_view(classes().1, rect(i as f64 * TILE, 0., TILE, TILE_HEIGHT));
    let url: id = msg_send![url, retain];
    (*tile).set_ivar(FILE, url);
    (*tile).set_ivar(SHELF, shelf);
    let path: id = msg_send![url, path];
    let name: id = msg_send![url, lastPathComponent];
    let _: () = msg_send![tile,setToolTip:path];
    let _: () = msg_send![tile,setAccessibilityLabel:name];
    let menu: id = msg_send![class!(NSMenu), new];
    for (vi, en, action) in [
        ("Xem nhanh", "Quick Look", sel!(previewFile:)),
        ("Mở", "Open", sel!(openFile:)),
        ("Hiện trong Finder", "Show in Finder", sel!(finder:)),
        ("AirDrop", "AirDrop", sel!(airDrop:)),
        ("Chia sẻ", "Share", sel!(shareFile:)),
        ("Gỡ khỏi khay", "Remove from tray", sel!(removeFromShelf:)),
    ] {
        menu_item(menu, tile, localized(vi, en), action);
    }
    crate::portal::items(menu,url);
    let _: () = msg_send![tile,setMenu:menu];
    let _: () = msg_send![menu, release];
    let _: () = msg_send![parent,addSubview:tile];
    let key = path_key(url);
    paint_tile(
        tile,
        SELECTION.with_borrow(|s| s.contains(&key)),
        FRESH.with_borrow_mut(|s| s.remove(&key)),
    );
    hover::install(tile);
    TILES.with_borrow_mut(|tiles| tiles.push(tile));
}
const CASE_SLOT_WIDTH: f64 = 170.;
const CHEST_WIDTH: f64 = 140.;
const INVENTORY_SLOTS: usize = 5;
const FILTER_TAG: isize = 810;
const COUNT_TAG: isize = 820;
const WOOD_PLANK: f64 = 8.;
const WOOD_EDGE: f64 = 4.;

unsafe fn clear_views(view: id) {
    let children: id = msg_send![view, subviews];
    let copy: id = msg_send![children, copy];
    let n: usize = msg_send![copy, count];
    for i in 0..n {
        let item: id = msg_send![copy,objectAtIndex:i];
        let _: () = msg_send![item, removeFromSuperview];
    }
    let _: () = msg_send![copy, release];
}

extern "C" fn filter_files(this: &Object, _: Sel, sender: id) {
    unsafe {
        let tag: isize = msg_send![sender, tag];
        let index = tag - FILTER_TAG;
        if index < 0 || index as usize >= FILTERS.len() {
            return;
        }
        FILTER.set(index as usize);
        SELECTION.with_borrow_mut(HashSet::clear);
        let shelf = this as *const _ as id;
        if let Some(scroll) = scroll_view(shelf) {
            let clip: id = msg_send![scroll, contentView];
            let _: () = msg_send![clip,scrollToPoint:NSPoint::new(0.,0.)];
        }
        refresh(shelf);
    }
}

unsafe fn scroll_view(shelf: id) -> Option<id> {
    let views: id = msg_send![shelf, subviews];
    let count: usize = msg_send![views, count];
    (0..count)
        .map(|i| msg_send![views,objectAtIndex:i])
        .find(|v: &id| {
            let yes: BOOL = msg_send![*v,isKindOfClass:class!(NSScrollView)];
            yes == YES
        })
}

unsafe fn update_count(shelf: id) {
    let label: id = msg_send![shelf,viewWithTag:COUNT_TAG];
    if label == nil {
        return;
    }
    let n = SELECTION.with_borrow(HashSet::len);
    let _: () = msg_send![label,setHidden:if n>1{NO}else{YES}];
    if n > 1 {
        let _: () = msg_send![label,setStringValue:localized(&format!("{n} đã chọn"),&format!("{n} selected"))];
    }
}

unsafe fn tint(rgb: u32, alpha: f64) -> id {
    let c = |shift: u32| ((rgb >> shift) & 255) as f64 / 255.;
    msg_send![class!(NSColor),colorWithSRGBRed:c(16) green:c(8) blue:c(0) alpha:alpha]
}

unsafe fn filter_row(view: id, counts: [usize; 4], available: f64) {
    let current = theme::current();
    let (active_bg, active_fg, idle_fg, round, font_name, font_size) = match current {
        Theme::Cassette => (0xfff5b8, 0x2b2621, 0xe8dbc2, 2., "MarkerFelt-Thin", 13.),
        Theme::Pixel => (0xff6b9e, 0x000000, 0x88bfff, 0., "VT323-Regular", 14.),
        Theme::VanGogh => (0xffc84d, 0x243858, 0xffecca, 8., "Georgia", 10.),
        _ => (0x484848, 0xffffff, 0xeeeeee, 8., "", 10.),
    };
    let mut x = 0.;
    for (index, (vi, en)) in FILTERS.into_iter().enumerate() {
        let n = counts[index];
        if n == 0 {
            continue;
        }
        let active = index == FILTER.get();
        let title = localized(&format!("{vi} {n}"), &format!("{en} {n}"));
        let b: id =
            msg_send![class!(NSButton),buttonWithTitle:title target:view action:sel!(filterFiles:)];
        let _: () = msg_send![b,setBordered:NO];
        let _: () = msg_send![b,setTag:FILTER_TAG+index as isize];
        let mut font = if font_name.is_empty() {
            nil
        } else {
            msg_send![class!(NSFont),fontWithName:string(font_name) size:font_size]
        };
        if font == nil {
            font = msg_send![class!(NSFont),systemFontOfSize:font_size weight:0.3f64];
        }
        let _: () = msg_send![b,setFont:font];
        let _: () = msg_send![b,setContentTintColor:tint(if active{active_fg}else{idle_fg},if active{1.}else{0.75})];
        let _: () = msg_send![b, sizeToFit];
        let frame: NSRect = msg_send![b, frame];
        let width = frame.size.width + 10.;
        let _: () = msg_send![b,setFrame:rect(x,HEIGHT-FILTER_ROW,width,FILTER_ROW-3.)];
        let _: () = msg_send![b,setWantsLayer:YES];
        let layer: id = msg_send![b, layer];
        let fill: id = msg_send![tint(active_bg, if active { 1. } else { 0. }), CGColor];
        let _: () = msg_send![layer,setBackgroundColor:fill];
        let _: () = msg_send![layer,setCornerRadius:round];
        let _: () = msg_send![view,addSubview:b];
        x += width + 4.;
    }
    let label: id = msg_send![class!(NSTextField),labelWithString:string("")];
    let _: () = msg_send![label,setTag:COUNT_TAG];
    let _: () = msg_send![label,setAlignment:2isize];
    let font: id = msg_send![class!(NSFont),systemFontOfSize:10f64];
    let _: () = msg_send![label,setFont:font];
    let _: () = msg_send![label,setTextColor:tint(idle_fg,0.7)];
    let _: () = msg_send![label,setFrame:rect(x,HEIGHT-FILTER_ROW,(available-x).max(0.),18.)];
    let _: () = msg_send![view,addSubview:label];
    update_count(view);
}

unsafe fn wood(shelf: id, w: f64) {
    for (y, h, c) in [(0., WOOD_EDGE, 0x4a3321), (WOOD_EDGE, WOOD_PLANK, 0x6b4a2e)] {
        let plank = add_view(class!(NSView), rect(0., y, w, h));
        let _: () = msg_send![plank,setWantsLayer:YES];
        let layer: id = msg_send![plank, layer];
        let cg: id = msg_send![tint(c, 1.), CGColor];
        let _: () = msg_send![layer,setBackgroundColor:cg];
        let _: () = msg_send![shelf,addSubview:plank];
    }
}

unsafe fn update_zone(view: id) {
    let zone: id = *(*view).get_ivar("zone");
    if zone == nil {
        return;
    }
    let empty = *(*view).get_ivar::<BOOL>("empty") == YES;
    let targeted = *(*view).get_ivar::<BOOL>(DROP_TARGET) == YES;
    clear_views(zone);
    match theme::current() {
        Theme::Cassette => cassette::zone(zone, empty, targeted),
        Theme::Pixel => pixel::zone(zone, empty, targeted),
        Theme::VanGogh => vangogh::zone(zone, empty, targeted),
        _ => {
            let b: NSRect = msg_send![zone, bounds];
            let width = b.size.width;
            let symbol: id = msg_send![class!(NSImage),imageWithSystemSymbolName:string("arrow.down.to.line") accessibilityDescription:nil];
            let image: id = msg_send![class!(NSImageView),imageViewWithImage:symbol];
            let _: () =
                msg_send![image,setContentTintColor:tint(if targeted{0x80bdff}else{0xffffff},1.)];
            let _: () = msg_send![image,setFrame:rect((width-28.)/2.,65.,28.,28.)];
            let _: () = msg_send![zone,addSubview:image];
            let title = if empty {
                localized(
                    "Kéo file lên notch để cất tạm",
                    "Drag files onto the notch to keep them here",
                )
            } else {
                localized("Thả vào khay", "Drop here")
            };
            text(zone, title, rect(0., 38., width, 20.), 12.);
        }
    }
    let _: () = msg_send![zone,setNeedsDisplay:YES];
}

extern "C" fn clear_background(this: &Object, _: Sel, _: id) {
    unsafe {
        SELECTION.with_borrow_mut(HashSet::clear);
        update_selection();
        let scroll: id = msg_send![this, enclosingScrollView];
        if scroll != nil {
            let shelf: id = msg_send![scroll, superview];
            if shelf != nil {
                update_count(shelf);
            }
        }
    }
}

unsafe fn document_class() -> &'static Class {
    Class::get("RoostShelfDocument").unwrap_or_else(|| {
        let mut d = ClassDecl::new("RoostShelfDocument", class!(NSView)).unwrap();
        d.add_method(
            sel!(mouseDown:),
            clear_background as extern "C" fn(&Object, Sel, id),
        );
        d.register()
    })
}

pub unsafe fn refresh(view: id) {
    expiry::prune();
    let scroll_x = scroll_view(view)
        .map(|scroll| {
            let clip: id = msg_send![scroll, contentView];
            let area: NSRect = msg_send![clip, bounds];
            area.origin.x
        })
        .unwrap_or(0.);
    TILES.with_borrow_mut(Vec::clear);
    (*view).set_ivar("zone", nil);
    clear_views(view);
    let files = shelf_urls();
    let count: usize = msg_send![files, count];
    let mut listed = Vec::with_capacity(count);
    let mut counts = [0usize; 4];
    counts[ALL] = count;
    for i in 0..count {
        let url: id = msg_send![files,objectAtIndex:i];
        let kind = file_kind(url);
        counts[kind] += 1;
        listed.push((url, kind));
    }
    let has_filters = [IMAGES, DOCUMENTS, OTHER]
        .into_iter()
        .filter(|i| counts[*i] > 0)
        .count()
        > 1;
    if !has_filters || counts[FILTER.get()] == 0 {
        FILTER.set(ALL);
    }
    let empty = listed.is_empty();
    let width = if empty {
        WIDTH
    } else {
        match theme::current() {
            Theme::Cassette => CASE_SLOT_WIDTH,
            Theme::Pixel => CHEST_WIDTH,
            _ => DROP_WIDTH,
        }
    };
    if !empty {
        let available = WIDTH - width - GAP;
        let base = if theme::current() == Theme::Cassette {
            WOOD_PLANK + WOOD_EDGE
        } else {
            0.
        };
        if has_filters {
            filter_row(view, counts, available);
        }
        let height = HEIGHT - base - if has_filters { FILTER_ROW } else { 0. };
        let scroll = add_view(class!(NSScrollView), rect(0., base, available, height));
        let _: () = msg_send![scroll,setDrawsBackground:NO];
        let _: () = msg_send![scroll,setHasHorizontalScroller:YES];
        let _: () = msg_send![scroll,setScrollerStyle:1isize];
        let _: () = msg_send![scroll,setAutohidesScrollers:YES];
        let visible = listed
            .iter()
            .filter(|(_, kind)| FILTER.get() == ALL || FILTER.get() == *kind);
        let count = visible.clone().count();
        let slots = if theme::current() == Theme::Pixel {
            count.max(INVENTORY_SLOTS)
        } else {
            count
        };
        let doc_width = (slots as f64 * TILE).max(available);
        let doc = add_view(
            document_class(),
            rect(0., 0., doc_width, height.max(TILE_HEIGHT)),
        );
        for (i, (url, _)) in visible.enumerate() {
            install_file(doc, view, *url, i);
        }
        for i in count..slots {
            let slot = add_view(class!(NSView), rect(i as f64 * TILE, 0., TILE, TILE_HEIGHT));
            pixel::empty_slot(slot);
            let _: () = msg_send![doc,addSubview:slot];
        }
        let _: () = msg_send![scroll,setDocumentView:doc];
        let _: () = msg_send![view,addSubview:scroll];
        let clip: id = msg_send![scroll, contentView];
        let _: () =
            msg_send![clip,scrollToPoint:NSPoint::new(scroll_x.clamp(0.,doc_width-available),0.)];
        let _: () = msg_send![scroll,reflectScrolledClipView:clip];
        if theme::current() == Theme::Cassette {
            wood(view, available);
        }
    }
    let zone = add_view(classes().2, rect(WIDTH - width, 4., width, HEIGHT - 8.));
    if !empty {
        let menu: id = msg_send![class!(NSMenu), new];
        menu_item(
            menu,
            view,
            localized("AirDrop tất cả", "AirDrop all"),
            sel!(airdropAll:),
        );
        let separator: id = msg_send![class!(NSMenuItem), separatorItem];
        let _: () = msg_send![menu,addItem:separator];
        menu_item(
            menu,
            view,
            localized(
                "Xoá hết khay (file gốc không bị xoá)",
                "Clear tray (files stay on disk)",
            ),
            sel!(clearTray:),
        );
        let _: () = msg_send![zone,setMenu:menu];
        let _: () = msg_send![menu, release];
    }
    let _: () = msg_send![view,addSubview:zone];
    (*view).set_ivar("zone", zone);
    (*view).set_ivar("empty", if empty { YES } else { NO });
    update_zone(view);
    STYLED.set(Some(theme::current()));
}
pub unsafe fn restyle(view: id) {
    if STYLED.get() != Some(theme::current()) {
        refresh(view);
    }
}
pub unsafe fn make() -> id {
    let shelf: id = msg_send![classes().0, alloc];
    let shelf: id = msg_send![shelf,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let _: () = msg_send![shelf,registerForDraggedTypes:registered_types()];
    let center: id = msg_send![class!(NSNotificationCenter), defaultCenter];
    let _: () = msg_send![center,addObserver:shelf selector:sel!(thumbnailReady:) name:string(THUMBNAIL_READY) object:nil];
    refresh(shelf);
    shelf
}

#[test]
fn shelf_bookmarks_round_trip_without_duplicate_files() {
    use cocoa::foundation::NSAutoreleasePool;
    let file = std::env::current_exe().unwrap();
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        let url: id = msg_send![class!(NSURL),fileURLWithPath:string(file.to_str().unwrap())];
        let saved: id = msg_send![class!(NSMutableArray), array];
        assert!(add_files(saved, one(url)));
        assert!(add_files(saved, one(url)));
        let (resolved, _) = resolved_files(saved);
        let count: usize = msg_send![resolved, count];
        assert_eq!(count, 1);
        let retrieved: id = msg_send![resolved, firstObject];
        let same: BOOL = msg_send![file_path(retrieved),isEqual:file_path(url)];
        assert_eq!(same, YES);
        let _: () = msg_send![pool, drain];
    }
}

#[test]
fn tray_filters_group_movies_with_images() {
    use cocoa::foundation::NSAutoreleasePool;
    unsafe {
        let pool = NSAutoreleasePool::new(nil);
        for (path, expected) in [
            ("/tmp/sky.png", IMAGES),
            ("/tmp/clip.mov", IMAGES),
            ("/tmp/notes.pdf", DOCUMENTS),
            ("/tmp/audio.mp3", OTHER),
        ] {
            let url: id = msg_send![class!(NSURL),fileURLWithPath:string(path) isDirectory:NO];
            assert_eq!(file_kind(url), expected, "{path}");
        }
        let _: () = msg_send![pool, drain];
    }
}

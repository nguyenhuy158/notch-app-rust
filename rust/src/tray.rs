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
unsafe fn localized(vi: &str, en: &str) -> id {
    const LANGUAGE: &str = "language";
    let setting: id = msg_send![defaults(),stringForKey:string(LANGUAGE)];
    let language = if setting != nil && {
        let automatic: BOOL = msg_send![setting,isEqualToString:string("auto")];
        automatic == NO
    } {
        setting
    } else {
        let preferred: id = msg_send![class!(NSLocale), preferredLanguages];
        msg_send![preferred, firstObject]
    };
    let vietnamese = language != nil && {
        let matches: BOOL = msg_send![language,hasPrefix:string("vi")];
        matches == YES
    };
    string(if vietnamese { vi } else { en })
}
unsafe fn one(obj: id) -> id {
    msg_send![class!(NSArray),arrayWithObject:obj]
}
unsafe fn defaults() -> id {
    msg_send![class!(NSUserDefaults), standardUserDefaults]
}
unsafe fn bookmarks() -> id {
    let saved: id = msg_send![defaults(),arrayForKey:string(BOOKMARKS)];
    if saved == nil {
        msg_send![class!(NSMutableArray), array]
    } else {
        msg_send![class!(NSMutableArray),arrayWithArray:saved]
    }
}
unsafe fn resolve(data: id) -> id {
    msg_send![class!(NSURL),URLByResolvingBookmarkData:data options:NO_MOUNT_OR_UI relativeToURL:nil bookmarkDataIsStale:std::ptr::null_mut::<BOOL>() error:std::ptr::null_mut::<id>()]
}
unsafe fn urls(saved: id) -> id {
    let items: id = msg_send![class!(NSMutableArray), array];
    let count: usize = msg_send![saved, count];
    for i in 0..count {
        let data: id = msg_send![saved,objectAtIndex:i];
        let url = resolve(data);
        if url != nil {
            let _: () = msg_send![items,addObject:url];
        }
    }
    items
}
unsafe fn file_path(url: id) -> id {
    let resolved: id = msg_send![url, URLByResolvingSymlinksInPath];
    msg_send![resolved, path]
}
unsafe fn save(data: id) {
    let _: () = msg_send![defaults(),setObject:data forKey:string(BOOKMARKS)];
}
unsafe fn absorb(pasteboard: id) -> bool {
    let incoming: id = msg_send![pasteboard,readObjectsForClasses:one(class!(NSURL) as *const Class as id) options:nil];
    if incoming == nil {
        return false;
    }
    let saved = bookmarks();
    let accepted = add_files(saved, incoming);
    if accepted {
        save(saved);
    }
    accepted
}
unsafe fn add_files(saved: id, incoming: id) -> bool {
    let known = urls(saved);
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
        let data: id = msg_send![url,bookmarkDataWithOptions:0usize includingResourceValuesForKeys:nil relativeToURL:nil error:std::ptr::null_mut::<id>()];
        if data != nil {
            let _: () = msg_send![saved,addObject:data];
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
    let _: () = msg_send![label,setFont:font];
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
extern "C" fn drag_enter(_: &Object, _: Sel, _: id) -> usize {
    COPY
}
extern "C" fn drop_files(this: &Object, _: Sel, sender: id) -> BOOL {
    unsafe {
        let board: id = msg_send![sender, draggingPasteboard];
        if absorb(board) {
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
        if clicks == 2 {
            let ws: id = msg_send![class!(NSWorkspace), sharedWorkspace];
            let url: id = *this.get_ivar("fileURL");
            let _: BOOL = msg_send![ws,openURL:url];
        }
    }
}
extern "C" fn hit(this: &Object, _: Sel, point: NSPoint) -> id {
    unsafe {
        let frame: NSRect = msg_send![this, frame];
        if (frame.origin.x..frame.origin.x + frame.size.width).contains(&point.x)
            && (frame.origin.y..frame.origin.y + frame.size.height).contains(&point.y)
        {
            this as *const _ as id
        } else {
            nil
        }
    }
}
extern "C" fn dragged(this: &Object, _: Sel, event: id) {
    unsafe {
        let url: id = *this.get_ivar("fileURL");
        let item: id = msg_send![class!(NSDraggingItem), alloc];
        let item: id = msg_send![item,initWithPasteboardWriter:url];
        let _: () = msg_send![item,setDraggingFrame:icon_frame() contents:icon(url)];
        let _: id = msg_send![this,beginDraggingSessionWithItems:one(item) event:event source:this];
        let _: () = msg_send![item, release];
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
            let item = resolve(data);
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
        refresh(shelf);
    }
}
extern "C" fn preview_count(this: &Object, _: Sel, _: id) -> isize {
    unsafe { isize::from(!(*this.get_ivar::<id>("previewURL")).is_null()) }
}
extern "C" fn preview_item(this: &Object, _: Sel, _: id, index: isize) -> id {
    if index == 0 {
        unsafe { *this.get_ivar("previewURL") }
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
        let url: id = *this.get_ivar("fileURL");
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
        let mut tile = ClassDecl::new("RoostRustTrayFile", class!(NSView)).unwrap();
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
unsafe fn install_file(parent: id, shelf: id, url: id, i: usize) {
    let tile = add_view(classes().1, rect(i as f64 * TILE, 0., TILE, HEIGHT));
    let _: id = msg_send![url, retain];
    (*tile).set_ivar("fileURL", url);
    (*tile).set_ivar("shelf", shelf);
    let image: id = msg_send![class!(NSImageView),imageViewWithImage:icon(url)];
    let _: () = msg_send![image,setFrame:icon_frame()];
    let _: () = msg_send![tile,addSubview:image];
    let name: id = msg_send![url, lastPathComponent];
    text(tile, name, rect(1., 22., TILE - 2., 20.), 11.);
    let path: id = msg_send![url, path];
    let _: () = msg_send![tile,setToolTip:path];
    let menu: id = msg_send![class!(NSMenu), new];
    let look: id = msg_send![menu,addItemWithTitle:localized("Xem nhanh","Quick Look") action:sel!(previewFile:) keyEquivalent:string("")];
    let _: () = msg_send![look,setTarget:tile];
    let opt: id = msg_send![menu,addItemWithTitle:localized("Gỡ khỏi khay","Remove from tray") action:sel!(removeFromShelf:) keyEquivalent:string("")];
    let _: () = msg_send![opt,setTarget:tile];
    let _: () = msg_send![tile,setMenu:menu];
    let _: () = msg_send![menu, release];
    let _: () = msg_send![parent,addSubview:tile];
}
pub unsafe fn refresh(view: id) {
    let children: id = msg_send![view, subviews];
    let copy: id = msg_send![children, copy];
    let count: usize = msg_send![copy, count];
    for i in 0..count {
        let child: id = msg_send![copy,objectAtIndex:i];
        let _: () = msg_send![child, removeFromSuperview];
    }
    let _: () = msg_send![copy, release];
    let files = urls(bookmarks());
    let count: usize = msg_send![files, count];
    let width = if count == 0 { WIDTH } else { DROP_WIDTH };
    if count > 0 {
        let scroll = add_view(
            class!(NSScrollView),
            rect(0., 0., WIDTH - width - GAP, HEIGHT),
        );
        let _: () = msg_send![scroll,setDrawsBackground:NO];
        let _: () = msg_send![scroll,setHasHorizontalScroller:YES];
        let _: () = msg_send![scroll,setAutohidesScrollers:YES];
        let doc = add_view(class!(NSView), rect(0., 0., count as f64 * TILE, HEIGHT));
        for i in 0..count {
            let url: id = msg_send![files,objectAtIndex:i];
            install_file(doc, view, url, i);
        }
        let _: () = msg_send![scroll,setDocumentView:doc];
        let _: () = msg_send![view,addSubview:scroll];
    }
    let zone = add_view(classes().2, rect(WIDTH - width, 4., width, HEIGHT - 8.));
    let symbol: id = msg_send![class!(NSImage),imageWithSystemSymbolName:string("arrow.down.to.line") accessibilityDescription:nil];
    let image: id = msg_send![class!(NSImageView),imageViewWithImage:symbol];
    let white: id = msg_send![class!(NSColor), whiteColor];
    let _: () = msg_send![image,setContentTintColor:white];
    let _: () = msg_send![image,setFrame:rect((width-28.)/2.,65.,28.,28.)];
    let _: () = msg_send![zone,addSubview:image];
    text(
        zone,
        if count == 0 {
            localized(
                "Kéo file lên notch để cất tạm",
                "Drag files onto the notch to keep them here",
            )
        } else {
            localized("Thả vào khay", "Drop here")
        },
        rect(0., 38., width, 20.),
        12.,
    );
    let _: () = msg_send![view,addSubview:zone];
}
pub unsafe fn make() -> id {
    let shelf: id = msg_send![classes().0, alloc];
    let shelf: id = msg_send![shelf,initWithFrame:rect(0.,0.,WIDTH,HEIGHT)];
    let _: () = msg_send![shelf,registerForDraggedTypes:one(string(FILE_URL))];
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
        let resolved = urls(saved);
        let count: usize = msg_send![resolved, count];
        assert_eq!(count, 1);
        let retrieved: id = msg_send![resolved, firstObject];
        let same: BOOL = msg_send![file_path(retrieved),isEqual:file_path(url)];
        assert_eq!(same, YES);
        let _: () = msg_send![pool, drain];
    }
}

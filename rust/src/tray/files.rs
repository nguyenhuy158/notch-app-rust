use super::*;
use cocoa::foundation::NSAutoreleasePool;
use std::ffi::CStr;
use std::path::PathBuf;

pub(super) const ALL: usize = 0;
pub(super) const IMAGES: usize = 1;
pub(super) const DOCUMENTS: usize = 2;
pub(super) const OTHER: usize = 3;
const TYPES: [(&str, usize); 10] = [
    ("public.image", IMAGES),
    ("public.movie", IMAGES),
    ("com.adobe.pdf", DOCUMENTS),
    ("public.text", DOCUMENTS),
    ("public.rtf", DOCUMENTS),
    ("public.presentation", DOCUMENTS),
    ("public.spreadsheet", DOCUMENTS),
    ("public.composite-content", DOCUMENTS),
    ("org.idpf.epub-container", DOCUMENTS),
    ("public.json", DOCUMENTS),
];
const THUMB_SIZE: f64 = 128.;
const CACHE_COUNT: usize = 160;

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
extern "C" {}
#[link(name = "QuickLook", kind = "framework")]
extern "C" {
    fn QLThumbnailImageCreate(allocator: id, url: id, size: NSSize, options: id) -> id;
}
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageRelease(image: id);
    fn CGImageGetWidth(image: id) -> usize;
    fn CGImageGetHeight(image: id) -> usize;
}

pub(super) unsafe fn path_key(url: id) -> String {
    let path = file_path(url);
    let bytes: *const std::ffi::c_char = msg_send![path, UTF8String];
    if bytes.is_null() {
        String::new()
    } else {
        CStr::from_ptr(bytes).to_string_lossy().into_owned()
    }
}
pub(super) unsafe fn file_kind(url: id) -> usize {
    let directory: BOOL = msg_send![url, hasDirectoryPath];
    if directory == YES {
        return OTHER;
    }
    let ext: id = msg_send![url, pathExtension];
    let typ: id = msg_send![class!(UTType),typeWithFilenameExtension:ext];
    if typ != nil {
        for (name, kind) in TYPES {
            let parent: id = msg_send![class!(UTType),typeWithIdentifier:string(name)];
            if parent != nil {
                let yes: BOOL = msg_send![typ,conformsToType:parent];
                if yes == YES {
                    return kind;
                }
            }
        }
    }
    OTHER
}
fn thumbnail_cache() -> id {
    static CACHE: OnceLock<usize> = OnceLock::new();
    *CACHE.get_or_init(|| unsafe {
        let cache: id = msg_send![class!(NSCache), new];
        let _: () = msg_send![cache,setCountLimit:CACHE_COUNT];
        cache as usize
    }) as id
}
pub(super) unsafe fn thumbnail(url: id) -> id {
    let path = PathBuf::from(path_key(url));
    if file_kind(url) != IMAGES {
        return icon(url);
    }
    let modified = path.metadata().ok().and_then(|m| m.modified().ok());
    let cache_key = string(&format!("{}:{modified:?}", path.display()));
    let cache = thumbnail_cache();
    let cached: id = msg_send![cache,objectForKey:cache_key];
    if cached != nil {
        return cached;
    }
    let fallback = icon(url);
    if fallback != nil {
        let _: () = msg_send![cache,setObject:fallback forKey:cache_key];
    }
    let url: id = msg_send![url, retain];
    let key: id = msg_send![cache_key, retain];
    let (url, key) = (url as usize, key as usize);
    thumbnail_worker().send((url, key)).ok();
    fallback
}
fn thumbnail_worker() -> &'static std::sync::mpsc::Sender<(usize, usize)> {
    static WORKER: OnceLock<std::sync::mpsc::Sender<(usize, usize)>> = OnceLock::new();
    WORKER.get_or_init(||{
        let (sender,receiver)=std::sync::mpsc::channel::<(usize,usize)>();
        std::thread::spawn(move||unsafe{
            for (url,key) in receiver{
                let pool=NSAutoreleasePool::new(nil);
                let (url,key)=(url as id,key as id);
                let cg=QLThumbnailImageCreate(nil,url,NSSize::new(THUMB_SIZE,THUMB_SIZE),nil);
                if cg!=nil{
                    let image:id=msg_send![class!(NSImage),alloc];
                    let size=NSSize::new(CGImageGetWidth(cg) as f64,CGImageGetHeight(cg) as f64);
                    let image:id=msg_send![image,initWithCGImage:cg size:size];
                    CGImageRelease(cg);
                    if image!=nil {
                        let _:()=msg_send![thumbnail_cache(),setObject:image forKey:key];
                        let _:()=msg_send![image,release];
                        let note:id=msg_send![class!(NSNotification),notificationWithName:string(THUMBNAIL_READY) object:url];
                        let center:id=msg_send![class!(NSNotificationCenter),defaultCenter];
                        let _:()=msg_send![center,performSelectorOnMainThread:sel!(postNotification:) withObject:note waitUntilDone:NO];
                    }
                }
                let _:()=msg_send![url,release];let _:()=msg_send![key,release];let _:()=msg_send![pool,drain];
            }
        });sender
    })
}

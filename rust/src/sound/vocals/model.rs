use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSString};
use objc::{class, msg_send, sel, sel_impl};
use std::{
    ffi::{c_void, CStr},
    path::{Path, PathBuf},
    ptr::null_mut,
};

pub const RATE: f64 = 44_100.;
const FFT: usize = 6144;
const BINS: usize = FFT / 2;
const HOP: usize = 1024;
const STEPS: usize = 256;
pub const FRAMES: usize = HOP * (STEPS - 1);
const PLANE: usize = BINS * STEPS;
const COUNT: usize = 4 * PLANE;
const HALF: isize = 0x10010;
const FLOAT: isize = 0x10020;
const COMPILED: &str = "UVR-MDX-NET-Voc_FT.mlmodelc";
const MODEL_DIR: &str = "Library/Application Support/Roost/Models";
const PACKAGE: &str = "UVR-MDX-NET-Voc_FT.mlpackage";
const ORIGIN:&str="https://huggingface.co/gyoom/UVR-MDX-CoreML/resolve/aa27ab16896fdb298cdb73cceb76c950e7580c00/UVR-MDX-NET-Voc_FT.mlpackage/";
const PARTS: [(&str, &str); 3] = [
    (
        "Manifest.json",
        "966971d49a91cbd9d43d15e40ca61e95aac72fcfe0e0acd3ece5df9818680b34",
    ),
    (
        "Data/com.apple.CoreML/model.mlmodel",
        "bdd6a5c0b2d3d9eae431f82a58e194c43f08cc3f9da664fdb4daa9d7c4b9bc43",
    ),
    (
        "Data/com.apple.CoreML/weights/weight.bin",
        "ee8aeba2251618d8248bfc3bbad49bb5d3b3ee0b6caa47182e08f2e5e3131c22",
    ),
];
#[link(name = "CoreML", kind = "framework")]
extern "C" {}
#[repr(C)]
struct ImageBuffer {
    data: *mut c_void,
    height: usize,
    width: usize,
    row_bytes: usize,
}
impl ImageBuffer {
    fn new<T>(p: *mut T, n: usize) -> Self {
        Self {
            data: p.cast(),
            height: 1,
            width: n,
            row_bytes: n * size_of::<T>(),
        }
    }
}
#[link(name = "Accelerate", kind = "framework")]
extern "C" {
    fn vDSP_DFT_zrop_CreateSetup(prior: *mut c_void, length: usize, direction: i32) -> *mut c_void;
    fn vDSP_DFT_Execute(plan: *mut c_void, x: *const f32, y: *const f32, r: *mut f32, i: *mut f32);
    fn vDSP_DFT_DestroySetup(plan: *mut c_void);
    fn vImageConvert_PlanarFtoPlanar16F(
        src: *const ImageBuffer,
        dst: *const ImageBuffer,
        flags: u32,
    ) -> isize;
    fn vImageConvert_Planar16FtoPlanarF(
        src: *const ImageBuffer,
        dst: *const ImageBuffer,
        flags: u32,
    ) -> isize;
    fn CC_SHA256(data: *const c_void, len: u32, digest: *mut u8) -> *mut u8;
}
unsafe fn ns(s: &str) -> id {
    let s = NSString::alloc(nil).init_str(s);
    msg_send![s, autorelease]
}
unsafe fn url(p: &Path) -> id {
    msg_send![class!(NSURL),fileURLWithPath:ns(&p.to_string_lossy())]
}
pub fn path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("HOME")?)
            .join(MODEL_DIR)
            .join(COMPILED),
    )
}
pub(super) unsafe fn compile(pkg: &Path) -> Option<PathBuf> {
    let url: id = msg_send![class!(MLModel),compileModelAtURL:url(pkg) error:null_mut::<id>()];
    if url == nil {
        return None;
    }
    let path: id = msg_send![url, path];
    let s: *const i8 = msg_send![path, fileSystemRepresentation];
    Some(CStr::from_ptr(s).to_str().ok()?.into())
}
pub unsafe fn install() -> bool {
    static DOWNLOAD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(_guard) = DOWNLOAD.lock() else {
        return false;
    };
    let Some(target) = path() else { return false };
    if target.is_dir() {
        return true;
    }
    let dir = target.parent().unwrap();
    let Ok(()) = std::fs::create_dir_all(dir) else {
        return false;
    };
    let uuid: id = msg_send![class!(NSUUID), UUID];
    let uuid: id = msg_send![uuid, UUIDString];
    let bytes: *const i8 = msg_send![uuid, UTF8String];
    let scratch = dir.join(CStr::from_ptr(bytes).to_string_lossy().as_ref());
    let pkg = scratch.join(PACKAGE);
    let result = (|| {
        for (name, expected) in PARTS {
            let dest = pkg.join(name);
            std::fs::create_dir_all(dest.parent()?).ok()?;
            let st = std::process::Command::new("/usr/bin/curl")
                .args([
                    "--fail",
                    "--silent",
                    "--location",
                    "--max-time",
                    "240",
                    "--max-filesize",
                    "41943040",
                    "--output",
                ])
                .arg(&dest)
                .arg(format!("{ORIGIN}{name}"))
                .status()
                .ok()?;
            if !st.success() {
                return None;
            }
            let data = std::fs::read(dest).ok()?;
            let mut hash = [0u8; 32];
            CC_SHA256(
                data.as_ptr().cast(),
                data.len().try_into().ok()?,
                hash.as_mut_ptr(),
            );
            if hash.iter().map(|v| format!("{v:02x}")).collect::<String>() != expected {
                return None;
            }
        }
        let compiled = compile(&pkg)?;
        let moved = std::fs::rename(&compiled, &target).is_ok();
        if !moved {
            let _ = std::fs::remove_dir_all(compiled);
        }
        (moved || target.is_dir()).then_some(())
    })();
    let _ = std::fs::remove_dir_all(scratch);
    result.is_some()
}
pub struct Model(usize);
impl Model {
    pub unsafe fn load(path: &Path) -> Option<Self> {
        let m: id =
            msg_send![class!(MLModel),modelWithContentsOfURL:url(path) error:null_mut::<id>()];
        if m == nil {
            return None;
        }
        let m: id = msg_send![m, retain];
        Some(Self(m as usize))
    }
    pub fn estimate(&self, channels: &[Vec<f32>; 2]) -> Option<[Vec<f32>; 2]> {
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let res = self.predict(channels);
            let _: () = msg_send![pool, drain];
            res
        }
    }
    unsafe fn predict(&self, channels: &[Vec<f32>; 2]) -> Option<[Vec<f32>; 2]> {
        if channels.iter().any(|c| c.len() != FRAMES) {
            return None;
        }
        let d = Dft::new()?;
        let mut spec = vec![0f32; COUNT];
        let (left, right) = spec.split_at_mut(2 * PLANE);
        d.forward(&channels[0], left);
        d.forward(&channels[1], right);
        let shape: id = msg_send![class!(NSMutableArray), array];
        for n in [1, 4, BINS, STEPS] {
            let v: id = msg_send![class!(NSNumber),numberWithUnsignedInteger:n];
            let _: () = msg_send![shape,addObject:v];
        }
        let array: id = msg_send![class!(MLMultiArray), alloc];
        let array: id = msg_send![array,initWithShape:shape dataType:HALF error:null_mut::<id>()];
        if array == nil {
            return None;
        }
        let array: id = msg_send![array, autorelease];
        let buf: *mut u16 = msg_send![array, dataPointer];
        if vImageConvert_PlanarFtoPlanar16F(
            &ImageBuffer::new(spec.as_mut_ptr(), COUNT),
            &ImageBuffer::new(buf, COUNT),
            0,
        ) != 0
        {
            return None;
        }
        let feature: id = msg_send![class!(MLFeatureValue),featureValueWithMultiArray:array];
        let dict: id =
            msg_send![class!(NSDictionary),dictionaryWithObject:feature forKey:ns("input")];
        let input: id = msg_send![class!(MLDictionaryFeatureProvider), alloc];
        let input: id = msg_send![input,initWithDictionary:dict error:null_mut::<id>()];
        if input == nil {
            return None;
        }
        let input: id = msg_send![input, autorelease];
        let model = self.0 as id;
        let out: id = msg_send![model,predictionFromFeatures:input error:null_mut::<id>()];
        if out == nil {
            return None;
        }
        let out: id = msg_send![out,featureValueForName:ns("output")];
        if out == nil {
            return None;
        }
        let out: id = msg_send![out, multiArrayValue];
        if out == nil {
            return None;
        }
        let count: usize = msg_send![out, count];
        if count != COUNT {
            return None;
        }
        let buf: *mut c_void = msg_send![out, dataPointer];
        let kind: isize = msg_send![out, dataType];
        match kind {
            HALF => {
                if vImageConvert_Planar16FtoPlanarF(
                    &ImageBuffer::new(buf.cast::<u16>(), COUNT),
                    &ImageBuffer::new(spec.as_mut_ptr(), COUNT),
                    0,
                ) != 0
                {
                    return None;
                }
            }
            FLOAT => spec.copy_from_slice(std::slice::from_raw_parts(buf.cast(), COUNT)),
            _ => return None,
        }
        Some([d.inverse(&spec[..2 * PLANE]), d.inverse(&spec[2 * PLANE..])])
    }
}
impl Drop for Model {
    fn drop(&mut self) {
        unsafe {
            let m = self.0 as id;
            let _: () = msg_send![m, release];
        }
    }
}
struct Dft {
    forward: *mut c_void,
    inverse: *mut c_void,
    window: Vec<f32>,
}
impl Dft {
    unsafe fn new() -> Option<Self> {
        let d = Self {
            forward: vDSP_DFT_zrop_CreateSetup(null_mut(), FFT, 1),
            inverse: vDSP_DFT_zrop_CreateSetup(null_mut(), FFT, -1),
            window: (0..FFT)
                .map(|x| (0.5 - 0.5 * (std::f64::consts::TAU * x as f64 / FFT as f64).cos()) as f32)
                .collect(),
        };
        (!d.forward.is_null() && !d.inverse.is_null()).then_some(d)
    }
    unsafe fn forward(&self, samples: &[f32], spec: &mut [f32]) {
        let mut a = vec![0.; BINS];
        let mut b = a.clone();
        let mut r = a.clone();
        let mut i = a.clone();
        for t in 0..STEPS {
            for m in 0..FFT {
                let j = (t * HOP + m).abs_diff(BINS);
                let k = if j >= FRAMES { 2 * (FRAMES - 1) - j } else { j };
                let v = samples[k] * self.window[m];
                if m % 2 == 0 {
                    a[m / 2] = v
                } else {
                    b[m / 2] = v
                }
            }
            vDSP_DFT_Execute(
                self.forward,
                a.as_ptr(),
                b.as_ptr(),
                r.as_mut_ptr(),
                i.as_mut_ptr(),
            );
            for f in 0..BINS {
                spec[f * STEPS + t] = r[f] * 0.5;
                spec[PLANE + f * STEPS + t] = if f == 0 { 0. } else { i[f] * 0.5 };
            }
        }
    }
    unsafe fn inverse(&self, spec: &[f32]) -> Vec<f32> {
        let mut a = vec![0.; BINS];
        let mut b = a.clone();
        let mut r = a.clone();
        let mut i = a.clone();
        let mut signal = vec![0.; FRAMES + FFT];
        let mut sum = signal.clone();
        for t in 0..STEPS {
            for f in 0..BINS {
                a[f] = spec[f * STEPS + t];
                b[f] = if f == 0 {
                    0.
                } else {
                    spec[PLANE + f * STEPS + t]
                };
            }
            vDSP_DFT_Execute(
                self.inverse,
                a.as_ptr(),
                b.as_ptr(),
                r.as_mut_ptr(),
                i.as_mut_ptr(),
            );
            for m in 0..FFT {
                let v = if m % 2 == 0 { r[m / 2] } else { i[m / 2] };
                let x = t * HOP + m;
                signal[x] += v * self.window[m] / FFT as f32;
                sum[x] += self.window[m].powi(2);
            }
        }
        (BINS..BINS + FRAMES)
            .map(|j| signal[j] / sum[j].max(1e-8))
            .collect()
    }
}
impl Drop for Dft {
    fn drop(&mut self) {
        unsafe {
            for plan in [self.forward, self.inverse] {
                if !plan.is_null() {
                    vDSP_DFT_DestroySetup(plan);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spectra_round_trip_reflected_stereo_window() {
        unsafe {
            let d = Dft::new().unwrap();
            let s: Vec<_> = (0..FRAMES).map(|i| (i as f32 * 0.023).sin()).collect();
            let mut spec = vec![0.; 2 * PLANE];
            d.forward(&s, &mut spec);
            let out = d.inverse(&spec);
            assert!(
                s.iter().zip(out).map(|(a, b)| (a - b).abs()).sum::<f32>() / (FRAMES as f32) < 1e-5
            );
        }
    }
    #[test]
    #[ignore = "requires a pinned Core ML package"]
    fn real_model_estimates_finite_vocal_samples() {
        let package = std::env::var_os("NOTCH_TEST_MDX_PACKAGE").unwrap();
        unsafe {
            let pool = NSAutoreleasePool::new(nil);
            let compiled = compile(Path::new(&package)).unwrap();
            let model = Model::load(&compiled).unwrap();
            let s: Vec<_> = (0..FRAMES)
                .map(|i| 0.2 * (i as f32 * 0.027).sin())
                .collect();
            let out = model.estimate(&[s.clone(), s]).unwrap();
            assert!(out.iter().flatten().all(|s| s.is_finite()));
            assert!(out[0].iter().any(|v| v.abs() > 1e-6));
            std::fs::remove_dir_all(compiled).unwrap();
            let _: () = msg_send![pool, drain];
        }
    }
}

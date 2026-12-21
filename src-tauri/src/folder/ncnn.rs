//! The cover engine inside Armarius: the compact Real-ESRGAN model (`realesr-animevideov3`, four
//! times), run by the ncnn library (Tencent, BSD 3-Clause licence) that ships with Armarius.
//!
//! ncnn uses the graphics card when there is one it can use (through Vulkan, which it looks for
//! itself: a computer without it is no error), and the processor otherwise. The model is built
//! into Armarius; the library is a file beside it (`engine/ncnn.dll` on Windows, `libncnn.so` on
//! Linux, `Contents/Frameworks/libncnn.dylib` in the Mac application), loaded when a cover is
//! enlarged, so that Armarius starts and works the same without it. On a Mac it is built without
//! Vulkan: the processor does the work there (`scripts/fetch-engine.mjs` says why).
//!
//! This runs in a separate process (`armarius --enhance-worker`, see `worker`): a graphics
//! driver that fails takes that process down, not the window.

use crate::error::{AppError, AppResult};
use image::RgbImage;
use libloading::Library;
use std::ffi::{CStr, OsString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The model, as its authors publish it in the release of `realesrgan-ncnn-vulkan` (v0.2.5.0).
const PARAM: &[u8] = include_bytes!("../../engine/realesr-animevideov3-x4.param");
const WEIGHTS: &[u8] = include_bytes!("../../engine/realesr-animevideov3-x4.bin");
pub const SCALE: u32 = 4;
/// The image is enlarged piece by piece, each with a margin of this many pixels taken from around
/// it so that its edges match its neighbours' (what `realesrgan-ncnn-vulkan` does).
const TILE: u32 = 256;
const MARGIN: u32 = 10;

/// The library's file name on this kind of computer.
pub const LIBRARY: &str = if cfg!(windows) {
    "ncnn.dll"
} else if cfg!(target_os = "macos") {
    "libncnn.dylib"
} else {
    "libncnn.so"
};

/// Where Armarius keeps the library: an `engine` folder beside the program (Windows), among the
/// application's own libraries (macOS), in `lib/Armarius` (Linux, the package as the AppImage), or
/// in the source tree while developing.
pub fn bundled() -> Option<PathBuf> {
    let mut places = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        places.push(dir.join("engine"));
        places.push(dir.join("..").join("Frameworks"));
        places.push(dir.join("..").join("lib").join("Armarius").join("engine"));
    }
    if cfg!(any(debug_assertions, test)) {
        places.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("engine"));
    }
    places.into_iter().map(|dir| dir.join(LIBRARY)).find(|file| file.is_file())
}

type Net = *mut c_void;
type Opt = *mut c_void;
type Mat = *mut c_void;
type Extractor = *mut c_void;

/// The functions of ncnn's C interface that are used here.
struct Api {
    net_create: unsafe extern "C" fn() -> Net,
    net_destroy: unsafe extern "C" fn(Net),
    net_get_option: unsafe extern "C" fn(Net) -> Opt,
    option_set_use_vulkan_compute: unsafe extern "C" fn(Opt, c_int),
    option_get_use_vulkan_compute: unsafe extern "C" fn(Opt) -> c_int,
    option_get_num_threads: unsafe extern "C" fn(Opt) -> c_int,
    net_load_param_memory: unsafe extern "C" fn(Net, *const c_char) -> c_int,
    net_load_model_memory: unsafe extern "C" fn(Net, *const u8) -> usize,
    extractor_create: unsafe extern "C" fn(Net) -> Extractor,
    extractor_destroy: unsafe extern "C" fn(Extractor),
    extractor_input: unsafe extern "C" fn(Extractor, *const c_char, Mat) -> c_int,
    extractor_extract: unsafe extern "C" fn(Extractor, *const c_char, *mut Mat) -> c_int,
    mat_create_3d: unsafe extern "C" fn(c_int, c_int, c_int, *mut c_void) -> Mat,
    mat_destroy: unsafe extern "C" fn(Mat),
    mat_get_w: unsafe extern "C" fn(Mat) -> c_int,
    mat_get_h: unsafe extern "C" fn(Mat) -> c_int,
    mat_get_c: unsafe extern "C" fn(Mat) -> c_int,
    mat_get_elempack: unsafe extern "C" fn(Mat) -> c_int,
    mat_get_channel_data: unsafe extern "C" fn(Mat, c_int) -> *mut c_void,
    version: unsafe extern "C" fn() -> *const c_char,
    /// `ncnn::destroy_gpu_instance()`, of its C++ interface (the C one has none): closes what ncnn
    /// opened on the graphics card. Left to the end of the process, it crashes there.
    destroy_gpu_instance: Option<unsafe extern "C" fn()>,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::new("enhanceFailed", e)
}

/// What comes before each function's name in the library: nothing, but on a Mac, where the library
/// is put together by `scripts/fetch-engine.mjs` with names of its own for them.
#[cfg(target_os = "macos")]
macro_rules! named {
    ($name:literal) => {
        concat!("armarius_", $name, "\0").as_bytes()
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! named {
    ($name:literal) => {
        concat!($name, "\0").as_bytes()
    };
}

impl Api {
    /// SAFETY: `library` must be ncnn, whose C interface has these functions with these signatures.
    unsafe fn load(library: &Library) -> AppResult<Self> {
        macro_rules! get {
            ($name:literal) => {
                // SAFETY: as for this function
                *unsafe { library.get(named!($name)) }.map_err(|e| failed(format!("{}: {e}", $name)))?
            };
        }
        Ok(Api {
            net_create: get!("ncnn_net_create"),
            net_destroy: get!("ncnn_net_destroy"),
            net_get_option: get!("ncnn_net_get_option"),
            option_set_use_vulkan_compute: get!("ncnn_option_set_use_vulkan_compute"),
            option_get_use_vulkan_compute: get!("ncnn_option_get_use_vulkan_compute"),
            option_get_num_threads: get!("ncnn_option_get_num_threads"),
            net_load_param_memory: get!("ncnn_net_load_param_memory"),
            net_load_model_memory: get!("ncnn_net_load_model_memory"),
            extractor_create: get!("ncnn_extractor_create"),
            extractor_destroy: get!("ncnn_extractor_destroy"),
            extractor_input: get!("ncnn_extractor_input"),
            extractor_extract: get!("ncnn_extractor_extract"),
            mat_create_3d: get!("ncnn_mat_create_3d"),
            mat_destroy: get!("ncnn_mat_destroy"),
            mat_get_w: get!("ncnn_mat_get_w"),
            mat_get_h: get!("ncnn_mat_get_h"),
            mat_get_c: get!("ncnn_mat_get_c"),
            mat_get_elempack: get!("ncnn_mat_get_elempack"),
            mat_get_channel_data: get!("ncnn_mat_get_channel_data"),
            version: get!("ncnn_version"),
            destroy_gpu_instance: {
                let name: &[u8] = if cfg!(windows) { b"?destroy_gpu_instance@ncnn@@YAXXZ\0" } else { b"_ZN4ncnn20destroy_gpu_instanceEv\0" };
                // SAFETY: as for this function; the function takes nothing and returns nothing
                unsafe { library.get::<unsafe extern "C" fn()>(name) }.ok().map(|f| *f)
            },
        })
    }
}

/// Where the model runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    /// The graphics card if ncnn finds one it can use, else the processor.
    Auto,
    /// The processor only.
    Processor,
}

/// The model, loaded and ready.
pub struct Upscaler {
    api: Api,
    net: Net,
    /// The weights stay in memory as long as the model: ncnn reads them where they are, from an
    /// address that must be a multiple of four.
    _weights: Vec<u32>,
    gpu: bool,
}

impl Upscaler {
    pub fn new(library: &Path, device: Device) -> AppResult<Self> {
        // SAFETY: loading ncnn runs its initialisers, which only set up the library itself.
        let lib = unsafe { Library::new(library) }.map_err(|e| failed(format!("{}: {e}", library.display())))?;
        // Never unloaded: once ncnn has met the graphics card, unloading it and loading it again in
        // the same process makes the next model hang (ncnn 20261020 on Windows). Each load of
        // the same file only counts one more user of it.
        let lib: &'static Library = Box::leak(Box::new(lib));
        // SAFETY: the library is ncnn (found under its own name beside Armarius).
        let api = unsafe { Api::load(lib) }?;
        let mut weights = vec![0u32; WEIGHTS.len().div_ceil(4)];
        // SAFETY: `weights` holds at least WEIGHTS.len() bytes.
        unsafe { std::ptr::copy_nonoverlapping(WEIGHTS.as_ptr(), weights.as_mut_ptr().cast::<u8>(), WEIGHTS.len()) };
        let mut param = PARAM.to_vec();
        param.push(0);
        // SAFETY: calls into ncnn with the handles it gave and buffers that outlive the calls (the
        // weights outlive the net: they are dropped after it, in `Drop`).
        unsafe {
            let net = (api.net_create)();
            if net.is_null() {
                return Err(failed("ncnn_net_create"));
            }
            let opt = (api.net_get_option)(net);
            (api.option_set_use_vulkan_compute)(opt, c_int::from(device == Device::Auto));
            let read_param = (api.net_load_param_memory)(net, param.as_ptr().cast());
            let read_model = (api.net_load_model_memory)(net, weights.as_ptr().cast());
            if read_param != 0 || read_model != WEIGHTS.len() {
                (api.net_destroy)(net);
                return Err(failed(format!("the model did not load ({read_param}, {read_model} of {} bytes)", WEIGHTS.len())));
            }
            // without a graphics card it can use, ncnn has turned to the processor by itself
            let gpu = (api.option_get_use_vulkan_compute)(opt) != 0;
            Ok(Upscaler { api, net, _weights: weights, gpu })
        }
    }

    /// The graphics card is at work, not the processor.
    pub fn on_gpu(&self) -> bool {
        self.gpu
    }

    /// How many of the processor's cores ncnn works with.
    pub fn threads(&self) -> i32 {
        // SAFETY: the net's own option, read.
        unsafe { (self.api.option_get_num_threads)((self.api.net_get_option)(self.net)) }
    }

    pub fn version(&self) -> String {
        // SAFETY: ncnn_version gives a static string.
        unsafe { CStr::from_ptr((self.api.version)()) }.to_string_lossy().into_owned()
    }

    /// The image four times as wide and as high. `progress` is told how far it is, from 0 to 100.
    pub fn upscale(&self, image: &RgbImage, cancel: &AtomicBool, progress: &dyn Fn(f32)) -> AppResult<RgbImage> {
        let (w, h) = image.dimensions();
        let mut out = RgbImage::new(w * SCALE, h * SCALE);
        let tiles: Vec<(u32, u32)> = (0..h).step_by(TILE as usize).flat_map(|y| (0..w).step_by(TILE as usize).map(move |x| (x, y))).collect();
        for (done, &(x, y)) in tiles.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(AppError::new("cancelled", ""));
            }
            let (tw, th) = (TILE.min(w - x), TILE.min(h - y));
            // the piece with its margin, as far as the image goes
            let (x0, y0) = (x.saturating_sub(MARGIN), y.saturating_sub(MARGIN));
            let (x1, y1) = ((x + tw + MARGIN).min(w), (y + th + MARGIN).min(h));
            let big = self.run(image, (x0, y0, x1 - x0, y1 - y0))?;
            // only the piece itself is kept, without its margin
            let (ox, oy) = ((x - x0) * SCALE, (y - y0) * SCALE);
            for row in 0..th * SCALE {
                for col in 0..tw * SCALE {
                    out.put_pixel(x * SCALE + col, y * SCALE + row, *big.get_pixel(ox + col, oy + row));
                }
            }
            progress((done + 1) as f32 * 100.0 / tiles.len() as f32);
        }
        Ok(out)
    }

    /// One piece of the image through the model.
    fn run(&self, image: &RgbImage, (x0, y0, w, h): (u32, u32, u32, u32)) -> AppResult<RgbImage> {
        let api = &self.api;
        // SAFETY: the mats are made by ncnn with these sizes; each channel holds `w * h` floats
        // (one row after the other, a 3-D mat's rows being contiguous), and both mats are destroyed
        // on every path.
        unsafe {
            let input = (api.mat_create_3d)(w as c_int, h as c_int, 3, std::ptr::null_mut());
            if input.is_null() {
                return Err(failed("ncnn_mat_create_3d"));
            }
            for c in 0..3 {
                let plane = std::slice::from_raw_parts_mut((api.mat_get_channel_data)(input, c as c_int).cast::<f32>(), (w * h) as usize);
                for row in 0..h {
                    for col in 0..w {
                        plane[(row * w + col) as usize] = f32::from(image.get_pixel(x0 + col, y0 + row)[c]) / 255.0;
                    }
                }
            }
            let ex = (api.extractor_create)(self.net);
            let mut output: Mat = std::ptr::null_mut();
            let fed = (api.extractor_input)(ex, c"data".as_ptr(), input);
            let got = if fed == 0 { (api.extractor_extract)(ex, c"output".as_ptr(), &mut output) } else { fed };
            (api.extractor_destroy)(ex);
            (api.mat_destroy)(input);
            if got != 0 || output.is_null() {
                if !output.is_null() {
                    (api.mat_destroy)(output);
                }
                return Err(failed(format!("the model failed ({got})")));
            }
            let (ow, oh, oc, pack) = ((api.mat_get_w)(output), (api.mat_get_h)(output), (api.mat_get_c)(output), (api.mat_get_elempack)(output));
            let expected = ((w * SCALE) as c_int, (h * SCALE) as c_int, 3, 1);
            if (ow, oh, oc, pack) != expected {
                (api.mat_destroy)(output);
                return Err(failed(format!("the model made {ow} × {oh} × {oc} (pack {pack}) of {w} × {h}")));
            }
            let (ow, oh) = (ow as u32, oh as u32);
            let planes: Vec<&[f32]> = (0..3).map(|c| std::slice::from_raw_parts((api.mat_get_channel_data)(output, c).cast::<f32>(), (ow * oh) as usize)).collect();
            let big = RgbImage::from_fn(ow, oh, |col, row| {
                let at = (row * ow + col) as usize;
                image::Rgb([0, 1, 2].map(|c| (planes[c][at] * 255.0).round().clamp(0.0, 255.0) as u8))
            });
            (api.mat_destroy)(output);
            Ok(big)
        }
    }
}

impl Drop for Upscaler {
    fn drop(&mut self) {
        // SAFETY: the net was made by ncnn_net_create and is destroyed once, before the weights
        // it reads (the library stays); then what ncnn opened on the graphics card, which ncnn
        // opens again by itself should another model want the card.
        unsafe {
            (self.api.net_destroy)(self.net);
            if let (true, Some(destroy)) = (self.gpu, self.api.destroy_gpu_instance) {
                destroy();
            }
        }
    }
}

// ---------------------------------------------------------------- The separate process

/// The argument that makes Armarius enlarge one image and quit, instead of opening its window.
pub const WORKER: &str = "--enhance-worker";

/// `armarius --enhance-worker <library> <input> <output> <auto|cpu>` (the library "": the one
/// that ships with Armarius, `bundled`): writes the input image
/// four times as large to the output (a PNG file), telling how far it is on its error output as
/// `realesrgan-ncnn-vulkan` does ("12.50%"), and where it runs ("[gpu]" or "[cpu]"). None when
/// Armarius was not started for this; otherwise the exit code.
pub fn worker(args: &[OsString]) -> Option<i32> {
    if args.get(1).is_none_or(|a| a != WORKER) {
        return None;
    }
    let [_, _, library, input, output, device] = args else {
        eprintln!("usage: armarius {WORKER} <library> <input> <output> <auto|cpu>");
        return Some(2);
    };
    let device = if device == "cpu" { Device::Processor } else { Device::Auto };
    let outcome = (|| -> AppResult<()> {
        let image = crate::convert::bounds::cover_file(Path::new(input)).map_err(failed)?.to_rgb8();
        let library = if library.is_empty() { bundled().ok_or_else(|| failed(format!("no {LIBRARY} beside Armarius")))? } else { PathBuf::from(library) };
        let upscaler = Upscaler::new(&library, device)?;
        eprintln!("[{}] ncnn {}", if upscaler.on_gpu() { "gpu" } else { "cpu" }, upscaler.version());
        let big = upscaler.upscale(&image, &AtomicBool::new(false), &|p| eprintln!("{p:.2}%"))?;
        big.save_with_format(output, image::ImageFormat::Png).map_err(failed)?;
        Ok(())
    })();
    Some(match outcome {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_model_is_the_compact_one() {
        // its text says what it is: 16 layers of 64 channels, then four times as large
        let text = std::str::from_utf8(PARAM).unwrap();
        assert!(text.starts_with("7767517"));
        assert!(text.contains("PixelShuffle") && text.contains("0=4"));
        assert_eq!(text.matches("Convolution").count(), 18);
        assert_eq!(WEIGHTS.len(), 1_247_368);
    }

    #[test]
    fn the_worker_answers_only_its_own_argument() {
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(worker(&args(&["armarius"])), None);
        assert_eq!(worker(&args(&["armarius", "book.epub"])), None);
        assert_eq!(worker(&args(&["armarius", WORKER])), Some(2));
    }

    /// The model through the real library, on the graphics card and on the processor: both give
    /// the image four times as large, and nearly the same.
    /// `cargo test --lib ncnn_on_both -- --ignored --nocapture` (ARMARIUS_ENHANCE_COVER=<image>
    /// for a real cover)
    #[test]
    #[ignore = "needs the ncnn library in src-tauri/engine"]
    fn ncnn_on_both() {
        let library = bundled().expect("the ncnn library in src-tauri/engine (node scripts/fetch-engine.mjs)");
        let image = match std::env::var_os("ARMARIUS_ENHANCE_COVER") {
            Some(path) => image::open(path).unwrap().to_rgb8(),
            None => RgbImage::from_fn(300, 450, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, ((x * y) % 256) as u8])),
        };
        let mut results = Vec::new();
        for device in [Device::Auto, Device::Processor] {
            let upscaler = Upscaler::new(&library, device).unwrap();
            let started = std::time::Instant::now();
            let big = upscaler.upscale(&image, &AtomicBool::new(false), &|_| {}).unwrap();
            println!(
                "{device:?}: gpu {} (ncnn {}), {} × {} → {} × {} in {:.1} s",
                upscaler.on_gpu(),
                upscaler.version(),
                image.width(),
                image.height(),
                big.width(),
                big.height(),
                started.elapsed().as_secs_f32()
            );
            assert_eq!(big.dimensions(), (image.width() * SCALE, image.height() * SCALE));
            if device == Device::Processor {
                assert!(!upscaler.on_gpu());
            }
            results.push(big);
        }
        // the graphics card counts in half precision: a few levels apart at most, on average
        let diff: u64 = results[0].as_raw().iter().zip(results[1].as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum();
        let mean = diff as f64 / results[0].as_raw().len() as f64;
        println!("mean difference between the two: {mean:.3}");
        assert!(mean < 2.0);
        // stopped: nothing comes of it
        let upscaler = Upscaler::new(&library, Device::Auto).unwrap();
        assert_eq!(upscaler.upscale(&image, &AtomicBool::new(true), &|_| {}).unwrap_err().code, "cancelled");
    }
}

//! OCR for comic and scanned-PDF pages with OneOCR, the engine inside Windows
//! 11's Snipping Tool. It is native, fast and good at Japanese, including
//! vertical text, and needs nothing installed: Gromit copies `oneocr.dll`,
//! `oneocr.onemodel` and `onnxruntime.dll` from Snipping Tool's folder (or uses
//! owocr's copy in ~/.config/oneocr) and calls the DLL directly. The calls
//! follow the ones owocr makes through AuroraWright's oneocr wrapper.
//!
//! On other systems there is no engine, and comics use their `.mokuro` text.

use crate::comic::{TextLine, TextPage};
use anyhow::{anyhow, Context, Result};
use libloading::Library;
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};

const FILES: [&str; 3] = ["oneocr.dll", "oneocr.onemodel", "onnxruntime.dll"];
/// The key Snipping Tool's model is encrypted with (public; owocr uses it too).
const MODEL_KEY: &[u8] = b"kj)TGtrK>f]b[Piow.gU+nC@s\"\"\"\"\"\"4";
/// OneOCR refuses images outside these sizes.
const MIN_SIDE: u32 = 50;
const MAX_SIDE: u32 = 10_000;

type Handle = i64;

#[repr(C)]
struct Image {
    kind: i32,
    width: i32,
    height: i32,
    reserved: i32,
    step: i64,
    data: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Quad {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    x3: f32,
    y3: f32,
    x4: f32,
    y4: f32,
}

impl Quad {
    fn bbox(&self) -> [f32; 4] {
        crate::comic::bounding(&[[self.x1, self.y1], [self.x2, self.y2], [self.x3, self.y3], [self.x4, self.y4]])
    }
}

type FnCreate = unsafe extern "C" fn(*mut Handle) -> i64;
type FnSetDelayLoad = unsafe extern "C" fn(Handle, c_char) -> i64;
type FnCreatePipeline = unsafe extern "C" fn(*const c_char, *const c_char, Handle, *mut Handle) -> i64;
type FnSetMaxLines = unsafe extern "C" fn(Handle, i64) -> i64;
type FnRun = unsafe extern "C" fn(Handle, *const Image, Handle, *mut Handle) -> i64;
type FnCount = unsafe extern "C" fn(Handle, *mut i64) -> i64;
type FnItem = unsafe extern "C" fn(Handle, i64, *mut Handle) -> i64;
type FnContent = unsafe extern "C" fn(Handle, *mut *const c_char) -> i64;
type FnBox = unsafe extern "C" fn(Handle, *mut *const Quad) -> i64;
type FnRelease = unsafe extern "C" fn(Handle);

struct Api {
    run: FnRun,
    line_count: FnCount,
    line: FnItem,
    line_content: FnContent,
    line_box: FnBox,
    word_count: FnCount,
    word: FnItem,
    word_content: FnContent,
    word_box: FnBox,
    release_result: FnRelease,
    release_init: FnRelease,
    release_pipeline: FnRelease,
    release_process: FnRelease,
}

/// A loaded OneOCR pipeline. Not safe to use from two threads at once; keep it behind a mutex.
pub struct OneOcr {
    api: Api,
    init: Handle,
    pipeline: Handle,
    process: Handle,
    pub dir: PathBuf,
    _library: Library,
}

// The handles are only used under the owner's mutex.
unsafe impl Send for OneOcr {}

fn has_files(dir: &Path) -> bool {
    FILES.iter().all(|f| dir.join(f).is_file())
}

/// Snipping Tool's own folder, from its package's install location.
fn snipping_tool_dir() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let mut command = std::process::Command::new("powershell");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "(Get-AppxPackage Microsoft.ScreenSketch | Select-Object -First 1).InstallLocation",
    ]);
    hide_console(&mut command);
    let output = command.output().ok()?;
    let location = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if location.is_empty() {
        return None;
    }
    let dir = PathBuf::from(location).join("SnippingTool");
    has_files(&dir).then_some(dir)
}

/// Keeps a console window from flashing up when a Windows GUI app runs a command.
pub fn hide_console(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = command;
}

/// Finds OneOCR's files, copying them from Snipping Tool into `own` if needed.
pub fn locate(own: &Path) -> Result<PathBuf> {
    if !cfg!(windows) {
        return Err(anyhow!("OneOCR only runs on Windows"));
    }
    if has_files(own) {
        return Ok(own.to_path_buf());
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let owocr = PathBuf::from(home).join(".config").join("oneocr");
        if has_files(&owocr) {
            return Ok(owocr);
        }
    }
    let source = snipping_tool_dir().ok_or_else(|| {
        anyhow!("Snipping Tool's text recognition isn't installed. Update Snipping Tool from the Microsoft Store (Windows 10 1903 or later).")
    })?;
    std::fs::create_dir_all(own)?;
    for f in FILES {
        std::fs::copy(source.join(f), own.join(f)).with_context(|| format!("copying {f} from Snipping Tool"))?;
    }
    Ok(own.to_path_buf())
}

#[cfg(windows)]
unsafe fn load_library(path: &Path) -> Result<Library> {
    use libloading::os::windows::{Library as WindowsLibrary, LOAD_WITH_ALTERED_SEARCH_PATH};
    // Lets oneocr.dll find onnxruntime.dll beside it.
    Ok(unsafe { WindowsLibrary::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }?.into())
}

#[cfg(not(windows))]
unsafe fn load_library(path: &Path) -> Result<Library> {
    Ok(unsafe { Library::new(path) }?)
}

fn check(code: i64, what: &str) -> Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(anyhow!("OneOCR: {what} failed (error {code})"))
    }
}

impl OneOcr {
    pub fn load(dir: &Path) -> Result<Self> {
        unsafe {
            let library = load_library(&dir.join("oneocr.dll"))?;
            macro_rules! sym {
                ($name:literal) => {
                    *library
                        .get($name)
                        .with_context(|| format!("oneocr.dll has no {}", String::from_utf8_lossy($name)))?
                };
            }
            let create_init: FnCreate = sym!(b"CreateOcrInitOptions");
            let set_delay: FnSetDelayLoad = sym!(b"OcrInitOptionsSetUseModelDelayLoad");
            let create_pipeline: FnCreatePipeline = sym!(b"CreateOcrPipeline");
            let create_process: FnCreate = sym!(b"CreateOcrProcessOptions");
            let set_max_lines: FnSetMaxLines = sym!(b"OcrProcessOptionsSetMaxRecognitionLineCount");
            let api = Api {
                run: sym!(b"RunOcrPipeline"),
                line_count: sym!(b"GetOcrLineCount"),
                line: sym!(b"GetOcrLine"),
                line_content: sym!(b"GetOcrLineContent"),
                line_box: sym!(b"GetOcrLineBoundingBox"),
                word_count: sym!(b"GetOcrLineWordCount"),
                word: sym!(b"GetOcrWord"),
                word_content: sym!(b"GetOcrWordContent"),
                word_box: sym!(b"GetOcrWordBoundingBox"),
                release_result: sym!(b"ReleaseOcrResult"),
                release_init: sym!(b"ReleaseOcrInitOptions"),
                release_pipeline: sym!(b"ReleaseOcrPipeline"),
                release_process: sym!(b"ReleaseOcrProcessOptions"),
            };
            let mut init: Handle = 0;
            check(create_init(&mut init), "creating options")?;
            check(set_delay(init, 0), "setting up the model")?;
            let model = CString::new(dir.join("oneocr.onemodel").to_string_lossy().as_bytes())?;
            let key = CString::new(MODEL_KEY)?;
            let mut pipeline: Handle = 0;
            check(create_pipeline(model.as_ptr(), key.as_ptr(), init, &mut pipeline), "loading the model")?;
            let mut process: Handle = 0;
            check(create_process(&mut process), "creating process options")?;
            check(set_max_lines(process, 1000), "setting the line limit")?;
            Ok(Self {
                api,
                init,
                pipeline,
                process,
                dir: dir.to_path_buf(),
                _library: library,
            })
        }
    }

    /// Finds the text in an encoded image (JPEG, PNG or WebP).
    pub fn recognize(&self, encoded: &[u8]) -> Result<TextPage> {
        let mut image = image::load_from_memory(encoded).context("couldn't decode the page image")?;
        let (w, h) = (image.width(), image.height());
        // Scale big pages (double-page spreads) into OneOCR's limits; boxes are scaled back.
        let scale = if w.max(h) > MAX_SIDE { MAX_SIDE as f32 / w.max(h) as f32 } else { 1.0 };
        if scale < 1.0 {
            image = image.resize(
                (w as f32 * scale) as u32,
                (h as f32 * scale) as u32,
                image::imageops::FilterType::Triangle,
            );
        }
        if image.width() < MIN_SIDE || image.height() < MIN_SIDE {
            return Ok(TextPage { width: w, height: h, lines: Vec::new() });
        }
        let mut bgra = image.to_rgba8();
        for px in bgra.pixels_mut() {
            px.0.swap(0, 2);
        }
        let img = Image {
            kind: 3,
            width: bgra.width() as i32,
            height: bgra.height() as i32,
            reserved: 0,
            step: bgra.width() as i64 * 4,
            data: bgra.as_raw().as_ptr(),
        };
        let mut lines = Vec::new();
        unsafe {
            let mut result: Handle = 0;
            check((self.api.run)(self.pipeline, &img, self.process, &mut result), "reading the page")?;
            let mut count = 0i64;
            if (self.api.line_count)(result, &mut count) == 0 {
                for i in 0..count {
                    if let Some(line) = self.line(result, i, 1.0 / scale) {
                        lines.push(line);
                    }
                }
            }
            (self.api.release_result)(result);
        }
        group_blocks(&mut lines);
        Ok(TextPage { width: w, height: h, lines })
    }

    unsafe fn text(content: FnContent, handle: Handle) -> Option<String> {
        let mut ptr: *const c_char = std::ptr::null();
        if unsafe { content(handle, &mut ptr) } != 0 || ptr.is_null() {
            return None;
        }
        Some(unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned())
    }

    unsafe fn quad(get: FnBox, handle: Handle) -> Option<Quad> {
        let mut ptr: *const Quad = std::ptr::null();
        if unsafe { get(handle, &mut ptr) } != 0 || ptr.is_null() {
            return None;
        }
        Some(unsafe { *ptr })
    }

    unsafe fn line(&self, result: Handle, index: i64, scale: f32) -> Option<TextLine> {
        let mut handle: Handle = 0;
        if unsafe { (self.api.line)(result, index, &mut handle) } != 0 {
            return None;
        }
        let text = unsafe { Self::text(self.api.line_content, handle) }?;
        let bbox = scaled(unsafe { Self::quad(self.api.line_box, handle) }?.bbox(), scale);
        let vertical = bbox[3] > bbox[2] * 1.5 && text.chars().count() > 1;
        // Per-character boxes from the word boxes; a word of several characters is split evenly.
        let mut chars = Vec::new();
        let mut words = 0i64;
        if unsafe { (self.api.word_count)(handle, &mut words) } == 0 {
            for w in 0..words {
                let mut word: Handle = 0;
                if unsafe { (self.api.word)(handle, w, &mut word) } != 0 {
                    continue;
                }
                let (Some(t), Some(q)) =
                    (unsafe { Self::text(self.api.word_content, word) }, unsafe { Self::quad(self.api.word_box, word) })
                else {
                    continue;
                };
                let [x, y, bw, bh] = scaled(q.bbox(), scale);
                let n = t.chars().filter(|c| !c.is_whitespace()).count().max(1) as f32;
                for k in 0..t.chars().filter(|c| !c.is_whitespace()).count() {
                    let k = k as f32;
                    chars.push(if vertical {
                        [x, y + bh * k / n, bw, bh / n]
                    } else {
                        [x + bw * k / n, y, bw / n, bh]
                    });
                }
            }
        }
        // Keep the boxes only when they line up with the text's characters.
        if chars.len() != text.chars().filter(|c| !c.is_whitespace()).count() {
            chars.clear();
        }
        Some(TextLine {
            text: text.split_whitespace().collect::<Vec<_>>().join(if vertical { "" } else { " " }),
            vertical,
            bbox,
            chars,
            font_size: None,
            block: index as u32,
        })
    }
}

impl Drop for OneOcr {
    fn drop(&mut self) {
        unsafe {
            (self.api.release_process)(self.process);
            (self.api.release_pipeline)(self.pipeline);
            (self.api.release_init)(self.init);
        }
    }
}

fn scaled(b: [f32; 4], s: f32) -> [f32; 4] {
    [b[0] * s, b[1] * s, b[2] * s, b[3] * s]
}

/// Puts neighbouring vertical lines (columns of one speech bubble) in the same
/// block, so a sentence running across columns reads as one.
pub fn group_blocks(lines: &mut [TextLine]) {
    for i in 1..lines.len() {
        let (prev, cur) = (&lines[i - 1], &lines[i]);
        let same = prev.vertical && cur.vertical && {
            let [px, py, pw, ph] = prev.bbox;
            let [cx, cy, cw, ch] = cur.bbox;
            let gap = px - (cx + cw); // columns run right to left
            let overlap = (py + ph).min(cy + ch) - py.max(cy);
            gap > -pw * 0.5 && gap < pw.max(cw) * 1.5 && overlap > ph.min(ch) * 0.3
        };
        if same {
            lines[i].block = lines[i - 1].block;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: f32, y: f32, w: f32, h: f32) -> TextLine {
        TextLine { text: "あいう".into(), vertical: true, bbox: [x, y, w, h], chars: vec![], font_size: None, block: 0 }
    }

    #[test]
    fn groups_columns_of_a_bubble() {
        let mut lines = vec![line(500.0, 100.0, 40.0, 300.0), line(455.0, 100.0, 40.0, 250.0), line(100.0, 600.0, 40.0, 200.0)];
        for (i, l) in lines.iter_mut().enumerate() {
            l.block = i as u32;
        }
        group_blocks(&mut lines);
        assert_eq!(lines.iter().map(|l| l.block).collect::<Vec<_>>(), [0, 0, 2]);
    }

    #[test]
    fn has_no_engine_off_windows() {
        if !cfg!(windows) {
            assert!(locate(Path::new("/nonexistent")).is_err());
        }
    }
}

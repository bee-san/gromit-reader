//! Mokuro Bunko (https://mokuro.moe/catalog/): a catalog of manga already run
//! through mokuro. Gromit lists its series and volumes and downloads a volume
//! (its .cbz and .mokuro) into the data folder, where it reads like any other
//! comic with a .mokuro beside it. The site's own catalog page uses these
//! same endpoints: /catalog/api/library, /series and /manifest.
//!
//! The catalog (700 KB, a second or more to fetch) and each series are kept
//! on disk, so the catalog opens at once and is refreshed behind it; covers
//! are kept on disk too and served to the page through `book://`.

use anyhow::{anyhow, Context, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

pub const SITE: &str = "https://mokuro.moe";
const USER_AGENT: &str = concat!("GromitReader/", env!("CARGO_PKG_VERSION"), " (personal manga reader)");

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

/// One agent for the catalog's small requests, so they reuse connections.
fn api_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| agent(Duration::from_secs(30)))
}

fn get_json(path: &str) -> Result<Value> {
    let url = format!("{SITE}{path}");
    api_agent()
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| anyhow!("couldn't reach mokuro.moe: {e}"))?
        .body_mut()
        .with_config()
        .limit(32 * 1024 * 1024)
        .read_json()
        .context("mokuro.moe sent something unexpected")
}

fn query(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}

/// Every series: name, cover, volume count, characters, titles (native,
/// romaji, English) and community score and genres.
pub fn library() -> Result<Value> {
    let mut all = get_json("/catalog/api/library")?;
    Ok(all.get_mut("series").map(Value::take).unwrap_or(Value::Array(vec![])))
}

/// One series' volumes: name, cover, page count.
pub fn series(name: &str) -> Result<Value> {
    get_json(&format!("/catalog/api/series?name={}", query(name)))
}

// ---- the cache -------------------------------------------------------------

/// A short, file-safe name for a key (a series name, a cover path).
pub fn cache_key(key: &str) -> String {
    Sha256::digest(key.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Where the catalog itself is kept.
pub fn library_cache(dir: &Path) -> PathBuf {
    dir.join("library.json")
}

/// Where a series' volume list is kept.
pub fn series_cache(dir: &Path, name: &str) -> PathBuf {
    dir.join("series").join(format!("{}.json", cache_key(name)))
}

/// A response kept on disk, and when it was fetched (Unix ms).
pub fn read_cached(path: &Path) -> Option<(i64, Value)> {
    let mut saved: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let at = saved.get("fetchedAt")?.as_i64()?;
    Some((at, saved.get_mut("value")?.take()))
}

/// Keeps a response on disk (written whole, then renamed, so a crash can't leave half of one).
pub fn write_cached(path: &Path, at: i64, value: &Value) -> Result<()> {
    std::fs::create_dir_all(path.parent().expect("a file in a folder"))?;
    let part = path.with_extension("json.part");
    std::fs::write(&part, serde_json::to_vec(&json!({ "fetchedAt": at, "value": value }))?)?;
    std::fs::rename(&part, path)?;
    Ok(())
}

/// Covers are kept this long before being fetched again (they rarely change).
const COVER_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// At most this many covers download at once, however many the grid asks for.
const COVER_DOWNLOADS: usize = 6;

/// A catalog cover (a path from the catalog), from the cache in `dir` or
/// else from mokuro.moe, with its type.
pub fn cover(dir: &Path, path: &str) -> Result<(Vec<u8>, &'static str)> {
    let file = dir.join("covers").join(cache_key(path));
    let kept = std::fs::read(&file).ok();
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if let Some(bytes) = &kept {
        if age.is_some_and(|a| a < COVER_MAX_AGE) {
            return Ok((bytes.clone(), image_type(bytes)));
        }
    }
    match fetch_cover(path) {
        Ok(bytes) => {
            std::fs::create_dir_all(file.parent().expect("a file in a folder"))?;
            let part = file.with_extension("part");
            if std::fs::write(&part, &bytes).is_ok() {
                let _ = std::fs::rename(&part, &file);
            }
            let kind = image_type(&bytes);
            Ok((bytes, kind))
        }
        // Offline: an old cover is better than none.
        Err(e) => kept
            .map(|b| {
                let kind = image_type(&b);
                (b, kind)
            })
            .ok_or(e),
    }
}

fn fetch_cover(path: &str) -> Result<Vec<u8>> {
    static SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
    let (busy, freed) = &SLOTS;
    {
        let mut n = busy.lock().map_err(|_| anyhow!("busy"))?;
        while *n >= COVER_DOWNLOADS {
            n = freed.wait(n).map_err(|_| anyhow!("busy"))?;
        }
        *n += 1;
    }
    let url = format!("{SITE}/catalog/api/cover?path={}", query(path));
    let result = api_agent()
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| anyhow!("couldn't get the cover: {e}"))
        .and_then(|mut r| r.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().map_err(|e| anyhow!("couldn't get the cover: {e}")));
    if let Ok(mut n) = busy.lock() {
        *n -= 1;
    }
    freed.notify_one();
    result
}

/// An image's type, from its first bytes.
pub(crate) fn image_type(bytes: &[u8]) -> &'static str {
    match bytes {
        [0xFF, 0xD8, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'G', b'I', b'F', ..] => "image/gif",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => "image/avif",
        _ => "application/octet-stream",
    }
}

#[derive(Deserialize)]
struct FileRef {
    url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    archive: FileRef,
    #[serde(default)]
    ocr: Option<FileRef>,
}

/// Where a downloaded volume's .cbz lives (its .mokuro goes beside it).
pub fn volume_path(dir: &Path, series: &str, volume: &str) -> PathBuf {
    dir.join(safe_name(series)).join(format!("{}.cbz", safe_name(volume)))
}

/// A file or folder name Windows accepts.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']).chars().take(120).collect::<String>();
    if cleaned.is_empty() { "_".into() } else { cleaned }
}

/// Downloads a volume's .cbz and .mokuro to `target` (a .cbz path).
/// `progress(done, total)` follows the bytes.
pub fn download_volume(series: &str, volume: &str, target: &Path, progress: impl Fn(u64, u64)) -> Result<()> {
    let manifest: Manifest = serde_json::from_value(get_json(&format!(
        "/catalog/api/manifest?series={}&volume={}",
        query(series),
        query(volume)
    ))?)
    .context("mokuro.moe's manifest for this volume is unexpected")?;
    let ocr = manifest.ocr.as_ref().ok_or_else(|| anyhow!("this volume has no mokuro text yet"))?;
    let total = manifest.archive.size + ocr.size;
    std::fs::create_dir_all(target.parent().expect("a file in a folder"))?;
    fetch(ocr, &target.with_extension("mokuro"), &|n| progress(n, total))?;
    fetch(&manifest.archive, target, &|n| progress(ocr.size + n, total))?;
    progress(total, total);
    Ok(())
}

/// Downloads one file to `target` (via a .part file), checking its size and
/// SHA-256 when the manifest gives them. A complete file already there is kept.
fn fetch(file: &FileRef, target: &Path, progress: &dyn Fn(u64)) -> Result<()> {
    if file.size > 0 && std::fs::metadata(target).is_ok_and(|m| m.len() == file.size) && file.sha256.is_none() {
        return Ok(());
    }
    let url = if file.url.starts_with("http") { file.url.clone() } else { format!("{SITE}{}", file.url) };
    let mut response = agent(Duration::from_secs(60 * 60))
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| anyhow!("couldn't download {url}: {e}"))?;
    let mut reader = response.body_mut().with_config().limit(4 * 1024 * 1024 * 1024).reader();
    let part = target.with_extension(format!("{}.part", target.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut got = 0u64;
    loop {
        let n = reader.read(&mut buffer).with_context(|| format!("downloading {url}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        out.write_all(&buffer[..n])?;
        got += n as u64;
        progress(got);
    }
    out.flush()?;
    drop(out);
    let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    let wrong_size = file.size > 0 && got != file.size;
    let wrong_hash = file.sha256.as_deref().is_some_and(|sha| !sha.eq_ignore_ascii_case(&hash));
    if wrong_size || wrong_hash {
        let _ = std::fs::remove_file(&part);
        return Err(anyhow!("the download of {url} came out wrong ({got} bytes); try again"));
    }
    std::fs::rename(&part, target)?;
    Ok(())
}

/// The volumes being added, and whether a downloader thread is working
/// through them (only ever one, which leaves when nothing is queued).
#[derive(Default)]
pub struct Queue {
    pub jobs: Vec<Job>,
    pub worker: bool,
}

/// One volume being added from the catalog.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub series: String,
    pub volume: String,
    /// The title it gets in the library.
    pub title: String,
    /// queued, downloading, downloaded (files here, not yet in the library), done or failed.
    pub state: String,
    pub done: u64,
    pub total: u64,
    pub error: Option<String>,
    pub book_id: Option<String>,
    /// Smart downloads queued it (smart.rs); volumes you add go first.
    pub smart: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_on_windows() {
        assert_eq!(safe_name("#Zombie Sagashitemasu"), "#Zombie Sagashitemasu");
        assert_eq!(safe_name("Re:Zero / 01?"), "Re_Zero _ 01_");
        assert_eq!(safe_name("trailing. . "), "trailing");
        assert_eq!(safe_name(""), "_");
        assert_eq!(
            volume_path(Path::new("/d"), "a/b", "v:1"),
            PathBuf::from("/d").join("a_b").join("v_1.cbz")
        );
    }

    #[test]
    fn keeps_responses_on_disk() {
        let dir = std::env::temp_dir().join(format!("gromit-moe-cache-{}", std::process::id()));
        let file = series_cache(&dir, "Re:Zero / 01?");
        assert!(read_cached(&file).is_none());
        let value = json!({ "name": "Re:Zero / 01?", "volumes": [{ "name": "v1" }] });
        write_cached(&file, 1_700_000_000_000, &value).unwrap();
        assert_eq!(read_cached(&file), Some((1_700_000_000_000, value)));
        // Different names never share a file, even when safe_name would merge them.
        assert_ne!(series_cache(&dir, "a/b"), series_cache(&dir, "a_b"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tells_image_types() {
        assert_eq!(image_type(b"RIFF\x10\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        assert_eq!(image_type(b"\x89PNG\r\n"), "image/png");
        assert_eq!(image_type(b"<html>"), "application/octet-stream");
    }
}

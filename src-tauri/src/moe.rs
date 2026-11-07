//! Mokuro Bunko (https://mokuro.moe/catalog/): a catalog of manga already run
//! through mokuro. Gromit lists its series and volumes and downloads a volume
//! (its .cbz and .mokuro) into the data folder, where it reads like any other
//! comic with a .mokuro beside it. The site's own catalog page uses these
//! same endpoints: /catalog/api/library, /series and /manifest.

use anyhow::{anyhow, Context, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SITE: &str = "https://mokuro.moe";
const USER_AGENT: &str = concat!("GromitReader/", env!("CARGO_PKG_VERSION"), " (personal manga reader)");

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(timeout)).build().into()
}

fn get_json(path: &str) -> Result<Value> {
    let url = format!("{SITE}{path}");
    agent(Duration::from_secs(30))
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
}

//! Reads what Gromit Reader needs from an EPUB: metadata, the reading order
//! (spine), the cover, and any file inside the book.

use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub type Archive = zip::ZipArchive<BufReader<File>>;

const DC: &str = "http://purl.org/dc/elements/1.1/";

pub struct EpubInfo {
    pub title: String,
    pub author: String,
    pub language: String,
    pub vertical: bool,
    pub cover: Option<String>,
    pub spine: Vec<String>,
}

pub fn open(path: &Path) -> Result<Archive> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    zip::ZipArchive::new(BufReader::new(file)).context("this file is not an EPUB (not a zip archive)")
}

pub fn read_bytes(archive: &mut Archive, name: &str) -> Result<Vec<u8>> {
    let mut entry = archive
        .by_name(name)
        .with_context(|| format!("{name} is not in the book"))?;
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn read_text(archive: &mut Archive, name: &str) -> Result<String> {
    let bytes = read_bytes(archive, name)?;
    Ok(String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .to_string())
}

fn parse_xml(text: &str) -> Result<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(text, options).context("the book's package file is not valid XML")
}

/// Resolves an href found in a file inside the book against that file's
/// folder, the way a browser would, and returns the path inside the zip.
pub fn resolve(base_dir: &str, href: &str) -> String {
    let href = href.split('#').next().unwrap_or("");
    let decoded = percent_encoding::percent_decode_str(href).decode_utf8_lossy();
    let mut parts: Vec<&str> = if decoded.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for segment in decoded.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

struct Item {
    href: String,
    media_type: String,
    properties: String,
}

pub fn parse(path: &Path) -> Result<EpubInfo> {
    let mut archive = open(path)?;

    let container_text = read_text(&mut archive, "META-INF/container.xml")?;
    let container = parse_xml(&container_text)?;
    let opf_path = container
        .descendants()
        .find(|n| n.tag_name().name() == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .ok_or_else(|| anyhow!("container.xml does not point to the book's package file"))?
        .to_string();
    let opf_dir = opf_path
        .rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default();

    let opf_text = read_text(&mut archive, &opf_path)?;
    let opf = parse_xml(&opf_text)?;

    let dc = |name: &str| -> Option<String> {
        opf.descendants()
            .find(|n| n.tag_name().name() == name && n.tag_name().namespace() == Some(DC))
            .and_then(|n| n.text())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
    };
    let title = dc("title").unwrap_or_else(|| {
        path.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    });
    let author = dc("creator").unwrap_or_default();
    let mut language = dc("language").unwrap_or_default();

    let mut items: HashMap<String, Item> = HashMap::new();
    for n in opf.descendants().filter(|n| n.tag_name().name() == "item") {
        if let (Some(id), Some(href)) = (n.attribute("id"), n.attribute("href")) {
            items.insert(
                id.to_string(),
                Item {
                    href: resolve(&opf_dir, href),
                    media_type: n.attribute("media-type").unwrap_or("").to_string(),
                    properties: n.attribute("properties").unwrap_or("").to_string(),
                },
            );
        }
    }

    let spine_node = opf.descendants().find(|n| n.tag_name().name() == "spine");
    let direction = spine_node
        .and_then(|n| n.attribute("page-progression-direction"))
        .unwrap_or("")
        .to_string();
    let spine: Vec<String> = spine_node
        .map(|spine| {
            spine
                .children()
                .filter(|n| n.tag_name().name() == "itemref")
                .filter_map(|n| n.attribute("idref"))
                .filter_map(|id| items.get(id))
                .filter(|item| {
                    let href = item.href.to_ascii_lowercase();
                    item.media_type.contains("html") || href.ends_with("html") || href.ends_with(".htm")
                })
                .map(|item| item.href.clone())
                .collect()
        })
        .unwrap_or_default();
    if spine.is_empty() {
        return Err(anyhow!("the book has no readable pages"));
    }

    let cover = items
        .values()
        .find(|i| i.properties.split_whitespace().any(|p| p == "cover-image"))
        .map(|i| i.href.clone())
        .or_else(|| {
            let id = opf
                .descendants()
                .find(|n| n.tag_name().name() == "meta" && n.attribute("name") == Some("cover"))
                .and_then(|n| n.attribute("content"))?;
            items.get(id).map(|i| i.href.clone())
        })
        .or_else(|| {
            items
                .iter()
                .find(|(id, i)| {
                    i.media_type.starts_with("image/")
                        && (id.to_lowercase().contains("cover") || i.href.to_lowercase().contains("cover"))
                })
                .map(|(_, i)| i.href.clone())
        });

    // Trust the book's own language tag; when it has none, guess from the text.
    if language.is_empty() || language.eq_ignore_ascii_case("und") {
        language = guess_language(&mut archive, &spine);
    }
    let lang = language.to_ascii_lowercase();
    let japanese = lang.starts_with("ja");
    let chinese = lang.starts_with("zh");
    // Japanese books are vertical unless they say they read left to right;
    // Chinese books only when they read right to left (traditional layout).
    let vertical = match direction.as_str() {
        "ltr" => false,
        "rtl" => japanese || chinese,
        _ => japanese,
    };

    Ok(EpubInfo {
        title,
        author,
        language,
        vertical,
        cover,
        spine,
    })
}

/// Guesses the language from the first chapters' text: kana means Japanese.
fn guess_language(archive: &mut Archive, spine: &[String]) -> String {
    let (mut kana, mut han, mut hangul, mut latin) = (0usize, 0usize, 0usize, 0usize);
    for href in spine.iter().take(4) {
        let Ok(text) = read_text(archive, href) else { continue };
        let mut in_tag = false;
        for c in text.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if in_tag => {}
                '\u{3040}'..='\u{30ff}' => kana += 1,
                '\u{4e00}'..='\u{9fff}' => han += 1,
                '\u{ac00}'..='\u{d7af}' => hangul += 1,
                'a'..='z' | 'A'..='Z' => latin += 1,
                _ => {}
            }
        }
    }
    let guess = if kana >= 20 {
        "ja"
    } else if han >= 50 && han > latin {
        "zh"
    } else if hangul >= 50 {
        "ko"
    } else {
        "en"
    };
    guess.to_string()
}

/// KOReader's "partial MD5" of a file: the document ID that KOReader sync
/// (and so Matcha / CrossPoint sync) uses to match the same book on every device.
pub fn partial_md5(path: &Path) -> Result<String> {
    use md5::{Digest, Md5};
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let len = file.metadata()?.len();
    let mut hasher = Md5::new();
    let mut buf = vec![0u8; 1024];
    // KOReader samples 1 KiB at 1024 << (2 * i) for i = -1..=10; for i = -1
    // LuaJIT's shift wraps to 0, so the first sample is at the start of the file.
    for i in -1i32..=10 {
        let offset: u64 = if i < 0 { 0 } else { 1024u64 << (2 * i as u64) };
        if offset >= len {
            break;
        }
        file.seek(SeekFrom::Start(offset))?;
        let n = read_full(&mut file, &mut buf)?;
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn read_full(reader: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let n = reader.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}

pub fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "xhtml" | "xht" => "application/xhtml+xml",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "xml" | "opf" | "ncx" => "application/xml",
        "mp3" => "audio/mpeg",
        "m4a" | "mp4" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::resolve;

    #[test]
    fn resolves_relative_hrefs() {
        assert_eq!(resolve("OEBPS/text", "../images/a%20b.png"), "OEBPS/images/a b.png");
        assert_eq!(resolve("OEBPS", "text/ch1.xhtml#p3"), "OEBPS/text/ch1.xhtml");
        assert_eq!(resolve("", "ch1.xhtml"), "ch1.xhtml");
    }
}

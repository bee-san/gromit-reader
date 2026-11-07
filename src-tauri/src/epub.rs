//! Reads what Gromit Reader needs from an EPUB: metadata, the reading order
//! (spine), the cover, and any file inside the book.

use anyhow::{anyhow, Context, Result};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub type Archive = zip::ZipArchive<BufReader<File>>;

const DC: &str = "http://purl.org/dc/elements/1.1/";
const OPS: &str = "http://www.idpf.org/2007/ops";

pub struct EpubInfo {
    pub title: String,
    pub author: String,
    pub language: String,
    pub vertical: bool,
    pub cover: Option<String>,
    pub spine: Vec<String>,
    /// Each spine item's unpacked size in bytes, for weighting progress.
    pub spine_sizes: Vec<u64>,
    pub toc: Vec<TocEntry>,
}

/// One table-of-contents entry that points into the reading order.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TocEntry {
    pub title: String,
    /// Index into the spine.
    pub chapter: usize,
    /// 0 for top-level entries.
    pub depth: usize,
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

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

/// The text inside an element, with runs of whitespace collapsed.
fn text_of(node: roxmltree::Node<'_, '_>) -> String {
    let mut out = String::new();
    for t in node.descendants().filter(|n| n.is_text()) {
        if t.ancestors().any(|a| matches!(a.tag_name().name(), "rt" | "rp")) {
            continue;
        }
        out.push_str(t.text().unwrap_or(""));
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The EPUB 3 navigation document's table of contents, as (title, href in the book, depth).
fn nav_toc(text: &str, nav_path: &str) -> Option<Vec<(String, String, usize)>> {
    let doc = parse_xml(text).ok()?;
    let navs: Vec<_> = doc.descendants().filter(|n| n.tag_name().name() == "nav").collect();
    let nav = navs
        .iter()
        .find(|n| n.attribute((OPS, "type")).is_some_and(|t| t.split_whitespace().any(|t| t == "toc")))
        .or_else(|| navs.first())?;
    let mut out = Vec::new();
    for a in nav.descendants().filter(|n| n.tag_name().name() == "a") {
        let Some(href) = a.attribute("href") else { continue };
        let depth = a.ancestors().filter(|n| n.tag_name().name() == "ol").count().saturating_sub(1);
        out.push((text_of(a), resolve(dir_of(nav_path), href), depth));
    }
    Some(out)
}

/// The EPUB 2 NCX table of contents, as (title, href in the book, depth).
fn ncx_toc(text: &str, ncx_path: &str) -> Option<Vec<(String, String, usize)>> {
    let doc = parse_xml(text).ok()?;
    let mut out = Vec::new();
    for point in doc.descendants().filter(|n| n.tag_name().name() == "navPoint") {
        let title = point
            .children()
            .find(|n| n.tag_name().name() == "navLabel")
            .map(text_of)
            .unwrap_or_default();
        let Some(src) = point
            .children()
            .find(|n| n.tag_name().name() == "content")
            .and_then(|n| n.attribute("src"))
        else {
            continue;
        };
        let depth = point.ancestors().filter(|n| n.tag_name().name() == "navPoint").count() - 1;
        out.push((title, resolve(dir_of(ncx_path), src), depth));
    }
    Some(out)
}

/// Keeps the entries that point at a spine item, in reading order.
fn toc_for_spine(entries: Vec<(String, String, usize)>, spine: &[String]) -> Vec<TocEntry> {
    entries
        .into_iter()
        .filter(|(title, _, _)| !title.is_empty())
        .filter_map(|(title, href, depth)| {
            let chapter = spine.iter().position(|s| *s == href)?;
            Some(TocEntry { title, chapter, depth })
        })
        .collect()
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
    let ncx_id = spine_node.and_then(|n| n.attribute("toc")).map(str::to_string);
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

    let spine_sizes = spine
        .iter()
        .map(|href| archive.by_name(href).map(|e| e.size()).unwrap_or(0))
        .collect();

    // The table of contents: EPUB 3's navigation document, else EPUB 2's NCX.
    let nav = items
        .values()
        .find(|i| i.properties.split_whitespace().any(|p| p == "nav"))
        .map(|i| i.href.clone());
    let ncx = ncx_id
        .and_then(|id| items.get(&id))
        .or_else(|| items.values().find(|i| i.media_type == "application/x-dtbncx+xml"))
        .map(|i| i.href.clone());
    let mut toc = Vec::new();
    if let Some(nav) = nav {
        if let Ok(text) = read_text(&mut archive, &nav) {
            toc = toc_for_spine(nav_toc(&text, &nav).unwrap_or_default(), &spine);
        }
    }
    if toc.is_empty() {
        if let Some(ncx) = ncx {
            if let Ok(text) = read_text(&mut archive, &ncx) {
                toc = toc_for_spine(ncx_toc(&text, &ncx).unwrap_or_default(), &spine);
            }
        }
    }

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
        spine_sizes,
        toc,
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

/// A picture in the book and the spine item that first shows it.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BookImage {
    pub path: String,
    pub chapter: usize,
}

/// Attribute values that point at pictures (src, href, xlink:href) in a page's markup.
fn picture_refs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["src=", "href="] {
        let mut rest = text;
        while let Some(at) = rest.find(attr) {
            rest = &rest[at + attr.len()..];
            let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
            let body = &rest[1..];
            let Some(end) = body.find(quote) else { break };
            let value = &body[..end];
            let lower = value.to_ascii_lowercase();
            if [".jpg", ".jpeg", ".png", ".webp", ".avif"].iter().any(|e| lower.split(['#', '?']).next().unwrap_or("").ends_with(e)) {
                out.push(value.to_string());
            }
        }
    }
    out
}

/// The book's pictures in reading order, each with the spine item that first
/// shows it: VN mode's backgrounds, which follow the story without spoiling it.
/// Small files (gaiji, ornaments) and the back matter's pictures (adverts,
/// colophon) are left out.
pub fn images(path: &Path) -> Result<Vec<BookImage>> {
    let info = parse(path)?;
    let mut archive = open(path)?;
    let mut sizes = HashMap::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if let Ok(name) = entry.name() {
            sizes.insert(name.into_owned(), entry.size());
        }
    }
    let back_matter = if info.spine.len() > 6 { info.spine.len() - (info.spine.len() * 15).div_ceil(100) } else { info.spine.len() };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (chapter, href) in info.spine.iter().enumerate().take(back_matter) {
        let Ok(text) = read_text(&mut archive, href) else { continue };
        let dir = href.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        for r in picture_refs(&text) {
            let resolved = resolve(dir, &r);
            if sizes.get(&resolved).copied().unwrap_or(0) >= 40_000 && seen.insert(resolved.clone()) {
                out.push(BookImage { path: resolved, chapter });
            }
        }
    }
    Ok(out)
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
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "aac" => "audio/aac",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a real book: GROMIT_TEST_EPUB=/path/to/book.epub cargo test -- --ignored --nocapture
    #[test]
    #[ignore]
    fn parses_a_real_book() {
        let path = std::env::var("GROMIT_TEST_EPUB").expect("set GROMIT_TEST_EPUB");
        let info = parse(Path::new(&path)).unwrap();
        println!("{} / {} / {} / vertical {}", info.title, info.author, info.language, info.vertical);
        println!("cover {:?}; {} spine items, {} bytes", info.cover, info.spine.len(), info.spine_sizes.iter().sum::<u64>());
        for e in &info.toc {
            println!("{}{} → {} ({})", "  ".repeat(e.depth), e.title, e.chapter, info.spine[e.chapter]);
        }
        let id = partial_md5(Path::new(&path)).unwrap();
        println!("partial md5 {id}");
        // The shape open_book returns, for the browser preview harness.
        let opened = serde_json::json!({
            "book": {
                "id": id, "path": path, "title": info.title, "author": info.author,
                "language": info.language, "vertical": info.vertical, "cover": info.cover,
                "spineLen": info.spine.len(), "addedAt": 0, "lastOpenedAt": null,
                "chapter": 0, "chapterChar": null, "chapterProgress": 0.0, "progress": 0.0
            },
            "spine": info.spine, "spineSizes": info.spine_sizes, "toc": info.toc, "charsPerHour": null
        });
        println!("BOOK_JSON {opened}");
    }

    #[test]
    fn finds_picture_references() {
        let page = r#"<p><img src="../images/p1.jpg" alt=""/></p><svg><image xlink:href="../images/p2.jpeg"/></svg>
            <a href="ch2.xhtml">next</a><img src='gaiji.png?x'/>"#;
        assert_eq!(picture_refs(page), ["../images/p1.jpg", "gaiji.png?x", "../images/p2.jpeg"]);
    }

    #[test]
    fn reads_tables_of_contents() {
        let spine = vec!["OEBPS/text/cover.xhtml".to_string(), "OEBPS/text/ch1.xhtml".into(), "OEBPS/text/ch2.xhtml".into()];
        let nav = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>
<nav epub:type="landmarks"><ol><li><a href="text/cover.xhtml">Cover</a></li></ol></nav>
<nav epub:type="toc"><ol>
  <li><a href="text/ch1.xhtml">第一章　<ruby>猫<rt>ねこ</rt></ruby></a>
    <ol><li><a href="text/ch1.xhtml#s2">一の二</a></li></ol></li>
  <li><a href="text/ch2.xhtml#top">第二章</a></li>
  <li><a href="text/missing.xhtml">Not in the spine</a></li>
</ol></nav></body></html>"#;
        let toc = toc_for_spine(nav_toc(nav, "OEBPS/nav.xhtml").unwrap(), &spine);
        assert_eq!(
            toc,
            vec![
                TocEntry { title: "第一章 猫".into(), chapter: 1, depth: 0 },
                TocEntry { title: "一の二".into(), chapter: 1, depth: 1 },
                TocEntry { title: "第二章".into(), chapter: 2, depth: 0 },
            ]
        );

        let ncx = r#"<?xml version="1.0"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1"><navMap>
  <navPoint id="a"><navLabel><text>表紙</text></navLabel><content src="text/cover.xhtml"/>
    <navPoint id="b"><navLabel><text> 第一章 </text></navLabel><content src="text/ch1.xhtml"/></navPoint>
  </navPoint>
</navMap></ncx>"#;
        let toc = toc_for_spine(ncx_toc(ncx, "OEBPS/toc.ncx").unwrap(), &spine);
        assert_eq!(
            toc,
            vec![
                TocEntry { title: "表紙".into(), chapter: 0, depth: 0 },
                TocEntry { title: "第一章".into(), chapter: 1, depth: 1 },
            ]
        );
    }

    #[test]
    fn resolves_relative_hrefs() {
        assert_eq!(resolve("OEBPS/text", "../images/a%20b.png"), "OEBPS/images/a b.png");
        assert_eq!(resolve("OEBPS", "text/ch1.xhtml#p3"), "OEBPS/text/ch1.xhtml");
        assert_eq!(resolve("", "ch1.xhtml"), "ch1.xhtml");
    }
}

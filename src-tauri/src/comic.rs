//! Comics and manga: a CBZ (or plain ZIP) of page images, with the text found
//! on each page. A `.mokuro` file next to the archive (from mokuro's OCR) is
//! used when there is one; otherwise pages go through OCR (ocr.rs).

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

pub type Archive = zip::ZipArchive<BufReader<File>>;

const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "avif", "gif", "bmp"];

pub fn is_image(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !lower.starts_with("__macosx/")
        && !lower.rsplit('/').next().unwrap_or("").starts_with('.')
        && IMAGE_EXTENSIONS.iter().any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// Orders file names the way people number pages: "2.jpg" before "10.jpg".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let da = a.iter().take_while(|c| c.is_ascii_digit()).count();
                let db = b.iter().take_while(|c| c.is_ascii_digit()).count();
                let (na, nb) = (&a[..da], &b[..db]);
                let na_trim = trim_zeros(na);
                let nb_trim = trim_zeros(nb);
                let order = na_trim.len().cmp(&nb_trim.len()).then_with(|| na_trim.cmp(nb_trim));
                if order != Ordering::Equal {
                    return order;
                }
                a = &a[da..];
                b = &b[db..];
            }
            (Some(x), Some(y)) => {
                let order = x.to_ascii_lowercase().cmp(&y.to_ascii_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a = &a[1..];
                b = &b[1..];
            }
        }
    }
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let start = digits.iter().position(|&c| c != b'0').unwrap_or(digits.len().saturating_sub(1));
    &digits[start..]
}

pub fn open(path: &Path) -> Result<Archive> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    zip::ZipArchive::new(BufReader::new(file)).context("this file is not a CBZ or ZIP of pages")
}

fn names(archive: &Archive) -> Vec<String> {
    archive.file_names().filter_map(|n| n.ok()).map(|n| n.into_owned()).collect()
}

/// The page images in reading order.
pub fn pages(archive: &Archive) -> Vec<String> {
    let mut names: Vec<String> = names(archive).into_iter().filter(|n| is_image(n)).collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    names
}

pub struct ComicInfo {
    pub title: String,
    pub pages: Vec<String>,
}

/// Reads a comic archive's pages and its title (ComicInfo.xml, else the file name).
pub fn parse(path: &Path) -> Result<ComicInfo> {
    let mut archive = open(path)?;
    let pages = pages(&archive);
    if pages.is_empty() {
        return Err(anyhow!("there are no page images in this archive"));
    }
    let mut title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Untitled".into());
    let info_name = names(&archive).into_iter().find(|n| n.eq_ignore_ascii_case("ComicInfo.xml"));
    if let Some(name) = info_name {
        let mut text = String::new();
        if archive.by_name(&name)?.read_to_string(&mut text).is_ok() {
            if let Ok(doc) = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')) {
                let field = |tag: &str| {
                    doc.descendants()
                        .find(|n| n.tag_name().name() == tag)
                        .and_then(|n| n.text())
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                };
                match (field("Series"), field("Number"), field("Title")) {
                    (Some(series), Some(number), _) => title = format!("{series} {number}"),
                    (_, _, Some(t)) => title = t,
                    (Some(series), None, None) => title = series,
                    _ => {}
                }
            }
        }
    }
    Ok(ComicInfo { title, pages })
}

/// Text found on a page, in page-image pixels. This is what the manga reader
/// draws as its invisible, selectable text layer.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextPage {
    pub width: u32,
    pub height: u32,
    pub lines: Vec<TextLine>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextLine {
    pub text: String,
    pub vertical: bool,
    /// x, y, width, height.
    pub bbox: [f32; 4],
    /// Each character's box, when known (PP-OCR's, from where each character falls along the line).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chars: Vec<[f32; 4]>,
    /// Font size in pixels, when known (mokuro).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    /// Lines in the same speech bubble share a block number, so a sentence can run across them.
    pub block: u32,
}

#[derive(Deserialize)]
struct MokuroVolume {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    volume: Option<String>,
    pages: Vec<MokuroPage>,
}

#[derive(Deserialize)]
struct MokuroPage {
    img_width: u32,
    img_height: u32,
    /// The page's image, relative to the .mokuro file's folder.
    #[serde(default)]
    img_path: Option<String>,
    #[serde(default)]
    blocks: Vec<MokuroBlock>,
}

#[derive(Deserialize)]
struct MokuroBlock {
    #[serde(default)]
    vertical: bool,
    #[serde(default)]
    font_size: Option<f32>,
    lines: Vec<String>,
    #[serde(default)]
    lines_coords: Vec<Vec<[f32; 2]>>,
    #[serde(rename = "box")]
    bbox: [f32; 4],
}

/// The `.mokuro` file that belongs to a comic: same folder, same name (or the comic is one).
pub fn mokuro_path(archive: &Path) -> Option<PathBuf> {
    if is_mokuro(archive) {
        return Some(archive.to_path_buf());
    }
    let path = archive.with_extension("mokuro");
    path.is_file().then_some(path)
}

/// Mokuro's own output: a `.mokuro` file beside a folder of page images.
pub fn is_mokuro(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mokuro"))
}

/// A `.mokuro` volume's title ("title volume") and its pages' image paths, in order.
pub fn parse_mokuro_volume(path: &Path) -> Result<ComicInfo> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let volume: MokuroVolume = serde_json::from_str(&text).context("this .mokuro file isn't valid")?;
    let pages: Vec<String> = volume.pages.iter().filter_map(|p| p.img_path.clone()).collect();
    if pages.is_empty() || pages.len() != volume.pages.len() {
        return Err(anyhow!("this .mokuro file doesn't name its page images"));
    }
    let dir = path.parent().unwrap_or(Path::new("."));
    if !dir.join(&pages[0]).is_file() {
        return Err(anyhow!("the pages of this .mokuro file aren't beside it (looked for {})", dir.join(&pages[0]).display()));
    }
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let title = match (volume.title.filter(|t| !t.is_empty()), volume.volume.filter(|v| !v.is_empty())) {
        // mokuro's volume name often repeats the title already.
        (Some(t), Some(v)) if v.starts_with(&t) => v,
        (Some(t), Some(v)) => format!("{t} {v}"),
        (Some(t), _) => t,
        (None, Some(v)) => v,
        (None, None) => stem,
    };
    Ok(ComicInfo { title, pages })
}

/// One page image of a `.mokuro` volume. Only the images it names can be read,
/// and only from its own folder.
pub fn mokuro_page(path: &Path, name: &str) -> Result<Vec<u8>> {
    let info = parse_mokuro_volume(path)?;
    if !info.pages.iter().any(|p| p == name) {
        return Err(anyhow!("{name} isn't a page of this volume"));
    }
    // Joined before canonicalizing: on Windows a canonical path is a \\?\ path, in which
    // the "/" of mokuro's img_path isn't a separator.
    let dir = path.parent().unwrap_or(Path::new("."));
    let file = dir.join(name).canonicalize().with_context(|| format!("finding {name}"))?;
    if !file.starts_with(dir.canonicalize()?) {
        return Err(anyhow!("{name} is outside the volume's folder"));
    }
    Ok(std::fs::read(file)?)
}

/// A comic's pages in reading order: an archive's images, or those a `.mokuro` volume names.
pub fn page_names(path: &Path) -> Result<Vec<String>> {
    if is_mokuro(path) {
        return Ok(parse_mokuro_volume(path)?.pages);
    }
    Ok(pages(&open(path)?))
}

/// Reads every page of a `.mokuro` file. Its pages pair with the archive's
/// images in order (mokuro's image names often differ from a repacked CBZ's).
pub fn read_mokuro(path: &Path) -> Result<Vec<TextPage>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let volume: MokuroVolume = serde_json::from_str(&text).context("this .mokuro file isn't valid")?;
    Ok(volume
        .pages
        .into_iter()
        .map(|page| {
            let mut lines = Vec::new();
            for (b, block) in page.blocks.into_iter().enumerate() {
                for (i, text) in block.lines.into_iter().enumerate() {
                    let bbox = match block.lines_coords.get(i) {
                        Some(quad) if quad.len() == 4 => bounding(quad),
                        _ => {
                            let [x1, y1, x2, y2] = block.bbox;
                            [x1, y1, x2 - x1, y2 - y1]
                        }
                    };
                    lines.push(TextLine {
                        text,
                        vertical: block.vertical,
                        bbox,
                        chars: Vec::new(),
                        font_size: block.font_size,
                        block: b as u32,
                    });
                }
            }
            TextPage {
                width: page.img_width,
                height: page.img_height,
                lines,
            }
        })
        .collect())
}

/// Each page's size in pixels, [width, height], from the start of its image
/// file only; [0, 0] where it can't be read. The manga reader pairs pages into
/// two-page spreads with these, keeping wide (already two-page) scans alone.
pub fn page_sizes(path: &Path, pages: &[String]) -> Vec<[u32; 2]> {
    if is_mokuro(path) {
        let dir = path.parent().unwrap_or(Path::new("."));
        return pages.iter().map(|p| File::open(dir.join(p)).map(image_size).unwrap_or([0, 0])).collect();
    }
    let Ok(mut archive) = open(path) else { return vec![[0, 0]; pages.len()] };
    pages.iter().map(|p| archive.by_name(p).map(image_size).unwrap_or([0, 0])).collect()
}

/// An image's [width, height], read from as little of it as will do: the
/// header is usually in the first few KB, but a JPEG's can follow a big EXIF block.
fn image_size(mut reader: impl Read) -> [u32; 2] {
    let mut head = Vec::new();
    for limit in [64 * 1024u64, 1024 * 1024, 64 * 1024 * 1024] {
        let want = limit - head.len() as u64;
        let Ok(got) = (&mut reader).take(want).read_to_end(&mut head) else { break };
        let size = image::ImageReader::new(std::io::Cursor::new(&head))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        if let Some((w, h)) = size {
            return [w, h];
        }
        // The whole file is read: no more header to find.
        if (got as u64) < want {
            break;
        }
    }
    [0, 0]
}

/// The axis-aligned box around a quadrilateral.
pub fn bounding(quad: &[[f32; 2]]) -> [f32; 4] {
    let xs = quad.iter().map(|p| p[0]);
    let ys = quad.iter().map(|p| p[1]);
    let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
    let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, b), y| (a.min(y), b.max(y)));
    [x0, y0, x1 - x0, y1 - y0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mokuro_folder_volumes_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("gromit-mokuro-folder-{}", std::process::id()));
        let dir = root.join("vol");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("pages/001.jpg"), b"page one").unwrap();
        std::fs::write(root.join("secret.txt"), b"not a page").unwrap();
        let page = |path: &str| format!(r#"{{"img_width":10,"img_height":10,"img_path":"{path}","blocks":[]}}"#);
        let mokuro = dir.join("Series - Volume 1.mokuro");
        std::fs::write(&mokuro, format!(r#"{{"title":"Series","volume":"Series - Volume 1","pages":[{},{}]}}"#, page("pages/001.jpg"), page("../secret.txt"))).unwrap();
        let info = parse_mokuro_volume(&mokuro).unwrap();
        assert_eq!(info.title, "Series - Volume 1");
        assert_eq!(page_names(&mokuro).unwrap(), ["pages/001.jpg", "../secret.txt"]);
        assert_eq!(mokuro_page(&mokuro, "pages/001.jpg").unwrap(), b"page one");
        // A page path that leaves the volume's folder, and a name it doesn't list.
        assert!(mokuro_page(&mokuro, "../secret.txt").is_err());
        assert!(mokuro_page(&mokuro, "pages/../../secret.txt").is_err());
        assert_eq!(mokuro_path(&mokuro).as_deref(), Some(mokuro.as_path()));
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn encoded(w: u32, h: u32, format: image::ImageFormat) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(w, h).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn reads_page_sizes_from_headers() {
        assert_eq!(image_size(&encoded(1200, 1700, image::ImageFormat::Png)[..]), [1200, 1700]);
        // A wide scan (two pages in one image), as JPEG.
        assert_eq!(image_size(&encoded(2400, 1700, image::ImageFormat::Jpeg)[..]), [2400, 1700]);
        assert_eq!(image_size(&b"not an image"[..]), [0, 0]);

        let dir = std::env::temp_dir().join(format!("gromit-page-sizes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cbz = dir.join("v01.cbz");
        let mut zip = zip::ZipWriter::new(File::create(&cbz).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in [("001.png", encoded(30, 40, image::ImageFormat::Png)), ("002.jpg", encoded(80, 40, image::ImageFormat::Jpeg))] {
            zip.start_file(name, options).unwrap();
            std::io::Write::write_all(&mut zip, &bytes).unwrap();
        }
        zip.finish().unwrap();
        let pages = page_names(&cbz).unwrap();
        assert_eq!(page_sizes(&cbz, &pages), [[30, 40], [80, 40]]);
        assert_eq!(page_sizes(&dir.join("missing.cbz"), &pages), [[0, 0], [0, 0]]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sorts_pages_naturally() {
        let mut names = vec!["p10.jpg", "p2.jpg", "p1.jpg", "cover.jpg", "P03.jpg", "p002b.jpg"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["cover.jpg", "p1.jpg", "p2.jpg", "p002b.jpg", "P03.jpg", "p10.jpg"]);
        assert!(is_image("vol/001.JPG") && !is_image("__MACOSX/._001.jpg") && !is_image("ComicInfo.xml"));
    }

    #[test]
    fn reads_mokuro_pages() {
        let dir = std::env::temp_dir().join(format!("gromit-mokuro-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("v01.mokuro");
        std::fs::write(
            &file,
            r#"{"version":"0.1.7","title":"t","volume":"v","pages":[
              {"img_width":1000,"img_height":1500,"img_path":"a.jpg","blocks":[
                {"box":[100,200,160,500],"vertical":true,"font_size":40,"lines":["吾輩は","猫である"],
                 "lines_coords":[[[130,200],[160,200],[160,320],[130,320]],[[100,200],[130,200],[130,480],[100,480]]]}]},
              {"img_width":1000,"img_height":1500,"img_path":"b.jpg","blocks":[]}]}"#,
        )
        .unwrap();
        let pages = read_mokuro(&file).unwrap();
        assert_eq!(pages.len(), 2);
        assert_eq!(pages[0].lines[1].text, "猫である");
        assert_eq!(pages[0].lines[1].bbox, [100.0, 200.0, 30.0, 280.0]);
        assert!(pages[0].lines[0].vertical);
        assert!(pages[1].lines.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

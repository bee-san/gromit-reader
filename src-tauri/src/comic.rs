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
    /// Each character's box, when the engine gives them (OneOCR gives words).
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
    pages: Vec<MokuroPage>,
}

#[derive(Deserialize)]
struct MokuroPage {
    img_width: u32,
    img_height: u32,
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

/// The `.mokuro` file that belongs to an archive: same folder, same name.
pub fn mokuro_path(archive: &Path) -> Option<PathBuf> {
    let path = archive.with_extension("mokuro");
    path.is_file().then_some(path)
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

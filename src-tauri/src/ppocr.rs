//! Manga OCR with PP-OCRv6_manga (https://huggingface.co/Kellenok/PP-OCRv6_manga):
//! a 1.8 MB text-line detector and a 21 MB recognizer fine-tuned on manga,
//! run with ONNX Runtime on the CPU. It works on every platform, and its
//! files are downloaded from Hugging Face the first time they're needed.
//!
//! The pipeline is the model's own example (examples/onnx_openvino.py):
//! detection at 960 px on the long side, DB post-processing (threshold 0.15,
//! box score 0.25, unclip 1.5), then each line cropped, turned upright if it
//! is vertical, scaled to 48 px high and read with greedy CTC decoding.

use crate::comic::{TextLine, TextPage};
use anyhow::{anyhow, Context, Result};
use image::RgbImage;
use ort::session::Session;
use ort::value::Tensor;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The model version, a branch on Hugging Face. Each file below is checked against its SHA-256.
pub const REVISION: &str = "v0.3";
const REPO: &str = "https://huggingface.co/Kellenok/PP-OCRv6_manga/resolve";
/// (path in the repo, SHA-256, bytes). config.json comes first: it's the file the Hub counts as a download.
const FILES: [(&str, &str, u64); 4] = [
    ("config.json", "df02527e7d773ad1c6750e30417ecefd83e467dc355ac2d53425f0b08a8c1bb3", 82),
    ("ppocrv6_dict.txt", "4f0f8971ecb95e3a4d278985d6eaac154413e81fda0b4c941db17389580e9e9b", 76_327),
    ("det/manga_det.onnx", "97c434ae8deaad83513fb132b605d5085a3af8ffac2cb15e2aa096815c206172", 1_816_958),
    ("rec/manga_rec.onnx", "5288bd221a9a047c6b7d1ff56bb98de8c875fb613df98ebe8754946448bda540", 21_334_702),
];

/// The model's recommended DB post-processing (README, "Recommended DB post-processing").
const THRESH: f32 = 0.15;
const BOX_THRESH: f32 = 0.25;
const UNCLIP_RATIO: f32 = 1.5;
const DET_SIDE: f32 = 960.0;
const REC_HEIGHT: usize = 48;

/// Where this version's files live.
pub fn model_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("ppocr-manga").join(REVISION)
}

/// Bytes to download in all.
pub fn download_size() -> u64 {
    FILES.iter().map(|f| f.2).sum()
}

/// Whether every file is there (sizes only; the hashes were checked when they were downloaded).
pub fn is_downloaded(dir: &Path) -> bool {
    FILES.iter().all(|(path, _, size)| std::fs::metadata(dir.join(path)).is_ok_and(|m| m.len() == *size))
}

/// Downloads the files that are missing, checking each one's SHA-256.
/// `progress(done, total)` is called as bytes arrive.
pub fn download(dir: &Path, progress: impl Fn(u64, u64)) -> Result<()> {
    let total = download_size();
    let mut done = 0u64;
    for (path, sha, size) in FILES {
        let target = dir.join(path);
        if std::fs::metadata(&target).is_ok_and(|m| m.len() == size) {
            done += size;
            progress(done, total);
            continue;
        }
        std::fs::create_dir_all(target.parent().expect("a file in a folder"))?;
        let url = format!("{REPO}/{REVISION}/{path}");
        let mut response = ureq::get(&url)
            .header("User-Agent", concat!("GromitReader/", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|e| anyhow!("couldn't download the OCR model from Hugging Face ({url}): {e}"))?;
        let mut reader = response.body_mut().with_config().limit(size + 1).reader();
        let part = target.with_extension("part");
        let mut file = std::fs::File::create(&part)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut got = 0u64;
        loop {
            let n = reader.read(&mut buffer).context("downloading the OCR model")?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            file.write_all(&buffer[..n])?;
            got += n as u64;
            progress(done + got.min(size), total);
        }
        file.flush()?;
        drop(file);
        let hash: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if got != size || hash != sha {
            let _ = std::fs::remove_file(&part);
            return Err(anyhow!("the downloaded {path} isn't the expected file (got {got} bytes, SHA-256 {hash})"));
        }
        std::fs::rename(&part, &target)?;
        done += size;
    }
    Ok(())
}

pub struct MangaOcr {
    det: Session,
    rec: Session,
    /// The CTC classes: blank, the dictionary, then a space.
    vocab: Vec<String>,
}

impl MangaOcr {
    pub fn load(dir: &Path) -> Result<Self> {
        if !is_downloaded(dir) {
            return Err(anyhow!("the OCR model hasn't been downloaded yet"));
        }
        let env = ort::init().with_name("gromit-ocr").build().map_err(|e| anyhow!("starting ONNX Runtime: {e}"))?;
        // Leave cores for the page and the UI.
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
        let session = |path: &str| -> Result<Session> {
            Session::builder(&env)
                .and_then(|b| b.with_intra_threads(threads).map_err(Into::into))
                .and_then(|mut b| b.commit_from_file(dir.join(path)))
                .map_err(|e| anyhow!("loading {path}: {e}"))
        };
        let dict = std::fs::read_to_string(dir.join("ppocrv6_dict.txt"))?;
        let mut vocab = vec!["blank".to_string()];
        vocab.extend(dict.lines().map(|l| l.trim_end_matches('\r').to_string()));
        vocab.push(" ".into());
        Ok(Self { det: session("det/manga_det.onnx")?, rec: session("rec/manga_rec.onnx")?, vocab })
    }

    /// Finds the text in an encoded page image (JPEG, PNG or WebP).
    pub fn recognize(&mut self, encoded: &[u8]) -> Result<TextPage> {
        let image = image::load_from_memory(encoded).context("couldn't decode the page image")?.to_rgb8();
        let (width, height) = image.dimensions();
        let mut lines = Vec::new();
        for [x1, y1, x2, y2] in self.detect(&image)? {
            let crop = image::imageops::crop_imm(&image, x1, y1, x2 - x1, y2 - y1).to_image();
            let vertical = crop.height() > crop.width();
            // Vertical lines are turned 90° anticlockwise, so they read left to right.
            let upright = if vertical { image::imageops::rotate270(&crop) } else { crop };
            let (text, spans) = self.read_line(&upright)?;
            if text.trim().is_empty() {
                continue;
            }
            // Each character's span along the line, back in page pixels.
            let along = (if vertical { y2 - y1 } else { x2 - x1 }) as f32;
            let chars = spans
                .iter()
                .map(|(a, b)| {
                    let (a, b) = (a * along, b * along);
                    if vertical {
                        [x1 as f32, y1 as f32 + a, (x2 - x1) as f32, b - a]
                    } else {
                        [x1 as f32 + a, y1 as f32, b - a, (y2 - y1) as f32]
                    }
                })
                .collect();
            lines.push(TextLine {
                text,
                vertical,
                bbox: [x1 as f32, y1 as f32, (x2 - x1) as f32, (y2 - y1) as f32],
                chars,
                font_size: None,
                block: 0,
            });
        }
        reading_order(&mut lines, height as f32);
        Ok(TextPage { width, height, lines })
    }

    /// Text-line boxes [x1, y1, x2, y2) in page pixels.
    fn detect(&mut self, image: &RgbImage) -> Result<Vec<[u32; 4]>> {
        let (w, h) = (image.width() as f32, image.height() as f32);
        // A long webtoon strip gets the pixel budget of a 3:4 page at 960 rather than 960 on its long side.
        let ratio = if w.max(h) / w.min(h) > 2.0 {
            (0.75 * DET_SIDE * DET_SIDE / (w * h)).sqrt().min(1.0)
        } else {
            DET_SIDE / w.max(h)
        };
        let to32 = |side: f32| (((side * ratio / 32.0).round_ties_even() * 32.0) as usize).max(32);
        let (rw, rh) = (to32(w), to32(h));
        let input = planar_bgr(image, rw, rh, [0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
        let tensor = Tensor::from_array(([1usize, 3, rh, rw], input))?;
        let outputs = self.det.run(ort::inputs![tensor])?;
        let (shape, map) = outputs[0].try_extract_tensor::<f32>()?;
        if shape.iter().product::<i64>() as usize != rw * rh {
            return Err(anyhow!("the detector answered with shape {shape:?}"));
        }
        let mut boxes = Vec::new();
        for region in regions(map, rw, rh) {
            if region.score < BOX_THRESH || region.area <= 0.0 || region.perimeter <= 0.0 {
                continue;
            }
            // DB shrinks text regions when training; growing them back by area × ratio / perimeter
            // moves every side of the bounding box out by that distance.
            let d = region.area * UNCLIP_RATIO / region.perimeter;
            let [minx, miny, maxx, maxy] = region.bounds.map(|v| v as f32);
            if (maxx - minx).min(maxy - miny) + 2.0 * d < 3.0 {
                continue;
            }
            let sx = |v: f32| (v / rw as f32 * w).round().clamp(0.0, w) as u32;
            let sy = |v: f32| (v / rh as f32 * h).round().clamp(0.0, h) as u32;
            let (x1, y1, x2, y2) = (sx(minx - d), sy(miny - d), sx(maxx + d), sy(maxy + d));
            if x2 > x1 && y2 > y1 {
                boxes.push([x1, y1, x2, y2]);
            }
        }
        Ok(boxes)
    }

    /// Reads one upright line: its text, and each character's span along it as fractions (0–1).
    fn read_line(&mut self, line: &RgbImage) -> Result<(String, Vec<(f32, f32)>)> {
        let target_w = ((REC_HEIGHT as f32 * line.width() as f32 / line.height().max(1) as f32).round() as usize).max(16);
        let input = planar_bgr(line, target_w, REC_HEIGHT, [0.5; 3], [0.5; 3]);
        let tensor = Tensor::from_array(([1usize, 3, REC_HEIGHT, target_w], input))?;
        let outputs = self.rec.run(ort::inputs![tensor])?;
        let (shape, scores) = outputs[0].try_extract_tensor::<f32>()?;
        let (frames, classes) = match **shape {
            [1, t, v] => (t as usize, v as usize),
            _ => return Err(anyhow!("the recognizer answered with shape {shape:?}")),
        };
        // Greedy CTC: the best class per frame, skipping blanks and repeats.
        let best: Vec<usize> = (0..frames)
            .map(|t| {
                let row = &scores[t * classes..(t + 1) * classes];
                row.iter().enumerate().fold((0, f32::MIN), |m, (i, &s)| if s > m.1 { (i, s) } else { m }).0
            })
            .collect();
        let mut text = String::new();
        let mut centres = Vec::new();
        let mut t = 0;
        while t < frames {
            let class = best[t];
            let start = t;
            while t < frames && best[t] == class {
                t += 1;
            }
            if class == 0 {
                continue;
            }
            if let Some(symbol) = self.vocab.get(class) {
                for _ in symbol.chars() {
                    centres.push((start + t) as f32 / 2.0 / frames as f32);
                }
                text.push_str(symbol);
            }
        }
        Ok((text, char_spans(&centres)))
    }
}

/// Spans from character centres: each runs halfway to its neighbours, the first from 0 and the last to 1.
fn char_spans(centres: &[f32]) -> Vec<(f32, f32)> {
    (0..centres.len())
        .map(|i| {
            let a = if i == 0 { 0.0 } else { (centres[i - 1] + centres[i]) / 2.0 };
            let b = if i + 1 == centres.len() { 1.0 } else { (centres[i] + centres[i + 1]) / 2.0 };
            (a, b)
        })
        .collect()
}

/// An RGB image scaled to `w`×`h` as OpenCV's bilinear resize does it, as
/// 1×3×h×w floats in BGR order (the model was trained on OpenCV images),
/// each channel normalised by `mean` and `std` (BGR order, on 0–1 values).
fn planar_bgr(image: &RgbImage, w: usize, h: usize, mean: [f32; 3], std: [f32; 3]) -> Vec<f32> {
    let (sw, sh) = (image.width() as usize, image.height() as usize);
    let axis = |dst: usize, src: usize| -> Vec<(usize, usize, f32)> {
        let scale = src as f32 / dst as f32;
        (0..dst)
            .map(|i| {
                let f = ((i as f32 + 0.5) * scale - 0.5).max(0.0);
                let i0 = f.floor() as usize;
                if i0 >= src - 1 { (src - 1, src - 1, 0.0) } else { (i0, i0 + 1, f - i0 as f32) }
            })
            .collect()
    };
    let (xs, ys) = (axis(w, sw), axis(h, sh));
    let raw = image.as_raw();
    let px = |x: usize, y: usize, c: usize| raw[(y * sw + x) * 3 + c] as f32;
    let mut out = vec![0f32; 3 * w * h];
    for (y, &(y0, y1, fy)) in ys.iter().enumerate() {
        for (x, &(x0, x1, fx)) in xs.iter().enumerate() {
            for k in 0..3 {
                let c = 2 - k; // BGR
                let top = px(x0, y0, c) * (1.0 - fx) + px(x1, y0, c) * fx;
                let bottom = px(x0, y1, c) * (1.0 - fx) + px(x1, y1, c) * fx;
                let v = (top * (1.0 - fy) + bottom * fy) / 255.0;
                out[k * w * h + y * w + x] = (v - mean[k]) / std[k];
            }
        }
    }
    out
}

/// One connected text region of the detector's map.
struct Region {
    /// Mean probability over the region (the example's box_score_fast).
    score: f32,
    /// Area and perimeter of its outline, as cv2.contourArea and cv2.arcLength measure them.
    area: f32,
    perimeter: f32,
    /// min x, min y, max x, max y, in map pixels.
    bounds: [usize; 4],
}

/// Clockwise from east, with y pointing down.
const RING: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];

/// The 8-connected regions above THRESH, with each one's outer outline, as
/// OpenCV's findContours finds them.
fn regions(map: &[f32], w: usize, h: usize) -> Vec<Region> {
    let on = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && map[y as usize * w + x as usize] > THRESH;
    let mut seen = vec![false; w * h];
    let mut found = Vec::new();
    let mut queue = VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if seen[y * w + x] || map[y * w + x] <= THRESH {
                continue;
            }
            // Flood the region for its score and bounds.
            let (mut sum, mut count, mut bounds) = (0f64, 0usize, [x, y, x, y]);
            seen[y * w + x] = true;
            queue.push_back((x, y));
            while let Some((cx, cy)) = queue.pop_front() {
                sum += map[cy * w + cx] as f64;
                count += 1;
                bounds = [bounds[0].min(cx), bounds[1].min(cy), bounds[2].max(cx), bounds[3].max(cy)];
                for (dx, dy) in RING {
                    let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                    if on(nx, ny) && !seen[ny as usize * w + nx as usize] {
                        seen[ny as usize * w + nx as usize] = true;
                        queue.push_back((nx as usize, ny as usize));
                    }
                }
            }
            // The outline, traced from the region's first pixel in raster order.
            let outline = trace(&on, (x as i32, y as i32));
            // findContours keeps only corner points; the example skips outlines with fewer than four.
            if corners(&outline) < 4 {
                continue;
            }
            let n = outline.len();
            let (mut twice_area, mut perimeter) = (0f64, 0f64);
            for i in 0..n {
                let (a, b) = (outline[i], outline[(i + 1) % n]);
                twice_area += a.0 as f64 * b.1 as f64 - b.0 as f64 * a.1 as f64;
                perimeter += (((b.0 - a.0).pow(2) + (b.1 - a.1).pow(2)) as f64).sqrt();
            }
            found.push(Region {
                score: (sum / count as f64) as f32,
                area: (twice_area.abs() / 2.0) as f32,
                perimeter: perimeter as f32,
                bounds,
            });
        }
    }
    found
}

/// Moore-neighbour tracing of the outer outline that starts at `start`
/// (whose west, north-west, north and north-east neighbours are off), with
/// Jacob's stopping rule: done when the walk would repeat its first step.
/// Thin parts are walked out and back, as findContours does.
fn trace(on: &impl Fn(i32, i32) -> bool, start: (i32, i32)) -> Vec<(i32, i32)> {
    // From `cur`, having come from the off pixel in direction `back`: the next
    // outline pixel clockwise, and the direction from it back to the last off
    // pixel passed (consecutive ring pixels are neighbours, so it is in RING).
    let step = |cur: (i32, i32), back: usize| -> Option<((i32, i32), usize)> {
        (1..=8).find_map(|i| {
            let d = (back + i) % 8;
            let p = (cur.0 + RING[d].0, cur.1 + RING[d].1);
            on(p.0, p.1).then(|| {
                let off = (back + i - 1) % 8;
                let rel = (cur.0 + RING[off].0 - p.0, cur.1 + RING[off].1 - p.1);
                (p, RING.iter().position(|r| *r == rel).unwrap_or(4))
            })
        })
    };
    let mut outline = vec![start];
    let Some((first, first_back)) = step(start, 4) else { return outline }; // a lone pixel
    let (mut cur, mut back) = (first, first_back);
    loop {
        if cur == start && step(cur, back).map(|s| s.0) == Some(first) {
            return outline;
        }
        outline.push(cur);
        let Some((next, next_back)) = step(cur, back) else { return outline };
        (cur, back) = (next, next_back);
        if outline.len() > 1 << 22 {
            return outline;
        }
    }
}

/// How many points findContours' CHAIN_APPROX_SIMPLE keeps: those where the outline turns.
fn corners(outline: &[(i32, i32)]) -> usize {
    let n = outline.len();
    if n < 3 {
        return n;
    }
    (0..n)
        .filter(|&i| {
            let (a, b, c) = (outline[(i + n - 1) % n], outline[i], outline[(i + 1) % n]);
            (b.0 - a.0, b.1 - a.1) != (c.0 - b.0, c.1 - b.1)
        })
        .count()
}

/// Puts lines in manga reading order and numbers their speech bubbles:
/// neighbouring columns (or stacked rows) are one bubble; bubbles go top to
/// bottom in bands, right to left within a band; columns right to left.
fn reading_order(lines: &mut Vec<TextLine>, page_height: f32) {
    let n = lines.len();
    let mut group: Vec<usize> = (0..n).collect();
    fn root(group: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while group[r] != r {
            r = group[r];
        }
        group[i] = r;
        r
    }
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&lines[i], &lines[j]);
            if a.vertical != b.vertical {
                continue;
            }
            let [ax, ay, aw, ah] = a.bbox;
            let [bx, by, bw, bh] = b.bbox;
            let together = if a.vertical {
                let gap = (ax.max(bx) - (ax + aw).min(bx + bw)).max(0.0);
                let overlap = (ay + ah).min(by + bh) - ay.max(by);
                gap < aw.max(bw) * 0.8 && overlap > ah.min(bh) * 0.3
            } else {
                let gap = (ay.max(by) - (ay + ah).min(by + bh)).max(0.0);
                let overlap = (ax + aw).min(bx + bw) - ax.max(bx);
                gap < ah.max(bh) * 0.8 && overlap > aw.min(bw) * 0.3
            };
            if together {
                let (ra, rb) = (root(&mut group, i), root(&mut group, j));
                group[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|i| root(&mut group, i)).collect();
    // Each bubble's top and right edge decide its place.
    let band = (page_height / 6.0).max(1.0);
    let mut bubbles: Vec<(usize, f32, f32)> = Vec::new();
    for (i, &r) in roots.iter().enumerate() {
        let [x, y, w, _] = lines[i].bbox;
        match bubbles.iter_mut().find(|b| b.0 == r) {
            Some(b) => {
                b.1 = b.1.min(y);
                b.2 = b.2.max(x + w);
            }
            None => bubbles.push((r, y, x + w)),
        }
    }
    bubbles.sort_by(|a, b| ((a.1 / band).floor(), -a.2).partial_cmp(&((b.1 / band).floor(), -b.2)).unwrap_or(std::cmp::Ordering::Equal));
    let mut ordered: Vec<(usize, usize, f32)> = (0..n)
        .map(|i| {
            let bubble = bubbles.iter().position(|b| b.0 == roots[i]).unwrap_or(0);
            let [x, y, w, _] = lines[i].bbox;
            (bubble, i, if lines[i].vertical { -(x + w) } else { y })
        })
        .collect();
    ordered.sort_by(|a, b| (a.0, a.2).partial_cmp(&(b.0, b.2)).unwrap_or(std::cmp::Ordering::Equal));
    let mut sorted: Vec<TextLine> = ordered
        .iter()
        .map(|&(bubble, i, _)| TextLine { block: bubble as u32, ..lines[i].clone() })
        .collect();
    std::mem::swap(lines, &mut sorted);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_of(rows: &[&str]) -> (Vec<f32>, usize, usize) {
        let w = rows[0].len();
        (rows.iter().flat_map(|r| r.chars().map(|c| if c == '#' { 0.9 } else { 0.0 })).collect(), w, rows.len())
    }

    #[test]
    fn outlines_measure_like_opencv() {
        // A 4×3 block: OpenCV's outline runs through the edge pixels' centres,
        // so its area is 3 × 2 and its perimeter 2 × (3 + 2).
        let (map, w, h) = map_of(&["......", ".####.", ".####.", ".####.", "......"]);
        let found = regions(&map, w, h);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].area, found[0].perimeter, found[0].bounds), (6.0, 10.0, [1, 1, 4, 3]));
        assert!((found[0].score - 0.9).abs() < 1e-6);
        // Two regions, and a one-pixel-high line that findContours would leave with two points.
        let (map, w, h) = map_of(&["##....####", "##....####", "..........", "#######..."]);
        let found = regions(&map, w, h);
        assert_eq!(found.iter().map(|r| r.bounds).collect::<Vec<_>>(), [[0, 0, 1, 1], [6, 0, 9, 1]]);
        // An L shape traces all the way round.
        let (map, w, h) = map_of(&["#...", "#...", "####"]);
        let found = regions(&map, w, h);
        assert_eq!(found.len(), 1);
        // Down, along, back, and a diagonal step home: 8 + √2.
        assert!((found[0].perimeter - (8.0 + 2f32.sqrt())).abs() < 1e-4, "{}", found[0].perimeter);
    }

    #[test]
    fn resizes_like_opencv() {
        // A 2×1 image, black then white, doubled: OpenCV gives 0, 1/4, 3/4, 1 of the way.
        let image = RgbImage::from_raw(2, 1, vec![0, 0, 0, 255, 255, 255]).unwrap();
        let out = planar_bgr(&image, 4, 1, [0.0; 3], [1.0; 3]);
        assert_eq!(&out[..4], &[0.0, 0.25, 0.75, 1.0]);
    }

    #[test]
    fn manga_reading_order() {
        let line = |x: f32, y: f32, w: f32, h: f32, text: &str| TextLine {
            text: text.into(), vertical: true, bbox: [x, y, w, h], chars: vec![], font_size: None, block: 0,
        };
        // Two bubbles side by side (the right one is read first), each with two columns.
        let mut lines = vec![
            line(100.0, 100.0, 30.0, 200.0, "左2"),
            line(500.0, 100.0, 30.0, 200.0, "右1"),
            line(140.0, 100.0, 30.0, 150.0, "左1"),
            line(460.0, 110.0, 30.0, 180.0, "右2"),
            line(300.0, 900.0, 30.0, 100.0, "下"),
        ];
        reading_order(&mut lines, 1200.0);
        assert_eq!(lines.iter().map(|l| (l.text.as_str(), l.block)).collect::<Vec<_>>(), [("右1", 0), ("右2", 0), ("左1", 1), ("左2", 1), ("下", 2)]);
    }

    #[test]
    fn spans_split_between_centres() {
        assert_eq!(char_spans(&[0.25, 0.75]), [(0.0, 0.5), (0.5, 1.0)]);
    }

    /// Reads real pages with the real model:
    /// GROMIT_PPOCR_DIR=<model dir> GROMIT_OCR_PAGES=a.jpg,b.webp cargo test reads_real_pages -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_real_pages() {
        let dir = PathBuf::from(std::env::var("GROMIT_PPOCR_DIR").expect("GROMIT_PPOCR_DIR"));
        let mut ocr = MangaOcr::load(&dir).unwrap();
        for page in std::env::var("GROMIT_OCR_PAGES").expect("GROMIT_OCR_PAGES").split(',') {
            let bytes = std::fs::read(page).unwrap();
            let started = std::time::Instant::now();
            let text = ocr.recognize(&bytes).unwrap();
            println!("{page}: {} lines in {:?}", text.lines.len(), started.elapsed());
            for l in &text.lines {
                println!("  [{}] {} {:?} {}", l.block, if l.vertical { "縦" } else { "横" }, l.bbox.map(|v| v as i32), l.text);
            }
            println!("PAGE_JSON {}", serde_json::to_string(&text).unwrap());
        }
    }
}

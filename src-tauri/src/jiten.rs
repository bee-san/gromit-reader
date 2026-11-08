//! Suggestions for what to read next, from jiten.moe (https://jiten.moe): a
//! site that rates Japanese media for learners, with a free public API.
//!
//! Gromit finds the reader's Japanese books there by title, asks for the
//! novels whose vocabulary is closest to each, and ranks those by how near
//! their difficulty is to what the reader gets through comfortably, which it
//! knows from the reading log. Only book titles go to jiten.moe.
//!
//! Its terms allow personal tools that use the public API gently
//! (https://jiten.moe/guides/api-and-scraping), so requests are spaced out,
//! and matches, similar titles and covers are all kept on disk.

use crate::moe;
use anyhow::{anyhow, Context, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

pub const API: &str = "https://api.jiten.moe";
pub const SITE: &str = "https://jiten.moe";
const CDN: &str = "https://cdn.jiten.moe";
const USER_AGENT: &str = concat!("GromitReader/", env!("CARGO_PKG_VERSION"), " (personal book reader)");

/// jiten.moe's media type for novels, light novels among them.
pub const NOVEL: i64 = 4;
/// Requests are at least this far apart: well inside jiten.moe's 120 a minute.
const SPACING: Duration = Duration::from_millis(400);
/// Similar titles are asked for again after a week.
const SIMILAR_MAX_AGE_MS: i64 = 7 * 86_400_000;
/// A book that wasn't found is looked for again after a month (jiten.moe keeps adding titles).
const RETRY_MISSING_MS: i64 = 30 * 86_400_000;
/// Covers are kept this long before being fetched again.
const COVER_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How many similar novels to ask for about each book.
const SIMILAR_PER_BOOK: usize = 20;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into())
}

/// Waits until the last request to jiten.moe is SPACING old.
fn wait_turn() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = *last {
        if let Some(rest) = SPACING.checked_sub(at.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    *last = Some(Instant::now());
}

fn get_json(path: &str) -> Result<Value> {
    wait_turn();
    agent()
        .get(&format!("{API}{path}"))
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| anyhow!("couldn't reach jiten.moe: {e}"))?
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_json()
        .context("jiten.moe sent something unexpected")
}

fn query(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}

/// A title on jiten.moe (a "deck"), with what suggestions need of it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    pub deck_id: i64,
    #[serde(default, deserialize_with = "or_default")]
    pub original_title: String,
    #[serde(default)]
    pub romaji_title: Option<String>,
    #[serde(default)]
    pub english_title: Option<String>,
    #[serde(default, deserialize_with = "or_default")]
    pub media_type: i64,
    /// A volume's series, when the deck is one volume of it.
    #[serde(default)]
    pub parent_deck_id: Option<i64>,
    #[serde(default, deserialize_with = "or_default")]
    pub character_count: i64,
    /// From 0 (picture books) to 5 (Meiji literature); most novels are 2 to 3.5.
    #[serde(default)]
    pub difficulty_raw: Option<f64>,
}

/// A field jiten.moe may send as null, read as its default.
fn or_default<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

impl Deck {
    pub fn url(&self) -> String {
        format!("{SITE}/decks/media/{}/detail", self.deck_id)
    }

    fn titles(&self) -> impl Iterator<Item = &str> {
        [Some(self.original_title.as_str()), self.romaji_title.as_deref(), self.english_title.as_deref()]
            .into_iter()
            .flatten()
            .filter(|t| !t.trim().is_empty())
    }
}

/// A novel jiten.moe finds close to another, by the words they use (0 to 1).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Similar {
    pub deck: Deck,
    pub similarity: f64,
}

/// Novels whose titles contain `title`.
pub fn search(title: &str) -> Result<Vec<Deck>> {
    let mut found = get_json(&format!("/api/media-deck/get-media-decks?mediaType={NOVEL}&titleFilter={}", query(title)))?;
    let data = found.get_mut("data").map(Value::take).unwrap_or(Value::Array(Vec::new()));
    serde_json::from_value(data).context("jiten.moe sent something unexpected")
}

/// The novels whose vocabulary is closest to a deck's.
pub fn similar(deck_id: i64) -> Result<Vec<Similar>> {
    let found = get_json(&format!("/api/media-deck/get-similar-decks/{deck_id}?limit={SIMILAR_PER_BOOK}&mediaType={NOVEL}"))?;
    serde_json::from_value(found).context("jiten.moe sent something unexpected")
}

// ---- titles ------------------------------------------------------------------

/// Full-width letters, digits and punctuation, and the ideographic space, as their plain forms.
fn narrow(c: char) -> char {
    match c {
        '\u{3000}' => ' ',
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        _ => c,
    }
}

/// A title without the bracketed labels publishers add: "(電撃文庫)", "【電子特典付き】".
pub fn clean_title(title: &str) -> String {
    let narrowed: String = title.chars().map(narrow).collect();
    let mut out = String::new();
    let mut depth = 0i32;
    for c in narrowed.chars() {
        match c {
            '(' | '[' | '【' | '〔' => depth += 1,
            ')' | ']' | '】' | '〕' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // A title that is all brackets (【推しの子】) keeps its words.
    if out.trim().is_empty() {
        out = narrowed.chars().filter(|c| !"()[]【】〔〕".contains(*c)).collect();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A cleaned title without a volume number at its end: "ソードアート・オンライン1",
/// "薬屋のひとりごと 3", "氷菓 第2巻", "下町ロケット 上". "1Q84" keeps its number.
pub fn base_title(title: &str) -> String {
    let mut t: Vec<char> = clean_title(title).chars().collect();
    let kanji_numeral = |c: &char| "一二三四五六七八九十".contains(*c);
    if t.last() == Some(&'巻') {
        t.pop();
    }
    let digits = t.iter().rposition(|c| !c.is_ascii_digit()).map_or(0, |i| i + 1);
    let kanji = t.iter().rposition(|c| !kanji_numeral(c)).map_or(0, |i| i + 1);
    let spaced = |i: usize| i > 0 && t[i - 1] == ' ';
    let after = |i: usize, c: char| i > 0 && t[i - 1] == c;
    // Digits after a word in kana or kanji are a volume ("オンライン1"), but
    // after a letter they're the title's own ("1Q84"); kanji numerals only
    // when set apart ("坂の上の雲 一", "第三巻"), as so many titles end in one.
    let start = if digits < t.len() && digits > 0 && (spaced(digits) || after(digits, '第') || after(digits, '.') || !t[digits - 1].is_ascii()) {
        Some(digits)
    } else if kanji < t.len() && kanji > 0 && (spaced(kanji) || after(kanji, '第')) {
        Some(kanji)
    } else {
        None
    };
    if let Some(start) = start {
        t.truncate(start);
        if t.last() == Some(&'第') {
            t.pop();
        }
        let text: String = t.iter().collect();
        let trimmed = text.trim_end().trim_end_matches(['.', ' ']);
        let n = trimmed.len();
        let vol = n >= 3 && trimmed.is_char_boundary(n - 3) && trimmed[n - 3..].eq_ignore_ascii_case("vol");
        t = trimmed[..if vol { n - 3 } else { n }].trim_end().chars().collect();
    } else if t.len() > 2 && matches!(t.last(), Some('上' | '中' | '下')) && spaced(t.len() - 1) {
        t.pop();
    }
    let out: String = t.into_iter().collect::<String>().trim().to_string();
    if out.is_empty() { clean_title(title) } else { out }
}

/// A title reduced to its letters, for comparing: no spaces, punctuation or case.
pub fn title_key(title: &str) -> String {
    title.chars().map(narrow).filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A title in plain characters and lower case, with single spaces.
fn loose(title: &str) -> String {
    let lower: String = title.chars().map(narrow).flat_map(char::to_lowercase).collect();
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `title` is `head` with more after a break: "コンビニ人間 新装版" is
/// "コンビニ人間" and more, but "人間失格" isn't "人間" and more.
fn starts_with_words(title: &str, head: &str) -> bool {
    title.strip_prefix(head).is_some_and(|rest| rest.chars().next().is_some_and(|c| !c.is_alphanumeric()))
}

/// What to search jiten.moe for, most exact first.
pub fn queries(title: &str) -> Vec<String> {
    let clean = clean_title(title);
    let base = base_title(title);
    // The part before a subtitle: "ダンジョン飯 ワールドガイド" → "ダンジョン飯".
    let head = base.split([' ', ':', '～', '〜', '―']).next().unwrap_or("").trim().to_string();
    let mut out: Vec<String> = Vec::new();
    for q in [clean, base, head] {
        if q.chars().count() >= 2 && !out.contains(&q) {
            out.push(q);
        }
    }
    out
}

/// The deck among search results that is this book: the same title, or the
/// book's title with something added (an edition, a subtitle), or the start
/// of a longer one. Novels only; a series beats one of its volumes.
pub fn best_match(book_title: &str, decks: &[Deck]) -> Option<Deck> {
    let full = loose(&clean_title(book_title));
    let base = loose(&base_title(book_title));
    let (full_key, base_key) = (title_key(&full), title_key(&base));
    let mut best: Option<((u8, bool), &Deck)> = None;
    for deck in decks.iter().filter(|d| d.media_type == NOVEL) {
        let closeness = deck
            .titles()
            .map(loose)
            .filter(|t| title_key(t).chars().count() >= 2)
            .filter_map(|t| {
                let key = title_key(&t);
                if key == full_key || key == base_key {
                    Some(3)
                } else if starts_with_words(&full, &t) || starts_with_words(&base, &t) {
                    Some(2)
                } else if base_key.chars().count() >= 2 && starts_with_words(&t, &base) {
                    Some(1)
                } else {
                    None
                }
            })
            .max();
        let Some(closeness) = closeness else { continue };
        let rank = (closeness, deck.parent_deck_id.is_none());
        if best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, deck));
        }
    }
    best.map(|(_, d)| d.clone())
}

/// Finds a book on jiten.moe by its title, trying shorter forms of it.
pub fn find(book_title: &str) -> Result<Option<Deck>> {
    for q in queries(book_title) {
        if let Some(deck) = best_match(book_title, &search(&q)?) {
            return Ok(Some(deck));
        }
    }
    Ok(None)
}

// ---- what's kept on disk -----------------------------------------------------

/// A library book's match on jiten.moe (or that it has none), keyed by book ID in matches.json.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    /// The book's title when it was looked up: a new title is looked up again.
    pub title: String,
    pub deck: Option<Deck>,
    pub checked_at: i64,
}

impl Match {
    /// Whether to look the book up (again).
    pub fn stale(&self, title: &str, now: i64) -> bool {
        self.title != title || (self.deck.is_none() && now - self.checked_at > RETRY_MISSING_MS)
    }
}

fn matches_file(dir: &Path) -> PathBuf {
    dir.join("matches.json")
}

pub fn load_matches(dir: &Path) -> HashMap<String, Match> {
    std::fs::read(matches_file(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_matches(dir: &Path, matches: &HashMap<String, Match>) -> Result<()> {
    let file = matches_file(dir);
    std::fs::create_dir_all(dir)?;
    let part = file.with_extension("json.part");
    std::fs::write(&part, serde_json::to_vec(matches)?)?;
    std::fs::rename(&part, &file)?;
    Ok(())
}

fn similar_file(dir: &Path, deck_id: i64) -> PathBuf {
    dir.join("similar").join(format!("{deck_id}.json"))
}

/// A deck's similar novels as last fetched, however old, and when that was.
pub fn similar_kept(dir: &Path, deck_id: i64) -> Option<(i64, Vec<Similar>)> {
    let (at, list) = moe::read_cached(&similar_file(dir, deck_id))?;
    Some((at, serde_json::from_value(list).ok()?))
}

/// A deck's similar novels: kept a week, and an old list beats none when jiten.moe can't be reached.
pub fn similar_cached(dir: &Path, deck_id: i64, now: i64) -> Result<Vec<Similar>> {
    let file = similar_file(dir, deck_id);
    let kept = similar_kept(dir, deck_id);
    if let Some((at, list)) = &kept {
        if now - at < SIMILAR_MAX_AGE_MS {
            return Ok(list.clone());
        }
    }
    match similar(deck_id) {
        Ok(list) => {
            if let Err(e) = moe::write_cached(&file, now, &serde_json::to_value(&list)?) {
                eprintln!("keeping jiten.moe's similar titles: {e:#}");
            }
            Ok(list)
        }
        Err(e) => kept.map(|(_, list)| list).ok_or(e),
    }
}

/// A deck's cover, from the cache in `dir` or else from jiten.moe's CDN, with its type.
pub fn cover(dir: &Path, deck_id: i64) -> Result<(Vec<u8>, &'static str)> {
    let file = dir.join("covers").join(format!("{deck_id}.img"));
    let kept = std::fs::read(&file).ok();
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    if let Some(bytes) = &kept {
        if age.is_some_and(|a| a < COVER_MAX_AGE) {
            return Ok((bytes.clone(), moe::image_type(bytes)));
        }
    }
    let fetched = agent()
        .get(&format!("{CDN}/{deck_id}/cover.jpg"))
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| anyhow!("couldn't get the cover: {e}"))
        .and_then(|mut r| r.body_mut().with_config().limit(8 * 1024 * 1024).read_to_vec().map_err(|e| anyhow!("couldn't get the cover: {e}")));
    match fetched {
        Ok(bytes) => {
            std::fs::create_dir_all(file.parent().expect("a file in a folder"))?;
            let part = file.with_extension("part");
            if std::fs::write(&part, &bytes).is_ok() {
                let _ = std::fs::rename(&part, &file);
            }
            let kind = moe::image_type(&bytes);
            Ok((bytes, kind))
        }
        Err(e) => kept.map(|b| (b.clone(), moe::image_type(&b))).ok_or(e),
    }
}

// ---- ranking -----------------------------------------------------------------

/// A library book suggestions start from, with its match on jiten.moe.
#[derive(Clone, Debug)]
pub struct Seed {
    pub book_id: String,
    /// As in the library.
    pub title: String,
    pub deck: Deck,
    pub finished: bool,
    pub progress: f64,
    /// This book's reading speed, when enough of it is logged.
    pub chars_per_hour: Option<f64>,
    /// How much this book counts: more for finished and recent books.
    pub weight: f64,
}

impl Seed {
    /// Read far enough to say something about the reader's level.
    pub fn read(&self) -> bool {
        self.finished || self.progress >= 0.25
    }
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    Some(if values.len() % 2 == 0 { (values[mid - 1] + values[mid]) / 2.0 } else { values[mid] })
}

/// The difficulty the reader gets through comfortably: the hardest book they
/// finished or got well into without slowing down (at 85% or more of their
/// usual speed). With nothing read that far, the middle of what they chose.
pub fn comfortable_level(seeds: &[Seed]) -> Option<f64> {
    let rated: Vec<&Seed> = seeds.iter().filter(|s| s.deck.difficulty_raw.is_some()).collect();
    let read: Vec<&Seed> = rated.iter().copied().filter(|s| s.read()).collect();
    if read.is_empty() {
        let mut all: Vec<f64> = rated.iter().filter_map(|s| s.deck.difficulty_raw).collect();
        return median(&mut all);
    }
    let mut speeds: Vec<f64> = read.iter().filter_map(|s| s.chars_per_hour).collect();
    let usual = median(&mut speeds);
    let easy = |s: &Seed| match (s.chars_per_hour, usual) {
        (Some(speed), Some(usual)) => speed >= 0.85 * usual,
        _ => true,
    };
    read.iter().filter(|s| easy(s)).filter_map(|s| s.deck.difficulty_raw).max_by(f64::total_cmp)
}

/// How well a difficulty suits a reader at `level`, from 0 to 1: best a
/// little above it, falling off faster for harder books than for easier.
pub fn fit(difficulty: Option<f64>, level: Option<f64>) -> f64 {
    let (Some(d), Some(level)) = (difficulty, level) else { return 0.6 };
    let target = level + 0.15;
    let width = if d > target { 0.45 } else { 0.8 };
    (-((d - target) / width).powi(2)).exp()
}

/// A suggestion, with the seeds that explain it (indices into the seeds).
#[derive(Clone, Debug)]
pub struct Ranked {
    pub deck: Deck,
    pub score: f64,
    /// The book it's most like.
    pub because: usize,
    /// The book read whose difficulty is nearest, to compare it with.
    pub reference: Option<usize>,
}

/// Ranks the novels similar to the seeds (`similar[i]` is seed i's list):
/// by how similar they are to how many books, weighted by the books, and by
/// how well their difficulty fits. `skip` leaves out books already owned or
/// hidden; a series appears once.
pub fn rank(seeds: &[Seed], similar: &[Vec<Similar>], level: Option<f64>, skip: impl Fn(&Deck) -> bool, limit: usize) -> Vec<Ranked> {
    let mut found: HashMap<i64, (Deck, f64, usize, f64)> = HashMap::new();
    for (i, list) in similar.iter().enumerate() {
        let Some(seed) = seeds.get(i) else { continue };
        for s in list {
            if s.deck.deck_id == seed.deck.deck_id || skip(&s.deck) {
                continue;
            }
            let key = s.deck.parent_deck_id.unwrap_or(s.deck.deck_id);
            let part = s.similarity.max(0.0) * seed.weight;
            let entry = found.entry(key).or_insert_with(|| (s.deck.clone(), 0.0, i, 0.0));
            entry.1 += part;
            if part > entry.3 {
                (entry.2, entry.3) = (i, part);
            }
        }
    }
    let read: Vec<(usize, f64)> =
        seeds.iter().enumerate().filter(|(_, s)| s.read()).filter_map(|(i, s)| Some((i, s.deck.difficulty_raw?))).collect();
    let mut ranked: Vec<Ranked> = found
        .into_values()
        .map(|(deck, sum, because, _)| {
            let reference = deck.difficulty_raw.and_then(|d| {
                read.iter().min_by(|a, b| (a.1 - d).abs().total_cmp(&(b.1 - d).abs())).map(|(i, _)| *i)
            });
            let score = sum * fit(deck.difficulty_raw, level);
            Ranked { deck, score, because, reference }
        })
        .filter(|r| r.score > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.deck.deck_id.cmp(&b.deck.deck_id)));
    // A sequel or spin-off that isn't filed under its series ("Hello,Hello and
    // Hello~piece of mind~") goes with it: the better-ranked one stands for both.
    let mut kept: Vec<Ranked> = Vec::new();
    for r in ranked {
        let title = loose(&base_title(&r.deck.original_title));
        let same = |other: &Ranked| {
            let o = loose(&base_title(&other.deck.original_title));
            let long_enough = |t: &str| title_key(t).chars().count() >= 4;
            title_key(&o) == title_key(&title)
                || (long_enough(&o) && continues(&title, &o))
                || (long_enough(&title) && continues(&o, &title))
        };
        if !kept.iter().any(same) {
            kept.push(r);
        }
        if kept.len() == limit {
            break;
        }
    }
    kept
}

/// Whether `title` is `head` with more after it, past a break or not: a
/// sequel's title often runs straight on ("…Hello~piece of mind~").
fn continues(title: &str, head: &str) -> bool {
    title.strip_prefix(head).is_some_and(|rest| starts_with_words(title, head) || rest.starts_with(|c: char| !c.is_ascii_alphanumeric()))
}

// ---- what the library shows ----------------------------------------------------

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BookRef {
    pub book_id: String,
    pub title: String,
    pub difficulty: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub deck_id: i64,
    pub title: String,
    pub romaji: Option<String>,
    pub difficulty: Option<f64>,
    /// Characters, for how long it would take at the reader's pace.
    pub chars: i64,
    /// Its page on jiten.moe: description, links to shops, word lists.
    pub url: String,
    pub because: BookRef,
    pub reference: Option<BookRef>,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Suggestions {
    pub enabled: bool,
    /// The difficulty the reader is comfortable at, on jiten.moe's scale.
    pub level: Option<f64>,
    /// The reader's speed in Japanese books, when enough is logged.
    pub chars_per_hour: Option<f64>,
    /// The books the suggestions come from.
    pub based_on: Vec<BookRef>,
    pub suggestions: Vec<Suggestion>,
    /// Why jiten.moe couldn't be asked (suggestions may still come from what's kept).
    pub error: Option<String>,
}

pub fn book_ref(seed: &Seed) -> BookRef {
    BookRef { book_id: seed.book_id.clone(), title: seed.title.clone(), difficulty: seed.deck.difficulty_raw }
}

impl Suggestion {
    pub fn new(ranked: &Ranked, seeds: &[Seed]) -> Self {
        let deck = &ranked.deck;
        Suggestion {
            deck_id: deck.deck_id,
            title: deck.original_title.clone(),
            romaji: deck.romaji_title.clone().filter(|t| !t.trim().is_empty() && *t != deck.original_title),
            difficulty: deck.difficulty_raw,
            chars: deck.character_count,
            url: deck.url(),
            because: book_ref(&seeds[ranked.because]),
            reference: ranked.reference.map(|i| book_ref(&seeds[i])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn deck(id: i64, title: &str, difficulty: f64) -> Deck {
        Deck {
            deck_id: id,
            original_title: title.into(),
            romaji_title: None,
            english_title: None,
            media_type: NOVEL,
            parent_deck_id: None,
            character_count: 100_000,
            difficulty_raw: Some(difficulty),
        }
    }

    fn seed(id: &str, deck: Deck, finished: bool, progress: f64, speed: Option<f64>) -> Seed {
        Seed { book_id: id.into(), title: deck.original_title.clone(), deck, finished, progress, chars_per_hour: speed, weight: 1.0 }
    }

    #[test]
    fn cleans_titles() {
        assert_eq!(clean_title("娘じゃなくて私が好きなの!?(2) (電撃文庫)"), "娘じゃなくて私が好きなの!?");
        assert_eq!(clean_title("【推しの子】"), "推しの子");
        assert_eq!(clean_title("コンビニ人間\u{3000}（文春文庫）"), "コンビニ人間");
        assert_eq!(base_title("ソードアート・オンライン1"), "ソードアート・オンライン");
        assert_eq!(base_title("薬屋のひとりごと ３"), "薬屋のひとりごと");
        assert_eq!(base_title("氷菓 第2巻"), "氷菓");
        assert_eq!(base_title("Spice and Wolf Vol. 4"), "Spice and Wolf");
        assert_eq!(base_title("下町ロケット 上"), "下町ロケット");
        assert_eq!(base_title("1Q84"), "1Q84");
        assert_eq!(base_title("海の上"), "海の上");
        assert_eq!(title_key("また、同じ夢を見ていた"), "また同じ夢を見ていた");
        assert_eq!(title_key("Re:ゼロから ＡＢＣ"), "reゼロからabc");
        assert_eq!(queries("ダンジョン飯 ワールドガイド 2 (ビームコミックス)"), ["ダンジョン飯 ワールドガイド 2", "ダンジョン飯 ワールドガイド", "ダンジョン飯"]);
    }

    #[test]
    fn matches_books_to_decks() {
        let series = deck(55244, "娘じゃなくて私が好きなの!?", 1.64);
        let mut volume = deck(60001, "娘じゃなくて私が好きなの!? 2", 1.7);
        volume.parent_deck_id = Some(55244);
        let mut manga = deck(104940, "娘じゃなくて私が好きなの!?", 2.2);
        manga.media_type = 9;
        let found = best_match("娘じゃなくて私が好きなの!?(2) (電撃文庫)", &[manga.clone(), volume.clone(), series.clone()]);
        assert_eq!(found.map(|d| d.deck_id), Some(55244));
        // A manga of the same name isn't the book.
        assert_eq!(best_match("娘じゃなくて私が好きなの!?", &[manga]), None);
        // An edition's subtitle; a deck whose title only shares a word doesn't count.
        assert_eq!(best_match("コンビニ人間 新装版", &[deck(1, "コンビニ人間", 2.2)]).map(|d| d.deck_id), Some(1));
        assert_eq!(best_match("人間失格", &[deck(2, "人間", 2.0)]), None);
        // The English title counts too.
        let mut howl = deck(3, "魔法使いハウルと火の悪魔", 2.4);
        howl.english_title = Some("Howl's Moving Castle".into());
        assert_eq!(best_match("Howl's Moving Castle", &[howl]).map(|d| d.deck_id), Some(3));
    }

    #[test]
    fn finds_the_comfortable_level() {
        // Read quickly up to 2.4; 3.1 was finished but slowly.
        let seeds = [
            seed("a", deck(1, "a", 2.0), true, 1.0, Some(9000.0)),
            seed("b", deck(2, "b", 2.4), true, 1.0, Some(8500.0)),
            seed("c", deck(3, "c", 3.1), true, 1.0, Some(5000.0)),
            seed("d", deck(4, "d", 3.6), false, 0.05, None),
        ];
        assert_eq!(comfortable_level(&seeds), Some(2.4));
        // Nothing read far yet: the middle of what's on the shelf.
        let unread = [seed("a", deck(1, "a", 2.0), false, 0.0, None), seed("b", deck(2, "b", 3.0), false, 0.1, None)];
        assert_eq!(comfortable_level(&unread), Some(2.5));
        assert_eq!(comfortable_level(&[]), None);
    }

    #[test]
    fn fits_a_little_above_the_level() {
        let at = |d: f64| fit(Some(d), Some(2.4));
        assert!(at(2.55) > 0.99);
        assert!(at(2.4) > at(3.0));
        assert!(at(2.0) > at(3.0), "easier beats harder by the same distance");
        assert!(at(4.0) < 0.01);
        assert_eq!(fit(None, Some(2.4)), fit(Some(2.0), None));
    }

    #[test]
    fn ranks_suggestions() {
        let seeds = [seed("a", deck(1, "コンビニ人間", 2.2), true, 1.0, None), seed("b", deck(2, "また、同じ夢を見ていた", 1.3), true, 1.0, None)];
        let similar = vec![
            vec![
                Similar { deck: deck(10, "信仰", 2.2), similarity: 0.6 },
                Similar { deck: deck(11, "電気サーカス", 2.9), similarity: 0.7 },
                Similar { deck: deck(12, "owned", 2.2), similarity: 0.9 },
                Similar { deck: deck(2, "また、同じ夢を見ていた", 1.3), similarity: 0.5 },
            ],
            vec![Similar { deck: deck(13, "君の膵臓をたべたい", 1.5), similarity: 0.65 }, Similar { deck: deck(10, "信仰", 2.2), similarity: 0.3 }],
        ];
        let owned: HashSet<i64> = [1, 2, 12].into();
        let ranked = rank(&seeds, &similar, Some(2.2), |d| owned.contains(&d.deck_id), 10);
        let ids: Vec<i64> = ranked.iter().map(|r| r.deck.deck_id).collect();
        // 信仰 is like both books and at the reader's level; the owned and the seeds themselves are left out.
        assert_eq!(ids[0], 10);
        assert!(!ids.contains(&12) && !ids.contains(&2) && !ids.contains(&1));
        assert_eq!(ranked[0].because, 0);
        // 電気サーカス (2.9) is compared with the hardest book read; 君の膵臓 (1.5) with the easiest.
        let by_id = |id| ranked.iter().find(|r| r.deck.deck_id == id).unwrap();
        assert_eq!(by_id(11).reference, Some(0));
        assert_eq!(by_id(13).reference, Some(1));
        assert_eq!(by_id(13).because, 1);
        // A series' volumes count as the series, once.
        let mut v1 = deck(20, "series 1", 2.2);
        v1.parent_deck_id = Some(19);
        let mut v2 = deck(21, "series 2", 2.2);
        v2.parent_deck_id = Some(19);
        let lists = vec![vec![Similar { deck: v1, similarity: 0.5 }, Similar { deck: v2, similarity: 0.5 }]];
        assert_eq!(rank(&seeds[..1], &lists, Some(2.2), |_| false, 10).len(), 1);
        // So do a book and its sequel filed apart.
        let lists = vec![vec![
            Similar { deck: deck(30, "Hello,Hello and Hello", 2.2), similarity: 0.6 },
            Similar { deck: deck(31, "Hello,Hello and Hello~piece of mind~", 2.2), similarity: 0.5 },
            Similar { deck: deck(32, "Hello world", 2.2), similarity: 0.4 },
        ]];
        let ids: Vec<i64> = rank(&seeds[..1], &lists, Some(2.2), |_| false, 10).iter().map(|r| r.deck.deck_id).collect();
        assert_eq!(ids, [30, 32]);
    }
}

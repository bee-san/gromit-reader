//! jiten.moe (https://jiten.moe): difficulty, learner popularity and tags for
//! the mokuro catalog's manga, and, with the reader's API key, how much of
//! each one they know, their jiten list, and titles like the ones they read.
//!
//! jiten's API terms welcome personal tools and ask that nobody bulk-download
//! decks' vocabularies (https://jiten.moe/guides/api-and-scraping). Gromit
//! reads deck details for one kind of media, a page of 50 a second, and lets
//! jiten work out coverage on its side; it never downloads a vocabulary list.

use anyhow::{anyhow, Context, Result};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

pub const API: &str = "https://api.jiten.moe";
const USER_AGENT: &str = concat!("GromitReader/", env!("CARGO_PKG_VERSION"), " (personal manga reader)");

/// jiten's media types (its MediaType enum).
pub const MANGA: i64 = 9;

/// Pages of the deck list are fetched this far apart.
const PAGE_GAP: Duration = Duration::from_secs(1);

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .into()
    })
}

/// Gromit's name, and the reader's key when there is one (sent only to jiten).
fn headers<B>(r: ureq::RequestBuilder<B>, key: &str) -> ureq::RequestBuilder<B> {
    let r = r.header("User-Agent", USER_AGENT).header("Accept", "application/json");
    if key.is_empty() { r } else { r.header("X-Api-Key", key) }
}

/// One request, waiting and trying again (three times at most) when jiten says
/// it's busy. An empty answer is `Null`.
fn request(method: &str, path: &str, key: &str, body: Option<&Value>) -> Result<Value> {
    let url = format!("{API}{path}");
    for attempt in 0..4 {
        let sent = match (method, body) {
            ("POST", Some(body)) => headers(agent().post(&url), key).send_json(body),
            ("POST", None) => headers(agent().post(&url), key).send_empty(),
            _ => headers(agent().get(&url), key).call(),
        };
        let mut response = sent.map_err(|e| anyhow!("couldn't reach jiten.moe: {e}"))?;
        let status = response.status().as_u16();
        match status {
            200..=299 => {
                let text = response
                    .body_mut()
                    .with_config()
                    .limit(32 * 1024 * 1024)
                    .read_to_string()
                    .context("jiten.moe's answer was cut short")?;
                if text.trim().is_empty() {
                    return Ok(Value::Null);
                }
                return serde_json::from_str(&text).context("jiten.moe sent something unexpected");
            }
            401 | 403 => return Err(anyhow!("jiten.moe didn't accept the API key. Check it in Settings → jiten.")),
            429 | 503 if attempt < 3 => {
                let wait = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(5 * (attempt + 1))
                    .min(120);
                std::thread::sleep(Duration::from_secs(wait));
            }
            _ => return Err(anyhow!("jiten.moe answered {status} for {path}")),
        }
    }
    Err(anyhow!("jiten.moe stayed busy; try again later"))
}

fn get(path: &str, key: &str) -> Result<Value> {
    request("GET", path, key, None)
}

/// Posts JSON to jiten with the reader's key.
pub fn post(path: &str, key: &str, body: &Value) -> Result<Value> {
    request("POST", path, key, Some(body))
}

fn query(s: &str) -> String {
    utf8_percent_encode(s, NON_ALPHANUMERIC).to_string()
}

/// What Gromit keeps of a jiten manga deck.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    pub id: i64,
    /// Its Japanese, romaji and English titles, then its aliases.
    pub titles: Vec<String>,
    /// jiten's difficulty on its 0–5 scale, learners' votes included.
    pub difficulty: Option<f64>,
    /// The share of the deck's words the reader knows, in percent (only with a key).
    pub coverage: Option<f64>,
    /// The share of its distinct words they know, in percent.
    pub unique_coverage: Option<f64>,
    pub words: i64,
    pub unique_words: i64,
    pub chars: i64,
    /// Volumes jiten has (its subdecks).
    pub volumes: i64,
    /// The deck's place in jiten's popularity order among manga, 1 first.
    pub learner_rank: i64,
    /// How many learners have it on a list.
    pub in_lists: i64,
    pub anilist_id: Option<i64>,
    /// jiten's genre numbers (its Genre enum).
    pub genres: Vec<i64>,
    /// Tags and how strongly each applies, 0–100.
    pub tags: Vec<(String, i64)>,
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn float(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

/// The AniList ID in a deck's links, if it has one.
pub fn anilist_id(links: Option<&Value>) -> Option<i64> {
    links?.as_array()?.iter().find_map(|l| {
        // jiten's LinkType 4 is AniList.
        if l.get("linkType").and_then(Value::as_i64) != Some(4) {
            return None;
        }
        let url = l.get("url")?.as_str()?;
        let id = url.trim_end_matches('/').rsplit('/').next()?;
        id.parse().ok()
    })
}

fn tags_of(v: &Value) -> Vec<(String, i64)> {
    v.get("tags")
        .and_then(Value::as_array)
        .map(|tags| {
            tags.iter()
                .filter_map(|t| Some((t.get("name")?.as_str()?.to_string(), t.get("percentage").and_then(Value::as_i64).unwrap_or(50))))
                .collect()
        })
        .unwrap_or_default()
}

fn genres_of(v: &Value) -> Vec<i64> {
    v.get("genres").and_then(Value::as_array).map(|g| g.iter().filter_map(Value::as_i64).collect()).unwrap_or_default()
}

impl Deck {
    /// A deck from jiten's DeckDto; `rank` is its place in the popularity order.
    pub fn from_api(v: &Value, rank: i64) -> Option<Deck> {
        let id = v.get("deckId")?.as_i64()?;
        let mut titles: Vec<String> = Vec::new();
        for key in ["originalTitle", "romajiTitle", "englishTitle"] {
            if let Some(t) = v.get(key).and_then(Value::as_str).filter(|t| !t.trim().is_empty()) {
                titles.push(t.to_string());
            }
        }
        if let Some(aliases) = v.get("aliases").and_then(Value::as_array) {
            titles.extend(aliases.iter().filter_map(Value::as_str).filter(|t| !t.trim().is_empty()).map(str::to_string));
        }
        let popularity = v.get("popularityCounts");
        Some(Deck {
            id,
            titles,
            difficulty: float(v, "difficultyRaw").filter(|d| *d >= 0.0),
            coverage: float(v, "coverage"),
            unique_coverage: float(v, "uniqueCoverage"),
            words: int(v, "wordCount"),
            unique_words: int(v, "uniqueWordCount"),
            chars: int(v, "characterCount"),
            volumes: int(v, "childrenDeckCount"),
            learner_rank: rank,
            in_lists: popularity.map(|p| int(p, "inLists")).unwrap_or(0),
            anilist_id: anilist_id(v.get("links")),
            genres: genres_of(v),
            tags: tags_of(v),
        })
    }
}

/// One page of the manga decks: how many there are, and the page's 50.
fn deck_page(key: &str, offset: usize) -> Result<(usize, Vec<Value>)> {
    let page = get(&format!("/api/media-deck/get-media-decks?mediaType={MANGA}&sortBy=popularity&sortOrder=1&offset={offset}"), key)?;
    let total = page.get("totalItems").and_then(Value::as_u64).unwrap_or(0) as usize;
    Ok((total, page.get("data").and_then(Value::as_array).cloned().unwrap_or_default()))
}

/// Every manga deck, most popular with learners first (50 a request, a second
/// apart). `progress(done, total)` follows the pages.
pub fn manga_decks(key: &str, progress: impl Fn(usize, usize)) -> Result<Vec<Deck>> {
    let mut decks = Vec::new();
    // Each page's offset, and its decks' place in `decks`.
    let mut pages: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
    let mut offset = 0usize;
    loop {
        let (total, data) = deck_page(key, offset)?;
        if data.is_empty() {
            break;
        }
        let first = decks.len();
        for d in &data {
            if let Some(deck) = Deck::from_api(d, decks.len() as i64 + 1) {
                decks.push(deck);
            }
        }
        pages.push((offset, first..decks.len()));
        offset += data.len();
        progress(offset.min(total), total);
        if offset >= total {
            break;
        }
        std::thread::sleep(PAGE_GAP);
    }
    if decks.is_empty() {
        return Err(anyhow!("jiten.moe listed no manga"));
    }
    if !key.is_empty() && decks.iter().any(counted) {
        // jiten says it has counted coverage a few seconds before it has written
        // all of it: pages with decks it hasn't counted yet are asked for again.
        let again: Vec<usize> = pages.iter().filter(|(_, r)| decks[r.clone()].iter().any(uncounted)).map(|(o, _)| *o).take(8).collect();
        if !again.is_empty() {
            std::thread::sleep(RECOUNT_PAUSE);
        }
        for offset in again {
            let Ok((_, data)) = deck_page(key, offset) else { continue };
            for fresh in data.iter().filter_map(|d| Deck::from_api(d, 0)) {
                if let Some(d) = decks.iter_mut().find(|d| d.id == fresh.id && uncounted(d)) {
                    (d.coverage, d.unique_coverage) = (fresh.coverage, fresh.unique_coverage);
                }
            }
            std::thread::sleep(PAGE_GAP);
        }
        forget_uncounted(&mut decks);
    }
    Ok(decks)
}

/// How long to wait before asking again for decks jiten hadn't counted yet.
const RECOUNT_PAUSE: Duration = Duration::from_secs(15);

/// A deck with some of its words known.
fn counted(d: &Deck) -> bool {
    d.coverage.is_some_and(|c| c > 0.0)
}

/// A deck with words and none of them known, for a reader who knows words
/// elsewhere: one jiten hasn't counted yet.
fn uncounted(d: &Deck) -> bool {
    d.coverage == Some(0.0) && d.words > 0
}

/// Decks still uncounted have no coverage (rather than 0%), when the reader
/// knows words in others.
fn forget_uncounted(decks: &mut [Deck]) {
    if decks.iter().any(counted) {
        for d in decks.iter_mut().filter(|d| uncounted(d)) {
            (d.coverage, d.unique_coverage) = (None, None);
        }
    }
}

/// A deck from a title search.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: i64,
    pub media_type: i64,
    pub titles: Vec<String>,
}

pub fn search(key: &str, title: &str) -> Result<Vec<Suggestion>> {
    let found = get(&format!("/api/media-deck/search-suggestions?query={}&limit=6", query(title)), key)?;
    Ok(found
        .get("suggestions")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    Some(Suggestion {
                        id: s.get("deckId")?.as_i64()?,
                        media_type: int(s, "mediaType"),
                        titles: ["originalTitle", "romajiTitle", "englishTitle"]
                            .iter()
                            .filter_map(|k| s.get(*k).and_then(Value::as_str).filter(|t| !t.is_empty()).map(str::to_string))
                            .collect(),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Any deck (a visual novel, game, anime or manga) as a taste anchor: what it's
/// like, how hard it is and how much of it the reader knows.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnchorDeck {
    pub id: i64,
    pub title: String,
    pub media_type: i64,
    pub difficulty: Option<f64>,
    pub coverage: Option<f64>,
    pub genres: Vec<i64>,
    pub tags: Vec<(String, i64)>,
    /// Manga jiten finds most like it: (deck, similarity 0–1).
    #[serde(default)]
    pub similar: Option<Vec<(i64, f64)>>,
}

pub fn anchor_deck(key: &str, id: i64) -> Result<AnchorDeck> {
    let detail = get(&format!("/api/media-deck/{id}/detail?pageSize=1"), key)?;
    let main = detail
        .get("data")
        .and_then(|d| d.get("mainDeck"))
        .ok_or_else(|| anyhow!("jiten.moe has no deck {id}"))?;
    Ok(AnchorDeck {
        id,
        title: main.get("originalTitle").and_then(Value::as_str).unwrap_or("").to_string(),
        media_type: int(main, "mediaType"),
        difficulty: float(main, "difficultyRaw").filter(|d| *d >= 0.0),
        coverage: float(main, "coverage"),
        genres: genres_of(main),
        tags: tags_of(main),
        similar: None,
    })
}

/// Manga jiten finds most like a deck (from its descriptions), most alike first.
pub fn similar_manga(key: &str, id: i64) -> Result<Vec<(i64, f64)>> {
    let found = get(&format!("/api/media-deck/get-similar-decks/{id}?limit=25&mediaType={MANGA}"), key)?;
    Ok(found
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|s| Some((s.get("deck")?.get("deckId")?.as_i64()?, s.get("similarity")?.as_f64()?)))
                .collect()
        })
        .unwrap_or_default())
}

/// A title on the reader's jiten list.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ListEntry {
    pub id: i64,
    pub title: String,
    pub media_type: i64,
    /// jiten's DeckStatus: 1 planning, 2 ongoing, 3 completed, 4 dropped, 5 paused.
    pub status: i64,
    pub favourite: bool,
}

pub fn media_list(key: &str) -> Result<Vec<ListEntry>> {
    let list = get("/api/user/media-list", key)?;
    Ok(list
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|e| {
                    Some(ListEntry {
                        id: e.get("deckId")?.as_i64()?,
                        title: e.get("originalTitle").and_then(Value::as_str).unwrap_or("").to_string(),
                        media_type: int(e, "mediaType"),
                        status: int(e, "status"),
                        favourite: e.get("isFavourite").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default())
}

/// What jiten knows of the reader: their known words and when it last worked
/// out their coverage.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub young: i64,
    pub mature: i64,
    pub mastered: i64,
    pub coverage_refreshed_at: Option<String>,
    pub coverage_dirty: bool,
}

pub fn account(key: &str) -> Result<Account> {
    let amount = get("/api/user/vocabulary/known-ids/amount", key)?;
    let meta = get("/api/user/metadata", key)?;
    Ok(Account {
        young: int(&amount, "young"),
        mature: int(&amount, "mature"),
        mastered: int(&amount, "mastered"),
        coverage_refreshed_at: meta.get("coverageRefreshedAt").and_then(Value::as_str).map(str::to_string),
        coverage_dirty: meta.get("coverageDirty").and_then(Value::as_bool).unwrap_or(false),
    })
}

/// Asks jiten to work out the reader's coverage again, from the words it has for them.
pub fn refresh_coverage(key: &str) -> Result<()> {
    request("POST", "/api/user/coverage/refresh", key, None).map(|_| ())
}

/// When jiten last worked out the reader's coverage (Unix ms), and whether it
/// has words since that it hasn't counted yet.
pub fn coverage_state(key: &str) -> Result<(Option<i64>, bool)> {
    let meta = get("/api/user/metadata", key)?;
    let at = meta.get("coverageRefreshedAt").and_then(Value::as_str).and_then(ms_of_iso);
    Ok((at, meta.get("coverageDirty").and_then(Value::as_bool).unwrap_or(false)))
}

/// Unix ms of an ISO 8601 time such as jiten sends ("2026-11-07T14:03:22.12Z"),
/// taken as UTC when it names no zone.
pub fn ms_of_iso(s: &str) -> Option<i64> {
    let days = crate::backend::days_of_date(s.get(..10)?)?;
    let time = s.get(11..)?;
    let num = |r: std::ops::Range<usize>| time.get(r).and_then(|t| t.parse::<i64>().ok());
    let (h, m, sec) = (num(0..2)?, num(3..5)?, num(6..8)?);
    let rest = &time[8..];
    let frac: String = rest.strip_prefix('.').unwrap_or("").chars().take_while(char::is_ascii_digit).collect();
    let ms = format!("{frac:0<3}").get(..3).and_then(|f| f.parse::<i64>().ok()).unwrap_or(0);
    // An offset such as +09:00 after the time.
    let zone = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(b'+') | Some(b'-') => {
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            let oh = zone.get(1..3)?.parse::<i64>().ok()?;
            let om = zone.get(4..6).and_then(|m| m.parse::<i64>().ok()).unwrap_or(0);
            sign * (oh * 60 + om) * 60_000
        }
        _ => 0,
    };
    Some(days * 86_400_000 + ((h * 60 + m) * 60 + sec) * 1000 + ms - offset)
}

/// ISO 8601 in UTC with milliseconds, as JavaScript's toISOString writes it.
pub fn iso_of_ms(ms: i64) -> String {
    let (days, rest) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    format!(
        "{}T{:02}:{:02}:{:02}.{:03}Z",
        crate::backend::date_of_days(days),
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn zero_coverage_is_uncounted_for_a_reader_who_knows_words() {
        let deck = |id: i64, coverage: Option<f64>, words: i64| Deck { id, coverage, unique_coverage: coverage, words, ..Deck::default() };
        let mut decks = vec![deck(1, Some(0.0), 500), deck(2, Some(81.7), 500), deck(3, Some(0.0), 0), deck(4, None, 500)];
        forget_uncounted(&mut decks);
        let coverage: Vec<Option<f64>> = decks.iter().map(|d| d.coverage).collect();
        assert_eq!(coverage, [None, Some(81.7), Some(0.0), None]);
        // Someone who knows no words yet really has 0% of everything.
        let mut new_reader = vec![deck(1, Some(0.0), 500), deck(2, Some(0.0), 300)];
        forget_uncounted(&mut new_reader);
        assert_eq!(new_reader[0].coverage, Some(0.0));
    }

    #[test]
    fn reads_times() {
        assert_eq!(ms_of_iso("1970-01-02T00:00:01.5Z"), Some(86_401_500));
        assert_eq!(ms_of_iso("2026-11-07T14:03:22.123456Z"), Some(1_794_060_202_123));
        assert_eq!(ms_of_iso("2026-11-07T23:03:22+09:00"), ms_of_iso("2026-11-07T14:03:22Z"));
        assert_eq!(ms_of_iso("2026-11-07T14:03:22"), ms_of_iso("2026-11-07T14:03:22.000Z"));
        assert_eq!(iso_of_ms(1_794_060_202_123), "2026-11-07T14:03:22.123Z");
        assert_eq!(ms_of_iso("not a date"), None);
    }

    #[test]
    fn reads_a_deck() {
        let v = json!({
            "deckId": 96859, "originalTitle": "よつばと！", "romajiTitle": "Yotsuba to!", "englishTitle": "Yotsuba&!",
            "aliases": ["Yotsuba!", ""], "characterCount": 167600, "wordCount": 63853, "uniqueWordCount": 7409,
            "difficultyRaw": 0.91, "coverage": 81.89, "uniqueCoverage": 44.19, "childrenDeckCount": 15,
            "popularityCounts": {"inLists": 156, "favourites": 84, "studyDecks": 147},
            "links": [{"linkType": 1, "url": "https://example.com/1"}, {"linkType": 4, "url": "https://anilist.co/manga/30104"}],
            "genres": [3, 14], "tags": [{"tagId": 223, "name": "Family", "percentage": 99}]
        });
        let d = Deck::from_api(&v, 1).unwrap();
        assert_eq!(d.id, 96859);
        assert_eq!(d.titles, ["よつばと！", "Yotsuba to!", "Yotsuba&!", "Yotsuba!"]);
        assert_eq!(d.anilist_id, Some(30104));
        assert_eq!((d.in_lists, d.volumes, d.learner_rank), (156, 15, 1));
        assert_eq!(d.tags, [("Family".to_string(), 99)]);
        assert_eq!(d.coverage, Some(81.89));
        // Without a key, jiten sends no coverage.
        let anonymous = Deck::from_api(&json!({"deckId": 1, "coverage": null}), 5).unwrap();
        assert_eq!(anonymous.coverage, None);
    }
}

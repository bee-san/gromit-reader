//! The catalog's extra data, kept on disk and refreshed in the background:
//! jiten's manga decks (once a day at most), AniList's members and
//! recommendations (weekly), the taste anchors (Tidepool's titles and your jiten
//! list, each matched to a jiten deck once), and AniList searches for the series
//! jiten doesn't have. The catalog page reads all of it from here at once, and
//! never waits on the network for it.
//!
//! Once a week it also sends the words you're learning in Anki to jiten
//! (see jiten_anki), so the coverage it fetches counts them.

use crate::anilist::{self, Media};
use crate::catalog::{self, normalize, without_edition, Catalog, Entry};
use crate::jiten_manga::{self, AnchorDeck, Deck, ListEntry, Suggestion};
use crate::jiten_anki::{self, Sent};
use crate::moe;
use crate::recs::{self, Anchor, Example, Model, Source, Space};
use crate::tidepool::TitleHours;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// jiten's decks (and your coverage in them) are fetched again after this.
pub const DECKS_STALE: i64 = 20 * HOUR;
const ANILIST_STALE: i64 = 6 * DAY;
const LIST_STALE: i64 = 6 * HOUR;
/// A title nobody could find is looked for again after this.
const MISS_RETRY: i64 = 30 * DAY;
/// Tidepool titles matched to jiten, most hours first.
const TIDEPOOL_TITLES: usize = 40;
/// Anchors whose similar manga are fetched, most hours first.
const SIMILAR_FOR: usize = 10;
/// Anki's words go to jiten this often; a send that failed is tried again after a day.
const ANKI_EVERY: i64 = 7 * DAY;
/// Every so often a send takes all the cards again, not only those reviewed since.
const ANKI_FULL_EVERY: i64 = 60 * DAY;
/// How long to wait for jiten to count coverage again after a send.
const COVERAGE_WAIT: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct AniCache {
    fetched_at: i64,
    by_id: HashMap<i64, Media>,
    /// Series jiten doesn't have, searched on AniList by title.
    searched: HashMap<String, Searched>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Searched {
    id: Option<i64>,
    at: i64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct AnchorCache {
    /// Tidepool titles → jiten decks (None: jiten had nothing).
    resolved: HashMap<String, Resolved>,
    /// The anchors' decks: visual novels, games, anime, manga.
    decks: HashMap<i64, AnchorDeck>,
    /// Your jiten list, as last fetched.
    list: Vec<ListEntry>,
    list_at: i64,
}

#[derive(Serialize, Deserialize, Clone)]
struct Resolved {
    deck: Option<i64>,
    at: i64,
}

/// Sending Anki's words to jiten.
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct AnkiSync {
    /// What came of the last send.
    pub last: Option<Sent>,
    /// The last send that worked (Unix ms): the next takes the cards reviewed since.
    pub ok_at: i64,
    /// The last full send, and the search and fields it used.
    pub full_at: i64,
    full_of: String,
}

/// A send to make in the background refresh: when it's due, or `now`.
pub struct AnkiRequest {
    pub options: jiten_anki::Options,
    pub now: bool,
}

#[derive(Default)]
struct Caches {
    loaded: bool,
    decks: Option<(i64, Vec<Deck>)>,
    anilist: AniCache,
    anchors: AnchorCache,
    anki: AnkiSync,
}

/// The background refresh, as the page follows it.
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub running: bool,
    /// anki, send and coverage (sending Anki's words), then jiten, anilist, anchors and search.
    pub step: String,
    pub done: usize,
    pub total: usize,
    pub error: Option<String>,
    pub finished_at: Option<i64>,
}

/// What Gromit's own database says about the catalog's series.
#[derive(Default)]
pub struct Reader {
    /// Series with a volume in the library.
    pub library: HashSet<String>,
    /// Series read in Gromit: (hours, the last day read, in days since 1970).
    pub reading: HashMap<String, (f64, i64)>,
    pub dismissed: HashSet<String>,
    pub examples: Vec<Example>,
}

/// The catalog joined to everything, and the model built from it.
pub struct Built {
    pub catalog: Catalog,
    pub decks: Vec<Deck>,
    pub space: Space,
    pub model: Model,
}

pub struct Enricher {
    dir: PathBuf,
    caches: Arc<Mutex<Caches>>,
    job: Arc<Mutex<Job>>,
}

fn now_ms() -> i64 {
    crate::db::now_ms()
}

fn lock<T>(m: &Mutex<T>) -> Result<MutexGuard<'_, T>> {
    m.lock().map_err(|_| anyhow!("busy"))
}

fn decks_file(dir: &Path) -> PathBuf {
    dir.join("jiten").join("manga.json")
}
fn anchors_file(dir: &Path) -> PathBuf {
    dir.join("jiten").join("anchors.json")
}
fn anilist_file(dir: &Path) -> PathBuf {
    dir.join("anilist").join("media.json")
}
fn anki_file(dir: &Path) -> PathBuf {
    dir.join("jiten").join("anki.json")
}

fn save<T: Serialize>(path: &Path, at: i64, value: &T) {
    let saved = serde_json::to_value(value).map_err(anyhow::Error::from).and_then(|v| moe::write_cached(path, at, &v));
    if let Err(e) = saved {
        eprintln!("keeping {}: {e:#}", path.display());
    }
}

fn load_caches(dir: &Path, c: &mut Caches) {
    if c.loaded {
        return;
    }
    c.loaded = true;
    if let Some((at, v)) = moe::read_cached(&decks_file(dir)) {
        c.decks = serde_json::from_value(v).ok().map(|d| (at, d));
    }
    if let Some((_, v)) = moe::read_cached(&anilist_file(dir)) {
        c.anilist = serde_json::from_value(v).unwrap_or_default();
    }
    if let Some((_, v)) = moe::read_cached(&anchors_file(dir)) {
        c.anchors = serde_json::from_value(v).unwrap_or_default();
    }
    if let Some((_, v)) = moe::read_cached(&anki_file(dir)) {
        c.anki = serde_json::from_value(v).unwrap_or_default();
    }
}

/// The jiten deck a Tidepool title names: one with that exact title, a visual
/// novel or game before a manga or anime; else one whose title starts the same.
pub fn choose(title: &str, found: &[Suggestion]) -> Option<i64> {
    let want = normalize(title);
    if want.chars().count() < 2 {
        return None;
    }
    let order = |media_type: i64| match media_type {
        7 => 0,
        6 => 1,
        9 => 2,
        4 => 3,
        8 => 4,
        1 => 5,
        _ => 9,
    };
    let exact: Vec<&Suggestion> = found.iter().filter(|s| s.titles.iter().any(|t| normalize(t) == want)).collect();
    let pool = if exact.is_empty() {
        let head: String = want.chars().take(6).collect();
        found.iter().filter(|s| s.titles.iter().any(|t| normalize(t).starts_with(&head))).collect()
    } else {
        exact
    };
    pool.into_iter().min_by_key(|s| order(s.media_type)).map(|s| s.id)
}

/// A manga deck as an anchor.
fn manga_anchor_deck(d: &Deck, title: &str, similar: Option<Vec<(i64, f64)>>) -> AnchorDeck {
    AnchorDeck {
        id: d.id,
        title: title.to_string(),
        media_type: jiten_manga::MANGA,
        difficulty: d.difficulty,
        coverage: d.coverage,
        genres: d.genres.clone(),
        tags: d.tags.clone(),
        similar,
    }
}

impl Enricher {
    /// `dir`: Gromit's cache folder.
    pub fn new(dir: PathBuf) -> Enricher {
        Enricher { dir, caches: Arc::new(Mutex::new(Caches::default())), job: Arc::new(Mutex::new(Job::default())) }
    }

    fn caches(&self) -> Result<MutexGuard<'_, Caches>> {
        let mut c = lock(&self.caches)?;
        load_caches(&self.dir, &mut c);
        Ok(c)
    }

    /// When jiten's decks were last fetched (Unix ms), if ever.
    pub fn decks_fetched_at(&self) -> Option<i64> {
        self.caches().ok()?.decks.as_ref().map(|d| d.0)
    }

    pub fn job(&self) -> Job {
        self.job.lock().map(|j| j.clone()).unwrap_or_default()
    }

    /// How sending Anki's words to jiten has gone.
    pub fn anki_sync(&self) -> AnkiSync {
        self.caches().map(|c| c.anki.clone()).unwrap_or_default()
    }

    /// The catalog joined to jiten's decks as kept, if they've come once.
    fn joined(&self, series: &[Value]) -> Option<(Catalog, Vec<i64>)> {
        let c = self.caches().ok()?;
        let decks = &c.decks.as_ref()?.1;
        let catalog = Catalog::build(series, decks, &HashMap::new(), &HashMap::new());
        let ids = catalog.entries.iter().map(|e| e.deck.map(|d| decks[d].id).unwrap_or(-1)).collect();
        Some((catalog, ids))
    }

    /// Each series' lead edition, by name: editions share a jiten deck.
    pub fn leads(&self, series: &[Value]) -> HashMap<String, String> {
        let Some((catalog, _)) = self.joined(series) else { return HashMap::new() };
        catalog.entries.iter().map(|e| (e.name.clone(), catalog.entries[e.lead].name.clone())).collect()
    }

    /// The jiten decks of these series, in order, where they have one.
    pub fn deck_ids(&self, series: &[Value], names: &[String]) -> Vec<i64> {
        let Some((catalog, ids)) = self.joined(series) else { return Vec::new() };
        names.iter().filter_map(|n| catalog.by_name(n)).map(|i| ids[i]).filter(|id| *id >= 0).collect()
    }

    /// Everything the catalog needs, from what's kept. None until jiten's decks have come once.
    pub fn build(&self, series: &[Value], reader: &Reader, tidepool: &[TitleHours], today: i64) -> Option<Built> {
        let c = self.caches().ok()?;
        let decks = c.decks.as_ref()?.1.clone();
        let searched: HashMap<String, i64> = c.anilist.searched.iter().filter_map(|(k, s)| Some((k.clone(), s.id?))).collect();
        let catalog = Catalog::build(series, &decks, &c.anilist.by_id, &searched);
        let space = Space::new(&decks);
        let mut anchors: Vec<Anchor> = Vec::new();
        for t in tidepool.iter().take(TIDEPOOL_TITLES) {
            let Some(id) = c.anchors.resolved.get(&t.title).and_then(|r| r.deck) else { continue };
            let Some(deck) = c.anchors.decks.get(&id) else { continue };
            if let Some(a) = anchors.iter_mut().find(|a| a.deck.id == id) {
                // Two Tidepool titles for one deck: their hours add up.
                a.hours = Some(a.hours.unwrap_or(0.0) + t.hours);
                a.last_day = a.last_day.max(crate::backend::days_of_date(&t.last_day));
                continue;
            }
            anchors.push(Anchor {
                title: t.title.clone(),
                source: Source::Tidepool,
                hours: Some(t.hours),
                last_day: crate::backend::days_of_date(&t.last_day),
                status: None,
                deck: deck.clone(),
            });
        }
        for e in &c.anchors.list {
            let Some(deck) = c.anchors.decks.get(&e.id) else { continue };
            if let Some(a) = anchors.iter_mut().find(|a| a.deck.id == e.id) {
                a.status = Some(e.status);
                continue;
            }
            anchors.push(Anchor { title: e.title.clone(), source: Source::JitenList, hours: None, last_day: None, status: Some(e.status), deck: deck.clone() });
        }
        // AniList ids → decks, for recommendations from manga read in Gromit.
        let by_anilist: HashMap<i64, i64> = decks.iter().filter_map(|d| Some((d.anilist_id?, d.id))).collect();
        let mut recommended: HashMap<i64, Vec<i64>> = HashMap::new();
        for (name, (hours, day)) in &reader.reading {
            let Some(i) = catalog.by_name(name) else { continue };
            let entry = &catalog.entries[i];
            let Some(d) = entry.deck.map(|d| &decks[d]) else { continue };
            if let Some(m) = &entry.anilist {
                recommended.insert(d.id, m.recommendations.iter().filter_map(|id| by_anilist.get(id).copied()).collect());
            }
            if let Some(a) = anchors.iter_mut().find(|a| a.deck.id == d.id) {
                // Tidepool logs Gromit's reading too: count it once.
                a.hours = Some(a.hours.unwrap_or(0.0).max(*hours));
                a.last_day = a.last_day.max(Some(*day));
                continue;
            }
            let similar = c.anchors.decks.get(&d.id).and_then(|a| a.similar.clone());
            let title = if entry.native.is_empty() { entry.name.clone() } else { entry.native.clone() };
            anchors.push(Anchor { title: title.clone(), source: Source::Gromit, hours: Some(*hours), last_day: Some(*day), status: None, deck: manga_anchor_deck(d, &title, similar) });
        }
        for name in &reader.dismissed {
            let Some(i) = catalog.by_name(name) else { continue };
            let entry = &catalog.entries[i];
            let Some(d) = entry.deck.map(|d| &decks[d]) else { continue };
            anchors.push(Anchor { title: entry.name.clone(), source: Source::NotForMe, hours: None, last_day: None, status: None, deck: manga_anchor_deck(d, &entry.name, None) });
        }
        let weights = recs::train(&reader.examples, recs::PRIOR);
        let stretch = recs::learned_stretch(&reader.examples);
        let model = Model::new(anchors, &space, today, weights, stretch, &recommended);
        drop(c);
        Some(Built { catalog, decks, space, model })
    }

    /// Adds jiten's and AniList's numbers, the editions, the band and the
    /// For you score to each series of the catalog.
    pub fn annotate(&self, series: &mut [Value], built: &Built, reader: &Reader) {
        let Built { catalog, decks, space, model } = built;
        for v in series.iter_mut() {
            let Some(name) = v.get("name").and_then(Value::as_str).map(str::to_string) else { continue };
            let Some(i) = catalog.by_name(&name) else { continue };
            let entry = &catalog.entries[i];
            let deck = entry.deck.map(|d| &decks[d]);
            let lead = entry.lead == i;
            let fields = json!({
                "jiten": deck.map(|d| json!({
                    "deckId": d.id,
                    "difficulty": d.difficulty,
                    "coverage": d.coverage,
                    "uniqueCoverage": d.unique_coverage,
                    "newWordsPerPage": catalog::new_words_per_page(entry, d),
                    "learnerRank": d.learner_rank,
                    "inLists": d.in_lists,
                    "uniqueWords": d.unique_words,
                })),
                "anilist": entry.anilist.as_ref().map(|m| json!({
                    "id": m.id, "members": m.members, "favourites": m.favourites, "meanScore": m.mean_score,
                })),
                "lead": lead,
                "editions": if lead { catalog.editions(i) } else { Vec::new() },
                "band": deck.and_then(|d| model.band(d.difficulty)),
                "forYou": deck
                    .filter(|d| lead && d.difficulty.is_some() && !reader.dismissed.contains(&entry.name))
                    .map(|d| model.score(&model.parts(entry, d, space))),
            });
            if let (Some(obj), Value::Object(add)) = (v.as_object_mut(), fields) {
                obj.extend(add);
            }
        }
    }

    /// The anchors the profile is built from, strongest first, and its strongest tags.
    pub fn profile(&self, built: &Built) -> Value {
        let mut anchors: Vec<&(Anchor, f64, recs::Vector)> = built.model.anchors.iter().collect();
        anchors.sort_by(|a, b| b.1.total_cmp(&a.1));
        json!({
            "anchors": anchors.iter().map(|(a, w, _)| json!({
                "title": if a.deck.title.is_empty() { &a.title } else { &a.deck.title },
                "source": a.source,
                "hours": a.hours,
                "status": a.status,
                "mediaType": a.deck.media_type,
                "difficulty": a.deck.difficulty,
                "coverage": a.deck.coverage,
                "weight": w,
            })).collect::<Vec<_>>(),
            "tags": recs::top_of_profile(&built.model.profile, 12),
            "level": built.model.level,
            "stretch": built.model.stretch,
            "target": built.model.target,
            "weights": built.model.weights,
        })
    }

    /// Starts the background refresh unless it's running. `force` fetches
    /// everything again, however recent; `anki` sends Anki's words first, when due.
    #[allow(clippy::too_many_arguments)]
    pub fn start(&self, key: String, force: bool, series: Vec<Value>, tidepool: Vec<TitleHours>, gromit_decks: Vec<i64>, anki: Option<AnkiRequest>) -> bool {
        {
            let Ok(mut job) = self.job.lock() else { return false };
            if job.running {
                return false;
            }
            *job = Job { running: true, step: "jiten".into(), ..Job::default() };
        }
        if let Ok(mut c) = self.caches.lock() {
            load_caches(&self.dir, &mut c);
        }
        let (dir, caches, job) = (self.dir.clone(), self.caches.clone(), self.job.clone());
        std::thread::spawn(move || {
            let send = || match &anki {
                Some(request) => send_anki(&dir, &caches, &job, &key, request).unwrap_or_else(|e| {
                    note(&job, e);
                    false
                }),
                None => false,
            };
            let run = |force: bool| refresh(&dir, &caches, &job, &key, force, &series, &tidepool, &gromit_decks);
            // Anki's words go first, so the coverage fetched counts them. On a first
            // run the catalog's data comes first instead, and the decks again after.
            let first = lock(&caches).map(|c| c.decks.is_none()).unwrap_or(true);
            let result = if first {
                let result = run(force);
                if result.is_ok() && send() { run(false) } else { result }
            } else {
                send();
                run(force)
            };
            if let Ok(mut j) = job.lock() {
                j.running = false;
                j.finished_at = Some(now_ms());
                if let Err(e) = result {
                    j.error = Some(format!("{e:#}"));
                }
            }
        });
        true
    }
}

fn step(job: &Mutex<Job>, name: &str, total: usize) {
    if let Ok(mut j) = job.lock() {
        (j.step, j.done, j.total) = (name.to_string(), 0, total);
    }
}

fn progress(job: &Mutex<Job>, done: usize, total: usize) {
    if let Ok(mut j) = job.lock() {
        (j.done, j.total) = (done, total);
    }
}

/// Notes a failure that doesn't stop the rest.
fn note(job: &Mutex<Job>, e: anyhow::Error) {
    if let Ok(mut j) = job.lock() {
        j.error.get_or_insert_with(|| format!("{e:#}"));
    }
}

/// Sends Anki's words to jiten when a send is due (or asked for), then has
/// jiten count coverage again and waits a while for it to. True when jiten
/// took any of them.
fn send_anki(dir: &Path, caches: &Mutex<Caches>, job: &Mutex<Job>, key: &str, request: &AnkiRequest) -> Result<bool> {
    let now = now_ms();
    let state = lock(caches)?.anki.clone();
    let due = request.now
        || match &state.last {
            None => true,
            Some(last) => now - last.at > if last.error.is_some() { DAY } else { ANKI_EVERY },
        };
    if key.is_empty() || !due {
        return Ok(false);
    }
    let finish = |sent: Sent| -> Result<()> {
        let mut c = lock(caches)?;
        if sent.error.is_none() {
            c.anki.ok_at = sent.at;
            if sent.full {
                c.anki.full_at = sent.at;
                c.anki.full_of = request.options.signature();
            }
        }
        c.anki.last = Some(sent);
        save(&anki_file(dir), now, &c.anki);
        Ok(())
    };
    if !jiten_anki::reachable(&request.options.url) {
        // A weekly send waits for Anki to be open; only one asked for says it isn't.
        if request.now {
            let error = format!("Anki isn't open (or AnkiConnect isn't installed) at {}.", request.options.url);
            finish(Sent { at: now, error: Some(error), ..Sent::default() })?;
        }
        return Ok(false);
    }
    let full = state.full_at == 0 || state.full_of != request.options.signature() || now - state.full_at > ANKI_FULL_EVERY;
    step(job, "anki", 0);
    let sent = jiten_anki::send(key, &request.options, (!full).then_some(state.ok_at), now, |name, done, total| {
        if let Ok(mut j) = job.lock() {
            (j.step, j.done, j.total) = (name.to_string(), done, total);
        }
    });
    let sent = match sent {
        Ok(sent) => sent,
        Err(e) => {
            finish(Sent { at: now, full, error: Some(format!("{e:#}")), ..Sent::default() })?;
            return Err(e);
        }
    };
    let changed = sent.imported + sent.updated > 0;
    finish(sent)?;
    if changed {
        // jiten counts coverage in the background; the decks are fetched again once it has.
        step(job, "coverage", 0);
        jiten_manga::refresh_coverage(key)?;
        let start = std::time::Instant::now();
        while start.elapsed() < COVERAGE_WAIT {
            std::thread::sleep(Duration::from_secs(5));
            if let (Some(at), false) = jiten_manga::coverage_state(key)? {
                if at >= now - 5_000 {
                    // jiten says it's done a little before it has written it all.
                    std::thread::sleep(Duration::from_secs(10));
                    break;
                }
            }
        }
    }
    Ok(changed)
}

#[allow(clippy::too_many_arguments)]
fn refresh(dir: &Path, caches: &Mutex<Caches>, job: &Mutex<Job>, key: &str, force: bool, series: &[Value], tidepool: &[TitleHours], gromit_decks: &[i64]) -> Result<()> {
    let now = now_ms();
    let gap = |ms: u64| std::thread::sleep(Duration::from_millis(ms));

    // 1. jiten's manga decks, with your coverage when there's a key: daily, or
    //    as soon as jiten has counted your coverage again since they were fetched.
    step(job, "jiten", 0);
    let decks_at = lock(caches)?.decks.as_ref().map(|d| d.0).unwrap_or(0);
    let mut stale = force || now - decks_at > DECKS_STALE;
    if !stale && !key.is_empty() {
        match jiten_manga::coverage_state(key) {
            Ok((Some(at), _)) => stale = at > decks_at,
            Ok(_) => {}
            Err(e) => note(job, e),
        }
    }
    if stale {
        let mut decks = jiten_manga::manga_decks(key, |d, t| progress(job, d, t))?;
        let mut c = lock(caches)?;
        // Decks jiten hadn't counted yet keep the coverage they had.
        if let (false, Some((_, old))) = (key.is_empty(), c.decks.as_ref()) {
            let old: HashMap<i64, &Deck> = old.iter().map(|d| (d.id, d)).collect();
            for d in decks.iter_mut().filter(|d| d.coverage.is_none()) {
                if let Some(o) = old.get(&d.id).filter(|o| o.coverage.is_some_and(|c| c > 0.0)) {
                    (d.coverage, d.unique_coverage) = (o.coverage, o.unique_coverage);
                }
            }
        }
        save(&decks_file(dir), now, &decks);
        c.decks = Some((now, decks));
    }
    let decks = lock(caches)?.decks.as_ref().map(|d| d.1.clone()).unwrap_or_default();

    // 2. AniList members and recommendations, through jiten's AniList links.
    let mut ids: Vec<i64> = decks.iter().filter_map(|d| d.anilist_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let (ani_at, missing) = {
        let c = lock(caches)?;
        (c.anilist.fetched_at, ids.iter().filter(|id| !c.anilist.by_id.contains_key(id)).count())
    };
    if force || now - ani_at > ANILIST_STALE || missing > 20 {
        step(job, "anilist", ids.len());
        match anilist::by_ids(&ids, |d, t| progress(job, d, t)) {
            Ok(media) => {
                let mut c = lock(caches)?;
                for m in media {
                    c.anilist.by_id.insert(m.id, m);
                }
                c.anilist.fetched_at = now;
                save(&anilist_file(dir), now, &c.anilist);
            }
            Err(e) => note(job, e),
        }
    }

    // 3. Anchors: your jiten list, Tidepool's titles matched to jiten decks,
    //    those decks, and the manga jiten finds most like your top reads.
    step(job, "anchors", 0);
    let list_at = lock(caches)?.anchors.list_at;
    if !key.is_empty() && (force || now - list_at > LIST_STALE) {
        match jiten_manga::media_list(key) {
            Ok(list) => {
                let mut c = lock(caches)?;
                c.anchors.list = list;
                c.anchors.list_at = now;
            }
            Err(e) => note(job, e),
        }
    }
    let titles: Vec<&TitleHours> = tidepool.iter().take(TIDEPOOL_TITLES).collect();
    let unresolved: Vec<&TitleHours> = {
        let c = lock(caches)?;
        titles
            .iter()
            .filter(|t| c.anchors.resolved.get(&t.title).is_none_or(|r| r.deck.is_none() && now - r.at > MISS_RETRY))
            .copied()
            .collect()
    };
    progress(job, 0, unresolved.len());
    for (i, t) in unresolved.iter().enumerate() {
        match jiten_manga::search(key, &t.title) {
            Ok(found) => {
                let deck = choose(&t.title, &found);
                lock(caches)?.anchors.resolved.insert(t.title.clone(), Resolved { deck, at: now });
            }
            Err(e) => {
                note(job, e);
                break;
            }
        }
        progress(job, i + 1, unresolved.len());
        gap(600);
    }
    let wanted: Vec<i64> = {
        let c = lock(caches)?;
        let mut ids: Vec<i64> = titles.iter().filter_map(|t| c.anchors.resolved.get(&t.title).and_then(|r| r.deck)).collect();
        ids.extend(c.anchors.list.iter().map(|e| e.id));
        ids.retain(|id| !c.anchors.decks.contains_key(id));
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    for id in wanted {
        match jiten_manga::anchor_deck(key, id) {
            Ok(d) => {
                lock(caches)?.anchors.decks.insert(id, d);
            }
            Err(e) => note(job, e),
        }
        gap(400);
    }
    // Manga read in Gromit are anchors too.
    {
        let mut c = lock(caches)?;
        for id in gromit_decks {
            if let Some(d) = decks.iter().find(|d| d.id == *id) {
                let title = d.titles.first().cloned().unwrap_or_default();
                c.anchors.decks.entry(*id).or_insert_with(|| manga_anchor_deck(d, &title, None));
            }
        }
    }
    let lacking: Vec<i64> = {
        let c = lock(caches)?;
        let mut top: Vec<i64> = titles.iter().filter_map(|t| c.anchors.resolved.get(&t.title).and_then(|r| r.deck)).take(SIMILAR_FOR).collect();
        top.extend(c.anchors.list.iter().filter(|e| matches!(e.status, 2 | 3)).map(|e| e.id));
        top.extend(gromit_decks.iter().take(5));
        top.retain(|id| c.anchors.decks.get(id).is_some_and(|d| d.similar.is_none()));
        let mut seen = HashSet::new();
        top.retain(|id| seen.insert(*id));
        top
    };
    for id in lacking {
        match jiten_manga::similar_manga(key, id) {
            Ok(similar) => {
                if let Some(d) = lock(caches)?.anchors.decks.get_mut(&id) {
                    d.similar = Some(similar);
                }
            }
            Err(e) => note(job, e),
        }
        gap(400);
    }
    {
        let c = lock(caches)?;
        save(&anchors_file(dir), now, &c.anchors);
    }

    // 4. AniList popularity for the series jiten doesn't have, by title (slowly: once each).
    let unmatched: Vec<Entry> = {
        let c = lock(caches)?;
        let catalog = Catalog::build(series, &decks, &HashMap::new(), &HashMap::new());
        catalog
            .entries
            .into_iter()
            .filter(|e| e.deck.is_none())
            .filter(|e| c.anilist.searched.get(&e.name).is_none_or(|s| s.id.is_none() && now - s.at > MISS_RETRY))
            .collect()
    };
    step(job, "search", unmatched.len());
    for (i, e) in unmatched.iter().enumerate() {
        let title = [&e.native, &e.romaji].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_else(|| without_edition(&e.name));
        match anilist::search(&title) {
            Ok(found) => {
                // Only a title whose Japanese title agrees, when the catalog has one.
                let found = found.filter(|m| e.native.is_empty() || normalize(&m.native) == normalize(&e.native));
                let mut c = lock(caches)?;
                c.anilist.searched.insert(e.name.clone(), Searched { id: found.as_ref().map(|m| m.id), at: now });
                if let Some(m) = found {
                    c.anilist.by_id.insert(m.id, m);
                }
                if (i + 1) % 10 == 0 || i + 1 == unmatched.len() {
                    save(&anilist_file(dir), c.anilist.fetched_at.max(1), &c.anilist);
                }
            }
            Err(e) => {
                note(job, e);
                break;
            }
        }
        progress(job, i + 1, unmatched.len());
        std::thread::sleep(anilist::GAP);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: i64, media_type: i64, titles: &[&str]) -> Suggestion {
        Suggestion { id, media_type, titles: titles.iter().map(|t| t.to_string()).collect() }
    }

    #[test]
    fn chooses_the_deck_a_title_names() {
        let found = [s(115728, 1, &["Summer Pockets"]), s(78, 7, &["Summer Pockets"]), s(1, 7, &["Summer Pockets REFLECTION BLUE"])];
        // The visual novel before the anime of the same name.
        assert_eq!(choose("Summer Pockets", &found), Some(78));
        assert_eq!(choose("Summer Pockets REFLECTION BLUE", &found), Some(1));
        // No exact title: one that starts the same.
        assert_eq!(choose("NEKOPARA Vol.4", &[s(5, 7, &["ネコぱらvol.4"]), s(6, 7, &["NEKOPARA Vol.4 ～ネコとパティシエ～"])]), Some(6));
        assert_eq!(choose("Unknown game", &[s(9, 1, &["Something else"])]), None);
    }
}

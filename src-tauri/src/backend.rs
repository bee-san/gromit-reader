//! Everything the UI asks of the backend that doesn't need a window: books,
//! positions, notes, settings, the reading log and its statistics, comics and
//! OCR, Claude explanations, AnkiConnect and Matcha sync.
//!
//! The app calls `Backend::call` through one Tauri command; the dev server
//! (devserver.rs) calls the same thing over HTTP, so the UI can be driven in a
//! browser against the real backend.

use crate::comic::{self, TextPage};
use crate::db::{Book, BookStat, Db, DevicePosition, NewBook, NewNote, PageRead, Position, SmartVolume};
use crate::tz::Zone;
use crate::smart::{self, Key};
use crate::{anki, catalog, claude, enrich, epub, jiten, jiten_anki, jiten_manga, moe, ppocr, recs, sync, tidepool};
use anyhow::{anyhow, Context, Result};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Inside a book's URL space, paths under this prefix are Gromit's own: the
/// whole file (for PDF.js) and a saved cover.
pub const OWN_PREFIX: &str = "_gromit/";

/// The book ID under which files from Settings' folders are served: `_local/<full path>`.
pub const LOCAL_ID: &str = "_local";

/// The book ID under which mokuro.moe's covers are served, from Gromit's
/// cache: `_moe/cover/<the catalog's cover path>`.
pub const MOE_ID: &str = "_moe";

/// The book ID under which covers of jiten.moe's suggestions are served, from
/// Gromit's cache: `_jiten/cover/<deck id>`.
pub const JITEN_ID: &str = "_jiten";

/// Pictures (kind "image") or music ("audio") in a folder and its subfolders, sorted by path.
pub fn list_folder(dir: &Path, kind: &str) -> Vec<String> {
    let extensions: &[&str] = if kind == "audio" {
        &["mp3", "m4a", "ogg", "opus", "flac", "wav", "aac"]
    } else {
        &["jpg", "jpeg", "png", "webp", "avif", "bmp"]
    };
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if out.len() < 5000 {
                    stack.push(path);
                }
            } else if path
                .extension()
                .is_some_and(|e| extensions.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()))
            {
                out.push(path.to_string_lossy().into_owned());
            }
        }
    }
    out.sort_by(|a, b| comic::natural_cmp(a, b));
    out
}

pub struct Backend {
    pub db: Db,
    pub data_dir: PathBuf,
    /// Open archives (EPUB or comic), keyed by book ID, so serving each image doesn't reopen the zip.
    archives: Mutex<HashMap<String, epub::Archive>>,
    /// Parsed .mokuro files, keyed by book ID.
    mokuro: Mutex<HashMap<String, Vec<TextPage>>>,
    /// Comics' page sizes, keyed by book ID (read from the images once per run).
    page_sizes: Mutex<HashMap<String, Vec<[u32; 2]>>>,
    /// The manga OCR model once loaded, or why it couldn't be and when that was (it's tried again a minute on).
    ocr: Mutex<Option<std::result::Result<ppocr::MangaOcr, (String, std::time::Instant)>>>,
    /// Downloading the OCR model from Hugging Face, the first time a page needs it.
    ocr_download: Arc<Mutex<OcrDownload>>,
    /// mokuro.moe's series list and when it was fetched (Unix ms), once read from the site or the disk cache.
    moe_library: Mutex<Option<(i64, Value)>>,
    /// Series' volume lists by name, likewise.
    moe_series: Mutex<HashMap<String, (i64, Value)>>,
    /// Volumes being added from mokuro.moe, in order; one downloads at a time.
    moe_queue: Arc<Mutex<moe::Queue>>,
    /// Smart downloads: their thread's doorbell and what they last did (smart.rs).
    smart: smart::Runner,
    /// jiten's and AniList's data for the catalog, the taste anchors, and their refresh.
    enricher: enrich::Enricher,
    /// Held while suggestions are worked out, so two at once don't both ask jiten.moe.
    jiten_busy: Mutex<()>,
    /// Books named on the command line ("Open with Gromit Reader"), until the library takes them.
    pub launch_files: Mutex<Vec<String>>,
}

const DAY_MS: i64 = 86_400_000;

fn args<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).context("the request's arguments don't fit")
}

fn to_value<T: Serialize>(v: T) -> Result<Value> {
    Ok(serde_json::to_value(v)?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Id {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BookPage {
    id: String,
    page: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportOutcome {
    books: Vec<Book>,
    errors: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenedBook {
    book: Book,
    /// EPUB: the reading order.
    spine: Vec<String>,
    spine_sizes: Vec<u64>,
    toc: Vec<epub::TocEntry>,
    /// Characters per hour at this book's pace so far, or the reader's overall pace.
    chars_per_hour: Option<f64>,
    /// Comics: the page images, in order.
    pages: Vec<String>,
    /// Comics: whether a .mokuro file supplies the text.
    has_mokuro: bool,
    /// Comics: each page's [width, height] in pixels, [0, 0] where unknown.
    page_sizes: Vec<[u32; 2]>,
}

/// The format of a file, from its extension.
pub fn format_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "epub" => Some("epub"),
        "cbz" | "zip" | "mokuro" => Some("comic"),
        "pdf" => Some("pdf"),
        _ => None,
    }
}

/// Civil date (YYYY-MM-DD) of a count of days since 1970-01-01.
pub fn date_of_days(days: i64) -> String {
    // Howard Hinnant's algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

/// Days in a row with reading, ending today (or yesterday, if nothing yet today).
pub fn streak(read_days: &HashSet<String>, today_days: i64) -> i64 {
    let mut day = today_days;
    if !read_days.contains(&date_of_days(day)) {
        day -= 1;
    }
    let mut n = 0;
    while read_days.contains(&date_of_days(day)) {
        n += 1;
        day -= 1;
    }
    n
}

impl Backend {
    pub fn open(data_dir: PathBuf) -> Result<Self> {
        Ok(Self {
            db: Db::open(&data_dir)?,
            enricher: enrich::Enricher::new(data_dir.join("cache")),
            data_dir,
            archives: Mutex::new(HashMap::new()),
            mokuro: Mutex::new(HashMap::new()),
            page_sizes: Mutex::new(HashMap::new()),
            ocr: Mutex::new(None),
            ocr_download: Arc::new(Mutex::new(OcrDownload::default())),
            moe_library: Mutex::new(None),
            moe_series: Mutex::new(HashMap::new()),
            moe_queue: Arc::new(Mutex::new(moe::Queue::default())),
            smart: smart::Runner::default(),
            jiten_busy: Mutex::new(()),
            launch_files: Mutex::new(Vec::new()),
        })
    }

    fn setting_str(&self, key: &str) -> Option<String> {
        self.db.setting(key).ok().flatten().and_then(|v| v.as_str().map(str::to_string))
    }

    fn setting_bool(&self, key: &str, default: bool) -> bool {
        self.db.setting(key).ok().flatten().and_then(|v| v.as_bool()).unwrap_or(default)
    }

    fn book(&self, id: &str) -> Result<Book> {
        self.db.book(id)?.ok_or_else(|| anyhow!("That book is no longer in the library."))
    }

    /// Answers one request from the UI.
    pub fn call(&self, cmd: &str, a: Value) -> Result<Value> {
        match cmd {
            "import_books" => {
                #[derive(Deserialize)]
                struct A {
                    paths: Vec<String>,
                }
                let A { paths } = args(a)?;
                to_value(self.import(&paths))
            }
            "list_books" => {
                self.finish_moe_downloads();
                self.adopt_moe_downloads();
                to_value(self.db.books()?)
            }
            // The catalog and its series come from the cache, however old, so they
            // show at once; the page asks again with `refresh` when they're stale.
            "moe_library" => {
                #[derive(Deserialize, Default)]
                #[serde(default)]
                struct A {
                    refresh: bool,
                }
                let A { refresh } = args(a).unwrap_or_default();
                let cached = if refresh { None } else { self.moe_library_cached()? };
                let (at, series) = match cached {
                    Some(kept) => kept,
                    None => self.fetch_moe_library()?,
                };
                // jiten's and AniList's numbers, editions, difficulty for you and the For you score.
                let mut series = match series {
                    Value::Array(list) => list,
                    _ => Vec::new(),
                };
                let mut model = Value::Null;
                match self.reader_state(&series) {
                    Ok(reader) => {
                        if let Some(built) = self.enricher.build(&series, &reader, &self.tidepool_titles(), crate::db::now_ms() / DAY_MS) {
                            self.enricher.annotate(&mut series, &built, &reader);
                            let m = &built.model;
                            model = json!({ "level": m.level, "target": m.target, "stretch": m.stretch, "weights": m.weights });
                        }
                    }
                    Err(e) => eprintln!("reading for the catalog: {e:#}"),
                }
                Ok(json!({ "fetchedAt": at, "series": series, "model": model }))
            }
            "recs_status" => {
                let fetched = self.enricher.decks_fetched_at();
                let now = crate::db::now_ms();
                Ok(json!({
                    "hasKey": !self.jiten_key().is_empty(),
                    "tidepool": tidepool::database().is_some(),
                    "decksFetchedAt": fetched,
                    "stale": fetched.is_none_or(|t| now - t > enrich::DECKS_STALE),
                    "job": self.enricher.job(),
                    "anki": self.enricher.anki_sync(),
                }))
            }
            // Fetches jiten's and AniList's data (when stale, or now with `force`) behind
            // the page, after sending Anki's words to jiten when that's due (or now, with `anki`).
            "recs_refresh" => {
                #[derive(Deserialize, Default)]
                #[serde(default)]
                struct A {
                    force: bool,
                    anki: bool,
                }
                let A { force, anki } = args(a).unwrap_or_default();
                let series = match self.moe_library_cached()? {
                    Some((_, Value::Array(list))) => list,
                    _ => Vec::new(),
                };
                // Manga read in Gromit, most hours first: anchors whose similar titles are worth fetching.
                let reader = self.reader_state(&series)?;
                let mut read: Vec<(&String, f64)> = reader.reading.iter().map(|(n, (h, _))| (n, *h)).collect();
                read.sort_by(|a, b| b.1.total_cmp(&a.1));
                let names: Vec<String> = read.into_iter().map(|(n, _)| n.clone()).collect();
                let gromit_decks = self.enricher.deck_ids(&series, &names);
                let anki = (anki || self.setting_bool("jiten.ankiSync", true)).then(|| enrich::AnkiRequest { options: self.anki_to_jiten(), now: anki });
                let started = self.enricher.start(self.jiten_key(), force, series, self.tidepool_titles(), gromit_decks, anki);
                Ok(json!({ "started": started, "job": self.enricher.job() }))
            }
            "recs_for_you" => {
                #[derive(Deserialize, Default)]
                #[serde(default)]
                struct A {
                    offset: usize,
                }
                let A { offset } = args(a).unwrap_or_default();
                to_value(self.for_you(offset)?)
            }
            // Something done with a pick: opened its series page, or Not for me.
            "recs_event" => {
                #[derive(Deserialize)]
                struct A {
                    series: String,
                    kind: String,
                }
                let A { series, kind } = args(a)?;
                if !matches!(kind.as_str(), "opened" | "dismissed") {
                    return Err(anyhow!("unknown event {kind}"));
                }
                self.db.add_rec_event(&series, &kind, None)?;
                if kind == "dismissed" {
                    self.smart.wake();
                }
                Ok(Value::Null)
            }
            "recs_reset" => {
                self.db.clear_rec_events()?;
                Ok(Value::Null)
            }
            "recs_profile" => {
                let series = match self.moe_library_cached()? {
                    Some((_, Value::Array(list))) => list,
                    _ => Vec::new(),
                };
                let reader = self.reader_state(&series)?;
                Ok(match self.enricher.build(&series, &reader, &self.tidepool_titles(), crate::db::now_ms() / DAY_MS) {
                    Some(built) => self.enricher.profile(&built),
                    None => Value::Null,
                })
            }
            "jiten_account" => {
                let key = self.jiten_key();
                if key.is_empty() {
                    return Err(anyhow!("Add your jiten API key first."));
                }
                to_value(jiten_manga::account(&key)?)
            }
            "jiten_refresh_coverage" => {
                let key = self.jiten_key();
                if key.is_empty() {
                    return Err(anyhow!("Add your jiten API key first."));
                }
                jiten_manga::refresh_coverage(&key)?;
                Ok(Value::Null)
            }
            "moe_series" => {
                #[derive(Deserialize)]
                struct A {
                    name: String,
                    #[serde(default)]
                    refresh: bool,
                }
                let A { name, refresh } = args(a)?;
                self.finish_moe_downloads();
                let cached = if refresh { None } else { self.moe_series_cached(&name)? };
                let (at, mut series) = match cached {
                    Some(kept) => kept,
                    None => self.fetch_moe_series(&name)?,
                };
                // Which volumes are already in the library.
                let books = self.db.books()?;
                if let Some(volumes) = series.get_mut("volumes").and_then(Value::as_array_mut) {
                    for v in volumes {
                        let volume = v.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                        let path = moe::volume_path(&self.moe_dir(), &name, &volume).to_string_lossy().into_owned();
                        let book = books.iter().find(|b| b.path == path).map(|b| b.id.clone());
                        v["bookId"] = json!(book);
                    }
                }
                if let Some(fields) = series.as_object_mut() {
                    fields.insert("fetchedAt".into(), json!(at));
                }
                Ok(series)
            }
            "moe_download" => {
                #[derive(Deserialize)]
                struct A {
                    series: String,
                    volume: String,
                    title: String,
                }
                let A { series, volume, title } = args(a)?;
                // For the suggestions: a volume added is a series taken up.
                if let Err(e) = self.db.add_rec_event(&series, "added", None) {
                    eprintln!("noting {series} for the suggestions: {e:#}");
                }
                // Added by you, it's yours: Smart downloads leaves it be (and may fetch it again if you'd removed it).
                self.db.forget_smart_volume(&series, &volume)?;
                self.queue_moe_download(series, volume, title, false)?;
                to_value(self.moe_jobs())
            }
            "moe_jobs" => {
                self.finish_moe_downloads();
                to_value(self.moe_jobs())
            }
            "smart_status" => self.smart_status(),
            // Settings' "Check now".
            "smart_run" => {
                self.smart.wake();
                Ok(Value::Null)
            }
            "suggestions" => to_value(self.suggestions()?),
            "open_book" => to_value(self.open_book(&args::<Id>(a)?.id)?),
            "remove_book" => {
                let Id { id } = args(a)?;
                self.archives.lock().map_err(|_| anyhow!("busy"))?.remove(&id);
                let book = self.db.book(&id)?;
                self.db.remove_book(&id)?;
                // A volume from mokuro.moe is Gromit's own download: its files go too.
                if let Some(book) = book {
                    let path = PathBuf::from(&book.path);
                    if path.starts_with(self.moe_dir()) {
                        remove_volume_files(&path);
                        // Smart downloads won't fetch it again: one of theirs, or one of
                        // yours you hadn't read (what you've read is behind you anyway).
                        let moe_dir = self.moe_dir();
                        let rows = self.db.smart_volumes()?;
                        let theirs = rows.iter().find(|r| r.state == "fetched" && moe::volume_path(&moe_dir, &r.series, &r.volume) == path);
                        if let Some(r) = theirs {
                            self.db.set_smart_volume(&r.series, &r.volume, &r.reason, "removed")?;
                        } else if book.last_opened_at.is_none() {
                            if let Some(key) = self.moe_key_of(&path) {
                                self.db.set_smart_volume(&key.series, &key.volume, "next", "removed")?;
                            }
                        }
                        self.smart.wake();
                    }
                }
                Ok(Value::Null)
            }
            "set_finished" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    finished: bool,
                }
                let A { id, finished } = args(a)?;
                self.db.set_finished(&id, finished)?;
                // A volume finished: the next may be wanted, or this one cleared.
                self.smart.wake();
                Ok(Value::Null)
            }
            "set_pages" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    pages: i64,
                }
                let A { id, pages } = args(a)?;
                self.db.set_pages(&id, pages)?;
                Ok(Value::Null)
            }
            "save_position" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    position: Position,
                }
                let A { id, position } = args(a)?;
                self.db.save_position(&id, &position)?;
                Ok(Value::Null)
            }
            "set_book_vertical" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    vertical: bool,
                }
                let A { id, vertical } = args(a)?;
                self.db.set_vertical(&id, vertical)?;
                Ok(Value::Null)
            }
            "list_notes" => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct A {
                    book_id: String,
                }
                to_value(self.db.notes(&args::<A>(a)?.book_id)?)
            }
            "library_notes" => {
                #[derive(Deserialize)]
                struct A {
                    #[serde(default)]
                    kinds: Vec<String>,
                }
                let A { kinds } = args(a)?;
                let kinds: Vec<&str> = if kinds.is_empty() {
                    vec!["note", "bookmark", "highlight"]
                } else {
                    kinds.iter().map(String::as_str).collect()
                };
                to_value(self.db.library_notes(&kinds)?)
            }
            "add_note" => {
                #[derive(Deserialize)]
                struct A {
                    note: NewNote,
                }
                to_value(self.db.add_note(&args::<A>(a)?.note)?)
            }
            "update_note" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    text: String,
                }
                let A { id, text } = args(a)?;
                to_value(self.db.update_note(id, &text)?)
            }
            "recolor_note" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    color: String,
                }
                let A { id, color } = args(a)?;
                to_value(self.db.recolor_note(id, &color)?)
            }
            "delete_note" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                }
                self.db.delete_note(args::<A>(a)?.id)?;
                Ok(Value::Null)
            }
            "get_settings" => to_value(self.db.settings()?),
            "set_setting" => {
                #[derive(Deserialize)]
                struct A {
                    key: String,
                    value: Value,
                }
                let A { key, value } = args(a)?;
                if matches!(key.as_str(), "sync.key" | "sync.deviceId" | INSIGHTS_SENT) {
                    return Err(anyhow!("{key} is managed by Gromit Reader"));
                }
                self.db.set_setting(&key, &value)?;
                if key.starts_with("smart.") {
                    self.smart.wake();
                }
                Ok(Value::Null)
            }
            "take_launch_files" => {
                let mut files = self.launch_files.lock().map_err(|_| anyhow!("busy"))?;
                to_value(std::mem::take(&mut *files))
            }
            "log_page" => {
                #[derive(Deserialize)]
                struct A {
                    page: PageRead,
                }
                if !self.setting_bool("tidepool.log", true) {
                    return Ok(Value::Null);
                }
                self.db.log_page(&args::<A>(a)?.page)?;
                Ok(Value::Null)
            }
            "reading_log_path" => to_value(self.db.log_path.to_string_lossy()),
            "reading_stats" => {
                let tz = Zone::from_args(&a);
                to_value(json!({
                    "days": self.db.daily_stats(&tz)?,
                    "books": self.db.book_stats()?,
                }))
            }
            "device_positions" => to_value(self.db.device_positions()?),
            "book_images" => {
                let book = self.book(&args::<Id>(a)?.id)?;
                to_value(if book.format == "epub" { epub::images(Path::new(&book.path))? } else { Vec::new() })
            }
            "list_folder" => {
                // The pictures or music in a folder from Settings (VN mode).
                #[derive(Deserialize)]
                struct A {
                    path: String,
                    kind: String,
                }
                let A { path, kind } = args(a)?;
                to_value(list_folder(Path::new(&path), &kind))
            }
            "comic_text" => {
                let BookPage { id, page } = args(a.clone())?;
                // Reading ahead: only when the OCR engine is free, so it never delays the page on screen.
                let ahead = a.get("ahead").and_then(Value::as_bool).unwrap_or(false);
                to_value(self.comic_text(&id, page, !ahead)?)
            }
            "ocr_image" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    page: i64,
                    image: String,
                }
                let A { id, page, image } = args(a)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.as_bytes())?;
                to_value(self.ocr_bytes(&id, page, &bytes, true)?)
            }
            "ocr_status" => to_value(self.ocr_status()),
            "ocr_download" => {
                self.start_ocr_download();
                to_value(self.ocr_status())
            }
            "ocr_progress" => to_value(self.db.ocr_page_count(&args::<Id>(a)?.id)?),
            "save_cover" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    image: String,
                }
                let A { id, image } = args(a)?;
                // The id names the file, so it must be a book's (an MD5), never a path.
                let id = self.book(&id)?.id;
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.as_bytes())?;
                if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    return Err(anyhow!("a cover must be a PNG"));
                }
                let dir = self.data_dir.join("covers");
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join(format!("{id}.png")), bytes)?;
                self.db.set_cover(&id, &format!("{OWN_PREFIX}cover"))?;
                Ok(Value::Null)
            }
            "claude_status" => to_value(claude::status()),
            "explain" => {
                #[derive(Deserialize)]
                struct A {
                    request: claude::ExplainRequest,
                }
                let req = args::<A>(a)?.request;
                let key = match req.kind.as_str() {
                    "scene" => "claude.scene",
                    "recap" => "claude.recap",
                    _ => "claude.line",
                };
                if !self.setting_bool(key, true) {
                    return Err(anyhow!("This kind of explanation is turned off in Settings."));
                }
                let model = self.setting_str("claude.model");
                to_value(json!({ "text": claude::explain(&req, model.as_deref())? }))
            }
            "anki_status" => {
                let url = self.setting_str("anki.url").unwrap_or_else(|| anki::DEFAULT_URL.into());
                to_value(match anki::version(&url) {
                    Ok(v) => json!({ "available": true, "version": v, "detail": url }),
                    Err(e) => json!({ "available": false, "version": 0, "detail": format!("{e:#}") }),
                })
            }
            "anki_attach_picture" => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct A {
                    image: String,
                    file_name: String,
                    /// The card just mined (see mining.rs); else the newest added today.
                    #[serde(default)]
                    note_id: Option<i64>,
                }
                let A { image, file_name, note_id } = args(a)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.as_bytes())?;
                let url = self.setting_str("anki.url").unwrap_or_else(|| anki::DEFAULT_URL.into());
                let field = self.setting_str("anki.pictureField").unwrap_or_else(|| "Picture".into());
                to_value(json!({ "noteId": anki::attach_picture(&url, &field, &file_name, &bytes, note_id)? }))
            }
            "sync_login" => {
                #[derive(Deserialize)]
                struct A {
                    server: String,
                    user: String,
                    password: String,
                }
                let A { server, user, password } = args(a)?;
                let account = sync::Account {
                    server: sync::normalize_server(&server),
                    user: user.trim().to_string(),
                    key: sync::md5_hex(&password),
                    device_id: self.device_id()?,
                };
                sync::check_login(&account)?;
                self.db.set_setting("sync.server", &json!(account.server))?;
                self.db.set_setting("sync.user", &json!(account.user))?;
                self.db.set_setting("sync.key", &json!(account.key))?;
                // A new account or server has none of the reading time yet.
                self.db.set_setting(INSIGHTS_SENT, &json!(""))?;
                Ok(Value::Null)
            }
            "sync_logout" => {
                self.db.set_setting("sync.key", &json!(""))?;
                Ok(Value::Null)
            }
            "sync_pull" => {
                let Id { id } = args(a)?;
                to_value(self.sync_pull(&id, true)?)
            }
            "sync_push" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    progress: String,
                    percentage: f64,
                }
                let A { id, progress, percentage } = args(a)?;
                self.sync_push(&id, &progress, percentage)?;
                Ok(Value::Null)
            }
            "sync_now" => to_value(self.sync_now(&Zone::from_args(&a))?),
            _ => Err(anyhow!("unknown request {cmd}")),
        }
    }

    // ---- books ---------------------------------------------------------------

    fn import(&self, paths: &[String]) -> ImportOutcome {
        let mut books = Vec::new();
        let mut errors = Vec::new();
        for p in paths {
            let path = PathBuf::from(p);
            match self.import_one(&path) {
                Ok(book) => books.push(book),
                Err(e) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
                    errors.push(format!("{name}: {e:#}"));
                }
            }
        }
        ImportOutcome { books, errors }
    }

    fn import_one(&self, path: &Path) -> Result<Book> {
        // A .mokuro beside its archive: the archive is the book (it finds the .mokuro itself).
        if comic::is_mokuro(path) {
            for ext in ["cbz", "zip"] {
                let archive = path.with_extension(ext);
                if archive.is_file() {
                    return self.import_one(&archive);
                }
            }
        }
        let format = format_of(path).ok_or_else(|| anyhow!("Gromit Reader opens EPUB, CBZ/ZIP, .mokuro and PDF files"))?;
        let id = epub::partial_md5(path)?;
        let file_title = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let new = match format {
            "epub" => {
                let info = epub::parse(path)?;
                NewBook {
                    id,
                    path: path.to_string_lossy().into_owned(),
                    title: info.title,
                    author: info.author,
                    language: info.language,
                    vertical: info.vertical,
                    cover: info.cover,
                    spine_len: info.spine.len() as i64,
                    format: "epub".into(),
                    pages: 0,
                }
            }
            "comic" => {
                let info = if comic::is_mokuro(path) { comic::parse_mokuro_volume(path)? } else { comic::parse(path)? };
                NewBook {
                    id,
                    path: path.to_string_lossy().into_owned(),
                    title: info.title,
                    author: String::new(),
                    // Manga reads right to left; the language is a guess Gromit's users mostly want.
                    language: "ja".into(),
                    vertical: true,
                    cover: info.pages.first().cloned(),
                    spine_len: 0,
                    format: "comic".into(),
                    pages: info.pages.len() as i64,
                }
            }
            _ => NewBook {
                id,
                path: path.to_string_lossy().into_owned(),
                title: file_title,
                author: String::new(),
                language: "ja".into(),
                vertical: true,
                cover: None,
                spine_len: 0,
                format: "pdf".into(),
                pages: 0,
            },
        };
        self.db.upsert_book(&new)
    }

    fn open_book(&self, id: &str) -> Result<OpenedBook> {
        let book = self.book(id)?;
        let path_buf = PathBuf::from(&book.path);
        let path = path_buf.as_path();
        if !path.is_file() {
            return Err(anyhow!("{} isn't there any more. Was it moved or deleted?", book.path));
        }
        let mut opened = OpenedBook {
            chars_per_hour: self.db.chars_per_hour(id)?,
            book,
            spine: Vec::new(),
            spine_sizes: Vec::new(),
            toc: Vec::new(),
            pages: Vec::new(),
            has_mokuro: false,
            page_sizes: Vec::new(),
        };
        match opened.book.format.as_str() {
            "epub" => {
                let info = epub::parse(path)?;
                opened.spine = info.spine;
                opened.spine_sizes = info.spine_sizes;
                opened.toc = info.toc;
            }
            "comic" => {
                opened.pages = comic::page_names(path)?;
                opened.has_mokuro = comic::mokuro_path(path).is_some();
                opened.page_sizes = self.comic_page_sizes(id, path, &opened.pages)?;
                if opened.book.pages != opened.pages.len() as i64 {
                    self.db.set_pages(id, opened.pages.len() as i64)?;
                    opened.book.pages = opened.pages.len() as i64;
                }
            }
            _ => {}
        }
        self.db.touch(id)?;
        // A catalog volume opened may start a series, or move you on in one.
        if path.starts_with(self.moe_dir()) {
            self.smart.wake();
        }
        Ok(opened)
    }

    /// Serves a file from inside a book: `<book id>/<path inside it>`, plus
    /// `<book id>/_gromit/file` (the book file itself, in byte ranges when asked:
    /// PDF.js reads big scans a piece at a time) and `_gromit/cover`.
    pub fn serve_range(&self, url_path: &str, range: Option<&str>) -> Result<Served> {
        if let Some(range) = range.and_then(parse_range) {
            let path = percent_encoding::percent_decode_str(url_path).decode_utf8()?.into_owned();
            if let Some((id, "_gromit/file")) = path.trim_start_matches('/').split_once('/') {
                use std::io::{Read, Seek, SeekFrom};
                let book = self.book(id)?;
                let mut file = std::fs::File::open(&book.path)?;
                let total = file.metadata()?.len();
                let start = range.0.min(total);
                let end = range.1.unwrap_or(total.saturating_sub(1)).min(total.saturating_sub(1));
                let mut bytes = vec![0u8; (end + 1).saturating_sub(start) as usize];
                file.seek(SeekFrom::Start(start))?;
                file.read_exact(&mut bytes)?;
                let mime = if book.format == "pdf" { "application/pdf" } else { "application/octet-stream" };
                return Ok(Served { bytes, mime, range: Some((start, end, total)) });
            }
        }
        let (bytes, mime) = self.serve(url_path)?;
        Ok(Served { bytes, mime, range: None })
    }

    pub fn serve(&self, url_path: &str) -> Result<(Vec<u8>, &'static str)> {
        let path = percent_encoding::percent_decode_str(url_path).decode_utf8()?.into_owned();
        let (id, inner) = path
            .trim_start_matches('/')
            .split_once('/')
            .ok_or_else(|| anyhow!("not a book URL"))?;
        if id == LOCAL_ID {
            return self.serve_local(inner);
        }
        if id == MOE_ID {
            let cover = inner.strip_prefix("cover/").ok_or_else(|| anyhow!("unknown file"))?;
            return moe::cover(&self.moe_cache_dir(), cover);
        }
        if id == JITEN_ID {
            let deck = inner.strip_prefix("cover/").and_then(|d| d.parse::<i64>().ok()).ok_or_else(|| anyhow!("unknown file"))?;
            return jiten::cover(&self.jiten_dir(), deck);
        }
        if let Some(own) = inner.strip_prefix(OWN_PREFIX) {
            let book = self.book(id)?;
            return match own {
                "file" => Ok((std::fs::read(&book.path)?, if book.format == "pdf" { "application/pdf" } else { "application/octet-stream" })),
                "cover" => Ok((std::fs::read(self.data_dir.join("covers").join(format!("{id}.png")))?, "image/png")),
                _ => Err(anyhow!("unknown file")),
            };
        }
        let bytes = self.archive_bytes(id, inner)?;
        Ok((bytes, epub::mime_for(inner)))
    }

    /// A file from one of the folders Settings names (VN mode's photos and music), by its full path.
    fn serve_local(&self, path: &str) -> Result<(Vec<u8>, &'static str)> {
        let requested = std::fs::canonicalize(path).with_context(|| format!("{path} isn't there"))?;
        let allowed = ["vn.photoFolder", "vn.musicFolder"]
            .iter()
            .filter_map(|k| self.setting_str(k))
            .filter(|f| !f.is_empty())
            .filter_map(|f| std::fs::canonicalize(f).ok())
            .any(|folder| requested.starts_with(&folder));
        if !allowed {
            return Err(anyhow!("that file isn't in a folder chosen in Settings"));
        }
        Ok((std::fs::read(&requested)?, epub::mime_for(path)))
    }

    fn archive_bytes(&self, id: &str, inner: &str) -> Result<Vec<u8>> {
        let mut open = self.archives.lock().map_err(|_| anyhow!("book cache unavailable"))?;
        if !open.contains_key(id) {
            let book = self.book(id)?;
            // Mokuro's own output: the pages are files beside the .mokuro.
            if comic::is_mokuro(Path::new(&book.path)) {
                drop(open);
                return comic::mokuro_page(Path::new(&book.path), inner);
            }
            open.insert(id.to_string(), epub::open(Path::new(&book.path))?);
        }
        let archive = open.get_mut(id).expect("inserted above");
        epub::read_bytes(archive, inner)
    }

    // ---- comics and OCR ------------------------------------------------------

    fn comic_page_sizes(&self, id: &str, path: &Path, pages: &[String]) -> Result<Vec<[u32; 2]>> {
        if let Some(sizes) = self.page_sizes.lock().map_err(|_| anyhow!("busy"))?.get(id).filter(|s| s.len() == pages.len()) {
            return Ok(sizes.clone());
        }
        let sizes = comic::page_sizes(path, pages);
        self.page_sizes.lock().map_err(|_| anyhow!("busy"))?.insert(id.to_string(), sizes.clone());
        Ok(sizes)
    }

    /// The text on a comic page: from its .mokuro file, from earlier OCR, or by OCR now.
    fn comic_text(&self, id: &str, page: i64, wait: bool) -> Result<Option<TextPage>> {
        let book = self.book(id)?;
        if let Some(path) = comic::mokuro_path(Path::new(&book.path)) {
            let mut cache = self.mokuro.lock().map_err(|_| anyhow!("busy"))?;
            if !cache.contains_key(id) {
                cache.insert(id.to_string(), comic::read_mokuro(&path)?);
            }
            return Ok(cache[id].get(page as usize).cloned());
        }
        if let Some(saved) = self.db.ocr_page(id, page)? {
            return Ok(Some(serde_json::from_str(&saved)?));
        }
        let pages = comic::page_names(Path::new(&book.path))?;
        let name = pages.get(page as usize).ok_or_else(|| anyhow!("there is no page {}", page + 1))?;
        let bytes = self.archive_bytes(id, name)?;
        self.ocr_bytes(id, page, &bytes, wait).map(Some)
    }

    /// Runs OCR on an image and keeps the result for next time. Without the
    /// model yet, this starts downloading it and says so.
    /// With `wait` false (reading ahead), gives up at once if the engine is busy.
    fn ocr_bytes(&self, id: &str, page: i64, bytes: &[u8], wait: bool) -> Result<TextPage> {
        if let Some(saved) = self.db.ocr_page(id, page)? {
            return Ok(serde_json::from_str(&saved)?);
        }
        let dir = ppocr::model_dir(&self.data_dir);
        if !ppocr::is_downloaded(&dir) {
            self.start_ocr_download();
            return Err(anyhow!("The OCR model is downloading; pages are read once it's here."));
        }
        let mut engine = if wait {
            self.ocr.lock().map_err(|_| anyhow!("busy"))?
        } else {
            self.ocr.try_lock().map_err(|_| anyhow!("busy reading another page"))?
        };
        // Another call may have read this page while this one waited for the engine.
        if let Some(saved) = self.db.ocr_page(id, page)? {
            return Ok(serde_json::from_str(&saved)?);
        }
        // A failure is kept a minute, so each page turn doesn't retry it, then tried again.
        let stale = matches!(&*engine, Some(Err((_, at))) if at.elapsed() > std::time::Duration::from_secs(60));
        if engine.is_none() || stale {
            *engine = Some(ppocr::MangaOcr::load(&dir).map_err(|e| (format!("{e:#}"), std::time::Instant::now())));
        }
        let ocr = match engine.as_mut().expect("set above") {
            Ok(ocr) => ocr,
            Err((e, _)) => return Err(anyhow!("{e}")),
        };
        let text = ocr.recognize(bytes)?;
        let engine_name = format!("pp-ocrv6-manga-{}", ppocr::REVISION);
        self.db.save_ocr_page(id, page, &engine_name, &serde_json::to_string(&text)?)?;
        Ok(text)
    }

    // ---- mokuro.moe ------------------------------------------------------------

    fn moe_dir(&self) -> PathBuf {
        self.data_dir.join("mokuro.moe")
    }

    /// The catalog, series and covers kept from mokuro.moe (apart from the volumes, which are books).
    fn moe_cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache").join("mokuro.moe")
    }

    /// The catalog as last fetched: from memory, else from the disk cache.
    fn moe_library_cached(&self) -> Result<Option<(i64, Value)>> {
        let mut kept = self.moe_library.lock().map_err(|_| anyhow!("busy"))?;
        if kept.is_none() {
            *kept = moe::read_cached(&moe::library_cache(&self.moe_cache_dir()));
        }
        Ok(kept.clone())
    }

    /// The catalog, fetched now, and kept on disk and in memory.
    fn fetch_moe_library(&self) -> Result<(i64, Value)> {
        let at = crate::db::now_ms();
        let series = moe::library()?;
        if let Err(e) = moe::write_cached(&moe::library_cache(&self.moe_cache_dir()), at, &series) {
            eprintln!("keeping mokuro.moe's catalog: {e:#}");
        }
        *self.moe_library.lock().map_err(|_| anyhow!("busy"))? = Some((at, series.clone()));
        Ok((at, series))
    }

    /// A series' volumes, fetched now, and kept likewise.
    fn fetch_moe_series(&self, name: &str) -> Result<(i64, Value)> {
        let at = crate::db::now_ms();
        let series = moe::series(name)?;
        if let Err(e) = moe::write_cached(&moe::series_cache(&self.moe_cache_dir(), name), at, &series) {
            eprintln!("keeping {name} from mokuro.moe: {e:#}");
        }
        self.moe_series.lock().map_err(|_| anyhow!("busy"))?.insert(name.to_string(), (at, series.clone()));
        Ok((at, series))
    }

    /// A series as last fetched: from memory, else from the disk cache.
    fn moe_series_cached(&self, name: &str) -> Result<Option<(i64, Value)>> {
        let mut kept = self.moe_series.lock().map_err(|_| anyhow!("busy"))?;
        if !kept.contains_key(name) {
            if let Some(saved) = moe::read_cached(&moe::series_cache(&self.moe_cache_dir(), name)) {
                kept.insert(name.to_string(), saved);
            }
        }
        Ok(kept.get(name).cloned())
    }

    /// Whether a finished job's book is still in the library.
    fn moe_book_kept(&self, job: &moe::Job) -> bool {
        job.book_id.as_deref().is_some_and(|id| self.db.book(id).ok().flatten().is_some())
    }

    /// The jobs, less finished ones whose book has since been removed from the library.
    fn moe_jobs(&self) -> Vec<moe::Job> {
        let Ok(mut queue) = self.moe_queue.lock() else { return Vec::new() };
        queue.jobs.retain(|j| j.state != "done" || self.moe_book_kept(j));
        queue.jobs.clone()
    }

    /// Adds a volume to the download queue and starts the downloader if it's idle.
    /// `smart`: Smart downloads want it; volumes you add go before those.
    fn queue_moe_download(&self, series: String, volume: String, title: String, smart: bool) -> Result<()> {
        let mut queue = self.moe_queue.lock().map_err(|_| anyhow!("busy"))?;
        if let Some(job) = queue.jobs.iter_mut().find(|j| j.series == series && j.volume == volume) {
            // Asked for by you, it's yours, even if Smart downloads queued it first.
            job.smart &= smart;
            // On its way or in the library already; a failed one, or one removed since, goes again.
            let again = job.state == "failed" || (job.state == "done" && !self.moe_book_kept(job));
            if !again {
                return Ok(());
            }
            (job.state, job.error, job.done, job.book_id, job.title, job.smart) = ("queued".into(), None, 0, None, title, smart);
        } else {
            queue.jobs.push(moe::Job { series, volume, title, state: "queued".into(), done: 0, total: 0, error: None, book_id: None, smart });
        }
        if queue.worker {
            return Ok(());
        }
        queue.worker = true;
        let (shared, dir) = (self.moe_queue.clone(), self.moe_dir());
        std::thread::spawn(move || loop {
            // The next queued volume, marked as downloading; with none, the worker leaves.
            let next = {
                let Ok(mut queue) = shared.lock() else { return };
                let first = queue.jobs.iter().position(|j| j.state == "queued" && !j.smart).or_else(|| queue.jobs.iter().position(|j| j.state == "queued"));
                let Some(i) = first else {
                    queue.worker = false;
                    return;
                };
                let job = &mut queue.jobs[i];
                job.state = "downloading".into();
                (job.series.clone(), job.volume.clone())
            };
            let update = |f: &dyn Fn(&mut moe::Job)| {
                if let Ok(mut queue) = shared.lock() {
                    if let Some(job) = queue.jobs.iter_mut().find(|j| j.series == next.0 && j.volume == next.1) {
                        f(job);
                    }
                }
            };
            let target = moe::volume_path(&dir, &next.0, &next.1);
            let result = moe::download_volume(&next.0, &next.1, &target, |done, total| update(&|j| (j.done, j.total) = (done, total)));
            match result {
                Ok(()) => update(&|j| j.state = "downloaded".into()),
                Err(e) => update(&|j| (j.state, j.error) = ("failed".into(), Some(format!("{e:#}")))),
            }
        });
        Ok(())
    }

    /// Puts downloaded volumes in the library, under their catalog titles.
    fn finish_moe_downloads(&self) {
        let ready: Vec<moe::Job> = match self.moe_queue.lock() {
            Ok(queue) => queue.jobs.iter().filter(|j| j.state == "downloaded").cloned().collect(),
            Err(_) => return,
        };
        for job in ready {
            let path = moe::volume_path(&self.moe_dir(), &job.series, &job.volume);
            let outcome = self.import_one(&path).and_then(|book| {
                if !job.title.trim().is_empty() {
                    self.db.set_title(&book.id, job.title.trim())?;
                }
                Ok(book.id)
            });
            if let Ok(mut queue) = self.moe_queue.lock() {
                if let Some(j) = queue.jobs.iter_mut().find(|j| j.series == job.series && j.volume == job.volume) {
                    match outcome {
                        Ok(id) => (j.state, j.book_id) = ("done".into(), Some(id)),
                        Err(e) => (j.state, j.error) = ("failed".into(), Some(format!("{e:#}"))),
                    }
                }
            }
        }
    }

    /// Puts volumes downloaded from the catalog in the library when their job
    /// was lost: Gromit closed, or the catalog page left, before the download
    /// was imported. (Removing a volume deletes its files, so a .cbz here that
    /// isn't a book was never added.)
    fn adopt_moe_downloads(&self) {
        let Ok(folders) = std::fs::read_dir(self.moe_dir()) else { return };
        let Ok(books) = self.db.books() else { return };
        let have: HashSet<&str> = books.iter().map(|b| b.path.as_str()).collect();
        let busy: Vec<PathBuf> = match self.moe_queue.lock() {
            Ok(queue) => queue
                .jobs
                .iter()
                .filter(|j| j.state != "done" && j.state != "failed")
                .map(|j| moe::volume_path(&self.moe_dir(), &j.series, &j.volume))
                .collect(),
            Err(_) => return,
        };
        let mut found: Vec<(String, PathBuf)> = Vec::new();
        for folder in folders.flatten() {
            let Ok(files) = std::fs::read_dir(folder.path()) else { continue };
            for file in files.flatten() {
                let path = file.path();
                let is_cbz = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cbz"));
                // The .mokuro comes first and the .cbz last, so both there means the download finished.
                if is_cbz && path.with_extension("mokuro").is_file() && !have.contains(path.to_string_lossy().as_ref()) && !busy.contains(&path) {
                    found.push((folder.file_name().to_string_lossy().into_owned(), path));
                }
            }
        }
        if found.is_empty() {
            return;
        }
        found.sort();
        // The catalog's Japanese title for each series folder, as the catalog page names volumes.
        let titles: HashMap<String, String> = self
            .moe_library_cached()
            .ok()
            .flatten()
            .and_then(|(_, v)| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|s| {
                let name = s.get("name")?.as_str()?;
                let title = s.pointer("/titles/native").and_then(Value::as_str).filter(|t| !t.trim().is_empty()).unwrap_or(name);
                Some((moe::safe_name(name), title.trim().to_string()))
            })
            .collect();
        for (folder, path) in found {
            let base = titles.get(&folder).cloned().unwrap_or(folder);
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let title = match volume_number(&stem) {
                Some(n) => format!("{base} {n}"),
                None => base,
            };
            let outcome = self.import_one(&path).and_then(|book| self.db.set_title(&book.id, &title));
            if let Err(e) = outcome {
                eprintln!("adding {} to the library: {e:#}", path.display());
            }
        }
    }

    // ---- the catalog's suggestions -------------------------------------------

    /// The reader's jiten API key, if they gave one.
    fn jiten_key(&self) -> String {
        self.setting_str("jiten.key").unwrap_or_default().trim().to_string()
    }

    /// Which of Anki's cards go to jiten, and the fields with their words.
    fn anki_to_jiten(&self) -> jiten_anki::Options {
        let or = |key: &str, default: &str| self.setting_str(key).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| default.into());
        jiten_anki::Options {
            url: or("anki.url", anki::DEFAULT_URL),
            query: or("jiten.ankiQuery", "Expression:_* -is:new -is:suspended"),
            word_field: or("jiten.wordField", "Expression"),
            // Empty: words go without their readings.
            reading_field: self.setting_str("jiten.readingField").unwrap_or_else(|| "ExpressionReading".into()),
        }
    }

    /// Hours per title from Tidepool's Japanese log, unless Settings says not to.
    fn tidepool_titles(&self) -> Vec<tidepool::TitleHours> {
        if !self.setting_bool("recs.tidepool", true) {
            return Vec::new();
        }
        let Some(path) = tidepool::database() else { return Vec::new() };
        tidepool::titles(&path).unwrap_or_else(|e| {
            eprintln!("Tidepool's log: {e:#}");
            Vec::new()
        })
    }

    /// What Gromit's own database says about the catalog: the works in the
    /// library and read here (editions count together), what you dismissed,
    /// and what each pick shown led to.
    fn reader_state(&self, series: &[Value]) -> Result<enrich::Reader> {
        let leads = self.enricher.leads(series);
        let lead = |name: &str| leads.get(name).cloned().unwrap_or_else(|| name.to_string());
        let by_folder: HashMap<String, String> = series
            .iter()
            .filter_map(|s| s.get("name").and_then(Value::as_str))
            .map(|n| (moe::safe_name(n), lead(n)))
            .collect();
        let moe_dir = self.moe_dir();
        let books = self.db.books()?;
        let work_at = |path: &Path| {
            let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned());
            folder.and_then(|f| by_folder.get(&f)).filter(|_| path.starts_with(&moe_dir)).cloned()
        };
        // Volumes Smart downloads fetched that you haven't opened aren't yours
        // yet: their series can still be a pick.
        let smart_unopened: HashSet<PathBuf> =
            self.db.smart_volumes()?.iter().filter(|r| r.state == "fetched").map(|r| moe::volume_path(&moe_dir, &r.series, &r.volume)).collect();
        // Book → work, for volumes downloaded from the catalog.
        let mut work_of: HashMap<String, String> = HashMap::new();
        let mut library: HashSet<String> = HashSet::new();
        for b in &books {
            let path = Path::new(&b.path);
            if let Some(work) = work_at(path) {
                if b.last_opened_at.is_some() || !smart_unopened.contains(path) {
                    library.insert(work.clone());
                }
                work_of.insert(b.id.clone(), work);
            }
        }
        // Volumes read and since removed (cleared by Smart downloads, say) still count, by the file they were read from.
        for (id, path, _) in self.db.read_paths()? {
            if !work_of.contains_key(&id) {
                if let Some(work) = work_at(Path::new(&path)) {
                    work_of.insert(id, work);
                }
            }
        }
        let mut reader = enrich::Reader { library, ..enrich::Reader::default() };
        for s in self.db.book_stats()? {
            let Some(work) = work_of.get(&s.book_id) else { continue };
            let e = reader.reading.entry(work.clone()).or_insert((0.0, 0));
            e.0 += s.seconds as f64 / 3600.0;
            e.1 = e.1.max(s.last_at / DAY_MS);
        }
        reader.reading.retain(|_, (hours, _)| *hours > 0.0);
        let events = self.db.rec_events()?;
        let events: Vec<(String, &crate::db::RecEvent)> = events.iter().map(|e| (lead(&e.series), e)).collect();
        reader.dismissed = events.iter().filter(|(_, e)| e.kind == "dismissed").map(|(w, _)| w.clone()).collect();
        // Each work shown as a pick: what it led to, from when it was first shown.
        let mut shown: BTreeMap<&str, Vec<&crate::db::RecEvent>> = BTreeMap::new();
        for (w, e) in &events {
            if e.kind == "shown" {
                shown.entry(w.as_str()).or_default().push(e);
            }
        }
        for (work, list) in shown {
            let first = list[0].at;
            let data: Value = list.last().and_then(|e| e.data.as_deref()).and_then(|d| serde_json::from_str(d).ok()).unwrap_or(Value::Null);
            let Ok(parts) = serde_json::from_value::<recs::Parts>(data["parts"].clone()) else { continue };
            let after = |kind: &str| events.iter().any(|(w, e)| w == work && e.kind == kind && e.at >= first);
            let book_ids: Vec<String> = work_of.iter().filter(|(_, w)| w.as_str() == work).map(|(id, _)| id.clone()).collect();
            let outcome = recs::Outcome {
                dismissed: after("dismissed"),
                finished: books.iter().any(|b| book_ids.contains(&b.id) && b.finished_at.is_some_and(|f| f > first)),
                pages: self.db.pages_since(&book_ids, first)?,
                added: after("added"),
                opened: after("opened"),
                days_shown: list.iter().map(|e| e.at / DAY_MS).collect::<HashSet<_>>().len() as i64,
            };
            if let Some((label, weight)) = recs::label_of(&outcome) {
                let harder = matches!((data["difficulty"].as_f64(), data["target"].as_f64()), (Some(d), Some(t)) if d > t);
                reader.examples.push(recs::Example { parts, label, weight, harder });
            }
        }
        Ok(reader)
    }

    /// The three picks. What's shown is noted (once a day per title), so what
    /// comes of it can be learned from.
    fn for_you(&self, offset: usize) -> Result<Value> {
        let series = match self.moe_library_cached()? {
            Some((_, Value::Array(list))) => list,
            _ => return Ok(json!({ "ready": false, "picks": [] })),
        };
        let reader = self.reader_state(&series)?;
        let now = crate::db::now_ms();
        let Some(built) = self.enricher.build(&series, &reader, &self.tidepool_titles(), now / DAY_MS) else {
            return Ok(json!({ "ready": false, "picks": [] }));
        };
        // Titles you've read (the anchors) aren't suggested back to you.
        let read: HashSet<i64> = built.model.anchors.iter().filter(|(_, w, _)| *w > 0.0).map(|(a, _, _)| a.deck.id).collect();
        let excluded = |e: &catalog::Entry| {
            reader.library.contains(&e.name)
                || reader.dismissed.contains(&e.name)
                || e.deck.is_some_and(|d| read.contains(&built.decks[d].id))
        };
        let picks = built.model.picks(&built.catalog, &built.decks, &built.space, &excluded, offset);
        let today = now - now.rem_euclid(DAY_MS);
        let events = self.db.rec_events()?;
        for p in &picks {
            if events.iter().any(|e| e.kind == "shown" && e.series == p.series && e.at >= today) {
                continue;
            }
            let difficulty = built.catalog.by_name(&p.series).and_then(|i| built.catalog.entries[i].deck).and_then(|d| built.decks[d].difficulty);
            let data = json!({ "slot": p.slot, "parts": p.parts, "difficulty": difficulty, "target": built.model.target });
            self.db.add_rec_event(&p.series, "shown", Some(&data.to_string()))?;
        }
        let m = &built.model;
        Ok(json!({
            "ready": true,
            "picks": picks,
            "level": m.level,
            "target": m.target,
            "stretch": m.stretch,
            "weights": m.weights,
            "anchors": m.anchors.iter().filter(|(_, w, _)| *w > 0.0).count(),
        }))
    }

    // ---- smart downloads (smart.rs) ------------------------------------------------

    /// The room Smart downloads may use, in bytes (the setting is in GB, as Explorer counts them).
    fn smart_budget(&self) -> u64 {
        let gb = self.db.setting(SMART_GB).ok().flatten().and_then(|v| v.as_f64()).unwrap_or(10.0);
        (gb.clamp(0.1, 4000.0) * 1024.0 * 1024.0 * 1024.0) as u64
    }

    /// Whether Smart downloads have volumes on their way.
    fn smart_downloading(&self) -> bool {
        self.moe_queue
            .lock()
            .is_ok_and(|q| q.jobs.iter().any(|j| j.smart && matches!(j.state.as_str(), "queued" | "downloading" | "downloaded")))
    }

    /// Starts the thread that keeps Smart downloads' volumes ready: a little
    /// after Gromit starts, soon after something changes (a setting; a volume
    /// opened, finished or removed), and every quarter of an hour. While its
    /// downloads are under way it puts them in the library each minute, and
    /// looks again once they're done.
    pub fn start_smart(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            let mut wait = Duration::from_secs(20);
            loop {
                let woken = me.smart.wait(wait);
                if woken {
                    // Changes come together (a volume finished, the next one opened): let them settle.
                    std::thread::sleep(Duration::from_secs(3));
                    me.smart.wait(Duration::ZERO);
                }
                if !woken && me.smart_downloading() {
                    me.finish_moe_downloads();
                    wait = Duration::from_secs(60);
                    continue;
                }
                me.run_smart_now();
                wait = Duration::from_secs(if me.smart_downloading() { 60 } else { 15 * 60 });
            }
        });
    }

    /// One run, if Smart downloads are on. Turned off, their downloads not yet
    /// begun are dropped (the volumes here stay).
    fn run_smart_now(&self) {
        if !self.setting_bool(SMART_ON, false) {
            self.cancel_smart_downloads(&|_| false);
            if let Ok(mut report) = self.smart.report.lock() {
                *report = None;
            }
            return;
        }
        if let Ok(mut running) = self.smart.running.lock() {
            *running = true;
        }
        let outcome = self.run_smart();
        if let Ok(mut report) = self.smart.report.lock() {
            *report = Some(match outcome {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("smart downloads: {e:#}");
                    let mut r = report.take().unwrap_or_default();
                    (r.ran_at, r.error) = (crate::db::now_ms(), Some(format!("{e:#}")));
                    r
                }
            });
        }
        if let Ok(mut running) = self.smart.running.lock() {
            *running = false;
        }
    }

    /// Drops Smart downloads' queued volumes (not yet begun) that aren't `wanted`.
    fn cancel_smart_downloads(&self, wanted: &dyn Fn(&Key) -> bool) {
        let dropped: Vec<Key> = match self.moe_queue.lock() {
            Ok(mut queue) => {
                let mut out = Vec::new();
                queue.jobs.retain(|j| {
                    let key = Key::new(&j.series, &j.volume);
                    let drop = j.smart && j.state == "queued" && !wanted(&key);
                    if drop {
                        out.push(key);
                    }
                    !drop
                });
                out
            }
            Err(_) => return,
        };
        for key in dropped {
            if let Err(e) = self.db.forget_smart_volume(&key.series, &key.volume) {
                eprintln!("forgetting {} {}: {e:#}", key.series, key.volume);
            }
        }
    }

    /// A series' volumes in reading order, as last fetched (fetched again once a day old).
    fn series_volumes(&self, name: &str, now: i64) -> Option<Vec<SeriesVolume>> {
        let value = match self.moe_series_cached(name).ok().flatten() {
            Some((at, v)) if now - at < DAY_MS => v,
            kept => match self.fetch_moe_series(name) {
                Ok((_, v)) => v,
                Err(e) => {
                    eprintln!("smart downloads, {name}: {e:#}");
                    kept?.1
                }
            },
        };
        let mut volumes: Vec<SeriesVolume> = value
            .get("volumes")?
            .as_array()?
            .iter()
            .filter_map(|v| {
                Some(SeriesVolume {
                    name: v.get("name")?.as_str()?.to_string(),
                    pages: v.get("page_count").and_then(Value::as_u64).unwrap_or(0),
                    pending: v.get("ocr_pending").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect();
        volumes.sort_by(|a, b| comic::natural_cmp(&a.name, &b.name));
        Some(volumes)
    }

    /// The (series, volume) of a catalog volume's file, from the catalog and series as kept.
    fn moe_key_of(&self, path: &Path) -> Option<Key> {
        let folder = path.parent()?.file_name()?.to_string_lossy().into_owned();
        let (_, catalog) = self.moe_library_cached().ok()??;
        let name = catalog.as_array()?.iter().filter_map(|s| s.get("name")?.as_str()).find(|n| moe::safe_name(n) == folder)?.to_string();
        let (_, series) = self.moe_series_cached(&name).ok()??;
        let moe_dir = self.moe_dir();
        let volume = series
            .get("volumes")?
            .as_array()?
            .iter()
            .filter_map(|v| v.get("name")?.as_str())
            .find(|v| moe::volume_path(&moe_dir, &name, v) == path)?
            .to_string();
        Some(Key { series: name, volume })
    }

    /// Works out what to keep in the room (smart::plan), clears and fetches to
    /// match, and says what it did.
    fn run_smart(&self) -> Result<smart::Report> {
        let now = crate::db::now_ms();
        self.finish_moe_downloads();
        self.adopt_moe_downloads();
        let budget = self.smart_budget();
        let catalog = match self.moe_library_cached()? {
            Some((_, Value::Array(list))) => list,
            _ => match self.fetch_moe_library()?.1 {
                Value::Array(list) => list,
                _ => Vec::new(),
            },
        };
        let moe_dir = self.moe_dir();
        let leads = self.enricher.leads(&catalog);
        let lead = |n: &str| leads.get(n).cloned().unwrap_or_else(|| n.to_string());
        // Series by folder, and their Japanese titles.
        let mut name_of: HashMap<String, String> = HashMap::new();
        let mut native: HashMap<String, String> = HashMap::new();
        for s in &catalog {
            let Some(name) = s.get("name").and_then(Value::as_str) else { continue };
            name_of.insert(moe::safe_name(name), name.to_string());
            let title = s.pointer("/titles/native").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()).unwrap_or(name);
            native.insert(name.to_string(), title.to_string());
        }
        let title_of = |key: &Key, volumes: usize| volume_title(native.get(&key.series).unwrap_or(&key.series), &key.volume, volumes);

        // Downloads that failed wait a while before they're tried again.
        let failed: HashMap<Key, i64> = {
            let mut queue = self.moe_queue.lock().map_err(|_| anyhow!("busy"))?;
            let mut failed = self.smart.failed.lock().map_err(|_| anyhow!("busy"))?;
            queue.jobs.retain(|j| {
                let gone = j.smart && j.state == "failed";
                if gone {
                    failed.insert(Key::new(&j.series, &j.volume), now);
                }
                !gone
            });
            failed.retain(|_, at| now - *at < smart::RETRY_AFTER_MS);
            failed.clone()
        };

        // Gromit's volumes with your notes, highlights or bookmarks are yours now.
        let books = self.db.books()?;
        let book_at: HashMap<PathBuf, &Book> = books.iter().map(|b| (PathBuf::from(&b.path), b)).collect();
        for r in self.db.smart_volumes()?.iter().filter(|r| r.state == "fetched") {
            if let Some(b) = book_at.get(&moe::volume_path(&moe_dir, &r.series, &r.volume)) {
                if !self.db.notes(&b.id)?.is_empty() {
                    self.db.forget_smart_volume(&r.series, &r.volume)?;
                }
            }
        }
        let rows: HashMap<Key, SmartVolume> = self.db.smart_volumes()?.into_iter().map(|r| (Key::new(&r.series, &r.volume), r)).collect();
        let state_of = |k: &Key| rows.get(k).map(|r| r.state.as_str());
        let jobs = self.moe_jobs();

        // Bytes a page takes: in a series, from its volumes here; else across them all.
        let mut per_folder: HashMap<String, (u64, u64)> = HashMap::new();
        for b in &books {
            let path = Path::new(&b.path);
            let (true, Some(folder), Some(bytes)) = (path.starts_with(&moe_dir) && b.pages > 0, path.parent().and_then(Path::file_name), volume_bytes(path)) else {
                continue;
            };
            let e = per_folder.entry(folder.to_string_lossy().into_owned()).or_default();
            (e.0, e.1) = (e.0 + bytes, e.1 + b.pages as u64);
        }
        let all = per_folder.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let ratio = |(bytes, pages): (u64, u64)| (pages >= 50).then(|| bytes / pages);
        let per_page = |series: &str| per_folder.get(&moe::safe_name(series)).copied().and_then(ratio).or_else(|| ratio(all)).unwrap_or(smart::BYTES_PER_PAGE);
        let mut sizes = self.smart.sizes.lock().map_err(|_| anyhow!("busy"))?.clone();
        let mut titles: HashMap<Key, String> = HashMap::new();
        let usable = |key: &Key, v: &SeriesVolume| !v.pending && state_of(key) != Some("removed") && !failed.contains_key(key);
        let candidate = |key: Key, pages: u64| {
            let on_disk = volume_bytes(&moe::volume_path(&moe_dir, &key.series, &key.volume));
            let job = jobs.iter().find(|j| j.series == key.series && j.volume == key.volume);
            // Your own download on its way counts as here.
            let yours_coming = job.is_some_and(|j| !j.smart && matches!(j.state.as_str(), "queued" | "downloading" | "downloaded"));
            let bytes = on_disk
                .or_else(|| sizes.get(&key).copied())
                .or_else(|| job.map(|j| j.total).filter(|t| *t > 0))
                .unwrap_or_else(|| pages.max(1) * per_page(&key.series));
            let smart = state_of(&key) == Some("fetched") && !yours_coming;
            smart::Candidate { here: on_disk.is_some() || yours_coming, smart, bytes, key }
        };

        // Series you're reading: volumes opened here, read (by the reading log,
        // though removed since) or cleared once finished, the last two months.
        let mut read_at: HashMap<PathBuf, i64> = HashMap::new();
        let mut saw = |path: PathBuf, at: i64| {
            let e = read_at.entry(path).or_insert(0);
            *e = (*e).max(at);
        };
        for b in &books {
            if let Some(at) = b.last_opened_at {
                saw(PathBuf::from(&b.path), at.max(b.finished_at.unwrap_or(0)));
            }
        }
        for (_, path, at) in self.db.read_paths()? {
            saw(PathBuf::from(path), at);
        }
        for (key, r) in rows.iter().filter(|(_, r)| r.state == "cleared") {
            saw(moe::volume_path(&moe_dir, &key.series, &key.volume), r.changed_at);
        }
        let mut last: HashMap<&String, i64> = HashMap::new();
        for (path, at) in &read_at {
            let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned());
            if let Some(series) = folder.and_then(|f| name_of.get(&f)).filter(|_| path.starts_with(&moe_dir)) {
                let e = last.entry(series).or_insert(0);
                *e = (*e).max(*at);
            }
        }
        let mut recent: Vec<(&String, i64)> = last.into_iter().filter(|(_, at)| now - at < smart::READING_DAYS * DAY_MS).collect();
        recent.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let mut reading: Vec<smart::Reading> = Vec::new();
        for (series, _) in recent {
            let Some(volumes) = self.series_volumes(series, now) else { continue };
            // The furthest volume you've opened: how far into it, and whether it's done.
            let (mut furthest, mut opened) = (None, 0);
            for (i, v) in volumes.iter().enumerate() {
                let path = moe::volume_path(&moe_dir, series, &v.name);
                if read_at.contains_key(&path) {
                    opened += 1;
                    let book = book_at.get(&path).filter(|b| b.last_opened_at.is_some());
                    furthest = Some((i, book.map_or(1.0, |b| b.progress), book.is_none_or(|b| b.finished_at.is_some())));
                }
            }
            let Some((i, progress, finished)) = furthest else { continue };
            let ahead = if opened <= 1 && !finished && progress < 0.5 { smart::AHEAD_TRYING } else { smart::AHEAD };
            let mut next = Vec::new();
            for v in &volumes[i + 1..] {
                let key = Key::new(series, &v.name);
                if next.len() == ahead {
                    break;
                }
                if usable(&key, v) {
                    titles.insert(key.clone(), title_of(&key, volumes.len()));
                    next.push(candidate(key, v.pages));
                }
            }
            reading.push(smart::Reading { next });
        }

        // For you: the first volume of each pick, as the catalog's row would show them.
        let reader = self.reader_state(&catalog)?;
        let built = self.enricher.build(&catalog, &reader, &self.tidepool_titles(), now / DAY_MS);
        let mut picks: Vec<smart::Candidate> = Vec::new();
        if let Some(built) = &built {
            let read: HashSet<i64> = built.model.anchors.iter().filter(|(_, w, _)| *w > 0.0).map(|(a, _, _)| a.deck.id).collect();
            // A series whose volume you removed after Smart downloads fetched it isn't fetched again.
            let declined: HashSet<String> = rows.iter().filter(|(_, r)| r.state == "removed").map(|(k, _)| lead(&k.series)).collect();
            let excluded = |e: &catalog::Entry| {
                reader.library.contains(&e.name)
                    || reader.dismissed.contains(&e.name)
                    || declined.contains(&e.name)
                    || e.deck.is_some_and(|d| read.contains(&built.decks[d].id))
            };
            let mut names: Vec<String> = Vec::new();
            for round in 0..6 {
                for p in built.model.picks(&built.catalog, &built.decks, &built.space, &excluded, round * 3) {
                    if !names.contains(&p.series) {
                        names.push(p.series);
                    }
                }
                if names.len() >= smart::PICKS {
                    break;
                }
            }
            for series in names.iter().take(smart::PICKS) {
                let Some(volumes) = self.series_volumes(series, now) else { continue };
                let Some(v) = volumes.iter().find(|v| !v.pending) else { continue };
                let key = Key::new(series, &v.name);
                if usable(&key, v) {
                    titles.insert(key.clone(), title_of(&key, volumes.len()));
                    picks.push(candidate(key, v.pages));
                }
            }
        }

        // Gromit's volumes here, the most recently read or fetched first, so the oldest go first.
        let dismissed = |series: &str| reader.dismissed.contains(&lead(series));
        let mut held: Vec<(i64, smart::Held)> = Vec::new();
        for (key, r) in rows.iter().filter(|(_, r)| r.state == "fetched") {
            let path = moe::volume_path(&moe_dir, &key.series, &key.volume);
            let Some(bytes) = volume_bytes(&path) else { continue };
            sizes.insert(key.clone(), bytes);
            let book = book_at.get(&path);
            let opened = book.and_then(|b| b.last_opened_at);
            let finished = book.is_some_and(|b| b.finished_at.is_some());
            // Finished only just: you may still look back, so it's kept a day.
            let reading = opened.is_some_and(|at| !finished || now - at < smart::FINISHED_GRACE_MS);
            titles.entry(key.clone()).or_insert_with(|| book.map_or_else(|| key.volume.clone(), |b| b.title.clone()));
            let candidate = smart::Candidate { key: key.clone(), bytes, here: true, smart: true };
            let wanted = opened.is_some() || !dismissed(&key.series);
            held.push((opened.unwrap_or(0).max(r.changed_at), smart::Held { candidate, reading, finished: finished && !reading, wanted }));
        }
        held.sort_by(|a, b| b.0.cmp(&a.0));
        let held: Vec<smart::Held> = held.into_iter().map(|(_, h)| h).collect();

        let plan = smart::plan(&reading, &picks, &held, budget);

        // Clear: a finished volume is noted as read, so its series carries on from it.
        for key in &plan.clear {
            let path = moe::volume_path(&moe_dir, &key.series, &key.volume);
            let book = book_at.get(&path);
            if let Some(b) = book {
                self.archives.lock().map_err(|_| anyhow!("busy"))?.remove(&b.id);
                self.db.remove_book(&b.id)?;
            }
            remove_volume_files(&path);
            if book.is_some_and(|b| b.finished_at.is_some()) {
                let reason = rows.get(key).map_or("next", |r| r.reason.as_str());
                self.db.set_smart_volume(&key.series, &key.volume, reason, "cleared")?;
            } else {
                self.db.forget_smart_volume(&key.series, &key.volume)?;
            }
        }
        // Downloads no longer wanted, not yet begun, are dropped; so are ones
        // lost on the way (Gromit closed during them) and not wanted now.
        self.cancel_smart_downloads(&|k| plan.keeps(k));
        let queued: HashSet<Key> = self.moe_jobs().iter().map(|j| Key::new(&j.series, &j.volume)).collect();
        for (key, r) in &rows {
            let path = moe::volume_path(&moe_dir, &key.series, &key.volume);
            let lost = !plan.keeps(key) && !plan.clear.contains(key) && !queued.contains(key) && volume_bytes(&path).is_none();
            if r.state == "fetched" && lost {
                remove_volume_files(&path);
                self.db.forget_smart_volume(&key.series, &key.volume)?;
            }
        }
        for (key, why) in &plan.fetch {
            if state_of(key) != Some("fetched") {
                self.db.set_smart_volume(&key.series, &key.volume, why.reason(), "fetched")?;
            }
            let title = titles.get(key).cloned().unwrap_or_else(|| key.volume.clone());
            self.queue_moe_download(key.series.clone(), key.volume.clone(), title, true)?;
        }

        let items = plan
            .keep
            .iter()
            .map(|k| {
                let key = Key::new(&k.series, &k.volume);
                let reason = rows.get(&key).map_or(k.why.reason(), |r| if r.reason == "pick" { "pick" } else { "next" });
                smart::ReportItem {
                    title: titles.get(&key).cloned().unwrap_or_else(|| k.volume.clone()),
                    book_id: book_at.get(&moe::volume_path(&moe_dir, &k.series, &k.volume)).map(|b| b.id.clone()),
                    series: k.series.clone(),
                    volume: k.volume.clone(),
                    why: k.why,
                    reason,
                    bytes: k.bytes,
                    here: k.here,
                }
            })
            .collect();
        if let Ok(mut kept) = self.smart.sizes.lock() {
            *kept = sizes;
        }
        Ok(smart::Report {
            ran_at: now,
            budget,
            used: plan.keep.iter().filter(|k| k.here).map(|k| k.bytes).sum(),
            planned: plan.used,
            waiting: plan.waiting,
            picks_ready: built.is_some(),
            items,
            error: None,
        })
    }

    /// Smart downloads' last report, with each volume's download as it is now.
    fn smart_status(&self) -> Result<Value> {
        let on = self.setting_bool(SMART_ON, false);
        let running = self.smart.running.lock().map(|r| *r).unwrap_or(false);
        let report = if on { self.smart.report.lock().map_err(|_| anyhow!("busy"))?.clone() } else { None };
        let mut report = to_value(report)?;
        if let Some(items) = report.get_mut("items").and_then(Value::as_array_mut) {
            let jobs = self.moe_jobs();
            let moe_dir = self.moe_dir();
            let books: HashMap<String, String> = self.db.books()?.into_iter().map(|b| (b.path, b.id)).collect();
            for item in items.iter_mut() {
                let series = item["series"].as_str().unwrap_or_default().to_string();
                let volume = item["volume"].as_str().unwrap_or_default().to_string();
                let job = jobs.iter().find(|j| j.series == series && j.volume == volume);
                item["job"] = job.map_or(Value::Null, |j| json!({ "state": j.state, "done": j.done, "total": j.total, "error": j.error }));
                let path = moe::volume_path(&moe_dir, &series, &volume).to_string_lossy().into_owned();
                if let Some(id) = books.get(&path) {
                    item["bookId"] = json!(id);
                    item["here"] = json!(true);
                }
            }
        }
        Ok(json!({ "on": on, "running": running, "report": report }))
    }

    // ---- suggestions from jiten.moe ---------------------------------------------

    /// Matches, similar titles and covers kept from jiten.moe.
    fn jiten_dir(&self) -> PathBuf {
        self.data_dir.join("cache").join("jiten.moe")
    }

    /// A setting that holds a list.
    fn setting_list(&self, key: &str) -> Vec<Value> {
        self.db.setting(key).ok().flatten().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    /// Japanese novels to try next (see jiten.rs): like the Japanese books
    /// read lately, and near the difficulty the reader is comfortable at.
    fn suggestions(&self) -> Result<jiten::Suggestions> {
        if !self.setting_bool(SUGGEST_SETTING, true) {
            return Ok(jiten::Suggestions::default());
        }
        // One at a time: a second request waits, then finds everything kept.
        let _turn = self.jiten_busy.lock().map_err(|_| anyhow!("busy"))?;
        let dir = self.jiten_dir();
        let now = crate::db::now_ms();
        let ignored: HashSet<String> = self.setting_list(SUGGEST_IGNORED).iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let hidden: HashSet<i64> = self.setting_list(SUGGEST_HIDDEN).iter().filter_map(Value::as_i64).collect();
        let books = self.db.books()?;
        let stats: HashMap<String, BookStat> = self.db.book_stats()?.into_iter().map(|s| (s.book_id.clone(), s)).collect();
        let japanese: Vec<&Book> = books.iter().filter(|b| is_japanese_book(b)).collect();
        // Characters an hour, once ten minutes are logged.
        let speed = |chars: i64, seconds: i64| (seconds >= 600 && chars > 0).then(|| chars as f64 / (seconds as f64 / 3600.0));
        let (chars, seconds) = japanese.iter().filter_map(|b| stats.get(&b.id)).fold((0, 0), |(c, s), x| (c + x.chars, s + x.seconds));

        // The books to start from, the ones read most recently first. Books
        // begun and left long ago say "not for me", so they don't count.
        struct Candidate<'a> {
            book: &'a Book,
            active: i64,
            read: bool,
            speed: Option<f64>,
        }
        let mut candidates: Vec<Candidate> = japanese
            .iter()
            .filter(|b| !ignored.contains(&b.id))
            .filter_map(|b| {
                let stat = stats.get(&b.id);
                let active = [b.last_opened_at, stat.map(|s| s.last_at), b.finished_at].into_iter().flatten().max().unwrap_or(b.added_at);
                let finished = b.finished_at.is_some();
                let read = finished || b.progress >= 0.05 || stat.is_some_and(|s| s.seconds >= 600);
                let dropped = !finished && b.progress < 0.25 && b.last_opened_at.is_some() && now - active > DROPPED_AFTER_MS;
                (!dropped).then(|| Candidate { book: b, active, read, speed: stat.and_then(|s| speed(s.chars, s.seconds)) })
            })
            .collect();
        candidates.sort_by_key(|c| std::cmp::Reverse((c.read, c.active)));

        let mut matches = jiten::load_matches(&dir);
        let (mut changed, mut lookups) = (false, 0);
        let mut error: Option<String> = None;
        let mut seeds: Vec<jiten::Seed> = Vec::new();
        for c in &candidates {
            // Books not yet read only stand in when nothing has been.
            if seeds.len() >= MAX_SEEDS || (!c.read && !seeds.is_empty()) {
                break;
            }
            let title = c.book.title.as_str();
            if matches.get(&c.book.id).is_none_or(|m| m.stale(title, now)) {
                // Once jiten.moe can't be reached, only what's kept is used.
                if error.is_some() || lookups >= MAX_LOOKUPS {
                    continue;
                }
                lookups += 1;
                match jiten::find(title) {
                    Ok(deck) => {
                        matches.insert(c.book.id.clone(), jiten::Match { title: title.to_string(), deck, checked_at: now });
                        changed = true;
                    }
                    Err(e) => {
                        error = Some(format!("{e:#}"));
                        continue;
                    }
                }
            }
            let Some(deck) = matches.get(&c.book.id).and_then(|m| m.deck.clone()) else { continue };
            let finished = c.book.finished_at.is_some();
            let base = if finished {
                1.0
            } else if c.read {
                0.5 + 0.5 * (c.book.progress / 0.5).min(1.0)
            } else {
                0.3
            };
            seeds.push(jiten::Seed {
                book_id: c.book.id.clone(),
                title: c.book.title.clone(),
                deck,
                finished,
                progress: c.book.progress,
                chars_per_hour: c.speed,
                weight: base * 0.85f64.powi(seeds.len() as i32),
            });
        }
        if changed {
            // Books removed since take their matches with them.
            let ids: HashSet<&str> = books.iter().map(|b| b.id.as_str()).collect();
            matches.retain(|id, _| ids.contains(id.as_str()));
            if let Err(e) = jiten::save_matches(&dir, &matches) {
                eprintln!("keeping jiten.moe matches: {e:#}");
            }
        }

        let mut similar = Vec::new();
        for seed in &seeds {
            let list = if error.is_some() {
                jiten::similar_kept(&dir, seed.deck.deck_id).map(|(_, list)| list).unwrap_or_default()
            } else {
                jiten::similar_cached(&dir, seed.deck.deck_id, now).unwrap_or_else(|e| {
                    error = Some(format!("{e:#}"));
                    Vec::new()
                })
            };
            similar.push(list);
        }

        // Nothing already in the library (by match or by title), and nothing hidden.
        let mut owned: HashSet<i64> = HashSet::new();
        for deck in books.iter().filter_map(|b| matches.get(&b.id)).filter_map(|m| m.deck.as_ref()) {
            owned.insert(deck.deck_id);
            owned.extend(deck.parent_deck_id);
        }
        let owned_titles: HashSet<String> = books.iter().map(|b| jiten::title_key(&jiten::base_title(&b.title))).collect();
        let skip = |d: &jiten::Deck| {
            [Some(d.deck_id), d.parent_deck_id].into_iter().flatten().any(|id| owned.contains(&id) || hidden.contains(&id))
                || owned_titles.contains(&jiten::title_key(&jiten::base_title(&d.original_title)))
        };
        let level = jiten::comfortable_level(&seeds);
        let ranked = jiten::rank(&seeds, &similar, level, skip, MAX_SUGGESTIONS);
        Ok(jiten::Suggestions {
            enabled: true,
            level,
            chars_per_hour: speed(chars, seconds),
            based_on: seeds.iter().map(jiten::book_ref).collect(),
            suggestions: ranked.iter().map(|r| jiten::Suggestion::new(r, &seeds)).collect(),
            error,
        })
    }

    /// Downloads the OCR model in the background, unless it's here or on its way.
    fn start_ocr_download(&self) {
        let dir = ppocr::model_dir(&self.data_dir);
        {
            let Ok(mut state) = self.ocr_download.lock() else { return };
            if state.running || ppocr::is_downloaded(&dir) {
                return;
            }
            *state = OcrDownload { running: true, done: 0, total: ppocr::download_size(), error: None };
        }
        let state = self.ocr_download.clone();
        std::thread::spawn(move || {
            let progress = |done, total| {
                if let Ok(mut s) = state.lock() {
                    (s.done, s.total) = (done, total);
                }
            };
            let result = ppocr::download(&dir, progress);
            if let Ok(mut s) = state.lock() {
                s.running = false;
                s.error = result.err().map(|e| format!("{e:#}"));
            }
        });
    }

    fn ocr_status(&self) -> Value {
        let dir = ppocr::model_dir(&self.data_dir);
        let downloaded = ppocr::is_downloaded(&dir);
        let download = self.ocr_download.lock().map(|d| d.clone()).unwrap_or_default();
        json!({
            "available": downloaded,
            "engine": format!("PP-OCRv6 manga {}", ppocr::REVISION),
            "detail": if downloaded { dir.display().to_string() } else { String::new() },
            "size": ppocr::download_size(),
            "download": download,
        })
    }

    // ---- Matcha sync ---------------------------------------------------------

    /// This PC's device ID for sync, made once.
    fn device_id(&self) -> Result<String> {
        if let Some(id) = self.setting_str("sync.deviceId").filter(|s| !s.is_empty()) {
            return Ok(id);
        }
        let seed = format!("{}-{}-{}", crate::db::now_ms(), std::process::id(), self.data_dir.display());
        let id = format!("gromit-{}", &sync::md5_hex(&seed)[..16]);
        self.db.set_setting("sync.deviceId", &json!(id))?;
        Ok(id)
    }

    fn account(&self) -> Result<sync::Account> {
        let key = self.setting_str("sync.key").unwrap_or_default();
        let user = self.setting_str("sync.user").unwrap_or_default();
        if key.is_empty() || user.is_empty() {
            return Err(anyhow!("Sign in to a sync server in Settings first."));
        }
        Ok(sync::Account {
            server: sync::normalize_server(&self.setting_str("sync.server").unwrap_or_default()),
            user,
            key,
            device_id: self.device_id()?,
        })
    }

    /// The ID the sync server knows a book by: Matcha's default is the file
    /// name's MD5. A `.mokuro` volume is a manga folder, which Matcha knows by
    /// its name whichever way it matches (there's no one file to hash).
    fn document_id(&self, book: &Book) -> String {
        if let Some(id) = sync::folder_id(&book.path) {
            id
        } else if self.setting_str("sync.matching").as_deref() == Some("binary") {
            book.id.clone()
        } else {
            sync::file_name_id(&book.path)
        }
    }

    /// Another device's place in a book. With `twins`, a comic nobody has
    /// read under this name is looked up under its other names (sync::twin_ids).
    fn sync_pull(&self, id: &str, twins: bool) -> Result<Option<sync::RemoteProgress>> {
        let account = self.account()?;
        let book = self.book(id)?;
        let document = self.document_id(&book);
        let mut remote = sync::get_progress(&account, &document)?;
        if remote.is_none() && twins && book.format != "epub" {
            for twin in sync::twin_ids(&book.path).into_iter().filter(|t| *t != document) {
                if let Some(r) = sync::get_progress(&account, &twin)? {
                    remote = Some(sync::RemoteProgress { by_share: true, ..r });
                    break;
                }
            }
        }
        if let Some(r) = &remote {
            if r.device_id != account.device_id && !r.device.is_empty() {
                self.db.save_device_position(&DevicePosition {
                    book_id: id.to_string(),
                    device: r.device.clone(),
                    device_id: r.device_id.clone(),
                    percentage: r.percentage,
                    progress: r.progress.clone(),
                    updated_at: r.timestamp * 1000,
                })?;
            }
        }
        Ok(remote.filter(|r| r.device_id != account.device_id))
    }

    fn sync_push(&self, id: &str, progress: &str, percentage: f64) -> Result<()> {
        if !self.setting_bool("sync.positions", true) {
            return Ok(());
        }
        let account = self.account()?;
        let book = self.book(id)?;
        let file_name = Path::new(&book.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        sync::put_progress(
            &account,
            &self.document_id(&book),
            progress,
            percentage,
            &sync::Metadata { file_name: &file_name, title: &book.title, author: &book.author, language: &book.language },
        )
    }

    /// Fetches other devices' places in recent books and sends this PC's reading time.
    fn sync_now(&self, tz: &Zone) -> Result<Value> {
        let account = self.account()?;
        let now = crate::db::now_ms();
        let mut positions = 0;
        let mut errors = Vec::new();
        if self.setting_bool("sync.positions", true) {
            let recent = self
                .db
                .books()?
                .into_iter()
                .filter(|b| b.last_opened_at.is_some_and(|t| now - t < 90 * 86_400_000))
                .take(30);
            for book in recent {
                match self.sync_pull(&book.id, false) {
                    Ok(Some(_)) => positions += 1,
                    Ok(None) => {}
                    Err(e) => {
                        errors.push(format!("{e:#}"));
                        break;
                    }
                }
            }
        }
        if self.setting_bool("sync.insights", true) && errors.is_empty() {
            if let Err(e) = self.push_insights(&account, tz) {
                errors.push(format!("{e:#}"));
            }
        }
        if errors.is_empty() {
            self.db.set_setting("sync.lastAt", &json!(now))?;
        }
        Ok(json!({ "positions": positions, "error": errors.first(), "at": now }))
    }

    /// Sends reading time to CrossPoint as Matcha does: everything the first
    /// time, then the days from the last one sent (again, as its minutes may
    /// have grown) on.
    fn push_insights(&self, account: &sync::Account, tz: &Zone) -> Result<()> {
        let now = crate::db::now_ms();
        let today = tz.day(now);
        let books: HashMap<String, Book> = self.db.books()?.into_iter().map(|b| (b.id.clone(), b)).collect();
        let stats = self.db.book_stats()?;
        let mut per_book: HashMap<String, (Vec<(String, i64)>, [i64; 7])> = HashMap::new();
        let mut per_day: BTreeMap<String, i64> = BTreeMap::new();
        let mut dow_all = [0i64; 7];
        // As Matcha: only days with reading, none after today (a wrong clock would park the
        // upload marker in the future), none older than the 730 days it keeps.
        let keep = |day: &str, seconds: i64| seconds > 0 && days_of_date(day).is_some_and(|d| d <= today && d > today - 730);
        // Every day read up to today, for the history bitmap and the all-time longest streak.
        let mut read_days: HashSet<String> = HashSet::new();
        for (book_id, day, weekday, seconds) in self.db.book_days(tz)? {
            if seconds > 0 && days_of_date(&day).is_some_and(|d| d <= today) {
                read_days.insert(day.clone());
            }
            let entry = per_book.entry(book_id).or_default();
            entry.1[weekday as usize] += seconds;
            dow_all[weekday as usize] += seconds;
            if keep(&day, seconds) {
                entry.0.push((day.clone(), seconds));
                *per_day.entry(day).or_default() += seconds;
            }
        }
        let utc_midnight = |ms: i64| tz.day(ms) * 86_400;
        let mut insights = Vec::new();
        for s in stats.iter().filter(|s| s.seconds > 0) {
            let Some(book) = books.get(&s.book_id) else { continue };
            let (daily, dow) = per_book.remove(&s.book_id).unwrap_or_default();
            insights.push(sync::BookInsight {
                document: self.document_id(book),
                file_name: Path::new(&book.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                language: book.language.clone(),
                sessions: s.sessions,
                seconds: s.seconds,
                completed: book.finished_at.is_some(),
                start_date: utc_midnight(s.first_at),
                finished_date: book.finished_at.map(utc_midnight).unwrap_or(0),
                dow,
                daily,
            });
        }
        let mut tod = [0i64; 4];
        for bucket in self.db.time_buckets(tz)? {
            tod[bucket.part.clamp(0, 3) as usize] += bucket.seconds;
        }
        let global = sync::GlobalInsight {
            seconds: stats.iter().map(|s| s.seconds).sum(),
            completed: books.values().filter(|b| b.finished_at.is_some()).count() as i64,
            // Days from 2000-01-01 (day 10957 since 1970) to today.
            anchor_day: today - 10_957,
            history: (0..730).map(|i| read_days.contains(&date_of_days(today - i))).collect(),
            longest_streak: longest_streak(&read_days),
            dow: dow_all,
            tod,
            daily: per_day.into_iter().collect(),
        };
        let sent: String = self.db.setting(INSIGHTS_SENT)?.and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
        // A server that keeps no reading time (plain KOReader sync) isn't an error: positions still sync.
        if let sync::Insights::Sent(Some(last)) = sync::put_insights(account, &insights, &global, &sent)? {
            self.db.set_setting(INSIGHTS_SENT, &json!(last))?;
        }
        Ok(())
    }
}

/// Setting: Smart downloads keep manga ready (smart.rs).
const SMART_ON: &str = "smart.on";
/// Setting: the room they may use, in GB.
const SMART_GB: &str = "smart.gb";

/// A catalog volume, as Smart downloads need it.
struct SeriesVolume {
    name: String,
    pages: u64,
    /// mokuro.moe hasn't read its text yet, so it can't be downloaded.
    pending: bool,
}

/// A catalog volume's title in the library, as the catalog page names it:
/// the series' Japanese title and the volume's number (none for a lone first volume).
fn volume_title(series: &str, volume: &str, volumes: usize) -> String {
    match volume_number(volume) {
        Some(n) if !(volumes == 1 && n == 1) => format!("{series} {n}"),
        _ => series.to_string(),
    }
}

/// A downloaded catalog volume's size, its .cbz and .mokuro, when both are
/// there (the .mokuro downloads first, so both means it's whole).
fn volume_bytes(cbz: &Path) -> Option<u64> {
    let size = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    Some(size(cbz)? + size(&cbz.with_extension("mokuro"))?)
}

/// Removes a catalog volume's files (and any partial download), and its series folder once empty.
fn remove_volume_files(cbz: &Path) {
    for file in [cbz.to_path_buf(), cbz.with_extension("mokuro"), cbz.with_extension("cbz.part"), cbz.with_extension("mokuro.part")] {
        let _ = std::fs::remove_file(file);
    }
    if let Some(series) = cbz.parent() {
        let _ = std::fs::remove_dir(series); // only if now empty
    }
}

/// Setting: suggest Japanese novels from jiten.moe in the library.
const SUGGEST_SETTING: &str = "suggest.books";
/// Setting: books suggestions shouldn't start from (book IDs).
const SUGGEST_IGNORED: &str = "suggest.ignoredBooks";
/// Setting: suggestions the reader isn't interested in (jiten.moe deck IDs).
const SUGGEST_HIDDEN: &str = "suggest.hidden";
/// Suggestions start from at most this many books, the ones read most recently.
const MAX_SEEDS: usize = 8;
/// Books looked up on jiten.moe in one go; the rest wait for the next time the library opens.
const MAX_LOOKUPS: usize = 12;
const MAX_SUGGESTIONS: usize = 12;
/// A book begun (under a quarter read) and not opened for this long was put down.
const DROPPED_AFTER_MS: i64 = 60 * 86_400_000;

/// An EPUB in Japanese, by its language or, with none given, its vertical text.
fn is_japanese_book(b: &Book) -> bool {
    let language = b.language.split('-').next().unwrap_or("").to_ascii_lowercase();
    b.format == "epub" && (language == "ja" || (language.is_empty() && b.vertical))
}

/// Setting: the last day (YYYY-MM-DD) whose reading time went to CrossPoint; empty for none yet.
const INSIGHTS_SENT: &str = "sync.insightsSent";

/// The most days in a row with reading, ever (what CrossPoint's `streak` holds).
pub fn longest_streak(read_days: &HashSet<String>) -> i64 {
    let mut days: Vec<i64> = read_days.iter().filter_map(|d| days_of_date(d)).collect();
    days.sort_unstable();
    let (mut best, mut run) = (0, 0);
    for (i, day) in days.iter().enumerate() {
        run = if i > 0 && days[i - 1] + 1 == *day { run + 1 } else { 1 };
        best = best.max(run);
    }
    best
}

/// Days since 1970-01-01 of a YYYY-MM-DD date (the inverse of date_of_days).
pub fn days_of_date(date: &str) -> Option<i64> {
    let mut parts = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    // Howard Hinnant's algorithm.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Downloading the OCR model: how far it has got, or why it stopped.
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct OcrDownload {
    running: bool,
    done: u64,
    total: u64,
    error: Option<String>,
}

/// A response to a book request: the bytes, their type and, for a range, (first, last, total).
pub struct Served {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub range: Option<(u64, u64, u64)>,
}

/// "bytes=100-199" or "bytes=100-".
fn parse_range(header: &str) -> Option<(u64, Option<u64>)> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let (a, b) = spec.split(',').next()?.split_once('-')?;
    let start = a.trim().parse().ok()?;
    let end = if b.trim().is_empty() { None } else { Some(b.trim().parse().ok()?) };
    Some((start, end))
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_streaks() {
        for n in [0, 10_957, 20_399, 20_454, -1] {
            assert_eq!(days_of_date(&date_of_days(n)), Some(n));
        }
        let days: HashSet<String> = [100, 101, 102, 103, 200, 201, 300].iter().map(|d| date_of_days(*d)).collect();
        assert_eq!(longest_streak(&days), 4);
        assert_eq!(longest_streak(&HashSet::new()), 0);
    }

    #[test]
    fn civil_dates_and_streaks() {
        assert_eq!(date_of_days(0), "1970-01-01");
        assert_eq!(date_of_days(20_399), "2025-11-07");
        assert_eq!(date_of_days(10_957), "2000-01-01");
        let today = 20_399;
        let days: HashSet<String> = [20_399, 20_398, 20_397, 20_395].iter().map(|d| date_of_days(*d)).collect();
        assert_eq!(streak(&days, today), 3);
        // Nothing yet today: the streak up to yesterday still counts.
        assert_eq!(streak(&days, today + 1), 3);
        assert_eq!(streak(&days, today + 2), 0);
    }

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range("bytes=0-65535"), Some((0, Some(65535))));
        assert_eq!(parse_range("bytes=100-"), Some((100, None)));
        assert_eq!(parse_range("items=1-2"), None);
    }

    #[test]
    fn formats_from_extensions() {
        assert_eq!(format_of(Path::new("a/b.EPUB")), Some("epub"));
        assert_eq!(format_of(Path::new("v01.cbz")), Some("comic"));
        assert_eq!(format_of(Path::new("scan.pdf")), Some("pdf"));
        assert_eq!(format_of(Path::new("notes.txt")), None);
    }
}

/// A volume's number, from the last number in its file name ("…_03" is 3).
fn volume_number(name: &str) -> Option<u64> {
    let digits: String = name
        .chars()
        .rev()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

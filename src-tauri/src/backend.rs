//! Everything the UI asks of the backend that doesn't need a window: books,
//! positions, notes, settings, the reading log and its statistics, comics and
//! OCR, Claude explanations, AnkiConnect and Matcha sync.
//!
//! The app calls `Backend::call` through one Tauri command; the dev server
//! (devserver.rs) calls the same thing over HTTP, so the UI can be driven in a
//! browser against the real backend.

use crate::comic::{self, TextPage};
use crate::db::{Book, Db, DevicePosition, NewBook, NewNote, PageRead, Position};
use crate::{anki, claude, epub, ocr, sync};
use anyhow::{anyhow, Context, Result};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Inside a book's URL space, paths under this prefix are Gromit's own: the
/// whole file (for PDF.js) and a saved cover.
pub const OWN_PREFIX: &str = "_gromit/";

/// The book ID under which files from Settings' folders are served: `_local/<full path>`.
pub const LOCAL_ID: &str = "_local";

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
    /// OneOCR, loaded the first time a page needs it.
    ocr: Mutex<Option<std::result::Result<ocr::OneOcr, String>>>,
    /// Books named on the command line ("Open with Gromit Reader"), until the library takes them.
    pub launch_files: Mutex<Vec<String>>,
}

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
}

/// The format of a file, from its extension.
pub fn format_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "epub" => Some("epub"),
        "cbz" | "zip" => Some("comic"),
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
            data_dir,
            archives: Mutex::new(HashMap::new()),
            mokuro: Mutex::new(HashMap::new()),
            ocr: Mutex::new(None),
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
            "list_books" => to_value(self.db.books()?),
            "open_book" => to_value(self.open_book(&args::<Id>(a)?.id)?),
            "remove_book" => {
                let Id { id } = args(a)?;
                self.archives.lock().map_err(|_| anyhow!("busy"))?.remove(&id);
                self.db.remove_book(&id)?;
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
                if key.starts_with("sync.") && matches!(key.as_str(), "sync.key" | "sync.deviceId") {
                    return Err(anyhow!("{key} is managed by Gromit Reader"));
                }
                self.db.set_setting(&key, &value)?;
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
            "write_text_file" => {
                // For exports, to a path the user picked in a save dialog.
                #[derive(Deserialize)]
                struct A {
                    path: String,
                    text: String,
                }
                let A { path, text } = args(a)?;
                std::fs::write(&path, text).with_context(|| format!("writing {path}"))?;
                Ok(Value::Null)
            }
            "reading_stats" => {
                let tz = tz_arg(&a);
                to_value(json!({
                    "days": self.db.daily_stats(tz)?,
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
                let BookPage { id, page } = args(a)?;
                to_value(self.comic_text(&id, page)?)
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
                to_value(self.ocr_bytes(&id, page, &bytes)?)
            }
            "ocr_status" => to_value(self.ocr_status()),
            "ocr_progress" => to_value(self.db.ocr_page_count(&args::<Id>(a)?.id)?),
            "save_cover" => {
                #[derive(Deserialize)]
                struct A {
                    id: String,
                    image: String,
                }
                let A { id, image } = args(a)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.as_bytes())?;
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
                let key = if req.kind == "scene" { "claude.scene" } else { "claude.line" };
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
                }
                let A { image, file_name } = args(a)?;
                let bytes = base64::engine::general_purpose::STANDARD.decode(image.as_bytes())?;
                let url = self.setting_str("anki.url").unwrap_or_else(|| anki::DEFAULT_URL.into());
                let field = self.setting_str("anki.pictureField").unwrap_or_else(|| "Picture".into());
                to_value(json!({ "noteId": anki::attach_picture(&url, &field, &file_name, &bytes)? }))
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
                Ok(Value::Null)
            }
            "sync_logout" => {
                self.db.set_setting("sync.key", &json!(""))?;
                Ok(Value::Null)
            }
            "sync_pull" => {
                let Id { id } = args(a)?;
                to_value(self.sync_pull(&id)?)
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
            "sync_now" => to_value(self.sync_now(tz_arg(&a))?),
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
        let format = format_of(path).ok_or_else(|| anyhow!("Gromit Reader opens EPUB, CBZ/ZIP and PDF files"))?;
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
                let info = comic::parse(path)?;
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
        };
        match opened.book.format.as_str() {
            "epub" => {
                let info = epub::parse(path)?;
                opened.spine = info.spine;
                opened.spine_sizes = info.spine_sizes;
                opened.toc = info.toc;
            }
            "comic" => {
                opened.pages = comic::pages(&comic::open(path)?);
                opened.has_mokuro = comic::mokuro_path(path).is_some();
                if opened.book.pages != opened.pages.len() as i64 {
                    self.db.set_pages(id, opened.pages.len() as i64)?;
                    opened.book.pages = opened.pages.len() as i64;
                }
            }
            _ => {}
        }
        self.db.touch(id)?;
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
            open.insert(id.to_string(), epub::open(Path::new(&book.path))?);
        }
        let archive = open.get_mut(id).expect("inserted above");
        epub::read_bytes(archive, inner)
    }

    // ---- comics and OCR ------------------------------------------------------

    /// The text on a comic page: from its .mokuro file, from earlier OCR, or by OCR now.
    fn comic_text(&self, id: &str, page: i64) -> Result<Option<TextPage>> {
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
        let pages = comic::pages(&comic::open(Path::new(&book.path))?);
        let name = pages.get(page as usize).ok_or_else(|| anyhow!("there is no page {}", page + 1))?;
        let bytes = self.archive_bytes(id, name)?;
        self.ocr_bytes(id, page, &bytes).map(Some)
    }

    /// Runs OCR on an image and keeps the result for next time.
    fn ocr_bytes(&self, id: &str, page: i64, bytes: &[u8]) -> Result<TextPage> {
        if let Some(saved) = self.db.ocr_page(id, page)? {
            return Ok(serde_json::from_str(&saved)?);
        }
        let mut engine = self.ocr.lock().map_err(|_| anyhow!("busy"))?;
        if engine.is_none() {
            let own = self.data_dir.join("oneocr");
            *engine = Some(
                ocr::locate(&own)
                    .and_then(|dir| ocr::OneOcr::load(&dir))
                    .map_err(|e| format!("{e:#}")),
            );
        }
        let ocr = match engine.as_ref().expect("set above") {
            Ok(ocr) => ocr,
            Err(e) => return Err(anyhow!("{e}")),
        };
        let text = ocr.recognize(bytes)?;
        self.db.save_ocr_page(id, page, "oneocr", &serde_json::to_string(&text)?)?;
        Ok(text)
    }

    fn ocr_status(&self) -> Value {
        if !cfg!(windows) {
            return json!({ "available": false, "engine": "", "detail": "OCR uses OneOCR, which only runs on Windows. Manga with a .mokuro file still works." });
        }
        match ocr::locate(&self.data_dir.join("oneocr")) {
            Ok(dir) => json!({ "available": true, "engine": "OneOCR", "detail": dir.display().to_string() }),
            Err(e) => json!({ "available": false, "engine": "OneOCR", "detail": format!("{e:#}") }),
        }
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

    /// The ID the sync server knows a book by: Matcha's default is the file name's MD5.
    fn document_id(&self, book: &Book) -> String {
        if self.setting_str("sync.matching").as_deref() == Some("binary") {
            book.id.clone()
        } else {
            sync::file_name_id(&book.path)
        }
    }

    fn sync_pull(&self, id: &str) -> Result<Option<sync::RemoteProgress>> {
        let account = self.account()?;
        let book = self.book(id)?;
        let remote = sync::get_progress(&account, &self.document_id(&book))?;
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
    fn sync_now(&self, tz: i64) -> Result<Value> {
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
                match self.sync_pull(&book.id) {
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

    fn push_insights(&self, account: &sync::Account, tz: i64) -> Result<()> {
        let now = crate::db::now_ms();
        let today = (now / 1000 + tz * 60).div_euclid(86_400);
        let books: HashMap<String, Book> = self.db.books()?.into_iter().map(|b| (b.id.clone(), b)).collect();
        let stats = self.db.book_stats()?;
        let mut per_book: HashMap<String, (Vec<(String, i64)>, [i64; 7])> = HashMap::new();
        let mut per_day: BTreeMap<String, i64> = BTreeMap::new();
        let mut dow_all = [0i64; 7];
        for (book_id, day, weekday, seconds) in self.db.book_days(tz)? {
            let entry = per_book.entry(book_id).or_default();
            entry.0.push((day.clone(), seconds));
            entry.1[weekday as usize] += seconds;
            dow_all[weekday as usize] += seconds;
            *per_day.entry(day).or_default() += seconds;
        }
        let utc_midnight = |ms: i64| (ms / 1000 + tz * 60).div_euclid(86_400) * 86_400;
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
        let read_days: HashSet<String> = per_day.iter().filter(|(_, s)| **s > 0).map(|(d, _)| d.clone()).collect();
        let mut tod = [0i64; 4];
        for bucket in self.db.time_buckets(tz)? {
            tod[bucket.part.clamp(0, 3) as usize] += bucket.seconds;
        }
        let global = sync::GlobalInsight {
            seconds: stats.iter().map(|s| s.seconds).sum(),
            sessions: stats.iter().map(|s| s.sessions).sum(),
            completed: books.values().filter(|b| b.finished_at.is_some()).count() as i64,
            // Days from 2000-01-01 (day 10957 since 1970) to today.
            anchor_day: today - 10_957,
            history: (0..730).map(|i| read_days.contains(&date_of_days(today - i))).collect(),
            streak: streak(&read_days, today),
            dow: dow_all,
            tod,
            daily: per_day.into_iter().collect(),
        };
        sync::put_insights(account, &insights, &global)
    }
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

fn tz_arg(a: &Value) -> i64 {
    a.get("tzOffsetMin").and_then(Value::as_i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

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

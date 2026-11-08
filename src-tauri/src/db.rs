//! Gromit Reader's two SQLite files, both in %APPDATA%\Gromit Reader:
//!   library.sqlite      books, where you are in each, notes, bookmarks, settings
//!   reading-log.sqlite  one row per page read, for Tidepool to absorb
//!
//! Each file's schema is a list of migrations; PRAGMA user_version counts how
//! many have run. Add new ones to the end of the list, never edit old ones.

use crate::tz::Zone;
use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const LIBRARY_MIGRATIONS: &[&str] = &["
CREATE TABLE books (
  id                TEXT PRIMARY KEY,   -- KOReader partial MD5 of the file
  path              TEXT NOT NULL,
  title             TEXT NOT NULL,
  author            TEXT NOT NULL DEFAULT '',
  language          TEXT NOT NULL DEFAULT '',
  vertical          INTEGER NOT NULL DEFAULT 0,  -- guessed from the book
  vertical_override INTEGER,            -- NULL, or the reader's own choice
  cover             TEXT,               -- path of the cover image inside the EPUB
  spine_len         INTEGER NOT NULL DEFAULT 0,
  added_at          INTEGER NOT NULL,   -- unix ms
  last_opened_at    INTEGER,
  chapter           INTEGER NOT NULL DEFAULT 0,  -- 0-based spine index
  chapter_char      INTEGER,            -- characters before the page you are on, in that chapter
  before_char       INTEGER NOT NULL DEFAULT 0,  -- 1: that page has no text (an illustration) and comes just before chapter_char
  chapter_progress  REAL NOT NULL DEFAULT 0,     -- the same place as a fraction of the chapter
  progress          REAL NOT NULL DEFAULT 0      -- and of the book
);
CREATE TABLE notes (
  id           INTEGER PRIMARY KEY,
  book_id      TEXT NOT NULL REFERENCES books (id) ON DELETE CASCADE,
  kind         TEXT NOT NULL CHECK (kind IN ('note', 'bookmark')),
  chapter      INTEGER NOT NULL,
  chapter_char INTEGER NOT NULL,      -- where the page started, as in books.chapter_char
  before_char  INTEGER NOT NULL DEFAULT 0,  -- as in books.before_char
  progress     REAL NOT NULL,         -- fraction of the book, for showing
  excerpt      TEXT NOT NULL DEFAULT '',  -- the start of that page's text
  text         TEXT NOT NULL DEFAULT '',
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
CREATE INDEX notes_by_place ON notes (book_id, chapter, chapter_char);
CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL                 -- JSON
);
", "
ALTER TABLE books ADD COLUMN format TEXT NOT NULL DEFAULT 'epub';  -- epub, comic (CBZ/ZIP of pages) or pdf
ALTER TABLE books ADD COLUMN pages INTEGER NOT NULL DEFAULT 0;     -- page count, for comics and PDFs
ALTER TABLE books ADD COLUMN finished_at INTEGER;                  -- unix ms, when the last page was reached
CREATE TABLE notes_v2 (
  id           INTEGER PRIMARY KEY,
  book_id      TEXT NOT NULL REFERENCES books (id) ON DELETE CASCADE,
  kind         TEXT NOT NULL CHECK (kind IN ('note', 'bookmark', 'highlight')),
  chapter      INTEGER NOT NULL,
  chapter_char INTEGER NOT NULL,      -- where the page started; for a highlight, where it starts
  before_char  INTEGER NOT NULL DEFAULT 0,
  end_char     INTEGER,               -- where a highlight ends
  progress     REAL NOT NULL,
  excerpt      TEXT NOT NULL DEFAULT '',
  text         TEXT NOT NULL DEFAULT '',
  quote        TEXT NOT NULL DEFAULT '',  -- the highlighted text
  color        TEXT NOT NULL DEFAULT '',  -- a highlight's colour: yellow, green, blue or pink
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
INSERT INTO notes_v2 (id, book_id, kind, chapter, chapter_char, before_char, progress, excerpt, text, created_at, updated_at)
  SELECT id, book_id, kind, chapter, chapter_char, before_char, progress, excerpt, text, created_at, updated_at FROM notes;
DROP TABLE notes;
ALTER TABLE notes_v2 RENAME TO notes;
CREATE INDEX notes_by_place ON notes (book_id, chapter, chapter_char);
CREATE INDEX notes_by_time ON notes (created_at);
CREATE TABLE device_positions (     -- where other devices are in a book, as last heard from the sync server
  book_id    TEXT NOT NULL,
  device     TEXT NOT NULL,
  device_id  TEXT NOT NULL DEFAULT '',
  percentage REAL NOT NULL,
  progress   TEXT NOT NULL DEFAULT '',  -- KOReader xpointer
  updated_at INTEGER NOT NULL,          -- unix ms, from the server
  PRIMARY KEY (book_id, device)
);
CREATE TABLE ocr_pages (            -- text found on comic and scanned-PDF pages
  book_id    TEXT NOT NULL,
  page       INTEGER NOT NULL,
  engine     TEXT NOT NULL,
  data       TEXT NOT NULL,           -- JSON: { width, height, lines: [...] }
  created_at INTEGER NOT NULL,
  PRIMARY KEY (book_id, page)
);
", "
CREATE TABLE rec_events (           -- the catalog's For you picks, and what you did with them
  id     INTEGER PRIMARY KEY,
  at     INTEGER NOT NULL,          -- unix ms
  series TEXT NOT NULL,             -- the mokuro.moe series
  kind   TEXT NOT NULL CHECK (kind IN ('shown', 'opened', 'added', 'dismissed')),
  data   TEXT                       -- JSON; for 'shown': the slot, the score's parts, difficulty and target
);
CREATE INDEX rec_events_by_series ON rec_events (series, at);
", "
CREATE TABLE smart_volumes (        -- mokuro.moe volumes Smart downloads chose (smart.rs)
  series     TEXT NOT NULL,
  volume     TEXT NOT NULL,
  reason     TEXT NOT NULL,         -- next (a series you're reading) or pick (For you)
  state      TEXT NOT NULL CHECK (state IN ('fetched', 'cleared', 'removed')),
                                    -- fetched: Gromit's, here or on its way; cleared: finished, then removed
                                    -- to make room; removed: you removed it, so it isn't fetched again
  added_at   INTEGER NOT NULL,      -- unix ms
  changed_at INTEGER NOT NULL,
  PRIMARY KEY (series, volume)
);
"];

const LOG_MIGRATIONS: &[&str] = &["
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO meta (key, value) VALUES
  ('writer', 'Gromit Reader'),
  ('about', 'One row in pages_read per page shown in the reader. Times are unix milliseconds. chars counts the page text without furigana, punctuation, symbols or spaces, as GameSentenceMiner and Tidepool count.');
CREATE TABLE pages_read (
  id               INTEGER PRIMARY KEY,
  book_id          TEXT NOT NULL,      -- KOReader partial MD5, same as library.sqlite
  book_title       TEXT NOT NULL,
  book_author      TEXT NOT NULL,
  book_path        TEXT NOT NULL,
  language         TEXT NOT NULL,
  chapter          INTEGER NOT NULL,   -- 0-based spine index
  page             INTEGER NOT NULL,   -- 0-based page within the chapter
  pages_in_chapter INTEGER NOT NULL,
  chars            INTEGER NOT NULL,
  text             TEXT NOT NULL,
  started_at       INTEGER NOT NULL,
  ended_at         INTEGER NOT NULL,
  duration_ms      INTEGER NOT NULL
);
CREATE INDEX pages_read_by_book ON pages_read (book_id, ended_at);
CREATE INDEX pages_read_by_time ON pages_read (ended_at);
", "
ALTER TABLE pages_read ADD COLUMN words INTEGER NOT NULL DEFAULT 0;      -- words, for languages written with spaces
ALTER TABLE pages_read ADD COLUMN mode TEXT NOT NULL DEFAULT 'reader';  -- reader, vn or manga
"];

/// Databases made before migrations were counted (the first slice of the app)
/// have the tables but user_version 0. This brings them up to migration 1.
fn adopt_first_slice(conn: &Connection, table: &str, upgrade: &str) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        params![table],
        |r| r.get(0),
    )?;
    if version == 0 && exists {
        conn.execute_batch(&format!("BEGIN; {upgrade} PRAGMA user_version = 1; COMMIT;"))?;
    }
    Ok(())
}

const LIBRARY_FIRST_SLICE: &str = "
ALTER TABLE books ADD COLUMN vertical_override INTEGER;
ALTER TABLE books ADD COLUMN chapter_char INTEGER;
ALTER TABLE books ADD COLUMN before_char INTEGER NOT NULL DEFAULT 0;
CREATE TABLE notes (
  id           INTEGER PRIMARY KEY,
  book_id      TEXT NOT NULL REFERENCES books (id) ON DELETE CASCADE,
  kind         TEXT NOT NULL CHECK (kind IN ('note', 'bookmark')),
  chapter      INTEGER NOT NULL,
  chapter_char INTEGER NOT NULL,
  before_char  INTEGER NOT NULL DEFAULT 0,
  progress     REAL NOT NULL,
  excerpt      TEXT NOT NULL DEFAULT '',
  text         TEXT NOT NULL DEFAULT '',
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
CREATE INDEX notes_by_place ON notes (book_id, chapter, chapter_char);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

const LOG_FIRST_SLICE: &str = "
DELETE FROM meta WHERE key = 'schema_version';
UPDATE meta SET value = 'One row in pages_read per page shown in the reader. Times are unix milliseconds. chars counts the page text without furigana, punctuation, symbols or spaces, as GameSentenceMiner and Tidepool count.' WHERE key = 'about';
";

fn open_migrated(path: &Path, migrations: &[&str], first_slice: (&str, &str)) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
    adopt_first_slice(&conn, first_slice.0, first_slice.1)?;
    let done: usize = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    if done > migrations.len() {
        return Err(anyhow!(
            "{} was made by a newer Gromit Reader; update the app to open it",
            path.display()
        ));
    }
    for (i, sql) in migrations.iter().enumerate().skip(done) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(conn)
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Book {
    pub id: String,
    pub path: String,
    pub title: String,
    pub author: String,
    pub language: String,
    /// Vertical text: the reader's own choice, or else the guess.
    pub vertical: bool,
    pub cover: Option<String>,
    pub spine_len: i64,
    pub added_at: i64,
    pub last_opened_at: Option<i64>,
    pub chapter: i64,
    pub chapter_char: Option<i64>,
    pub before_char: bool,
    pub chapter_progress: f64,
    pub progress: f64,
    /// epub, comic or pdf.
    pub format: String,
    /// Page count, for comics and PDFs.
    pub pages: i64,
    pub finished_at: Option<i64>,
}

pub struct NewBook {
    pub id: String,
    pub path: String,
    pub title: String,
    pub author: String,
    pub language: String,
    pub vertical: bool,
    pub cover: Option<String>,
    pub spine_len: i64,
    pub format: String,
    pub pages: i64,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub chapter: i64,
    pub chapter_char: i64,
    pub before_char: bool,
    pub chapter_progress: f64,
    pub progress: f64,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PageRead {
    pub book_id: String,
    pub chapter: i64,
    pub page: i64,
    pub pages_in_chapter: i64,
    pub chars: i64,
    pub text: String,
    pub started_at: i64,
    pub ended_at: i64,
    #[serde(default)]
    pub words: i64,
    /// reader, vn or manga.
    #[serde(default = "reader_mode")]
    pub mode: String,
}

fn reader_mode() -> String {
    "reader".into()
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    pub book_id: String,
    pub kind: String,
    pub chapter: i64,
    pub chapter_char: i64,
    pub before_char: bool,
    pub end_char: Option<i64>,
    pub progress: f64,
    pub excerpt: String,
    pub text: String,
    pub quote: String,
    pub color: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct NewNote {
    pub book_id: String,
    pub kind: String,
    pub chapter: i64,
    pub chapter_char: i64,
    #[serde(default)]
    pub before_char: bool,
    #[serde(default)]
    pub end_char: Option<i64>,
    pub progress: f64,
    pub excerpt: String,
    pub text: String,
    #[serde(default)]
    pub quote: String,
    #[serde(default)]
    pub color: String,
}

/// A note with its book, for lists across the library (Highlights).
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryNote {
    #[serde(flatten)]
    pub note: Note,
    pub book_title: String,
    pub book_language: String,
    pub book_format: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DevicePosition {
    pub book_id: String,
    pub device: String,
    pub device_id: String,
    pub percentage: f64,
    pub progress: String,
    pub updated_at: i64,
}

/// Reading time and characters for one day and language.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayStat {
    /// Local date, YYYY-MM-DD.
    pub day: String,
    /// Primary language subtag: ja, en…
    pub language: String,
    pub seconds: i64,
    pub chars: i64,
    pub words: i64,
}

/// Reading totals for one book.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BookStat {
    pub book_id: String,
    pub title: String,
    pub language: String,
    pub seconds: i64,
    pub chars: i64,
    pub words: i64,
    pub first_at: i64,
    pub last_at: i64,
    /// Reading sessions: runs of pages with gaps of five minutes or less.
    pub sessions: i64,
}

/// Seconds read in a weekday and part of the day, for Matcha's insights.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TimeBucket {
    /// 0 is Monday.
    pub weekday: i64,
    /// 0 morning (5–12), 1 afternoon (12–17), 2 evening (17–22), 3 night.
    pub part: i64,
    pub seconds: i64,
}

/// Something the catalog's For you row showed, or something you did with a pick.
#[derive(Clone, Debug)]
pub struct RecEvent {
    pub at: i64,
    pub series: String,
    /// shown, opened, added or dismissed.
    pub kind: String,
    pub data: Option<String>,
}

/// A mokuro.moe volume Smart downloads chose (smart.rs).
#[derive(Clone, Debug)]
pub struct SmartVolume {
    pub series: String,
    pub volume: String,
    /// next or pick.
    pub reason: String,
    /// fetched, cleared or removed.
    pub state: String,
    pub changed_at: i64,
}

/// The reading-time rule shared by every statistic: pages shown for under 2 s
/// were flicked past, and stays over 5 min are capped (the reader was away).
const PAGE_SECONDS: &str = "(CASE WHEN duration_ms >= 2000 THEN MIN(duration_ms, 300000) ELSE 0 END) / 1000.0";

pub struct Db {
    library: Mutex<Connection>,
    log: Mutex<Connection>,
    pub log_path: PathBuf,
}

const BOOK_COLUMNS: &str = "id, path, title, author, language, COALESCE(vertical_override, vertical), cover, \
                            spine_len, added_at, last_opened_at, chapter, chapter_char, before_char, chapter_progress, progress, \
                            format, pages, finished_at";

fn book_from_row(row: &Row<'_>) -> rusqlite::Result<Book> {
    Ok(Book {
        id: row.get(0)?,
        path: row.get(1)?,
        title: row.get(2)?,
        author: row.get(3)?,
        language: row.get(4)?,
        vertical: row.get::<_, i64>(5)? != 0,
        cover: row.get(6)?,
        spine_len: row.get(7)?,
        added_at: row.get(8)?,
        last_opened_at: row.get(9)?,
        chapter: row.get(10)?,
        chapter_char: row.get(11)?,
        before_char: row.get::<_, i64>(12)? != 0,
        chapter_progress: row.get(13)?,
        progress: row.get(14)?,
        format: row.get(15)?,
        pages: row.get(16)?,
        finished_at: row.get(17)?,
    })
}

const NOTE_COLUMNS: &str =
    "id, book_id, kind, chapter, chapter_char, before_char, end_char, progress, excerpt, text, quote, color, created_at, updated_at";

fn note_from_row(row: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        book_id: row.get(1)?,
        kind: row.get(2)?,
        chapter: row.get(3)?,
        chapter_char: row.get(4)?,
        before_char: row.get::<_, i64>(5)? != 0,
        end_char: row.get(6)?,
        progress: row.get(7)?,
        excerpt: row.get(8)?,
        text: row.get(9)?,
        quote: row.get(10)?,
        color: row.get(11)?,
        created_at: row.get(12)?,
        updated_at: row.get(13)?,
    })
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let library = open_migrated(&dir.join("library.sqlite"), LIBRARY_MIGRATIONS, ("books", LIBRARY_FIRST_SLICE))?;
        let log_path = dir.join("reading-log.sqlite");
        let log = open_migrated(&log_path, LOG_MIGRATIONS, ("pages_read", LOG_FIRST_SLICE))?;
        Ok(Self {
            library: Mutex::new(library),
            log: Mutex::new(log),
            log_path,
        })
    }

    fn library(&self) -> Result<MutexGuard<'_, Connection>> {
        self.library.lock().map_err(|_| anyhow!("the library database is unavailable"))
    }

    pub fn upsert_book(&self, b: &NewBook) -> Result<Book> {
        self.library()?.execute(
            "INSERT INTO books (id, path, title, author, language, vertical, cover, spine_len, added_at, format, pages)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET
               path = excluded.path, title = excluded.title, author = excluded.author,
               language = excluded.language, vertical = excluded.vertical,
               cover = excluded.cover, spine_len = excluded.spine_len, format = excluded.format,
               pages = MAX(pages, excluded.pages)",
            params![
                b.id,
                b.path,
                b.title,
                b.author,
                b.language,
                b.vertical as i64,
                b.cover,
                b.spine_len,
                now_ms(),
                b.format,
                b.pages
            ],
        )?;
        self.book(&b.id)?
            .ok_or_else(|| anyhow!("the book was not saved"))
    }

    pub fn book(&self, id: &str) -> Result<Option<Book>> {
        let conn = self.library()?;
        let sql = format!("SELECT {BOOK_COLUMNS} FROM books WHERE id = ?1");
        Ok(conn.query_row(&sql, params![id], book_from_row).optional()?)
    }

    pub fn books(&self) -> Result<Vec<Book>> {
        let conn = self.library()?;
        let sql = format!(
            "SELECT {BOOK_COLUMNS} FROM books
             ORDER BY last_opened_at IS NULL, last_opened_at DESC, added_at DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let books = stmt
            .query_map([], book_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(books)
    }

    pub fn touch(&self, id: &str) -> Result<()> {
        self.library()?.execute(
            "UPDATE books SET last_opened_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    pub fn save_position(&self, id: &str, p: &Position) -> Result<()> {
        self.library()?.execute(
            "UPDATE books SET chapter = ?2, chapter_char = ?3, before_char = ?4, chapter_progress = ?5, progress = ?6
             WHERE id = ?1",
            params![id, p.chapter, p.chapter_char, p.before_char as i64, p.chapter_progress, p.progress],
        )?;
        Ok(())
    }

    pub fn set_vertical(&self, id: &str, vertical: bool) -> Result<()> {
        self.library()?.execute(
            "UPDATE books SET vertical_override = ?2 WHERE id = ?1",
            params![id, vertical as i64],
        )?;
        Ok(())
    }

    pub fn notes(&self, book_id: &str) -> Result<Vec<Note>> {
        let conn = self.library()?;
        let sql = format!(
            "SELECT {NOTE_COLUMNS} FROM notes WHERE book_id = ?1 ORDER BY chapter, chapter_char, created_at"
        );
        let mut stmt = conn.prepare(&sql)?;
        let notes = stmt
            .query_map(params![book_id], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(notes)
    }

    fn note(conn: &Connection, id: i64) -> Result<Note> {
        let sql = format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id = ?1");
        conn.query_row(&sql, params![id], note_from_row)
            .optional()?
            .ok_or_else(|| anyhow!("that note no longer exists"))
    }

    pub fn add_note(&self, n: &NewNote) -> Result<Note> {
        if !matches!(n.kind.as_str(), "note" | "bookmark" | "highlight") {
            return Err(anyhow!("unknown kind of note: {}", n.kind));
        }
        if n.kind == "highlight" && !matches!(n.color.as_str(), "yellow" | "green" | "blue" | "pink") {
            return Err(anyhow!("unknown highlight colour: {}", n.color));
        }
        let conn = self.library()?;
        let now = now_ms();
        conn.execute(
            "INSERT INTO notes (book_id, kind, chapter, chapter_char, before_char, end_char, progress, excerpt, text,
                                quote, color, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
            params![
                n.book_id,
                n.kind,
                n.chapter,
                n.chapter_char,
                n.before_char as i64,
                n.end_char,
                n.progress,
                n.excerpt,
                n.text,
                n.quote,
                n.color,
                now
            ],
        )?;
        Self::note(&conn, conn.last_insert_rowid())
    }

    pub fn update_note(&self, id: i64, text: &str) -> Result<Note> {
        let conn = self.library()?;
        conn.execute(
            "UPDATE notes SET text = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, text, now_ms()],
        )?;
        Self::note(&conn, id)
    }

    /// Changes a highlight's colour.
    pub fn recolor_note(&self, id: i64, color: &str) -> Result<Note> {
        if !matches!(color, "yellow" | "green" | "blue" | "pink") {
            return Err(anyhow!("unknown highlight colour: {color}"));
        }
        let conn = self.library()?;
        conn.execute(
            "UPDATE notes SET color = ?2, updated_at = ?3 WHERE id = ?1 AND kind = 'highlight'",
            params![id, color, now_ms()],
        )?;
        Self::note(&conn, id)
    }

    /// Notes of the given kinds across the library, newest first.
    pub fn library_notes(&self, kinds: &[&str]) -> Result<Vec<LibraryNote>> {
        let conn = self.library()?;
        let columns = NOTE_COLUMNS
            .split(", ")
            .map(|c| format!("n.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let marks = kinds.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT {columns}, b.title, b.language, b.format FROM notes n JOIN books b ON b.id = n.book_id
             WHERE n.kind IN ({marks}) ORDER BY n.created_at DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(kinds.iter()), |row| {
                Ok(LibraryNote {
                    note: note_from_row(row)?,
                    book_title: row.get(14)?,
                    book_language: row.get(15)?,
                    book_format: row.get(16)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn set_pages(&self, id: &str, pages: i64) -> Result<()> {
        self.library()?
            .execute("UPDATE books SET pages = ?2 WHERE id = ?1", params![id, pages])?;
        Ok(())
    }

    /// Marks a book finished (now) or not; marking it finished again keeps the first date.
    pub fn set_finished(&self, id: &str, finished: bool) -> Result<()> {
        let conn = self.library()?;
        if finished {
            conn.execute(
                "UPDATE books SET finished_at = COALESCE(finished_at, ?2) WHERE id = ?1",
                params![id, now_ms()],
            )?;
        } else {
            conn.execute("UPDATE books SET finished_at = NULL WHERE id = ?1", params![id])?;
        }
        Ok(())
    }

    pub fn remove_book(&self, id: &str) -> Result<()> {
        let conn = self.library()?;
        conn.execute("DELETE FROM notes WHERE book_id = ?1", params![id])?;
        conn.execute("DELETE FROM device_positions WHERE book_id = ?1", params![id])?;
        conn.execute("DELETE FROM ocr_pages WHERE book_id = ?1", params![id])?;
        conn.execute("DELETE FROM books WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn save_device_position(&self, p: &DevicePosition) -> Result<()> {
        self.library()?.execute(
            "INSERT INTO device_positions (book_id, device, device_id, percentage, progress, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(book_id, device) DO UPDATE SET device_id = excluded.device_id,
               percentage = excluded.percentage, progress = excluded.progress, updated_at = excluded.updated_at
             WHERE excluded.updated_at >= device_positions.updated_at",
            params![p.book_id, p.device, p.device_id, p.percentage, p.progress, p.updated_at],
        )?;
        Ok(())
    }

    pub fn device_positions(&self) -> Result<Vec<DevicePosition>> {
        let conn = self.library()?;
        let mut stmt = conn.prepare(
            "SELECT book_id, device, device_id, percentage, progress, updated_at FROM device_positions
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DevicePosition {
                    book_id: r.get(0)?,
                    device: r.get(1)?,
                    device_id: r.get(2)?,
                    percentage: r.get(3)?,
                    progress: r.get(4)?,
                    updated_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn ocr_page(&self, book_id: &str, page: i64) -> Result<Option<String>> {
        Ok(self
            .library()?
            .query_row(
                "SELECT data FROM ocr_pages WHERE book_id = ?1 AND page = ?2",
                params![book_id, page],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn save_ocr_page(&self, book_id: &str, page: i64, engine: &str, data: &str) -> Result<()> {
        self.library()?.execute(
            "INSERT OR REPLACE INTO ocr_pages (book_id, page, engine, data, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![book_id, page, engine, data, now_ms()],
        )?;
        Ok(())
    }

    pub fn ocr_page_count(&self, book_id: &str) -> Result<i64> {
        Ok(self.library()?.query_row(
            "SELECT COUNT(*) FROM ocr_pages WHERE book_id = ?1",
            params![book_id],
            |r| r.get(0),
        )?)
    }

    fn log(&self) -> Result<MutexGuard<'_, Connection>> {
        self.log.lock().map_err(|_| anyhow!("the reading log is unavailable"))
    }

    /// Reading per local day and language.
    pub fn daily_stats(&self, zone: &Zone) -> Result<Vec<DayStat>> {
        let conn = self.log()?;
        let local = zone.sql_local_seconds("started_at");
        let sql = format!(
            "SELECT date({local}, 'unixepoch') AS day,
                    lower(substr(language, 1, instr(language || '-', '-') - 1)) AS lang,
                    CAST(SUM({PAGE_SECONDS}) AS INTEGER), SUM(chars), SUM(words)
             FROM pages_read GROUP BY day, lang ORDER BY day"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DayStat {
                    day: r.get(0)?,
                    language: r.get(1)?,
                    seconds: r.get(2)?,
                    chars: r.get(3)?,
                    words: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Reading totals per book, most recently read first.
    pub fn book_stats(&self) -> Result<Vec<BookStat>> {
        let conn = self.log()?;
        let sql = format!(
            "SELECT book_id, MAX(book_title), lower(substr(MAX(language), 1, instr(MAX(language) || '-', '-') - 1)),
                    CAST(SUM({PAGE_SECONDS}) AS INTEGER), SUM(chars), SUM(words), MIN(started_at), MAX(ended_at),
                    SUM(new_session)
             FROM (SELECT *, CASE WHEN started_at - LAG(ended_at) OVER (PARTITION BY book_id ORDER BY started_at)
                                       <= 300000 THEN 0 ELSE 1 END AS new_session
                   FROM pages_read)
             GROUP BY book_id ORDER BY MAX(ended_at) DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(BookStat {
                    book_id: r.get(0)?,
                    title: r.get(1)?,
                    language: r.get(2)?,
                    seconds: r.get(3)?,
                    chars: r.get(4)?,
                    words: r.get(5)?,
                    first_at: r.get(6)?,
                    last_at: r.get(7)?,
                    sessions: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Seconds read per book and local day: (book_id, YYYY-MM-DD, weekday with 0 Monday, seconds).
    pub fn book_days(&self, zone: &Zone) -> Result<Vec<(String, String, i64, i64)>> {
        let conn = self.log()?;
        let local = zone.sql_local_seconds("started_at");
        let sql = format!(
            "SELECT book_id, date({local}, 'unixepoch') AS day,
                    (CAST(strftime('%w', {local}, 'unixepoch') AS INTEGER) + 6) % 7,
                    CAST(SUM({PAGE_SECONDS}) AS INTEGER)
             FROM pages_read GROUP BY book_id, day ORDER BY day"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn set_title(&self, id: &str, title: &str) -> Result<()> {
        self.library()?
            .execute("UPDATE books SET title = ?2 WHERE id = ?1", params![id, title])?;
        Ok(())
    }

    pub fn set_cover(&self, id: &str, cover: &str) -> Result<()> {
        self.library()?
            .execute("UPDATE books SET cover = ?2 WHERE id = ?1", params![id, cover])?;
        Ok(())
    }

    /// Seconds read per weekday and part of the day, in local time.
    /// The parts are Matcha's (ReadingStatsStore::timeOfDay): 0 morning 6–12, 1 afternoon 12–18,
    /// 2 evening 18–24, 3 night 0–6.
    pub fn time_buckets(&self, zone: &Zone) -> Result<Vec<TimeBucket>> {
        let conn = self.log()?;
        let local = zone.sql_local_seconds("started_at");
        let sql = format!(
            "SELECT (CAST(strftime('%w', t, 'unixepoch') AS INTEGER) + 6) % 7 AS weekday,
                    CASE WHEN CAST(strftime('%H', t, 'unixepoch') AS INTEGER) BETWEEN 6 AND 11 THEN 0
                         WHEN CAST(strftime('%H', t, 'unixepoch') AS INTEGER) BETWEEN 12 AND 17 THEN 1
                         WHEN CAST(strftime('%H', t, 'unixepoch') AS INTEGER) >= 18 THEN 2
                         ELSE 3 END AS part,
                    CAST(SUM(s) AS INTEGER)
             FROM (SELECT {local} AS t, {PAGE_SECONDS} AS s FROM pages_read)
             GROUP BY weekday, part"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(TimeBucket {
                    weekday: r.get(0)?,
                    part: r.get(1)?,
                    seconds: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn delete_note(&self, id: i64) -> Result<()> {
        self.library()?
            .execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Map<String, Value>> {
        let conn = self.library()?;
        let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut settings = Map::new();
        for row in rows {
            let (key, value) = row?;
            // A value that no longer parses is dropped, so its default applies.
            if let Ok(value) = serde_json::from_str(&value) {
                settings.insert(key, value);
            }
        }
        Ok(settings)
    }

    pub fn setting(&self, key: &str) -> Result<Option<Value>> {
        let conn = self.library()?;
        let text: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
            .optional()?;
        Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> Result<()> {
        self.library()?.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value.to_string()],
        )?;
        Ok(())
    }

    /// Reading speed from the log: this book's if there is enough of it, else
    /// across all books. Pages shown for under 2 s (flicking past) are left
    /// out, and long stays are capped at 5 min (the reader was away).
    pub fn chars_per_hour(&self, book_id: &str) -> Result<Option<f64>> {
        const ENOUGH_MS: f64 = 10.0 * 60.0 * 1000.0;
        let conn = self.log.lock().map_err(|_| anyhow!("the reading log is unavailable"))?;
        let speed = |filter: &str, args: &[&dyn rusqlite::ToSql]| -> Result<Option<f64>> {
            let sql = format!(
                "SELECT COALESCE(SUM(chars), 0), COALESCE(SUM(MIN(duration_ms, 300000)), 0)
                 FROM pages_read WHERE duration_ms >= 2000 {filter}"
            );
            let (chars, ms): (f64, f64) = conn.query_row(&sql, args, |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok((ms >= ENOUGH_MS && chars > 0.0).then(|| chars / (ms / 3_600_000.0)))
        };
        Ok(match speed("AND book_id = ?1", &[&book_id])? {
            Some(s) => Some(s),
            None => speed("", &[])?,
        })
    }

    /// Every For you event, oldest first.
    pub fn rec_events(&self) -> Result<Vec<RecEvent>> {
        let conn = self.library()?;
        let mut stmt = conn.prepare("SELECT at, series, kind, data FROM rec_events ORDER BY at, id")?;
        let rows = stmt
            .query_map([], |r| Ok(RecEvent { at: r.get(0)?, series: r.get(1)?, kind: r.get(2)?, data: r.get(3)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_rec_event(&self, series: &str, kind: &str, data: Option<&str>) -> Result<()> {
        self.library()?.execute(
            "INSERT INTO rec_events (at, series, kind, data) VALUES (?1, ?2, ?3, ?4)",
            params![now_ms(), series, kind, data],
        )?;
        Ok(())
    }

    /// Forgets everything the suggestions learned (and the titles dismissed).
    pub fn clear_rec_events(&self) -> Result<()> {
        self.library()?.execute("DELETE FROM rec_events", [])?;
        Ok(())
    }

    /// The volumes Smart downloads chose, cleared, or saw you remove.
    pub fn smart_volumes(&self) -> Result<Vec<SmartVolume>> {
        let conn = self.library()?;
        let mut stmt = conn.prepare("SELECT series, volume, reason, state, changed_at FROM smart_volumes ORDER BY added_at")?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SmartVolume { series: r.get(0)?, volume: r.get(1)?, reason: r.get(2)?, state: r.get(3)?, changed_at: r.get(4)? })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Notes a volume as Smart downloads' (fetched), cleared once finished, or removed by you.
    pub fn set_smart_volume(&self, series: &str, volume: &str, reason: &str, state: &str) -> Result<()> {
        let now = now_ms();
        self.library()?.execute(
            "INSERT INTO smart_volumes (series, volume, reason, state, added_at, changed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)
             ON CONFLICT (series, volume) DO UPDATE SET reason = excluded.reason, state = excluded.state, changed_at = excluded.changed_at",
            params![series, volume, reason, state, now],
        )?;
        Ok(())
    }

    /// Makes a volume yours: Smart downloads forgets it.
    pub fn forget_smart_volume(&self, series: &str, volume: &str) -> Result<()> {
        self.library()?
            .execute("DELETE FROM smart_volumes WHERE series = ?1 AND volume = ?2", params![series, volume])?;
        Ok(())
    }

    /// The file each book in the reading log was read from, and when last, so
    /// reading still counts towards its series once the book has left the library.
    pub fn read_paths(&self) -> Result<Vec<(String, String, i64)>> {
        let conn = self.log()?;
        let mut stmt = conn.prepare("SELECT book_id, MAX(book_path), MAX(ended_at) FROM pages_read GROUP BY book_id")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Pages read in any of these books since a moment (unix ms).
    pub fn pages_since(&self, book_ids: &[String], since: i64) -> Result<i64> {
        if book_ids.is_empty() {
            return Ok(0);
        }
        let conn = self.log()?;
        let marks = vec!["?"; book_ids.len()].join(", ");
        let sql = format!("SELECT COUNT(*) FROM pages_read WHERE started_at > ?1 AND book_id IN ({marks})");
        let mut values: Vec<&dyn rusqlite::ToSql> = vec![&since];
        values.extend(book_ids.iter().map(|id| id as &dyn rusqlite::ToSql));
        Ok(conn.query_row(&sql, values.as_slice(), |r| r.get(0))?)
    }

    pub fn log_page(&self, page: &PageRead) -> Result<()> {
        let book = self
            .book(&page.book_id)?
            .ok_or_else(|| anyhow!("unknown book {}", page.book_id))?;
        let conn = self.log.lock().map_err(|_| anyhow!("the reading log is unavailable"))?;
        conn.execute(
            "INSERT INTO pages_read (book_id, book_title, book_author, book_path, language, chapter, page,
                                     pages_in_chapter, chars, text, started_at, ended_at, duration_ms, words, mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                book.id,
                book.title,
                book.author,
                book.path,
                book.language,
                page.chapter,
                page.page,
                page.pages_in_chapter,
                page.chars,
                page.text,
                page.started_at,
                page.ended_at,
                (page.ended_at - page.started_at).max(0),
                page.words,
                page.mode
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gromit-db-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn sample_book(db: &Db) -> Book {
        db.upsert_book(&NewBook {
            id: "abc".into(),
            path: "/books/猫.epub".into(),
            title: "吾輩は猫である".into(),
            author: "夏目漱石".into(),
            language: "ja".into(),
            vertical: true,
            cover: None,
            spine_len: 3,
            format: "epub".into(),
            pages: 0,
        })
        .unwrap()
    }

    #[test]
    fn migrates_once_and_reopens() {
        let dir = temp_dir("migrate");
        {
            let db = Db::open(&dir).unwrap();
            sample_book(&db);
        }
        let db = Db::open(&dir).unwrap();
        assert_eq!(db.books().unwrap().len(), 1);
        let version: i64 = db
            .library()
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version as usize, LIBRARY_MIGRATIONS.len());
        drop(db); // Windows won't delete a database that's still open
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A library and log made by the first slice, before migrations were counted.
    #[test]
    fn adopts_first_slice_databases() {
        let dir = temp_dir("first-slice");
        std::fs::create_dir_all(&dir).unwrap();
        let old = Connection::open(dir.join("library.sqlite")).unwrap();
        old.execute_batch(
            "CREATE TABLE books (id TEXT PRIMARY KEY, path TEXT NOT NULL, title TEXT NOT NULL,
               author TEXT NOT NULL DEFAULT '', language TEXT NOT NULL DEFAULT '', vertical INTEGER NOT NULL DEFAULT 0,
               cover TEXT, spine_len INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_opened_at INTEGER,
               chapter INTEGER NOT NULL DEFAULT 0, chapter_progress REAL NOT NULL DEFAULT 0, progress REAL NOT NULL DEFAULT 0);
             INSERT INTO books (id, path, title, added_at, vertical, chapter) VALUES ('old', '/b.epub', '坊っちゃん', 1, 1, 3);",
        )
        .unwrap();
        drop(old);
        let log = Connection::open(dir.join("reading-log.sqlite")).unwrap();
        log.execute_batch(
            "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES ('schema_version', '1'), ('writer', 'Gromit Reader'), ('about', 'old');
             CREATE TABLE pages_read (id INTEGER PRIMARY KEY, book_id TEXT NOT NULL, book_title TEXT NOT NULL,
               book_author TEXT NOT NULL, book_path TEXT NOT NULL, language TEXT NOT NULL, chapter INTEGER NOT NULL,
               page INTEGER NOT NULL, pages_in_chapter INTEGER NOT NULL, chars INTEGER NOT NULL, text TEXT NOT NULL,
               started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL, duration_ms INTEGER NOT NULL);",
        )
        .unwrap();
        drop(log);

        let db = Db::open(&dir).unwrap();
        let book = db.book("old").unwrap().unwrap();
        assert_eq!((book.title.as_str(), book.chapter, book.chapter_char, book.vertical), ("坊っちゃん", 3, None, true));
        db.set_setting("reader.fontSize", &serde_json::json!(20)).unwrap();
        db.add_note(&NewNote {
            book_id: "old".into(),
            kind: "note".into(),
            chapter: 3,
            chapter_char: 0,
            before_char: false,
            end_char: None,
            quote: String::new(),
            color: String::new(),
            progress: 0.1,
            excerpt: String::new(),
            text: "still works".into(),
        })
        .unwrap();
        drop(db);
        // And it opens again as an ordinary migrated database.
        let db = Db::open(&dir).unwrap();
        assert_eq!(db.notes("old").unwrap().len(), 1);
        drop(db); // Windows won't delete a database that's still open
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn highlights_and_statistics() {
        let dir = temp_dir("stats");
        let db = Db::open(&dir).unwrap();
        let book = sample_book(&db);
        let hl = db
            .add_note(&NewNote {
                book_id: book.id.clone(),
                kind: "highlight".into(),
                chapter: 1,
                chapter_char: 10,
                before_char: false,
                end_char: Some(18),
                progress: 0.2,
                excerpt: String::new(),
                text: String::new(),
                quote: "名前はまだ無い".into(),
                color: "yellow".into(),
            })
            .unwrap();
        assert_eq!((hl.end_char, hl.quote.as_str(), hl.color.as_str()), (Some(18), "名前はまだ無い", "yellow"));
        assert_eq!(db.recolor_note(hl.id, "blue").unwrap().color, "blue");
        assert!(db.recolor_note(hl.id, "purple").is_err());
        let all = db.library_notes(&["highlight"]).unwrap();
        assert_eq!((all.len(), all[0].book_title.as_str()), (1, "吾輩は猫である"));

        // Two days of reading in UTC+9: 23:30 and 00:30 local fall on different days.
        let at = |iso_utc_ms: i64, secs: i64, chars: i64| PageRead {
            book_id: book.id.clone(),
            chapter: 0,
            page: 0,
            pages_in_chapter: 1,
            chars,
            text: String::new(),
            started_at: iso_utc_ms,
            ended_at: iso_utc_ms + secs * 1000,
            words: 0,
            mode: "reader".into(),
        };
        // 2026-11-06 14:30 UTC = 23:30 JST; 15:30 UTC = 00:30 JST on the 7th.
        let base = 1_793_975_400_000;
        db.log_page(&at(base, 120, 400)).unwrap();
        db.log_page(&at(base + 3_600_000, 400, 900)).unwrap(); // capped at 300 s
        db.log_page(&at(base + 3_700_000, 1, 50)).unwrap(); // flicked past: no time
        let days = db.daily_stats(&Zone::fixed(9 * 60)).unwrap();
        assert_eq!(
            days.iter().map(|d| (d.day.as_str(), d.seconds, d.chars)).collect::<Vec<_>>(),
            [("2026-11-06", 120, 400), ("2026-11-07", 300, 950)]
        );
        assert_eq!(days[0].language, "ja");
        let books = db.book_stats().unwrap();
        // Two sessions: the hour-long gap starts a new one.
        assert_eq!((books[0].seconds, books[0].chars, books[0].sessions), (420, 1350, 2));
        let buckets = db.time_buckets(&Zone::fixed(9 * 60)).unwrap();
        assert_eq!(buckets.iter().map(|b| b.seconds).sum::<i64>(), 420);
        // Matcha's parts: 23:30 is evening, 00:30 is night.
        let mut parts = buckets.iter().map(|b| (b.part, b.seconds)).collect::<Vec<_>>();
        parts.sort();
        assert_eq!(parts, [(2, 120), (3, 300)]);
        drop(db); // Windows won't delete a database that's still open
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn positions_layout_notes_and_settings() {
        let dir = temp_dir("roundtrip");
        let db = Db::open(&dir).unwrap();
        let book = sample_book(&db);
        assert!(book.vertical);
        assert_eq!(book.chapter_char, None);

        db.save_position(
            &book.id,
            &Position { chapter: 2, chapter_char: 1234, before_char: true, chapter_progress: 0.5, progress: 0.8 },
        )
        .unwrap();
        db.set_vertical(&book.id, false).unwrap();
        let book = db.book(&book.id).unwrap().unwrap();
        assert_eq!((book.chapter, book.chapter_char, book.before_char, book.vertical), (2, Some(1234), true, false));

        // Re-importing keeps the reader's layout choice and place.
        sample_book(&db);
        let book = db.book(&book.id).unwrap().unwrap();
        assert_eq!((book.chapter_char, book.vertical), (Some(1234), false));

        let note = db
            .add_note(&NewNote {
                book_id: book.id.clone(),
                kind: "note".into(),
                chapter: 1,
                chapter_char: 40,
                before_char: false,
                end_char: None,
                quote: String::new(),
                color: String::new(),
                progress: 0.3,
                excerpt: "名前はまだ無い".into(),
                text: "吾輩 is a pompous I".into(),
            })
            .unwrap();
        db.add_note(&NewNote {
            book_id: book.id.clone(),
            kind: "bookmark".into(),
            chapter: 0,
            chapter_char: 0,
            before_char: false,
            end_char: None,
            quote: String::new(),
            color: String::new(),
            progress: 0.0,
            excerpt: String::new(),
            text: String::new(),
        })
        .unwrap();
        let notes = db.notes(&book.id).unwrap();
        assert_eq!(notes.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>(), ["bookmark", "note"]);
        assert_eq!(db.update_note(note.id, "edited").unwrap().text, "edited");
        db.delete_note(note.id).unwrap();
        assert_eq!(db.notes(&book.id).unwrap().len(), 1);
        assert!(db
            .add_note(&NewNote {
                book_id: book.id.clone(),
                kind: "highlight".into(),
                chapter: 0,
                chapter_char: 0,
                before_char: false,
                end_char: None,
                quote: String::new(),
                color: String::new(),
                progress: 0.0,
                excerpt: String::new(),
                text: String::new(),
            })
            .is_err());

        assert_eq!(db.setting("reader.fontSize").unwrap(), None);
        db.set_setting("reader.fontSize", &serde_json::json!(24)).unwrap();
        assert_eq!(db.chars_per_hour(&book.id).unwrap(), None);
        for i in 0..12 {
            db.log_page(&PageRead {
                book_id: book.id.clone(),
                chapter: 0,
                page: i,
                pages_in_chapter: 12,
                chars: 500,
                text: String::new(),
                started_at: i * 60_000,
                ended_at: i * 60_000 + 60_000,
                words: 0,
                mode: "reader".into(),
            })
            .unwrap();
        }
        // 6000 characters in 12 minutes.
        assert_eq!(db.chars_per_hour(&book.id).unwrap(), Some(30_000.0));
        db.set_setting("reader.fontSize", &serde_json::json!(26)).unwrap();
        assert_eq!(db.settings().unwrap().get("reader.fontSize"), Some(&serde_json::json!(26)));
        drop(db); // Windows won't delete a database that's still open
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! Gromit Reader's two SQLite files, both in %APPDATA%\Gromit Reader:
//!   library.sqlite      books and where you are in each
//!   reading-log.sqlite  one row per page read, for Tidepool to absorb

use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const LIBRARY_SCHEMA: &str = "
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS books (
  id               TEXT PRIMARY KEY,   -- KOReader partial MD5 of the file
  path             TEXT NOT NULL,
  title            TEXT NOT NULL,
  author           TEXT NOT NULL DEFAULT '',
  language         TEXT NOT NULL DEFAULT '',
  vertical         INTEGER NOT NULL DEFAULT 0,
  cover            TEXT,               -- path of the cover image inside the EPUB
  spine_len        INTEGER NOT NULL DEFAULT 0,
  added_at         INTEGER NOT NULL,   -- unix ms
  last_opened_at   INTEGER,
  chapter          INTEGER NOT NULL DEFAULT 0,
  chapter_progress REAL NOT NULL DEFAULT 0,
  progress         REAL NOT NULL DEFAULT 0
);
";

const LOG_SCHEMA: &str = "
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT OR IGNORE INTO meta (key, value) VALUES
  ('schema_version', '1'),
  ('writer', 'Gromit Reader'),
  ('about', 'One row in pages_read per page shown in the reader. Times are unix milliseconds. chars counts the page text without furigana or whitespace.');
CREATE TABLE IF NOT EXISTS pages_read (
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
CREATE INDEX IF NOT EXISTS pages_read_by_book ON pages_read (book_id, ended_at);
CREATE INDEX IF NOT EXISTS pages_read_by_time ON pages_read (ended_at);
";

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
    pub vertical: bool,
    pub cover: Option<String>,
    pub spine_len: i64,
    pub added_at: i64,
    pub last_opened_at: Option<i64>,
    pub chapter: i64,
    pub chapter_progress: f64,
    pub progress: f64,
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
}

pub struct Db {
    library: Mutex<Connection>,
    log: Mutex<Connection>,
    pub log_path: PathBuf,
}

const BOOK_COLUMNS: &str = "id, path, title, author, language, vertical, cover, spine_len, added_at, \
                            last_opened_at, chapter, chapter_progress, progress";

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
        chapter_progress: row.get(11)?,
        progress: row.get(12)?,
    })
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let library = Connection::open(dir.join("library.sqlite"))?;
        library.execute_batch(LIBRARY_SCHEMA)?;
        let log_path = dir.join("reading-log.sqlite");
        let log = Connection::open(&log_path)?;
        log.execute_batch(LOG_SCHEMA)?;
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
            "INSERT INTO books (id, path, title, author, language, vertical, cover, spine_len, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
               path = excluded.path, title = excluded.title, author = excluded.author,
               language = excluded.language, vertical = excluded.vertical,
               cover = excluded.cover, spine_len = excluded.spine_len",
            params![
                b.id,
                b.path,
                b.title,
                b.author,
                b.language,
                b.vertical as i64,
                b.cover,
                b.spine_len,
                now_ms()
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

    pub fn save_position(&self, id: &str, chapter: i64, chapter_progress: f64, progress: f64) -> Result<()> {
        self.library()?.execute(
            "UPDATE books SET chapter = ?2, chapter_progress = ?3, progress = ?4 WHERE id = ?1",
            params![id, chapter, chapter_progress, progress],
        )?;
        Ok(())
    }

    pub fn log_page(&self, page: &PageRead) -> Result<()> {
        let book = self
            .book(&page.book_id)?
            .ok_or_else(|| anyhow!("unknown book {}", page.book_id))?;
        let conn = self.log.lock().map_err(|_| anyhow!("the reading log is unavailable"))?;
        conn.execute(
            "INSERT INTO pages_read (book_id, book_title, book_author, book_path, language, chapter, page,
                                     pages_in_chapter, chars, text, started_at, ended_at, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                (page.ended_at - page.started_at).max(0)
            ],
        )?;
        Ok(())
    }
}

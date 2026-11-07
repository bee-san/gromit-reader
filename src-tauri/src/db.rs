//! Gromit Reader's two SQLite files, both in %APPDATA%\Gromit Reader:
//!   library.sqlite      books, where you are in each, notes, bookmarks, settings
//!   reading-log.sqlite  one row per page read, for Tidepool to absorb
//!
//! Each file's schema is a list of migrations; PRAGMA user_version counts how
//! many have run. Add new ones to the end of the list, never edit old ones.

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
    pub progress: f64,
    pub excerpt: String,
    pub text: String,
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
    pub progress: f64,
    pub excerpt: String,
    pub text: String,
}

pub struct Db {
    library: Mutex<Connection>,
    log: Mutex<Connection>,
    pub log_path: PathBuf,
}

const BOOK_COLUMNS: &str = "id, path, title, author, language, COALESCE(vertical_override, vertical), cover, \
                            spine_len, added_at, last_opened_at, chapter, chapter_char, before_char, chapter_progress, progress";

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
    })
}

const NOTE_COLUMNS: &str =
    "id, book_id, kind, chapter, chapter_char, before_char, progress, excerpt, text, created_at, updated_at";

fn note_from_row(row: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        book_id: row.get(1)?,
        kind: row.get(2)?,
        chapter: row.get(3)?,
        chapter_char: row.get(4)?,
        before_char: row.get::<_, i64>(5)? != 0,
        progress: row.get(6)?,
        excerpt: row.get(7)?,
        text: row.get(8)?,
        created_at: row.get(9)?,
        updated_at: row.get(10)?,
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
        if n.kind != "note" && n.kind != "bookmark" {
            return Err(anyhow!("unknown kind of note: {}", n.kind));
        }
        let conn = self.library()?;
        let now = now_ms();
        conn.execute(
            "INSERT INTO notes (book_id, kind, chapter, chapter_char, before_char, progress, excerpt, text, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![n.book_id, n.kind, n.chapter, n.chapter_char, n.before_char as i64, n.progress, n.excerpt, n.text, now],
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
            progress: 0.1,
            excerpt: String::new(),
            text: "still works".into(),
        })
        .unwrap();
        drop(db);
        // And it opens again as an ordinary migrated database.
        let db = Db::open(&dir).unwrap();
        assert_eq!(db.notes("old").unwrap().len(), 1);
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
            })
            .unwrap();
        }
        // 6000 characters in 12 minutes.
        assert_eq!(db.chars_per_hour(&book.id).unwrap(), Some(30_000.0));
        db.set_setting("reader.fontSize", &serde_json::json!(26)).unwrap();
        assert_eq!(db.settings().unwrap().get("reader.fontSize"), Some(&serde_json::json!(26)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

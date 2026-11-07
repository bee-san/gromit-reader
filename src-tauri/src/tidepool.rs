//! Tidepool's Japanese log, read-only: the hours spent on each title (visual
//! novels through GameSentenceMiner, reading, watching). They tell Gromit's
//! suggestions what you like before you've read any manga here. The database
//! is opened read-only, as Tidepool itself opens GameSentenceMiner's.

use anyhow::{anyhow, Context, Result};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where Tidepool keeps its database, if it's on this PC.
pub fn database() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let path = PathBuf::from(base).join("Tidepool").join("tidepool.db");
    path.is_file().then_some(path)
}

/// Time spent on one title.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TitleHours {
    pub title: String,
    pub hours: f64,
    /// The last day it was read or watched (YYYY-MM-DD).
    pub last_day: String,
}

/// Titles with at least 20 minutes, most time first. Hidden entries, entries
/// without a title or a duration, and videos are left out.
pub fn titles(path: &Path) -> Result<Vec<TitleHours>> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)
        .with_context(|| format!("opening {}", path.display()))?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    let mut stmt = conn
        .prepare(
            "SELECT e.title, SUM(e.seconds) / 3600.0 AS hours, MAX(substr(e.start_at, 1, 10))
             FROM log_entries e JOIN activities a ON a.id = e.activity_id
             WHERE e.hidden = 0 AND e.title != '' AND e.seconds IS NOT NULL
               AND a.builtin IN ('visual_novels', 'reading', 'watching')
             GROUP BY e.title HAVING hours >= 0.33
             ORDER BY hours DESC LIMIT 80",
        )
        .map_err(|e| anyhow!("Tidepool's log isn't in the shape Gromit knows ({e})"))?;
    let rows = stmt
        .query_map([], |r| Ok(TitleHours { title: r.get(0)?, hours: r.get(1)?, last_day: r.get(2)? }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().filter(|t| !t.title.ends_with(" - YouTube")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hours_per_title() {
        let dir = std::env::temp_dir().join(format!("gromit-tidepool-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tidepool.db");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE activities (id TEXT PRIMARY KEY, builtin TEXT);
                 CREATE TABLE log_entries (id TEXT PRIMARY KEY, activity_id TEXT, title TEXT NOT NULL DEFAULT '',
                   start_at TEXT NOT NULL, seconds REAL, hidden INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO activities VALUES ('vn', 'visual_novels'), ('anki', 'anki'), ('watch', 'watching');
                 INSERT INTO log_entries VALUES
                   ('1', 'vn', 'CLANNAD', '2026-10-17T10:00:00Z', 3600, 0),
                   ('2', 'vn', 'CLANNAD', '2026-11-06T10:00:00Z', 1800, 0),
                   ('3', 'vn', 'Hidden VN', '2026-11-06T10:00:00Z', 9000, 1),
                   ('4', 'anki', 'Anki', '2026-11-06T10:00:00Z', 9000, 0),
                   ('5', 'watch', 'A vlog - YouTube', '2026-11-05T10:00:00Z', 4000, 0),
                   ('6', 'vn', 'Short', '2026-11-05T10:00:00Z', 600, 0),
                   ('7', 'vn', '', '2026-11-05T10:00:00Z', 6000, 0);",
            )
            .unwrap();
        }
        let titles = titles(&path).unwrap();
        assert_eq!(titles, [TitleHours { title: "CLANNAD".into(), hours: 1.5, last_day: "2026-11-06".into() }]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

//! Matcha / CrossPoint sync: KOReader sync for reading positions, plus
//! CrossPoint's insights endpoints for reading time. The shapes follow what
//! Matcha's own client sends (lib/KOReaderSync, src/stats in matcha-reader).
//! Gromit is its own device, with its own device_id, so its uploads never
//! overwrite a device's numbers.

use anyhow::{anyhow, Result};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_SERVER: &str = "https://sync.crosspointreader.com";
pub const DEVICE: &str = "Gromit Reader";

#[derive(Clone, Debug)]
pub struct Account {
    pub server: String,
    pub user: String,
    /// MD5 of the password, as KOReader sync sends it.
    pub key: String,
    pub device_id: String,
}

pub fn md5_hex(text: &str) -> String {
    Md5::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Matcha's default book ID: the MD5 of the file name, extension included.
pub fn file_name_id(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    md5_hex(name)
}

/// The extensions Matcha pairs with a manga folder's name (KOReaderDocumentId::twinFilenameHashes).
const TWIN_EXTENSIONS: [&str; 5] = [".epub", ".cbz", ".pdf", ".xtc", ".xtch"];

fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The ID Matcha gives a manga folder: the MD5 of its name. A `.mokuro`
/// volume's pages are the folder of the same name beside it, so "X.mokuro" is
/// the folder "X". None for anything else.
pub fn folder_id(path: &str) -> Option<String> {
    mokuro_folder(file_name(path)).map(md5_hex)
}

/// "X" for "X.mokuro".
fn mokuro_folder(name: &str) -> Option<&str> {
    const EXT: &str = ".mokuro";
    let folder = name.get(..name.len().checked_sub(EXT.len())?)?;
    (!folder.is_empty() && name[folder.len()..].eq_ignore_ascii_case(EXT)).then_some(folder)
}

/// The IDs the same manga volume has under its other names, as Matcha looks
/// them up: "Title.cbz" here may be the folder "Title" on the device, and the
/// folder "Title" (a `.mokuro` volume) may be "Title.cbz" or "Title.epub"
/// elsewhere. Pages needn't line up between them, so only the share read
/// carries over.
pub fn twin_ids(path: &str) -> Vec<String> {
    let name = file_name(path);
    if let Some(folder) = mokuro_folder(name) {
        return TWIN_EXTENSIONS.iter().map(|ext| md5_hex(&format!("{folder}{ext}"))).collect();
    }
    let lower = name.to_ascii_lowercase();
    TWIN_EXTENSIONS
        .iter()
        .find(|ext| lower.len() > ext.len() && lower.ends_with(*ext))
        .map(|ext| vec![md5_hex(&name[..name.len() - ext.len()])])
        .unwrap_or_default()
}

/// A server address as Matcha treats it: empty means the default, no scheme means http, no trailing slash.
pub fn normalize_server(server: &str) -> String {
    let s = server.trim();
    if s.is_empty() {
        return DEFAULT_SERVER.into();
    }
    let s = if s.contains("://") { s.to_string() } else { format!("http://{s}") };
    s.trim_end_matches('/').to_string()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn get(account: &Account, path: &str) -> Result<(u16, String)> {
    let mut r = agent()
        .get(format!("{}{path}", account.server))
        .header("Accept", "application/vnd.koreader.v1+json")
        .header("x-auth-user", &account.user)
        .header("x-auth-key", &account.key)
        .call()
        .map_err(|e| anyhow!("couldn't reach {}: {e}", account.server))?;
    Ok((r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default()))
}

fn put(account: &Account, path: &str, body: &Value) -> Result<(u16, String)> {
    let mut r = agent()
        .put(format!("{}{path}", account.server))
        .header("Accept", "application/vnd.koreader.v1+json")
        .header("x-auth-user", &account.user)
        .header("x-auth-key", &account.key)
        .send_json(body)
        .map_err(|e| anyhow!("couldn't reach {}: {e}", account.server))?;
    Ok((r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default()))
}

fn ok(status: u16, body: &str, what: &str) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        401 => Err(anyhow!("The sync server didn't accept your username or password.")),
        _ => Err(anyhow!("{what} failed: HTTP {status} {}", body.chars().take(200).collect::<String>())),
    }
}

/// Checks the username and password.
pub fn check_login(account: &Account) -> Result<()> {
    let (status, body) = get(account, "/users/auth")?;
    ok(status, &body, "Signing in")
}

/// Another device's place in a book.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProgress {
    pub document: String,
    /// KOReader xpointer.
    pub progress: String,
    pub percentage: f64,
    pub device: String,
    pub device_id: String,
    /// Unix seconds.
    pub timestamp: i64,
    /// Found under a twin's ID (see twin_ids): only `percentage` applies here.
    #[serde(default)]
    pub by_share: bool,
}

pub fn get_progress(account: &Account, document: &str) -> Result<Option<RemoteProgress>> {
    let (status, body) = get(account, &format!("/syncs/progress/{document}?position_kinds=locator,percentage"))?;
    if status == 404 || status == 204 || body.trim().is_empty() || body.trim() == "{}" {
        return Ok(None);
    }
    ok(status, &body, "Getting the reading position")?;
    let v: Value = serde_json::from_str(&body)?;
    if v.get("percentage").is_none() && v.get("progress").is_none() {
        return Ok(None);
    }
    Ok(Some(RemoteProgress {
        document: document.to_string(),
        progress: v.get("progress").and_then(Value::as_str).unwrap_or("").to_string(),
        percentage: v.get("percentage").and_then(Value::as_f64).unwrap_or(0.0),
        device: v.get("device").and_then(Value::as_str).unwrap_or("").to_string(),
        device_id: v.get("device_id").and_then(Value::as_str).unwrap_or("").to_string(),
        timestamp: v.get("timestamp").and_then(Value::as_i64).unwrap_or(0),
        by_share: false,
    }))
}

pub struct Metadata<'a> {
    pub file_name: &'a str,
    pub title: &'a str,
    pub author: &'a str,
    pub language: &'a str,
}

pub fn put_progress(account: &Account, document: &str, progress: &str, percentage: f64, meta: &Metadata) -> Result<()> {
    let body = json!({
        "document": document,
        "progress": progress,
        "percentage": percentage.clamp(0.0, 1.0),
        "device": DEVICE,
        "device_id": account.device_id,
        "metadata": {
            "filename": meta.file_name,
            "title": meta.title,
            "authors": meta.author,
            "language": meta.language,
        },
    });
    let (status, text) = put(account, "/syncs/progress", &body)?;
    ok(status, &text, "Sending the reading position")
}

/// One book's reading time for CrossPoint insights.
pub struct BookInsight {
    pub document: String,
    pub file_name: String,
    pub language: String,
    pub sessions: i64,
    pub seconds: i64,
    pub completed: bool,
    /// Unix seconds at UTC midnight.
    pub start_date: i64,
    pub finished_date: i64,
    /// Seconds per weekday, Monday first.
    pub dow: [i64; 7],
    /// Every day read: (YYYY-MM-DD, seconds), oldest first.
    pub daily: Vec<(String, i64)>,
}

/// Reading time across all books for CrossPoint insights.
pub struct GlobalInsight {
    pub seconds: i64,
    pub completed: i64,
    /// Days since 2000-01-01 of today.
    pub anchor_day: i64,
    /// 730 days of "read that day", bit i is today − i.
    pub history: Vec<bool>,
    /// The all-time longest run of days with reading.
    pub longest_streak: i64,
    pub dow: [i64; 7],
    /// Matcha's parts of the day: 6–12, 12–18, 18–24, 0–6.
    pub tod: [i64; 4],
    /// Every day read: (YYYY-MM-DD, seconds), oldest first.
    pub daily: Vec<(String, i64)>,
}

/// Matcha's batch sizes (src/stats/StatsSync.h).
const DAYS_PER_UPLOAD: usize = 20;
const ITEMS_PER_UPLOAD: usize = 5;
const DAYS_PER_ITEM: usize = 20;

fn accepted(body: &str, key: &str, expected: usize) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get(key).and_then(Value::as_u64))
        .is_some_and(|n| n as usize == expected)
}

fn days_json(days: &[(String, i64)]) -> Vec<Value> {
    days.iter().map(|(d, s)| json!({ "date": d, "seconds": s })).collect()
}

/// What became of an insights upload.
#[derive(Debug, PartialEq)]
pub enum Insights {
    /// Sent, up to this day (None when there was no day to send).
    Sent(Option<String>),
    /// The server keeps no reading time: a plain KOReader sync server (Matcha's
    /// "KoSync" kind), which answers 404. Matcha sends none to one either.
    NotKept,
}

/// Sends reading time the way Matcha does (src/stats/StatsSync.cpp): the
/// days from `sent` (the last day sent before, again, as its minutes may have
/// grown; everything when empty) on. Each book goes as items of 20 days, five
/// items a request, with one item even when it has no new day, as its totals
/// still change; then the totals, 20 days a request. The server keeps the
/// larger value for a day sent twice.
pub fn put_insights(account: &Account, books: &[BookInsight], global: &GlobalInsight, sent: &str) -> Result<Insights> {
    use base64::Engine;
    // The reply's body, or None from a server without these endpoints.
    let send = |path: &str, body: &Value, what: &str| -> Result<Option<String>> {
        let (status, text) = put(account, path, body)?;
        if status == 404 {
            return Ok(None);
        }
        ok(status, &text, what)?;
        Ok(Some(text))
    };
    let new_days = |daily: &[(String, i64)]| daily.iter().filter(|(d, _)| d.as_str() >= sent).cloned().collect::<Vec<_>>();
    let mut last: Option<String> = None;
    let mut items = Vec::new();
    let mut docs = Vec::new();
    for b in books {
        let days = new_days(&b.daily);
        // The file name and language go with a book's first upload: nothing sent yet, or it's newer than that.
        if sent.is_empty() || b.daily.first().is_some_and(|(d, _)| d.as_str() >= sent) {
            docs.push(json!({ "document": b.document, "filename": b.file_name, "language": b.language }));
        }
        if let Some((d, _)) = days.last() {
            last = last.max(Some(d.clone()));
        }
        let chunks: Vec<&[(String, i64)]> = if days.is_empty() { vec![&[]] } else { days.chunks(DAYS_PER_ITEM).collect() };
        for chunk in chunks {
            items.push(json!({
                "document": b.document, "v": 5, "sessions": b.sessions, "seconds": b.seconds, "pages": 0,
                "completed": b.completed, "avg_fwd": 0, "pace_n": 0, "eta": 0,
                "start_manual": false, "finish_manual": false,
                "start_date": b.start_date, "finished_date": b.finished_date,
                "dow": b.dow, "tod": [0, 0, 0, 0], "daily": days_json(chunk),
            }));
        }
    }
    if !docs.is_empty() {
        if send("/api/v1/documents", &json!({ "items": docs }), "Sending the book list")?.is_none() {
            return Ok(Insights::NotKept);
        }
    }
    for batch in items.chunks(ITEMS_PER_UPLOAD) {
        let Some(body) = send("/api/v1/stats/books", &json!({ "device_id": account.device_id, "items": batch }), "Sending reading time")? else {
            return Ok(Insights::NotKept);
        };
        if !accepted(&body, "accepted", batch.len()) {
            return Err(anyhow!("The sync server didn't accept every book's reading time"));
        }
    }
    let mut bits = vec![0u8; 92];
    for (i, read) in global.history.iter().take(730).enumerate() {
        if *read {
            bits[i / 8] |= 1 << (i % 8);
        }
    }
    let history = base64::engine::general_purpose::STANDARD.encode(&bits);
    let days = new_days(&global.daily);
    let chunks: Vec<&[(String, i64)]> = if days.is_empty() { vec![&[]] } else { days.chunks(DAYS_PER_UPLOAD).collect() };
    for chunk in chunks {
        let body = json!({
            "device_id": account.device_id, "device": DEVICE, "v": 5,
            // Sessions are counted per book only, as Matcha does.
            "sessions": 0, "seconds": global.seconds, "pages": 0, "completed": global.completed,
            "anchor_day": global.anchor_day, "history_b64": history,
            "streak": global.longest_streak, "dow": global.dow, "tod": global.tod, "daily": days_json(chunk),
        });
        let Some(text) = send("/api/v1/stats/global", &body, "Sending reading totals")? else {
            return Ok(Insights::NotKept);
        };
        if !accepted(&text, "accepted_daily", chunk.len()) {
            return Err(anyhow!("The sync server didn't accept every day's reading time"));
        }
    }
    if let Some((d, _)) = days.last() {
        last = last.max(Some(d.clone()));
    }
    Ok(Insights::Sent(last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A CrossPoint stand-in: records each PUT (path, body) and accepts all of
    /// it. As a plain KOReader server (`kosync`) it has no /api/v1 at all.
    fn fake_server(kosync: bool) -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let path = first.split(' ').nth(1).unwrap_or("").to_string();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                let reply = match path.as_str() {
                    "/api/v1/stats/books" => json!({ "accepted": body["items"].as_array().map_or(0, Vec::len) }),
                    "/api/v1/stats/global" => json!({ "accepted_daily": body["daily"].as_array().map_or(0, Vec::len) }),
                    _ => json!({}),
                }
                .to_string();
                let status = if kosync && path.starts_with("/api/") { "404 Not Found" } else { "200 OK" };
                log.lock().unwrap().push((path, body));
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
            }
        });
        (url, seen)
    }

    #[test]
    fn insights_go_up_in_matcha_sized_batches() {
        let (server, seen) = fake_server(false);
        let account = Account { server, user: "u".into(), key: md5_hex("p"), device_id: "gromit-test".into() };
        let days = |n: i64| (0..n).map(|i| (format!("2026-{:02}-{:02}", 1 + i / 28, 1 + i % 28), 60 + i)).collect::<Vec<_>>();
        let book = |name: &str, n: i64| BookInsight {
            document: md5_hex(name), file_name: name.into(), language: "ja".into(), sessions: 3, seconds: 900,
            completed: false, start_date: 0, finished_date: 0, dow: [0; 7], daily: days(n),
        };
        let books = vec![book("a.epub", 45), book("b.epub", 3), book("c.epub", 0)];
        let global = GlobalInsight {
            seconds: 900, completed: 0, anchor_day: 9_800, history: vec![true; 730], longest_streak: 45,
            dow: [0; 7], tod: [1, 2, 3, 4], daily: days(45),
        };
        // The first time: everything.
        let sent = put_insights(&account, &books, &global, "").unwrap();
        assert_eq!(sent, Insights::Sent(Some(days(45)[44].0.clone())));
        let requests = std::mem::take(&mut *seen.lock().unwrap());
        let paths: Vec<&str> = requests.iter().map(|(p, _)| p.as_str()).collect();
        // Book a: 3 items (20 + 20 + 5 days), b: 1, c: 1 with no days = 5 items, one request.
        assert_eq!(paths, ["/api/v1/documents", "/api/v1/stats/books", "/api/v1/stats/global", "/api/v1/stats/global", "/api/v1/stats/global"]);
        assert_eq!(requests[0].1["items"].as_array().unwrap().len(), 3);
        let items = requests[1].1["items"].as_array().unwrap();
        assert_eq!(items.iter().map(|i| i["daily"].as_array().unwrap().len()).collect::<Vec<_>>(), [20, 20, 5, 3, 0]);
        let globals: Vec<&Value> = requests[2..].iter().map(|(_, b)| b).collect();
        assert_eq!(globals.iter().map(|g| g["daily"].as_array().unwrap().len()).collect::<Vec<_>>(), [20, 20, 5]);
        assert!(globals.iter().all(|g| g["sessions"] == 0 && g["streak"] == 45));
        // Later: only the last day sent onwards, and no book list again.
        let marker = days(45)[42].0.clone();
        assert_eq!(put_insights(&account, &books, &global, &marker).unwrap(), Insights::Sent(Some(days(45)[44].0.clone())));
        let requests = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(requests.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(), ["/api/v1/stats/books", "/api/v1/stats/global"]);
        assert_eq!(requests[0].1["items"].as_array().unwrap().iter().map(|i| i["daily"].as_array().unwrap().len()).collect::<Vec<_>>(), [3, 0, 0]);
        assert_eq!(requests[1].1["daily"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_plain_kosync_server_keeps_no_insights() {
        let (server, seen) = fake_server(true);
        let account = Account { server, user: "u".into(), key: md5_hex("p"), device_id: "gromit-test".into() };
        let book = BookInsight {
            document: md5_hex("a.epub"), file_name: "a.epub".into(), language: "ja".into(), sessions: 1, seconds: 60,
            completed: false, start_date: 0, finished_date: 0, dow: [0; 7], daily: vec![("2026-11-07".into(), 60)],
        };
        let global = GlobalInsight {
            seconds: 60, completed: 0, anchor_day: 9_800, history: vec![true], longest_streak: 1,
            dow: [0; 7], tod: [0; 4], daily: vec![("2026-11-07".into(), 60)],
        };
        // Not an error, and it stops at the first 404.
        assert_eq!(put_insights(&account, &[book], &global, "").unwrap(), Insights::NotKept);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn ids_and_servers() {
        // md5("") and a known value.
        assert_eq!(md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(file_name_id("C:\\Books\\猫.epub"), md5_hex("猫.epub"));
        assert_eq!(file_name_id("/books/a.epub"), md5_hex("a.epub"));
        assert_eq!(normalize_server(""), DEFAULT_SERVER);
        assert_eq!(normalize_server("sync.example.com/"), "http://sync.example.com");
        assert_eq!(normalize_server("https://x.org//"), "https://x.org");
    }

    #[test]
    fn manga_ids_follow_matcha() {
        // A .mokuro volume is the folder beside it, known by the folder's name.
        assert_eq!(folder_id("C:\\漫画\\Vol 1.mokuro"), Some(md5_hex("Vol 1")));
        assert_eq!(folder_id("/m/Vol 1.MOKURO"), Some(md5_hex("Vol 1")));
        assert_eq!(folder_id("/m/Vol 1.cbz"), None);
        assert_eq!(folder_id("/m/.mokuro"), None);
        assert_eq!(folder_id("/m/猫"), None);
        // Twins, as KOReaderDocumentId::twinFilenameHashes makes them.
        assert_eq!(twin_ids("/m/Vol 1.CBZ"), [md5_hex("Vol 1")]);
        assert_eq!(twin_ids("C:\\m\\猫.pdf"), [md5_hex("猫")]);
        assert_eq!(
            twin_ids("/m/Vol 1.mokuro"),
            [".epub", ".cbz", ".pdf", ".xtc", ".xtch"].map(|e| md5_hex(&format!("Vol 1{e}")))
        );
        assert!(twin_ids("/m/Vol 1.zip").is_empty());
        assert!(twin_ids("/m/.cbz").is_empty());
    }
}

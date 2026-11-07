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
    /// Recent days: (YYYY-MM-DD, seconds), newest last.
    pub daily: Vec<(String, i64)>,
}

/// Reading time across all books for CrossPoint insights.
pub struct GlobalInsight {
    pub seconds: i64,
    pub sessions: i64,
    pub completed: i64,
    /// Days since 2000-01-01 of today.
    pub anchor_day: i64,
    /// 730 days of "read that day", bit i is today − i.
    pub history: Vec<bool>,
    pub streak: i64,
    pub dow: [i64; 7],
    /// Morning, afternoon, evening, night.
    pub tod: [i64; 4],
    pub daily: Vec<(String, i64)>,
}

fn accepted(body: &str, key: &str, expected: usize) -> bool {
    serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get(key).and_then(Value::as_u64))
        .is_some_and(|n| n as usize == expected)
}

/// Sends reading time: the books (5 at a time, 20 days each) and the totals.
pub fn put_insights(account: &Account, books: &[BookInsight], global: &GlobalInsight) -> Result<()> {
    use base64::Engine;
    if !books.is_empty() {
        let docs: Vec<Value> = books
            .iter()
            .map(|b| json!({ "document": b.document, "filename": b.file_name, "language": b.language }))
            .collect();
        let (status, body) = put(account, "/api/v1/documents", &json!({ "items": docs }))?;
        ok(status, &body, "Sending the book list")?;
    }
    for chunk in books.chunks(5) {
        let items: Vec<Value> = chunk
            .iter()
            .map(|b| {
                let daily: Vec<Value> = b.daily.iter().rev().take(20).rev().map(|(d, s)| json!({ "date": d, "seconds": s })).collect();
                json!({
                    "document": b.document, "v": 5, "sessions": b.sessions, "seconds": b.seconds, "pages": 0,
                    "completed": b.completed, "avg_fwd": 0, "pace_n": 0, "eta": 0,
                    "start_manual": false, "finish_manual": false,
                    "start_date": b.start_date, "finished_date": b.finished_date,
                    "dow": b.dow, "tod": [0, 0, 0, 0], "daily": daily,
                })
            })
            .collect();
        let (status, body) = put(account, "/api/v1/stats/books", &json!({ "device_id": account.device_id, "items": items }))?;
        ok(status, &body, "Sending reading time")?;
        if !accepted(&body, "accepted", chunk.len()) {
            return Err(anyhow!("The sync server didn't accept every book's reading time"));
        }
    }
    let mut bits = vec![0u8; 92];
    for (i, read) in global.history.iter().take(730).enumerate() {
        if *read {
            bits[i / 8] |= 1 << (i % 8);
        }
    }
    let daily: Vec<Value> = global.daily.iter().rev().take(20).rev().map(|(d, s)| json!({ "date": d, "seconds": s })).collect();
    let body = json!({
        "device_id": account.device_id, "device": DEVICE, "v": 5,
        "sessions": global.sessions, "seconds": global.seconds, "pages": 0, "completed": global.completed,
        "anchor_day": global.anchor_day,
        "history_b64": base64::engine::general_purpose::STANDARD.encode(&bits),
        "streak": global.streak, "dow": global.dow, "tod": global.tod, "daily": daily,
    });
    let (status, text) = put(account, "/api/v1/stats/global", &body)?;
    ok(status, &text, "Sending reading totals")?;
    if !accepted(&text, "accepted_daily", daily.len()) {
        return Err(anyhow!("The sync server didn't accept every day's reading time"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

//! AnkiConnect, for what Hachidori can't do from inside Gromit Reader: knowing
//! whether Anki is up, and attaching the page (a manga panel, a VN background)
//! to the card Hachidori just added.

use anyhow::{anyhow, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_URL: &str = "http://127.0.0.1:8765";

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn invoke(url: &str, action: &str, params: Value) -> Result<Value> {
    let mut response = agent()
        .post(url)
        .send_json(json!({ "action": action, "version": 6, "params": params }))
        .map_err(|e| anyhow!("Anki isn't reachable at {url} ({e}). Is Anki open with AnkiConnect?"))?;
    let body: Value = response.body_mut().read_json()?;
    if let Some(error) = body.get("error").and_then(Value::as_str) {
        return Err(anyhow!("AnkiConnect: {error}"));
    }
    Ok(body.get("result").cloned().unwrap_or(Value::Null))
}

/// AnkiConnect's API version, which also says Anki is running.
pub fn version(url: &str) -> Result<i64> {
    invoke(url, "version", json!({}))?
        .as_i64()
        .ok_or_else(|| anyhow!("AnkiConnect gave no version"))
}

/// The notes added today. A note's ID is when it was made, in Unix ms.
pub fn notes_added_today(url: &str) -> Result<Vec<i64>> {
    let ids = invoke(url, "findNotes", json!({ "query": "added:1" }))?;
    Ok(ids.as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default())
}

/// Adds a picture to `field` of the note `note`, or else of the newest card
/// added today. Returns the note ID.
pub fn attach_picture(url: &str, field: &str, file_name: &str, bytes: &[u8], note: Option<i64>) -> Result<i64> {
    let newest = match note {
        Some(id) => id,
        None => notes_added_today(url)?
            .into_iter()
            .max()
            .ok_or_else(|| anyhow!("No card was added to Anki today. Add one with Hachidori first."))?,
    };
    let info = invoke(url, "notesInfo", json!({ "notes": [newest] }))?;
    let fields = info
        .get(0)
        .and_then(|n| n.get("fields"))
        .ok_or_else(|| anyhow!("AnkiConnect didn't describe the card (was it deleted?)"))?;
    let current = fields
        .get(field)
        .ok_or_else(|| anyhow!("The card's note type has no \"{field}\" field. Choose the picture field in Settings."))?
        .get("value")
        .and_then(Value::as_str)
        .unwrap_or("");
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    let stored = invoke(url, "storeMediaFile", json!({ "filename": file_name, "data": data }))?;
    let stored = stored.as_str().unwrap_or(file_name);
    let picture = format!("<img src=\"{stored}\">");
    let value = if current.trim().is_empty() { picture } else { format!("{current}<br>{picture}") };
    invoke(url, "updateNoteFields", json!({ "note": { "id": newest, "fields": { field: value } } }))?;
    Ok(newest)
}

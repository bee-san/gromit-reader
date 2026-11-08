//! Sends the words you're learning in Anki to jiten.moe, as jiten's own
//! "Import from Anki" does, so that jiten's coverage of each manga counts them.
//!
//! jiten keeps whichever side was studied last and drops review logs it
//! already has, so sending a card again changes nothing. The first send takes
//! every card Anki's search finds; later ones only the cards reviewed since.
//!
//! Gromit sends what jiten's importer sends (overwrite on, words looked up as
//! written), with one difference: it takes the HTML out of the fields first.
//! Many notes keep their word as `<div>あいて</div>`, which jiten would skip.

use crate::jiten_manga::{self, iso_of_ms};
use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

const DAY: i64 = 86_400_000;
/// Cards asked of AnkiConnect at once. Anki answers on its main thread, so
/// small batches keep it responsive while Gromit reads.
const ANKI_BATCH: usize = 100;
/// Words posted to jiten at once.
const JITEN_BATCH: usize = 500;
/// Review logs kept per card, from its first review on (as jiten's importer keeps them).
const MAX_REVIEWS: usize = 100;
/// Words jiten didn't know that are kept to show.
const UNKNOWN_KEPT: usize = 30;

/// Which cards, where, and the fields holding each word and its reading.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub url: String,
    pub query: String,
    pub word_field: String,
    pub reading_field: String,
}

impl Options {
    /// What a full send was made with: when this changes, the next send is full.
    pub fn signature(&self) -> String {
        format!("{}\u{1f}{}\u{1f}{}", self.query.trim(), self.word_field.trim(), self.reading_field.trim())
    }
}

/// What came of one send.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Sent {
    pub at: i64,
    /// Every card the search finds, rather than only those reviewed since the last send.
    pub full: bool,
    /// Cards the search found.
    pub cards: usize,
    /// Distinct words sent.
    pub words: usize,
    pub imported: i64,
    pub updated: i64,
    pub skipped: i64,
    pub review_logs: i64,
    /// Some of the words jiten doesn't have.
    pub unknown: Vec<String>,
    pub error: Option<String>,
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

fn invoke(agent: &ureq::Agent, url: &str, action: &str, params: Value) -> Result<Value> {
    let mut response = agent
        .post(url)
        .send_json(json!({ "action": action, "version": 6, "params": params }))
        .map_err(|e| anyhow!("Anki isn't reachable at {url} ({e}). Is Anki open with AnkiConnect?"))?;
    // A hundred cards' info, with their rendered sides, runs to several MB.
    let text = response
        .body_mut()
        .with_config()
        .limit(512 * 1024 * 1024)
        .read_to_string()
        .context("AnkiConnect's answer was cut short")?;
    let body: Value = serde_json::from_str(&text).context("AnkiConnect sent something unexpected")?;
    if let Some(error) = body.get("error").and_then(Value::as_str) {
        return Err(anyhow!("AnkiConnect: {error}"));
    }
    Ok(body.get("result").cloned().unwrap_or(Value::Null))
}

/// Whether Anki is open with AnkiConnect.
pub fn reachable(url: &str) -> bool {
    invoke(&agent(Duration::from_secs(3)), url, "version", json!({})).is_ok()
}

/// A field's text without its HTML, as Anki shows it.
fn plain(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// The word without its furigana: `下[くだ]さる` → `下さる` (jiten's stripRuby).
fn strip_ruby(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut bracket: Option<String> = None;
    for c in s.chars() {
        match (&mut bracket, c) {
            (None, '[') => bracket = Some(String::from('[')),
            (Some(_), ']') => bracket = None,
            (Some(b), c) => b.push(c),
            (None, c) => out.push(c),
        }
    }
    // A bracket never closed is kept, as the regex leaves it.
    out + &bracket.unwrap_or_default()
}

/// A furigana field as its reading: `下[くだ]さる` → `くださる`, with spaces
/// gone (jiten's furiganaToReading).
fn furigana_to_reading(s: &str) -> String {
    let chars: Vec<char> = s.replace("&nbsp;", " ").chars().collect();
    let base = |c: char| c != '[' && c != ']' && !c.is_whitespace();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if base(chars[i]) {
            // A run of text, then [reading] right after it: the reading stands for the run.
            let start = i;
            while i < chars.len() && base(chars[i]) {
                i += 1;
            }
            if i < chars.len() && chars[i] == '[' {
                if let Some(len) = chars[i + 1..].iter().position(|&c| c == ']' || c == '[') {
                    if chars[i + 1 + len] == ']' {
                        out.extend(&chars[i + 1..i + 1 + len]);
                        i += len + 2;
                        continue;
                    }
                }
            }
            out.extend(&chars[start..i]);
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out.chars().filter(|c| !c.is_whitespace()).collect()
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

/// A card as jiten's importer posts it, with its word, reading and interval;
/// None for one it leaves out (suspended, new, or without the word).
fn payload(card: &Value, reviews: &[Value], opts: &Options) -> Option<(String, String, i64, Value)> {
    let queue = card.get("queue")?.as_i64()?;
    if queue == -1 || queue == 0 {
        return None;
    }
    let field = |name: &str| card.get("fields")?.get(name.trim())?.get("value")?.as_str();
    let word: String = strip_ruby(&plain(field(&opts.word_field)?)).chars().filter(|c| !c.is_whitespace()).collect();
    if word.is_empty() {
        return None;
    }
    let reading = match opts.reading_field.trim() {
        "" => String::new(),
        name => furigana_to_reading(&plain(field(name).unwrap_or(""))),
    };
    let interval = int(card, "interval");
    let factor = card.get("factor").and_then(Value::as_f64).unwrap_or(2500.0);
    let modified = int(card, "mod");

    // Its reviews, oldest first: (when, ease, time taken, revlog type).
    let mut logs: Vec<(i64, i64, i64, Option<i64>)> = reviews
        .iter()
        .filter_map(|r| Some((r.get("id")?.as_i64()?, int(r, "ease"), int(r, "time"), r.get("type").and_then(Value::as_i64))))
        .collect();
    logs.sort_by_key(|l| l.0);
    // The last review of all, not of those kept, so a long history isn't
    // scheduled from a stale one; else when the card was last changed.
    let last_review = logs.last().map(|l| l.0).or((modified > 0).then_some(modified * 1000));
    // Only intraday learning keeps `due` as a time; reviews keep a day number.
    let due = match (queue, last_review) {
        (1, _) => int(card, "due") * 1000,
        (_, Some(at)) => at + interval * DAY,
        (_, None) => modified * 1000 + interval * DAY,
    };
    // Anki's revlog types: learning, review, relearning (others have no state).
    let state_of = |t: Option<i64>| match t {
        Some(0) => Some(1),
        Some(1) => Some(2),
        Some(2) => Some(3),
        _ => None,
    };
    let review_logs: Vec<Value> = logs
        .iter()
        .take(MAX_REVIEWS)
        .map(|&(at, ease, time, kind)| {
            let mut log = json!({ "Rating": ease, "ReviewDateTime": iso_of_ms(at), "ReviewDuration": time });
            if let Some(state) = state_of(kind) {
                log["State"] = json!(state);
            }
            log
        })
        .collect();
    let mut c = json!({
        "Word": word,
        "Stability": interval.max(0),
        "Difficulty": (10.0 - (factor - 1300.0) / 170.0).clamp(1.0, 10.0),
        "Reps": int(card, "reps"),
        "Lapses": int(card, "lapses"),
        "Due": iso_of_ms(due),
        // Learning, or review.
        "State": if queue == 1 || queue == 3 { 1 } else { 2 },
    });
    if !reading.is_empty() {
        c["Reading"] = json!(reading);
    }
    if let Some(at) = last_review {
        c["LastReview"] = json!(iso_of_ms(at));
    }
    Some((word, reading, interval, json!({ "Card": c, "ReviewLogs": review_logs })))
}

/// Keeps one card per word and reading: the most mature, so a word on a
/// recognition card and a production card counts as well as it's known.
fn one_per_word(cards: impl IntoIterator<Item = (String, String, i64, Value)>) -> Vec<Value> {
    let mut order: Vec<String> = Vec::new();
    let mut best: HashMap<String, (i64, Value)> = HashMap::new();
    for (word, reading, interval, payload) in cards {
        let key = format!("{word} {reading}");
        match best.get(&key) {
            Some((kept, _)) if *kept >= interval => {}
            Some(_) => {
                best.insert(key, (interval, payload));
            }
            None => {
                order.push(key.clone());
                best.insert(key, (interval, payload));
            }
        }
    }
    order.into_iter().filter_map(|k| best.remove(&k).map(|(_, p)| p)).collect()
}

/// Sends the cards `opts.query` finds to jiten: only those reviewed since
/// `since` (Unix ms) when it's given. `progress` hears the step ("anki" while
/// reading Anki, "send" while posting to jiten) and how far it has got.
pub fn send(key: &str, opts: &Options, since: Option<i64>, now: i64, progress: impl Fn(&str, usize, usize)) -> Result<Sent> {
    let (cards, words) = read(opts, since, now, &progress)?;
    let mut sent = Sent { at: now, full: since.is_none(), cards, words: words.len(), ..Sent::default() };
    progress("send", 0, words.len());
    for (i, batch) in words.chunks(JITEN_BATCH).enumerate() {
        let body = json!({ "cards": batch, "overwrite": true, "parseWords": false });
        let r = jiten_manga::post("/api/user/vocabulary/import-from-anki", key, &body)?;
        sent.imported += int(&r, "imported");
        sent.updated += int(&r, "updated");
        sent.skipped += int(&r, "skipped");
        sent.review_logs += int(&r, "reviewLogs");
        for list in ["skippedWords", "skippedWordsReadingMismatch"] {
            for w in r.get(list).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                if sent.unknown.len() < UNKNOWN_KEPT {
                    sent.unknown.push(w.to_string());
                }
            }
        }
        progress("send", ((i + 1) * JITEN_BATCH).min(words.len()), words.len());
    }
    Ok(sent)
}

/// Reads the cards `opts.query` finds (only those reviewed since `since`, when
/// it's given) and makes jiten's payload of them: the cards found, and one
/// payload a word.
pub fn read(opts: &Options, since: Option<i64>, now: i64, progress: impl Fn(&str, usize, usize)) -> Result<(usize, Vec<Value>)> {
    let anki = agent(Duration::from_secs(120));
    let mut query = opts.query.trim().to_string();
    if let Some(since) = since {
        // Anki's days start at its rollover hour, so a day more than it takes.
        let days = ((now - since).max(0) / DAY + 2).min(3650);
        query = format!("({query}) rated:{days}");
    }
    let ids: Vec<i64> = invoke(&anki, &opts.url, "findCards", json!({ "query": query }))?
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default();
    progress("anki", 0, ids.len());

    // Older AnkiConnects have no getReviewsOfCards: their cards go without history.
    let mut with_reviews = true;
    let mut cards = Vec::new();
    for (i, batch) in ids.chunks(ANKI_BATCH).enumerate() {
        let info = invoke(&anki, &opts.url, "cardsInfo", json!({ "cards": batch }))?;
        let reviews = if with_reviews {
            invoke(&anki, &opts.url, "getReviewsOfCards", json!({ "cards": batch })).unwrap_or_else(|e| {
                eprintln!("Anki's review history: {e:#}");
                with_reviews = false;
                Value::Null
            })
        } else {
            Value::Null
        };
        for card in info.as_array().into_iter().flatten() {
            let id = int(card, "cardId").to_string();
            let logs = reviews.get(&id).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]);
            cards.extend(payload(card, logs, opts));
        }
        progress("anki", ((i + 1) * ANKI_BATCH).min(ids.len()), ids.len());
    }
    Ok((ids.len(), one_per_word(cards)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Options {
        Options {
            url: String::new(),
            query: String::new(),
            word_field: "Expression".into(),
            reading_field: "ExpressionReading".into(),
        }
    }

    #[test]
    fn cleans_fields_as_jiten_does() {
        assert_eq!(strip_ruby("下[くだ]さる"), "下さる");
        assert_eq!(strip_ruby("猫[ねこ"), "猫[ねこ");
        assert_eq!(furigana_to_reading("下[くだ]さる"), "くださる");
        assert_eq!(furigana_to_reading(" 日本語[にほんご] を 読[よ]む"), "にほんごをよむ");
        assert_eq!(furigana_to_reading("ねこ"), "ねこ");
        assert_eq!(furigana_to_reading("お茶[ちゃ]"), "ちゃ");
        assert_eq!(plain("<div><div>あいて</div></div>"), "あいて");
        assert_eq!(plain("うで&nbsp;"), "うで ");
    }

    #[test]
    fn builds_jitens_payload() {
        let card = json!({
            "cardId": 7, "queue": 2, "interval": 17, "factor": 2650, "reps": 2, "lapses": 0, "mod": 1_791_871_315, "due": 2471,
            "fields": { "Expression": { "value": "<b>下[くだ]さる</b>&nbsp;" }, "ExpressionReading": { "value": "下[くだ]さる" } }
        });
        let reviews = vec![
            json!({ "id": 1_734_776_172_308_i64, "ease": 3, "time": 22181, "type": 1 }),
            json!({ "id": 1_733_389_245_545_i64, "ease": 4, "time": 3100, "type": 0 }),
            json!({ "id": 1_733_389_300_000_i64, "ease": 0, "time": 0, "type": 4 }),
        ];
        let (word, reading, interval, p) = payload(&card, &reviews, &opts()).unwrap();
        assert_eq!((word.as_str(), reading.as_str(), interval), ("下さる", "くださる", 17));
        let c = &p["Card"];
        assert_eq!(c["Word"], "下さる");
        assert_eq!(c["Reading"], "くださる");
        assert_eq!(c["State"], 2);
        assert_eq!(c["Stability"], 17);
        assert!((c["Difficulty"].as_f64().unwrap() - (10.0 - 1350.0 / 170.0)).abs() < 1e-9);
        assert_eq!(c["LastReview"], iso_of_ms(1_734_776_172_308));
        assert_eq!(c["Due"], iso_of_ms(1_734_776_172_308 + 17 * DAY));
        let logs = p["ReviewLogs"].as_array().unwrap();
        assert_eq!(logs.len(), 3);
        assert_eq!(logs[0]["Rating"], 4);
        assert_eq!(logs[0]["State"], 1);
        assert!(logs[1].get("State").is_none());
        assert_eq!(logs[2]["State"], 2);
    }

    #[test]
    fn leaves_out_what_jiten_would() {
        let card = |queue: i64, word: &str| json!({ "queue": queue, "fields": { "Expression": { "value": word } } });
        assert!(payload(&card(-1, "猫"), &[], &opts()).is_none());
        assert!(payload(&card(0, "猫"), &[], &opts()).is_none());
        assert!(payload(&card(2, "<br>"), &[], &opts()).is_none());
        let no_field = json!({ "queue": 2, "fields": { "Front": { "value": "猫" } } });
        assert!(payload(&no_field, &[], &opts()).is_none());
        // Learning cards are due when Anki says, in seconds.
        let learning = json!({ "queue": 1, "due": 1_800_000_000, "mod": 1_799_999_000, "fields": { "Expression": { "value": "猫" } } });
        let (_, _, _, p) = payload(&learning, &[], &opts()).unwrap();
        assert_eq!(p["Card"]["State"], 1);
        assert_eq!(p["Card"]["Due"], iso_of_ms(1_800_000_000_000));
        assert_eq!(p["Card"]["LastReview"], iso_of_ms(1_799_999_000_000));
        assert!(p["Card"].get("Reading").is_none());
    }

    /// Reads the cards of the Anki open on this PC and makes jiten's payload,
    /// sending nothing: cargo test --lib reads_real_anki -- --ignored --nocapture
    #[test]
    #[ignore]
    fn reads_real_anki() {
        let opts = Options { url: crate::anki::DEFAULT_URL.into(), query: "Expression:_* -is:new -is:suspended".into(), ..opts() };
        let started = std::time::Instant::now();
        let (cards, words) = read(&opts, None, crate::db::now_ms(), |_, _, _| {}).unwrap();
        println!("{cards} cards → {} words in {:.1?}", words.len(), started.elapsed());
        let with_reading = words.iter().filter(|w| w["Card"].get("Reading").is_some()).count();
        let logs: usize = words.iter().map(|w| w["ReviewLogs"].as_array().map_or(0, Vec::len)).sum();
        let learning = words.iter().filter(|w| w["Card"]["State"] == 1).count();
        println!("{with_reading} with readings, {learning} learning, {logs} review logs");
        for w in words.iter().step_by((words.len() / 15).max(1)) {
            println!("{}  ({} logs)", w["Card"], w["ReviewLogs"].as_array().map_or(0, Vec::len));
        }
        let batch = serde_json::to_vec(&json!({ "cards": &words[..words.len().min(JITEN_BATCH)] })).unwrap();
        println!("a batch of {JITEN_BATCH} words is {} KB", batch.len() / 1024);
        assert!(words.iter().all(|w| w["Card"]["Word"].as_str().is_some_and(|s| !s.is_empty() && !s.contains(['<', '>', '&']))));
    }

    #[test]
    fn keeps_the_most_mature_card_of_a_word() {
        let card = |reading: &str, interval: i64| (String::from("猫"), reading.to_string(), interval, json!({ "interval": interval }));
        let kept = one_per_word([card("ねこ", 3), card("ねこ", 40), card("", 1), card("ねこ", 10)]);
        assert_eq!(kept, vec![json!({ "interval": 40 }), json!({ "interval": 1 })]);
    }
}

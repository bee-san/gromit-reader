//! AniList (https://anilist.co): how many members have each catalog title on a
//! list, which is what the catalog's Popular sort uses, and the titles members
//! recommend from each one. No key is needed. AniList allows 30 requests a
//! minute at the moment, so Gromit asks for 50 titles at a time, keeps its
//! requests a couple of seconds apart and waits when told to.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;

const API: &str = "https://graphql.anilist.co";
const USER_AGENT: &str = concat!("GromitReader/", env!("CARGO_PKG_VERSION"), " (personal manga reader)");

/// Requests go at least this far apart.
pub const GAP: Duration = Duration::from_millis(2100);

const FIELDS: &str = "id popularity favourites meanScore title { native romaji }
  recommendations(sort: RATING_DESC, perPage: 8) { nodes { rating mediaRecommendation { id type } } }";

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .into()
    })
}

/// A title as AniList counts it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub id: i64,
    /// Members with it on a list (AniList's "popularity").
    pub members: i64,
    pub favourites: i64,
    /// Members' mean score, 0–100.
    pub mean_score: Option<i64>,
    /// Its native title, to check a search found the right one.
    #[serde(default)]
    pub native: String,
    /// Manga members recommend from it, best rated first.
    pub recommendations: Vec<i64>,
}

impl Media {
    pub fn from_api(v: &Value) -> Option<Media> {
        let recommendations = v
            .pointer("/recommendations/nodes")
            .and_then(Value::as_array)
            .map(|nodes| {
                nodes
                    .iter()
                    .filter(|n| n.get("rating").and_then(Value::as_i64).unwrap_or(0) > 0)
                    .filter_map(|n| n.get("mediaRecommendation"))
                    .filter(|m| m.get("type").and_then(Value::as_str) == Some("MANGA"))
                    .filter_map(|m| m.get("id").and_then(Value::as_i64))
                    .collect()
            })
            .unwrap_or_default();
        Some(Media {
            id: v.get("id")?.as_i64()?,
            members: v.get("popularity").and_then(Value::as_i64).unwrap_or(0),
            favourites: v.get("favourites").and_then(Value::as_i64).unwrap_or(0),
            mean_score: v.get("meanScore").and_then(Value::as_i64),
            native: v.pointer("/title/native").and_then(Value::as_str).unwrap_or("").to_string(),
            recommendations,
        })
    }
}

/// One GraphQL request, waiting when AniList asks (three times at most). A
/// "not found" answer is `None`.
fn graphql(query: &str, variables: Value) -> Result<Option<Value>> {
    let body = json!({ "query": query, "variables": variables });
    for attempt in 0..4u64 {
        let mut response = agent()
            .post(API)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .send_json(&body)
            .map_err(|e| anyhow!("couldn't reach AniList: {e}"))?;
        let status = response.status().as_u16();
        if status == 429 && attempt < 3 {
            let wait = response
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(60)
                .min(120);
            std::thread::sleep(Duration::from_secs(wait + 1));
            continue;
        }
        let answer: Value = response.body_mut().with_config().limit(16 * 1024 * 1024).read_json().context("AniList sent something unexpected")?;
        return match status {
            200 => Ok(answer.get("data").cloned()),
            404 => Ok(None),
            _ => Err(anyhow!(
                "AniList answered {status}: {}",
                answer.pointer("/errors/0/message").and_then(Value::as_str).unwrap_or("no reason given")
            )),
        };
    }
    Err(anyhow!("AniList stayed busy; try again later"))
}

/// Titles by AniList ID, 50 a request. `progress(done, total)` follows them.
pub fn by_ids(ids: &[i64], progress: impl Fn(usize, usize)) -> Result<Vec<Media>> {
    let query = format!("query ($ids: [Int]) {{ Page(perPage: 50) {{ media(id_in: $ids, type: MANGA) {{ {FIELDS} }} }} }}");
    let mut found = Vec::new();
    for (i, chunk) in ids.chunks(50).enumerate() {
        if i > 0 {
            std::thread::sleep(GAP);
        }
        if let Some(data) = graphql(&query, json!({ "ids": chunk }))? {
            if let Some(media) = data.pointer("/Page/media").and_then(Value::as_array) {
                found.extend(media.iter().filter_map(Media::from_api));
            }
        }
        progress(((i + 1) * 50).min(ids.len()), ids.len());
    }
    Ok(found)
}

/// The best match for a title, if AniList has one.
pub fn search(title: &str) -> Result<Option<Media>> {
    let query = format!("query ($search: String) {{ Media(search: $search, type: MANGA) {{ {FIELDS} }} }}");
    Ok(graphql(&query, json!({ "search": title }))?.and_then(|d| d.get("Media").and_then(Media::from_api)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_media() {
        let v = json!({
            "id": 105778, "popularity": 336869, "favourites": 40000, "meanScore": 84,
            "title": {"native": "チェンソーマン", "romaji": "Chainsaw Man"},
            "recommendations": {"nodes": [
                {"rating": 900, "mediaRecommendation": {"id": 101517, "type": "MANGA"}},
                {"rating": 300, "mediaRecommendation": {"id": 127230, "type": "ANIME"}},
                {"rating": 0, "mediaRecommendation": {"id": 5, "type": "MANGA"}},
                {"rating": 50, "mediaRecommendation": null}
            ]}
        });
        let m = Media::from_api(&v).unwrap();
        assert_eq!((m.id, m.members, m.mean_score), (105778, 336869, Some(84)));
        assert_eq!(m.native, "チェンソーマン");
        // Only manga, and only recommendations members rated up.
        assert_eq!(m.recommendations, [101517]);
    }
}

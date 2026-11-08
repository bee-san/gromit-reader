//! Joins mokuro.moe's catalog to jiten.moe's manga decks and to AniList.
//!
//! mokuro.moe takes its titles from AniList, and so does jiten, so the Japanese
//! titles mostly agree character for character: an exact join on normalised
//! titles (Japanese, then romaji, English, then the folder name) finds a deck
//! for about three quarters of the catalog. The rest jiten doesn't have as
//! manga. Scans of one work (HD Scan, Upscaled, Colored) share a deck, and the
//! catalog shows them as one work with its editions.

use crate::anilist::Media;
use crate::jiten_manga::Deck;
use serde_json::Value;
use std::collections::HashMap;

/// A title reduced to what two spellings of it share: full-width letters and
/// digits made plain, lower case, no spaces, punctuation or symbols.
pub fn normalize(s: &str) -> String {
    const JAPANESE_MARKS: &str = "・･“”‘’〜～☆★♪♡❤【】「」『』〈〉《》＜＞…‥。、！？＆＊＃：；（）［］｛｝／＼－＿＋＝｜";
    s.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .filter(|c| !(c.is_whitespace() || c.is_ascii_punctuation() || JAPANESE_MARKS.contains(*c)))
        .flat_map(char::to_lowercase)
        .collect()
}

/// A folder name without its edition tags: "Berserk (Upscaled)" is Berserk.
pub fn without_edition(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// One series of the catalog, as far as the joins need it.
#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub name: String,
    pub native: String,
    pub romaji: String,
    pub english: String,
    pub volumes: i64,
    pub pages: i64,
    pub chars: i64,
    /// AniList's community score from the catalog, 0–100.
    pub score: Option<f64>,
    /// AniList genres from the catalog.
    pub genres: Vec<String>,
    /// The jiten deck (an index into the deck list), if one matched.
    pub deck: Option<usize>,
    /// How it matched: native, romaji, english or folder.
    pub matched_by: Option<&'static str>,
    pub anilist: Option<Media>,
    /// The work's lead entry (the edition the catalog shows), by index.
    pub lead: usize,
}

impl Entry {
    pub fn from_json(v: &Value) -> Option<Entry> {
        let s = |p: &str| v.pointer(p).and_then(Value::as_str).unwrap_or("").to_string();
        Some(Entry {
            name: v.get("name")?.as_str()?.to_string(),
            native: s("/titles/native"),
            romaji: s("/titles/romaji"),
            english: s("/titles/english"),
            volumes: v.get("volume_count").and_then(Value::as_i64).unwrap_or(0),
            pages: v.get("total_pages").and_then(Value::as_i64).unwrap_or(0),
            chars: v.get("total_chars").and_then(Value::as_i64).unwrap_or(0),
            score: v.pointer("/community/score").and_then(Value::as_f64),
            genres: v
                .pointer("/community/genres")
                .and_then(Value::as_array)
                .map(|g| g.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default(),
            ..Entry::default()
        })
    }
}

/// The catalog with its matches.
pub struct Catalog {
    pub entries: Vec<Entry>,
}

/// New words a page: the share of words unknown × jiten's words per character
/// × the catalog's characters per page. The catalog's own density keeps it
/// right when mokuro.moe has fewer volumes than jiten.
pub fn new_words_per_page(entry: &Entry, deck: &Deck) -> Option<f64> {
    let coverage = deck.coverage?;
    if deck.chars <= 0 || entry.pages <= 0 || entry.chars <= 0 {
        return None;
    }
    let words_per_char = deck.words as f64 / deck.chars as f64;
    let chars_per_page = entry.chars as f64 / entry.pages as f64;
    Some(((1.0 - coverage / 100.0) * words_per_char * chars_per_page).max(0.0))
}

impl Catalog {
    /// Matches every series to a jiten deck and to AniList (through the deck's
    /// AniList link, or else a title search Gromit made earlier), and groups
    /// editions of one work.
    pub fn build(series: &[Value], decks: &[Deck], anilist: &HashMap<i64, Media>, searched: &HashMap<String, i64>) -> Catalog {
        let mut index: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, d) in decks.iter().enumerate() {
            for t in &d.titles {
                let key = normalize(t);
                if key.chars().count() >= 2 && !index.get(&key).is_some_and(|v| v.contains(&i)) {
                    index.entry(key).or_default().push(i);
                }
            }
        }
        let mut entries: Vec<Entry> = series.iter().filter_map(Entry::from_json).collect();
        for e in &mut entries {
            let tries: [(&'static str, String); 4] = [
                ("native", e.native.clone()),
                ("romaji", e.romaji.clone()),
                ("english", e.english.clone()),
                ("folder", without_edition(&e.name)),
            ];
            for (how, title) in tries {
                let key = normalize(&title);
                let Some(found) = index.get(&key).filter(|_| key.chars().count() >= 2) else { continue };
                // Two decks with one title: the one whose volume count is closer.
                let best = found
                    .iter()
                    .copied()
                    .min_by_key(|&i| (decks[i].volumes.max(1) - e.volumes).abs())
                    .expect("index lists aren't empty");
                e.deck = Some(best);
                e.matched_by = Some(how);
                break;
            }
            let id = e.deck.and_then(|i| decks[i].anilist_id).or_else(|| searched.get(&e.name).copied());
            e.anilist = id.and_then(|id| anilist.get(&id)).cloned();
        }
        // Editions: entries sharing a deck are one work, led by the fullest one.
        let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
        for (i, e) in entries.iter().enumerate() {
            if let Some(d) = e.deck {
                groups.entry(d).or_default().push(i);
            }
        }
        for i in 0..entries.len() {
            entries[i].lead = i;
        }
        for members in groups.values() {
            let lead = *members
                .iter()
                .max_by(|&&a, &&b| {
                    let (x, y) = (&entries[a], &entries[b]);
                    x.volumes.cmp(&y.volumes).then(y.name.len().cmp(&x.name.len())).then(b.cmp(&a))
                })
                .expect("groups aren't empty");
            for &m in members {
                entries[m].lead = lead;
            }
        }
        Catalog { entries }
    }

    /// The names of a work's editions, the lead first (empty for a work with one).
    pub fn editions(&self, lead: usize) -> Vec<String> {
        let mut names: Vec<&Entry> = self.entries.iter().filter(|e| e.lead == lead).collect();
        if names.len() < 2 {
            return Vec::new();
        }
        names.sort_by_key(|e| (e.name != self.entries[lead].name, e.name.clone()));
        names.into_iter().map(|e| e.name.clone()).collect()
    }

    pub fn by_name(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn deck(id: i64, titles: &[&str], volumes: i64) -> Deck {
        Deck { id, titles: titles.iter().map(|t| t.to_string()).collect(), volumes, chars: 100_000, words: 40_000, ..Deck::default() }
    }

    #[test]
    fn normalises_titles() {
        assert_eq!(normalize("よつばと！"), normalize("よつばと!"));
        assert_eq!(normalize("ＣＬＡＮＮＡＤ"), "clannad");
        assert_eq!(normalize("SPY×FAMILY"), normalize("SPY×FAMILY "));
        assert_eq!(normalize("Kaguya-sama: Love is War"), "kaguyasamaloveiswar");
        assert_eq!(without_edition("Berserk (Upscaled)"), "Berserk");
        assert_eq!(without_edition("Slam Dunk [ スラムダンク ]"), "Slam Dunk");
    }

    #[test]
    fn matches_and_groups_editions() {
        let decks = vec![deck(1, &["ベルセルク", "Berserk"], 42), deck(2, &["よつばと！", "Yotsuba to!"], 15), deck(3, &["よつばと！"], 1)];
        let series = vec![
            json!({"name": "Berserk", "titles": {"native": "ベルセルク"}, "volume_count": 41, "total_pages": 9000, "total_chars": 900000}),
            json!({"name": "Berserk (Upscaled)", "titles": {"native": "ベルセルク"}, "volume_count": 42, "total_pages": 9100, "total_chars": 910000}),
            json!({"name": "Yotsuba to!", "titles": {"native": "よつばと!"}, "volume_count": 15}),
            json!({"name": "Not on jiten", "titles": {"native": "どこにもない"}, "volume_count": 2}),
            json!({"name": "Yotsuba to! (HD Scan)", "volume_count": 15}),
        ];
        let anilist = HashMap::from([(7, Media { id: 7, members: 5, ..Media::default() })]);
        let searched = HashMap::from([("Not on jiten".to_string(), 7)]);
        let c = Catalog::build(&series, &decks, &anilist, &searched);
        assert_eq!(c.entries[0].deck, Some(0));
        assert_eq!(c.entries[0].matched_by, Some("native"));
        // Two decks are called よつばと！: the one with 15 volumes.
        assert_eq!(c.entries[2].deck, Some(1));
        // No titles: the folder name, without its edition.
        assert_eq!((c.entries[4].deck, c.entries[4].matched_by), (Some(1), Some("folder")));
        assert_eq!(c.entries[3].deck, None);
        assert_eq!(c.entries[3].anilist.as_ref().map(|m| m.members), Some(5));
        // The fullest edition leads; the other follows it.
        assert_eq!((c.entries[0].lead, c.entries[1].lead), (1, 1));
        assert_eq!(c.editions(1), ["Berserk (Upscaled)", "Berserk"]);
        assert!(c.editions(3).is_empty());
        // Equal volumes: the shorter name leads.
        assert_eq!((c.entries[2].lead, c.entries[4].lead), (2, 2));
    }

    #[test]
    fn counts_new_words_a_page() {
        let d = Deck { coverage: Some(80.0), words: 40_000, chars: 100_000, ..Deck::default() };
        let e = Entry { pages: 200, chars: 20_000, ..Entry::default() };
        // 20% of 0.4 words a character × 100 characters a page.
        assert!((new_words_per_page(&e, &d).unwrap() - 8.0).abs() < 1e-9);
        assert_eq!(new_words_per_page(&e, &Deck { coverage: None, ..d }), None);
    }
}

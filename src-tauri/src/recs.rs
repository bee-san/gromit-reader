//! The catalog's suggestions: a taste profile from what you've read (Tidepool's
//! hours, your jiten list, manga read in Gromit), a difficulty target from the
//! same titles, and a score for each manga that the three "For you" picks come
//! from. The score's weights start from fixed priors and are learned from what
//! you open, add, read and dismiss.
//!
//! jiten tags visual novels, games, anime and manga with one shared tag set,
//! and rates them all on one 0–5 difficulty scale, which is what lets a visual
//! novel you spent 100 hours in say something about manga.

use crate::catalog::{normalize, Catalog, Entry};
use crate::jiten_manga::{AnchorDeck, Deck};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// How much each part of the score counts before anything is learned.
pub const PRIOR: Weights = Weights { taste: 0.45, similar: 0.20, fit: 0.25, quality: 0.10 };

/// How far past your level the target reaches, before anything is learned.
pub const STRETCH: f64 = 0.5;

/// Tags that say nothing about what a story is like.
const SKIP_TAGS: &[&str] = &["Not Originally JP"];

/// Taste and similarity are scaled by these, so a strong match is about 1.
const TASTE_SCALE: f64 = 0.35;
const SIMILAR_SCALE: f64 = 0.7;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Weights {
    pub taste: f64,
    pub similar: f64,
    pub fit: f64,
    pub quality: f64,
}

impl Weights {
    fn array(&self) -> [f64; 4] {
        [self.taste, self.similar, self.fit, self.quality]
    }
    fn from_array(a: [f64; 4]) -> Weights {
        Weights { taste: a[0], similar: a[1], fit: a[2], quality: a[3] }
    }
}

/// The four parts of a title's score, each about 0–1.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    /// Tags shared with your profile.
    pub taste: f64,
    /// How strongly jiten or AniList links it to something you read.
    pub similar: f64,
    /// How close its difficulty is to your target.
    pub fit: f64,
    /// AniList score, then members.
    pub quality: f64,
}

impl Parts {
    fn array(&self) -> [f64; 4] {
        [self.taste, self.similar, self.fit, self.quality]
    }
}

/// Where an anchor of the profile comes from.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Tidepool,
    JitenList,
    Gromit,
    NotForMe,
}

/// Something you read (or dismissed) that the profile is built from.
#[derive(Clone, Debug)]
pub struct Anchor {
    pub title: String,
    pub source: Source,
    pub hours: Option<f64>,
    /// The last day it was read, in days since 1970.
    pub last_day: Option<i64>,
    /// Its status on your jiten list.
    pub status: Option<i64>,
    pub deck: AnchorDeck,
}

/// Recent reading counts more: half as much after 180 days.
fn recency(day: Option<i64>, today: i64) -> f64 {
    match day {
        Some(d) => 0.5f64.powf((today - d).max(0) as f64 / 180.0),
        None => 0.7,
    }
}

/// An anchor's weight: log(1 + hours), faded by age; list titles a little; a
/// title you dismissed counts against its tags.
pub fn anchor_weight(a: &Anchor, today: i64) -> f64 {
    match a.source {
        Source::Tidepool | Source::Gromit => {
            let w = (1.0 + a.hours.unwrap_or(0.0)).ln() * (0.35 + 0.65 * recency(a.last_day, today));
            if a.status == Some(2) { w * 1.15 } else { w }
        }
        // jiten's DeckStatus: 1 planning, 2 ongoing, 3 completed, 4 dropped, 5 paused.
        Source::JitenList => match a.status {
            Some(1) => 0.6,
            Some(2) => 1.2,
            Some(3) => 1.4,
            Some(4) => -0.8,
            Some(5) => 0.5,
            _ => 0.4,
        },
        Source::NotForMe => -1.0,
    }
}

pub type Vector = HashMap<String, f64>;

/// jiten's genre names (its Genre enum).
pub fn genre_name(id: i64) -> &'static str {
    match id {
        1 => "Action",
        2 => "Adventure",
        3 => "Comedy",
        4 => "Drama",
        5 => "Ecchi",
        6 => "Fantasy",
        7 => "Horror",
        8 => "Mecha",
        9 => "Music",
        10 => "Mystery",
        11 => "Psychological",
        12 => "Romance",
        13 => "Sci-Fi",
        14 => "Slice of Life",
        15 => "Sports",
        16 => "Supernatural",
        17 => "Thriller",
        18 => "Adult",
        _ => "Other",
    }
}

/// Tags weighted by how rare they are among jiten's manga: Male Protagonist is
/// everywhere, Island isn't.
pub struct Space {
    idf: HashMap<String, f64>,
    unseen: f64,
}

impl Space {
    pub fn new(decks: &[Deck]) -> Space {
        let mut df: HashMap<&str, usize> = HashMap::new();
        for d in decks {
            for (t, _) in &d.tags {
                *df.entry(t.as_str()).or_default() += 1;
            }
        }
        let n = decks.len().max(2) as f64;
        Space {
            idf: df.into_iter().map(|(t, c)| (t.to_string(), (n / (1.0 + c as f64)).ln() + 0.2)).collect(),
            unseen: n.ln() + 0.2,
        }
    }

    pub fn vector(&self, tags: &[(String, i64)], genres: &[i64]) -> Vector {
        let mut v = Vector::new();
        for (t, pct) in tags {
            if SKIP_TAGS.contains(&t.as_str()) {
                continue;
            }
            v.insert(format!("t:{t}"), (*pct as f64 / 100.0) * self.idf.get(t).copied().unwrap_or(self.unseen));
        }
        for g in genres {
            v.insert(format!("g:{g}"), 0.8);
        }
        v
    }
}

pub fn cosine(a: &Vector, b: &Vector) -> f64 {
    let dot: f64 = a.iter().map(|(k, x)| x * b.get(k).copied().unwrap_or(0.0)).sum();
    let na = a.values().map(|x| x * x).sum::<f64>().sqrt();
    let nb = b.values().map(|x| x * x).sum::<f64>().sqrt();
    if na > 0.0 && nb > 0.0 { dot / (na * nb) } else { 0.0 }
}

/// A bell around the target, twice as strict above it as below.
pub fn fit(difficulty: f64, target: f64) -> f64 {
    let sigma = if difficulty > target { 0.45 } else { 0.9 };
    (-(difficulty - target).powi(2) / (2.0 * sigma * sigma)).exp()
}

/// AniList's score through a logistic curve, plus a little for members.
pub fn quality(score: Option<f64>, members: Option<i64>) -> f64 {
    let q = (score.unwrap_or(65.0) - 70.0) / 10.0;
    let loved = 1.0 / (1.0 + (-q).exp());
    let known = ((1.0 + members.unwrap_or(0).max(0) as f64).log10() / 5.3).min(1.0);
    0.7 * loved + 0.3 * known
}

/// Difficulty relative to your level.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Band {
    /// At or below your level.
    Easy,
    /// Above it, up to a little past the target.
    Stretch,
    Hard,
}

/// What a pick's reason line names.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Because {
    pub title: String,
    pub source: Source,
    pub hours: Option<f64>,
    pub media_type: i64,
    /// jiten or AniList list it among titles like that one.
    pub similar: bool,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    /// The catalog series (the work's lead edition).
    pub series: String,
    /// best, also or different.
    pub slot: &'static str,
    pub score: f64,
    pub parts: Parts,
    pub band: Option<Band>,
    pub because: Option<Because>,
    /// Tags it shares with that anchor; for "different", its own strongest tags.
    pub tags: Vec<String>,
}

/// Your profile and what the score needs.
pub struct Model {
    pub weights: Weights,
    pub level: f64,
    pub stretch: f64,
    pub target: f64,
    pub profile: Vector,
    /// Anchors with their weights and vectors.
    pub anchors: Vec<(Anchor, f64, Vector)>,
    /// Deck → (strength, the anchor it comes from).
    pub edges: HashMap<i64, (f64, usize)>,
}

impl Model {
    /// `recommended`: manga decks AniList members recommend from an anchor's
    /// deck, best first.
    pub fn new(anchors: Vec<Anchor>, space: &Space, today: i64, weights: Weights, stretch: f64, recommended: &HashMap<i64, Vec<i64>>) -> Model {
        let anchors: Vec<(Anchor, f64, Vector)> = anchors
            .into_iter()
            .map(|a| {
                let w = anchor_weight(&a, today);
                let v = space.vector(&a.deck.tags, &a.deck.genres);
                (a, w, v)
            })
            .filter(|(_, w, v)| *w != 0.0 && !v.is_empty())
            .collect();
        let mut profile = Vector::new();
        for (_, w, v) in &anchors {
            for (k, x) in v {
                *profile.entry(k.clone()).or_default() += w * x;
            }
        }
        // Your level: the difficulty of what you read, recent and long reads counting most.
        let (mut sum, mut total) = (0.0, 0.0);
        for (a, w, _) in anchors.iter().filter(|(_, w, _)| *w > 0.0) {
            if let Some(d) = a.deck.difficulty {
                let k = w * (0.3 + recency(a.last_day, today));
                sum += d * k;
                total += k;
            }
        }
        let level = if total > 0.0 { sum / total } else { 2.0 };
        let wmax = anchors.iter().map(|(_, w, _)| *w).fold(0.0, f64::max);
        let mut edges: HashMap<i64, (f64, usize)> = HashMap::new();
        let mut link = |deck: i64, strength: f64, from: usize| {
            if edges.get(&deck).is_none_or(|e| strength > e.0) {
                edges.insert(deck, (strength, from));
            }
        };
        for (i, (a, w, _)) in anchors.iter().enumerate() {
            if *w <= 0.0 || wmax <= 0.0 {
                continue;
            }
            for (deck, sim) in a.deck.similar.iter().flatten() {
                link(*deck, sim * w / wmax, i);
            }
            for (rank, deck) in recommended.get(&a.deck.id).into_iter().flatten().enumerate() {
                link(*deck, 0.6 * 0.9f64.powi(rank as i32) * w / wmax, i);
            }
        }
        Model { weights, level, stretch, target: level + stretch, profile, anchors, edges }
    }

    pub fn parts(&self, entry: &Entry, deck: &Deck, space: &Space) -> Parts {
        let v = space.vector(&deck.tags, &deck.genres);
        let members = entry.anilist.as_ref().map(|m| m.members);
        let score = entry.score.or_else(|| entry.anilist.as_ref().and_then(|m| m.mean_score).map(|s| s as f64));
        Parts {
            taste: cosine(&self.profile, &v).max(0.0) / TASTE_SCALE,
            similar: self.edges.get(&deck.id).map(|e| e.0).unwrap_or(0.0) / SIMILAR_SCALE,
            fit: deck.difficulty.map(|d| fit(d, self.target)).unwrap_or(0.0),
            quality: quality(score, members),
        }
    }

    pub fn score(&self, p: &Parts) -> f64 {
        let w = self.weights.array();
        p.array().iter().zip(w).map(|(x, w)| x * w).sum()
    }

    pub fn band(&self, difficulty: Option<f64>) -> Option<Band> {
        let d = difficulty?;
        Some(if d <= self.level {
            Band::Easy
        } else if d <= self.target + 0.25 {
            Band::Stretch
        } else {
            Band::Hard
        })
    }

    /// The anchor that best explains a deck, and the tags they share.
    pub fn explain(&self, deck: &Deck, space: &Space) -> (Option<Because>, Vec<String>) {
        let v = space.vector(&deck.tags, &deck.genres);
        let edge = self.edges.get(&deck.id);
        let best = edge.map(|e| e.1).or_else(|| {
            self.anchors
                .iter()
                .enumerate()
                .filter(|(_, (_, w, _))| *w > 0.0)
                .map(|(i, (_, w, av))| (i, w * cosine(av, &v)))
                .filter(|(_, s)| *s > 0.0)
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        });
        let Some(i) = best else { return (None, Vec::new()) };
        let (a, _, av) = &self.anchors[i];
        let mut shared: Vec<(&String, f64)> = v.iter().map(|(k, x)| (k, x * av.get(k).copied().unwrap_or(0.0))).filter(|(_, s)| *s > 0.0).collect();
        shared.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(y.0)));
        // A genre and a tag can share a name (Music): name it once.
        let mut tags: Vec<String> = Vec::new();
        for (k, _) in shared {
            let name = label(k);
            if !tags.contains(&name) {
                tags.push(name);
            }
            if tags.len() == 3 {
                break;
            }
        }
        let because = Because {
            title: if a.deck.title.is_empty() { a.title.clone() } else { a.deck.title.clone() },
            source: a.source,
            hours: a.hours,
            media_type: a.deck.media_type,
            similar: edge.is_some(),
        };
        (Some(because), tags)
    }

    /// Three picks: the two best scores, kept apart by their tags and never two
    /// from one franchise, and the best-loved title at the right difficulty that
    /// shares little with your profile. `offset` pages through further picks.
    pub fn picks(&self, catalog: &Catalog, decks: &[Deck], space: &Space, excluded: &dyn Fn(&Entry) -> bool, offset: usize) -> Vec<Pick> {
        struct Candidate<'a> {
            entry: &'a Entry,
            deck: &'a Deck,
            parts: Parts,
            score: f64,
            tags: HashSet<String>,
        }
        let mut candidates: Vec<Candidate> = catalog
            .entries
            .iter()
            .enumerate()
            .filter(|(i, e)| e.lead == *i && !excluded(e))
            .filter_map(|(_, e)| {
                let deck = &decks[e.deck?];
                deck.difficulty?;
                let parts = self.parts(e, deck, space);
                let tags = deck.tags.iter().filter(|(_, p)| *p >= 40).map(|(t, _)| t.clone()).chain(deck.genres.iter().map(|g| format!("g:{g}"))).collect();
                Some(Candidate { entry: e, deck, parts, score: self.score(&parts), tags })
            })
            .collect();
        candidates.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.entry.name.cmp(&b.entry.name)));
        let franchise = |e: &Entry| normalize(if e.native.is_empty() { &e.name } else { &e.native }).chars().take(4).collect::<String>();
        let jaccard = |a: &HashSet<String>, b: &HashSet<String>| {
            let shared = a.intersection(b).count() as f64;
            let union = (a.len() + b.len()) as f64 - shared;
            if union > 0.0 { shared / union } else { 0.0 }
        };
        let pool: Vec<&Candidate> = candidates.iter().skip(offset).take(70).collect();
        let top = pool.first().map(|c| c.score).filter(|s| *s > 0.0).unwrap_or(1.0);
        let mut chosen: Vec<&Candidate> = Vec::new();
        while chosen.len() < 2 {
            let next = pool
                .iter()
                .filter(|c| !chosen.iter().any(|p| std::ptr::eq(*p, **c) || franchise(p.entry) == franchise(c.entry)))
                .map(|c| {
                    let overlap = chosen.iter().map(|p| jaccard(&c.tags, &p.tags)).fold(0.0, f64::max);
                    (*c, 0.75 * c.score / top - 0.5 * overlap)
                })
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.entry.name.cmp(&a.0.entry.name)));
            match next {
                Some((c, _)) => chosen.push(c),
                None => break,
            }
        }
        let mut out: Vec<Pick> = chosen
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let (because, tags) = self.explain(c.deck, space);
                Pick {
                    series: c.entry.name.clone(),
                    slot: if k == 0 { "best" } else { "also" },
                    score: c.score,
                    parts: c.parts,
                    band: self.band(c.deck.difficulty),
                    because,
                    tags,
                }
            })
            .collect();
        // Something different: well loved, the right difficulty, little like your profile.
        let reach = |c: &Candidate| {
            let members = c.entry.anilist.as_ref().map(|m| m.members).unwrap_or(0);
            c.parts.quality + c.parts.fit + 0.3 * (1.0 + members as f64).log10() / 5.3
        };
        let mut different: Vec<&Candidate> = candidates
            .iter()
            .filter(|c| c.parts.taste < 0.12 / TASTE_SCALE && c.parts.fit > 0.7 && c.parts.quality > 0.75)
            .filter(|c| !chosen.iter().any(|p| std::ptr::eq(*p, *c) || franchise(p.entry) == franchise(c.entry)))
            .collect();
        different.sort_by(|a, b| reach(b).total_cmp(&reach(a)).then(a.entry.name.cmp(&b.entry.name)));
        if !different.is_empty() {
            let c = different[(offset / 3) % different.len()];
            out.push(Pick {
                series: c.entry.name.clone(),
                slot: "different",
                score: c.score,
                parts: c.parts,
                band: self.band(c.deck.difficulty),
                because: None,
                tags: c.deck.tags.iter().take(3).map(|(t, _)| t.clone()).collect(),
            });
        }
        out
    }
}

/// A profile key as people read it: a tag's name, or a genre's.
fn label(key: &str) -> String {
    match key.split_once(':') {
        Some(("g", id)) => genre_name(id.parse().unwrap_or(0)).to_string(),
        Some((_, name)) => name.to_string(),
        None => key.to_string(),
    }
}

/// The strongest parts of the profile, for Settings.
pub fn top_of_profile(profile: &Vector, n: usize) -> Vec<(String, f64)> {
    let mut v: Vec<(&String, &f64)> = profile.iter().filter(|(_, x)| **x > 0.0).collect();
    v.sort_by(|a, b| b.1.total_cmp(a.1).then(a.0.cmp(b.0)));
    v.into_iter().take(n).map(|(k, x)| (label(k), *x)).collect()
}

// ---- learning ---------------------------------------------------------------

/// One pick and what came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Example {
    pub parts: Parts,
    /// 1 you took it up, 0 you didn't.
    pub label: f64,
    /// How much the outcome says (finishing a volume says more than opening).
    pub weight: f64,
    /// It was harder than the target when shown.
    pub harder: bool,
}

/// What a series shown as a pick led to, from the strongest signal down.
pub struct Outcome {
    pub dismissed: bool,
    pub finished: bool,
    pub pages: i64,
    pub added: bool,
    pub opened: bool,
    /// Days it was shown.
    pub days_shown: i64,
}

/// The label and weight an outcome gives, or none yet.
pub fn label_of(o: &Outcome) -> Option<(f64, f64)> {
    if o.dismissed {
        Some((0.0, 1.0))
    } else if o.finished {
        Some((1.0, 2.0))
    } else if o.pages >= 20 || o.added {
        Some((1.0, 1.0))
    } else if o.opened {
        Some((1.0, 0.3))
    } else if o.days_shown >= 3 {
        Some((0.0, 0.3))
    } else {
        None
    }
}

/// Logistic regression on the four parts, pulled toward the prior: a handful of
/// examples nudge the weights, a few hundred decide them. Returns weights that
/// add up to 1, as the prior does.
pub fn train(examples: &[Example], prior: Weights) -> Weights {
    if examples.is_empty() {
        return prior;
    }
    const SCALE: f64 = 4.0; // weights → logits
    const PULL: f64 = 3.0; // how hard the prior holds
    let w0 = prior.array();
    let (mut w, mut b) = (w0, 0.0);
    let total: f64 = examples.iter().map(|e| e.weight).sum();
    let rate = 0.5 / (1.0 + total);
    for _ in 0..600 {
        let mut gw = [0.0; 4];
        let mut gb = 0.0;
        for e in examples {
            let x = e.parts.array();
            let z = b + SCALE * x.iter().zip(w).map(|(x, w)| x * w).sum::<f64>();
            let err = (1.0 / (1.0 + (-z).exp()) - e.label) * e.weight;
            for i in 0..4 {
                gw[i] += err * SCALE * x[i];
            }
            gb += err;
        }
        for i in 0..4 {
            gw[i] += 2.0 * PULL * (w[i] - w0[i]);
            w[i] = (w[i] - rate * gw[i]).clamp(0.0, 2.0);
        }
        b -= rate * gb;
    }
    let sum: f64 = w.iter().sum();
    if sum <= 0.0 {
        return prior;
    }
    Weights::from_array(w.map(|x| x / sum))
}

/// The stretch, learned: picks harder than the target that you took up push it
/// out, harder ones you dismissed pull it in.
pub fn learned_stretch(examples: &[Example]) -> f64 {
    let shift: f64 = examples
        .iter()
        .filter(|e| e.harder)
        .map(|e| if e.label > 0.5 { 0.1 * e.weight.min(1.0) } else if e.weight >= 1.0 { -0.05 } else { 0.0 })
        .sum();
    (STRETCH + shift).clamp(0.2, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anilist::Media;
    use serde_json::json;

    fn deck(id: i64, title: &str, difficulty: f64, tags: &[(&str, i64)], genres: &[i64]) -> Deck {
        Deck {
            id,
            titles: vec![title.to_string()],
            difficulty: Some(difficulty),
            tags: tags.iter().map(|(t, p)| (t.to_string(), *p)).collect(),
            genres: genres.to_vec(),
            volumes: 1,
            ..Deck::default()
        }
    }

    fn anchor(title: &str, hours: f64, day: i64, difficulty: f64, tags: &[(&str, i64)], genres: &[i64]) -> Anchor {
        Anchor {
            title: title.into(),
            source: Source::Tidepool,
            hours: Some(hours),
            last_day: Some(day),
            status: None,
            deck: AnchorDeck {
                id: 9000 + hours as i64,
                title: title.into(),
                media_type: 7,
                difficulty: Some(difficulty),
                tags: tags.iter().map(|(t, p)| (t.to_string(), *p)).collect(),
                genres: genres.to_vec(),
                ..AnchorDeck::default()
            },
        }
    }

    #[test]
    fn fit_is_stricter_above_the_target() {
        assert_eq!(fit(2.0, 2.0), 1.0);
        assert!(fit(2.5, 2.0) < fit(1.5, 2.0));
        assert!(quality(Some(90.0), Some(100_000)) > quality(Some(60.0), Some(100)));
    }

    #[test]
    fn weights_recent_long_reads_most() {
        let today = 20_400;
        let a = anchor("old", 100.0, today - 720, 2.0, &[], &[]);
        let b = anchor("new", 100.0, today, 2.0, &[], &[]);
        assert!(anchor_weight(&b, today) > anchor_weight(&a, today));
        let dropped = Anchor { source: Source::JitenList, status: Some(4), ..a.clone() };
        assert!(anchor_weight(&dropped, today) < 0.0);
    }

    fn catalog_of(decks: &[Deck]) -> Catalog {
        let series: Vec<_> = decks
            .iter()
            .map(|d| json!({"name": d.titles[0], "titles": {"native": d.titles[0]}, "volume_count": 1, "community": {"score": 80.0}}))
            .collect();
        let mut c = Catalog::build(&series, decks, &HashMap::new(), &HashMap::new());
        for e in &mut c.entries {
            e.anilist = Some(Media { members: 50_000, ..Media::default() });
        }
        c
    }

    #[test]
    fn picks_follow_taste_and_keep_apart() {
        let today = 20_400;
        let decks = vec![
            deck(1, "おんがく", 2.3, &[("Music", 90), ("School", 60)], &[3, 9]),
            deck(2, "おんがく二", 2.4, &[("Music", 85), ("School", 60)], &[3, 9]),
            deck(3, "たべもの", 2.2, &[("Food", 90), ("Family", 60)], &[14]),
            deck(4, "せんそう", 2.3, &[("War", 90), ("Military", 80)], &[1]),
            deck(5, "むずかしい", 4.4, &[("Music", 90)], &[9]),
        ];
        let space = Space::new(&decks);
        let anchors = vec![
            anchor("バンドのVN", 100.0, today, 1.9, &[("Music", 100), ("School", 50)], &[9]),
            anchor("ごはんのVN", 40.0, today, 1.8, &[("Food", 100), ("Family", 70)], &[14]),
        ];
        let model = Model::new(anchors, &space, today, PRIOR, STRETCH, &HashMap::new());
        assert!((model.level - 1.86).abs() < 0.05, "level {}", model.level);
        let catalog = catalog_of(&decks);
        let picks = model.picks(&catalog, &decks, &space, &|_| false, 0);
        // A music manga and the food one; never the second music one beside the first.
        let two: HashSet<&str> = picks[..2].iter().map(|p| p.series.as_str()).collect();
        assert_eq!(two, HashSet::from(["おんがく", "たべもの"]));
        let music = picks.iter().find(|p| p.series == "おんがく").unwrap();
        assert_eq!(music.because.as_ref().unwrap().title, "バンドのVN");
        assert_eq!(music.tags, ["Music", "School"]);
        // Something different: unlike the profile, at the right difficulty, well loved.
        assert_eq!(picks.get(2).map(|p| (p.series.as_str(), p.slot)), Some(("せんそう", "different")));
        // Too hard for the target: a hard band and a poor fit.
        assert_eq!(model.band(Some(4.4)), Some(Band::Hard));
        assert_eq!(model.band(Some(1.0)), Some(Band::Easy));
        // Excluded titles never come up.
        let picks = model.picks(&catalog, &decks, &space, &|e| e.name == "おんがく", 0);
        assert!(picks.iter().all(|p| p.series != "おんがく"));
    }

    #[test]
    fn learns_from_outcomes() {
        let liked = Parts { taste: 1.0, similar: 0.0, fit: 0.5, quality: 0.5 };
        let ignored = Parts { taste: 0.1, similar: 0.0, fit: 0.5, quality: 0.9 };
        assert_eq!(train(&[], PRIOR), PRIOR);
        let mut examples = Vec::new();
        for _ in 0..30 {
            examples.push(Example { parts: liked, label: 1.0, weight: 1.0, harder: true });
            examples.push(Example { parts: ignored, label: 0.0, weight: 1.0, harder: false });
        }
        let w = train(&examples, PRIOR);
        assert!(w.taste > PRIOR.taste, "{w:?}");
        assert!(w.quality < PRIOR.quality, "{w:?}");
        assert!((w.taste + w.similar + w.fit + w.quality - 1.0).abs() < 1e-9);
        assert!(learned_stretch(&examples) > STRETCH);
        assert_eq!(label_of(&Outcome { dismissed: false, finished: false, pages: 0, added: false, opened: false, days_shown: 1 }), None);
        assert_eq!(label_of(&Outcome { dismissed: true, finished: true, pages: 99, added: true, opened: true, days_shown: 9 }), Some((0.0, 1.0)));
        assert_eq!(label_of(&Outcome { dismissed: false, finished: false, pages: 25, added: false, opened: true, days_shown: 1 }), Some((1.0, 1.0)));
    }
}

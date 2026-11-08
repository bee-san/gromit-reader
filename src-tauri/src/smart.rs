//! Smart downloads, as Netflix has them. Given room on this PC, Gromit keeps
//! the next volumes of the manga you're reading, and the first volume of the
//! catalog's For you picks, downloaded from mokuro.moe before you need them.
//! Volumes it fetched that you've finished are the first to make room for new
//! ones; volumes you added yourself are never touched and don't use the room.
//!
//! This file is the plan: what to keep, fetch and clear, from what's wanted
//! and what's here. backend.rs gathers those and carries the plan out.

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// Volumes kept ready after the furthest you've opened in a series.
pub const AHEAD: usize = 5;
/// …while you're still trying a series (less than half into the first volume you opened).
pub const AHEAD_TRYING: usize = 1;
/// For you picks whose first volume is downloaded, three to a round.
pub const PICKS: usize = 9;
const PICKS_PER_ROUND: usize = 3;
/// A series counts as one you're reading for this long after you last opened it.
pub const READING_DAYS: i64 = 60;
/// A volume you've finished isn't cleared until it's gone unopened this long (you may look back).
pub const FINISHED_GRACE_MS: i64 = 24 * 60 * 60 * 1000;
/// Bytes a page takes, until volumes on this PC say otherwise.
pub const BYTES_PER_PAGE: u64 = 450_000;
/// A download that failed isn't tried again for this long.
pub const RETRY_AFTER_MS: i64 = 6 * 60 * 60 * 1000;

/// A mokuro.moe volume.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub series: String,
    pub volume: String,
}

impl Key {
    pub fn new(series: &str, volume: &str) -> Self {
        Self { series: series.to_string(), volume: volume.to_string() }
    }
}

/// Why a volume is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    /// Gromit fetched it and you're partway through it: kept, whatever the room.
    Reading,
    /// Ahead of you in a series you're reading.
    Next,
    /// The first volume of a For you pick.
    Pick,
    /// Fetched earlier and still unopened, though no longer among what's wanted.
    Earlier,
    /// Fetched by Gromit, and you've finished it.
    Finished,
}

impl Why {
    /// As kept in the smart_volumes table.
    pub fn reason(self) -> &'static str {
        match self {
            Why::Pick => "pick",
            _ => "next",
        }
    }
}

/// A volume that could be kept.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub key: Key,
    /// Its size: real when it's here (or has been), else estimated from its pages.
    pub bytes: u64,
    /// Its files are on this PC, or on their way as your own download.
    pub here: bool,
    /// Gromit fetched it (or is fetching it): it uses the room and may be cleared.
    pub smart: bool,
}

/// A series you're reading: the volumes after the furthest you've opened, as many as are wanted ahead.
#[derive(Clone, Debug, Default)]
pub struct Reading {
    pub next: Vec<Candidate>,
}

/// A volume Gromit fetched that's on this PC.
#[derive(Clone, Debug)]
pub struct Held {
    pub candidate: Candidate,
    /// You've opened it and not finished it (or finished it only just).
    pub reading: bool,
    pub finished: bool,
    /// Not dismissed from For you since.
    pub wanted: bool,
}

/// A volume the plan keeps.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub series: String,
    pub volume: String,
    pub why: Why,
    pub bytes: u64,
    pub here: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    /// Gromit's volumes to keep or fetch, most wanted first.
    pub keep: Vec<Kept>,
    /// Volumes to download, in that order.
    pub fetch: Vec<(Key, Why)>,
    /// Gromit's volumes on this PC to remove, to make room or because they're no longer wanted.
    pub clear: Vec<Key>,
    /// The room the kept volumes take once the downloads are done.
    pub used: u64,
    /// Volumes wanted that there isn't room for.
    pub waiting: usize,
}

impl Plan {
    pub fn keeps(&self, key: &Key) -> bool {
        self.keep.iter().any(|k| k.series == key.series && k.volume == key.volume)
    }
}

/// What to keep in `budget` bytes. In order: the volumes of Gromit's you're
/// partway through; then rounds of the next volume of each series you're
/// reading (most recently read first) and three picks, then the volume after
/// that and three more picks, and so on; then earlier downloads still
/// unopened; and last, what you've finished. The first that doesn't fit ends
/// it, so nothing jumps ahead of something wanted more.
pub fn plan(reading: &[Reading], picks: &[Candidate], held: &[Held], budget: u64) -> Plan {
    let mut order: Vec<(&Candidate, Why)> = Vec::new();
    for h in held.iter().filter(|h| h.reading) {
        order.push((&h.candidate, Why::Reading));
    }
    let picks = &picks[..picks.len().min(PICKS)];
    let rounds = reading.iter().map(|r| r.next.len()).max().unwrap_or(0).max(picks.len().div_ceil(PICKS_PER_ROUND));
    for depth in 0..rounds {
        for r in reading {
            if let Some(c) = r.next.get(depth) {
                order.push((c, Why::Next));
            }
        }
        for p in picks.iter().skip(depth * PICKS_PER_ROUND).take(PICKS_PER_ROUND) {
            order.push((p, Why::Pick));
        }
    }
    for h in held.iter().filter(|h| !h.reading && !h.finished && h.wanted) {
        order.push((&h.candidate, Why::Earlier));
    }
    for h in held.iter().filter(|h| !h.reading && h.finished && h.wanted) {
        order.push((&h.candidate, Why::Finished));
    }

    let mut out = Plan::default();
    let mut seen: HashSet<&Key> = HashSet::new();
    let mut full = false;
    for (c, why) in order {
        if !seen.insert(&c.key) {
            continue;
        }
        // Your own: here already (or coming), and none of the room's business.
        if c.here && !c.smart {
            continue;
        }
        let pinned = why == Why::Reading;
        if !pinned && (full || out.used + c.bytes > budget) {
            full = true;
            if matches!(why, Why::Next | Why::Pick) && !c.here {
                out.waiting += 1;
            }
            continue;
        }
        out.used += c.bytes;
        out.keep.push(Kept { series: c.key.series.clone(), volume: c.key.volume.clone(), why, bytes: c.bytes, here: c.here });
        if !c.here {
            out.fetch.push((c.key.clone(), why));
        }
    }
    for h in held {
        if !out.keeps(&h.candidate.key) {
            out.clear.push(h.candidate.key.clone());
        }
    }
    out
}

/// The smart-download thread's doorbell, what it last did, and what it has learned this session.
#[derive(Default)]
pub struct Runner {
    rung: Mutex<bool>,
    bell: Condvar,
    /// The last run's outcome, for Settings and the library.
    pub report: Mutex<Option<Report>>,
    /// Volumes' real sizes, once seen, so a wrong estimate isn't trusted twice.
    pub sizes: Mutex<HashMap<Key, u64>>,
    /// Downloads that failed, and when.
    pub failed: Mutex<HashMap<Key, i64>>,
    /// A run is under way.
    pub running: Mutex<bool>,
}

impl Runner {
    /// Asks for a run soon (something changed: a setting, a volume opened or finished).
    pub fn wake(&self) {
        if let Ok(mut rung) = self.rung.lock() {
            *rung = true;
            self.bell.notify_all();
        }
    }

    /// Waits up to `timeout` for a wake; true if one came.
    pub fn wait(&self, timeout: Duration) -> bool {
        let Ok(rung) = self.rung.lock() else { return false };
        let Ok((mut rung, _)) = self.bell.wait_timeout_while(rung, timeout, |r| !*r) else { return false };
        std::mem::take(&mut *rung)
    }
}

/// What a run decided, as Settings shows it.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub ran_at: i64,
    pub budget: u64,
    /// The room Gromit's volumes use now.
    pub used: u64,
    /// …and will once the downloads are done.
    pub planned: u64,
    pub waiting: usize,
    /// For you picks were ready (they need jiten.moe's data, fetched when the catalog is opened).
    pub picks_ready: bool,
    pub items: Vec<ReportItem>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportItem {
    pub series: String,
    pub volume: String,
    /// Its title in the library.
    pub title: String,
    pub why: Why,
    /// What it was fetched for: next (a series you're reading) or pick (For you).
    pub reason: &'static str,
    pub bytes: u64,
    pub here: bool,
    pub book_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1_000_000;

    fn c(series: &str, volume: &str, bytes: u64, here: bool, smart: bool) -> Candidate {
        Candidate { key: Key::new(series, volume), bytes, here, smart }
    }

    fn held(series: &str, volume: &str, bytes: u64, reading: bool, finished: bool) -> Held {
        Held { candidate: c(series, volume, bytes, true, true), reading, finished, wanted: true }
    }

    fn names(keys: &[(Key, Why)]) -> Vec<String> {
        keys.iter().map(|(k, _)| format!("{} {}", k.series, k.volume)).collect()
    }

    #[test]
    fn takes_rounds_of_next_volumes_and_picks() {
        let reading = vec![
            Reading { next: vec![c("A", "2", 100 * MB, false, false), c("A", "3", 100 * MB, false, false)] },
            Reading { next: vec![c("B", "5", 100 * MB, false, false)] },
        ];
        let picks: Vec<Candidate> = ["P", "Q", "R", "S"].iter().map(|s| c(s, "1", 100 * MB, false, false)).collect();
        let plan = plan(&reading, &picks, &[], 700 * MB);
        assert_eq!(names(&plan.fetch), ["A 2", "B 5", "P 1", "Q 1", "R 1", "A 3", "S 1"]);
        assert_eq!(plan.used, 700 * MB);
        assert_eq!(plan.waiting, 0);

        // Less room: the first that doesn't fit ends it, and the rest wait.
        let plan = super::plan(&reading, &picks, &[], 250 * MB);
        assert_eq!(names(&plan.fetch), ["A 2", "B 5"]);
        assert_eq!(plan.waiting, 5);
    }

    #[test]
    fn your_own_volumes_use_no_room() {
        // A 2 is yours (here, not Gromit's): it's skipped, and A 3 is next.
        let reading = vec![Reading { next: vec![c("A", "2", 100 * MB, true, false), c("A", "3", 100 * MB, false, false)] }];
        let plan = plan(&reading, &[], &[], 100 * MB);
        assert_eq!(names(&plan.fetch), ["A 3"]);
        assert!(plan.clear.is_empty());
    }

    #[test]
    fn finished_volumes_make_room_first() {
        // A 1 finished, A 2 being read; A 3 and A 4 wanted. Only three fit.
        let held = vec![held("A", "1", 100 * MB, false, true), held("A", "2", 100 * MB, true, false)];
        let reading = vec![Reading { next: vec![c("A", "3", 100 * MB, false, false), c("A", "4", 100 * MB, false, false)] }];
        let plan = plan(&reading, &[], &held, 300 * MB);
        assert_eq!(names(&plan.fetch), ["A 3", "A 4"]);
        assert_eq!(plan.clear, vec![Key::new("A", "1")]);
        // With room to spare, it stays.
        let plan = super::plan(&reading, &[], &held, 400 * MB);
        assert!(plan.clear.is_empty());
    }

    #[test]
    fn what_you_are_reading_stays_whatever_the_room() {
        let held = vec![held("A", "2", 300 * MB, true, false)];
        let reading = vec![Reading { next: vec![c("A", "3", 100 * MB, false, false)] }];
        let plan = plan(&reading, &[], &held, 200 * MB);
        assert!(plan.clear.is_empty());
        assert!(plan.fetch.is_empty());
        assert_eq!(plan.waiting, 1);
    }

    #[test]
    fn earlier_picks_stay_until_room_is_needed_and_dismissed_ones_go() {
        let mut old = held("Old", "1", 100 * MB, false, false);
        let picks = vec![c("New", "1", 100 * MB, false, false)];
        let plan = plan(&[], &picks, std::slice::from_ref(&old), 200 * MB);
        assert_eq!(names(&plan.fetch), ["New 1"]);
        assert!(plan.clear.is_empty());
        assert_eq!(plan.keep.iter().map(|k| k.why).collect::<Vec<_>>(), [Why::Pick, Why::Earlier]);
        // No room for both: the new pick comes first.
        let plan = super::plan(&[], &picks, std::slice::from_ref(&old), 150 * MB);
        assert_eq!(plan.clear, vec![Key::new("Old", "1")]);
        // Dismissed: gone, room or not.
        old.wanted = false;
        let plan = super::plan(&[], &[], &[old], 1000 * MB);
        assert_eq!(plan.clear, vec![Key::new("Old", "1")]);
    }

    #[test]
    fn a_download_under_way_is_kept_not_fetched_twice() {
        // B 2 is Gromit's and on its way (not here): kept, still listed to fetch (the queue ignores repeats).
        let reading = vec![Reading { next: vec![c("B", "2", 100 * MB, false, true)] }];
        let plan = plan(&reading, &[], &[], 100 * MB);
        assert!(plan.keeps(&Key::new("B", "2")));
        assert_eq!(names(&plan.fetch), ["B 2"]);
    }

    #[test]
    fn a_volume_wanted_twice_counts_once() {
        let reading = vec![Reading { next: vec![c("A", "2", 100 * MB, false, false)] }];
        let picks = vec![c("A", "2", 100 * MB, false, false)];
        let plan = plan(&reading, &picks, &[], 1000 * MB);
        assert_eq!(names(&plan.fetch), ["A 2"]);
        assert_eq!(plan.used, 100 * MB);
    }

    #[test]
    fn the_doorbell_rings_once() {
        let runner = Runner::default();
        assert!(!runner.wait(Duration::from_millis(1)));
        runner.wake();
        assert!(runner.wait(Duration::from_millis(1)));
        assert!(!runner.wait(Duration::from_millis(1)));
    }
}

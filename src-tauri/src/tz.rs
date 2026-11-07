//! The reader's time zone, for grouping reading into local days. The
//! frontend measures it (the backend has no time-zone database): the UTC
//! offsets the zone has had over the last few years and when each began, so
//! a page read last winter falls on the date it had then, even though
//! daylight saving has moved the offset since.

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// (from Unix ms, minutes east of UTC), oldest first; the first applies to everything before the second.
    changes: Vec<(i64, i64)>,
}

impl Zone {
    pub fn fixed(offset_min: i64) -> Self {
        Self { changes: vec![(i64::MIN, offset_min)] }
    }

    /// From a command's arguments: `tz` as [[fromMs, offsetMin], …], or else `tzOffsetMin`, or UTC.
    pub fn from_args(a: &Value) -> Self {
        let mut changes: Vec<(i64, i64)> = a
            .get("tz")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|c| Some((c.get(0)?.as_f64()? as i64, c.get(1)?.as_f64()? as i64)))
                    .filter(|(_, o)| o.abs() <= 18 * 60)
                    .collect()
            })
            .unwrap_or_default();
        if changes.is_empty() {
            return Self::fixed(a.get("tzOffsetMin").and_then(Value::as_i64).unwrap_or(0).clamp(-18 * 60, 18 * 60));
        }
        changes.sort_by_key(|c| c.0);
        changes[0].0 = i64::MIN;
        Self { changes }
    }

    /// Minutes east of UTC at `ms`.
    pub fn offset_at(&self, ms: i64) -> i64 {
        let i = self.changes.partition_point(|c| c.0 <= ms);
        self.changes[i.saturating_sub(1)].1
    }

    /// The local day (days since 1970-01-01) that `ms` falls on.
    pub fn day(&self, ms: i64) -> i64 {
        (ms.div_euclid(1000) + self.offset_at(ms) * 60).div_euclid(86_400)
    }

    /// SQL for local Unix seconds of a millisecond column, for date() and strftime().
    pub fn sql_local_seconds(&self, column: &str) -> String {
        let mut offset = String::from("CASE");
        for (from, minutes) in self.changes.iter().skip(1).rev() {
            offset.push_str(&format!(" WHEN {column} >= {from} THEN {minutes}"));
        }
        offset.push_str(&format!(" ELSE {} END", self.changes[0].1));
        if self.changes.len() == 1 {
            offset = self.changes[0].1.to_string();
        }
        format!("({column} / 1000 + ({offset}) * 60)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn offsets_follow_daylight_saving() {
        // London: GMT, then BST from 2026-03-29 01:00 UTC.
        let bst = 1_774_746_000_000i64;
        let zone = Zone::from_args(&json!({ "tz": [[-8.64e15, 0], [bst, 60]] }));
        assert_eq!(zone.offset_at(bst - 1), 0);
        assert_eq!(zone.offset_at(bst), 60);
        // 23:30 UTC in summer is 00:30 the next day locally; in winter it's the same day.
        let summer_late = bst + 86_400_000 * 10 + (22 * 60 + 30) * 60_000;
        assert_eq!(zone.day(summer_late), summer_late / 86_400_000 + 1);
        let winter_late = bst - 86_400_000 * 10 + (22 * 60 + 30) * 60_000;
        assert_eq!(zone.day(winter_late), winter_late / 86_400_000);
        assert_eq!(Zone::from_args(&json!({ "tzOffsetMin": 540 })), Zone::fixed(540));
        assert_eq!(Zone::fixed(540).sql_local_seconds("t"), "(t / 1000 + (540) * 60)");
        assert_eq!(zone.sql_local_seconds("t"), format!("(t / 1000 + (CASE WHEN t >= {bst} THEN 60 ELSE 0 END) * 60)"));
    }
}

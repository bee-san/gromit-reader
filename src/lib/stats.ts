import type { DayStat } from "./api";

/** A Date's local calendar day, YYYY-MM-DD (the backend groups the log the same way). */
export function dayKey(date: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${p(date.getMonth() + 1)}-${p(date.getDate())}`;
}

/** The Date for a YYYY-MM-DD key, at local noon (safe across DST changes). */
export function keyDate(key: string): Date {
  const [y, m, d] = key.split("-").map(Number);
  return new Date(y, m - 1, d, 12);
}

export function addDays(date: Date, n: number): Date {
  const d = new Date(date);
  d.setDate(d.getDate() + n);
  return d;
}

/** Monday of the week a date is in. */
export function weekStart(date: Date): Date {
  const d = new Date(date.getFullYear(), date.getMonth(), date.getDate(), 12);
  return addDays(d, -((d.getDay() + 6) % 7));
}

export type LanguageFilter = "all" | string;

/** Seconds read per day, optionally for one language. */
export function secondsByDay(days: DayStat[], language: LanguageFilter = "all"): Map<string, number> {
  const out = new Map<string, number>();
  for (const d of days) {
    if (language !== "all" && d.language !== language) continue;
    out.set(d.day, (out.get(d.day) ?? 0) + d.seconds);
  }
  return out;
}

export const minutes = (seconds: number) => Math.floor(seconds / 60);

/** Days in a row with reading, ending today (or yesterday, if nothing yet today), and the day it began. */
export function streak(byDay: Map<string, number>, today = new Date()): { days: number; since: string | null } {
  let day = new Date(today.getFullYear(), today.getMonth(), today.getDate(), 12);
  if (!(byDay.get(dayKey(day)) ?? 0)) day = addDays(day, -1);
  let n = 0;
  let since: string | null = null;
  while ((byDay.get(dayKey(day)) ?? 0) > 0) {
    n += 1;
    since = dayKey(day);
    day = addDays(day, -1);
  }
  return { days: n, since };
}

/** Seconds read from Monday to today. */
export function weekSeconds(byDay: Map<string, number>, today = new Date()): number {
  let total = 0;
  for (let d = weekStart(today); dayKey(d) <= dayKey(today); d = addDays(d, 1)) total += byDay.get(dayKey(d)) ?? 0;
  return total;
}

/** The day with the most reading. */
export function bestDay(byDay: Map<string, number>): { day: string; seconds: number } | null {
  let best: { day: string; seconds: number } | null = null;
  for (const [day, seconds] of byDay) if (!best || seconds > best.seconds) best = { day, seconds };
  return best;
}

/** "Mon, Oct 26" / "10月26日(月)". */
export function formatDay(key: string, lang: "en" | "ja"): string {
  const d = keyDate(key);
  if (lang === "ja") return `${d.getMonth() + 1}月${d.getDate()}日(${"日月火水木金土"[d.getDay()]})`;
  return d.toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" });
}

/** "13h 02m". */
export function hoursMinutes(seconds: number): string {
  const m = Math.floor(seconds / 60);
  return `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, "0")}m`;
}

import type { TocEntry } from "$lib/api";

/** Progress through the book, weighting each chapter by its size in bytes (as Matcha does). */
export function bookProgress(sizes: number[], chapter: number, fractionOfChapter: number): number {
  const total = sizes.reduce((a, b) => a + b, 0);
  if (total === 0) return sizes.length ? (chapter + fractionOfChapter) / sizes.length : 0;
  const before = sizes.slice(0, chapter).reduce((a, b) => a + b, 0);
  return Math.min(1, Math.max(0, (before + (sizes[chapter] ?? 0) * fractionOfChapter) / total));
}

/** The chapter and the fraction of it at a point in the book; the inverse of bookProgress. */
export function placeInBook(sizes: number[], progress: number): { chapter: number; fraction: number } {
  const total = sizes.reduce((a, b) => a + b, 0);
  if (sizes.length === 0) return { chapter: 0, fraction: 0 };
  if (total === 0) {
    const at = Math.min(sizes.length - 1e-9, Math.max(0, progress) * sizes.length);
    return { chapter: Math.floor(at), fraction: at - Math.floor(at) };
  }
  let target = Math.min(1, Math.max(0, progress)) * total;
  for (let chapter = 0; chapter < sizes.length; chapter++) {
    if (target < sizes[chapter] || chapter === sizes.length - 1) {
      return { chapter, fraction: sizes[chapter] ? Math.min(1, target / sizes[chapter]) : 0 };
    }
    target -= sizes[chapter];
  }
  return { chapter: sizes.length - 1, fraction: 1 };
}

/**
 * The title for a spine item: the first table-of-contents entry that points
 * into it, else the nearest entry before it (a chapter split over files).
 */
export function chapterTitle(toc: TocEntry[], chapter: number): string | null {
  const exact = toc.find((e) => e.chapter === chapter);
  if (exact) return exact.title;
  let best: TocEntry | null = null;
  for (const entry of toc) {
    if (entry.chapter < chapter && (!best || entry.chapter >= best.chapter)) best = entry;
  }
  return best?.title ?? null;
}

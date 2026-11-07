/**
 * "Previously on…": opening a book after claude.recapDays or more away starts
 * with Claude's recap of where you left off. The reader, VN mode and Manga
 * mode each find the text before your place; this decides whether a recap is
 * due and gathers what they can't.
 *
 * Only text before your place goes in, never the page or sentence on screen
 * (you may not have read it), so a recap can't spoil anything.
 */
import { api, type Book, type ExplainRequest, type OpenedBook, type RemoteProgress, type TextPage } from "$lib/api";
import { primaryLanguage } from "$lib/books";
import { loadChapter } from "$lib/chapter";
import { i18n } from "$lib/i18n.svelte";
import { settings } from "$lib/settings.svelte";
import { countChars } from "$lib/text";
import { TextIndex } from "$lib/textindex";

/** At most this much of the text before your place goes in (claude.rs keeps as much). */
export const RECAP_CHARS = 12_000;
/** With less than this before your place, there's nothing to recap. */
const MIN_CHARS = 300;
/** How many earlier chapters a recap reaches back into, when this one has just begun. */
const CHAPTERS_BACK = 3;
/** How many earlier manga pages a recap reaches back into. */
const PAGES_BACK = 80;
const DAY_MS = 86_400_000;

/**
 * The days you've been away from `book` (as it was before this opening), if
 * that's long enough for a recap and Claude Code is set up; else null.
 * `pulled` is the synced position: a place read on another device since
 * counts as not being away.
 */
export async function recapDue(book: Book, pulled?: Promise<RemoteProgress | null>): Promise<number | null> {
  if (!settings["claude.recap"] || book.finishedAt || !book.lastOpenedAt) return null;
  const elsewhere = ((await pulled?.catch(() => null)) ?? null)?.timestamp ?? 0;
  const away = Math.floor((Date.now() - Math.max(book.lastOpenedAt, elsewhere * 1000)) / DAY_MS);
  if (away < Math.max(1, settings["claude.recapDays"])) return null;
  const claude = await api.claudeStatus().catch(() => null);
  return claude?.available ? away : null;
}

/**
 * `before` (this chapter's text before your place) with the end of earlier
 * chapters in front of it, up to RECAP_CHARS.
 */
export async function withEarlierChapters(book: OpenedBook, chapter: number, before: string): Promise<string> {
  let text = before.slice(-RECAP_CHARS).trim();
  for (let i = chapter - 1; i >= 0 && i >= chapter - CHAPTERS_BACK && text.length < RECAP_CHARS; i--) {
    try {
      const { fragment } = await loadChapter(book.book.id, book.spine[i]);
      const index = new TextIndex(fragment);
      const earlier = index.slice(Math.max(0, index.total - (RECAP_CHARS - text.length)), index.total).trim();
      if (earlier) text = text ? `${earlier}\n\n${text}` : earlier;
    } catch (e) {
      console.warn("recap:", e);
      break;
    }
  }
  return text;
}

/** A manga page's text: each speech bubble (block) on a line of its own. */
export function pageLines(page: TextPage | null): string {
  if (!page) return "";
  const blocks = new Map<number, string>();
  for (const line of page.lines) blocks.set(line.block, (blocks.get(line.block) ?? "") + line.text.trim());
  return [...blocks.values()].filter(Boolean).join("\n");
}

/**
 * The text of the manga pages before `first` (the first page on screen),
 * reaching back up to PAGES_BACK pages and RECAP_CHARS, one page at a time so
 * OCR never holds up the page on screen for long. `stop` says to give up.
 */
export async function pagesBefore(
  first: number,
  textOf: (page: number) => Promise<TextPage | null>,
  stop: () => boolean,
): Promise<string> {
  const pages: string[] = [];
  let length = 0;
  for (let n = first - 1; n >= 0 && n >= first - PAGES_BACK && length < RECAP_CHARS && !stop(); n--) {
    const text = pageLines(await textOf(n).catch(() => null));
    if (!text) continue;
    pages.unshift(text);
    length += text.length;
  }
  return pages.join("\n\n").slice(-RECAP_CHARS);
}

/** The request for a recap of `context`, or null when there's too little to recap. */
export function recapRequest(book: OpenedBook, context: string, away: number, manga = false): ExplainRequest | null {
  if (countChars(context) < MIN_CHARS) return null;
  return {
    kind: "recap",
    context,
    title: book.book.title,
    language: primaryLanguage(book.book.language),
    answerIn: i18n.lang,
    awayDays: away,
    manga,
  };
}

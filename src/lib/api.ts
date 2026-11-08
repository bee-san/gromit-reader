import { invoke } from "@tauri-apps/api/core";

export type BookFormat = "epub" | "comic" | "pdf";

export interface Book {
  id: string;
  path: string;
  title: string;
  author: string;
  language: string;
  /** Vertical text: the reader's own choice, or else the guess from the book. */
  vertical: boolean;
  cover: string | null;
  spineLen: number;
  addedAt: number;
  lastOpenedAt: number | null;
  /** EPUB: the spine item; comics and PDFs: the page (0-based). */
  chapter: number;
  /** Characters (see TextIndex) before the page the reader was on, in that chapter. */
  chapterChar: number | null;
  /** The page has no text (an illustration) and comes just before chapterChar. */
  beforeChar: boolean;
  chapterProgress: number;
  progress: number;
  format: BookFormat;
  /** Page count, for comics and PDFs. */
  pages: number;
  finishedAt: number | null;
}

export interface TocEntry {
  title: string;
  /** Index into the spine. */
  chapter: number;
  depth: number;
}

export interface OpenedBook {
  book: Book;
  spine: string[];
  /** Each spine item's size in bytes, for weighting progress through the book. */
  spineSizes: number[];
  toc: TocEntry[];
  /** Characters per hour at this book's pace so far (or overall), if there is enough reading logged. */
  charsPerHour: number | null;
  /** Comics: the page images, in order. */
  pages: string[];
  /** Comics: a .mokuro file supplies each page's text. */
  hasMokuro: boolean;
  /** Comics: each page's [width, height] in pixels ([0, 0] where unknown), for pairing pages into spreads. */
  pageSizes: [number, number][];
}

export interface ImportOutcome {
  books: Book[];
  errors: string[];
}

export interface Position {
  chapter: number;
  chapterChar: number;
  beforeChar: boolean;
  chapterProgress: number;
  progress: number;
}

export interface PageRead {
  bookId: string;
  chapter: number;
  page: number;
  pagesInChapter: number;
  chars: number;
  words: number;
  mode: "reader" | "vn" | "manga";
  text: string;
  startedAt: number;
  endedAt: number;
}

export type NoteKind = "note" | "bookmark" | "highlight";
export type HighlightColor = "yellow" | "green" | "blue" | "pink";
export const HIGHLIGHT_COLORS: HighlightColor[] = ["yellow", "green", "blue", "pink"];

export interface Note {
  id: number;
  bookId: string;
  kind: NoteKind;
  chapter: number;
  /** Where the page started; for a highlight, where the highlighted text starts. */
  chapterChar: number;
  beforeChar: boolean;
  /** Where a highlight ends. */
  endChar: number | null;
  progress: number;
  excerpt: string;
  text: string;
  /** The highlighted text. */
  quote: string;
  color: HighlightColor | "";
  createdAt: number;
  updatedAt: number;
}

export interface LibraryNote extends Note {
  bookTitle: string;
  bookLanguage: string;
  bookFormat: BookFormat;
}

export type NewNote = Pick<Note, "bookId" | "kind" | "chapter" | "chapterChar" | "beforeChar" | "progress" | "excerpt" | "text"> &
  Partial<Pick<Note, "endChar" | "quote" | "color">>;

export interface DayStat {
  /** Local date, YYYY-MM-DD. */
  day: string;
  language: string;
  seconds: number;
  chars: number;
  words: number;
}

export interface BookStat {
  bookId: string;
  title: string;
  language: string;
  seconds: number;
  chars: number;
  words: number;
  firstAt: number;
  lastAt: number;
  sessions: number;
}

export interface ReadingStats {
  days: DayStat[];
  books: BookStat[];
}

export interface DevicePosition {
  bookId: string;
  device: string;
  deviceId: string;
  percentage: number;
  /** KOReader xpointer. */
  progress: string;
  updatedAt: number;
}

export interface RemoteProgress {
  document: string;
  progress: string;
  percentage: number;
  device: string;
  deviceId: string;
  /** Unix seconds. */
  timestamp: number;
  /** Found under the same manga's other name (a folder for a .cbz, say): only `percentage` applies. */
  byShare?: boolean;
}

export interface SyncResult {
  positions: number;
  error: string | null;
  at: number;
}

/** Text found on a comic or scanned page, in page-image pixels. */
export interface TextPage {
  width: number;
  height: number;
  lines: TextLine[];
}

export interface TextLine {
  text: string;
  vertical: boolean;
  /** x, y, width, height. */
  bbox: [number, number, number, number];
  chars?: [number, number, number, number][];
  fontSize?: number;
  block: number;
}

export interface Availability {
  available: boolean;
  detail: string;
}

/** A series in mokuro.moe's catalog (manga already run through mokuro). */
export interface MoeSeries {
  name: string;
  cover: string | null;
  volume_count: number;
  latest_volume_modified: number;
  total_pages: number;
  total_chars: number;
  damaged_volumes?: number;
  titles?: { native?: string; romaji?: string; english?: string };
  community?: { score?: number; tags?: string[]; genres?: string[] };
}

export interface MoeVolume {
  name: string;
  cover: string | null;
  page_count: number;
  missing_pages?: number;
  ocr_pending?: boolean;
  /** Set when the volume is in the library. */
  bookId: string | null;
}

/** A series' volumes, and when Gromit last fetched them (Unix ms). */
export interface MoeSeriesDetail {
  name: string;
  cover: string | null;
  volumes: MoeVolume[];
  fetchedAt: number;
}

/** A volume being added from mokuro.moe. */
export interface MoeJob {
  series: string;
  volume: string;
  title: string;
  state: "queued" | "downloading" | "downloaded" | "done" | "failed";
  done: number;
  total: number;
  error: string | null;
  bookId: string | null;
}

/** A cover from mokuro.moe's catalog (a small JPEG/WebP), through Gromit's cover cache. */
export const moeCover = (path: string) => bookUrl("_moe", `cover/${path}`);

/** A book in the library that a suggestion is like, or is compared with. */
export interface SuggestionBook {
  bookId: string;
  title: string;
  /** On jiten.moe's scale: 0 (picture books) to 5; most novels are 2 to 3.5. */
  difficulty: number | null;
}

/** A Japanese novel to try next, from jiten.moe (src-tauri/src/jiten.rs). */
export interface Suggestion {
  /** jiten.moe's ID for it. */
  deckId: number;
  title: string;
  romaji: string | null;
  difficulty: number | null;
  /** Characters, for how long it would take at the reader's pace. */
  chars: number;
  /** Its page on jiten.moe: description, links to shops. */
  url: string;
  /** The book it's most like. */
  because: SuggestionBook;
  /** The book read whose difficulty is nearest, to compare it with. */
  reference: SuggestionBook | null;
}

export interface Suggestions {
  /** False when suggestions are turned off in Settings. */
  enabled: boolean;
  /** The difficulty the reader gets through comfortably. */
  level: number | null;
  /** Reading speed in Japanese books, once enough is logged. */
  charsPerHour: number | null;
  basedOn: SuggestionBook[];
  suggestions: Suggestion[];
  /** Why jiten.moe couldn't be asked (what was kept is used meanwhile). */
  error: string | null;
}

/** A suggestion's cover, through Gromit's cache of jiten.moe's covers. */
export const jitenCover = (deckId: number) => bookUrl("_jiten", `cover/${deckId}`);

/** The OCR model: here (available) or not yet, and its download. */
export interface OcrStatus extends Availability {
  engine: string;
  /** Bytes to download. */
  size: number;
  download: { running: boolean; done: number; total: number; error: string | null };
}

export interface ExplainRequest {
  /** line: one line explained; scene: the story so far; vn: VN mode's JSON card (points + scene). */
  kind: "line" | "scene" | "vn";
  line?: string;
  context: string;
  title: string;
  language: string;
  answerIn: "en" | "ja";
}

/** What Gromit's Hachidori engine host page last reported (src-tauri/hachidori-addon/gromit/host.js). */
export interface HostStatus {
  state: "starting" | "linked" | "connecting" | "standalone" | "link-failed" | "error";
  detail: string;
  host: string;
}

export interface HachidoriInfo {
  /** False where Chrome extensions cannot load (anywhere but WebView2 on Windows). */
  supported: boolean;
  prepared: boolean;
  id: string | null;
  version: string | null;
  /** Link to the Hachidori in the user's browser. */
  link: boolean;
  status: HostStatus | null;
}

// Tauri serves custom protocols as http://<scheme>.localhost on Windows.
const BOOK_BASE = navigator.userAgent.includes("Windows") ? "http://book.localhost/" : "book://localhost/";

/** URL of a file inside a book, served by the Rust side. `_gromit/file` is the book file itself. */
export function bookUrl(bookId: string, path: string): string {
  return BOOK_BASE + encodeURIComponent(bookId) + "/" + path.split("/").map(encodeURIComponent).join("/");
}

/** URL of a file in one of the folders chosen in Settings (VN mode's photos and music). */
export function localUrl(path: string): string {
  return bookUrl("_local", path);
}

/** A data request to the backend (src-tauri/src/backend.rs). */
function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>("call", { cmd, args });
}

/** Minutes east of UTC, for grouping reading by local day. */
let zoneCache: { day: number; changes: [number, number][] } | null = null;

/**
 * This computer's time zone for the backend, which groups reading into local
 * days: the UTC offsets (minutes east) it has had over the last six years and
 * when each began, oldest first, so daylight saving doesn't move old reading
 * to another date.
 */
export function timeZone(): [number, number][] {
  const DAY = 86_400_000;
  const today = Math.floor(Date.now() / DAY);
  if (zoneCache?.day === today) return zoneCache.changes;
  const offset = (t: number) => -new Date(t).getTimezoneOffset();
  const changes: [number, number][] = [];
  let t = (today + 1) * DAY;
  let current = offset(t);
  for (const stop = t - 6 * 366 * DAY; t > stop; t -= DAY) {
    const before = offset(t - DAY);
    if (before === current) continue;
    // The change is within this day: find the millisecond.
    let lo = t - DAY;
    let hi = t;
    while (hi - lo > 1) {
      const mid = Math.floor((lo + hi) / 2);
      if (offset(mid) === before) lo = mid;
      else hi = mid;
    }
    changes.push([hi, current]);
    current = before;
  }
  changes.push([-8.64e15, current]);
  changes.reverse();
  zoneCache = { day: today, changes };
  return changes;
}

export const api = {
  importBooks: (paths: string[]) => call<ImportOutcome>("import_books", { paths }),
  listBooks: () => call<Book[]>("list_books"),
  openBook: (id: string) => call<OpenedBook>("open_book", { id }),
  removeBook: (id: string) => call<void>("remove_book", { id }),
  setFinished: (id: string, finished: boolean) => call<void>("set_finished", { id, finished }),
  setPages: (id: string, pages: number) => call<void>("set_pages", { id, pages }),
  savePosition: (id: string, position: Position) => call<void>("save_position", { id, position }),
  setBookVertical: (id: string, vertical: boolean) => call<void>("set_book_vertical", { id, vertical }),
  listNotes: (bookId: string) => call<Note[]>("list_notes", { bookId }),
  libraryNotes: (kinds: NoteKind[] = []) => call<LibraryNote[]>("library_notes", { kinds }),
  addNote: (note: NewNote) => call<Note>("add_note", { note }),
  updateNote: (id: number, text: string) => call<Note>("update_note", { id, text }),
  recolorNote: (id: number, color: HighlightColor) => call<Note>("recolor_note", { id, color }),
  deleteNote: (id: number) => call<void>("delete_note", { id }),
  getSettings: () => call<Record<string, unknown>>("get_settings"),
  setSetting: (key: string, value: unknown) => call<void>("set_setting", { key, value }),
  takeLaunchFiles: () => call<string[]>("take_launch_files"),
  logPage: (page: PageRead) => call<void>("log_page", { page }),
  readingLogPath: () => call<string>("reading_log_path"),
  /** Asks where to save, then saves; false if the dialog was cancelled. */
  exportText: (fileName: string, filter: string, extension: string, text: string) =>
    invoke<boolean>("export_text", { fileName, filter, extension, text }),
  readingStats: () => call<ReadingStats>("reading_stats", { tz: timeZone() }),
  devicePositions: () => call<DevicePosition[]>("device_positions"),
  /** The book's pictures in reading order, with the spine item that first shows each. */
  bookImages: (id: string) => call<{ path: string; chapter: number }[]>("book_images", { id }),
  listFolder: (path: string, kind: "image" | "audio") => call<string[]>("list_folder", { path, kind }),
  /** `ahead`: reading ahead, which is skipped while OCR is busy with another page. */
  comicText: (id: string, page: number, ahead = false) => call<TextPage | null>("comic_text", { id, page, ahead }),
  ocrImage: (id: string, page: number, image: string) => call<TextPage>("ocr_image", { id, page, image }),
  ocrStatus: () => call<OcrStatus>("ocr_status"),
  /** The catalog as last fetched, however old (the page refreshes it when stale), or fetched now with `refresh`. */
  moeLibrary: (refresh = false) => call<{ series: MoeSeries[]; fetchedAt: number }>("moe_library", { refresh }),
  /** Likewise for one series. */
  moeSeries: (name: string, refresh = false) => call<MoeSeriesDetail>("moe_series", { name, refresh }),
  /** Queues a volume's download; it joins the library, as `title`, when it's done. */
  moeDownload: (series: string, volume: string, title: string) => call<MoeJob[]>("moe_download", { series, volume, title }),
  moeJobs: () => call<MoeJob[]>("moe_jobs"),
  /** Japanese novels to try next, from jiten.moe; kept on disk, so quick after the first time. */
  suggestions: () => call<Suggestions>("suggestions"),
  /** Starts downloading the OCR model, if it isn't here or on its way. */
  ocrDownload: () => call<OcrStatus>("ocr_download"),
  ocrProgress: (id: string) => call<number>("ocr_progress", { id }),
  saveCover: (id: string, image: string) => call<void>("save_cover", { id, image }),
  claudeStatus: () => call<Availability & { version: string }>("claude_status"),
  explain: (request: ExplainRequest) => call<{ text: string }>("explain", { request }),
  ankiStatus: () => call<Availability & { version: number }>("anki_status"),
  ankiAttachPicture: (image: string, fileName: string) =>
    call<{ noteId: number }>("anki_attach_picture", { image, fileName }),
  syncLogin: (server: string, user: string, password: string) => call<void>("sync_login", { server, user, password }),
  syncLogout: () => call<void>("sync_logout"),
  syncPull: (id: string) => call<RemoteProgress | null>("sync_pull", { id }),
  syncPush: (id: string, progress: string, percentage: number) => call<void>("sync_push", { id, progress, percentage }),
  syncNow: () => call<SyncResult>("sync_now", { tz: timeZone() }),
  // Window-side commands (lib.rs).
  hachidoriInfo: () => invoke<HachidoriInfo>("hachidori_info"),
  hachidoriStart: () => invoke<boolean>("hachidori_start"),
  /** The built-in relay: Off, Running, Anki (Anki's add-on relays) or PortBusy. */
  relayStatus: () => invoke<"Off" | "Running" | "Anki" | "PortBusy">("relay_status"),
  openHachidoriSettings: () => invoke<void>("open_hachidori_settings"),
};

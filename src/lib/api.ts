import { invoke } from "@tauri-apps/api/core";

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
  chapter: number;
  /** Characters (see TextIndex) before the page the reader was on, in that chapter. */
  chapterChar: number | null;
  /** The page has no text (an illustration) and comes just before chapterChar. */
  beforeChar: boolean;
  chapterProgress: number;
  progress: number;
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
  text: string;
  startedAt: number;
  endedAt: number;
}

export type NoteKind = "note" | "bookmark";

export interface Note {
  id: number;
  bookId: string;
  kind: NoteKind;
  chapter: number;
  chapterChar: number;
  beforeChar: boolean;
  progress: number;
  excerpt: string;
  text: string;
  createdAt: number;
  updatedAt: number;
}

export type NewNote = Pick<Note, "bookId" | "kind" | "chapter" | "chapterChar" | "beforeChar" | "progress" | "excerpt" | "text">;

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

/** URL of a file inside a book, served by the Rust side from the EPUB. */
export function bookUrl(bookId: string, path: string): string {
  return BOOK_BASE + encodeURIComponent(bookId) + "/" + path.split("/").map(encodeURIComponent).join("/");
}

export const api = {
  importBooks: (paths: string[]) => invoke<ImportOutcome>("import_books", { paths }),
  listBooks: () => invoke<Book[]>("list_books"),
  openBook: (id: string) => invoke<OpenedBook>("open_book", { id }),
  savePosition: (id: string, position: Position) => invoke<void>("save_position", { id, position }),
  setBookVertical: (id: string, vertical: boolean) => invoke<void>("set_book_vertical", { id, vertical }),
  listNotes: (bookId: string) => invoke<Note[]>("list_notes", { bookId }),
  addNote: (note: NewNote) => invoke<Note>("add_note", { note }),
  updateNote: (id: number, text: string) => invoke<Note>("update_note", { id, text }),
  deleteNote: (id: number) => invoke<void>("delete_note", { id }),
  getSettings: () => invoke<Record<string, unknown>>("get_settings"),
  setSetting: (key: string, value: unknown) => invoke<void>("set_setting", { key, value }),
  takeLaunchFiles: () => invoke<string[]>("take_launch_files"),
  logPage: (page: PageRead) => invoke<void>("log_page", { page }),
  readingLogPath: () => invoke<string>("reading_log_path"),
  hachidoriInfo: () => invoke<HachidoriInfo>("hachidori_info"),
  hachidoriStart: () => invoke<boolean>("hachidori_start"),
  openHachidoriSettings: () => invoke<void>("open_hachidori_settings"),
};

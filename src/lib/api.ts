import { invoke } from "@tauri-apps/api/core";

export interface Book {
  id: string;
  path: string;
  title: string;
  author: string;
  language: string;
  vertical: boolean;
  cover: string | null;
  spineLen: number;
  addedAt: number;
  lastOpenedAt: number | null;
  chapter: number;
  chapterProgress: number;
  progress: number;
}

export interface OpenedBook {
  book: Book;
  spine: string[];
}

export interface ImportOutcome {
  books: Book[];
  errors: string[];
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

export interface HachidoriInfo {
  prepared: boolean;
  id: string | null;
  version: string | null;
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
  savePosition: (id: string, chapter: number, chapterProgress: number, progress: number) =>
    invoke<void>("save_position", { id, chapter, chapterProgress, progress }),
  logPage: (page: PageRead) => invoke<void>("log_page", { page }),
  readingLogPath: () => invoke<string>("reading_log_path"),
  hachidoriInfo: () => invoke<HachidoriInfo>("hachidori_info"),
  hachidoriStart: () => invoke<boolean>("hachidori_start"),
  openHachidoriSettings: () => invoke<void>("open_hachidori_settings"),
};

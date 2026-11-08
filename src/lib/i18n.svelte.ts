/**
 * The interface language. Every screen reads its words from `tr.s`, which
 * follows the EN / 日本語 switch in the title bar and in Settings.
 */

import { roughly } from "./format";

export type Lang = "en" | "ja";

const en = {
  // Shell
  appName: "Gromit Reader",
  search: "Search books, highlights, dictionary…",
  searchLabel: "Search",
  interfaceLanguage: "Interface language",
  minimize: "Minimize",
  maximize: "Maximize",
  close: "Close",
  navLabel: "Main",
  library: "Library",
  mokuro: "Mokuro catalog",
  highlights: "Highlights",
  insights: "Insights",
  settings: "Sync & settings",
  readingNow: "Reading now",
  connections: "Connections",
  syncDevices: "Sync · Matcha devices",
  syncNow: "Sync now",
  syncing: "Syncing…",
  upToDate: "Up to date",
  syncNotSetUp: "Sync isn't set up yet.",
  notSyncedYet: "Not synced yet",
  setUpSync: "Set up sync",
  syncedAgo: (ago: string) => `Synced ${ago}`,
  lastSyncedAgo: (ago: string) => `Last synced ${ago}`,
  noDevicesYet: "No devices have synced yet.",
  hachidori: "Hachidori",
  ankiConnect: "AnkiConnect",
  ankiReady: (v: number) => `Ready · API v${v}`,
  ankiOff: "Anki isn't open",
  // Times
  justNow: "just now",
  minutesAgo: (n: number) => (n === 1 ? "1 min ago" : `${n} min ago`),
  hoursAgo: (n: number) => (n === 1 ? "1 hour ago" : `${n} hours ago`),
  daysAgo: (n: number) => (n === 1 ? "yesterday" : `${n} days ago`),
  // Library
  continueReading: "Continue reading",
  resumeReading: "Resume reading",
  resumeAria: (title: string) => `Resume reading — ${title}`,
  bookInsights: "Book insights",
  bookProgress: "Book progress",
  furthestPosition: "Furthest position",
  thisPC: "This PC",
  alsoReading: "Also reading",
  nothingElse: "Nothing else on the go.",
  today: "Today",
  ofGoal: (goal: number) => `of ${goal} min`,
  todayAria: (min: number, goal: number) => `${min} of ${goal} minutes read today`,
  dayStreak: (n: number) => (n === 1 ? "1-day streak" : `${n}-day streak`),
  minThisWeek: (n: number) => `${n} min this week`,
  openInsights: "Open insights",
  shelves: "Shelves",
  bookCount: (n: number) => (n === 1 ? "1 book" : `${n} books`),
  shelfAll: "All",
  shelfReading: "Reading",
  shelfJapanese: "Japanese",
  shelfEnglish: "English",
  shelfManga: "Manga & PDF",
  shelfFinished: "Finished",
  shelfForYou: "For you",
  smartNext: "Up next",
  smartPick: "For you",
  smartBadge: "Smart downloads fetched this. Once you've finished it, it may be cleared to make room",
  importBooks: "Import books",
  importing: "Importing…",
  finished: "Finished",
  emptyTitle: "Your shelf is empty",
  emptyBody: "Drop EPUB, CBZ or PDF files anywhere on this window, or use Import books.",
  emptyHint: "Japanese books open in vertical text (縦書き) automatically.",
  nothingMatches: "No books match.",
  nothingMatchesSearch: (q: string) => `No books match “${q}”.`,
  clearSearch: "Clear search",
  openSeries: (name: string) => `Open ${name} in the catalog: every volume`,
  dropHere: "Drop to add to your library",
  dismiss: "Dismiss",
  onlyBooks: "Gromit Reader opens EPUB, CBZ/ZIP, .mokuro and PDF files.",
  logFootnote: "Every page you read is logged for Tidepool in",
  chapterOf: (n: number, of: number) => `Chapter ${n} of ${of}`,
  pageOf: (n: number, of: number) => `Page ${n} of ${of}`,
  leftAtPace: (time: string) => `${time} left at your pace`,
  revisit: "From your highlights",
  openInBook: "Open in book",
  removeBook: "Remove from library",
  removeConfirm: (title: string) => `Remove “${title}” from the library? Its notes and highlights go too. The file stays where it is.`,
  markFinished: "Mark as finished",
  markUnfinished: "Mark as not finished",
  // Suggestions (jiten.moe)
  tryNext: "Try next",
  tryNextSub: "Japanese novels like ones you've read, near your level · from jiten.moe",
  becauseYouRead: (title: string) => `Because you read ${title}`,
  aboutLike: (title: string) => `About like ${title}`,
  bitHarder: (title: string) => `A bit harder than ${title}`,
  harder: (title: string) => `Harder than ${title}`,
  easier: (title: string) => `Easier than ${title}`,
  sameLevel: "About as hard",
  bitHarderPlain: "A bit harder",
  harderPlain: "Harder",
  easierPlain: "Easier",
  atPace: (ms: number) => `${roughly(ms)} at your pace`,
  difficultyOf: (n: string) => `Difficulty ${n} of 5 on jiten.moe`,
  openOnJiten: (title: string) => `${title} — open on jiten.moe`,
  notInterested: "Not interested",
  moreSuggestions: (n: number) => `${n} more`,
  fewerSuggestions: "Fewer",
  suggestFromBook: "Suggest books like this",
  dontSuggestFromBook: "Don't suggest books like this",
  // Formats
  formatManga: "Manga",
  formatPdf: "PDF",
  formatOcr: "OCR",
};

export type Strings = typeof en;

const ja: Strings = {
  appName: "Gromit Reader",
  search: "本・ハイライト・辞書を検索…",
  searchLabel: "検索",
  interfaceLanguage: "表示言語",
  minimize: "最小化",
  maximize: "最大化",
  close: "閉じる",
  navLabel: "メイン",
  library: "ライブラリ",
  mokuro: "Mokuroカタログ",
  highlights: "ハイライト",
  insights: "読書記録",
  settings: "同期・設定",
  readingNow: "読書中",
  connections: "接続",
  syncDevices: "同期 · Matcha端末",
  syncNow: "今すぐ同期",
  syncing: "同期中…",
  upToDate: "最新の状態",
  syncNotSetUp: "同期はまだ設定されていません。",
  notSyncedYet: "まだ同期していません",
  setUpSync: "同期を設定",
  syncedAgo: (ago) => `${ago}に同期`,
  lastSyncedAgo: (ago) => `最終同期 ${ago}`,
  noDevicesYet: "まだ同期した端末はありません。",
  hachidori: "Hachidori",
  ankiConnect: "AnkiConnect",
  ankiReady: (v) => `接続済み · API v${v}`,
  ankiOff: "Ankiが起動していません",
  justNow: "たった今",
  minutesAgo: (n) => `${n}分前`,
  hoursAgo: (n) => `${n}時間前`,
  daysAgo: (n) => (n === 1 ? "昨日" : `${n}日前`),
  continueReading: "続きを読む",
  resumeReading: "続きから読む",
  resumeAria: (title) => `続きから読む — ${title}`,
  bookInsights: "この本の記録",
  bookProgress: "読書の進み具合",
  furthestPosition: "最も進んだ位置",
  thisPC: "このPC",
  alsoReading: "ほかに読んでいる本",
  nothingElse: "ほかに読みかけの本はありません。",
  today: "今日",
  ofGoal: (goal) => `/ ${goal}分`,
  todayAria: (min, goal) => `今日は${goal}分中${min}分読みました`,
  dayStreak: (n) => `${n}日連続`,
  minThisWeek: (n) => `今週${n}分`,
  openInsights: "読書記録を開く",
  shelves: "本棚",
  bookCount: (n) => `${n}冊`,
  shelfAll: "すべて",
  shelfReading: "読書中",
  shelfJapanese: "日本語",
  shelfEnglish: "英語",
  shelfManga: "漫画・PDF",
  shelfFinished: "読了",
  shelfForYou: "おすすめ",
  smartNext: "次巻",
  smartPick: "おすすめ",
  smartBadge: "スマートダウンロードで取得しました。読み終えると、容量のために片付けられることがあります",
  importBooks: "本を追加",
  importing: "追加中…",
  finished: "読了",
  emptyTitle: "本棚は空です",
  emptyBody: "EPUB・CBZ・PDFファイルをこのウィンドウにドロップするか、「本を追加」を使ってください。",
  emptyHint: "日本語の本は自動的に縦書きで開きます。",
  nothingMatches: "該当する本はありません。",
  nothingMatchesSearch: (q: string) => `「${q}」に該当する本はありません。`,
  clearSearch: "検索をクリア",
  openSeries: (name: string) => `カタログで${name}の全巻を見る`,
  dropHere: "ドロップしてライブラリに追加",
  dismiss: "閉じる",
  onlyBooks: "Gromit ReaderはEPUB・CBZ/ZIP・.mokuro・PDFファイルを開けます。",
  logFootnote: "読んだページはすべてTidepool用に記録されます:",
  chapterOf: (n, of) => `${of}章中 第${n}章`,
  pageOf: (n, of) => `${of}ページ中 ${n}ページ`,
  leftAtPace: (time) => `いつものペースで残り${time}`,
  revisit: "ハイライトから",
  openInBook: "本で開く",
  removeBook: "ライブラリから削除",
  removeConfirm: (title) => `「${title}」をライブラリから削除しますか？メモとハイライトも削除されます。ファイルはそのまま残ります。`,
  markFinished: "読了にする",
  markUnfinished: "読了を取り消す",
  tryNext: "次に読むなら",
  tryNextSub: "読んだ本に近く、今のレベルに合う小説 · jiten.moe より",
  becauseYouRead: (title) => `『${title}』を読んだあなたに`,
  aboutLike: (title) => `『${title}』と同じくらい`,
  bitHarder: (title) => `『${title}』より少し難しい`,
  harder: (title) => `『${title}』より難しい`,
  easier: (title) => `『${title}』より易しい`,
  sameLevel: "同じくらいの難しさ",
  bitHarderPlain: "少し難しい",
  harderPlain: "難しい",
  easierPlain: "易しい",
  atPace: (ms) => {
    const minutes = Math.max(1, Math.round(ms / 60_000));
    return minutes < 60 ? `いつものペースで約${minutes}分` : `いつものペースで約${Math.round(minutes / 60)}時間`;
  },
  difficultyOf: (n) => `jiten.moe の難易度 ${n}（5段階）`,
  openOnJiten: (title) => `${title} — jiten.moe で開く`,
  notInterested: "興味なし",
  moreSuggestions: (n) => `ほか${n}冊`,
  fewerSuggestions: "閉じる",
  suggestFromBook: "この本をもとに提案する",
  dontSuggestFromBook: "この本をもとに提案しない",
  formatManga: "漫画",
  formatPdf: "PDF",
  formatOcr: "OCR",
};

export const i18n = $state<{ lang: Lang }>({ lang: "en" });

const tables: Record<Lang, Strings> = { en, ja };

/** The current language's strings: `tr.s.library`. */
export const tr = {
  get s(): Strings {
    return tables[i18n.lang];
  },
};

/** "9 min ago", "2 days ago", in the current language. */
export function ago(ms: number, now = Date.now()): string {
  const s = tr.s;
  const minutes = Math.floor((now - ms) / 60_000);
  if (minutes < 1) return s.justNow;
  if (minutes < 60) return s.minutesAgo(minutes);
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return s.hoursAgo(hours);
  return s.daysAgo(Math.floor(hours / 24));
}

/** Registers more strings for a screen, keeping English and Japanese side by side. */
export function strings<T extends Record<string, unknown>>(table: { en: T; ja: NoInfer<T> }): { readonly s: T } {
  return {
    get s() {
      return table[i18n.lang];
    },
  };
}

import { api } from "./api";
import { i18n, type Lang } from "./i18n.svelte";

/** Every setting, with its default. Values are stored as JSON in library.sqlite. */
const DEFAULTS = {
  "ui.lang": "en" as Lang,
  /** The look: a cosy British parlour, or Frutiger Aero (see theme.svelte.ts). */
  "ui.theme": "teatime" as "teatime" | "aero",
  "reader.fontSize": 22,
  "reader.furigana": true,
  /** Link Gromit's Hachidori to the one in your browser, through Hachidori Relay. */
  "hachidori.link": true,
  /** Relay Hachidori's link ourselves while Anki (and its Hachidori Relay add-on) isn't running. */
  "hachidori.relay": true,
  "anki.url": "http://127.0.0.1:8765",
  /** Where "Attach page to card" puts the picture (Lapis calls it Picture). */
  "anki.pictureField": "Picture",
  /** Manga mode: add the pages on screen to each card you mine there (found by Anki Beacon or by asking AnkiConnect). */
  "anki.mineScreenshot": true,
  /** OCR scanned PDFs (no text layer) in the background when they're added. */
  "ocr.pdfOnImport": true,
  /** Manga and PDFs show two pages side by side, as a printed volume lies open. */
  "manga.spread": true,
  /** Books whose two-page spreads are paired one page later (see spreadsOf). */
  "manga.shifted": [] as string[],
  "claude.line": true,
  "claude.scene": true,
  /** Opening a book after claude.recapDays or more away starts with a recap of where you left off. */
  "claude.recap": true,
  "claude.recapDays": 7,
  /** Empty: Claude Code's default model. */
  "claude.model": "",
  "insights.dailyGoalMin": 60,
  /** Suggest Japanese novels from jiten.moe in the library (it's sent the titles of your Japanese books). */
  "suggest.books": true,
  /** Suggestions the reader isn't interested in: jiten.moe deck IDs. */
  "suggest.hidden": [] as number[],
  /** Books suggestions shouldn't start from: book IDs. */
  "suggest.ignoredBooks": [] as string[],
  "sync.server": "",
  "sync.user": "",
  /** Set by the backend when signed in: the MD5 of the password. */
  "sync.key": "",
  /** How the sync server knows a book: "filename" (Matcha's default) or "binary" (KOReader's partial MD5). */
  "sync.matching": "filename" as "filename" | "binary",
  "sync.positions": true,
  "sync.insights": true,
  /** Unix ms of the last successful "Sync now". */
  "sync.lastAt": 0,
  /** VN mode's background: pictures from the book, a folder of photos, or one photo (the cover) per book. */
  "vn.background": "perbook" as "book" | "folder" | "perbook",
  "vn.linesPerScene": 10,
  "vn.photoFolder": "",
  "vn.musicFolder": "",
  /** Auto-advance, in characters per minute. */
  "vn.speed": 450,
  "vn.countInInsights": true,
  /** Look for a new version on GitHub when Gromit starts. */
  "updates.check": true,
  /** Put the book title in the window name, for Tidepool's window rules. */
  "tidepool.windowTitle": true,
  /** Record every page read in reading-log.sqlite. */
  "tidepool.log": true,
  /** Your jiten.moe API key: your coverage of each manga and your jiten list. Sent only to api.jiten.moe. */
  "jiten.key": "",
  /** The catalog's For you picks learn your taste from Tidepool's Japanese log (read-only). */
  "recs.tidepool": true,
  /** Send the words you're learning in Anki to jiten each week, so its coverage counts them. */
  "jiten.ankiSync": true,
  /** The Anki search for those cards, and the fields holding each word and its reading (empty: no reading). */
  "jiten.ankiQuery": "Expression:_* -is:new -is:suspended",
  "jiten.wordField": "Expression",
  "jiten.readingField": "ExpressionReading",
  /** Smart downloads: keep the next volumes of the manga you're reading, and the For you picks' first volumes, downloaded (smart.rs). */
  "smart.on": false,
  /** The room they may use, in GB. */
  "smart.gb": 10,
};

export type Settings = typeof DEFAULTS;
export type SettingKey = keyof Settings;

export const settings: Settings = $state({ ...DEFAULTS });

let loading: Promise<void> | null = null;

/** Loads the saved settings once; later calls wait on the same load. */
export function loadSettings(): Promise<void> {
  loading ??= api
    .getSettings()
    .then((saved) => {
      for (const key of Object.keys(DEFAULTS) as SettingKey[]) {
        const value = saved[key];
        // A value of the wrong type (from an older version, say) keeps the default.
        if (typeof value === typeof DEFAULTS[key]) (settings as Record<SettingKey, unknown>)[key] = value;
      }
      i18n.lang = settings["ui.lang"] === "ja" ? "ja" : "en";
    })
    .catch((e) => console.error("settings:", e));
  return loading;
}

/** Reads the saved settings again (after the backend changed some, such as signing in to sync). */
export function reloadSettings(): Promise<void> {
  loading = null;
  return loadSettings();
}

export function setSetting<K extends SettingKey>(key: K, value: Settings[K]): Promise<void> {
  settings[key] = value;
  if (key === "ui.lang") i18n.lang = value as Lang;
  return api.setSetting(key, value).catch((e) => console.error(`saving ${key}:`, e));
}

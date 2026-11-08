<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page as route } from "$app/state";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { listen } from "@tauri-apps/api/event";
  import { api, bookUrl, type Book, type ExplainRequest, type OcrStatus, type OpenedBook, type RemoteProgress, type TextPage } from "$lib/api";
  import ExplainCard, { type ExplainState } from "$lib/reader/ExplainCard.svelte";
  import { pagesBefore, recapDue, recapRequest } from "$lib/reader/recap";
  import { ensureOcrModel, downloadPercent } from "$lib/manga/ocrModel";
  import { ago, strings } from "$lib/i18n.svelte";
  import { loadSettings, settings, setSetting } from "$lib/settings.svelte";
  import { syncConfigured } from "$lib/status.svelte";
  import { rs } from "$lib/reader/strings";
  import { countChars, countWords } from "$lib/text";
  import { setDocumentTitle, ui } from "$lib/ui.svelte";
  import { openPdf, renderPage, pageText, canvasBase64, type PdfDocument } from "$lib/manga/pdf";
  import { spreadsOf, isWide } from "$lib/manga/spreads";
  import TextLayer, { regionsOf } from "$lib/manga/TextLayer.svelte";
  import { Music } from "$lib/music.svelte";
  import Icon from "$lib/Icon.svelte";

  const t = strings({
    en: {
      library: "Library",
      manga: "Manga · right to left",
      pdf: "PDF",
      scan: "Scanned PDF · text found by OCR",
      ready: "Text found automatically",
      reading: (n: number, of: number) => `Making the scan searchable · ${n} of ${of} pages`,
      pdfText: "Text from the PDF",
      noEngine: "No text on this page",
      noEngineHelp: "Text is found by PP-OCRv6 manga, which is downloaded (23 MB) the first time a page needs it. A .mokuro file next to a comic is used instead.",
      downloading: (pct: number) => `Getting the OCR model · ${pct}%`,
      downloadFailed: "Couldn't get the OCR model",
      pageOf: (n: number, of: number) => `Page ${n} of ${of}`,
      pagesOf: (a: number, b: number, of: number) => `Pages ${a}–${b} of ${of}`,
      next: "Next page",
      prev: "Previous page",
      pages: "Pages",
      goTo: "Go to page (G)",
      goToLabel: "Page number",
      page: (n: number) => `Page ${n}`,
      region: (n: number, text: string) => `Text region ${n}: ${text}`,
      regions: (n: number) => (n === 1 ? "1 text region" : `${n} text regions`),
      attach: "Attach page to card",
      attachHelp: "Adds this page (or the one you clicked text on) to the card you last added to Anki",
      attached: "Page added to your last card",
      mined: "Added the pages on screen to the card you just mined",
      loading: "Loading…",
      layout: "Page layout",
      onePage: "One page",
      twoPages: "Two pages side by side, as in a printed volume",
      shift: "Shift the pairs by a page",
      shiftHelp: "Shift the pairs by a page, for when the two pages shown don't belong together",
      fullScreen: "Full screen (F11)",
      exitFullScreen: "Exit full screen (Esc)",
      music: "Music",
      musicSub: (n: number, of: number) => `Track ${n} of ${of} · loops while you read this book`,
      prevTrack: "Previous track",
      nextTrack: "Next track",
      play: "Play",
      pause: "Pause",
      volume: "Volume",
      zoom: "Zoom",
      zoomIn: "Zoom in (+, or Ctrl and the scroll wheel)",
      zoomOut: "Zoom out (−)",
      zoomFit: "Fit the page to the window (0, or double-click)",
    },
    ja: {
      library: "ライブラリ",
      manga: "漫画 · 右から左へ",
      pdf: "PDF",
      scan: "スキャンPDF · OCRで文字を認識",
      ready: "文字を自動で認識しました",
      reading: (n: number, of: number) => `スキャンを検索可能にしています · ${of}ページ中${n}ページ`,
      pdfText: "PDFの文字を使用",
      noEngine: "このページの文字はありません",
      noEngineHelp: "文字はPP-OCRv6 mangaで読み取ります。初めて必要になったときにダウンロードします（23 MB）。漫画の隣に.mokuroファイルがあればそちらを使います。",
      downloading: (pct: number) => `OCRモデルを取得中 · ${pct}%`,
      downloadFailed: "OCRモデルを取得できませんでした",
      pageOf: (n: number, of: number) => `${of}ページ中 ${n}ページ`,
      pagesOf: (a: number, b: number, of: number) => `${of}ページ中 ${a}–${b}ページ`,
      next: "次のページ",
      prev: "前のページ",
      pages: "ページ",
      goTo: "ページへ移動（G）",
      goToLabel: "ページ番号",
      page: (n: number) => `${n}ページ`,
      region: (n: number, text: string) => `テキスト領域 ${n}: ${text}`,
      regions: (n: number) => `テキスト領域 ${n}個`,
      attach: "ページをカードに追加",
      attachHelp: "このページ（文字をクリックしたページ）を最後にAnkiに追加したカードに追加します",
      attached: "最後のカードにページを追加しました",
      mined: "表示中のページを今追加したカードに添付しました",
      loading: "読み込み中…",
      layout: "ページ表示",
      onePage: "単ページ",
      twoPages: "見開き（本と同じく2ページ並べて表示）",
      shift: "見開きを1ページずらす",
      shiftHelp: "見開きの2ページが合っていないときに、組み合わせを1ページずらします",
      fullScreen: "全画面 (F11)",
      exitFullScreen: "全画面を終了 (Esc)",
      music: "音楽",
      musicSub: (n: number, of: number) => `${of}曲中${n}曲目 · この本を読む間ループ再生`,
      prevTrack: "前の曲",
      nextTrack: "次の曲",
      play: "再生",
      pause: "一時停止",
      volume: "音量",
      zoom: "拡大",
      zoomIn: "拡大（+ またはCtrl＋ホイール）",
      zoomOut: "縮小（−）",
      zoomFit: "ページ全体を表示（0 またはダブルクリック）",
    },
  });

  const PDF_WIDTH = 1600;
  /** How far a page may be enlarged to fill the screen. */
  const MAX_SCALE = 4;
  /** Full screen: the controls fade after this long without the mouse moving. */
  const IDLE_MS = 2500;
  /** The picture added to a card you mine is at most this tall. */
  const PICTURE_HEIGHT = 1600;
  /**
   * A card counts as mined here if Gromit had the focus this recently: without
   * Anki Beacon, Gromit hears of a new card up to a couple of seconds late.
   */
  const FOCUS_GRACE_MS = 3000;
  /** How far the pages may be zoomed in, from fitting the window. */
  const MAX_ZOOM = 6;
  /** One press of the zoom buttons or keys. */
  const ZOOM_STEP = 1.25;
  /** How far a press travels before it drags the zoomed page rather than clicking. */
  const DRAG_PX = 5;

  type Size = { w: number; h: number };

  let opened = $state<OpenedBook | null>(null);
  let total = $state(1);
  /** The pages in view, in reading order: one, or two side by side. */
  let shown = $state.raw<number[]>([0]);
  /** Their images' sizes, and the text found on them. */
  let sizes = $state.raw<Size[]>([{ w: 1, h: 1 }]);
  let texts = $state.raw<(TextPage | null)[]>([]);
  let selected = $state<{ page: number; id: number } | null>(null);
  let error = $state("");
  let loading = $state(true);
  /** The pages' height when they fit the window; side by side, they share it. */
  let height = $state(1);
  /** Zoom on top of that (1 shows the whole spread), and how far the zoomed spread is moved off centre. */
  let zoom = $state(1);
  let pan = $state.raw({ x: 0, y: 0 });
  /** A press on the zoomed page; once it travels, a drag moving the page about. */
  let drag = $state.raw<{ id: number; x: number; y: number; from: { x: number; y: number }; moving: boolean } | null>(null);
  /** The last press moved the page, so its click mustn't pick the bubble it ended on. */
  let dragged = false;
  /** When the wheel last moved, to tell a fresh turn of it from the tail of a touchpad fling. */
  let lastWheelEvent = 0;
  let ocrAvailable = $state(false);
  /** The OCR model's download, while it's on its way (or why it failed). */
  let ocrModel = $state<OcrStatus | null>(null);
  let ocrDone = $state(0);
  let pdfHasText = $state(false);
  let toast = $state("");
  let debug = $state(false);
  let idle = $state(false);
  /** Music from the folder in Settings, as in VN mode; its controls open from a toolbar button. */
  const music = new Music();
  let musicOpen = $state(false);
  /** The page number being typed into the toolbar's (or full screen's) page box; null while it's closed. */
  let goingTo = $state<number | string | null>(null);

  let stage = $state<HTMLDivElement>();
  let canvases = $state<HTMLCanvasElement[]>([]);
  let strip = $state<HTMLDivElement>();
  let pdf: PdfDocument | null = null;
  let pdfTask: Awaited<ReturnType<typeof openPdf>> | null = null;
  let shownAt = Date.now();
  let lastWheel = 0;
  let loadSeq = 0;
  let disposed = false;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  /** The next spread's images, loading ahead so the page turn is instant. */
  let ahead: HTMLImageElement[] = [];
  /** Whether Gromit's window has the focus, and when it last lost it. */
  let focused = typeof document !== "undefined" && document.hasFocus();
  let blurredAt = 0;

  const isPdf = $derived(opened?.book.format === "pdf");
  const lang = $derived(opened?.book.language || "ja");
  const rtl = $derived(opened?.book.vertical ?? true);
  const pageIndex = $derived(shown[0] ?? 0);
  const lastShown = $derived(shown[shown.length - 1] ?? 0);
  const regionCount = $derived(texts.reduce((n, p) => n + (p ? regionsOf(p).length : 0), 0));
  /** The spread's width for each pixel of its height. */
  const across = $derived(sizes.reduce((sum, s) => sum + s.w / s.h, 0) || 1);
  /** The pages' height on screen, zoomed. */
  const drawn = $derived(height * zoom);
  const twoPages = $derived(settings["manga.spread"]);
  const shifted = $derived(!!opened && settings["manga.shifted"].includes(opened.book.id));
  /** How the pages fall into spreads; wide pages (known for comics) stay on their own. */
  const layout = $derived(spreadsOf(total, (n) => isWide(opened?.pageSizes?.[n]), twoPages, shifted));
  /** For each page, its spread in `layout`. */
  const spreadOf = $derived.by(() => {
    const index: number[] = [];
    layout.forEach((s, i) => s.forEach((p) => (index[p] = i)));
    return index;
  });
  const pageLabel = $derived(shown.length > 1 ? t.s.pagesOf(pageIndex + 1, lastShown + 1, total) : t.s.pageOf(pageIndex + 1, total));
  const thumbs = $derived.by(() => {
    const from = Math.max(0, pageIndex - 12);
    return Array.from({ length: Math.min(total, 25) }, (_, i) => from + i).filter((n) => n < total);
  });
  const chip = $derived.by((): { tone: "good" | "wait"; text: string; title?: string } => {
    if (isPdf && pdfHasText) return { tone: "good", text: t.s.pdfText };
    if (opened?.hasMokuro) return { tone: "good", text: t.s.ready };
    if (!ocrAvailable && ocrModel?.download.running) return { tone: "wait", text: t.s.downloading(downloadPercent(ocrModel)), title: t.s.noEngineHelp };
    if (!ocrAvailable && ocrModel?.download.error) return { tone: "wait", text: t.s.downloadFailed, title: ocrModel.download.error };
    if (!ocrAvailable) return { tone: "wait", text: texts.some((p) => p?.lines.length) ? t.s.ready : t.s.noEngine, title: t.s.noEngineHelp };
    if (isPdf && ocrDone < total) return { tone: "good", text: t.s.reading(ocrDone, total) };
    return { tone: "good", text: t.s.ready };
  });

  /** The spread that page `n` is in. */
  const spreadAt = (n: number) => layout[spreadOf[Math.max(0, Math.min(total - 1, n))]] ?? [Math.max(0, Math.min(total - 1, n))];

  function fitStage() {
    if (!stage) return;
    const pad = ui.focus ? 0 : 32;
    // Side by side, the pages are the same height, as in a printed book.
    const tallest = Math.max(...sizes.map((s) => s.h));
    height = Math.max(1, Math.min(stage.clientHeight - pad, (stage.clientWidth - pad) / across, tallest * MAX_SCALE));
    pan = clampPan(pan);
  }

  /** Keeps the zoomed spread covering the stage: it moves only as far as there's more page to see. */
  function clampPan(p: { x: number; y: number }) {
    if (!stage) return p;
    const room = { x: Math.max(0, (drawn * across - stage.clientWidth) / 2), y: Math.max(0, (drawn - stage.clientHeight) / 2) };
    return { x: Math.max(-room.x, Math.min(room.x, p.x)), y: Math.max(-room.y, Math.min(room.y, p.y)) };
  }

  /** Zooms to `to`, keeping the point `at` (in the window) still; the middle of the stage if none. */
  function zoomTo(to: number, at?: { x: number; y: number }) {
    if (!stage) return;
    const next = Math.max(1, Math.min(MAX_ZOOM, to));
    const r = stage.getBoundingClientRect();
    const p = at ? { x: at.x - r.left - r.width / 2, y: at.y - r.top - r.height / 2 } : { x: 0, y: 0 };
    const ratio = next / zoom;
    zoom = next;
    pan = clampPan({ x: p.x - (p.x - pan.x) * ratio, y: p.y - (p.y - pan.y) * ratio });
  }

  /** Back to the whole spread in view. */
  function fit() {
    zoom = 1;
    pan = { x: 0, y: 0 };
    drag = null;
  }

  /** A zoomed page shows where reading starts (the top, at the right for manga), or where it ends. */
  function toEdge(end: boolean) {
    const right = rtl !== end;
    // Moving the spread right and down shows its left side and top.
    pan = clampPan({ x: right ? -Infinity : Infinity, y: end ? -Infinity : Infinity });
  }

  function onPointerDown(e: PointerEvent) {
    dragged = false;
    if (zoom <= 1 || e.button !== 0 || (e.target as Element).closest?.("button, .hud")) return;
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, from: pan, moving: false };
  }

  function onPointerMove(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moving) {
      // Until it travels it's a click, which on text picks the bubble.
      if (Math.hypot(dx, dy) < DRAG_PX) return;
      drag = { ...drag, moving: true };
      stage?.setPointerCapture(e.pointerId);
    }
    pan = clampPan({ x: drag.from.x + dx, y: drag.from.y + dy });
  }

  function endDrag(e: PointerEvent) {
    if (drag?.id !== e.pointerId) return;
    dragged = drag.moving;
    drag = null;
  }

  /**
   * While the zoomed page is pressed, Hachidori doesn't see the pointer move:
   * a drag over text moves the page rather than selecting the text to look up.
   * It still sees the press and release, so a click closes its pop-up as before.
   */
  function hideMovesFromPopups(e: MouseEvent) {
    if (drag) e.stopImmediatePropagation();
  }

  /** Double-clicking the art (not text, which selects a word) zooms in there, and out again. */
  function onDoubleClick(e: MouseEvent) {
    if ((e.target as Element).closest?.(".region, button, .hud")) return;
    if (zoom > 1) fit();
    else zoomTo(2, { x: e.clientX, y: e.clientY });
  }

  /** The page's text: the PDF's own, or from .mokuro / OCR. */
  async function textFor(n: number): Promise<TextPage | null> {
    if (!opened) return null;
    if (!isPdf) return api.comicText(opened.book.id, n).catch(() => null);
    return null;
  }

  /** Puts a page's text in its slot (if that spread is still showing). */
  function setText(seq: number, slot: number, found: TextPage | null) {
    if (seq !== loadSeq) return;
    const size = sizes[slot];
    // .mokuro sizes the text for its own image; scale it to this one if they differ.
    const fitted = found && size && (found.width !== size.w || found.height !== size.h) ? rescale(found, size.w / found.width, size.h / found.height) : found;
    texts = texts.map((p, i) => (i === slot ? fitted : p));
  }

  /**
   * Shows the spread with page `n` in it. Zoom stays from page to page: a new
   * one opens where its reading starts, or at its end when stepping back to it.
   */
  async function show(n: number, atEnd = false) {
    if (!opened) return;
    const seq = ++loadSeq;
    const target = spreadAt(n);
    loading = true;
    error = "";
    try {
      if (isPdf) {
        if (!pdf) return;
        logPage();
        const turned = target.join() !== shown.join();
        shown = target;
        selected = null;
        texts = target.map(() => null);
        await tick();
        const rendered = [];
        for (const [i, p] of target.entries()) {
          rendered.push(await renderPage(pdf, p, PDF_WIDTH, canvases[i]));
          if (seq !== loadSeq) return;
        }
        sizes = target.map((_, i) => ({ w: canvases[i].width, h: canvases[i].height }));
        fitStage();
        if (turned) toEdge(atEnd);
        shownAt = Date.now();
        loading = false;
        let own = false;
        for (const [i, p] of target.entries()) {
          const { page, viewport } = rendered[i];
          const found = await pageText(page, viewport);
          if (seq !== loadSeq) return;
          own ||= !!found;
          pdfHasText = own;
          // Results are checked against loadSeq before use: a slow OCR of an earlier page mustn't land on this one.
          setText(seq, i, found ?? (ocrAvailable ? await api.ocrImage(opened.book.id, p, canvasBase64(canvases[i])).catch(() => null) : null));
          if (!found && ocrAvailable) refreshOcrProgress();
        }
      } else {
        const book = opened.book.id;
        const images = await Promise.all(
          target.map(async (p) => {
            const img = new Image();
            img.src = bookUrl(book, opened!.pages[p]);
            await img.decode();
            return img;
          }),
        );
        if (seq !== loadSeq) return;
        // The new spread is ready: log the one being left, then swap them at once.
        logPage();
        // The same spread shown again (the OCR model arriving) stays where it was.
        const turned = target.join() !== shown.join();
        shown = target;
        selected = null;
        sizes = images.map((img) => ({ w: img.naturalWidth, h: img.naturalHeight }));
        texts = target.map(() => null);
        fitStage();
        if (turned) toEdge(atEnd);
        shownAt = Date.now();
        loading = false;
        target.forEach((p, i) => textFor(p).then((found) => setText(seq, i, found)));
        // A comic without .mokuro: read the next pages ahead, so they're ready.
        if (ocrAvailable && !opened.hasMokuro) {
          for (let k = 1; k <= 4 && lastShown + k < total; k++) api.comicText(book, lastShown + k, true).catch(() => {});
        }
        if (lastShown < total - 1) {
          ahead = spreadAt(lastShown + 1).map((p) => {
            const img = new Image();
            img.src = bookUrl(book, opened!.pages[p]);
            return img;
          });
        }
      }
      savePosition();
      keepThumbInView();
    } catch (e) {
      if (seq === loadSeq) error = String(e);
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  function rescale(p: TextPage, sx: number, sy: number): TextPage {
    const box = (b: [number, number, number, number]): [number, number, number, number] => [b[0] * sx, b[1] * sy, b[2] * sx, b[3] * sy];
    return {
      width: Math.round(p.width * sx),
      height: Math.round(p.height * sy),
      lines: p.lines.map((l) => ({ ...l, bbox: box(l.bbox), chars: l.chars?.map(box), fontSize: l.fontSize ? l.fontSize * Math.min(sx, sy) : undefined })),
    };
  }

  function savePosition() {
    if (!opened) return;
    const progress = total > 0 ? (lastShown + 1) / total : 0;
    api
      .savePosition(opened.book.id, { chapter: pageIndex, chapterChar: 0, beforeChar: false, chapterProgress: 0, progress })
      .catch(() => {});
    if (lastShown === total - 1 && !opened.book.finishedAt) {
      opened.book.finishedAt = Date.now();
      api.setFinished(opened.book.id, true).catch(() => {});
    }
  }

  /**
   * Logs the pages being left (their text characters and time) for Insights
   * and Tidepool: one row per page, the time shared between the pages with text.
   */
  function logPage() {
    if (!opened || Date.now() - shownAt < 1500) return;
    const read = shown.map((page, i) => ({ page, text: texts[i] })).filter((p) => p.text);
    const share = (Date.now() - shownAt) / Math.max(1, read.length);
    read.forEach(({ page, text }, i) => {
      const body = regionsOf(text!).map((r) => r.text).join("\n");
      api
        .logPage({
          bookId: opened!.book.id,
          chapter: 0,
          page,
          pagesInChapter: total,
          chars: countChars(body),
          words: countWords(body),
          mode: "manga",
          text: body,
          startedAt: Math.round(shownAt + i * share),
          endedAt: Math.round(shownAt + (i + 1) * share),
        })
        .catch(() => {});
    });
  }

  const next = () => lastShown < total - 1 && show(lastShown + 1);
  const prev = () => pageIndex > 0 && show(pageIndex - 1, true);

  /** Opens the page box with this page's number, selected, ready to type over. */
  function openGoTo() {
    goingTo = pageIndex + 1;
  }

  /** Shows the typed page (clamped to the book), and closes the box. */
  function goToTyped() {
    const typed = goingTo;
    const n = Math.round(Number(typed));
    goingTo = null;
    if (typed !== null && typed !== "" && Number.isFinite(n)) show(Math.max(0, Math.min(total - 1, n - 1)));
  }

  function onGoToKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      goToTyped();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      goingTo = null;
    }
  }

  /** Focuses and selects the box as it opens. */
  function selectOnOpen(el: HTMLInputElement) {
    el.focus();
    el.select();
  }

  function setTwoPages(two: boolean) {
    if (two === twoPages) return;
    setSetting("manga.spread", two);
    show(pageIndex);
  }

  /** Pairs this book's pages one later, or back again. */
  function toggleShift() {
    if (!opened) return;
    const id = opened.book.id;
    const list = settings["manga.shifted"];
    setSetting("manga.shifted", list.includes(id) ? list.filter((b) => b !== id) : [...list, id]);
    show(pageIndex);
  }

  async function enterFocus() {
    ui.focus = true;
    wake();
    await getCurrentWindow().setFullscreen(true).catch(() => {});
  }

  async function exitFocus() {
    ui.focus = false;
    await getCurrentWindow().setFullscreen(false).catch(() => {});
  }

  /** Full screen: shows the controls (and pointer) again, until the mouse rests. */
  function wake() {
    idle = false;
    clearTimeout(idleTimer);
    if (ui.focus) idleTimer = setTimeout(() => (idle = true), IDLE_MS);
  }

  function keepThumbInView() {
    tick().then(() => strip?.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest", inline: "center" }));
  }

  // ---- Matcha sync: KOReader's paged position, the 1-based page as text and the share read ----

  /** Another device's page in this book, when it differs from here. */
  let remote = $state<{ at: RemoteProgress; page: number } | null>(null);
  let pushed = "";

  function pushPosition() {
    if (!opened || !syncConfigured() || !settings["sync.positions"]) return;
    const progress = String(pageIndex + 1);
    if (progress === pushed) return;
    pushed = progress;
    api.syncPush(opened.book.id, progress, (pageIndex + 1) / total).catch((e) => console.warn("sync push:", e));
  }

  /** The page here that a synced position means, as Matcha reads one (syncedPosition::pageOf). */
  function pageOf(r: RemoteProgress): number {
    const n = !r.byShare && /^\d{1,9}$/.test(r.progress) ? Number(r.progress) : 0;
    const page = n >= 1 ? n - 1 : Math.round(Math.min(Math.max(r.percentage, 0), 1) * total) - 1;
    return Math.max(0, Math.min(total - 1, page));
  }

  /** Offers another device's place when it differs from here. Returns what the server had. */
  async function pullPosition(): Promise<RemoteProgress | null> {
    if (!opened || !syncConfigured() || !settings["sync.positions"]) return null;
    try {
      const r = await api.syncPull(opened.book.id);
      if (!r || disposed) return r;
      const page = pageOf(r);
      if (page !== pageIndex) remote = { at: r, page };
      return r;
    } catch (e) {
      console.warn("sync pull:", e);
      return null;
    }
  }

  async function goToRemote() {
    if (!remote) return;
    const { page } = remote;
    remote = null;
    await show(page);
    // A recap of the old place is no use at the new one.
    if (recap) {
      closeRecap();
      void showRecap();
    }
  }

  // ---- Previously on… (a recap after a while away; see recap.ts) --------------

  let recap = $state<ExplainState | null>(null);
  let recapSent: ExplainRequest | null = null;
  /** Days away, for the recap's card. */
  let recapAway = 0;

  async function runRecap(request: ExplainRequest) {
    recapSent = request;
    const base = { kind: "recap" as const, line: "", awayDays: request.awayDays };
    recap = { ...base, phase: "loading" };
    try {
      const { text } = await api.explain(request);
      if (recapSent === request) recap = { ...base, phase: "done", text };
    } catch (e) {
      if (recapSent === request) recap = { ...base, phase: "error", error: String(e) };
    }
  }

  function closeRecap() {
    recap = null;
    recapSent = null;
  }

  /**
   * A page's text for a recap: the PDF's own, else from .mokuro or OCR. Without
   * the OCR model there's none to read (asking would start its download).
   */
  async function recapTextOf(n: number): Promise<TextPage | null> {
    if (!opened) return null;
    if (isPdf && pdf) {
      const page = await pdf.getPage(n + 1);
      const own = await pageText(page, page.getViewport({ scale: 1 }));
      if (own) return own;
    }
    if (!opened.hasMokuro && !ocrAvailable) return null;
    return api.comicText(opened.book.id, n).catch(() => null);
  }

  /** A recap of the pages before the ones on screen (which you may not have read). */
  async function showRecap() {
    if (!opened || recap) return;
    const at = opened;
    const context = await pagesBefore(Math.min(...shown), recapTextOf, () => disposed || opened !== at);
    const request = recapRequest(at, context, recapAway, true);
    if (request && !disposed && opened === at && !recap) runRecap(request);
  }

  async function maybeRecap(book: Book, pulled: Promise<RemoteProgress | null>) {
    const away = await recapDue(book, pulled);
    if (away === null || disposed) return;
    recapAway = away;
    await showRecap();
  }

  async function refreshOcrProgress() {
    if (opened) ocrDone = await api.ocrProgress(opened.book.id).catch(() => ocrDone);
  }

  /** Reads the rest of a scanned PDF in the background, nearest pages first, so lookups are ready ahead. */
  async function ocrInBackground() {
    if (!opened || !pdf || !ocrAvailable) return;
    const work = document.createElement("canvas");
    const from = pageIndex;
    const order = [...Array(total).keys()].sort((a, b) => {
      const da = a >= from ? a - from : total + from - a;
      const db = b >= from ? b - from : total + from - b;
      return da - db;
    });
    for (const n of order) {
      if (disposed) return;
      if (shown.includes(n)) continue;
      try {
        const { page, viewport } = await renderPage(pdf, n, PDF_WIDTH, work);
        if (await pageText(page, viewport)) continue;
        await api.ocrImage(opened.book.id, n, canvasBase64(work));
        await refreshOcrProgress();
      } catch {
        return;
      }
      await new Promise((r) => setTimeout(r, 150));
    }
  }

  async function attachPage() {
    if (!opened) return;
    // Two pages showing: the one whose text was clicked, else the first.
    const page = selected?.page ?? pageIndex;
    const slot = Math.max(0, shown.indexOf(page));
    try {
      let image: string;
      let ext = "png";
      if (isPdf && canvases[slot]) image = canvasBase64(canvases[slot]);
      else {
        const blob = await (await fetch(bookUrl(opened.book.id, opened.pages[page]))).blob();
        const bytes = new Uint8Array(await blob.arrayBuffer());
        let binary = "";
        for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
        image = btoa(binary);
        ext = blob.type.includes("png") ? "png" : blob.type.includes("webp") ? "webp" : "jpg";
      }
      await api.ankiAttachPicture(image, `gromit-${opened.book.id.slice(0, 8)}-p${page + 1}.${ext}`);
      flash(t.s.attached);
    } catch (e) {
      flash(String(e));
    }
  }

  /** The pages on screen as one picture, laid out as they're shown: side by side at one height, manga's first page on the right. */
  async function spreadPicture(): Promise<{ image: string; ext: string }> {
    const book = opened!.book.id;
    const pics: (HTMLCanvasElement | ImageBitmap)[] = await Promise.all(
      shown.map(async (n, i) => {
        if (isPdf) return canvases[i];
        // Fetched rather than taken from the <img>, which would taint the canvas (book:// is another origin).
        const blob = await (await fetch(bookUrl(book, opened!.pages[n]))).blob();
        return createImageBitmap(blob);
      }),
    );
    const h = Math.min(PICTURE_HEIGHT, Math.max(...pics.map((p) => p.height)));
    const widths = pics.map((p) => Math.round((p.width * h) / p.height));
    const canvas = document.createElement("canvas");
    canvas.width = widths.reduce((a, b) => a + b, 0);
    canvas.height = h;
    const ctx = canvas.getContext("2d")!;
    ctx.fillStyle = "#fff";
    ctx.fillRect(0, 0, canvas.width, h);
    const order = [...pics.keys()];
    if (rtl) order.reverse();
    let x = 0;
    for (const i of order) {
      ctx.drawImage(pics[i], x, 0, widths[i], h);
      x += widths[i];
    }
    for (const p of pics) if (p instanceof ImageBitmap) p.close();
    const url = canvas.toDataURL("image/webp", 0.85);
    const [, type, image] = /^data:image\/(\w+);base64,(.*)$/.exec(url) ?? [];
    if (!image) throw new Error("Couldn't make a picture of the pages");
    return { image, ext: type === "jpeg" ? "jpg" : type };
  }

  /** Cards you just mined (see mining.rs): adds the pages on screen to them. */
  async function onMined(notes: number[]) {
    if (!opened || !settings["anki.mineScreenshot"] || !notes.length) return;
    // Mined here, not in a browser beside Gromit: this window has the focus, or had it a moment ago.
    if (!focused && Date.now() - blurredAt > FOCUS_GRACE_MS) return;
    const name = `gromit-${opened.book.id.slice(0, 8)}-p${shown.map((n) => n + 1).join("-")}`;
    try {
      const { image, ext } = await spreadPicture();
      for (const note of notes) await api.ankiAttachPicture(image, `${name}.${ext}`, note);
      flash(t.s.mined);
    } catch (e) {
      flash(String(e));
    }
  }

  function flash(s: string) {
    toast = s;
    setTimeout(() => (toast = ""), 3500);
  }

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.metaKey) return;
    if ((e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
    // +, − and 0 zoom, with Ctrl as in a browser or without.
    if (e.key === "+" || e.key === "=" || e.key === "-" || e.key === "_" || e.key === "0") {
      e.preventDefault();
      if (e.key === "0") fit();
      else zoomTo(e.key === "+" || e.key === "=" ? zoom * ZOOM_STEP : zoom / ZOOM_STEP);
      return;
    }
    if (e.ctrlKey) return;
    const forward = rtl ? ["ArrowLeft", "ArrowDown", "PageDown", " "] : ["ArrowRight", "ArrowDown", "PageDown", " "];
    const back = rtl ? ["ArrowRight", "ArrowUp", "PageUp"] : ["ArrowLeft", "ArrowUp", "PageUp"];
    if (forward.includes(e.key)) {
      e.preventDefault();
      next();
    } else if (back.includes(e.key)) {
      e.preventDefault();
      prev();
    } else if (e.key === "Home") show(0);
    else if (e.key === "End") show(total - 1);
    else if (e.key === "Escape") {
      if (musicOpen) musicOpen = false;
      else if (recap) closeRecap();
      else if (selected) selected = null;
      else if (ui.focus) exitFocus();
    } else if (e.key === "F11") {
      e.preventDefault();
      if (ui.focus) exitFocus();
      else enterFocus();
    } else if (e.key === "F8") debug = !debug;
    else if (e.key === "g" || e.key === "G") {
      e.preventDefault();
      openGoTo();
    }
  }

  function onWheel(e: WheelEvent) {
    const px = (d: number) => d * (e.deltaMode === 1 ? 20 : e.deltaMode === 2 ? (stage?.clientHeight ?? 800) : 1);
    // Ctrl and the wheel (or a pinch on a touchpad, which arrives as that) zooms where the pointer is.
    if (e.ctrlKey) {
      e.preventDefault();
      zoomTo(zoom * Math.exp(Math.max(-1, Math.min(1, -px(e.deltaY) / 400))), { x: e.clientX, y: e.clientY });
      return;
    }
    const now = Date.now();
    // A pause before this wheel event: the start of a new turn, not the tail of a touchpad fling.
    const fresh = now - lastWheelEvent > 200;
    lastWheelEvent = now;
    // Zoomed in, the wheel moves about the page. Turned again at its top or bottom, it turns the page.
    if (zoom > 1) {
      e.preventDefault();
      const sideways = e.shiftKey && !e.deltaX;
      const moved = clampPan({ x: pan.x - px(sideways ? e.deltaY : e.deltaX), y: pan.y - px(sideways ? 0 : e.deltaY) });
      const atEdge = !sideways && e.deltaY !== 0 && moved.y === pan.y;
      pan = moved;
      if (!atEdge || !fresh) return;
    }
    if (now - lastWheel < 250) return;
    lastWheel = now;
    if (e.deltaY > 0) next();
    else if (e.deltaY < 0) prev();
  }

  onMount(() => {
    const id = route.url.searchParams.get("id");
    const observer = new ResizeObserver(() => fitStage());
    let pushTimer: ReturnType<typeof setInterval> | undefined;
    /** Stop listening for mined cards and for the window's focus. */
    const unlisten: (() => void)[] = [];
    const keep = (u: () => void) => (disposed ? u() : unlisten.push(u));
    if (stage) observer.observe(stage);
    // Capturing on the window comes before Hachidori's listener on the document.
    window.addEventListener("mousemove", hideMovesFromPopups, true);
    (async () => {
      if (!id) {
        error = "No book was chosen.";
        loading = false;
        return;
      }
      try {
        await loadSettings();
        opened = await api.openBook(id);
        if (disposed) return;
        setDocumentTitle(opened.book.title);
        music.load(opened.book.id);
        if (settings["anki.mineScreenshot"]) {
          api.miningWatch(true).catch(() => {});
          listen<number[]>("anki-notes-added", (e) => onMined(e.payload)).then(keep, () => {});
          // The window's own focus: Hachidori's pop-up is a frame in this page, so focus moving into it still counts.
          getCurrentWindow()
            .onFocusChanged(({ payload }) => {
              if (focused && !payload) blurredAt = Date.now();
              focused = payload;
            })
            .then(keep, () => {});
        }
        ocrAvailable = (await api.ocrStatus().catch(() => ({ available: false }))).available;
        if (opened.book.format === "pdf") {
          const task = await openPdf(bookUrl(opened.book.id, "_gromit/file"));
          // Left while it was starting: cleanup has run, so let it go here.
          if (disposed) {
            task.destroy();
            return;
          }
          pdfTask = task;
          pdf = await task.promise;
          if (disposed) return;
          total = pdf.numPages;
          if (opened.book.pages !== total) api.setPages(opened.book.id, total).catch(() => {});
          // A cover for the library, from the first page.
          if (!opened.book.cover) {
            const c = document.createElement("canvas");
            await renderPage(pdf, 0, 360, c);
            if (disposed) return;
            api.saveCover(opened.book.id, canvasBase64(c)).catch(() => {});
          }
          refreshOcrProgress();
        } else {
          total = opened.pages.length;
        }
        await show(Math.min(Math.max(0, opened.book.chapter), total - 1));
        if (disposed) return;
        pushed = String(pageIndex + 1);
        // opened.book is the book as it was before this opening, so lastOpenedAt is the time before.
        void maybeRecap(opened.book, pullPosition());
        pushTimer = setInterval(pushPosition, 120_000);
        // Pages that need OCR, and no model yet: fetch it, then read these pages again.
        if (!ocrAvailable && !disposed && (isPdf ? !pdfHasText : !opened.hasMokuro)) {
          ocrAvailable = await ensureOcrModel((s) => (ocrModel = s), () => disposed).catch(() => false);
          if (ocrAvailable && !disposed) await show(pageIndex);
        }
        if (isPdf && !pdfHasText && !disposed) ocrInBackground();
      } catch (e) {
        if (disposed) return;
        error = String(e);
        loading = false;
      }
    })();
    return () => {
      disposed = true;
      unlisten.forEach((u) => u());
      api.miningWatch(false).catch(() => {});
      observer.disconnect();
      window.removeEventListener("mousemove", hideMovesFromPopups, true);
      clearTimeout(idleTimer);
      music.dispose();
      clearInterval(pushTimer);
      pushPosition();
      logPage();
      pdfTask?.destroy();
      setDocumentTitle("");
      if (ui.focus) exitFocus();
    };
  });
</script>

<svelte:window
  onkeydown={onKey}
  onpointermove={(e) => {
    wake();
    onPointerMove(e);
  }}
  onpointerdown={(e) => musicOpen && !(e.target as Element).closest?.(".music-wrap") && (musicOpen = false)}
  onpointerup={endDrag}
  onpointercancel={endDrag}
/>

{#snippet musicControl()}
  {#if music.tracks.length}
    <div class="music-wrap">
      <button type="button" class="gel toggle square" class:on={music.playing} aria-expanded={musicOpen} aria-label={t.s.music} title={music.name} onclick={() => (musicOpen = !musicOpen)}>
        {#if music.playing}<span class="eq" aria-hidden="true"><i></i><i></i><i></i></span>{:else}<Icon name="music" size={18} />{/if}
      </button>
      {#if musicOpen}
        <section class="music glass" aria-label={t.s.music}>
          <span class="mtext">
            <b>{music.name}</b>
            <small>{t.s.musicSub(music.track + 1, music.tracks.length)}</small>
          </span>
          <span class="mctl">
            <button type="button" class="round" aria-label={t.s.prevTrack} title={t.s.prevTrack} onclick={() => music.setTrack(music.track - 1)}><Icon name="prev" size={16} /></button>
            <button type="button" class="playorb" aria-label={music.playing ? t.s.pause : t.s.play} title={music.playing ? t.s.pause : t.s.play} onclick={() => music.toggle()}>
              <Icon name={music.playing ? "pause" : "play"} size={18} fill={music.playing ? "none" : "currentColor"} />
            </button>
            <button type="button" class="round" aria-label={t.s.nextTrack} title={t.s.nextTrack} onclick={() => music.setTrack(music.track + 1)}><Icon name="next" size={16} /></button>
            <Icon name="volume" size={16} />
            <input type="range" min="0" max="100" aria-label={t.s.volume} bind:value={music.volume} />
          </span>
        </section>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet layoutControls()}
  <div class="seg" role="group" aria-label={t.s.layout}>
    <button type="button" class="gel toggle" aria-pressed={!twoPages} aria-label={t.s.onePage} title={t.s.onePage} onclick={() => setTwoPages(false)}>
      <Icon name="page" size={18} />
    </button>
    <button type="button" class="gel toggle" aria-pressed={twoPages} aria-label={t.s.twoPages} title={t.s.twoPages} onclick={() => setTwoPages(true)}>
      <Icon name="spread" size={18} />
    </button>
  </div>
  {#if twoPages}
    <button type="button" class="gel toggle square" aria-pressed={shifted} aria-label={t.s.shift} title={t.s.shiftHelp} onclick={toggleShift}>
      <Icon name="shift" size={18} />
    </button>
  {/if}
{/snippet}

{#snippet zoomControls()}
  <div class="seg zoom" role="group" aria-label={t.s.zoom}>
    <button type="button" class="gel" aria-label={t.s.zoomOut} title={t.s.zoomOut} disabled={zoom <= 1} onclick={() => zoomTo(zoom / ZOOM_STEP)}>
      <Icon name="zoom-out" size={18} />
    </button>
    <button type="button" class="gel pct" title={t.s.zoomFit} disabled={zoom <= 1} onclick={fit}>{Math.round(zoom * 100)}%</button>
    <button type="button" class="gel" aria-label={t.s.zoomIn} title={t.s.zoomIn} disabled={zoom >= MAX_ZOOM} onclick={() => zoomTo(zoom * ZOOM_STEP)}>
      <Icon name="zoom-in" size={18} />
    </button>
  </div>
{/snippet}

{#snippet pageCount(cls: string)}
  {#if goingTo !== null}
    <span class="{cls} goto" dir="ltr">
      <input
        type="number"
        inputmode="numeric"
        min="1"
        max={total}
        aria-label={t.s.goToLabel}
        bind:value={goingTo}
        onkeydown={onGoToKey}
        onblur={() => (goingTo = null)}
        {@attach selectOnOpen}
      />
      <small>/ {total}</small>
    </span>
  {:else}
    <button type="button" class="{cls} goto-btn" dir="ltr" title={t.s.goTo} onclick={openGoTo}>{pageLabel}</button>
  {/if}
{/snippet}

<div class="manga" class:focus={ui.focus} class:idle={ui.focus && idle}>
  {#if !ui.focus}
    <div class="toolbar">
      <button type="button" class="gel silver" onclick={() => goto("/")}><Icon name="chevron-left" size={18} />{t.s.library}</button>
      <div class="titles">
        <b {lang}>{opened?.book.title ?? ""}</b>
        <small>{isPdf ? (pdfHasText ? t.s.pdf : t.s.scan) : t.s.manga} · {t.s.regions(regionCount)}</small>
      </div>
      <span class="chip {chip.tone}" title={chip.title}><Icon name="sparkles" size={14} />{chip.text}</span>
      <div class="right">
        {@render musicControl()}
        <button type="button" class="gel toggle" title={t.s.attachHelp} onclick={attachPage}><Icon name="image" size={16} />{t.s.attach}</button>
        {@render layoutControls()}
        <button type="button" class="gel square" aria-label={t.s.fullScreen} title={t.s.fullScreen} onclick={enterFocus}><Icon name="expand" size={18} /></button>
        <div class="nav seg" role="group" aria-label={t.s.pages} dir={rtl ? "rtl" : "ltr"}>
          <button type="button" class="gel" aria-label={t.s.prev} title={t.s.prev} disabled={pageIndex === 0} onclick={prev}>
            <Icon name={rtl ? "chevron" : "chevron-left"} size={18} />
          </button>
          {@render pageCount("count")}
          <button type="button" class="gel" aria-label={t.s.next} title={t.s.next} disabled={lastShown >= total - 1} onclick={next}>
            <Icon name={rtl ? "chevron-left" : "chevron"} size={18} />
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_static_element_interactions (the pointer only moves the zoomed page; keys and buttons do the same) -->
  <div
    class="stage"
    class:zoomed={zoom > 1}
    class:dragging={!!drag?.moving}
    bind:this={stage}
    onwheel={onWheel}
    onpointerdown={onPointerDown}
    ondblclick={onDoubleClick}
    onselectstart={(e) => drag && e.preventDefault()}
    ondragstart={(e) => drag && e.preventDefault()}
    onclickcapture={(e) => {
      if (!dragged) return;
      dragged = false;
      e.stopPropagation();
    }}
  >
    <div class="spread" class:rtl class:two={shown.length > 1} style:height="{drawn}px" style:translate="{pan.x}px {pan.y}px">
      {#each shown as n, i (i)}
        {@const size = sizes[i] ?? sizes[0]}
        {@const k = drawn / size.h}
        <!-- The page at its natural size, scaled as a whole, so the text layer stays on the ink. -->
        {@const binding = shown.length > 1 ? ((i === 0) === rtl ? "left" : "right") : null}
        <div class="slot" class:inner-left={binding === "left"} class:inner-right={binding === "right"} style:width="{size.w * k}px">
          <div class="page" style:width="{size.w}px" style:height="{size.h}px" style:transform="scale({k})">
            {#if isPdf}
              <canvas bind:this={canvases[i]}></canvas>
            {:else if opened}
              <img src={bookUrl(opened.book.id, opened.pages[n])} alt={t.s.page(n + 1)} draggable="false" />
            {/if}
            {#if texts[i]}
              <TextLayer
                page={texts[i]!}
                selected={selected?.page === n ? selected.id : null}
                {lang}
                {debug}
                regionLabel={t.s.region}
                onselect={(id) => (selected = id === null ? null : { page: n, id })}
              />
            {/if}
          </div>
        </div>
      {/each}
    </div>
    <button type="button" class="edge left" aria-label={rtl ? t.s.next : t.s.prev} onclick={() => (rtl ? next() : prev())}></button>
    <button type="button" class="edge right" aria-label={rtl ? t.s.prev : t.s.next} onclick={() => (rtl ? prev() : next())}></button>
    {#if ui.focus}
      <div class="hud fabs">
        {@render musicControl()}
        {@render layoutControls()}
        {@render zoomControls()}
        <button type="button" class="gel silver square" aria-label={t.s.exitFullScreen} title={t.s.exitFullScreen} onclick={exitFocus}><Icon name="shrink" size={18} /></button>
      </div>
      {@render pageCount("hud folio")}
    {/if}
    {#if loading}<div class="loading">{t.s.loading}</div>{/if}
    {#if error}<div class="error glass" role="alert">{error}</div>{/if}
  </div>

  {#if opened && !ui.focus}
    <!-- Zoom sits by the page strip (which scrolls), leaving the toolbar on one row. -->
    <div class="foot">
      <div class="strip glass" role="group" aria-label={t.s.pages} bind:this={strip} dir={rtl ? "rtl" : "ltr"}>
        {#each thumbs as n (n)}
          <button type="button" class="thumb" class:shown={shown.includes(n)} aria-label={t.s.page(n + 1)} aria-current={n === pageIndex ? "page" : undefined} onclick={() => show(n)}>
            {#if !isPdf}<img src={bookUrl(opened.book.id, opened.pages[n])} alt="" loading="lazy" />{:else}<span class="pdfthumb"></span>{/if}
            <span>{n + 1}</span>
          </button>
        {/each}
      </div>
      <div class="zoombar glass">{@render zoomControls()}</div>
    </div>
  {/if}
  {#if remote}
    <div class="remote glass" role="status">
      <Icon name="ereader" size={18} />
      <span><b>{remote.at.device || rs.s.anotherDevice}</b> · {t.s.page(remote.page + 1)} · {ago(remote.at.timestamp * 1000)}</span>
      <button type="button" class="gel small" onclick={goToRemote}>{rs.s.goThere}</button>
      <button type="button" class="gel silver small" onclick={() => (remote = null)}>{rs.s.stayHere}</button>
    </div>
  {/if}
  {#if recap}
    <!-- Over the page read second: the left one, right to left. -->
    <div class="recap" class:ltr={!rtl}>
      <ExplainCard state={recap} {lang} placement="inline" onretry={() => recapSent && runRecap(recapSent)} onclose={closeRecap} />
    </div>
  {/if}
  {#if toast}<div class="toast glass" role="status">{toast}</div>{/if}
</div>

<style>
  .manga {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 18px 14px;
  }
  .manga.focus {
    padding: 0;
    gap: 0;
  }
  .toolbar {
    /* Above the stage, so the music player can open over the page. */
    position: relative;
    z-index: 5;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 12px;
    padding: 6px 8px;
    border-radius: 999px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.84), rgba(255, 255, 255, 0.6));
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 10px 26px rgba(3, 58, 104, 0.14), inset 0 1px 0 #ffffff;
    backdrop-filter: blur(18px) saturate(1.5);
  }
  .titles {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.25;
  }
  .titles b {
    font-size: 16px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .titles small {
    font-size: 12px;
    color: #31506a;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 0 12px;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 700;
    color: #183f0a;
    background: linear-gradient(180deg, #f7fff0, #ddf6c8);
    border: 1px solid #8fcf6a;
  }
  .chip.wait {
    color: #5a3d00;
    background: linear-gradient(180deg, #fffbea, #fdeec2);
    border-color: #e5c66b;
  }
  .right {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .right > .gel {
    height: 42px;
  }
  .square {
    width: 42px;
    padding: 0;
  }
  .seg .gel {
    width: 40px;
    padding: 0;
  }
  .seg .gel.pct {
    width: 52px;
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }
  .music-wrap {
    position: relative;
  }
  .music-wrap > .gel {
    height: 42px;
  }
  /* Playing: the button lights up, with a little equaliser in it. */
  .music-wrap > .gel.on {
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    border-color: #4ea7d8;
  }
  .eq {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 16px;
  }
  .eq i {
    width: 3px;
    height: 16px;
    border-radius: 2px;
    background: linear-gradient(180deg, #5cc8f5, #0a6fb0);
    transform-origin: bottom;
    animation: eq 0.9s ease-in-out infinite;
  }
  .eq i:nth-child(2) {
    animation-delay: -0.3s;
  }
  .eq i:nth-child(3) {
    animation-delay: -0.6s;
  }
  @keyframes eq {
    0%,
    100% {
      transform: scaleY(0.3);
    }
    50% {
      transform: scaleY(1);
    }
  }
  .music {
    position: absolute;
    top: calc(100% + 10px);
    right: 0;
    z-index: 8;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 300px;
    padding: 12px 14px 10px;
    /* Over the page, more opaque than other glass, so the small text reads over the panel lines. */
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.96), rgba(255, 255, 255, 0.88));
  }
  .mtext {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.3;
  }
  .mtext b {
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mtext small {
    font-size: 12px;
    color: var(--ink-soft);
  }
  .mctl {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .mctl input {
    flex: 1;
    min-width: 0;
  }
  .round {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--ink);
    cursor: pointer;
  }
  .round:hover {
    background: rgba(127, 216, 255, 0.28);
  }
  .playorb {
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1px solid #2f8fc6;
    color: #ffffff;
    cursor: pointer;
    background: radial-gradient(circle at 50% 120%, #8ff0ff 0%, #1aa6e6 50%, #0a5fa3 100%);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.7);
  }
  .goto-btn {
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: text;
    border-radius: 8px;
  }
  .goto-btn:hover {
    text-decoration: underline dotted;
  }
  .goto {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .goto input {
    width: 4.5em;
    font: inherit;
    text-align: center;
    padding: 2px 4px;
    border-radius: 6px;
    border: 1px solid var(--line, #9ab);
  }
  .goto small {
    opacity: 0.8;
  }
  .count {
    min-width: 96px;
    text-align: center;
    font-weight: 600;
    font-size: 13px;
    align-self: center;
    white-space: nowrap;
  }
  .stage {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    border-radius: 18px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.5), rgba(220, 240, 252, 0.4));
    box-shadow: inset 0 1px 0 #fff, inset 0 0 40px rgba(0, 80, 140, 0.08), 0 14px 34px rgba(3, 58, 104, 0.14);
  }
  /* Zoomed in: the page, text and all, is dragged about. */
  .stage.zoomed,
  .stage.zoomed :global(.region) {
    cursor: grab;
  }
  .stage.zoomed {
    touch-action: none;
  }
  .stage.dragging,
  .stage.dragging :global(.region) {
    cursor: grabbing;
  }
  /* Full screen: the pages on a dark ground, nothing else. */
  .focus .stage {
    border-radius: 0;
    box-shadow: none;
    background: radial-gradient(ellipse at 50% 40%, #1c3246, #08131d 75%);
  }
  .idle .stage {
    cursor: none;
  }
  /* Full screen: the arrow over vertical text, as in the book reader (the
     vertical I-beam made the pointer lag on Windows). Zoomed, it's the hand. */
  .focus .stage:not(.zoomed) :global(:is(.region.v, .ln.v)) {
    cursor: default;
  }
  /* One page, or two side by side (in reading order: right to left for manga), centred. */
  .spread {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    display: flex;
    box-shadow: 0 18px 40px rgba(0, 40, 80, 0.3), 0 0 0 1px rgba(0, 0, 0, 0.08);
    background: #ffffff;
  }
  .spread.rtl {
    flex-direction: row-reverse;
  }
  .slot {
    position: relative;
    height: 100%;
  }
  .page {
    position: absolute;
    left: 0;
    top: 0;
    transform-origin: 0 0;
  }
  .page img,
  .page canvas {
    display: block;
    width: 100%;
    height: 100%;
    user-select: none;
  }
  /* The shadow of the binding, where the two pages meet. */
  .slot.inner-left::after,
  .slot.inner-right::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    width: 7%;
    pointer-events: none;
  }
  .slot.inner-left::after {
    left: 0;
    background: linear-gradient(90deg, rgba(0, 0, 0, 0.16), rgba(0, 0, 0, 0.04) 35%, transparent);
  }
  .slot.inner-right::after {
    right: 0;
    background: linear-gradient(270deg, rgba(0, 0, 0, 0.16), rgba(0, 0, 0, 0.04) 35%, transparent);
  }
  .edge {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 64px;
    border: 0;
    padding: 0;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.2s ease;
  }
  .edge.left {
    left: 0;
    background: linear-gradient(90deg, rgba(10, 120, 200, 0.14), transparent);
  }
  .edge.right {
    right: 0;
    background: linear-gradient(270deg, rgba(10, 120, 200, 0.14), transparent);
  }
  .edge:hover,
  .edge:focus-visible {
    opacity: 1;
  }
  .idle .edge {
    cursor: none;
  }
  .hud {
    position: absolute;
    z-index: 6;
    transition: opacity 0.3s ease;
  }
  .idle .hud:not(:hover, :focus-within) {
    opacity: 0;
  }
  .fabs {
    top: 14px;
    right: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .fabs > .gel {
    height: 42px;
  }
  .fabs .seg {
    background: rgba(255, 255, 255, 0.82);
  }
  .folio {
    left: 50%;
    bottom: 14px;
    transform: translateX(-50%);
    padding: 4px 12px;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 600;
    color: #e8f3fb;
    background: rgba(8, 19, 29, 0.6);
    pointer-events: none;
  }
  /* The page number in full screen opens the page box too. */
  .folio.goto-btn,
  .folio.goto {
    pointer-events: auto;
  }
  .loading {
    position: absolute;
    inset: auto 0 12px;
    text-align: center;
    color: var(--ink-soft);
    pointer-events: none;
  }
  .focus .loading {
    bottom: 44px;
    color: #b9cfe0;
  }
  .error {
    position: absolute;
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    padding: 16px 22px;
    color: #7a1f0c;
  }
  .foot {
    display: flex;
    gap: 12px;
  }
  .zoombar {
    display: flex;
    align-items: center;
    padding: 0 10px;
    border-radius: 16px;
  }
  .strip {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    padding: 6px;
    overflow-x: auto;
    border-radius: 16px;
  }
  .thumb {
    flex: none;
    width: 52px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 4px 0;
    border-radius: 10px;
    border: 1px solid transparent;
    background: rgba(255, 255, 255, 0.5);
    cursor: pointer;
  }
  .thumb.shown {
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    border-color: #4ea7d8;
  }
  .thumb img,
  .pdfthumb {
    width: 34px;
    height: 48px;
    object-fit: cover;
    border-radius: 3px;
    background: #f2f6f9;
  }
  .thumb span {
    font-size: 11.5px;
    font-weight: 700;
  }
  /* "Previously on…": over the page read second, so the first stays in view. */
  .recap {
    position: fixed;
    z-index: 65;
    left: 20px;
    bottom: 76px;
    width: min(420px, calc(100% - 40px));
  }
  .recap.ltr {
    left: auto;
    right: 20px;
  }
  .remote {
    position: fixed;
    z-index: 64;
    left: 50%;
    top: 136px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px 8px 14px;
    border-radius: 999px;
    font-size: 13px;
  }
  .toast {
    position: absolute;
    left: 50%;
    top: 70px;
    transform: translateX(-50%);
    padding: 10px 16px;
  }
</style>

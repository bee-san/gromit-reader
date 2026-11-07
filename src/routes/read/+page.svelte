<script lang="ts">
  import { rs } from "$lib/reader/strings";
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page as route } from "$app/state";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import {
    api,
    HIGHLIGHT_COLORS,
    type Book,
    type ExplainRequest,
    type HighlightColor,
    type Note,
    type OpenedBook,
    type RemoteProgress,
    type TocEntry,
  } from "$lib/api";
  import { primaryLanguage } from "$lib/books";
  import { ago, i18n } from "$lib/i18n.svelte";
  import { syncConfigured } from "$lib/status.svelte";
  import { toXPointer, fromXPointer, xpointerChapter } from "$lib/reader/xpointer";
  import SelectionBar from "$lib/reader/SelectionBar.svelte";
  import ExplainCard, { type ExplainState } from "$lib/reader/ExplainCard.svelte";
  import Icon from "$lib/Icon.svelte";
  import { loadChapter } from "$lib/chapter";
  import { TextIndex } from "$lib/textindex";
  import { roughly } from "$lib/format";
  import { countChars, countWords } from "$lib/text";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";
  import { settings, setSetting, loadSettings } from "$lib/settings.svelte";
  import { Paginator, type Anchor } from "$lib/reader/paginator";
  import { ReadingSession } from "$lib/reader/session.svelte";
  import { bookProgress, chapterTitle, placeInBook } from "$lib/reader/book";
  import DisplayControls from "$lib/reader/DisplayControls.svelte";
  import SessionStats from "$lib/reader/SessionStats.svelte";
  import Contents from "$lib/reader/Contents.svelte";
  import NotesPanel from "$lib/reader/NotesPanel.svelte";
  import ReaderPanel from "$lib/reader/ReaderPanel.svelte";

  const FONT_MIN = 14;
  const FONT_MAX = 40;

  /** Where to open a chapter: its start, its end, a saved place, or a fraction of its text. */
  type Where = "start" | "end" | { anchor: Anchor } | { fraction: number } | { xpointer: string; percentage: number };

  let opened = $state<OpenedBook | null>(null);
  let chapter = $state(0);
  let page = $state(0);
  let pages = $state(1);
  let vertical = $state(true);
  let error = $state("");
  let loading = $state(true);
  let notes = $state<Note[]>([]);
  let notesOpen = $state(false);
  let drawerOpen = $state(false);
  let contentsOpen = $state(false);
  let hachidori = $state(false);
  /** The current page as character counts: [pageStart, pageEnd). */
  let pageStart = $state(0);
  let pageEnd = $state(0);
  /** The chapter's length as a TextIndex count, and in characters as counted for stats. */
  let chapterTotal = $state(0);
  let chapterChars = $state(0);

  let flow = $state<HTMLDivElement>();
  let content = $state<HTMLDivElement>();

  let pager: Paginator | null = null;
  const session = new ReadingSession();
  /** The place to keep on screen through relayouts; set when a page is turned to. */
  let anchor: Anchor = { chars: 0 };
  let pageText = "";
  let shownAt = 0;
  let pageOnScreen = false;
  let popupOpen = false;
  let lastWheel = 0;
  let loadSeq = 0;
  /** The reader has been left; work still in flight must stop. */
  let disposed = false;

  const lang = $derived(opened?.book.language || "ja");
  const title = $derived(opened?.book.title ?? "");
  const chapterName = $derived(opened ? chapterTitle(opened.toc, chapter) : null);
  const where = $derived(
    opened ? (chapterName ?? rs.s.chapterOf(chapter + 1, opened.spine.length)) : "",
  );
  const progress = $derived(
    opened
      ? bookProgress(opened.spineSizes, chapter, chapterTotal > 0 ? pageEnd / chapterTotal : (page + 1) / pages)
      : 0,
  );
  const pct = $derived(Math.round(progress * 100));
  const bookmarks = $derived(
    notes.filter(
      (n) =>
        n.kind === "bookmark" &&
        n.chapter === chapter &&
        (pageStart === pageEnd
          ? // A page with no text: bookmarks made on it.
            n.beforeChar && n.chapterChar === pageStart
          : !n.beforeChar && n.chapterChar >= pageStart && n.chapterChar < pageEnd),
    ),
  );
  const left = $derived.by(() => {
    if (!opened) return "";
    // This session's pace once it has five minutes behind it, else the pace from the reading log.
    const speed = (session.activeMs >= 5 * 60_000 ? session.charsPerHour : null) ?? opened.charsPerHour;
    const size = opened.spineSizes[chapter] ?? 0;
    const total = opened.spineSizes.reduce((a, b) => a + b, 0);
    // Characters left, estimated from this chapter's characters per byte.
    if (!speed || chapterChars < 200 || size === 0 || total === 0) return where;
    const remaining = total * (1 - progress) * (chapterChars / size);
    return `${where} · ${rs.s.leftAtPace(roughly((remaining / speed) * 3_600_000))}`;
  });

  function placeOf(note: Note): string {
    const name = opened ? chapterTitle(opened.toc, note.chapter) : null;
    return `${name ?? rs.s.chapterShort(note.chapter + 1)} · ${Math.round(note.progress * 100)}%`;
  }

  /** Reads the current page's place and text from the layout. */
  function measurePage() {
    if (!pager) return;
    pageStart = pager.startOfPage(page);
    pageEnd = pager.startOfPage(page + 1);
    pageText = pager.index?.slice(pageStart, pageEnd) ?? "";
  }

  function savePosition() {
    if (!opened) return;
    api
      .savePosition(opened.book.id, {
        chapter,
        chapterChar: anchor.chars,
        beforeChar: anchor.before ?? false,
        chapterProgress: anchor.fraction ?? 0,
        progress,
      })
      .catch((e) => console.error("position:", e));
  }

  /** A page has just come on screen. */
  function shown() {
    if (!pager) return;
    measurePage();
    anchor = pager.anchorOf(page);
    shownAt = Date.now();
    pageOnScreen = true;
    session.touch();
    savePosition();
    picked = null;
    editing = null;
    // The last page of the last chapter: the book is finished.
    if (opened && !opened.book.finishedAt && chapter === opened.spine.length - 1 && page === pages - 1) {
      opened.book.finishedAt = Date.now();
      api.setFinished(opened.book.id, true).catch((e) => console.error("finished:", e));
    }
  }

  /** Records the page that is on screen in the reading log (for Tidepool). */
  async function logPage() {
    if (!opened || !pageOnScreen) return;
    pageOnScreen = false;
    const endedAt = Date.now();
    const chars = countChars(pageText);
    session.pageRead(chars, endedAt - shownAt);
    try {
      await api.logPage({
        bookId: opened.book.id,
        chapter,
        page,
        pagesInChapter: pages,
        chars,
        words: countWords(pageText),
        mode: "reader",
        text: pageText,
        startedAt: shownAt,
        endedAt,
      });
    } catch (e) {
      console.error("reading log:", e);
    }
  }

  async function settle(root: HTMLElement) {
    await tick();
    const images = Array.from(root.querySelectorAll("img")).filter((img) => !img.complete);
    await Promise.race([
      Promise.all(
        images.map(
          (img) =>
            new Promise((done) => {
              img.addEventListener("load", done, { once: true });
              img.addEventListener("error", done, { once: true });
            }),
        ),
      ),
      new Promise((done) => setTimeout(done, 2500)),
    ]);
    await document.fonts.ready;
  }

  async function openChapter(index: number, at: Where) {
    if (!opened || !content || !pager) return;
    const seq = ++loadSeq;
    const wasShown = pageOnScreen;
    void logPage();
    loading = true;
    error = "";
    let replaced = false;
    try {
      const { fragment } = await loadChapter(opened.book.id, opened.spine[index]);
      if (seq !== loadSeq || disposed) return;
      chapter = index;
      content.replaceChildren(fragment);
      replaced = true;
      pager.reindex();
      await settle(content);
      // Leaving the reader mid-load must not lay out (and save a place from) a detached page.
      if (seq !== loadSeq || disposed) return;
      pager.markFigures();
      pager.vertical = vertical;
      pager.layout();
      pages = pager.pages;
      chapterTotal = pager.index?.total ?? 0;
      chapterChars = countChars(pager.index?.slice(0, chapterTotal) ?? "");
      if (at === "start") page = 0;
      else if (at === "end") page = pages - 1;
      else if ("anchor" in at) page = pager.pageOf(at.anchor);
      else if ("xpointer" in at) {
        // Another device's place: its exact point when the path fits this book, else its percentage.
        const hit = fromXPointer(content, at.xpointer);
        const place = placeInBook(opened.spineSizes, at.percentage);
        page = hit
          ? pager.pageOf({ chars: pager.index?.offsetOf(hit.node, hit.offset) ?? 0 })
          : pager.pageOf({ chars: Math.round((place.chapter === index ? place.fraction : 0) * chapterTotal) });
      } else page = pager.pageOf({ chars: Math.round(at.fraction * chapterTotal), fraction: at.fraction });
      pager.show(page);
      shown();
    } catch (e) {
      if (seq === loadSeq) {
        error = String(e);
        // The old page is still there and still being read: time it afresh.
        if (!replaced && wasShown) {
          shownAt = Date.now();
          pageOnScreen = true;
        }
      }
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  function goToPage(n: number) {
    if (!pager || n === page) return;
    void logPage();
    page = n;
    pager.show(page);
    shown();
  }

  async function next() {
    if (!opened || loading) return;
    if (page < pages - 1) goToPage(page + 1);
    else if (chapter < opened.spine.length - 1) await openChapter(chapter + 1, "start");
  }

  async function prev() {
    if (!opened || loading) return;
    if (page > 0) goToPage(page - 1);
    else if (chapter > 0) await openChapter(chapter - 1, "end");
  }

  /** Jumps to a place, in this chapter or another. */
  async function jump(toChapter: number, at: { anchor: Anchor } | { fraction: number }) {
    if (!opened || !pager) return;
    if (toChapter !== chapter || loading) return openChapter(toChapter, at);
    const target =
      "anchor" in at
        ? pager.pageOf(at.anchor)
        : pager.pageOf({ chars: Math.round(at.fraction * chapterTotal), fraction: at.fraction });
    goToPage(target);
  }

  function seek(to: number) {
    if (!opened) return;
    const place = placeInBook(opened.spineSizes, to);
    jump(place.chapter, { fraction: place.fraction });
  }

  function pickEntry(entry: TocEntry) {
    contentsOpen = false;
    drawerOpen = false;
    jump(entry.chapter, { fraction: 0 });
  }

  /** Re-paginates after a resize or a text change, keeping the same place on screen. */
  async function relayout() {
    if (!flow || !pager || loading || !opened) return;
    await tick();
    pager.vertical = vertical;
    pager.layout();
    pages = pager.pages;
    page = pager.pageOf(anchor);
    pager.show(page);
    measurePage();
  }

  function setFont(size: number) {
    setSetting("reader.fontSize", Math.min(FONT_MAX, Math.max(FONT_MIN, size)));
    relayout();
  }

  function setFurigana(on: boolean) {
    setSetting("reader.furigana", on);
    relayout();
  }

  function setVertical(v: boolean) {
    if (v === vertical || !opened) return;
    vertical = v;
    api.setBookVertical(opened.book.id, v).catch((e) => console.error("layout:", e));
    relayout();
  }

  async function toggleBookmark() {
    if (!opened) return;
    try {
      if (bookmarks.length) {
        const gone = new Set(bookmarks.map((b) => b.id));
        await Promise.all([...gone].map((id) => api.deleteNote(id)));
        notes = notes.filter((n) => !gone.has(n.id));
      } else {
        const note = await api.addNote({
          bookId: opened.book.id,
          kind: "bookmark",
          chapter,
          chapterChar: anchor.chars,
          beforeChar: anchor.before ?? false,
          progress,
          excerpt: excerpt(pageText),
          text: "",
        });
        notes = sortNotes([...notes, note]);
      }
    } catch (e) {
      error = String(e);
    }
  }

  async function saveNote(text: string): Promise<boolean> {
    if (!opened) return false;
    try {
      const note = await api.addNote({
        bookId: opened.book.id,
        kind: "note",
        chapter,
        chapterChar: anchor.chars,
        beforeChar: anchor.before ?? false,
        progress,
        excerpt: excerpt(pageText),
        text,
      });
      notes = sortNotes([...notes, note]);
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }

  async function deleteNote(note: Note) {
    try {
      await api.deleteNote(note.id);
      notes = notes.filter((n) => n.id !== note.id);
    } catch (e) {
      error = String(e);
    }
  }

  async function editNote(note: Note, text: string): Promise<boolean> {
    try {
      const saved = await api.updateNote(note.id, text);
      notes = notes.map((n) => (n.id === saved.id ? saved : n));
      return true;
    } catch (e) {
      error = String(e);
      return false;
    }
  }

  function jumpToNote(note: Note) {
    jump(note.chapter, { anchor: { chars: note.chapterChar, before: note.beforeChar } });
    notesOpen = false;
  }

  function excerpt(text: string): string {
    const flat = text.replace(/\s+/g, "");
    return flat.length > 60 ? flat.slice(0, 60) + "…" : flat;
  }

  function sortNotes(list: Note[]): Note[] {
    return list.sort((a, b) => a.chapter - b.chapter || a.chapterChar - b.chapterChar || a.createdAt - b.createdAt);
  }

  function toggleNotes() {
    notesOpen = !notesOpen;
    drawerOpen = false;
  }

  function toggleDrawer() {
    drawerOpen = !drawerOpen;
    notesOpen = false;
  }

  async function enterFocus() {
    ui.focus = true;
    contentsOpen = false;
    await getCurrentWindow().setFullscreen(true).catch(() => {});
  }

  async function exitFocus() {
    ui.focus = false;
    drawerOpen = false;
    await getCurrentWindow().setFullscreen(false).catch(() => {});
  }

  function typing(target: EventTarget | null): boolean {
    const el = target as HTMLElement | null;
    return !!el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));
  }

  function onKey(e: KeyboardEvent) {
    session.touch();
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || typing(e.target)) return;
    // While a Hachidori pop-up is open, its own keys (Escape, entry navigation) come first.
    if (popupOpen) return;
    if (e.key === "Escape") {
      if (contentsOpen || notesOpen || drawerOpen) {
        contentsOpen = notesOpen = drawerOpen = false;
      } else if (ui.focus) exitFocus();
      else return;
      e.preventDefault();
      return;
    }
    if (e.key === "F11") {
      e.preventDefault();
      if (ui.focus) exitFocus();
      else enterFocus();
      return;
    }
    const forward = vertical ? ["ArrowLeft", "ArrowDown", "PageDown", " "] : ["ArrowRight", "ArrowDown", "PageDown", " "];
    const back = vertical ? ["ArrowRight", "ArrowUp", "PageUp"] : ["ArrowLeft", "ArrowUp", "PageUp"];
    if (forward.includes(e.key) || back.includes(e.key)) {
      e.preventDefault();
      // Reading from the keyboard: drop focus from the last control clicked, so
      // its focus ring goes and Enter or Space can't press it by accident.
      (document.activeElement as HTMLElement | null)?.blur?.();
      if (forward.includes(e.key)) next();
      else prev();
    }
  }

  function onWheel(e: WheelEvent) {
    const now = Date.now();
    if (now - lastWheel < 250) return;
    lastWheel = now;
    if (e.deltaY > 0 || e.deltaX > 0) next();
    else if (e.deltaY < 0 || e.deltaX < 0) prev();
  }

  /** Links inside the book (a table of contents, notes) jump to that chapter; a click on a highlight edits it. */
  function onContentClick(e: MouseEvent) {
    const link = (e.target as Element | null)?.closest?.("[data-book-href]");
    if (link && opened) {
      const index = opened.spine.indexOf(link.getAttribute("data-book-href") ?? "");
      if (index >= 0) {
        e.preventDefault();
        openChapter(index, "start");
        return;
      }
    }
    if (!window.getSelection()?.isCollapsed) return;
    const hit = highlightAt(e.clientX, e.clientY);
    editing = hit ? { note: hit, rect: DOMRect.fromRect({ x: e.clientX, y: e.clientY, width: 0, height: 0 }) } : null;
  }

  // ---- Highlights ------------------------------------------------------------

  type Picked = { rect: DOMRect; start: number; end: number; quote: string };
  /** The text selected in the book, while the selection bar shows. */
  let picked = $state<Picked | null>(null);
  /** The highlight clicked on, while its bar shows. */
  let editing = $state<{ note: Note; rect: DOMRect } | null>(null);
  let noteSeed = $state("");

  /** Draws this chapter's highlights with the CSS Custom Highlight API, which leaves the DOM (and Hachidori's scanning) alone. */
  function paintHighlights() {
    if (!pager?.index || typeof CSS === "undefined" || !("highlights" in CSS)) return;
    const index = pager.index;
    for (const color of HIGHLIGHT_COLORS) {
      const ranges: Range[] = [];
      for (const n of notes) {
        if (n.kind !== "highlight" || n.color !== color || n.chapter !== chapter || n.endChar == null) continue;
        const a = index.pointAt(n.chapterChar);
        const b = index.pointAt(n.endChar);
        if (!a || !b) continue;
        const r = document.createRange();
        try {
          r.setStart(a.node, a.offset);
          r.setEnd(b.node, b.offset);
          ranges.push(r);
        } catch {
          // A range that no longer fits the chapter is skipped.
        }
      }
      CSS.highlights.set(`hl-${color}`, new Highlight(...ranges));
    }
  }

  $effect(() => {
    void notes;
    void chapterTotal;
    paintHighlights();
  });

  function readSelection() {
    const sel = window.getSelection();
    if (!sel || sel.isCollapsed || sel.rangeCount === 0 || !content || !pager?.index) {
      picked = null;
      return;
    }
    const range = sel.getRangeAt(0);
    if (!content.contains(range.commonAncestorContainer)) {
      picked = null;
      return;
    }
    const start = pager.index.offsetOf(range.startContainer, range.startOffset);
    const end = pager.index.offsetOf(range.endContainer, range.endOffset);
    const quote = pager.index.slice(start, end).trim();
    if (!quote || end <= start) {
      picked = null;
      return;
    }
    picked = { rect: range.getBoundingClientRect(), start, end, quote };
    editing = null;
  }

  function onSelectionDone() {
    setTimeout(readSelection, 0);
  }

  function onSelectionChange() {
    if (window.getSelection()?.isCollapsed) picked = null;
  }

  /** The highlight under a point on screen. */
  function highlightAt(x: number, y: number): Note | null {
    const caret = document.caretRangeFromPoint(x, y);
    if (!caret || !pager?.index || !content?.contains(caret.startContainer)) return null;
    const at = pager.index.offsetOf(caret.startContainer, caret.startOffset);
    return (
      notes.find((n) => n.kind === "highlight" && n.chapter === chapter && n.endChar != null && at >= n.chapterChar && at < n.endChar) ?? null
    );
  }

  async function addHighlight(color: HighlightColor) {
    if (!opened || !picked) return;
    const p = picked;
    picked = null;
    window.getSelection()?.removeAllRanges();
    try {
      const note = await api.addNote({
        bookId: opened.book.id,
        kind: "highlight",
        chapter,
        chapterChar: p.start,
        endChar: p.end,
        beforeChar: false,
        progress: bookProgress(opened.spineSizes, chapter, chapterTotal ? p.start / chapterTotal : 0),
        excerpt: excerpt(pageText),
        text: "",
        quote: p.quote,
        color,
      });
      notes = sortNotes([...notes, note]);
    } catch (e) {
      error = String(e);
    }
  }

  async function recolorHighlight(color: HighlightColor) {
    if (!editing) return;
    const n = editing.note;
    editing = null;
    try {
      const updated = await api.recolorNote(n.id, color);
      notes = notes.map((x) => (x.id === n.id ? updated : x));
    } catch (e) {
      error = String(e);
    }
  }

  function noteFromSelection() {
    if (!picked) return;
    noteSeed = `「${picked.quote}」\n`;
    picked = null;
    window.getSelection()?.removeAllRanges();
    notesOpen = true;
    drawerOpen = false;
  }

  function copySelection() {
    if (picked) navigator.clipboard.writeText(picked.quote).catch(() => {});
    picked = null;
  }

  // ---- Explanations (Claude Code) ------------------------------------------

  let explaining = $state<ExplainState | null>(null);
  let explainRequest: ExplainRequest | null = null;

  async function runExplain(request: ExplainRequest) {
    explainRequest = request;
    const base = { kind: request.kind, line: request.line ?? "", awayDays: request.awayDays };
    explaining = { ...base, phase: "loading" };
    try {
      const { text } = await api.explain(request);
      if (explainRequest === request) explaining = { ...base, phase: "done", text };
    } catch (e) {
      if (explainRequest === request) explaining = { ...base, phase: "error", error: String(e) };
    }
  }

  function explainLine(line: string, start: number) {
    if (!opened || !pager?.index) return;
    runExplain({
      kind: "line",
      line,
      context: pager.index.slice(Math.max(0, start - 1500), start),
      title: opened.book.title,
      language: primaryLanguage(opened.book.language),
      answerIn: i18n.lang,
    });
  }

  function explainScene() {
    if (!opened || !pager?.index) return;
    runExplain({
      kind: "scene",
      context: pager.index.slice(0, pageEnd),
      title: opened.book.title,
      language: primaryLanguage(opened.book.language),
      answerIn: i18n.lang,
    });
  }

  // ---- Previously on… (a recap after a while away) ----------------------------

  /** At most this much of the text before your place goes into a recap (claude.rs keeps as much). */
  const RECAP_CHARS = 12_000;
  /** With less than this before your place, there's nothing to recap. */
  const RECAP_MIN_CHARS = 300;
  /** How many earlier chapters a recap reaches back into, when this one has just begun. */
  const RECAP_CHAPTERS_BACK = 3;
  const DAY_MS = 86_400_000;

  /** Days since the book was last opened, or read on another device, for the recap's card. */
  let recapAway = 0;

  /**
   * The text before the page on screen, up to RECAP_CHARS, reaching back into
   * earlier chapters. The page on screen is left out: you may not have read it.
   */
  async function textBeforePage(): Promise<string> {
    if (!opened || !pager?.index) return "";
    const book = opened;
    const at = chapter;
    let text = pager.index.slice(Math.max(0, pageStart - RECAP_CHARS), pageStart).trim();
    for (let i = at - 1; i >= 0 && i >= at - RECAP_CHAPTERS_BACK && text.length < RECAP_CHARS; i--) {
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

  async function showRecap() {
    if (!opened || explaining) return;
    const book = opened;
    const context = await textBeforePage();
    if (disposed || explaining || opened !== book || countChars(context) < RECAP_MIN_CHARS) return;
    runExplain({
      kind: "recap",
      context,
      title: book.book.title,
      language: primaryLanguage(book.book.language),
      answerIn: i18n.lang,
      awayDays: recapAway,
    });
  }

  /**
   * On opening a book: a recap of where you left off, if it was last opened
   * (here, or on Matcha) claude.recapDays or more ago and Claude Code is set up.
   */
  async function maybeRecap(book: Book, pulled: Promise<RemoteProgress | null>) {
    if (!settings["claude.recap"] || book.finishedAt || !book.lastOpenedAt) return;
    const days = Math.max(1, settings["claude.recapDays"]);
    const elsewhere = ((await pulled)?.timestamp ?? 0) * 1000;
    const away = Math.floor((Date.now() - Math.max(book.lastOpenedAt, elsewhere)) / DAY_MS);
    if (away < days || disposed) return;
    const claude = await api.claudeStatus().catch(() => null);
    if (!claude?.available || disposed) return;
    recapAway = away;
    await showRecap();
  }

  // ---- Matcha sync -----------------------------------------------------------

  /** Another device's place in this book, when it differs from here. */
  let remote = $state<RemoteProgress | null>(null);
  let pushed = "";

  function currentXPointer(): string | null {
    if (!pager?.index || !content) return null;
    const p = pager.index.pointAt(anchor.chars);
    return p ? toXPointer(content, chapter, p.node, p.offset) : null;
  }

  function pushPosition() {
    if (!opened || !syncConfigured() || !settings["sync.positions"]) return;
    const xp = currentXPointer();
    if (!xp || xp === pushed) return;
    pushed = xp;
    api.syncPush(opened.book.id, xp, progress).catch((e) => console.warn("sync push:", e));
  }

  /** Offers another device's place when it differs from here. Returns what the server had. */
  async function pullPosition(): Promise<RemoteProgress | null> {
    if (!opened || !syncConfigured() || !settings["sync.positions"]) return null;
    try {
      const r = await api.syncPull(opened.book.id);
      if (r && Math.abs(r.percentage - progress) > 0.005 && !disposed) remote = r;
      return r;
    } catch (e) {
      console.warn("sync pull:", e);
      return null;
    }
  }

  async function goToRemote() {
    if (!opened || !remote) return;
    const r = remote;
    remote = null;
    const target = xpointerChapter(r.progress);
    if (target !== null && target >= 0 && target < opened.spine.length) {
      await openChapter(target, { xpointer: r.progress, percentage: r.percentage });
    } else {
      seek(r.percentage);
    }
    // A recap of the old place is no use at the new one.
    if (explaining?.kind === "recap") {
      explaining = null;
      explainRequest = null;
      await tick();
      void showRecap();
    }
  }

  // Hachidori's content script reports its pop-up (overlay mode, docs/overlay-mode.md).
  function onPopupShown() {
    if (!popupOpen) session.popups += 1;
    popupOpen = true;
  }
  function onPopupHidden() {
    popupOpen = false;
  }

  onMount(() => {
    const id = route.url.searchParams.get("id");
    let observer: ResizeObserver | undefined;
    let stopCloseListener: (() => void) | undefined;
    let frame = 0;
    const touch = () => session.touch();
    content?.addEventListener("click", onContentClick);
    content?.addEventListener("mouseup", onSelectionDone);
    content?.addEventListener("keyup", onSelectionDone);
    document.addEventListener("selectionchange", onSelectionChange);
    let pushTimer: ReturnType<typeof setInterval> | undefined;
    window.addEventListener("hachidori-popup-shown", onPopupShown);
    window.addEventListener("hachidori-popup-hidden", onPopupHidden);
    window.addEventListener("pointermove", touch, { passive: true });
    window.addEventListener("pointerdown", touch, { passive: true });

    (async () => {
      if (!id) {
        error = rs.s.noBook;
        loading = false;
        return;
      }
      try {
        await loadSettings();
        const book = await api.openBook(id);
        if (disposed) return;
        opened = book;
        vertical = opened.book.vertical;
        setDocumentTitle(opened.book.title);
        const notesLoaded = api
          .listNotes(id)
          .then((n) => (notes = sortNotes(n)))
          .catch((e) => {
            console.error("notes:", e);
            return [] as Note[];
          });
        api.hachidoriInfo().then((h) => (hachidori = h.supported && h.prepared)).catch(() => {});
        await tick();
        if (flow && content) pager = new Paginator(flow, content);
        const b = opened.book;
        const start = Math.min(Math.max(0, b.chapter), opened.spine.length - 1);
        await openChapter(
          start,
          b.chapterChar === null
            ? { fraction: b.chapterProgress }
            : { anchor: { chars: b.chapterChar, before: b.beforeChar, fraction: b.chapterProgress } },
        );
        if (disposed) return;
        session.start();
        // Opened from a highlight or note elsewhere (?note=<id>): go to it.
        const noteId = Number(route.url.searchParams.get("note"));
        if (noteId) {
          const target = (await notesLoaded).find((n) => n.id === noteId);
          if (target) jumpToNote(target);
        }
        const pulled = pullPosition();
        // b is the book as it was before this opening, so lastOpenedAt is the time before.
        if (!noteId) void maybeRecap(b, pulled);
        pushTimer = setInterval(pushPosition, 120_000);
        observer = new ResizeObserver(() => {
          cancelAnimationFrame(frame);
          frame = requestAnimationFrame(() => relayout());
        });
        // The flow's own size is set by the paginator, so watch the page around it.
        if (flow?.parentElement) observer.observe(flow.parentElement);
      } catch (e) {
        error = String(e);
        loading = false;
      }
    })();

    // Log the last page before the window closes.
    getCurrentWindow()
      .onCloseRequested(async () => {
        await logPage();
      })
      .then((stop) => (stopCloseListener = stop));

    return () => {
      disposed = true;
      observer?.disconnect();
      cancelAnimationFrame(frame);
      stopCloseListener?.();
      session.stop();
      content?.removeEventListener("click", onContentClick);
      content?.removeEventListener("mouseup", onSelectionDone);
      content?.removeEventListener("keyup", onSelectionDone);
      document.removeEventListener("selectionchange", onSelectionChange);
      clearInterval(pushTimer);
      pushPosition();
      if (typeof CSS !== "undefined" && "highlights" in CSS) for (const c of HIGHLIGHT_COLORS) CSS.highlights.delete(`hl-${c}`);
      window.removeEventListener("hachidori-popup-shown", onPopupShown);
      window.removeEventListener("hachidori-popup-hidden", onPopupHidden);
      window.removeEventListener("pointermove", touch);
      window.removeEventListener("pointerdown", touch);
      void logPage();
      setDocumentTitle("");
      if (ui.focus) exitFocus();
    };
  });
</script>

<svelte:window onkeydown={onKey} />

{#snippet displayControls(stacked: boolean)}
  <DisplayControls
    {vertical}
    furigana={settings["reader.furigana"]}
    bookmarked={bookmarks.length > 0}
    {stacked}
    onvertical={setVertical}
    onfurigana={setFurigana}
    onsmaller={() => setFont(settings["reader.fontSize"] - 2)}
    onlarger={() => setFont(settings["reader.fontSize"] + 2)}
    onbookmark={toggleBookmark}
  />
{/snippet}

<div class="reader" class:focus={ui.focus}>
  {#if !ui.focus}
    <div class="toolbar">
      <button type="button" class="gel silver" onclick={() => goto("/")}>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>{rs.s.library}
      </button>
      <div class="where">
        <b {lang}>{title}</b>
        <button type="button" class="chapter" {lang} aria-expanded={contentsOpen} onclick={() => (contentsOpen = !contentsOpen)}>
          {where}<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 10 5 5 5-5" /></svg>
        </button>
        {#if contentsOpen && opened}
          <button type="button" class="scrim" aria-label={rs.s.closeContents} onclick={() => (contentsOpen = false)}></button>
          <div class="contents glass">
            <span class="eyebrow">{rs.s.contents}</span>
            <Contents toc={opened.toc} {chapter} {lang} onpick={pickEntry} />
          </div>
        {/if}
      </div>
      <div class="tools">
        {@render displayControls(false)}
        {#if settings["claude.scene"]}
          <button type="button" class="gel toggle icon-only" aria-pressed={explaining?.kind === "scene"} onclick={explainScene} title={rs.s.sceneSoFar} aria-label={rs.s.sceneSoFar}>
            <Icon name="sparkles" size={18} />
          </button>
        {/if}
        <button type="button" class="gel toggle" aria-pressed={notesOpen} onclick={toggleNotes}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3.5h10.5a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6zM6 3.5v17M9.5 8h5.5M9.5 11.5h5.5" /></svg>{rs.s.notes}
        </button>
        <button type="button" class="gel" onclick={enterFocus} title={rs.s.fullScreenKey}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" /></svg>{rs.s.fullScreen}
        </button>
        {#if opened}
          <a class="gel green vn-link" href="/vn?id={encodeURIComponent(opened.book.id)}" title={rs.s.vnModeHelp}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 5h16v10H10l-6 4z" /></svg>{rs.s.vnMode}
          </a>
        {/if}
      </div>
    </div>
  {/if}

  <div class="body">
    <div class="main">
      <div class="paper" onwheel={onWheel}>
        {#if !ui.focus}<span class="runhead" {lang}>{title}{chapterName && chapterName !== title ? ` · ${chapterName}` : ""}</span>{/if}
        {#if bookmarks.length}<span class="ribbon" aria-hidden="true"></span>{/if}
        <div
          class="flow"
          class:vertical
          class:no-furigana={!settings["reader.furigana"]}
          bind:this={flow}
          style:--fs="{settings['reader.fontSize']}px"
          {lang}
        >
          <div class="content" bind:this={content}></div>
        </div>
        <button type="button" class="edge left" aria-label={vertical ? rs.s.nextPage : rs.s.prevPage} onclick={() => (vertical ? next() : prev())}></button>
        <button type="button" class="edge right" aria-label={vertical ? rs.s.prevPage : rs.s.nextPage} onclick={() => (vertical ? prev() : next())}></button>
        {#if ui.focus}
          <div class="fabs">
            <button type="button" class="fab gel silver" aria-label={rs.s.notes} title={rs.s.notes} aria-expanded={notesOpen} onclick={toggleNotes}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3.5h10.5a2 2 0 0 1 2 2v13a2 2 0 0 1-2 2H6zM6 3.5v17M9.5 8h5.5M9.5 11.5h5.5" /></svg>
            </button>
            <button type="button" class="fab gel silver" aria-label={rs.s.settingsAndStats} title={rs.s.settingsAndStats} aria-expanded={drawerOpen} onclick={toggleDrawer}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h10M18 7h2M4 17h4M12 17h8" /><circle cx="16" cy="7" r="2" /><circle cx="10" cy="17" r="2" /></svg>
            </button>
            <button type="button" class="fab gel silver" aria-label={rs.s.exitFullScreen} title={rs.s.exitFullScreenKey} onclick={exitFocus}>
              <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" /></svg>
            </button>
          </div>
          <div class="line" aria-hidden="true"><span style:width="{progress * 100}%"></span></div>
          <span class="pct-corner">{pct}%</span>
        {:else}
          <span class="folio" title={rs.s.pageInChapter}>{page + 1} / {pages}</span>
        {/if}
        {#if loading}<div class="loading">{rs.s.loading}</div>{/if}
        {#if error}
          <div class="error glass" role="alert">
            <p>{error}</p>
            <button type="button" class="gel silver small" onclick={() => (error = "")}>{rs.s.dismiss}</button>
          </div>
        {/if}
      </div>

      {#if !ui.focus}
        <div class="seekbar">
          <span class="pct">{pct}%</span>
          <input
            type="range"
            min="0"
            max="1000"
            value={Math.round(progress * 1000)}
            style:--p="{progress * 100}%"
            aria-label={rs.s.positionInBook}
            onchange={(e) => seek(Number(e.currentTarget.value) / 1000)}
          />
          <span class="left" {lang}>{left}</span>
        </div>
      {/if}
    </div>

    {#if !ui.focus}
      <aside class="side">
        <section class="card glass" aria-labelledby="session-title">
          <h2 id="session-title" class="eyebrow">{rs.s.thisSession}</h2>
          <SessionStats {session} popups={hachidori} />
        </section>
      </aside>
    {/if}
  </div>

  {#if drawerOpen && ui.focus && opened}
    <ReaderPanel
      {title}
      {lang}
      {where}
      {progress}
      {left}
      {session}
      popups={hachidori}
      toc={opened.toc}
      {chapter}
      onseek={seek}
      onpick={pickEntry}
      onnotes={toggleNotes}
      onclose={() => (drawerOpen = false)}
      onexit={exitFocus}
    >
      {#snippet display()}{@render displayControls(true)}{/snippet}
    </ReaderPanel>
  {/if}

  {#if remote}
    <div class="remote glass" role="status">
      <Icon name="ereader" size={18} />
      <span><b>{remote.device || rs.s.anotherDevice}</b> · {Math.round(remote.percentage * 100)}% · {ago(remote.timestamp * 1000)}</span>
      <button type="button" class="gel small" onclick={goToRemote}>{rs.s.goThere}</button>
      <button type="button" class="gel silver small" onclick={() => (remote = null)}>{rs.s.stayHere}</button>
    </div>
  {/if}

  {#if picked}
    <SelectionBar
      rect={picked.rect}
      explain={settings["claude.line"]}
      oncolor={addHighlight}
      onnote={noteFromSelection}
      onexplain={() => {
        if (picked) explainLine(picked.quote, picked.start);
        picked = null;
      }}
      oncopy={copySelection}
    />
  {:else if editing}
    <SelectionBar
      rect={editing.rect}
      current={editing.note.color || null}
      explain={settings["claude.line"]}
      oncolor={recolorHighlight}
      onexplain={() => {
        if (editing) explainLine(editing.note.quote, editing.note.chapterChar);
        editing = null;
      }}
      ondelete={() => {
        if (editing) deleteNote(editing.note);
        editing = null;
      }}
    />
  {/if}

  {#if explaining && opened}
    <ExplainCard
      state={explaining}
      {lang}
      onscene={settings["claude.scene"] ? explainScene : undefined}
      onretry={() => explainRequest && runExplain(explainRequest)}
      onclose={() => {
        explaining = null;
        explainRequest = null;
      }}
    />
  {/if}

  {#if notesOpen && opened}
    <NotesPanel
      {title}
      {lang}
      {notes}
      seed={noteSeed}
      here="{where} · {pct}%"
      {placeOf}
      onsave={saveNote}
      onedit={editNote}
      onjump={jumpToNote}
      ondelete={deleteNote}
      onclose={() => {
        notesOpen = false;
        noteSeed = "";
      }}
    />
  {/if}
</div>

<style>
  .reader {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 18px 16px;
  }
  .reader.focus {
    padding: 0;
    gap: 0;
  }
  svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .toolbar {
    position: relative;
    z-index: 20;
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
  .where {
    position: relative;
    flex: 1 1 160px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.25;
  }
  .where b {
    font-family: var(--serif-ja);
    font-size: 16px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chapter {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    padding: 0;
    border: 0;
    background: none;
    font-size: 12px;
    color: #31506a;
    cursor: pointer;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .chapter:hover {
    color: var(--accent);
  }
  .chapter svg {
    width: 14px;
    height: 14px;
    flex: none;
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 1;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .contents {
    position: absolute;
    z-index: 2;
    top: calc(100% + 10px);
    left: 0;
    width: min(360px, 80vw);
    max-height: 60vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    animation: pop 0.16s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.98);
    }
  }
  .tools {
    margin-left: auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .tools > .gel {
    height: 42px;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 16px;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .side {
    flex: 0 0 280px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  @media (max-width: 1180px) {
    .side {
      display: none;
    }
  }
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 18px;
  }
  .card h2 {
    margin: 0;
  }

  .paper {
    position: relative;
    flex: 1;
    min-height: 0;
    border-radius: 14px;
    background: linear-gradient(180deg, #fffefa 0%, #fbf6ea 100%);
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 18px 44px rgba(3, 58, 104, 0.22), inset 0 1px 0 #ffffff;
    overflow: hidden;
  }
  .reader.focus .paper {
    border-radius: 0;
    border: 0;
    box-shadow: none;
  }
  .runhead {
    position: absolute;
    top: 18px;
    left: 24px;
    right: 72px;
    font-size: 11.5px;
    letter-spacing: 0.08em;
    color: #6b5a44;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .folio {
    position: absolute;
    bottom: 14px;
    left: 0;
    right: 0;
    text-align: center;
    font-size: 11.5px;
    color: #6b5a44;
    pointer-events: none;
  }
  .ribbon {
    position: absolute;
    top: 0;
    right: 28px;
    width: 22px;
    height: 54px;
    background: linear-gradient(180deg, #ff8a7a, #d9351f);
    clip-path: polygon(0 0, 100% 0, 100% 100%, 50% 80%, 0 100%);
    filter: drop-shadow(0 2px 2px rgba(120, 20, 0, 0.3));
    z-index: 3;
  }
  .reader.focus .ribbon {
    right: 190px;
  }

  .flow {
    position: absolute;
    inset: 52px 64px;
    overflow: hidden;
    column-fill: auto;
    font-family: var(--serif-ja);
    font-size: var(--fs);
    line-height: 1.85;
    color: var(--paper-ink);
    text-align: justify;
    font-kerning: normal;
  }
  .reader.focus .flow {
    inset: 72px 12% 56px;
  }
  .flow.vertical {
    writing-mode: vertical-rl;
    text-orientation: mixed;
  }

  /* The book's own markup, after chapter.ts has cleaned it. */
  .flow :global(p) {
    margin: 0;
  }
  .flow :global(:is(h1, h2, h3, h4, h5, h6)) {
    font-size: 1.25em;
    line-height: 1.5;
    margin-block: 1em;
    margin-inline: 0;
    font-weight: 700;
    break-after: avoid;
  }
  .flow :global(img) {
    max-width: var(--page-w);
    max-height: var(--page-h);
    object-fit: contain;
    break-inside: avoid;
  }
  .flow :global(svg) {
    display: block;
    width: var(--page-w);
    height: var(--page-h);
    break-inside: avoid;
  }
  /* A big picture on its own (see Paginator.markFigures): one page, centred. */
  .flow :global(.figure) {
    display: flex;
    align-items: center;
    justify-content: center;
    block-size: var(--page-block);
    inline-size: 100%;
    margin: 0;
    padding: 0;
    text-indent: 0;
    break-before: column;
    break-after: column;
    break-inside: avoid;
  }
  .flow :global(img.figure) {
    object-fit: contain;
  }
  .flow :global(rt) {
    font-size: 0.5em;
  }
  .flow.no-furigana :global(rt) {
    display: none;
  }
  .flow :global(:is(.tcy, .tate-chu-yoko)) {
    text-combine-upright: all;
  }
  .flow :global(.em-sesame) {
    text-emphasis-style: sesame;
  }
  .flow :global(.em-dot) {
    text-emphasis-style: dot;
  }
  .flow :global(.upright) {
    text-orientation: upright;
  }
  .flow :global(.sideways) {
    text-orientation: sideways;
  }
  .flow :global(a[data-book-href]) {
    color: #0a5f9e;
    cursor: pointer;
  }

  .edge {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 56px;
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
  .reader.focus .edge {
    width: 10%;
  }

  .fabs {
    position: absolute;
    z-index: 6;
    top: 14px;
    right: 16px;
    display: flex;
    gap: 8px;
  }
  .fab {
    width: 46px;
    height: 46px;
    padding: 0;
    opacity: 0.8;
    transition: opacity 0.2s ease;
  }
  .fab:hover,
  .fab:focus-visible,
  .fab[aria-expanded="true"] {
    opacity: 1;
  }
  .fab svg {
    width: 20px;
    height: 20px;
  }
  .line {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(10, 70, 120, 0.1);
  }
  .line span {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, #2aa3e6, #6fd544);
  }
  .pct-corner {
    position: absolute;
    right: 18px;
    bottom: 14px;
    font-size: 12px;
    color: #6b5a44;
  }

  .loading {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--ink-soft);
    background: rgba(255, 253, 247, 0.65);
  }
  .error {
    position: absolute;
    z-index: 8;
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    max-width: 70%;
    padding: 16px 22px;
    color: #7a1f0c;
  }
  .error p {
    margin: 0 0 10px;
  }

  .vn-link {
    height: 42px;
    text-decoration: none;
  }
  .icon-only {
    width: 42px;
    padding: 0;
  }
  .remote {
    position: fixed;
    z-index: 64;
    left: 50%;
    top: 70px;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px 8px 14px;
    border-radius: 999px;
    font-size: 13px;
  }
  .seekbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
    padding: 4px 20px;
    border-radius: 999px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.84), rgba(255, 255, 255, 0.6));
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 10px 26px rgba(3, 58, 104, 0.12), inset 0 1px 0 #ffffff;
    backdrop-filter: blur(18px) saturate(1.5);
  }
  .seekbar .pct {
    min-width: 44px;
    font-family: var(--round);
    font-weight: 800;
    font-size: 18px;
  }
  .seekbar input {
    flex: 1 1 200px;
    min-width: 0;
  }
  .seekbar .left {
    font-size: 13px;
    color: #31506a;
  }

  /* Teatime: cream paper with a warm edge, a jam ribbon, and a knitted scarf
     for the seek bar with a ball of yarn to drag. */
  :global(:root[data-theme="teatime"]) {
    .toolbar,
    .seekbar {
      isolation: isolate;
      background: var(--tt-custard);
      border: 2px solid var(--tt-biscuit);
      box-shadow: var(--tt-clay-shadow);
      backdrop-filter: none;
    }
    .toolbar {
      padding: 8px 10px;
    }
    .seekbar {
      position: relative;
      padding: 6px 22px;
    }
    .toolbar::before,
    .seekbar::before {
      content: "";
      position: absolute;
      inset: 4px;
      z-index: -1;
      border: 2px dashed var(--tt-seam);
      border-radius: 999px;
      pointer-events: none;
    }
    .chapter,
    .seekbar .left {
      color: var(--tt-milky);
    }
    .chapter:hover {
      color: var(--tt-jam);
    }
    .paper {
      border-radius: 18px;
      background: var(--tt-paper);
      border: 2px solid #e5d0a4;
      box-shadow: inset 0 0 70px rgba(190, 145, 80, 0.2), inset 0 2px 0 rgba(255, 255, 255, 0.9), 0 5px 0 #d9bd88,
        0 22px 40px rgba(60, 32, 10, 0.32);
    }
    .reader.focus .paper {
      border-radius: 0;
      border: 0;
      box-shadow: inset 0 0 120px rgba(190, 145, 80, 0.18);
    }
    .runhead,
    .folio,
    .pct-corner {
      color: #8a6a48;
    }
    .ribbon {
      top: -2px;
      width: 20px;
      height: 68px;
      background: linear-gradient(180deg, #c9573f, #a63c2a);
      filter: drop-shadow(0 2px 2px rgba(80, 20, 5, 0.35));
    }
    .flow :global(a[data-book-href]) {
      color: var(--tt-jam);
    }
    .edge.left {
      background: linear-gradient(90deg, rgba(150, 90, 40, 0.14), transparent);
    }
    .edge.right {
      background: linear-gradient(270deg, rgba(150, 90, 40, 0.14), transparent);
    }
    .line {
      height: 4px;
      background: rgba(150, 100, 45, 0.15);
    }
    .line span {
      background: var(--tt-scarf);
    }
    .loading {
      background: rgba(252, 245, 227, 0.7);
    }
    .error {
      color: var(--tt-jam-deep);
    }
    .seekbar .pct {
      color: #4a2a12;
    }
    .seekbar input {
      appearance: none;
      height: 26px;
      background: transparent;
      cursor: pointer;
    }
    .seekbar input::-webkit-slider-runnable-track {
      height: 12px;
      border-radius: 999px;
      background:
        linear-gradient(90deg, transparent var(--p, 0%), var(--tt-dimple) var(--p, 0%)),
        var(--tt-scarf);
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.3);
    }
    .seekbar input::-webkit-slider-thumb {
      appearance: none;
      width: 24px;
      height: 24px;
      margin-top: -6px;
      border: 0;
      border-radius: 50%;
      background: var(--tt-yarn) center / contain no-repeat;
      filter: drop-shadow(0 2px 1px rgba(60, 30, 8, 0.35));
    }
  }
</style>

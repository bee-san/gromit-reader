<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page as route } from "$app/state";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, type OpenedBook } from "$lib/api";
  import { loadChapter } from "$lib/chapter";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";

  // Pagination: the chapter is one CSS multi-column flow whose columns are
  // exactly one page. In vertical text (縦書き) the columns stack downwards
  // and lines fill each page right to left, so pages always break between
  // lines. GAP is the space between pages in that flow; it is never on screen.
  const GAP = 96;

  let opened = $state<OpenedBook | null>(null);
  let chapter = $state(0);
  let page = $state(0);
  let pages = $state(1);
  let vertical = $state(true);
  let fontSize = $state(22);
  let error = $state("");
  let loading = $state(true);

  let flow = $state<HTMLDivElement>();
  let content = $state<HTMLDivElement>();

  let pageSize = 0; // the page's length along the column flow, in px
  let shownAt = 0;
  let pageOnScreen = false;
  let lastWheel = 0;

  const progress = $derived(
    opened ? Math.min(1, (chapter + (page + 1) / pages) / Math.max(1, opened.spine.length)) : 0,
  );

  function layout() {
    if (!flow) return;
    const w = flow.clientWidth;
    const h = flow.clientHeight;
    pageSize = vertical ? h : w;
    flow.style.setProperty("--page-w", `${w}px`);
    flow.style.setProperty("--page-h", `${h}px`);
    flow.style.columnWidth = `${pageSize}px`;
    flow.style.columnGap = `${GAP}px`;
    const total = vertical ? flow.scrollHeight : flow.scrollWidth;
    pages = Math.max(1, Math.round((total + GAP) / (pageSize + GAP)));
  }

  function show() {
    if (!flow) return;
    const offset = page * (pageSize + GAP);
    flow.scrollTo({ top: vertical ? offset : 0, left: vertical ? 0 : offset, behavior: "instant" });
  }

  /** The text on screen, from the first caret on the page to the last, without furigana. */
  function pageText(): string {
    if (!flow || !content) return "";
    const r = flow.getBoundingClientRect();
    const i = 3;
    const [sx, sy, ex, ey] = vertical
      ? [r.right - i, r.top + i, r.left + i, r.bottom - i]
      : [r.left + i, r.top + i, r.right - i, r.bottom - i];
    const a = document.caretRangeFromPoint(sx, sy);
    const b = document.caretRangeFromPoint(ex, ey);
    if (!a || !b || !content.contains(a.startContainer) || !content.contains(b.startContainer)) return "";
    const range = document.createRange();
    const [first, last] = a.compareBoundaryPoints(Range.START_TO_START, b) <= 0 ? [a, b] : [b, a];
    range.setStart(first.startContainer, first.startOffset);
    range.setEnd(last.startContainer, last.startOffset);
    const fragment = range.cloneContents();
    fragment.querySelectorAll("rt, rp").forEach((n) => n.remove());
    return (fragment.textContent ?? "").replace(/\s+/g, "");
  }

  /** Records the page that is on screen in the reading log (for Tidepool). */
  async function logPage() {
    if (!opened || !pageOnScreen) return;
    pageOnScreen = false;
    const text = pageText(); // read before anything changes the page
    try {
      await api.logPage({
        bookId: opened.book.id,
        chapter,
        page,
        pagesInChapter: pages,
        chars: [...text].length,
        text,
        startedAt: shownAt,
        endedAt: Date.now(),
      });
    } catch (e) {
      console.error("reading log:", e);
    }
  }

  function shown() {
    shownAt = Date.now();
    pageOnScreen = true;
    if (opened) {
      api.savePosition(opened.book.id, chapter, page / pages, progress).catch((e) => console.error("position:", e));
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

  async function openChapter(index: number, where: "start" | "end" | number) {
    if (!opened || !content) return;
    void logPage();
    loading = true;
    error = "";
    try {
      const { fragment } = await loadChapter(opened.book.id, opened.spine[index]);
      chapter = index;
      content.replaceChildren(fragment);
      await settle(content);
      layout();
      page =
        where === "start" ? 0 : where === "end" ? pages - 1 : Math.min(pages - 1, Math.max(0, Math.floor(where * pages + 1e-6)));
      show();
      shown();
    } catch (e) {
      error = String(e);
    } finally {
      loading = false;
    }
  }

  async function next() {
    if (!opened || loading) return;
    if (page < pages - 1) {
      void logPage();
      page += 1;
      show();
      shown();
    } else if (chapter < opened.spine.length - 1) {
      await openChapter(chapter + 1, "start");
    }
  }

  async function prev() {
    if (!opened || loading) return;
    if (page > 0) {
      void logPage();
      page -= 1;
      show();
      shown();
    } else if (chapter > 0) {
      await openChapter(chapter - 1, "end");
    }
  }

  /** Re-paginates after a resize or a text change, staying at the same place. */
  async function relayout() {
    if (!flow || loading || !opened) return;
    const fraction = page / pages;
    await tick();
    layout();
    page = Math.min(pages - 1, Math.floor(fraction * pages + 1e-6));
    show();
  }

  function setFont(size: number) {
    fontSize = Math.min(40, Math.max(14, size));
    relayout();
  }

  function toggleVertical() {
    vertical = !vertical;
    relayout();
  }

  async function enterFocus() {
    ui.focus = true;
    await getCurrentWindow().setFullscreen(true).catch(() => {});
  }

  async function exitFocus() {
    ui.focus = false;
    await getCurrentWindow().setFullscreen(false).catch(() => {});
  }

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === "Escape" && ui.focus) {
      e.preventDefault();
      exitFocus();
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
    if (forward.includes(e.key)) {
      e.preventDefault();
      next();
    } else if (back.includes(e.key)) {
      e.preventDefault();
      prev();
    }
  }

  function onWheel(e: WheelEvent) {
    const now = Date.now();
    if (now - lastWheel < 250) return;
    lastWheel = now;
    if (e.deltaY > 0 || e.deltaX > 0) next();
    else if (e.deltaY < 0 || e.deltaX < 0) prev();
  }

  /** Links inside the book (a table of contents, notes) jump to that chapter. */
  function onContentClick(e: MouseEvent) {
    const link = (e.target as Element | null)?.closest?.("[data-book-href]");
    if (!link || !opened) return;
    const index = opened.spine.indexOf(link.getAttribute("data-book-href") ?? "");
    if (index >= 0) {
      e.preventDefault();
      openChapter(index, "start");
    }
  }

  onMount(() => {
    const id = route.url.searchParams.get("id");
    let observer: ResizeObserver | undefined;
    let stopCloseListener: (() => void) | undefined;
    let frame = 0;
    content?.addEventListener("click", onContentClick);

    (async () => {
      if (!id) {
        error = "No book was chosen.";
        loading = false;
        return;
      }
      try {
        opened = await api.openBook(id);
        vertical = opened.book.vertical;
        setDocumentTitle(opened.book.title);
        await tick();
        const start = Math.min(Math.max(0, opened.book.chapter), opened.spine.length - 1);
        await openChapter(start, opened.book.chapterProgress);
        observer = new ResizeObserver(() => {
          cancelAnimationFrame(frame);
          frame = requestAnimationFrame(() => relayout());
        });
        if (flow) observer.observe(flow);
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
      observer?.disconnect();
      cancelAnimationFrame(frame);
      stopCloseListener?.();
      content?.removeEventListener("click", onContentClick);
      void logPage();
      setDocumentTitle("");
      if (ui.focus) exitFocus();
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="reader" class:focus={ui.focus}>
  {#if !ui.focus}
    <div class="toolbar glass">
      <button type="button" class="gel silver small" onclick={() => goto("/")}>‹ Library</button>
      <div class="where">
        <b lang={opened?.book.language}>{opened?.book.title ?? ""}</b>
        <span>Chapter {chapter + 1} of {opened?.spine.length ?? 1}</span>
      </div>
      <div class="tools">
        <button type="button" class="gel silver small" aria-pressed={vertical} onclick={toggleVertical} title="Switch between vertical and horizontal text">
          {vertical ? "縦書き" : "横書き"}
        </button>
        <button type="button" class="gel silver small" onclick={() => setFont(fontSize - 2)} aria-label="Smaller text">A−</button>
        <button type="button" class="gel silver small" onclick={() => setFont(fontSize + 2)} aria-label="Larger text">A+</button>
        <button type="button" class="gel small" onclick={enterFocus} title="Full screen (F11)">Full screen</button>
      </div>
    </div>
  {/if}

  <div class="page" onwheel={onWheel}>
    <div class="flow" class:vertical bind:this={flow} style:--fs="{fontSize}px" lang={opened?.book.language || "ja"}>
      <div class="content" bind:this={content}></div>
    </div>
    <button type="button" class="edge left" aria-label={vertical ? "Next page" : "Previous page"} onclick={() => (vertical ? next() : prev())}></button>
    <button type="button" class="edge right" aria-label={vertical ? "Previous page" : "Next page"} onclick={() => (vertical ? prev() : next())}></button>
    {#if loading}<div class="loading">Loading…</div>{/if}
    {#if error}<div class="error glass" role="alert">{error}</div>{/if}
  </div>

  <div class="status">
    <div class="bar"><span style:width="{progress * 100}%"></span></div>
    <span class="pages">{page + 1} / {pages}</span>
  </div>

  {#if ui.focus}
    <button type="button" class="gel silver small exit" onclick={exitFocus}>Exit full screen</button>
  {/if}
</div>

<style>
  .reader {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 18px;
  }
  .reader.focus {
    padding: 0;
    gap: 0;
  }
  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 10px;
    border-radius: 16px;
  }
  .where {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    line-height: 1.25;
  }
  .where b {
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .where span {
    font-size: 12px;
    color: var(--ink-soft);
  }
  .tools {
    display: flex;
    gap: 8px;
  }

  .page {
    position: relative;
    flex: 1;
    min-height: 0;
    border-radius: 14px;
    background: var(--paper);
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 18px 44px rgba(3, 58, 104, 0.22), inset 0 1px 0 #ffffff;
    overflow: hidden;
  }
  .reader.focus .page {
    border-radius: 0;
    border: 0;
    box-shadow: none;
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
    inset: 64px 12%;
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
  .flow :global(rt) {
    font-size: 0.5em;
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
    width: 12%;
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
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    max-width: 70%;
    padding: 16px 22px;
    color: #7a1f0c;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 6px;
  }
  .reader.focus .status {
    position: absolute;
    left: 12%;
    right: 12%;
    bottom: 20px;
  }
  .bar {
    flex: 1;
    height: 6px;
    border-radius: 999px;
    overflow: hidden;
    background: rgba(255, 255, 255, 0.55);
    border: 1px solid rgba(255, 255, 255, 0.9);
  }
  .reader.focus .bar {
    background: rgba(11, 42, 69, 0.08);
    border-color: transparent;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--gel-blue);
  }
  .pages {
    min-width: 64px;
    text-align: right;
    font-size: 12px;
    font-weight: 700;
    color: #063f6b;
  }
  .exit {
    position: absolute;
    top: 14px;
    right: 16px;
    z-index: 5;
    opacity: 0.35;
    transition: opacity 0.2s ease;
  }
  .exit:hover,
  .exit:focus-visible {
    opacity: 1;
  }
</style>

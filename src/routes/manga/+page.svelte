<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page as route } from "$app/state";
  import { api, bookUrl, type OcrStatus, type OpenedBook, type RemoteProgress, type TextPage } from "$lib/api";
  import { ensureOcrModel, downloadPercent } from "$lib/manga/ocrModel";
  import { ago, strings } from "$lib/i18n.svelte";
  import { loadSettings, settings } from "$lib/settings.svelte";
  import { syncConfigured } from "$lib/status.svelte";
  import { rs } from "$lib/reader/strings";
  import { countChars, countWords } from "$lib/text";
  import { setDocumentTitle } from "$lib/ui.svelte";
  import { openPdf, renderPage, pageText, canvasBase64, type PdfDocument } from "$lib/manga/pdf";
  import TextLayer, { regionsOf } from "$lib/manga/TextLayer.svelte";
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
      next: "Next page",
      prev: "Previous page",
      pages: "Pages",
      page: (n: number) => `Page ${n}`,
      region: (n: number, text: string) => `Text region ${n}: ${text}`,
      regions: (n: number) => (n === 1 ? "1 text region" : `${n} text regions`),
      attach: "Attach page to card",
      attachHelp: "Adds this page to the card you last added to Anki",
      attached: "Page added to your last card",
      loading: "Loading…",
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
      next: "次のページ",
      prev: "前のページ",
      pages: "ページ",
      page: (n: number) => `${n}ページ`,
      region: (n: number, text: string) => `テキスト領域 ${n}: ${text}`,
      regions: (n: number) => `テキスト領域 ${n}個`,
      attach: "ページをカードに追加",
      attachHelp: "最後にAnkiに追加したカードにこのページを追加します",
      attached: "最後のカードにページを追加しました",
      loading: "読み込み中…",
    },
  });

  const PDF_WIDTH = 1600;

  let opened = $state<OpenedBook | null>(null);
  let pageIndex = $state(0);
  let total = $state(1);
  let text = $state<TextPage | null>(null);
  let selected = $state<number | null>(null);
  let error = $state("");
  let loading = $state(true);
  let size = $state({ w: 1, h: 1 });
  let scale = $state(1);
  let ocrAvailable = $state(false);
  /** The OCR model's download, while it's on its way (or why it failed). */
  let ocrModel = $state<OcrStatus | null>(null);
  let ocrDone = $state(0);
  let pdfHasText = $state(false);
  let toast = $state("");
  let debug = $state(false);

  let stage = $state<HTMLDivElement>();
  let canvas = $state<HTMLCanvasElement>();
  let strip = $state<HTMLDivElement>();
  let pdf: PdfDocument | null = null;
  let pdfTask: Awaited<ReturnType<typeof openPdf>> | null = null;
  let shownAt = Date.now();
  let lastWheel = 0;
  let loadSeq = 0;
  let disposed = false;

  const isPdf = $derived(opened?.book.format === "pdf");
  const lang = $derived(opened?.book.language || "ja");
  const rtl = $derived(opened?.book.vertical ?? true);
  const regionCount = $derived(text ? regionsOf(text).length : 0);
  const thumbs = $derived.by(() => {
    const from = Math.max(0, pageIndex - 12);
    return Array.from({ length: Math.min(total, 25) }, (_, i) => from + i).filter((n) => n < total);
  });
  const chip = $derived.by((): { tone: "good" | "wait"; text: string; title?: string } => {
    if (isPdf && pdfHasText) return { tone: "good", text: t.s.pdfText };
    if (opened?.hasMokuro) return { tone: "good", text: t.s.ready };
    if (!ocrAvailable && ocrModel?.download.running) return { tone: "wait", text: t.s.downloading(downloadPercent(ocrModel)), title: t.s.noEngineHelp };
    if (!ocrAvailable && ocrModel?.download.error) return { tone: "wait", text: t.s.downloadFailed, title: ocrModel.download.error };
    if (!ocrAvailable) return { tone: "wait", text: text?.lines.length ? t.s.ready : t.s.noEngine, title: t.s.noEngineHelp };
    if (isPdf && ocrDone < total) return { tone: "good", text: t.s.reading(ocrDone, total) };
    return { tone: "good", text: t.s.ready };
  });

  function fitStage() {
    if (!stage) return;
    const pad = 32;
    scale = Math.min((stage.clientWidth - pad) / size.w, (stage.clientHeight - pad) / size.h, 4);
  }

  /** The page's text: the PDF's own, or from .mokuro / OCR. */
  async function textFor(n: number): Promise<TextPage | null> {
    if (!opened) return null;
    if (!isPdf) return api.comicText(opened.book.id, n).catch(() => null);
    return null;
  }

  async function show(n: number) {
    if (!opened) return;
    const seq = ++loadSeq;
    logPage();
    pageIndex = Math.max(0, Math.min(total - 1, n));
    selected = null;
    text = null;
    loading = true;
    error = "";
    try {
      if (isPdf && pdf && canvas) {
        const { page, viewport } = await renderPage(pdf, pageIndex, PDF_WIDTH, canvas);
        if (seq !== loadSeq) return;
        size = { w: canvas.width, h: canvas.height };
        const own = await pageText(page, viewport);
        if (seq !== loadSeq) return;
        pdfHasText = !!own;
        // Results are checked against loadSeq before use: a slow OCR of an earlier page mustn't land on this one.
        const found = own ?? (ocrAvailable ? await api.ocrImage(opened.book.id, pageIndex, canvasBase64(canvas)).catch(() => null) : null);
        if (seq !== loadSeq) return;
        text = found;
        if (!own && ocrAvailable) refreshOcrProgress();
      } else {
        const url = bookUrl(opened.book.id, opened.pages[pageIndex]);
        const img = new Image();
        img.src = url;
        await img.decode();
        if (seq !== loadSeq) return;
        size = { w: img.naturalWidth, h: img.naturalHeight };
        const found = await textFor(pageIndex);
        if (seq !== loadSeq) return;
        // .mokuro sizes the text for its own image; scale it to this one if they differ.
        text = found && (found.width !== size.w || found.height !== size.h) ? rescale(found, size.w / found.width, size.h / found.height) : found;
      }
      if (seq !== loadSeq) return;
      fitStage();
      shownAt = Date.now();
      // A comic without .mokuro: read the next pages ahead, so they're ready.
      if (!isPdf && ocrAvailable && !opened.hasMokuro) {
        const book = opened.book.id;
        for (let k = 1; k <= 3 && pageIndex + k < total; k++) api.comicText(book, pageIndex + k, true).catch(() => {});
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
    const progress = total > 0 ? (pageIndex + 1) / total : 0;
    api
      .savePosition(opened.book.id, { chapter: pageIndex, chapterChar: 0, beforeChar: false, chapterProgress: 0, progress })
      .catch(() => {});
    if (pageIndex === total - 1 && !opened.book.finishedAt) {
      opened.book.finishedAt = Date.now();
      api.setFinished(opened.book.id, true).catch(() => {});
    }
  }

  /** Logs the page being left (its text characters and time) for Insights and Tidepool. */
  function logPage() {
    if (!opened || !text || Date.now() - shownAt < 1500) return;
    const body = regionsOf(text).map((r) => r.text).join("\n");
    api
      .logPage({
        bookId: opened.book.id,
        chapter: 0,
        page: pageIndex,
        pagesInChapter: total,
        chars: countChars(body),
        words: countWords(body),
        mode: "manga",
        text: body,
        startedAt: shownAt,
        endedAt: Date.now(),
      })
      .catch(() => {});
  }

  const next = () => pageIndex < total - 1 && show(pageIndex + 1);
  const prev = () => pageIndex > 0 && show(pageIndex - 1);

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

  async function pullPosition() {
    if (!opened || !syncConfigured() || !settings["sync.positions"]) return;
    try {
      const r = await api.syncPull(opened.book.id);
      if (!r || disposed) return;
      const page = pageOf(r);
      if (page !== pageIndex) remote = { at: r, page };
    } catch (e) {
      console.warn("sync pull:", e);
    }
  }

  function goToRemote() {
    if (!remote) return;
    const { page } = remote;
    remote = null;
    show(page);
  }

  async function refreshOcrProgress() {
    if (opened) ocrDone = await api.ocrProgress(opened.book.id).catch(() => ocrDone);
  }

  /** Reads the rest of a scanned PDF in the background, nearest pages first, so lookups are ready ahead. */
  async function ocrInBackground() {
    if (!opened || !pdf || !ocrAvailable) return;
    const work = document.createElement("canvas");
    const order = [...Array(total).keys()].sort((a, b) => {
      const da = a >= pageIndex ? a - pageIndex : total + pageIndex - a;
      const db = b >= pageIndex ? b - pageIndex : total + pageIndex - b;
      return da - db;
    });
    for (const n of order) {
      if (disposed) return;
      if (n === pageIndex) continue;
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
    try {
      let image: string;
      let ext = "png";
      if (isPdf && canvas) image = canvasBase64(canvas);
      else {
        const blob = await (await fetch(bookUrl(opened.book.id, opened.pages[pageIndex]))).blob();
        const bytes = new Uint8Array(await blob.arrayBuffer());
        let binary = "";
        for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
        image = btoa(binary);
        ext = blob.type.includes("png") ? "png" : blob.type.includes("webp") ? "webp" : "jpg";
      }
      await api.ankiAttachPicture(image, `gromit-${opened.book.id.slice(0, 8)}-p${pageIndex + 1}.${ext}`);
      flash(t.s.attached);
    } catch (e) {
      flash(String(e));
    }
  }

  function flash(s: string) {
    toast = s;
    setTimeout(() => (toast = ""), 3500);
  }

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    if ((e.target as HTMLElement)?.closest?.("input, textarea, select")) return;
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
    else if (e.key === "Escape") selected = null;
    else if (e.key === "F8") debug = !debug;
  }

  function onWheel(e: WheelEvent) {
    const now = Date.now();
    if (now - lastWheel < 250) return;
    lastWheel = now;
    if (e.deltaY > 0) next();
    else if (e.deltaY < 0) prev();
  }

  onMount(() => {
    const id = route.url.searchParams.get("id");
    const observer = new ResizeObserver(() => fitStage());
    let pushTimer: ReturnType<typeof setInterval> | undefined;
    if (stage) observer.observe(stage);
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
        pullPosition();
        pushTimer = setInterval(pushPosition, 120_000);
        // Pages that need OCR, and no model yet: fetch it, then read this page again.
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
      observer.disconnect();
      clearInterval(pushTimer);
      pushPosition();
      logPage();
      pdfTask?.destroy();
      setDocumentTitle("");
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="manga">
  <div class="toolbar">
    <button type="button" class="gel silver" onclick={() => goto("/")}><Icon name="chevron-left" size={18} />{t.s.library}</button>
    <div class="titles">
      <b {lang}>{opened?.book.title ?? ""}</b>
      <small>{isPdf ? (pdfHasText ? t.s.pdf : t.s.scan) : t.s.manga} · {t.s.regions(regionCount)}</small>
    </div>
    <span class="chip {chip.tone}" title={chip.title}><Icon name="sparkles" size={14} />{chip.text}</span>
    <div class="right">
      <button type="button" class="gel toggle" title={t.s.attachHelp} onclick={attachPage}><Icon name="image" size={16} />{t.s.attach}</button>
      <div class="nav seg" role="group" aria-label={t.s.pages} dir={rtl ? "rtl" : "ltr"}>
        <button type="button" class="gel" aria-label={t.s.prev} title={t.s.prev} disabled={pageIndex === 0} onclick={prev}>
          <Icon name={rtl ? "chevron" : "chevron-left"} size={18} />
        </button>
        <span class="count" dir="ltr">{t.s.pageOf(pageIndex + 1, total)}</span>
        <button type="button" class="gel" aria-label={t.s.next} title={t.s.next} disabled={pageIndex >= total - 1} onclick={next}>
          <Icon name={rtl ? "chevron-left" : "chevron"} size={18} />
        </button>
      </div>
    </div>
  </div>

  <div class="stage" bind:this={stage} onwheel={onWheel}>
    <div class="page" style:width="{size.w}px" style:height="{size.h}px" style:transform="translate(-50%, -50%) scale({scale})">
      {#if isPdf}
        <canvas bind:this={canvas}></canvas>
      {:else if opened}
        <img src={bookUrl(opened.book.id, opened.pages[pageIndex])} alt={t.s.page(pageIndex + 1)} draggable="false" />
      {/if}
      {#if text}
        <TextLayer page={text} {selected} {lang} {debug} regionLabel={t.s.region} onselect={(id) => (selected = id)} />
      {/if}
    </div>
    <button type="button" class="edge left" aria-label={rtl ? t.s.next : t.s.prev} onclick={() => (rtl ? next() : prev())}></button>
    <button type="button" class="edge right" aria-label={rtl ? t.s.prev : t.s.next} onclick={() => (rtl ? prev() : next())}></button>
    {#if loading}<div class="loading">{t.s.loading}</div>{/if}
    {#if error}<div class="error glass" role="alert">{error}</div>{/if}
  </div>

  {#if opened}
    <div class="strip glass" role="group" aria-label={t.s.pages} bind:this={strip} dir={rtl ? "rtl" : "ltr"}>
      {#each thumbs as n (n)}
        <button type="button" class="thumb" aria-label={t.s.page(n + 1)} aria-current={n === pageIndex ? "page" : undefined} onclick={() => show(n)}>
          {#if !isPdf}<img src={bookUrl(opened.book.id, opened.pages[n])} alt="" loading="lazy" />{:else}<span class="pdfthumb"></span>{/if}
          <span>{n + 1}</span>
        </button>
      {/each}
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
  .toolbar {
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
  .nav .gel {
    width: 40px;
    padding: 0;
  }
  .count {
    min-width: 96px;
    text-align: center;
    font-weight: 600;
    font-size: 13px;
    align-self: center;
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
  /* The page at its natural size, centred and scaled as a whole, so the text layer stays on the ink. */
  .page {
    position: absolute;
    left: 50%;
    top: 50%;
    transform-origin: center;
    box-shadow: 0 18px 40px rgba(0, 40, 80, 0.3), 0 0 0 1px rgba(0, 0, 0, 0.08);
    background: #ffffff;
  }
  .page img,
  .page canvas {
    display: block;
    width: 100%;
    height: 100%;
    user-select: none;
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
  .loading {
    position: absolute;
    inset: auto 0 12px;
    text-align: center;
    color: var(--ink-soft);
  }
  .error {
    position: absolute;
    left: 50%;
    top: 40%;
    transform: translate(-50%, -50%);
    padding: 16px 22px;
    color: #7a1f0c;
  }
  .strip {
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
  .thumb[aria-current="page"] {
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

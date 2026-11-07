<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { api, bookUrl, type Book, type HachidoriInfo } from "$lib/api";
  import { setDocumentTitle } from "$lib/ui.svelte";

  let books = $state<Book[]>([]);
  let errors = $state<string[]>([]);
  let busy = $state(false);
  let dragging = $state(false);
  let loaded = $state(false);
  let hachidori = $state<HachidoriInfo | null>(null);
  let logPath = $state("");
  let brokenCovers = $state<Record<string, boolean>>({});

  async function refresh() {
    try {
      books = await api.listBooks();
    } catch (e) {
      errors = [String(e)];
    } finally {
      loaded = true;
    }
  }

  async function importPaths(paths: string[]) {
    const epubs = paths.filter((p) => p.toLowerCase().endsWith(".epub"));
    if (epubs.length === 0) {
      errors = ["Only EPUB files can be added for now."];
      return;
    }
    busy = true;
    try {
      const outcome = await api.importBooks(epubs);
      errors = outcome.errors;
      await refresh();
    } catch (e) {
      errors = [String(e)];
    } finally {
      busy = false;
    }
  }

  async function addBooks() {
    const picked = await open({ multiple: true, filters: [{ name: "EPUB books", extensions: ["epub"] }] });
    if (!picked) return;
    await importPaths(Array.isArray(picked) ? picked : [picked]);
  }

  function read(book: Book) {
    goto(`/read?id=${encodeURIComponent(book.id)}`);
  }

  function percent(book: Book) {
    return Math.round(Math.min(1, Math.max(0, book.progress)) * 100);
  }

  onMount(() => {
    setDocumentTitle("");
    refresh();
    api.hachidoriInfo().then((h) => (hachidori = h)).catch(() => {});
    api.readingLogPath().then((p) => (logPath = p)).catch(() => {});
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const p = event.payload;
        if (p.type === "enter" || p.type === "over") dragging = true;
        else if (p.type === "leave") dragging = false;
        else if (p.type === "drop") {
          dragging = false;
          importPaths(p.paths);
        }
      })
      .then((u) => (unlisten = u));
    return () => unlisten?.();
  });
</script>

<div class="library">
  <section class="head glass">
    <div class="heading">
      <h1>Library</h1>
      <span class="count">{books.length} {books.length === 1 ? "book" : "books"}</span>
    </div>
    <div class="actions">
      {#if hachidori}
        {#if hachidori.prepared}
          <span class="chip" title="Hachidori pop-ups work in the reader. Hold Shift over a word."><span class="dot"></span>Hachidori {hachidori.version}</span>
          <button type="button" class="gel silver small" onclick={() => api.openHachidoriSettings().catch((e) => (errors = [String(e)]))}>Hachidori settings</button>
        {:else}
          <span class="chip" title="Run npm run prepare:hachidori, then restart Gromit Reader."><span class="dot off"></span>Hachidori not set up</span>
        {/if}
      {/if}
      <button type="button" class="gel green" onclick={addBooks} disabled={busy}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M8 2v12M2 8h12" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" /></svg>
        {busy ? "Adding…" : "Add books"}
      </button>
    </div>
  </section>

  {#if errors.length}
    <div class="errors glass" role="alert">
      {#each errors as e}<p>{e}</p>{/each}
      <button type="button" class="gel silver small" onclick={() => (errors = [])}>Dismiss</button>
    </div>
  {/if}

  {#if loaded && books.length === 0}
    <div class="empty glass">
      <div class="drop-orb" aria-hidden="true"></div>
      <h2>Your shelf is empty</h2>
      <p>Drop EPUB files anywhere on this window, or use <b>Add books</b>.</p>
      <p class="small">Japanese books open in vertical text (縦書き) automatically.</p>
    </div>
  {:else}
    <ul class="grid">
      {#each books as book (book.id)}
        <li>
          <button type="button" class="book" onclick={() => read(book)} title={book.title}>
            <span class="cover">
              {#if book.cover && !brokenCovers[book.id]}
                <img src={bookUrl(book.id, book.cover)} alt="" loading="lazy" onerror={() => (brokenCovers[book.id] = true)} />
              {:else}
                <span class="plain" class:vertical={book.vertical} lang={book.language}>{book.title}</span>
              {/if}
              <span class="shine" aria-hidden="true"></span>
            </span>
            <span class="title" lang={book.language}>{book.title}</span>
            <span class="author" lang={book.language}>{book.author || " "}</span>
            <span class="progress" aria-label="{percent(book)}% read"><span style:width="{percent(book)}%"></span></span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if logPath}
    <p class="footnote">Every page you read is logged for Tidepool in <code>{logPath}</code></p>
  {/if}

  {#if dragging}
    <div class="dropzone" aria-hidden="true"><div class="glass">Drop to add to your library</div></div>
  {/if}
</div>

<style>
  .library {
    height: 100%;
    overflow: auto;
    padding: 22px 28px 28px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    padding: 14px 18px 14px 22px;
  }
  .heading {
    display: flex;
    align-items: baseline;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-family: var(--round);
    font-size: 26px;
    font-weight: 800;
    color: #063f6b;
  }
  .count {
    color: var(--ink-soft);
    font-weight: 600;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .errors {
    padding: 12px 18px;
    border-color: #f2b8a8;
    color: #7a1f0c;
  }
  .errors p {
    margin: 0 0 6px;
  }
  .empty {
    align-self: center;
    margin-top: 6vh;
    max-width: 520px;
    padding: 36px 40px;
    text-align: center;
  }
  .empty h2 {
    margin: 12px 0 6px;
    font-family: var(--round);
    font-size: 22px;
    color: #063f6b;
  }
  .empty p {
    margin: 4px 0;
    color: var(--ink-soft);
  }
  .empty .small {
    font-size: 12px;
  }
  .drop-orb {
    width: 64px;
    height: 64px;
    margin: 0 auto;
    border-radius: 50%;
    background: radial-gradient(circle at 35% 28%, #ffffff 0 12%, #c9f39b 30%, #5fb52e 72%, #2f8a1c);
    box-shadow: 0 8px 22px rgba(47, 138, 28, 0.35), inset 0 -4px 8px rgba(0, 60, 0, 0.25);
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 22px 20px;
  }
  .book {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 10px 12px;
    border-radius: 16px;
    border: 1px solid rgba(255, 255, 255, 0.9);
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.7), rgba(255, 255, 255, 0.45));
    box-shadow: 0 10px 26px rgba(3, 58, 104, 0.14), inset 0 1px 0 #ffffff;
    backdrop-filter: blur(14px) saturate(1.4);
    cursor: pointer;
    text-align: left;
    transition: transform 0.25s ease;
  }
  .book:hover {
    transform: translateY(-4px);
  }
  .cover {
    position: relative;
    display: block;
    aspect-ratio: 2 / 3;
    border-radius: 8px;
    overflow: hidden;
    background: linear-gradient(160deg, #fdf6e6, #e9d8b4);
    box-shadow: 0 6px 14px rgba(0, 0, 0, 0.22);
  }
  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .plain {
    position: absolute;
    inset: 12% 12%;
    font-family: var(--serif-ja);
    font-weight: 700;
    font-size: 17px;
    color: #2a1a0b;
    overflow: hidden;
  }
  .plain.vertical {
    writing-mode: vertical-rl;
    letter-spacing: 0.12em;
  }
  .shine {
    position: absolute;
    inset: 0;
    background: linear-gradient(115deg, rgba(255, 255, 255, 0.45) 0%, rgba(255, 255, 255, 0) 38%);
    pointer-events: none;
  }
  .title {
    margin-top: 4px;
    font-weight: 700;
    font-size: 13px;
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .author {
    font-size: 12px;
    color: var(--ink-soft);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .progress {
    height: 6px;
    border-radius: 999px;
    background: rgba(11, 42, 69, 0.12);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--gel-blue);
    border-right: 1px solid #2f8fc6;
  }
  .footnote {
    margin: auto 0 0;
    font-size: 12px;
    color: var(--ink-soft);
  }
  .footnote code {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 11px;
  }
  .dropzone {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    background: rgba(10, 120, 200, 0.18);
    pointer-events: none;
  }
  .dropzone .glass {
    padding: 22px 34px;
    font-family: var(--round);
    font-size: 20px;
    font-weight: 800;
    color: #063f6b;
  }
</style>

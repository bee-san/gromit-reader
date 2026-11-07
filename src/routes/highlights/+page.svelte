<script lang="ts">
  import { onMount } from "svelte";
  import { api, HIGHLIGHT_COLORS, type HighlightColor, type LibraryNote } from "$lib/api";
  import { readHref } from "$lib/books";
  import { when } from "$lib/format";
  import { strings } from "$lib/i18n.svelte";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import Icon from "$lib/Icon.svelte";

  const t = strings({
    en: {
      title: "Highlights",
      count: (n: number) => (n === 1 ? "1 highlight" : `${n} highlights`),
      markdown: "Markdown",
      exported: "Saved",
      view: "View",
      all: "All highlights",
      notebook: "Notebook",
      color: "Highlight colour",
      colors: { yellow: "Yellow highlights", green: "Green highlights", blue: "Blue highlights", pink: "Pink highlights" } as Record<HighlightColor, string>,
      openInBook: "Open in book",
      remove: "Remove",
      removeConfirm: "Remove this highlight?",
      chapter: (n: number) => `Chapter ${n}`,
      page: (n: number) => `Page ${n}`,
      note: "Note",
      bookmark: "Bookmark",
      emptyTitle: "No highlights yet",
      emptyBody: "Select text while you read and pick a colour. Your highlights, notes and bookmarks collect here, book by book.",
      nothingMatches: "Nothing matches.",
      notebookCount: (h: number, n: number): string =>
        `${h === 1 ? "1 highlight" : `${h} highlights`}${n ? ` · ${n === 1 ? "1 note or bookmark" : `${n} notes and bookmarks`}` : ""}`,
      mdTitle: "Highlights from Gromit Reader",
    },
    ja: {
      title: "ハイライト",
      count: (n: number) => `ハイライト ${n}件`,
      markdown: "Markdown",
      exported: "保存しました",
      view: "表示",
      all: "すべてのハイライト",
      notebook: "ノート",
      color: "ハイライトの色",
      colors: { yellow: "黄色のハイライト", green: "緑のハイライト", blue: "青のハイライト", pink: "ピンクのハイライト" } as Record<HighlightColor, string>,
      openInBook: "本で開く",
      remove: "削除",
      removeConfirm: "このハイライトを削除しますか？",
      chapter: (n: number) => `第${n}章`,
      page: (n: number) => `${n}ページ`,
      note: "メモ",
      bookmark: "しおり",
      emptyTitle: "まだハイライトはありません",
      emptyBody: "読みながら文字を選んで色を選ぶとハイライトできます。ハイライト・メモ・しおりが本ごとにここに集まります。",
      nothingMatches: "該当するものはありません。",
      notebookCount: (h: number, n: number) => `ハイライト ${h}件${n ? ` · メモとしおり ${n}件` : ""}`,
      mdTitle: "Gromit Readerのハイライト",
    },
  });

  let all = $state<LibraryNote[]>([]);
  let view = $state<"all" | "notebook">("all");
  let color = $state<HighlightColor | null>(null);
  let loaded = $state(false);
  let error = $state("");
  let saved = $state(false);

  const query = $derived(ui.search.trim().toLowerCase());
  const matches = (n: LibraryNote) =>
    !query || `${n.quote} ${n.text} ${n.excerpt} ${n.bookTitle}`.toLowerCase().includes(query);

  const highlights = $derived(
    all.filter((n) => n.kind === "highlight" && (!color || n.color === color) && matches(n)),
  );

  /** Each book's highlights, notes and bookmarks, in reading order; books by most recent activity. */
  const notebook = $derived.by(() => {
    const books = new Map<string, { title: string; lang: string; items: LibraryNote[]; latest: number }>();
    for (const n of all) {
      if (n.kind === "highlight" && color && n.color !== color) continue;
      if (n.kind !== "highlight" && color) continue;
      if (!matches(n)) continue;
      const book = books.get(n.bookId) ?? { title: n.bookTitle, lang: n.bookLanguage, items: [], latest: 0 };
      book.items.push(n);
      book.latest = Math.max(book.latest, n.createdAt);
      books.set(n.bookId, book);
    }
    for (const b of books.values()) b.items.sort((x, y) => x.chapter - y.chapter || x.chapterChar - y.chapterChar);
    return [...books.entries()].sort((a, b) => b[1].latest - a[1].latest);
  });

  function place(n: LibraryNote): string {
    const where = n.bookFormat === "epub" ? t.s.chapter(n.chapter + 1) : t.s.page(n.chapter + 1);
    return `${where} · ${Math.round(n.progress * 100)}%`;
  }

  function href(n: LibraryNote): string {
    return `${readHref({ id: n.bookId, format: n.bookFormat })}&note=${n.id}`;
  }

  async function recolor(n: LibraryNote, c: HighlightColor) {
    try {
      const updated = await api.recolorNote(n.id, c);
      all = all.map((x) => (x.id === n.id ? { ...x, color: updated.color } : x));
    } catch (e) {
      error = String(e);
    }
  }

  async function remove(n: LibraryNote) {
    if (!confirm(t.s.removeConfirm)) return;
    try {
      await api.deleteNote(n.id);
      all = all.filter((x) => x.id !== n.id);
    } catch (e) {
      error = String(e);
    }
  }

  /** The filtered highlights (or the notebook) as Markdown, grouped by book. */
  function markdown(): string {
    const lines = [`# ${t.s.mdTitle}`, ""];
    const groups = view === "notebook" ? notebook : notebookOf(highlights);
    for (const [, book] of groups) {
      lines.push(`## ${book.title}`, "");
      for (const n of book.items) {
        if (n.kind === "highlight") lines.push(`> ${n.quote.replace(/\n+/g, " ")}`, ">", `> — ${place(n)} · ${n.color}`, "");
        else if (n.kind === "note") lines.push(`**${t.s.note}** (${place(n)}): ${n.text}`, "");
        else lines.push(`*${t.s.bookmark}* (${place(n)}): ${n.excerpt}`, "");
      }
    }
    return lines.join("\n");
  }

  function notebookOf(list: LibraryNote[]) {
    const books = new Map<string, { title: string; lang: string; items: LibraryNote[]; latest: number }>();
    for (const n of list) {
      const b = books.get(n.bookId) ?? { title: n.bookTitle, lang: n.bookLanguage, items: [], latest: 0 };
      b.items.push(n);
      books.set(n.bookId, b);
    }
    return [...books.entries()];
  }

  async function exportMarkdown() {
    try {
      if (!(await api.exportText("highlights.md", "Markdown", "md", markdown()))) return;
      saved = true;
      setTimeout(() => (saved = false), 2500);
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    setDocumentTitle("");
    api
      .libraryNotes()
      .then((n) => (all = n))
      .catch((e) => (error = String(e)))
      .finally(() => (loaded = true));
  });
</script>

{#snippet card(n: LibraryNote, showBook: boolean)}
  <article class="item" class:soft={n.kind !== "highlight"}>
    {#if n.kind === "highlight"}
      <blockquote lang={n.bookLanguage}><mark class="hl-{n.color}">{n.quote}</mark></blockquote>
    {:else if n.kind === "note"}
      <p class="text"><Icon name="note" size={15} stroke="#31506a" />{n.text}</p>
    {:else}
      <p class="text excerpt" lang={n.bookLanguage}><Icon name="bookmark" size={15} stroke="#e2442a" />{n.excerpt || t.s.bookmark}</p>
    {/if}
    <div class="meta">
      {#if showBook}<b lang={n.bookLanguage}>{n.bookTitle}</b><span>·</span>{/if}
      <span>{place(n)}</span>
      <span>·</span>
      <span>{when(n.createdAt)}</span>
      <span class="spacer"></span>
      {#if n.kind === "highlight"}
        <span class="recolor" role="group" aria-label={t.s.color}>
          {#each HIGHLIGHT_COLORS as c (c)}
            <button type="button" class="dot swatch-{c}" aria-pressed={n.color === c} aria-label={t.s.colors[c]} title={t.s.colors[c]} onclick={() => recolor(n, c)}></button>
          {/each}
        </span>
      {/if}
      <a class="open" href={href(n)}>{t.s.openInBook}</a>
      <button type="button" class="icon-btn small" aria-label={t.s.remove} title={t.s.remove} onclick={() => remove(n)}><Icon name="trash" size={16} /></button>
    </div>
  </article>
{/snippet}

<Page current="highlights" connections>
  <section class="toolbar panel" aria-labelledby="hl-title">
    <div class="row1">
      <h1 id="hl-title">{t.s.title}</h1>
      <span class="count">{t.s.count(highlights.length)}</span>
      <button type="button" class="gel toggle export" onclick={exportMarkdown} disabled={!all.length}>
        <Icon name={saved ? "check" : "download"} size={16} />{saved ? t.s.exported : t.s.markdown}
      </button>
    </div>
    <div class="row2">
      <div class="seg" role="group" aria-label={t.s.view}>
        <button type="button" class="gel toggle" aria-pressed={view === "all"} onclick={() => (view = "all")}>{t.s.all}</button>
        <button type="button" class="gel toggle" aria-pressed={view === "notebook"} onclick={() => (view = "notebook")}>{t.s.notebook}</button>
      </div>
      <div class="colors" role="group" aria-label={t.s.color}>
        {#each HIGHLIGHT_COLORS as c (c)}
          <button
            type="button"
            class="color-btn"
            aria-pressed={color === c}
            aria-label={t.s.colors[c]}
            title={t.s.colors[c]}
            onclick={() => (color = color === c ? null : c)}
          ><span class="swatch-{c}"></span></button>
        {/each}
      </div>
    </div>
  </section>

  {#if error}<div class="panel error" role="alert">{error}</div>{/if}

  {#if loaded && all.length === 0}
    <section class="panel empty">
      <div class="orb-big" aria-hidden="true"><Icon name="highlighter" size={30} stroke="#ffffff" /></div>
      <h2>{t.s.emptyTitle}</h2>
      <p>{t.s.emptyBody}</p>
    </section>
  {:else if view === "all"}
    <div class="list">
      {#each highlights as n (n.id)}
        {@render card(n, true)}
      {:else}
        {#if loaded}<p class="quiet">{t.s.nothingMatches}</p>{/if}
      {/each}
    </div>
  {:else}
    {#each notebook as [bookId, book] (bookId)}
      <section class="panel book" aria-labelledby="book-{bookId}">
        <header>
          <h2 id="book-{bookId}" lang={book.lang}>{book.title}</h2>
          <span class="count">
            {t.s.notebookCount(book.items.filter((n) => n.kind === "highlight").length, book.items.filter((n) => n.kind !== "highlight").length)}
          </span>
        </header>
        <div class="list">
          {#each book.items as n (n.id)}
            {@render card(n, false)}
          {/each}
        </div>
      </section>
    {:else}
      {#if loaded}<p class="quiet">{t.s.nothingMatches}</p>{/if}
    {/each}
  {/if}
</Page>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .row1,
  .row2 {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
  }
  .count {
    font-size: 13px;
    color: #31506a;
  }
  .export {
    margin-left: auto;
  }
  .colors {
    display: flex;
    gap: 4px;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.6);
    border: 1px solid #a7cfe8;
  }
  .color-btn {
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    cursor: pointer;
  }
  .color-btn span {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid;
  }
  .color-btn[aria-pressed="true"] {
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    box-shadow: inset 0 0 0 1px #4ea7d8;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 16px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.86), rgba(255, 255, 255, 0.64));
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 6px 16px rgba(3, 58, 104, 0.1);
  }
  .item.soft {
    background: rgba(255, 255, 255, 0.55);
  }
  blockquote {
    margin: 0;
    font-family: var(--serif-ja);
    font-size: 17px;
    line-height: 1.6;
  }
  .text {
    display: flex;
    gap: 8px;
    margin: 0;
    font-size: 14px;
    line-height: 1.55;
    white-space: pre-wrap;
  }
  .text :global(svg) {
    flex: none;
    margin-top: 3px;
  }
  .excerpt {
    font-family: var(--serif-ja);
    color: #3b3125;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: #31506a;
  }
  .meta b {
    font-weight: 600;
    color: var(--ink);
  }
  .spacer {
    flex: 1;
  }
  .recolor {
    display: flex;
    gap: 3px;
  }
  .dot {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    border: 1px solid;
    cursor: pointer;
    padding: 0;
  }
  .dot[aria-pressed="true"] {
    outline: 2px solid #0b2a45;
    outline-offset: 1px;
  }
  .open {
    font-weight: 600;
    color: #0a5f9e;
  }
  .small {
    width: 32px;
    height: 32px;
  }
  .book header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 10px;
    margin-bottom: 12px;
  }
  .book h2 {
    font-family: var(--serif-ja);
    font-size: 20px;
  }
  .empty {
    text-align: center;
    padding: 36px 20px;
  }
  .empty h2 {
    margin: 12px 0 6px;
  }
  .empty p {
    max-width: 460px;
    margin: 0 auto;
    color: var(--ink-soft);
  }
  .orb-big {
    width: 60px;
    height: 60px;
    margin: 0 auto;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: radial-gradient(circle at 50% 120%, #fff3a8 0%, #f6b21f 52%, #c46f05 100%);
    border: 1px solid #a65d06;
  }
  .quiet {
    margin: 0;
    color: var(--ink-soft);
  }
  .error {
    color: #7a1f0c;
  }

  :global(:root[data-theme="teatime"]) {
    .count,
    .meta {
      color: var(--tt-milky);
    }
    .colors {
      background: var(--tt-dimple);
      border: 0;
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.3);
    }
    .color-btn[aria-pressed="true"] {
      background: var(--tt-custard);
      box-shadow: inset 0 0 0 2px var(--tt-moss);
    }
    .item {
      background: var(--tt-custard);
      border: 2px solid var(--tt-biscuit);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.8), 0 3px 0 var(--tt-biscuit-deep), 0 8px 14px rgba(60, 30, 8, 0.16);
    }
    .item.soft {
      background: rgba(252, 242, 220, 0.75);
    }
    .excerpt {
      color: var(--tt-tea);
    }
    .dot[aria-pressed="true"] {
      outline-color: var(--tt-tea);
    }
    .open {
      color: var(--tt-jam);
    }
    .orb-big {
      background: radial-gradient(circle at 35% 28%, #ffe6a8 0%, #e9b44c 55%, #a9791f 100%);
      border: 2px solid #8a5f12;
    }
    .error {
      color: var(--tt-jam-deep);
    }
  }
</style>

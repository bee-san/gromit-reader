<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { open } from "@tauri-apps/plugin-dialog";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    api,
    bookUrl,
    jitenCover,
    type Book,
    type BookStat,
    type DevicePosition,
    type LibraryNote,
    type ReadingStats,
    type SmartItem,
    type Suggestion,
    type Suggestions,
  } from "$lib/api";
  import { readHref, primaryLanguage } from "$lib/books";
  import { roughly } from "$lib/format";
  import { tr } from "$lib/i18n.svelte";
  import { loadSettings, settings, setSetting } from "$lib/settings.svelte";
  import { status, refreshDevices, syncConfigured } from "$lib/status.svelte";
  import { secondsByDay, streak, weekSeconds, minutes, dayKey } from "$lib/stats";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import { queuePdfOcr } from "$lib/manga/ocrQueue";
  import Icon from "$lib/Icon.svelte";
  import { theme } from "$lib/theme.svelte";

  type Shelf = "all" | "reading" | "ja" | "en" | "manga" | "finished" | "foryou";

  let books = $state<Book[]>([]);
  let stats = $state<ReadingStats>({ days: [], books: [] });
  let highlights = $state<LibraryNote[]>([]);
  let errors = $state<string[]>([]);
  let busy = $state(false);
  let dragging = $state(false);
  let loaded = $state(false);
  let shelf = $state<Shelf>("all");
  let brokenCovers = $state<Record<string, boolean>>({});
  let menuFor = $state<string | null>(null);
  let suggested = $state<Suggestions | null>(null);
  /** Volumes Smart downloads keep, by book ID. */
  let smartBooks = $state<Map<string, SmartItem>>(new Map());
  let morePicks = $state(false);
  let brokenPickCovers = $state<Record<number, boolean>>({});
  /** Counts requests for suggestions, so an older answer can't replace a newer one. */
  let suggestionRun = 0;
  /** Suggestions shown before "more". */
  const PICKS_SHOWN = 6;

  const bookStats = $derived(new Map<string, BookStat>(stats.books.map((b) => [b.bookId, b])));
  const devicesByBook = $derived.by(() => {
    const out = new Map<string, DevicePosition[]>();
    for (const d of status.devices) out.set(d.bookId, [...(out.get(d.bookId) ?? []), d]);
    return out;
  });
  const opened = $derived(
    books.filter((b) => b.lastOpenedAt).sort((a, b) => (b.lastOpenedAt ?? 0) - (a.lastOpenedAt ?? 0)),
  );
  const hero = $derived(opened.find((b) => !b.finishedAt) ?? null);
  const also = $derived(opened.filter((b) => b !== hero && !b.finishedAt).slice(0, 3));
  const byDay = $derived(secondsByDay(stats.days));
  const todayMin = $derived(minutes(byDay.get(dayKey(new Date())) ?? 0));
  const goal = $derived(Math.max(1, settings["insights.dailyGoalMin"]));
  const run = $derived(streak(byDay));
  const weekMin = $derived(minutes(weekSeconds(byDay)));
  const resurfaced = $derived(
    highlights
      .filter((h) => Date.now() - h.createdAt > 3 * 86_400_000)
      .slice(0, 40)
      .sort(() => Math.random() - 0.5)
      .slice(0, 2),
  );

  /**
   * What the search looks in: the title and author, and the file's own name and
   * folder, so a mokuro.moe volume ("血の轍 3") is found by its series' romaji
   * name ("Chi no Wadachi"), as the catalog's search finds it.
   */
  function searchText(b: Book): string {
    const parts = b.path.split(/[\\/]/);
    const file = (parts.at(-1) ?? "").replace(/\.[^.]+$/, "");
    const folder = parts.at(-2) ?? "";
    return `${b.title} ${b.author} ${file} ${folder}`.toLowerCase();
  }

  /** The mokuro.moe series a volume was downloaded from (its folder in Gromit's mokuro.moe folder), or null. */
  function seriesOf(b: Book): string | null {
    const parts = b.path.split(/[\\/]/);
    return parts.length >= 3 && parts.at(-3) === "mokuro.moe" ? (parts.at(-2) ?? null) : null;
  }

  /** A For you pick Smart downloads fetched that you haven't opened: on its own shelf until you do. */
  const waitingPick = (b: Book) => !b.lastOpenedAt && smartBooks.get(b.id)?.reason === "pick";
  const picksWaiting = $derived(books.filter(waitingPick).length);

  const shelved = $derived.by(() => {
    const q = ui.search.trim().toLowerCase();
    return books.filter((b) => {
      if (q && !searchText(b).includes(q)) return false;
      if (shelf === "foryou") return waitingPick(b);
      if (!q && waitingPick(b)) return false;
      const lang = primaryLanguage(b.language);
      switch (shelf) {
        case "reading":
          return !!b.lastOpenedAt && !b.finishedAt;
        case "ja":
          return lang === "ja";
        case "en":
          return lang === "en";
        case "manga":
          return b.format !== "epub";
        case "finished":
          return !!b.finishedAt;
        default:
          return true;
      }
    });
  });

  const picks = $derived(suggested?.suggestions ?? []);
  const shownPicks = $derived(morePicks ? picks : picks.slice(0, PICKS_SHOWN));

  const shelves: { id: Shelf; label: () => string }[] = [
    { id: "all", label: () => tr.s.shelfAll },
    { id: "reading", label: () => tr.s.shelfReading },
    { id: "ja", label: () => tr.s.shelfJapanese },
    { id: "en", label: () => tr.s.shelfEnglish },
    { id: "manga", label: () => tr.s.shelfManga },
    { id: "finished", label: () => tr.s.shelfFinished },
    { id: "foryou", label: () => tr.s.shelfForYou },
  ];
  // The For you shelf shows only while it has something on it.
  const shownShelves = $derived(shelves.filter((s) => s.id !== "foryou" || picksWaiting > 0 || shelf === "foryou"));

  function pct(b: Book) {
    return Math.round(Math.min(1, Math.max(0, b.progress)) * 100);
  }

  /** "34% · about 25 h left at your pace", from this book's reading so far. */
  function whereLine(b: Book): string {
    const parts = [`${pct(b)}%`];
    if (b.format !== "epub") parts.unshift(tr.s.pageOf(b.chapter + 1, Math.max(1, b.pages)));
    const s = bookStats.get(b.id);
    const all = stats.books.reduce((a, x) => ({ c: a.c + x.chars, t: a.t + x.seconds }), { c: 0, t: 0 });
    const speed = s && s.seconds >= 600 ? s.chars / (s.seconds / 3600) : all.t >= 600 ? all.c / (all.t / 3600) : 0;
    if (s && speed > 0 && b.progress >= 0.02 && b.progress < 1 && s.chars > 500) {
      const remaining = (s.chars / b.progress) * (1 - b.progress);
      parts.push(tr.s.leftAtPace(roughly((remaining / speed) * 3_600_000)));
    }
    return parts.join(" · ");
  }

  /** Other devices' places in a book, with this PC's. */
  function furthest(b: Book): { device: string; percentage: number; mine: boolean }[] {
    const list = [{ device: tr.s.thisPC, percentage: b.progress, mine: true }];
    for (const d of devicesByBook.get(b.id) ?? []) list.push({ device: d.device, percentage: d.percentage, mine: false });
    return list.sort((x, y) => y.percentage - x.percentage);
  }

  /** A device ahead of this PC in a book, for the shelf badge. */
  function aheadDevice(b: Book): DevicePosition | null {
    const ahead = (devicesByBook.get(b.id) ?? []).filter((d) => d.percentage > b.progress + 0.005);
    return ahead.sort((x, y) => y.percentage - x.percentage)[0] ?? null;
  }

  function shortDevice(name: string): string {
    if (/xteink/i.test(name)) return "X4";
    if (/m5/i.test(name)) return "M5";
    return name.split(/\s+/)[0].slice(0, 8);
  }

  async function refresh() {
    try {
      books = await api.listBooks();
    } catch (e) {
      errors = [String(e)];
    } finally {
      loaded = true;
    }
    api.readingStats().then((s) => (stats = s)).catch(() => {});
    api.libraryNotes(["highlight"]).then((h) => (highlights = h)).catch(() => {});
    api
      .smartStatus()
      .then((s) => (smartBooks = new Map((s.on ? (s.report?.items ?? []) : []).filter((i) => i.bookId).map((i) => [i.bookId!, i]))))
      .catch(() => {});
    loadSuggestions();
  }

  /** Japanese novels to try next, from jiten.moe. Quick once its answers are kept on disk. */
  async function loadSuggestions() {
    const run = ++suggestionRun;
    await loadSettings();
    if (!settings["suggest.books"]) {
      suggested = null;
      return;
    }
    try {
      const s = await api.suggestions();
      if (run === suggestionRun) suggested = s;
    } catch (e) {
      console.error("suggestions:", e);
    }
  }

  /** How a suggestion compares in difficulty with a book read, by name unless it's the book it's like. */
  function compared(s: Suggestion): { text: string; tone: "easier" | "same" | "harder" } | null {
    const ref = s.reference;
    if (!ref || ref.difficulty == null || s.difficulty == null) return null;
    const named = ref.bookId !== s.because.bookId;
    const d = s.difficulty - ref.difficulty;
    if (d <= -0.2) return { text: named ? tr.s.easier(ref.title) : tr.s.easierPlain, tone: "easier" };
    if (d < 0.2) return { text: named ? tr.s.aboutLike(ref.title) : tr.s.sameLevel, tone: "same" };
    if (d < 0.5) return { text: named ? tr.s.bitHarder(ref.title) : tr.s.bitHarderPlain, tone: "harder" };
    return { text: named ? tr.s.harder(ref.title) : tr.s.harderPlain, tone: "harder" };
  }

  /** "About 6 h at your pace", from the reader's speed in Japanese books. */
  function timeAtPace(s: Suggestion): string | null {
    const speed = suggested?.charsPerHour;
    return speed && s.chars > 0 ? tr.s.atPace((s.chars / speed) * 3_600_000) : null;
  }

  async function hideSuggestion(s: Suggestion) {
    if (suggested) suggested = { ...suggested, suggestions: suggested.suggestions.filter((x) => x.deckId !== s.deckId) };
    await setSetting("suggest.hidden", [...settings["suggest.hidden"], s.deckId]);
    loadSuggestions();
  }

  /** Whether suggestions can start from a book: a Japanese EPUB (see is_japanese_book in backend.rs). */
  function suggestsFrom(b: Book): boolean {
    const lang = primaryLanguage(b.language);
    return settings["suggest.books"] && b.format === "epub" && (lang === "ja" || (!lang && b.vertical));
  }

  async function toggleSuggestFrom(b: Book) {
    menuFor = null;
    const ids = settings["suggest.ignoredBooks"];
    await setSetting("suggest.ignoredBooks", ids.includes(b.id) ? ids.filter((id) => id !== b.id) : [...ids, b.id]);
    loadSuggestions();
  }

  /** Adds books to the library; returns the ones added. */
  async function importPaths(paths: string[]): Promise<Book[]> {
    const accepted = paths.filter((p) => /\.(epub|cbz|zip|mokuro|pdf)$/i.test(p));
    if (accepted.length === 0) {
      errors = [tr.s.onlyBooks];
      return [];
    }
    busy = true;
    try {
      const outcome = await api.importBooks(accepted);
      errors = outcome.errors;
      if (settings["ocr.pdfOnImport"]) for (const b of outcome.books) if (b.format === "pdf") queuePdfOcr(b.id);
      await refresh();
      return outcome.books;
    } catch (e) {
      errors = [String(e)];
      return [];
    } finally {
      busy = false;
    }
  }

  async function addBooks() {
    const picked = await open({
      multiple: true,
      filters: [{ name: "Books", extensions: ["epub", "cbz", "zip", "mokuro", "pdf"] }],
    });
    if (!picked) return;
    await importPaths(Array.isArray(picked) ? picked : [picked]);
  }

  /** Books opened with Gromit Reader (on the command line, or from a second launch) are added and the first opened. */
  async function openFiles(files: string[]) {
    if (files.length === 0) return;
    const added = await importPaths(files);
    if (added.length > 0 && errors.length === 0) goto(readHref(added[0]));
  }

  // Books opened from Explorer while the app runs, queued by the layout.
  $effect(() => {
    if (ui.openFiles.length === 0) return;
    const files = ui.openFiles;
    ui.openFiles = [];
    openFiles(files);
  });

  async function toggleFinished(b: Book) {
    menuFor = null;
    await api.setFinished(b.id, !b.finishedAt).catch((e) => (errors = [String(e)]));
    await refresh();
  }

  async function remove(b: Book) {
    menuFor = null;
    if (!confirm(tr.s.removeConfirm(b.title))) return;
    await api.removeBook(b.id).catch((e) => (errors = [String(e)]));
    await refresh();
  }

  onMount(() => {
    setDocumentTitle("");
    loadSettings().then(() => {
      if (syncConfigured()) refreshDevices();
    });
    refresh().then(() => api.takeLaunchFiles().then(openFiles).catch(() => {}));
    let stopDrop: (() => void) | undefined;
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
      .then((u) => (stopDrop = u))
      .catch(() => {});
    return () => stopDrop?.();
  });
</script>

{#snippet cover(b: Book, cls: string)}
  <span class="cover {cls}">
    {#if b.cover && !brokenCovers[b.id]}
      <img src={bookUrl(b.id, b.cover)} alt="" loading="lazy" onerror={() => (brokenCovers[b.id] = true)} />
    {:else}
      <span class="plain" class:vertical={b.vertical} lang={b.language}>{b.title}</span>
    {/if}
    <span class="sheen" aria-hidden="true"></span>
  </span>
{/snippet}

<Page current="library" connections devices>
  {#if errors.length}
    <div class="errors glass" role="alert">
      {#each errors as e}<p>{e}</p>{/each}
      <button type="button" class="gel silver small" onclick={() => (errors = [])}>{tr.s.dismiss}</button>
    </div>
  {/if}

  {#if hero}
    <div class="row">
      <section class="card hero glass" aria-labelledby="hero-title">
        <a class="hero-cover" href={readHref(hero)} aria-label={tr.s.resumeAria(hero.title)}>{@render cover(hero, "big")}</a>
        <div class="hero-text">
          <span class="eyebrow">{tr.s.continueReading}</span>
          <h1 id="hero-title" lang={hero.language}>{hero.title}</h1>
          {#if hero.author}<span class="author" lang={hero.language}>{hero.author}</span>{/if}
          <span class="where">{whereLine(hero)}</span>
          <div class="bar" role="progressbar" aria-label={tr.s.bookProgress} aria-valuenow={pct(hero)} aria-valuemin="0" aria-valuemax="100">
            <span style:width="{pct(hero)}%"></span>
          </div>
          {#if devicesByBook.get(hero.id)?.length}
            <div class="chips" aria-label={tr.s.furthestPosition}>
              <span class="eyebrow">{tr.s.furthestPosition}</span>
              {#each furthest(hero) as d, i (d.device)}
                <span class="dev" class:top={i === 0}>
                  <Icon name={d.mine ? "monitor" : "ereader"} size={14} />
                  {d.device} · {Math.round(d.percentage * 100)}%
                </span>
              {/each}
            </div>
          {/if}
          <div class="actions">
            <a class="gel big" href={readHref(hero)}><Icon name="play" size={16} fill="currentColor" width={0} />{tr.s.resumeReading}</a>
            <a class="gel toggle" href="/insights">{tr.s.bookInsights}</a>
          </div>
        </div>
      </section>

      <section class="card also glass" aria-labelledby="also-title">
        <h2 id="also-title" class="eyebrow">{tr.s.alsoReading}</h2>
        {#each also as b (b.id)}
          <a class="also-row" href={readHref(b)}>
            {@render cover(b, "small")}
            <span class="also-text">
              <b lang={b.language}>{b.title}</b>
              <small>{b.format === "epub" ? `${pct(b)}%` : tr.s.pageOf(b.chapter + 1, Math.max(1, b.pages))}</small>
            </span>
            <Icon name="chevron" size={18} stroke="#2f6b94" />
          </a>
        {:else}
          <p class="quiet">{tr.s.nothingElse}</p>
        {/each}
      </section>

      <section class="card today glass" aria-labelledby="today-title">
        <h2 id="today-title" class="eyebrow">{tr.s.today}</h2>
        {#if theme.current === "teatime"}
          <!-- A cup of tea seen from above: the rim fills up towards the goal. -->
          <svg class="ring cup-ring" viewBox="0 0 172 160" role="img" aria-label={tr.s.todayAria(todayMin, goal)}>
            <circle cx="80" cy="80" r="74" fill="#f6e7c6" stroke="#d6b77b" stroke-width="2.5" />
            <circle cx="80" cy="80" r="62" fill="none" stroke="#e8d2a2" stroke-width="2" />
            <path d="M126 66h28a14 14 0 0 1 0 28h-28" fill="#fff8e8" stroke="#7a4a26" stroke-width="3" />
            <path d="M130 74h24a6 6 0 0 1 0 12h-24" fill="#f6e7c6" stroke="#7a4a26" stroke-width="2.5" />
            <circle cx="80" cy="80" r="55" fill="#fff8e8" stroke="#7a4a26" stroke-width="3" />
            <circle cx="80" cy="80" r="44" fill="none" stroke="#ebd7ae" stroke-width="10" />
            <circle
              cx="80"
              cy="80"
              r="44"
              fill="none"
              stroke="#557a2c"
              stroke-width="10"
              stroke-linecap="round"
              transform="rotate(-90 80 80)"
              stroke-dasharray="{Math.min(1, todayMin / goal) * 276.5} 277"
            />
            <circle cx="80" cy="80" r="35" fill="#a0623a" />
            <path d="M60 76C64 64 86 61 96 71" fill="none" stroke="#f6dfa2" stroke-width="3" stroke-linecap="round" opacity="0.45" />
            <text x="80" y="87" text-anchor="middle" class="ring-num">{todayMin}</text>
            <text x="80" y="103" text-anchor="middle" class="ring-of">{tr.s.ofGoal(goal)}</text>
          </svg>
        {:else}
        <svg class="ring" viewBox="0 0 120 120" role="img" aria-label={tr.s.todayAria(todayMin, goal)}>
          <defs>
            <linearGradient id="ringGrad" x1="0" y1="0" x2="1" y2="1">
              <stop offset="0" stop-color="#1aa6e6" />
              <stop offset="1" stop-color="#5fc22a" />
            </linearGradient>
          </defs>
          <circle cx="60" cy="60" r="48" fill="none" stroke="#d3e7f3" stroke-width="12" />
          <circle
            cx="60"
            cy="60"
            r="48"
            fill="none"
            stroke="url(#ringGrad)"
            stroke-width="12"
            stroke-linecap="round"
            transform="rotate(-90 60 60)"
            stroke-dasharray="{Math.min(1, todayMin / goal) * 301.6} 302"
          />
          <circle cx="60" cy="60" r="38" fill="rgba(255,255,255,0.75)" />
          <text x="60" y="62" text-anchor="middle" class="ring-num">{todayMin}</text>
          <text x="60" y="80" text-anchor="middle" class="ring-of">{tr.s.ofGoal(goal)}</text>
        </svg>
        {/if}
        <span class="fact"><Icon name="flame" size={16} stroke="#c46f05" /><b>{tr.s.dayStreak(run.days)}</b></span>
        <span class="fact"><Icon name="calendar" size={16} stroke="#0a6eb0" />{tr.s.minThisWeek(weekMin)}</span>
        <a class="soft-link" href="/insights">{tr.s.openInsights}</a>
      </section>
    </div>
  {/if}

  {#if resurfaced.length}
    <section class="card revisit glass" aria-labelledby="revisit-title">
      <h2 id="revisit-title" class="eyebrow"><Icon name="highlighter" size={14} />{tr.s.revisit}</h2>
      <div class="quotes">
        {#each resurfaced as h (h.id)}
          <figure>
            <blockquote lang={h.bookLanguage}><mark class="hl-{h.color}">{h.quote}</mark></blockquote>
            <figcaption>
              <span lang={h.bookLanguage}>{h.bookTitle}</span>
              <a href="{readHref({ id: h.bookId, format: h.bookFormat })}&note={h.id}">{tr.s.openInBook}</a>
            </figcaption>
          </figure>
        {/each}
      </div>
    </section>
  {/if}

  {#if picks.length}
    <section class="card suggest glass" aria-labelledby="suggest-title">
      <div class="suggest-head">
        <h2 id="suggest-title" class="eyebrow"><Icon name="sparkles" size={14} />{tr.s.tryNext}</h2>
        <span class="suggest-sub">{tr.s.tryNextSub}</span>
      </div>
      <ul class="picks">
        {#each shownPicks as s (s.deckId)}
          {@const level = compared(s)}
          {@const time = timeAtPace(s)}
          <li class="pick">
            <button type="button" class="pick-open" title={tr.s.openOnJiten(s.title)} onclick={() => openUrl(s.url)}>
              <span class="cover pick-cover">
                {#if brokenPickCovers[s.deckId]}
                  <span class="plain vertical" lang="ja">{s.title}</span>
                {:else}
                  <img src={jitenCover(s.deckId)} alt="" loading="lazy" onerror={() => (brokenPickCovers[s.deckId] = true)} />
                {/if}
                <span class="sheen" aria-hidden="true"></span>
              </span>
              <span class="pick-text">
                <b lang="ja">{s.title}</b>
                <small class="why">{tr.s.becauseYouRead(s.because.title)}</small>
                {#if level}
                  <span class="level {level.tone}" title="{level.text} · {tr.s.difficultyOf((s.difficulty ?? 0).toFixed(1))}">{level.text}</span>
                {/if}
                {#if time}<small class="time">{time}</small>{/if}
              </span>
            </button>
            <button type="button" class="pick-hide" aria-label="{tr.s.notInterested}: {s.title}" title={tr.s.notInterested} onclick={() => hideSuggestion(s)}>
              <Icon name="x" size={14} />
            </button>
          </li>
        {/each}
      </ul>
      {#if picks.length > PICKS_SHOWN}
        <button type="button" class="soft-link more-picks" aria-expanded={morePicks} onclick={() => (morePicks = !morePicks)}>
          {morePicks ? tr.s.fewerSuggestions : tr.s.moreSuggestions(picks.length - PICKS_SHOWN)}
        </button>
      {/if}
    </section>
  {/if}

  <section class="card shelves glass" aria-labelledby="shelves-title">
    <div class="shelf-head">
      <h2 id="shelves-title">{tr.s.shelves} <span class="count">{tr.s.bookCount(shelved.length)}</span></h2>
      <div class="tabs" role="group" aria-label={tr.s.shelves}>
        {#each shownShelves as s (s.id)}
          <button type="button" class="tab" aria-pressed={shelf === s.id} onclick={() => (shelf = s.id)}>{s.label()}</button>
        {/each}
      </div>
      <button type="button" class="gel green import" onclick={addBooks} disabled={busy}>
        <Icon name="plus" size={16} />{busy ? tr.s.importing : tr.s.importBooks}
      </button>
    </div>

    {#if loaded && books.length === 0}
      <div class="empty">
        {#if theme.current === "teatime"}
          <svg class="empty-cup" viewBox="0 0 32 32" aria-hidden="true">
            <path class="steam" d="M12 9c-2-2.5 2-3.5 0-6" />
            <path class="steam late" d="M18 9c-2-2.5 2-3.5 0-6" />
            <ellipse cx="15" cy="27.5" rx="12.5" ry="3" fill="#f3e3bf" stroke="#4a2a12" stroke-width="1" />
            <path d="M25 15c4.5 0 4.5 6.5-1 6.5" fill="none" stroke="#4a2a12" stroke-width="2.2" />
            <path d="M25 15c4.5 0 4.5 6.5-1 6.5" fill="none" stroke="#fff8e8" stroke-width="1" />
            <path d="M4.5 12.5h21v4a10.5 9.5 0 0 1-21 0z" fill="#fff8e8" stroke="#4a2a12" stroke-width="1" />
            <path d="M4.8 17h20.4" stroke="#b8432f" stroke-width="2" />
            <ellipse cx="15" cy="12.5" rx="10.5" ry="1.9" fill="#9c5b2e" stroke="#4a2a12" stroke-width="0.9" />
          </svg>
        {:else}
          <div class="drop-orb" aria-hidden="true"></div>
        {/if}
        <h3>{tr.s.emptyTitle}</h3>
        <p>{tr.s.emptyBody}</p>
        <p class="small">{tr.s.emptyHint}</p>
      </div>
    {:else if loaded && shelved.length === 0}
      {#if ui.search.trim()}
        <p class="quiet">
          {tr.s.nothingMatchesSearch(ui.search.trim())}
          <button type="button" class="gel silver small" onclick={() => (ui.search = "")}>{tr.s.clearSearch}</button>
        </p>
      {:else}
        <p class="quiet">{tr.s.nothingMatches}</p>
      {/if}
    {:else}
      <ul class="grid">
        {#each shelved as b (b.id)}
          {@const ahead = aheadDevice(b)}
          {@const series = seriesOf(b)}
          {@const smart = smartBooks.get(b.id)}
          <li
            class="item"
            oncontextmenu={(e) => {
              e.preventDefault();
              menuFor = b.id;
            }}
          >
            <a class="book" href={readHref(b)} title={b.title}>
              <span class="cover-wrap">
                {@render cover(b, "")}
                <span class="badges">
                  {#if b.format === "comic"}<span class="badge ocr">{tr.s.formatOcr}</span>{/if}
                  {#if b.format === "pdf"}<span class="badge ocr">{tr.s.formatPdf} · {tr.s.formatOcr}</span>{/if}
                  {#if ahead}<span class="badge dev"><Icon name="ereader" size={11} />{shortDevice(ahead.device)} · {Math.round(ahead.percentage * 100)}%</span>{/if}
                  {#if smart}<span class="badge smart" title={tr.s.smartBadge}><Icon name="download" size={11} />{smart.reason === "pick" ? tr.s.smartPick : tr.s.smartNext}</span>{/if}
                </span>
                {#if primaryLanguage(b.language) === "en"}<span class="badge en">EN</span>{/if}
              </span>
              <span class="plank" aria-hidden="true"></span>
              <span class="title" lang={b.language}>{b.title}</span>
              <span class="author" lang={b.language}>{b.author || " "}</span>
              {#if b.finishedAt}
                <span class="done"><Icon name="check" size={14} stroke="#2a8c10" />{tr.s.finished}</span>
              {:else}
                <span class="prog"><span class="track"><span style:width="{pct(b)}%"></span></span><b>{pct(b)}%</b></span>
              {/if}
            </a>
            {#if series}
              <a class="series-link" href="/mokuro?series={encodeURIComponent(series)}" title={tr.s.openSeries(series)}>
                <Icon name="books" size={13} /><span>{series}</span>
              </a>
            {/if}
            <button type="button" class="more" aria-label="{b.title}: …" aria-expanded={menuFor === b.id} onclick={() => (menuFor = menuFor === b.id ? null : b.id)}>⋯</button>
            {#if menuFor === b.id}
              <button type="button" class="scrim" aria-label={tr.s.close} onclick={() => (menuFor = null)}></button>
              <div class="menu glass" role="menu">
                <button type="button" role="menuitem" onclick={() => toggleFinished(b)}>{b.finishedAt ? tr.s.markUnfinished : tr.s.markFinished}</button>
                {#if suggestsFrom(b)}
                  <button type="button" role="menuitem" onclick={() => toggleSuggestFrom(b)}>
                    {settings["suggest.ignoredBooks"].includes(b.id) ? tr.s.suggestFromBook : tr.s.dontSuggestFromBook}
                  </button>
                {/if}
                <button type="button" role="menuitem" class="danger" onclick={() => remove(b)}>{tr.s.removeBook}</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if dragging}
    <div class="dropzone" aria-hidden="true"><div class="glass">{tr.s.dropHere}</div></div>
  {/if}
</Page>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .card {
    padding: 18px 20px;
  }
  .quiet {
    margin: 0;
    color: var(--ink-soft);
  }
  .errors {
    padding: 12px 18px;
    border-color: #f2b8a8;
    color: #7a1f0c;
  }
  .errors p {
    margin: 0 0 6px;
  }
  .cover {
    position: relative;
    display: block;
    overflow: hidden;
    border-radius: 4px 9px 9px 4px;
    aspect-ratio: 5 / 7;
    background: linear-gradient(165deg, #fff7e6, #f4d49c 60%, #e9b871);
    box-shadow: 0 10px 18px rgba(3, 45, 85, 0.28);
  }
  .cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .cover .sheen {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, rgba(0, 0, 0, 0.2) 0%, transparent 7%),
      linear-gradient(118deg, rgba(255, 255, 255, 0.55) 0%, rgba(255, 255, 255, 0.14) 36%, transparent 37%);
    pointer-events: none;
  }
  .plain {
    position: absolute;
    top: 10%;
    right: 12%;
    bottom: 10%;
    left: 12%;
    font-family: var(--serif-ja);
    font-weight: 700;
    font-size: 16px;
    color: #2a1a0b;
    overflow: hidden;
  }
  .plain.vertical {
    writing-mode: vertical-rl;
    letter-spacing: 0.1em;
  }
  .cover.big {
    width: 148px;
    border-radius: 4px 10px 10px 4px;
    box-shadow: 0 14px 26px rgba(3, 45, 85, 0.3);
    -webkit-box-reflect: below 3px linear-gradient(transparent 70%, rgba(255, 255, 255, 0.34));
  }
  .cover.small {
    flex: none;
    width: 40px;
  }
  .hero {
    flex: 2 1 470px;
    display: flex;
    flex-wrap: wrap;
    gap: 24px;
    padding: 22px 24px 20px;
  }
  .hero-cover {
    margin-bottom: 50px;
    transition: transform 0.25s ease;
  }
  .hero-cover:hover {
    transform: translateY(-4px);
  }
  .hero-text {
    flex: 1 1 250px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .hero h1 {
    margin: 0;
    font-family: var(--serif-ja);
    font-size: 34px;
    line-height: 1.2;
    font-weight: 700;
  }
  .author,
  .where {
    color: #31506a;
  }
  .bar {
    position: relative;
    height: 16px;
    border-radius: 999px;
    overflow: hidden;
    background: linear-gradient(180deg, #dfe8ef, #f7fbfd);
    border: 1px solid #9db7ca;
  }
  .bar span {
    position: relative;
    display: block;
    height: 100%;
    overflow: hidden;
    background: linear-gradient(180deg, #c9f7a6 0%, #6fd544 46%, #36b21f 54%, #63d43f 100%);
  }
  .bar span::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    width: 40%;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.7), transparent);
    animation: shimmer 2.8s ease-in-out infinite;
  }
  @keyframes shimmer {
    from {
      transform: translateX(-130%);
    }
    to {
      transform: translateX(330%);
    }
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .dev {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.75);
    border: 1px solid #b4d8ee;
  }
  .dev.top {
    color: #183f0a;
    background: linear-gradient(180deg, #f7fff0, #ddf6c8);
    border-color: #8fcf6a;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 4px;
  }
  .actions .gel {
    height: 46px;
    text-decoration: none;
  }
  .gel.big {
    font-size: 15px;
    padding: 0 22px;
  }
  .also {
    flex: 1 1 270px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .also h2,
  .today h2,
  .revisit h2 {
    margin: 0 0 4px;
  }
  .also-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 4px 8px;
    border-radius: 12px;
    color: var(--ink);
    text-decoration: none;
  }
  .also-row:hover {
    background: rgba(255, 255, 255, 0.6);
  }
  .also-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .also-text b {
    font-size: 15px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .also-text small {
    font-size: 12px;
    color: #31506a;
  }
  .today {
    flex: 1 1 210px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }
  .today h2 {
    align-self: flex-start;
  }
  .ring {
    width: 132px;
    height: 132px;
  }
  .ring-num {
    font-family: var(--round);
    font-weight: 800;
    font-size: 34px;
    fill: var(--ink);
  }
  .ring-of {
    font-size: 11.5px;
    fill: #31506a;
  }
  .fact {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }
  .soft-link {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    min-height: 44px;
    margin-top: 4px;
    border-radius: 12px;
    font-weight: 700;
    font-size: 13px;
    color: var(--ink);
    text-decoration: none;
    background: rgba(255, 255, 255, 0.6);
    border: 1px solid #b9dcef;
  }
  .revisit h2 {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .quotes {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }
  figure {
    flex: 1 1 300px;
    margin: 0;
    padding: 12px 14px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.7);
    border: 1px solid rgba(255, 255, 255, 0.95);
  }
  blockquote {
    margin: 0 0 8px;
    font-family: var(--serif-ja);
    font-size: 16px;
    line-height: 1.7;
  }
  figcaption {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    font-size: 12.5px;
    color: #31506a;
  }
  figcaption a {
    color: #0a5f9e;
    font-weight: 600;
  }
  .suggest-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 12px;
    margin-bottom: 12px;
  }
  .suggest h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
  .suggest-sub {
    font-size: 12.5px;
    color: #31506a;
  }
  .picks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(300px, 100%), 1fr));
    gap: 12px;
  }
  .pick {
    position: relative;
  }
  .pick-open {
    display: flex;
    gap: 14px;
    width: 100%;
    height: 100%;
    padding: 12px;
    border-radius: 14px;
    text-align: left;
    color: var(--ink);
    font: inherit;
    cursor: pointer;
    background: rgba(255, 255, 255, 0.6);
    border: 1px solid rgba(255, 255, 255, 0.95);
    transition: background 0.15s ease;
  }
  .pick-open:hover {
    background: rgba(255, 255, 255, 0.85);
  }
  .pick-cover {
    flex: none;
    width: 68px;
    align-self: flex-start;
  }
  .pick-cover .plain {
    font-size: 12px;
  }
  .pick-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 5px;
    padding-right: 18px;
  }
  .pick-text b {
    font-family: var(--serif-ja);
    font-size: 16px;
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .why,
  .time {
    max-width: 100%;
    font-size: 12px;
    color: #31506a;
  }
  .why {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .level {
    max-width: 100%;
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    border: 1px solid #b4d8ee;
    background: rgba(255, 255, 255, 0.8);
  }
  .level.same {
    color: #183f0a;
    background: linear-gradient(180deg, #f7fff0, #ddf6c8);
    border-color: #8fcf6a;
  }
  .level.harder {
    color: #6b3b00;
    background: linear-gradient(180deg, #fffaf0, #fde6bd);
    border-color: #f0b65c;
  }
  .level.easier {
    color: #0b3a5e;
    background: linear-gradient(180deg, #f6fbff, #d6ecfb);
  }
  .pick-hide {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.9);
    background: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.15s ease;
  }
  .pick:hover .pick-hide,
  .pick-hide:focus-visible {
    opacity: 1;
  }
  .more-picks {
    width: auto;
    margin: 12px auto 0;
    padding: 0 18px;
    cursor: pointer;
  }
  .shelves {
    padding: 20px 22px 26px;
  }
  .shelf-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 16px;
    margin-bottom: 18px;
  }
  .shelf-head h2 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
  }
  .count {
    font-size: 13px;
    font-weight: 600;
    color: #31506a;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tab {
    height: 40px;
    padding: 0 14px;
    border-radius: 999px;
    font-size: 13.5px;
    font-weight: 600;
    cursor: pointer;
    background: rgba(255, 255, 255, 0.55);
    border: 1px solid #b9dcef;
  }
  .tab[aria-pressed="true"] {
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    border-color: #4ea7d8;
    box-shadow: 0 2px 6px rgba(0, 90, 150, 0.2);
  }
  .import {
    margin-left: auto;
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(128px, 100%), 1fr));
    gap: 24px 18px;
  }
  .item {
    position: relative;
  }
  .book {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--ink);
    text-decoration: none;
    transition: transform 0.25s ease;
  }
  .book:hover {
    transform: translateY(-4px);
  }
  .cover-wrap {
    position: relative;
    display: block;
    margin-bottom: 6px;
  }
  .badges {
    position: absolute;
    top: 6px;
    left: 6px;
    right: 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 700;
    color: #0b2a45;
    background: rgba(255, 255, 255, 0.9);
    border: 1px solid #b4d8ee;
  }
  .badge.ocr {
    background: linear-gradient(180deg, #ffffff, #cdeefd);
    border-color: #4ea7d8;
  }
  .badge.smart {
    background: linear-gradient(180deg, #ffffff, #e9dcfb);
    border-color: #a585d8;
  }
  .badge.en {
    position: absolute;
    left: 6px;
    bottom: 6px;
  }
  .title {
    font-size: 14px;
    font-weight: 700;
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .book .author {
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .prog {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .track {
    flex: 1;
    height: 6px;
    border-radius: 999px;
    background: #d3e4ee;
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: linear-gradient(180deg, #b6f08c, #3fb51f);
  }
  .prog b {
    font-size: 12px;
    color: #1d4a2a;
  }
  .done {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    font-weight: 700;
    color: #2a8c10;
  }
  .series-link {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 100%;
    margin-top: 6px;
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 700;
    color: var(--accent);
    text-decoration: none;
    background: rgba(255, 255, 255, 0.7);
    border: 1px solid rgba(120, 160, 190, 0.45);
  }
  .series-link span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .series-link:hover,
  .series-link:focus-visible {
    background: #fff;
    border-color: var(--accent);
  }
  .more {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    border: 1px solid rgba(255, 255, 255, 0.9);
    background: rgba(255, 255, 255, 0.85);
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.15s ease;
  }
  .item:hover .more,
  .more:focus-visible,
  .more[aria-expanded="true"] {
    opacity: 1;
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 30;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .menu {
    position: absolute;
    z-index: 31;
    top: 38px;
    right: 0;
    display: flex;
    flex-direction: column;
    padding: 6px;
    min-width: 200px;
  }
  .menu button {
    text-align: left;
    padding: 10px 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    cursor: pointer;
  }
  .menu button:hover {
    background: rgba(10, 120, 200, 0.1);
  }
  .menu .danger {
    color: #9c2a14;
  }
  .empty {
    max-width: 520px;
    margin: 10px auto;
    text-align: center;
  }
  .empty h3 {
    margin: 12px 0 6px;
    font-family: var(--round);
    font-size: 22px;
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
  .dropzone {
    position: fixed;
    inset: 0;
    z-index: 40;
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

  /* Teatime: books stand on wooden shelves; the daily goal is a cup of tea. */
  .plank {
    display: none;
  }
  .empty-cup {
    width: 96px;
    height: 96px;
    overflow: visible;
  }
  .steam {
    fill: none;
    stroke: #b9a07a;
    stroke-width: 1.4;
    stroke-linecap: round;
    animation: steam 3.2s ease-in-out infinite;
  }
  .steam.late {
    animation-delay: 1.5s;
  }
  @keyframes steam {
    0% {
      transform: translateY(3px);
      opacity: 0;
    }
    40% {
      opacity: 0.9;
    }
    100% {
      transform: translateY(-5px);
      opacity: 0;
    }
  }
  :global(:root[data-theme="teatime"]) {
    .cover.big {
      /* Chrome won't take "none" here; "initial" turns the reflection off. */
      -webkit-box-reflect: initial;
    }
    .errors {
      border-color: #e3a08f;
      color: var(--tt-jam-deep);
    }
    .author,
    .where,
    .also-text small,
    .count,
    figcaption {
      color: var(--tt-milky);
    }
    .cover {
      border-radius: 3px 9px 9px 3px;
      background: var(--tt-jam);
      box-shadow: 0 10px 14px rgba(40, 20, 5, 0.35);
    }
    .cover .sheen {
      background:
        linear-gradient(90deg, rgba(0, 0, 0, 0.22) 0 7%, rgba(255, 255, 255, 0.14) 7% 8.5%, transparent 8.5%),
        linear-gradient(118deg, rgba(255, 255, 255, 0.22) 0%, transparent 38%);
    }
    .plain {
      top: 9%;
      right: 11%;
      bottom: auto;
      left: auto;
      max-height: 82%;
      padding: 8px 5px;
      background: #fff4da;
      border: 2px solid var(--tt-mustard);
      border-radius: 3px;
      font-size: 14px;
      color: var(--tt-tea);
    }
    .plain:not(.vertical) {
      left: 16%;
      right: 9%;
      padding: 10px 8px;
      text-align: center;
    }
    .cover.small .plain {
      display: none;
    }
    .cover.big {
      rotate: -2.5deg;
      box-shadow: 0 4px 0 rgba(0, 0, 0, 0.22), 0 16px 22px rgba(40, 20, 5, 0.38);
    }
    .hero-cover {
      margin-bottom: 8px;
    }
    .bar {
      height: 14px;
      background: var(--tt-dimple);
      border: 0;
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.3);
    }
    .bar span {
      border-radius: 999px;
      background: var(--tt-scarf);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.3), inset 0 -2px 0 rgba(0, 0, 0, 0.15);
    }
    .bar span::after {
      display: none;
    }
    .dev {
      background: var(--tt-oat);
      border: 1.5px solid #d6b77b;
      color: var(--tt-label);
      font-weight: 800;
    }
    .dev.top {
      background: var(--tt-moss);
      border-color: var(--tt-moss-deep);
      color: var(--tt-cream-ink);
    }
    .also-row:hover,
    .menu button:hover {
      background: #f6e6c2;
    }
    .suggest-sub,
    .why,
    .time {
      color: var(--tt-milky);
    }
    .pick-open {
      background: #fff8e8;
      border: 2px solid var(--tt-dimple);
    }
    .pick-open:hover {
      background: var(--tt-custard);
      border-color: #d6b77b;
    }
    .pick-cover {
      rotate: -1.5deg;
    }
    .pick:nth-child(even) .pick-cover {
      rotate: 1deg;
    }
    .level {
      color: var(--tt-label);
      background: var(--tt-oat);
      border: 1.5px solid #d6b77b;
      font-weight: 800;
    }
    .level.same {
      color: var(--tt-cream-ink);
      background: var(--tt-moss);
      border-color: var(--tt-moss-deep);
    }
    .level.harder {
      color: var(--tt-tea);
      background: var(--tt-mustard);
      border-color: var(--tt-mustard-deep);
    }
    .pick-hide {
      background: var(--tt-oat);
      border: 2px solid var(--tt-oat-edge);
    }
    .cup-ring {
      width: 160px;
      height: 150px;
    }
    .cup-ring .ring-num {
      fill: #fff4da;
      font-size: 30px;
    }
    .cup-ring .ring-of {
      fill: #f6dfa2;
      font-size: 11.5px;
      font-weight: 800;
    }
    .soft-link {
      border-radius: 999px;
      background: var(--tt-oat);
      border: 2px solid var(--tt-oat-edge);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.6), 0 3px 0 var(--tt-oat-edge);
    }
    figure {
      background: #fff8e8;
      border: 2px solid var(--tt-dimple);
    }
    figcaption a {
      color: var(--tt-jam);
    }
    .tab {
      border-radius: 999px;
      font-weight: 800;
      background: var(--tt-oat);
      border: 2px solid #d6b77b;
    }
    .tab[aria-pressed="true"] {
      color: var(--tt-cream-ink);
      background: var(--tt-moss);
      border-color: var(--tt-moss-deep);
      box-shadow: inset 0 2px 3px rgba(0, 0, 0, 0.2);
    }
    .grid {
      gap: 30px 18px;
      padding: 0 9px;
    }
    .book:hover {
      transform: none;
    }
    .cover-wrap {
      margin: 0 8px;
      transition: transform 0.25s ease;
    }
    .item:nth-child(3n + 1) .cover-wrap {
      rotate: -1deg;
    }
    .item:nth-child(3n + 2) .cover-wrap {
      rotate: 0.8deg;
    }
    .book:hover .cover-wrap {
      transform: translateY(-6px) rotate(-1.5deg);
    }
    .item:nth-child(6n + 2) .cover {
      background: #5a3519;
    }
    .item:nth-child(6n + 3) .cover {
      background: #2e3a5c;
    }
    .item:nth-child(6n + 4) .cover {
      background: var(--tt-mustard);
    }
    .item:nth-child(6n + 5) .cover {
      background: var(--tt-moss);
    }
    .item:nth-child(6n) .cover {
      background: #8fb3aa;
    }
    .plank {
      display: block;
      height: 16px;
      margin: 0 -9px 8px;
      background: linear-gradient(180deg, #c9905a 0 5px, #93592f 5px 12px, #6b3d1e 12px 16px);
      box-shadow: 0 10px 12px -7px rgba(40, 20, 5, 0.6);
    }
    .badge {
      color: var(--tt-label);
      background: var(--tt-oat);
      border: 1.5px solid #d6b77b;
      font-weight: 800;
    }
    .badge.ocr {
      color: var(--tt-cream-ink);
      background: var(--tt-moss);
      border-color: var(--tt-moss-deep);
    }
    .badge.smart {
      color: var(--tt-cream-ink);
      background: var(--tt-jam);
      border-color: var(--tt-jam-deep);
    }
    .track {
      height: 8px;
      background: var(--tt-dimple);
      box-shadow: inset 0 1px 2px rgba(110, 70, 25, 0.3);
    }
    .track span {
      background: repeating-linear-gradient(90deg, #b8432f 0 6px, #f6dfa2 6px 8px, #557a2c 8px 14px, #f6dfa2 14px 16px);
    }
    .prog b {
      color: var(--tt-label);
    }
    .done {
      color: var(--tt-moss-ink);
    }
    .done :global(svg) {
      stroke: var(--tt-moss-ink);
    }
    .more {
      background: var(--tt-oat);
      border: 2px solid var(--tt-oat-edge);
    }
    .menu .danger {
      color: var(--tt-jam);
    }
    .dropzone {
      background: rgba(90, 50, 20, 0.3);
    }
    .dropzone .glass {
      color: #4a2a12;
    }
  }
</style>

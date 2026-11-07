<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { api, moeCover, type MoeJob, type MoeSeries, type MoeSeriesDetail, type MoeVolume } from "$lib/api";
  import { count } from "$lib/format";
  import { strings } from "$lib/i18n.svelte";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import Icon from "$lib/Icon.svelte";

  const t = strings({
    en: {
      title: "Mokuro catalog",
      source: "Manga with mokuro text, from mokuro.moe",
      series: (n: number) => (n === 1 ? "1 series" : `${count(n)} series`),
      sort: "Sort",
      sorts: { title: "A–Z", newest: "Newest", wordiest: "Wordiest", rating: "Rating" } as Record<string, string>,
      allGenres: "All",
      refresh: "Refresh",
      volumes: (n: number) => (n === 1 ? "1 volume" : `${n} volumes`),
      chars: (n: number) => `${count(n)} characters`,
      perPage: (n: number) => `${count(n)} per page`,
      more: "Show more",
      loading: "Loading the catalog…",
      catalog: "Catalog",
      addAll: "Add every volume",
      add: "Add to library",
      read: "Read",
      queued: "Waiting…",
      adding: "Adding…",
      retry: "Try again",
      pages: (n: number) => `${n} pages`,
      missing: (n: number) => `${n} pages missing`,
      textPending: "Text not ready yet",
      none: "Nothing matches",
      noneBody: "Try another search or genre.",
      offline: "Couldn't load the catalog",
      saved: "Volumes download into Gromit's data folder and open like any comic with a .mokuro file.",
    },
    ja: {
      title: "Mokuroカタログ",
      source: "mokuro.moeのmokuro済み漫画",
      series: (n: number) => `${count(n)}シリーズ`,
      sort: "並び順",
      sorts: { title: "名前順", newest: "新着", wordiest: "文字が多い", rating: "評価" } as Record<string, string>,
      allGenres: "すべて",
      refresh: "更新",
      volumes: (n: number) => `${n}巻`,
      chars: (n: number) => `${count(n)}字`,
      perPage: (n: number) => `1ページ${count(n)}字`,
      more: "もっと見る",
      loading: "カタログを読み込み中…",
      catalog: "カタログ",
      addAll: "全巻を追加",
      add: "ライブラリに追加",
      read: "読む",
      queued: "待機中…",
      adding: "追加中…",
      retry: "再試行",
      pages: (n: number) => `${n}ページ`,
      missing: (n: number) => `${n}ページ欠落`,
      textPending: "文字データ準備中",
      none: "見つかりません",
      noneBody: "別の検索語やジャンルを試してください。",
      offline: "カタログを読み込めませんでした",
      saved: "巻はGromitのデータフォルダーにダウンロードされ、.mokuroファイル付きの漫画として開きます。",
    },
  });

  type Sort = "title" | "newest" | "wordiest" | "rating";
  const PAGE = 60;
  /** The catalog and a series show from Gromit's cache at once; older than this, they're fetched again behind it. */
  const CATALOG_STALE = 60 * 60 * 1000;
  const SERIES_STALE = 10 * 60 * 1000;

  let all = $state<MoeSeries[]>([]);
  let loaded = $state(false);
  let error = $state("");
  let refreshing = $state(false);
  let sort = $state<Sort>("title");
  let genre = $state<string | null>(null);
  let shown = $state(PAGE);
  let jobs = $state<MoeJob[]>([]);
  let current = $state<MoeSeriesDetail | null>(null);
  let seriesError = $state("");

  const seriesName = $derived(page.url.searchParams.get("series"));
  const info = $derived(all.find((s) => s.name === seriesName) ?? null);

  const titleOf = (s: MoeSeries) => s.titles?.native || s.name;
  const subtitleOf = (s: MoeSeries) => {
    const other = s.titles?.english || s.titles?.romaji || "";
    return other && other !== titleOf(s) ? other : "";
  };
  const score = (s: MoeSeries) => (typeof s.community?.score === "number" ? (s.community.score / 10).toFixed(1) : "");
  const density = (s: MoeSeries) => (s.total_pages ? s.total_chars / s.total_pages : 0);
  const line = (...parts: (string | false)[]) => parts.filter(Boolean).join(" · ");

  /** The commonest genres, for the filter chips. */
  const genres = $derived.by(() => {
    const tally = new Map<string, number>();
    for (const s of all) for (const g of s.community?.genres ?? []) tally.set(g, (tally.get(g) ?? 0) + 1);
    return [...tally.entries()].sort((a, b) => b[1] - a[1]).slice(0, 14).map(([g]) => g);
  });

  const filtered = $derived.by(() => {
    const q = ui.search.trim().toLowerCase();
    const list = all.filter(
      (s) =>
        (!genre || s.community?.genres?.includes(genre)) &&
        (!q || [s.name, s.titles?.native, s.titles?.english, s.titles?.romaji].some((x) => x?.toLowerCase().includes(q))),
    );
    const by: Record<Sort, (a: MoeSeries, b: MoeSeries) => number> = {
      title: (a, b) => (a.titles?.romaji || a.name).localeCompare(b.titles?.romaji || b.name),
      newest: (a, b) => b.latest_volume_modified - a.latest_volume_modified,
      wordiest: (a, b) => density(b) - density(a),
      rating: (a, b) => (b.community?.score ?? -1) - (a.community?.score ?? -1),
    };
    return list.sort(by[sort]);
  });

  // A new search, sort or genre starts the grid from the top again.
  $effect(() => {
    void [ui.search, sort, genre];
    shown = PAGE;
  });

  /** The volume's number, from the last number in its name ("…-01" is 1). */
  function volumeNumber(name: string): number | null {
    const m = name.match(/(\d+)(?!.*\d)/);
    return m ? Number(m[1]) : null;
  }

  /** What the volume is called in the library: the Japanese title and its number. */
  function libraryTitle(v: MoeVolume): string {
    const base = info ? titleOf(info) : (seriesName ?? v.name);
    const n = volumeNumber(v.name);
    return n === null || (current?.volumes.length === 1 && n === 1) ? base : `${base} ${n}`;
  }

  const jobFor = (v: MoeVolume) => jobs.find((j) => j.series === seriesName && j.volume === v.name);
  const percent = (j: MoeJob) => (j.total ? Math.floor((j.done / j.total) * 100) : 0);

  async function add(v: MoeVolume) {
    if (!seriesName) return;
    jobs = await api.moeDownload(seriesName, v.name, libraryTitle(v)).catch((e) => {
      seriesError = String(e);
      return jobs;
    });
    poll();
  }

  async function addAll() {
    for (const v of current?.volumes ?? []) {
      const job = jobFor(v);
      if (!v.bookId && !v.ocr_pending && (!job || job.state === "failed")) await add(v);
    }
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Follows the downloads until they're all in the library. */
  function poll() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      jobs = await api.moeJobs().catch(() => jobs);
      for (const j of jobs) {
        const v = j.state === "done" && current?.name === j.series ? current.volumes.find((x) => x.name === j.volume) : undefined;
        if (v && j.bookId) v.bookId = j.bookId;
      }
      if (jobs.some((j) => j.state === "queued" || j.state === "downloading" || j.state === "downloaded")) poll();
    }, 800);
  }

  $effect(() => {
    const name = seriesName;
    current = null;
    seriesError = "";
    if (!name) return;
    const get = (refresh: boolean): Promise<void> =>
      api.moeSeries(name, refresh).then((s) => {
        if (seriesName !== name) return;
        current = s;
        if (!refresh && Date.now() - s.fetchedAt > SERIES_STALE) get(true).catch(() => {});
      });
    get(false).catch((e) => (seriesError = String(e)));
  });

  /**
   * Shows the catalog as Gromit last kept it, then, if that's old, fetches it
   * again behind the grid (`quiet`: a failure there leaves the grid be).
   * `refresh` alone (the button) fetches it now.
   */
  async function load(refresh = false, quiet = false) {
    refreshing = refresh;
    try {
      const got = await api.moeLibrary(refresh);
      all = got.series;
      error = "";
      if (!refresh && Date.now() - got.fetchedAt > CATALOG_STALE) void load(true, true);
    } catch (e) {
      if (!all.length || !quiet) error = String(e);
    } finally {
      loaded = true;
      if (refresh) refreshing = false;
    }
  }

  const open = (s: MoeSeries) => goto(`/mokuro?series=${encodeURIComponent(s.name)}`);

  onMount(() => {
    setDocumentTitle("");
    load();
    api.moeJobs().then((j) => {
      jobs = j;
      poll();
    });
    return () => clearTimeout(timer);
  });
</script>

{#snippet coverOf(path: string | null, alt: string)}
  {#if path}
    <img src={moeCover(path)} {alt} loading="lazy" />
  {:else}
    <span class="nocover"><Icon name="books" size={28} stroke="#7a90a4" /></span>
  {/if}
{/snippet}

<Page current="mokuro" connections>
  {#if seriesName}
    <section class="panel head">
      <button type="button" class="gel small back" onclick={() => goto("/mokuro")}><Icon name="chevron-left" size={16} />{t.s.catalog}</button>
      <div class="hero">
        <span class="cover big">{@render coverOf(current?.cover ?? info?.cover ?? null, "")}</span>
        <div class="about">
          <h1 lang="ja">{info ? titleOf(info) : seriesName}</h1>
          {#if info && subtitleOf(info)}<p class="sub">{subtitleOf(info)}</p>{/if}
          {#if info}
            <p class="meta">{line(t.s.volumes(info.volume_count), t.s.chars(info.total_chars), t.s.perPage(density(info)), !!score(info) && `★ ${score(info)}`)}</p>
            {#if info.community?.genres?.length}
              <div class="tags">{#each info.community.genres as g (g)}<span class="chip">{g}</span>{/each}</div>
            {/if}
          {/if}
          {#if current && current.volumes.length > 1}
            <button type="button" class="gel green add-all" onclick={addAll}><Icon name="download" size={16} />{t.s.addAll}</button>
          {/if}
        </div>
      </div>
    </section>

    {#if seriesError}<div class="panel error" role="alert">{seriesError}</div>{/if}

    {#if current}
      <section class="panel" aria-label={t.s.volumes(current.volumes.length)}>
        <div class="volumes">
          {#each current.volumes as v (v.name)}
            {@const job = jobFor(v)}
            <article class="volume">
              <span class="cover">{@render coverOf(v.cover, v.name)}</span>
              <b class="vname" lang="ja">{volumeNumber(v.name) ?? v.name}</b>
              <small>{t.s.pages(v.page_count)}{#if v.missing_pages} · <span class="warn">{t.s.missing(v.missing_pages)}</span>{/if}</small>
              {#if v.bookId}
                <a class="gel green small" href="/manga?id={encodeURIComponent(v.bookId)}"><Icon name="play" size={14} />{t.s.read}</a>
              {:else if job?.state === "downloading"}
                <div class="progress" role="progressbar" aria-valuenow={percent(job)} aria-valuemin="0" aria-valuemax="100">
                  <span style:width="{percent(job)}%"></span><em>{percent(job)}%</em>
                </div>
              {:else if job?.state === "queued"}
                <span class="state">{t.s.queued}</span>
              {:else if job?.state === "downloaded"}
                <span class="state">{t.s.adding}</span>
              {:else if v.ocr_pending}
                <span class="state">{t.s.textPending}</span>
              {:else}
                <button type="button" class="gel small" title={job?.error ?? ""} onclick={() => add(v)}>
                  <Icon name="download" size={14} />{job?.state === "failed" ? t.s.retry : t.s.add}
                </button>
                {#if job?.error}<small class="warn" title={job.error}>{job.error}</small>{/if}
              {/if}
            </article>
          {/each}
        </div>
        <p class="quiet">{t.s.saved}</p>
      </section>
    {:else if !seriesError}
      <section class="panel quiet">{t.s.loading}</section>
    {/if}
  {:else}
    <section class="panel toolbar">
      <div class="row1">
        <h1>{t.s.title}</h1>
        <span class="count">{loaded && !error ? t.s.series(filtered.length) : ""}</span>
        <span class="spacer"></span>
        <div class="seg" role="group" aria-label={t.s.sort}>
          {#each ["title", "newest", "wordiest", "rating"] as const as s (s)}
            <button type="button" class="gel toggle" aria-pressed={sort === s} onclick={() => (sort = s)}>{t.s.sorts[s]}</button>
          {/each}
        </div>
        <button type="button" class="icon-btn" class:spin={refreshing} aria-label={t.s.refresh} title={t.s.refresh} disabled={refreshing} onclick={() => load(true)}><Icon name="sync" size={18} /></button>
      </div>
      <p class="sub">{t.s.source}</p>
      {#if genres.length}
        <div class="genres" role="group" aria-label="Genres">
          <button type="button" class="gel toggle small" aria-pressed={genre === null} onclick={() => (genre = null)}>{t.s.allGenres}</button>
          {#each genres as g (g)}
            <button type="button" class="gel toggle small" aria-pressed={genre === g} onclick={() => (genre = genre === g ? null : g)}>{g}</button>
          {/each}
        </div>
      {/if}
    </section>

    {#if error}
      <section class="panel error" role="alert"><b>{t.s.offline}</b> · {error}</section>
    {/if}
    {#if !loaded}
      <section class="panel quiet">{t.s.loading}</section>
    {:else if error && !all.length}
      <!-- Nothing kept to show: the error says why. -->
    {:else if filtered.length === 0}
      <section class="panel empty">
        <h2>{t.s.none}</h2>
        <p>{t.s.noneBody}</p>
      </section>
    {:else}
      <section class="grid" aria-label={t.s.title}>
        {#each filtered.slice(0, shown) as s (s.name)}
          <button type="button" class="series" onclick={() => open(s)}>
            <span class="cover" class:stack={s.volume_count > 1}>{@render coverOf(s.cover, "")}</span>
            <b lang="ja">{titleOf(s)}</b>
            {#if subtitleOf(s)}<small class="en">{subtitleOf(s)}</small>{/if}
            <small>{line(t.s.volumes(s.volume_count), !!score(s) && `★ ${score(s)}`)}</small>
          </button>
        {/each}
      </section>
      {#if shown < filtered.length}
        <button type="button" class="gel more" onclick={() => (shown += PAGE)}>{t.s.more}</button>
      {/if}
    {/if}
  {/if}
</Page>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row1 {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  h1 {
    margin: 0;
    font-size: 24px;
  }
  .count {
    color: var(--ink-soft);
    font-weight: 600;
  }
  .spacer {
    flex: 1;
  }
  .sub {
    margin: 0;
    color: var(--ink-soft);
  }
  .genres {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 14px;
  }
  .series {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px;
    border-radius: 16px;
    text-align: left;
    font: inherit;
    color: var(--ink);
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.86), rgba(255, 255, 255, 0.62));
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 8px 20px rgba(3, 58, 104, 0.12);
    cursor: pointer;
  }
  .series:hover,
  .series:focus-visible {
    border-color: #6cc82c;
    box-shadow: 0 10px 24px rgba(47, 138, 18, 0.22);
  }
  .series b {
    font-family: var(--serif-ja);
    font-size: 15px;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .series small,
  .volume small {
    color: var(--ink-soft);
    font-size: 12px;
  }
  .series .en {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .cover {
    position: relative;
    display: block;
    aspect-ratio: 5 / 7;
    border-radius: 10px;
    overflow: hidden;
    background: #e6eef5;
    box-shadow: 0 4px 10px rgba(3, 58, 104, 0.18);
  }
  .cover.stack {
    box-shadow: 4px 4px 0 -1px #ffffff, 5px 5px 0 -1px #b8cad8, 0 4px 10px rgba(3, 58, 104, 0.18);
  }
  .cover :global(img) {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .nocover {
    display: grid;
    place-items: center;
    height: 100%;
  }
  .more {
    align-self: center;
  }
  .spin :global(svg) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .back {
    align-self: flex-start;
  }
  .hero {
    display: flex;
    gap: 20px;
    align-items: flex-start;
  }
  .cover.big {
    flex: 0 0 150px;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .about h1 {
    font-family: var(--serif-ja);
    font-size: 26px;
  }
  .meta {
    margin: 0;
    font-weight: 600;
    color: #31506a;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .add-all {
    align-self: flex-start;
  }
  .volumes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 16px;
    margin-bottom: 12px;
  }
  .volume {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .vname {
    font-size: 15px;
  }
  .volume .gel {
    align-self: flex-start;
  }
  .state {
    font-size: 13px;
    font-weight: 600;
    color: #31506a;
  }
  .warn {
    color: #a65d06;
  }
  .volume small.warn {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .progress {
    position: relative;
    height: 22px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.7);
    border: 1px solid #9fb9cc;
    overflow: hidden;
  }
  .progress span {
    position: absolute;
    inset: 0 auto 0 0;
    background: linear-gradient(180deg, #c6f28f, #6cc82c 55%, #4ea620);
  }
  .progress em {
    position: relative;
    display: block;
    text-align: center;
    font: 700 12px/20px inherit;
    font-style: normal;
    color: #1d4d0b;
  }
  .quiet {
    margin: 0;
    color: var(--ink-soft);
  }
  .empty {
    text-align: center;
    padding: 36px 20px;
  }
  .error {
    color: #7a1f0c;
  }
  @media (max-width: 640px) {
    .hero {
      flex-direction: column;
    }
  }
</style>

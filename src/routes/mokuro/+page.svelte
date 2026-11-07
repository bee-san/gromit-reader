<script lang="ts">
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    api,
    moeCover,
    type Band,
    type ForYou,
    type MoeJob,
    type MoeSeries,
    type MoeSeriesDetail,
    type MoeVolume,
    type RecModel,
    type RecPick,
    type RecsStatus,
  } from "$lib/api";
  import { count } from "$lib/format";
  import { i18n, strings } from "$lib/i18n.svelte";
  import { ui, setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import Icon from "$lib/Icon.svelte";

  /** 336,869 → "337k" (in Japanese, "33.7万"). */
  function compact(n: number): string {
    if (i18n.lang === "ja") return n >= 10_000 ? `${(n / 10_000).toFixed(n >= 100_000 ? 0 : 1)}万` : count(n);
    return n >= 1000 ? `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}k` : String(n);
  }

  const t = strings({
    en: {
      title: "Mokuro catalog",
      source: "Manga with mokuro text, from mokuro.moe",
      series: (n: number) => (n === 1 ? "1 series" : `${count(n)} series`),
      sort: "Sort",
      sorts: { popular: "Popular", foryou: "For you", easiest: "Easiest for you", rating: "Rating", newest: "Newest", title: "A–Z" } as Record<string, string>,
      filters: "Filters",
      filtersOn: (n: number) => `Filters · ${n}`,
      difficultyFilter: "Difficulty for you",
      anyDifficulty: "Any difficulty",
      bands: { easy: "Comfortable", stretch: "Stretch", hard: "Hard", none: "No jiten data" } as Record<string, string>,
      genresLabel: "Genres",
      allGenres: "All genres",
      refresh: "Refresh",
      volumes: (n: number) => (n === 1 ? "1 volume" : `${n} volumes`),
      editions: (n: number) => `${n} editions`,
      chars: (n: number) => `${count(n)} characters`,
      perPage: (n: number) => `${count(n)} per page`,
      known: (n: number) => `${n}% known`,
      newWords: (n: number) => `≈${n} new words a page`,
      members: (n: number) => `${compact(n)} members`,
      difficultyOf: (d: string) => `Difficulty ${d}`,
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
      noneBody: "Try another search, difficulty or genre.",
      offline: "Couldn't load the catalog",
      saved: "Volumes download into Gromit's data folder and open like any comic with a .mokuro file.",
      forYou: "For you",
      forYouSub: (target: string) => `From what you've read · target difficulty ${target}`,
      morePicks: "Show three more",
      slots: { best: "Best match", also: "Also for you", different: "Something different" } as Record<string, string>,
      verbs: { read: "read", played: "played", watched: "watched" } as Record<string, string>,
      reasonBefore: (verb: string) => `Because you ${verb} `,
      reasonAfter: (_verb: string) => "",
      hours: (h: number) => `${Math.max(1, Math.round(h))} h`,
      onList: "On your jiten list: ",
      outside: "Outside your usual stories: ",
      open: "Open",
      why: "Why this?",
      notForMe: "Not for me",
      dismissed: (title: string) => `${title} won't be suggested again.`,
      parts: { taste: "Your kind of story", similar: "Like something you read", fit: "Right difficulty", quality: "Well loved" } as Record<string, string>,
      fetching: "Fetching difficulty and popularity",
      fetchStep: {
        anki: "your words, from Anki",
        send: "your words, sent to jiten",
        coverage: "jiten, counting what you know",
        jiten: "jiten.moe's manga",
        anilist: "AniList's members",
        anchors: "your reading, matched to jiten",
        search: "AniList, for titles jiten doesn't have",
      } as Record<string, string>,
      fetchFailed: (e: string) => `Couldn't fetch jiten's data: ${e}`,
      noKey: "Add a jiten.moe API key in Settings to see how much of each manga you know.",
      difficulty: "Difficulty",
      jitenDifficulty: "jiten difficulty",
      yourTarget: "Your target",
      yourBand: "For you",
      wordsKnown: "Words you know",
      newWordsPage: "New words a page",
      learnerRank: "Learner rank on jiten",
      learnerRankValue: (rank: number, lists: number) => (lists ? `#${count(rank)} · on ${count(lists)} lists` : `#${count(rank)}`),
      anilistMembers: "AniList members",
      openJiten: "Open on jiten",
      notOnJiten: "jiten.moe doesn't have this manga yet, so there's no difficulty for it.",
      requestJiten: "Request it on jiten",
      editionsLabel: "Editions",
    },
    ja: {
      title: "Mokuroカタログ",
      source: "mokuro.moeのmokuro済み漫画",
      series: (n: number) => `${count(n)}シリーズ`,
      sort: "並び順",
      sorts: { popular: "人気", foryou: "おすすめ", easiest: "読みやすい順", rating: "評価", newest: "新着", title: "名前順" } as Record<string, string>,
      filters: "絞り込み",
      filtersOn: (n: number) => `絞り込み · ${n}`,
      difficultyFilter: "あなたにとっての難しさ",
      anyDifficulty: "難易度すべて",
      bands: { easy: "楽に読める", stretch: "少し背伸び", hard: "難しい", none: "jitenデータなし" } as Record<string, string>,
      genresLabel: "ジャンル",
      allGenres: "ジャンルすべて",
      refresh: "更新",
      volumes: (n: number) => `${n}巻`,
      editions: (n: number) => `${n}版`,
      chars: (n: number) => `${count(n)}字`,
      perPage: (n: number) => `1ページ${count(n)}字`,
      known: (n: number) => `既知語${n}%`,
      newWords: (n: number) => `1ページ約${n}語が未知`,
      members: (n: number) => `${compact(n)}人`,
      difficultyOf: (d: string) => `難易度${d}`,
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
      noneBody: "別の検索語・難易度・ジャンルを試してください。",
      offline: "カタログを読み込めませんでした",
      saved: "巻はGromitのデータフォルダーにダウンロードされ、.mokuroファイル付きの漫画として開きます。",
      forYou: "おすすめ",
      forYouSub: (target: string) => `読んだ作品から · 目標の難易度 ${target}`,
      morePicks: "ほかの3冊",
      slots: { best: "いちばんのおすすめ", also: "こちらもおすすめ", different: "いつもと違う一冊" } as Record<string, string>,
      verbs: { read: "読んだ", played: "遊んだ", watched: "観た" } as Record<string, string>,
      reasonBefore: (_verb: string) => "",
      reasonAfter: (verb: string) => `を${verb}から`,
      hours: (h: number) => `${Math.max(1, Math.round(h))}時間`,
      onList: "jitenのリスト: ",
      outside: "いつもと違うジャンル: ",
      open: "開く",
      why: "理由",
      notForMe: "興味なし",
      dismissed: (title: string) => `${title}は今後おすすめしません。`,
      parts: { taste: "好みに合う", similar: "読んだ作品に似ている", fit: "ちょうどいい難しさ", quality: "評価が高い" } as Record<string, string>,
      fetching: "難易度と人気を取得中",
      fetchStep: {
        anki: "Ankiから単語を読み込み",
        send: "単語をjitenに送信",
        coverage: "jitenが既知語率を計算",
        jiten: "jiten.moeの漫画",
        anilist: "AniListの登録者数",
        anchors: "読んだ作品をjitenと照合",
        search: "jitenにない作品をAniListで検索",
      } as Record<string, string>,
      fetchFailed: (e: string) => `jitenのデータを取得できませんでした: ${e}`,
      noKey: "設定でjiten.moeのAPIキーを入れると、各漫画の既知語の割合がわかります。",
      difficulty: "難易度",
      jitenDifficulty: "jitenの難易度",
      yourTarget: "あなたの目標",
      yourBand: "あなたにとって",
      wordsKnown: "知っている語",
      newWordsPage: "1ページの未知語",
      learnerRank: "jitenの学習者人気",
      learnerRankValue: (rank: number, lists: number) => (lists ? `${count(rank)}位 · ${count(lists)}件のリスト` : `${count(rank)}位`),
      anilistMembers: "AniListの登録者",
      openJiten: "jitenで開く",
      notOnJiten: "jiten.moeにまだこの漫画がないため、難易度はありません。",
      requestJiten: "jitenにリクエスト",
      editionsLabel: "版",
    },
  });

  type Sort = "popular" | "foryou" | "easiest" | "rating" | "newest" | "title";
  const SORTS: Sort[] = ["popular", "foryou", "easiest", "rating", "newest", "title"];
  type BandFilter = Band | "none" | null;
  const BANDS = ["easy", "stretch", "hard", "none"] as const;
  const PARTS = ["taste", "similar", "fit", "quality"] as const;
  const PAGE = 60;
  /** The catalog and a series show from Gromit's cache at once; older than this, they're fetched again behind it. */
  const CATALOG_STALE = 60 * 60 * 1000;
  const SERIES_STALE = 10 * 60 * 1000;

  let all = $state<MoeSeries[]>([]);
  let loaded = $state(false);
  let error = $state("");
  let refreshing = $state(false);
  let sort = $state<Sort>("popular");
  let genre = $state<string | null>(null);
  let band = $state<BandFilter>(null);
  let filtersOpen = $state(false);
  let shown = $state(PAGE);
  let jobs = $state<MoeJob[]>([]);
  let current = $state<MoeSeriesDetail | null>(null);
  let seriesError = $state("");
  /** Your level, the target and the learned weights. */
  let model = $state<RecModel | null>(null);
  let forYou = $state<ForYou | null>(null);
  let pickOffset = $state(0);
  let whyOpen = $state<string | null>(null);
  let notice = $state("");
  /** The background fetch of jiten's and AniList's data. */
  let recs = $state<RecsStatus | null>(null);

  const seriesName = $derived(page.url.searchParams.get("series"));
  const byName = $derived(new Map(all.map((s) => [s.name, s])));
  const info = $derived(seriesName ? (byName.get(seriesName) ?? null) : null);
  /** The work a series belongs to (its lead edition), whose editions are listed together. */
  const work = $derived(info?.lead === false ? (all.find((s) => s.editions?.includes(info.name)) ?? info) : info);
  const editions = $derived(work?.editions ?? []);
  /** One card per work: editions (HD Scan, Upscaled…) are listed on its page. */
  const works = $derived(all.filter((s) => s.lead !== false));

  const titleOf = (s: MoeSeries) => s.titles?.native || s.name;
  const subtitleOf = (s: MoeSeries) => {
    const other = s.titles?.english || s.titles?.romaji || "";
    return other && other !== titleOf(s) ? other : "";
  };
  const score = (s: MoeSeries) => (typeof s.community?.score === "number" ? (s.community.score / 10).toFixed(1) : "");
  const density = (s: MoeSeries) => (s.total_pages ? s.total_chars / s.total_pages : 0);
  const line = (...parts: (string | false)[]) => parts.filter(Boolean).join(" · ");
  const bandOf = (s: MoeSeries): Band | "none" | null => (s.jiten ? (s.band ?? null) : "none");
  /** The known bar spans 55–95% known, where the catalog's titles lie. */
  const meter = (coverage: number) => Math.max(0, Math.min(100, ((coverage - 55) / 40) * 100));
  const verbOf = (mediaType: number) => (mediaType === 6 ? "played" : mediaType === 1 ? "watched" : "read");

  /** The commonest genres, for the filter chips. */
  const genres = $derived.by(() => {
    const tally = new Map<string, number>();
    for (const s of works) for (const g of s.community?.genres ?? []) tally.set(g, (tally.get(g) ?? 0) + 1);
    return [...tally.entries()].sort((a, b) => b[1] - a[1]).slice(0, 14).map(([g]) => g);
  });

  const bandCounts = $derived.by(() => {
    const tally: Record<string, number> = { easy: 0, stretch: 0, hard: 0, none: 0 };
    for (const s of works) {
      const b = bandOf(s);
      if (b) tally[b]++;
    }
    return tally;
  });
  const activeFilters = $derived((band ? 1 : 0) + (genre ? 1 : 0));

  /** Higher first, or lower first; titles without the number go last either way. */
  const desc = (f: (s: MoeSeries) => number | null | undefined) => (a: MoeSeries, b: MoeSeries) => {
    const x = f(a);
    const y = f(b);
    return x == null ? (y == null ? 0 : 1) : y == null ? -1 : y - x;
  };
  const asc = (f: (s: MoeSeries) => number | null | undefined) => (a: MoeSeries, b: MoeSeries) => {
    const x = f(a);
    const y = f(b);
    return x == null ? (y == null ? 0 : 1) : y == null ? -1 : x - y;
  };

  const filtered = $derived.by(() => {
    const q = ui.search.trim().toLowerCase();
    const list = works.filter(
      (s) =>
        (!genre || s.community?.genres?.includes(genre)) &&
        (!band || bandOf(s) === band) &&
        (!q || [s.name, s.titles?.native, s.titles?.english, s.titles?.romaji, ...(s.editions ?? [])].some((x) => x?.toLowerCase().includes(q))),
    );
    const by: Record<Sort, (a: MoeSeries, b: MoeSeries) => number> = {
      popular: desc((s) => s.anilist?.members),
      foryou: (a, b) => desc((s) => s.forYou)(a, b) || desc((s) => s.anilist?.members)(a, b),
      // The share of words you know; without a jiten key, jiten's difficulty.
      easiest: (a, b) => desc((s) => s.jiten?.coverage)(a, b) || asc((s) => s.jiten?.difficulty)(a, b),
      rating: (a, b) => (b.community?.score ?? -1) - (a.community?.score ?? -1),
      newest: (a, b) => b.latest_volume_modified - a.latest_volume_modified,
      title: (a, b) => (a.titles?.romaji || a.name).localeCompare(b.titles?.romaji || b.name),
    };
    return list.sort(by[sort]);
  });

  // A new search, sort or filter starts the grid from the top again.
  $effect(() => {
    void [ui.search, sort, genre, band];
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
    // Opening a series is something the suggestions learn from.
    api.recsEvent(name, "opened").catch(() => {});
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
      model = got.model ?? null;
      error = "";
      if (!refresh && Date.now() - got.fetchedAt > CATALOG_STALE) void load(true, true);
    } catch (e) {
      if (!all.length || !quiet) error = String(e);
    } finally {
      loaded = true;
      if (refresh) refreshing = false;
    }
  }

  /** The three picks (none until jiten's data has come once). */
  async function loadPicks() {
    const got = await api.recsForYou(pickOffset).catch(() => null);
    // Paged past the end: start again from the best.
    if (got?.ready && got.picks.length < 2 && pickOffset > 0) {
      pickOffset = 0;
      return loadPicks();
    }
    forYou = got;
  }

  let recsTimer: ReturnType<typeof setTimeout> | undefined;

  /** Fetches jiten's and AniList's data when it's stale (or now, with `force`), and follows it. */
  async function startRecs(force = false) {
    recs = await api.recsStatus().catch(() => null);
    if (recs && (force || recs.stale) && !recs.job.running) {
      await api.recsRefresh(force).catch(() => {});
      recs = await api.recsStatus().catch(() => recs);
    }
    if (recs?.job.running) followRecs();
  }

  /** The grid and the picks fill in as jiten's decks and your anchors arrive, and again at the end. */
  function followRecs() {
    clearTimeout(recsTimer);
    recsTimer = setTimeout(async () => {
      const before = recs;
      recs = await api.recsStatus().catch(() => recs);
      if (!recs) return;
      const decksCame = recs.decksFetchedAt !== before?.decksFetchedAt;
      const anchorsDone = before?.job.step === "anchors" && recs.job.step !== "anchors";
      if (decksCame || anchorsDone || !recs.job.running) {
        await load();
        await loadPicks();
      }
      if (recs.job.running) followRecs();
    }, 1500);
  }

  function refreshAll() {
    void load(true);
    void startRecs(true);
  }

  function morePicks() {
    pickOffset += 3;
    whyOpen = null;
    void loadPicks();
  }

  async function dismiss(p: RecPick) {
    const s = byName.get(p.series);
    await api.recsEvent(p.series, "dismissed").catch(() => {});
    notice = t.s.dismissed(s ? titleOf(s) : p.series);
    if (s) s.forYou = null;
    await loadPicks();
  }

  function openExternal(url: string) {
    openUrl(url).catch((e) => (seriesError = String(e)));
  }

  const open = (s: MoeSeries) => goto(`/mokuro?series=${encodeURIComponent(s.name)}`);

  onMount(() => {
    setDocumentTitle("");
    load().then(() => {
      void loadPicks();
      void startRecs();
    });
    api.moeJobs().then((j) => {
      jobs = j;
      poll();
    });
    return () => {
      clearTimeout(timer);
      clearTimeout(recsTimer);
    };
  });
</script>

{#snippet coverOf(path: string | null, alt: string)}
  {#if path}
    <img src={moeCover(path)} {alt} loading="lazy" />
  {:else}
    <span class="nocover"><Icon name="books" size={28} stroke="#7a90a4" /></span>
  {/if}
{/snippet}

{#snippet stats(s: MoeSeries)}
  {#if s.band}<span class="stat"><span class="dotb {s.band}"></span>{t.s.bands[s.band]}</span>{/if}
  {#if s.jiten?.coverage != null}<span class="stat">{t.s.known(Math.round(s.jiten.coverage))}</span>{/if}
  {#if s.jiten?.newWordsPerPage != null}<span class="stat">{t.s.newWords(Math.round(s.jiten.newWordsPerPage))}</span>{/if}
  {#if score(s)}<span class="stat">★ {score(s)}</span>{/if}
  {#if s.anilist}<span class="stat">{t.s.members(s.anilist.members)}</span>{/if}
{/snippet}

{#snippet knownLine(s: MoeSeries)}
  {#if s.jiten?.coverage != null}
    <span class="known" title={s.band ? t.s.bands[s.band] : ""}>
      <span class="known-label">{#if s.band}<span class="dotb {s.band}"></span>{/if}{t.s.known(Math.round(s.jiten.coverage))}</span>
      <span class="meter"><i style:width="{meter(s.jiten.coverage)}%"></i></span>
    </span>
  {:else if s.jiten?.difficulty != null}
    <span class="known" title={s.band ? t.s.bands[s.band] : ""}>
      <span class="known-label">{#if s.band}<span class="dotb {s.band}"></span>{/if}{t.s.difficultyOf(s.jiten.difficulty.toFixed(1))}</span>
    </span>
  {/if}
{/snippet}

{#snippet reason(p: RecPick)}
  {#if p.slot === "different"}
    {t.s.outside}{p.tags.join(" · ")}
  {:else if p.because}
    {@const b = p.because}
    {@const verb = t.s.verbs[verbOf(b.mediaType)]}
    {#if b.source === "jitenList"}
      {t.s.onList}<b lang="ja">{b.title}</b>
    {:else}
      {t.s.reasonBefore(verb)}<b lang="ja">{b.title}</b>{#if b.hours}&nbsp;({t.s.hours(b.hours)}){/if}{t.s.reasonAfter(verb)}
    {/if}
    {#if p.tags.length}<span class="reason-tags"> · {p.tags.join(" · ")}</span>{/if}
  {/if}
{/snippet}

{#snippet pips(d: number)}
  <span class="pips" aria-hidden="true">{#each [1, 2, 3, 4, 5] as k (k)}<i class:on={k <= Math.round(d)}></i>{/each}</span>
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
            <p class="meta">
              {line(
                t.s.volumes(info.volume_count),
                t.s.chars(info.total_chars),
                t.s.perPage(density(info)),
                !!score(info) && `★ ${score(info)}`,
                !!info.anilist && t.s.members(info.anilist.members),
              )}
            </p>
            {#if info.community?.genres?.length}
              <div class="tags">{#each info.community.genres as g (g)}<span class="chip">{g}</span>{/each}</div>
            {/if}
          {/if}
          {#if editions.length > 1}
            <div class="chips" role="group" aria-label={t.s.editionsLabel}>
              {#each editions as e (e)}
                <button type="button" class="gel toggle small" aria-pressed={e === seriesName} onclick={() => goto(`/mokuro?series=${encodeURIComponent(e)}`)}>{e}</button>
              {/each}
            </div>
          {/if}
          {#if current && current.volumes.length > 1}
            <button type="button" class="gel green add-all" onclick={addAll}><Icon name="download" size={16} />{t.s.addAll}</button>
          {/if}
        </div>
      </div>
    </section>

    {#if info?.jiten}
      {@const j = info.jiten}
      <section class="panel difficulty" aria-labelledby="difficulty-title">
        <h2 id="difficulty-title">{t.s.difficulty}</h2>
        <dl class="kv">
          {#if j.difficulty != null}<dt>{t.s.jitenDifficulty}</dt><dd>{@render pips(j.difficulty)} {j.difficulty.toFixed(2)} / 5</dd>{/if}
          {#if model}<dt>{t.s.yourTarget}</dt><dd>{model.target.toFixed(2)}</dd>{/if}
          {#if info.band}<dt>{t.s.yourBand}</dt><dd><span class="dotb {info.band}"></span>{t.s.bands[info.band]}</dd>{/if}
          {#if j.coverage != null}<dt>{t.s.wordsKnown}</dt><dd>{j.coverage.toFixed(1)}%</dd>{/if}
          {#if j.newWordsPerPage != null}<dt>{t.s.newWordsPage}</dt><dd>≈{Math.round(j.newWordsPerPage)}</dd>{/if}
          <dt>{t.s.learnerRank}</dt><dd>{t.s.learnerRankValue(j.learnerRank, j.inLists)}</dd>
          {#if info.anilist}<dt>{t.s.anilistMembers}</dt><dd>{count(info.anilist.members)}</dd>{/if}
        </dl>
        <button type="button" class="gel small" onclick={() => openExternal(`https://jiten.moe/decks/media/${j.deckId}/detail`)}>
          <Icon name="link" size={14} />{t.s.openJiten}
        </button>
      </section>
    {:else if info && info.jiten === null}
      <section class="panel quiet not-on-jiten">
        <span>{t.s.notOnJiten}</span>
        <button type="button" class="gel small" onclick={() => openExternal("https://jiten.moe/requests")}><Icon name="link" size={14} />{t.s.requestJiten}</button>
      </section>
    {/if}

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
    {#if forYou?.ready && forYou.picks.length}
      <section class="panel foryou" aria-labelledby="fy-title">
        <div class="fy-head">
          <h2 id="fy-title">{t.s.forYou}</h2>
          {#if forYou.target != null}<span class="why">{t.s.forYouSub(forYou.target.toFixed(2))}</span>{/if}
          <span class="spacer"></span>
          <button type="button" class="gel toggle small" onclick={morePicks}>{t.s.morePicks}</button>
        </div>
        <div class="picks">
          {#each forYou.picks as p (p.series)}
            {@const s = byName.get(p.series)}
            {#if s}
              <article class="pick">
                <button type="button" class="cover pick-cover" class:stack={s.volume_count > 1} aria-label={titleOf(s)} onclick={() => open(s)}>
                  {@render coverOf(s.cover, "")}
                </button>
                <div class="pick-body">
                  <span class="slot" class:different={p.slot === "different"}>{t.s.slots[p.slot]}</span>
                  <b class="pick-title" lang="ja">{titleOf(s)}</b>
                  {#if subtitleOf(s)}<small class="en">{subtitleOf(s)}</small>{/if}
                  <p class="reason">{@render reason(p)}</p>
                  <div class="stats">{@render stats(s)}</div>
                  {#if whyOpen === p.series}
                    <div class="parts">
                      {#each PARTS as k (k)}
                        {@const v = p.parts[k] * (forYou.weights?.[k] ?? 0)}
                        <span>{t.s.parts[k]}</span>
                        <span class="track"><i style:width="{Math.min(100, (v / 0.7) * 100)}%"></i></span>
                        <span class="v">{v.toFixed(2)}</span>
                      {/each}
                    </div>
                  {/if}
                  <div class="acts">
                    <button type="button" class="gel green small" onclick={() => open(s)}><Icon name="play" size={14} />{t.s.open}</button>
                    <button type="button" class="gel toggle small" aria-pressed={whyOpen === p.series} onclick={() => (whyOpen = whyOpen === p.series ? null : p.series)}>
                      {t.s.why}
                    </button>
                  </div>
                </div>
                <button type="button" class="icon-btn dismiss" aria-label="{t.s.notForMe}: {titleOf(s)}" title={t.s.notForMe} onclick={() => dismiss(p)}>
                  <Icon name="x" size={16} />
                </button>
              </article>
            {/if}
          {/each}
        </div>
        {#if notice}<p class="notice" role="status">{notice}</p>{/if}
      </section>
    {:else if recs?.job.running && !recs.decksFetchedAt}
      <section class="panel quiet fetching" role="status">
        {t.s.fetching}: {t.s.fetchStep[recs.job.step] ?? ""}{#if recs.job.total}&nbsp;· {count(recs.job.done)} / {count(recs.job.total)}{/if}
      </section>
    {:else if recs?.job.error && !recs.decksFetchedAt}
      <section class="panel error" role="alert">{t.s.fetchFailed(recs.job.error)}</section>
    {/if}

    <section class="panel toolbar">
      <div class="row1">
        <h1>{t.s.title}</h1>
        <span class="count">{loaded && !error ? t.s.series(filtered.length) : ""}</span>
        <span class="spacer"></span>
        <div class="controls">
          <div class="seg" role="group" aria-label={t.s.sort}>
            {#each SORTS as s (s)}
              <button type="button" class="gel toggle" aria-pressed={sort === s} onclick={() => (sort = s)}>{t.s.sorts[s]}</button>
            {/each}
          </div>
          <button
            type="button"
            class="gel toggle small filters"
            aria-pressed={filtersOpen}
            aria-expanded={filtersOpen}
            aria-controls="catalog-filters"
            onclick={() => (filtersOpen = !filtersOpen)}
          >
            <Icon name="sliders" size={15} />{activeFilters ? t.s.filtersOn(activeFilters) : t.s.filters}
          </button>
          <button type="button" class="icon-btn" class:spin={refreshing || recs?.job.running} aria-label={t.s.refresh} title={t.s.refresh} disabled={refreshing} onclick={refreshAll}>
            <Icon name="sync" size={18} />
          </button>
        </div>
      </div>
      <p class="sub">
        {t.s.source}{#if recs?.job.running && recs.decksFetchedAt}&nbsp;· {t.s.fetching}: {t.s.fetchStep[recs.job.step] ?? ""}{/if}
        {#if recs && !recs.hasKey}<br /><a href="/settings#s-jiten">{t.s.noKey}</a>{/if}
      </p>
      {#if filtersOpen}
        <div class="filter-rows" id="catalog-filters">
          <div class="chips" role="group" aria-label={t.s.difficultyFilter}>
            <button type="button" class="gel toggle small" aria-pressed={band === null} onclick={() => (band = null)}>{t.s.anyDifficulty}</button>
            {#each BANDS as b (b)}
              <button type="button" class="gel toggle small" aria-pressed={band === b} onclick={() => (band = band === b ? null : b)}>
                <span class="dotb {b}"></span>{t.s.bands[b]} <small>{count(bandCounts[b])}</small>
              </button>
            {/each}
          </div>
          {#if genres.length}
            <div class="chips" role="group" aria-label={t.s.genresLabel}>
              <button type="button" class="gel toggle small" aria-pressed={genre === null} onclick={() => (genre = null)}>{t.s.allGenres}</button>
              {#each genres as g (g)}
                <button type="button" class="gel toggle small" aria-pressed={genre === g} onclick={() => (genre = genre === g ? null : g)}>{g}</button>
              {/each}
            </div>
          {/if}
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
            <small>
              {line(
                t.s.volumes(s.volume_count),
                (s.editions?.length ?? 0) > 1 && t.s.editions(s.editions?.length ?? 0),
                !!score(s) && `★ ${score(s)}`,
                !!s.anilist && t.s.members(s.anilist.members),
              )}
            </small>
            {@render knownLine(s)}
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
  /* Sorts, filters and refresh wrap below the title together, never one by one. */
  .controls {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 10px;
    margin-left: auto;
  }
  .sub {
    margin: 0;
    color: var(--ink-soft);
  }
  .sub a {
    color: var(--accent);
    font-weight: 600;
  }
  .filter-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips small {
    font-weight: 600;
    opacity: 0.75;
  }
  .filters {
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
  .series .en,
  .pick .en {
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

  /* For you */
  .foryou {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .fy-head {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex-wrap: wrap;
  }
  .fy-head h2 {
    margin: 0;
    font-size: 19px;
  }
  .why {
    color: var(--ink-soft);
    font-size: 13px;
  }
  .picks {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
    gap: 12px;
  }
  .pick {
    position: relative;
    display: grid;
    grid-template-columns: 84px minmax(0, 1fr);
    gap: 12px;
    padding: 12px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.72);
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 6px 16px rgba(3, 58, 104, 0.12);
  }
  .pick-cover {
    align-self: start;
    padding: 0;
    border: 0;
    cursor: pointer;
  }
  .pick-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  /* Room for the ✕ in the corner. */
  .slot,
  .pick-title {
    padding-right: 26px;
  }
  .slot {
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: #2a7cb5;
  }
  .slot.different {
    color: #7a5aa8;
  }
  .pick-title {
    font-family: var(--serif-ja);
    font-size: 16px;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .pick .en {
    color: var(--ink-soft);
    font-size: 12px;
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }
  .reason {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.45;
    color: #1f4f74;
  }
  .reason :global(b) {
    font-family: var(--serif-ja);
  }
  .reason-tags {
    color: var(--ink-soft);
  }
  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 6px;
  }
  .stat {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 600;
    white-space: nowrap;
    background: rgba(230, 242, 250, 0.95);
    border: 1px solid #cfe2ef;
    color: #284d6b;
  }
  .parts {
    display: grid;
    grid-template-columns: auto minmax(40px, 1fr) 34px;
    gap: 4px 8px;
    align-items: center;
    margin-top: 4px;
    font-size: 12px;
  }
  .parts .track {
    height: 8px;
    border-radius: 5px;
    background: #dde9f2;
    overflow: hidden;
  }
  .parts .track i {
    display: block;
    height: 100%;
    border-radius: 5px;
    background: linear-gradient(90deg, #7fd3fa, #0a84d6);
  }
  .parts .v {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--ink-soft);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }
  .dismiss {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 34px;
    height: 34px;
  }
  .notice {
    margin: 0;
    font-size: 13px;
    color: var(--ink-soft);
  }
  .fetching {
    font-size: 13.5px;
  }

  /* Difficulty for you: a band dot, the known bar, jiten's pips. */
  .dotb {
    display: inline-block;
    flex: none;
    width: 9px;
    height: 9px;
    border-radius: 50%;
  }
  .dotb.easy {
    background: radial-gradient(circle at 35% 30%, #ffffff, #4cc24a 45%, #1f7d1d);
  }
  .dotb.stretch {
    background: radial-gradient(circle at 35% 30%, #ffffff, #f0b43c 45%, #b06f00);
  }
  .dotb.hard {
    background: radial-gradient(circle at 35% 30%, #ffffff, #f08a6a 45%, #b5381c);
  }
  .dotb.none {
    background: radial-gradient(circle at 35% 30%, #ffffff, #b8c6d2 45%, #7d8f9f);
  }
  .known {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 6px;
    align-items: center;
    margin-top: 2px;
    font-size: 11.5px;
    font-weight: 600;
    color: #284d6b;
  }
  .known-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
  .meter {
    height: 6px;
    border-radius: 4px;
    background: #dde9f2;
    overflow: hidden;
  }
  .meter i {
    display: block;
    height: 100%;
    border-radius: 4px;
    background: linear-gradient(90deg, #8fd650, #4f9d22);
  }
  .difficulty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .difficulty h2 {
    margin: 0;
    font-size: 17px;
  }
  .kv {
    display: grid;
    grid-template-columns: auto auto;
    gap: 6px 20px;
    margin: 0;
    font-size: 14px;
  }
  .kv dt {
    color: var(--ink-soft);
  }
  .kv dd {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .pips {
    display: inline-flex;
    gap: 3px;
  }
  .pips i {
    width: 16px;
    height: 7px;
    border-radius: 3px;
    background: #dde9f2;
  }
  .pips i.on {
    background: linear-gradient(180deg, #f7c06a, #d68a10);
  }
  .not-on-jiten {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px;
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

  /* Teatime: custard cards, oat chips and knitted bars. */
  :global(:root[data-theme="teatime"]) {
    .series,
    .pick {
      background: var(--tt-paper);
      border: 2px solid var(--tt-biscuit);
      box-shadow: 0 3px 0 var(--tt-biscuit-deep), 0 10px 18px rgba(60, 30, 8, 0.16);
    }
    .series:hover,
    .series:focus-visible {
      border-color: var(--tt-moss);
      box-shadow: 0 3px 0 var(--tt-moss-deep), 0 12px 20px rgba(60, 30, 8, 0.2);
    }
    .cover {
      background: var(--tt-oat);
    }
    .slot {
      color: var(--tt-moss-ink);
    }
    .slot.different {
      color: var(--tt-jam);
    }
    .reason,
    .known,
    .meta,
    .state {
      color: var(--tt-milky);
    }
    .stat {
      background: var(--tt-oat);
      border: 1.5px solid #d6b77b;
      color: var(--tt-label);
      font-weight: 800;
    }
    .meter,
    .parts .track,
    .pips i {
      background: var(--tt-dimple);
    }
    .meter i {
      background: var(--tt-scarf);
    }
    .parts .track i {
      background: var(--tt-rib);
    }
    .pips i.on {
      background: var(--tt-mustard);
    }
    .error {
      color: var(--tt-jam-deep);
    }
  }
</style>

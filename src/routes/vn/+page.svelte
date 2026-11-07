<script lang="ts">
  import { onMount, tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page as route } from "$app/state";
  import { api, bookUrl, localUrl, type Book, type ExplainRequest, type OpenedBook } from "$lib/api";
  import ExplainCard, { type ExplainState } from "$lib/reader/ExplainCard.svelte";
  import { RECAP_CHARS, recapDue, recapRequest, withEarlierChapters } from "$lib/reader/recap";
  import { syncConfigured } from "$lib/status.svelte";
  import { primaryLanguage } from "$lib/books";
  import { loadChapter } from "$lib/chapter";
  import { strings, i18n } from "$lib/i18n.svelte";
  import { loadSettings, settings, setSetting } from "$lib/settings.svelte";
  import { countChars, countWords } from "$lib/text";
  import { TextIndex } from "$lib/textindex";
  import { setDocumentTitle } from "$lib/ui.svelte";
  import { bookProgress, chapterTitle } from "$lib/reader/book";
  import { splitSentences, sentenceFragment, type Sentence } from "$lib/vn/sentences";
  import { Music, hash } from "$lib/music.svelte";
  import Icon from "$lib/Icon.svelte";

  const t = strings({
    en: {
      library: "Library",
      exit: "Exit VN mode",
      background: "Background",
      bgBook: "Pictures from the book",
      bgFolder: "A folder of my photos",
      bgPerBook: "One photo per book",
      nextPicture: "Next picture",
      music: "Music",
      noMusic: "No music",
      noMusicSub: "Choose a music folder in Settings",
      musicSub: "Loops while you read this book",
      prevTrack: "Previous track",
      nextTrack: "Next track",
      play: "Play",
      pause: "Pause",
      volume: "Volume",
      backlog: "Backlog",
      backlogEmpty: "Nothing read yet in this session.",
      story: "Story text",
      sentenceOf: (n: number, of: number) => `Sentence ${n} of ${of}`,
      prev: "Previous sentence",
      next: "Next sentence",
      auto: "Auto",
      furigana: "Furigana",
      explain: "Explain",
      explainOff: "Explanations are off in Settings",
      hide: "Hide UI",
      show: "Show UI",
      counts: "Counts toward Insights",
      claudeLine: "Claude · this line",
      viaClaude: "via Claude Code",
      close: "Close explanation",
      sceneSoFar: "Scene so far:",
      retry: "Try again",
      attach: "Attach scene to card",
      attachHelp: "Adds this background to the card you last added to Anki",
      attached: "Picture added to your last card",
      loading: "Loading…",
      theEnd: "The end",
    },
    ja: {
      library: "ライブラリ",
      exit: "VNモードを終了",
      background: "背景",
      bgBook: "本の挿絵",
      bgFolder: "写真フォルダー",
      bgPerBook: "本ごとに1枚",
      nextPicture: "次の画像",
      music: "音楽",
      noMusic: "音楽なし",
      noMusicSub: "設定で音楽フォルダーを選んでください",
      musicSub: "この本を読む間ループ再生",
      prevTrack: "前の曲",
      nextTrack: "次の曲",
      play: "再生",
      pause: "一時停止",
      volume: "音量",
      backlog: "バックログ",
      backlogEmpty: "このセッションではまだ何も読んでいません。",
      story: "本文",
      sentenceOf: (n: number, of: number) => `${of}文中 ${n}文目`,
      prev: "前の文",
      next: "次の文",
      auto: "オート",
      furigana: "ふりがな",
      explain: "解説",
      explainOff: "解説は設定でオフになっています",
      hide: "UIを隠す",
      show: "UIを表示",
      counts: "読書記録に含めます",
      claudeLine: "Claude · この行",
      viaClaude: "Claude Code経由",
      close: "解説を閉じる",
      sceneSoFar: "ここまでのあらすじ:",
      retry: "もう一度",
      attach: "場面をカードに追加",
      attachHelp: "最後にAnkiに追加したカードにこの背景を追加します",
      attached: "最後のカードに画像を追加しました",
      loading: "読み込み中…",
      theEnd: "おわり",
    },
  });

  let opened = $state<OpenedBook | null>(null);
  let chapter = $state(0);
  let sentences = $state<Sentence[]>([]);
  let idx = $state(0);
  let chapterTotal = $state(0);
  let index: TextIndex | null = null;
  let loading = $state(true);
  let error = $state("");
  let ended = $state(false);

  let auto = $state(false);
  let backlogOpen = $state(false);
  let uiHidden = $state(false);
  let bgMenu = $state(false);
  let toast = $state("");
  /** Lines read this session, for the backlog. */
  let backlog = $state<string[]>([]);

  let chapterDom = $state<HTMLDivElement>();
  let line = $state<HTMLSpanElement>();

  // Backgrounds: photos rotate every N lines; the book's own pictures follow the story.
  let pictures = $state<string[]>([]);
  let storyPictures = $state<{ url: string; chapter: number }[]>([]);
  let shift = $state(0);
  const music = new Music();

  type Card = { phase: "loading" } | { phase: "error"; error: string } | { phase: "done"; points: { term: string; text: string }[]; scene: string; raw: string };
  let explainOpen = $state(false);
  let card = $state<Card | null>(null);
  const cache = new Map<string, Card>();

  let autoTimer: ReturnType<typeof setTimeout> | undefined;
  let shownAt = Date.now();
  let pending = { text: "", chars: 0, words: 0, since: 0, first: 0 };
  let disposed = false;

  const lang = $derived(opened?.book.language || "ja");
  const current = $derived(sentences[idx] ?? null);
  const where = $derived(opened ? (chapterTitle(opened.toc, chapter) ?? "") : "");
  const progress = $derived(
    opened && current && chapterTotal ? bookProgress(opened.spineSizes, chapter, current.end / chapterTotal) : 0,
  );
  const perScene = $derived(Math.max(1, settings["vn.linesPerScene"]));
  const picture = $derived.by(() => {
    if (storyPictures.length) {
      // The latest picture the story has reached, so nothing ahead is spoiled.
      const reached = storyPictures.filter((p) => p.chapter <= chapter);
      const list = reached.length ? reached : storyPictures.slice(0, 1);
      return list[Math.max(0, list.length - 1 - (shift % list.length))].url;
    }
    if (!pictures.length) return null;
    const n = settings["vn.background"] === "perbook" ? shift : Math.floor(idx / perScene) + chapter * 7 + shift;
    return pictures[n % pictures.length];
  });
  const explainAllowed = $derived(settings["claude.line"] || settings["claude.scene"]);

  /** Background pictures from the source chosen in Settings, falling back to the book's own, then its cover. */
  async function loadPictures() {
    if (!opened) return;
    const b = opened.book;
    const story = (await api.bookImages(b.id).catch(() => [])).map((p) => ({ url: bookUrl(b.id, p.path), chapter: p.chapter }));
    const cover = b.cover ? [bookUrl(b.id, b.cover)] : [];
    const folder = settings["vn.photoFolder"];
    const fromFolder = folder ? (await api.listFolder(folder, "image").catch(() => [] as string[])).map(localUrl) : [];
    storyPictures = [];
    switch (settings["vn.background"]) {
      case "folder":
        pictures = fromFolder.length ? fromFolder : cover;
        if (!fromFolder.length) storyPictures = story;
        break;
      case "perbook":
        pictures = fromFolder.length ? [fromFolder[hash(b.id) % fromFolder.length]] : cover;
        break;
      default:
        storyPictures = story;
        pictures = story.length ? [] : fromFolder.length ? fromFolder : cover;
    }
  }

  async function openChapter(n: number, at: "start" | "end" | number) {
    if (!opened || !chapterDom) return false;
    loading = true;
    try {
      const { fragment } = await loadChapter(opened.book.id, opened.spine[n]);
      if (disposed) return false;
      chapterDom.replaceChildren(fragment);
      index = new TextIndex(chapterDom);
      chapter = n;
      chapterTotal = index.total;
      sentences = splitSentences(index);
      if (at === "start") idx = 0;
      else if (at === "end") idx = Math.max(0, sentences.length - 1);
      else {
        const found = sentences.findIndex((s) => s.end > at);
        idx = found < 0 ? Math.max(0, sentences.length - 1) : found;
      }
      return sentences.length > 0;
    } catch (e) {
      error = String(e);
      return false;
    } finally {
      loading = false;
    }
  }

  /**
   * Opens the nearest chapter with text, from `from` stepping by `step`
   * (picture-only spine items, such as the cover, have none). When there's
   * none, the chapter that was showing comes back, at the same sentence.
   */
  async function openNearest(from: number, step: 1 | -1, at: "start" | "end"): Promise<boolean> {
    if (!opened) return false;
    const back = { chapter, char: current?.start ?? 0 };
    for (let n = from; n >= 0 && n < opened.spine.length; n += step) {
      if (await openChapter(n, at)) return true;
      if (disposed) return false;
    }
    await openChapter(back.chapter, back.char);
    return false;
  }

  function markFinished() {
    if (!opened || opened.book.finishedAt) return;
    opened.book.finishedAt = Date.now();
    api.setFinished(opened.book.id, true).catch(() => {});
  }

  /** Shows the current sentence and records the move. */
  async function render() {
    await tick();
    if (!line || !index || !current) return;
    line.replaceChildren(sentenceFragment(index, current));
    line.classList.remove("enter");
    void line.offsetWidth;
    line.classList.add("enter");
    shownAt = Date.now();
    savePosition();
    scheduleAuto();
    if (explainOpen) explainCurrent();
    if (opened && chapter === opened.spine.length - 1 && idx === sentences.length - 1) markFinished();
  }

  function savePosition() {
    if (!opened || !current) return;
    api
      .savePosition(opened.book.id, {
        chapter,
        chapterChar: current.start,
        beforeChar: false,
        chapterProgress: chapterTotal ? current.start / chapterTotal : 0,
        progress,
      })
      .catch(() => {});
  }

  /** Sentences read are logged a handful at a time (as one "page"), for Insights and Tidepool. */
  function noteRead(text: string) {
    const now = Date.now();
    if (!pending.since) {
      pending.since = shownAt;
      pending.first = idx;
    }
    pending.text += text;
    pending.chars += countChars(text);
    pending.words += countWords(text);
    if (pending.text.length > 240 || now - pending.since > 120_000) flushLog(now);
  }

  function flushLog(endedAt = Date.now()) {
    if (!opened || !pending.since || !settings["vn.countInInsights"]) {
      pending = { text: "", chars: 0, words: 0, since: 0, first: 0 };
      return;
    }
    const p = pending;
    pending = { text: "", chars: 0, words: 0, since: 0, first: 0 };
    api
      .logPage({
        bookId: opened.book.id,
        chapter,
        page: p.first,
        pagesInChapter: sentences.length,
        chars: p.chars,
        words: p.words,
        mode: "vn",
        text: p.text,
        startedAt: p.since,
        endedAt,
      })
      .catch(() => {});
  }

  async function next() {
    if (!opened || loading || !current || !index) return;
    const text = index.slice(current.start, current.end);
    if (Date.now() - shownAt > 800) {
      noteRead(text);
      backlog = [...backlog.slice(-199), text.trim()];
    }
    if (idx < sentences.length - 1) {
      idx += 1;
    } else {
      flushLog();
      if (!(await openNearest(chapter + 1, 1, "start"))) {
        // The end of the book (perhaps after a last page with only a picture).
        ended = true;
        auto = false;
        markFinished();
        return;
      }
    }
    render();
  }

  async function prev() {
    if (!opened || loading) return;
    if (ended) {
      // Back from "The end" shows the last sentence again (its line was replaced).
      ended = false;
      render();
      return;
    }
    if (idx > 0) idx -= 1;
    else {
      flushLog();
      // At the book's first sentence this stays put.
      await openNearest(chapter - 1, -1, "end");
    }
    render();
  }

  function scheduleAuto() {
    clearTimeout(autoTimer);
    if (!auto || !current || !index) return;
    const chars = countChars(index.slice(current.start, current.end));
    const delay = Math.max(1500, (chars / Math.max(60, settings["vn.speed"])) * 60_000);
    autoTimer = setTimeout(() => next(), delay);
  }

  function toggleAuto() {
    auto = !auto;
    scheduleAuto();
  }

  // ---- Claude ----------------------------------------------------------------

  async function explainCurrent() {
    if (!opened || !index || !current) return;
    const key = `${chapter}:${idx}`;
    const cached = cache.get(key);
    if (cached && cached.phase === "done") {
      card = cached;
      return;
    }
    card = { phase: "loading" };
    try {
      const { text } = await api.explain({
        kind: "vn",
        line: index.slice(current.start, current.end).trim(),
        context: index.slice(0, current.end),
        title: opened.book.title,
        language: primaryLanguage(opened.book.language),
        answerIn: i18n.lang,
      });
      const json = text.slice(text.indexOf("{"), text.lastIndexOf("}") + 1);
      let result: Card;
      try {
        const parsed = JSON.parse(json) as { points?: { term: string; text: string }[]; scene?: string };
        result = { phase: "done", points: parsed.points ?? [], scene: parsed.scene ?? "", raw: "" };
      } catch {
        result = { phase: "done", points: [], scene: "", raw: text };
      }
      cache.set(key, result);
      if (key === `${chapter}:${idx}`) card = result;
    } catch (e) {
      if (key === `${chapter}:${idx}`) card = { phase: "error", error: String(e) };
    }
  }

  function toggleExplain() {
    explainOpen = !explainOpen;
    if (explainOpen) explainCurrent();
  }

  // ---- Previously on… (a recap after a while away; see recap.ts) --------------

  let recap = $state<ExplainState | null>(null);
  let recapSent: ExplainRequest | null = null;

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

  /** On opening: a recap of the text before the sentence on screen (which you may not have read). */
  async function maybeRecap(book: Book) {
    // VN mode doesn't offer Matcha's place, but reading there since still counts as not being away.
    const pulled = syncConfigured() && settings["sync.positions"] ? api.syncPull(book.id) : undefined;
    const away = await recapDue(book, pulled);
    if (away === null || disposed || !opened || !index || !current) return;
    const at = opened;
    const context = await withEarlierChapters(at, chapter, index.slice(Math.max(0, current.start - RECAP_CHARS), current.start));
    const request = recapRequest(at, context, away);
    if (request && !disposed && opened === at) runRecap(request);
  }

  // ---- Anki --------------------------------------------------------------------

  async function attachScene() {
    if (!picture || !opened) return;
    try {
      const blob = await (await fetch(picture)).blob();
      const bytes = new Uint8Array(await blob.arrayBuffer());
      let binary = "";
      for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
      const ext = blob.type.includes("png") ? "png" : blob.type.includes("webp") ? "webp" : "jpg";
      await api.ankiAttachPicture(btoa(binary), `gromit-${opened.book.id.slice(0, 8)}-${chapter}-${idx}.${ext}`);
      flash(t.s.attached);
    } catch (e) {
      flash(String(e));
    }
  }

  function flash(text: string) {
    toast = text;
    setTimeout(() => (toast = ""), 3500);
  }

  function exit() {
    goto(`/read?id=${encodeURIComponent(opened?.book.id ?? "")}`);
  }

  // ---- Input -------------------------------------------------------------------

  function typing(target: EventTarget | null) {
    const el = target as HTMLElement | null;
    return !!el && (el.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName));
  }

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || typing(e.target)) return;
    if (e.key === "Escape") {
      e.preventDefault();
      if (explainOpen) explainOpen = false;
      else if (recap) closeRecap();
      else if (bgMenu) bgMenu = false;
      else if (backlogOpen) backlogOpen = false;
      else if (uiHidden) uiHidden = false;
      return;
    }
    if ([" ", "Enter", "ArrowRight", "ArrowDown", "PageDown"].includes(e.key)) {
      e.preventDefault();
      (document.activeElement as HTMLElement | null)?.blur?.();
      next();
    } else if (["ArrowLeft", "ArrowUp", "PageUp", "Backspace"].includes(e.key)) {
      e.preventDefault();
      (document.activeElement as HTMLElement | null)?.blur?.();
      prev();
    }
  }

  /** A click on the scene or the text box (not on a control, not a text selection) moves on. */
  function onStageClick(e: MouseEvent) {
    if ((e.target as Element).closest("button, a, input, select, .card, .backlog, .menu")) return;
    if (!window.getSelection()?.isCollapsed) return;
    if (uiHidden) {
      uiHidden = false;
      return;
    }
    next();
  }

  onMount(() => {
    const id = route.url.searchParams.get("id");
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
        await tick();
        loadPictures();
        music.load(opened.book.id);
        const b = opened.book;
        let n = Math.min(Math.max(0, b.chapter), opened.spine.length - 1);
        let ok = await openChapter(n, b.chapterChar ?? 0);
        while (!ok && n < opened.spine.length - 1) ok = await openChapter(++n, "start");
        if (!ok) error = "This book has no text to show in VN mode.";
        else {
          render();
          // b is the book as it was before this opening, so lastOpenedAt is the time before.
          void maybeRecap(b);
        }
      } catch (e) {
        error = String(e);
        loading = false;
      }
    })();
    return () => {
      disposed = true;
      clearTimeout(autoTimer);
      music.dispose();
      flushLog();
      setDocumentTitle("");
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="vn" class:hidden-ui={uiHidden} onclick={onStageClick} role="presentation">
  <div class="bg" aria-hidden="true">
    {#key picture}
      {#if picture}<img class="photo" src={picture} alt="" />{:else}<div class="photo night"></div>{/if}
    {/key}
    <div class="vignette"></div>
    <svg class="grain" width="100%" height="100%"><filter id="grain"><feTurbulence type="fractalNoise" baseFrequency="0.85" numOctaves="2" /><feColorMatrix type="saturate" values="0" /></filter><rect width="100%" height="100%" filter="url(#grain)" /></svg>
  </div>

  <!-- The chapter, off screen: sentences are cloned out of it. -->
  <div class="chapter-source" bind:this={chapterDom} aria-hidden="true"></div>

  {#if !uiHidden}
    <div class="ui">
      <header>
        <a class="pill" href="/"><Icon name="chevron-left" size={18} />{t.s.library}</a>
        {#if opened}
          <span class="pill title"><span class="vnbadge">VN</span><b {lang}>{opened.book.title}</b>{#if opened.book.author}<small {lang}>{opened.book.author}</small>{/if}</span>
        {/if}
        <span class="spacer"></span>
        <div class="menu-wrap">
          <button type="button" class="pill" aria-expanded={bgMenu} onclick={() => (bgMenu = !bgMenu)}>
            <span class="swatch" style:background-image={picture ? `url("${picture}")` : undefined}></span>{t.s.background}
          </button>
          {#if bgMenu}
            <div class="menu" role="menu">
              {#each [["book", t.s.bgBook], ["folder", t.s.bgFolder], ["perbook", t.s.bgPerBook]] as [value, label] (value)}
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked={settings["vn.background"] === value}
                  onclick={() => setSetting("vn.background", value as "book" | "folder" | "perbook").then(loadPictures)}
                >{label}</button>
              {/each}
              <button type="button" role="menuitem" disabled={pictures.length < 2} onclick={() => (shift += 1)}>{t.s.nextPicture}</button>
            </div>
          {/if}
        </div>
        <button type="button" class="pill exit" onclick={exit}>{t.s.exit}</button>
      </header>

      <div class="music-row">
        <section class="music" aria-label={t.s.music}>
          <span class="art"><Icon name="cloud" size={28} stroke="#a9e2ff" /></span>
          <span class="mtext">
            <b>{music.tracks.length ? music.name : t.s.noMusic}</b>
            <small>
              {#if music.tracks.length}
                <span class="eq" class:playing={music.playing} aria-hidden="true"><i></i><i></i><i></i><i></i></span>{t.s.musicSub}
              {:else}{t.s.noMusicSub}{/if}
            </small>
          </span>
          {#if music.tracks.length}
            <span class="mctl">
              <button type="button" class="round" aria-label={t.s.prevTrack} title={t.s.prevTrack} onclick={() => music.setTrack(music.track - 1)}><Icon name="prev" size={16} /></button>
              <button type="button" class="playorb" aria-label={music.playing ? t.s.pause : t.s.play} title={music.playing ? t.s.pause : t.s.play} onclick={() => music.toggle()}>
                <Icon name={music.playing ? "pause" : "play"} size={18} fill={music.playing ? "none" : "currentColor"} />
              </button>
              <button type="button" class="round" aria-label={t.s.nextTrack} title={t.s.nextTrack} onclick={() => music.setTrack(music.track + 1)}><Icon name="next" size={16} /></button>
              <Icon name="volume" size={16} />
              <input type="range" min="0" max="100" aria-label={t.s.volume} bind:value={music.volume} />
            </span>
          {/if}
        </section>
      </div>

      {#if backlogOpen}
        <section class="backlog" aria-label={t.s.backlog}>
          <h2>{t.s.backlog}</h2>
          {#each backlog as text, i (i)}<p {lang}>{text}</p>{:else}<p class="empty">{t.s.backlogEmpty}</p>{/each}
        </section>
      {/if}

      <div class="spacer-v"></div>

      <div class="stage">
        {#if recap}
          <div class="recap">
            <ExplainCard state={recap} {lang} placement="inline" onretry={() => recapSent && runRecap(recapSent)} onclose={closeRecap} />
          </div>
        {/if}
        {#if explainOpen && card}
          <aside class="card" aria-labelledby="vn-explain">
            <header>
              <Icon name="sparkles" size={18} stroke="#5b3fc4" />
              <b id="vn-explain">{t.s.claudeLine}</b>
              <small>{t.s.viaClaude}</small>
              <button type="button" class="x" aria-label={t.s.close} onclick={() => (explainOpen = false)}><Icon name="x" size={16} /></button>
            </header>
            {#if card.phase === "loading"}
              <div class="shimmer" aria-label={t.s.loading}><i></i><i></i><i style="width: 60%"></i></div>
            {:else if card.phase === "error"}
              <p class="err">{card.error}</p>
              <button type="button" class="retry" onclick={() => explainCurrent()}>{t.s.retry}</button>
            {:else}
              {#if card.raw}<p class="raw">{card.raw}</p>{/if}
              {#if settings["claude.line"] && card.points.length}
                <ul>{#each card.points as p, i (i)}<li><strong {lang}>{p.term}</strong> {p.text}</li>{/each}</ul>
              {/if}
              {#if settings["claude.scene"] && card.scene}
                <p class="scene"><b>{t.s.sceneSoFar}</b> {card.scene}</p>
              {/if}
            {/if}
          </aside>
        {/if}

        <section class="box" aria-label={t.s.story}>
          <div class="meta">
            {#if opened}<b {lang}>{opened.book.title}</b>{#if where}<span {lang}>{where}</span>{/if}{/if}
            {#if sentences.length}<span>{t.s.sentenceOf(idx + 1, sentences.length)}</span>{/if}
            <span>{Math.round(progress * 100)}%</span>
          </div>
          {#if error}
            <p class="err">{error}</p>
          {:else if ended}
            <p class="line end">{t.s.theEnd}</p>
          {:else}
            <p class="line" class:nofuri={!settings["reader.furigana"]} {lang} aria-live="polite">
              <span bind:this={line}></span><span class="caret" aria-hidden="true">▼</span>
            </p>
          {/if}
          <div class="controls">
            <button type="button" class="gelround" aria-label={t.s.prev} title={t.s.prev} onclick={prev}><Icon name="chevron-left" size={20} /></button>
            <button type="button" class="tog" aria-pressed={auto} onclick={toggleAuto}>{t.s.auto}</button>
            <button type="button" class="tog" aria-pressed={backlogOpen} onclick={() => (backlogOpen = !backlogOpen)}>{t.s.backlog}</button>
            <button type="button" class="tog" aria-pressed={settings["reader.furigana"]} onclick={() => setSetting("reader.furigana", !settings["reader.furigana"])}>{t.s.furigana}</button>
            <button type="button" class="tog" aria-pressed={explainOpen} disabled={!explainAllowed} title={explainAllowed ? t.s.explain : t.s.explainOff} onclick={toggleExplain}><Icon name="sparkles" size={15} />{t.s.explain}</button>
            <button type="button" class="tog" disabled={!picture} title={t.s.attachHelp} onclick={attachScene}><Icon name="image" size={15} />{t.s.attach}</button>
            <button type="button" class="pill small" onclick={() => (uiHidden = true)}>{t.s.hide}</button>
            {#if settings["vn.countInInsights"]}<span class="counts">{t.s.counts}</span>{/if}
            <button type="button" class="nextorb" aria-label={t.s.next} title={t.s.next} onclick={next}><Icon name="chevron" size={26} /></button>
          </div>
          <span class="bar" style:width="{sentences.length ? ((idx + 1) / sentences.length) * 100 : 0}%"></span>
        </section>
      </div>
      {#if toast}<div class="toast" role="status">{toast}</div>{/if}
    </div>
  {:else}
    <button type="button" class="pill show" onclick={() => (uiHidden = false)}>{t.s.show}</button>
  {/if}
</div>

<style>
  .vn {
    position: absolute;
    inset: 0;
    z-index: 5;
    overflow: hidden;
    background: #121a33;
    color: #ffffff;
  }
  .bg,
  .photo,
  .vignette,
  .grain {
    position: absolute;
    inset: 0;
  }
  .photo {
    width: 100%;
    height: 100%;
    object-fit: cover;
    animation: fade 0.6s ease;
  }
  .photo.night {
    background: radial-gradient(ellipse at 70% 20%, rgba(120, 160, 255, 0.35), transparent 55%), linear-gradient(180deg, #1b2a55 0%, #121a33 60%, #0b1022 100%);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .vignette {
    background: radial-gradient(ellipse 78% 78% at 50% 45%, transparent 55%, rgba(0, 0, 0, 0.6) 100%);
  }
  .grain {
    opacity: 0.07;
    pointer-events: none;
  }
  .chapter-source {
    position: absolute;
    left: -10000px;
    top: 0;
    width: 600px;
    visibility: hidden;
  }
  .ui {
    position: relative;
    z-index: 2;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 18px 20px 12px;
  }
  .spacer {
    flex: 1;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 16px;
    border-radius: 999px;
    color: #ffffff;
    text-decoration: none;
    font-weight: 600;
    font-size: 13.5px;
    cursor: pointer;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.24) 0%, rgba(255, 255, 255, 0.08) 50%, rgba(255, 255, 255, 0.02) 51%, rgba(255, 255, 255, 0.1) 100%), rgba(8, 22, 44, 0.5);
    border: 1px solid rgba(190, 230, 255, 0.45);
    backdrop-filter: blur(14px);
  }
  .pill:hover {
    filter: brightness(1.15);
  }
  .pill.small {
    height: 36px;
    padding: 0 14px;
  }
  .title b {
    font-family: var(--serif-ja);
    font-size: 15px;
  }
  .title small {
    font-size: 12.5px;
    color: #c8dcf0;
  }
  .vnbadge {
    padding: 1px 6px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 800;
    color: #173d02;
    background: linear-gradient(180deg, #f6ffe6, #b9ea74);
    border: 1px solid #5ea52a;
  }
  .swatch {
    width: 44px;
    height: 30px;
    border-radius: 8px;
    background: linear-gradient(180deg, #1b2a55, #0b1022) center / cover;
    border: 1px solid rgba(190, 230, 255, 0.45);
  }
  .exit {
    background: linear-gradient(180deg, rgba(255, 170, 150, 0.45) 0%, rgba(210, 70, 40, 0.45) 50%, rgba(160, 40, 20, 0.55) 51%, rgba(200, 70, 45, 0.5) 100%);
  }
  .menu-wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    top: calc(100% + 8px);
    right: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    min-width: 230px;
    padding: 6px;
    border-radius: 16px;
    background: rgba(6, 18, 38, 0.86);
    border: 1px solid rgba(190, 230, 255, 0.45);
    backdrop-filter: blur(16px);
  }
  .menu button {
    padding: 10px 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: #ffffff;
    text-align: left;
    cursor: pointer;
  }
  .menu button[aria-checked="true"]::before {
    content: "✓ ";
  }
  .menu button:hover:not(:disabled) {
    background: rgba(127, 216, 255, 0.18);
  }
  .menu button:disabled {
    opacity: 0.5;
  }
  .music-row {
    display: flex;
    justify-content: flex-end;
    padding: 0 20px;
  }
  .music {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 12px;
    width: 380px;
    max-width: 100%;
    padding: 12px;
    border-radius: 20px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.14), transparent 40%), rgba(8, 22, 44, 0.55);
    border: 1px solid rgba(190, 230, 255, 0.35);
    backdrop-filter: blur(16px) saturate(1.3);
  }
  .art {
    width: 60px;
    height: 60px;
    display: grid;
    place-items: center;
    border-radius: 12px;
    background: linear-gradient(160deg, #3a5f8f, #0c1a33);
  }
  .mtext {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .mtext b {
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .mtext small {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #c8dcf0;
  }
  .eq {
    display: inline-flex;
    align-items: flex-end;
    gap: 2px;
    height: 14px;
  }
  .eq i {
    width: 3px;
    height: 14px;
    border-radius: 2px;
    background: linear-gradient(180deg, #bff0ff, #2aa3e6);
    transform: scaleY(0.35);
    transform-origin: bottom;
  }
  .eq.playing i {
    animation: eq 0.9s ease-in-out infinite;
  }
  .eq.playing i:nth-child(2) {
    animation-delay: -0.3s;
  }
  .eq.playing i:nth-child(3) {
    animation-delay: -0.6s;
  }
  .eq.playing i:nth-child(4) {
    animation-delay: -0.45s;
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
  .mctl {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-basis: 100%;
  }
  .mctl input {
    flex: 1;
  }
  .round {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: #ffffff;
    cursor: pointer;
  }
  .playorb {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1px solid rgba(200, 240, 255, 0.7);
    color: #ffffff;
    cursor: pointer;
    background: radial-gradient(circle at 50% 120%, #8ff0ff 0%, #1aa6e6 50%, #0a5fa3 100%);
  }
  .backlog {
    position: absolute;
    z-index: 4;
    left: 20px;
    top: 84px;
    width: min(440px, calc(100% - 40px));
    max-height: 360px;
    overflow-y: auto;
    padding: 14px 18px;
    border-radius: 20px;
    background: rgba(6, 18, 38, 0.78);
    border: 1px solid rgba(190, 230, 255, 0.35);
    backdrop-filter: blur(16px);
    animation: rise 0.35s ease;
  }
  .backlog h2 {
    margin: 0 0 6px;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #a9e2ff;
  }
  .backlog p {
    margin: 0;
    padding: 6px 0;
    font-family: var(--round);
    font-size: 16px;
    line-height: 1.7;
    border-bottom: 1px solid rgba(255, 255, 255, 0.12);
  }
  .backlog .empty {
    font-family: var(--ui);
    font-size: 13px;
    color: #c8dcf0;
  }
  .spacer-v {
    flex: 1;
  }
  .stage {
    position: relative;
    width: min(1180px, 100%);
    margin: 0 auto;
    padding: 0 20px 22px;
  }
  .box {
    position: relative;
    min-height: 220px;
    padding: 16px 28px 12px;
    border-radius: 22px;
    overflow: hidden;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.2) 0%, rgba(255, 255, 255, 0.05) 30%, transparent 31%), linear-gradient(180deg, rgba(10, 40, 76, 0.68), rgba(6, 24, 48, 0.78));
    border: 1px solid rgba(170, 225, 255, 0.6);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.55), 0 0 34px rgba(60, 170, 255, 0.28), 0 18px 40px rgba(0, 0, 0, 0.45);
    backdrop-filter: blur(10px);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    font-size: 12.5px;
    color: #bfe0f5;
  }
  .meta b {
    color: #a9e2ff;
  }
  .line {
    min-height: 116px;
    margin: 10px 0;
    font-family: var(--round);
    font-weight: 500;
    font-size: clamp(20px, 1.4vw + 8px, 28px);
    line-height: 2;
    letter-spacing: 0.04em;
    text-shadow: 0 1px 2px rgba(0, 0, 0, 0.6);
  }
  .line :global(.enter),
  .line > :global(span.enter) {
    animation: rise 0.35s ease;
  }
  .line :global(rt) {
    font-size: 0.5em;
  }
  .line.nofuri :global(rt) {
    display: none;
  }
  .line :global(p),
  .line :global(div) {
    display: inline;
    margin: 0;
  }
  .line.end {
    text-align: center;
    color: #a9e2ff;
  }
  .caret {
    display: inline-block;
    margin-left: 6px;
    font-size: 14px;
    color: #7fd8ff;
    animation: bob 1.1s ease-in-out infinite;
  }
  @keyframes bob {
    50% {
      transform: translateY(5px);
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .gelround {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: #ffffff;
    cursor: pointer;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.24) 0%, rgba(255, 255, 255, 0.08) 50%, rgba(255, 255, 255, 0.02) 51%, rgba(255, 255, 255, 0.1) 100%), rgba(8, 22, 44, 0.5);
    border: 1px solid rgba(190, 230, 255, 0.45);
  }
  .tog {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 14px;
    border-radius: 999px;
    color: #ffffff;
    font-weight: 600;
    font-size: 13px;
    cursor: pointer;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.24) 0%, rgba(255, 255, 255, 0.08) 50%, rgba(255, 255, 255, 0.02) 51%, rgba(255, 255, 255, 0.1) 100%), rgba(8, 22, 44, 0.5);
    border: 1px solid rgba(190, 230, 255, 0.45);
  }
  .tog[aria-pressed="true"] {
    background: linear-gradient(180deg, rgba(120, 205, 250, 0.55) 0%, rgba(30, 140, 215, 0.5) 50%, rgba(10, 95, 170, 0.62) 51%, rgba(30, 135, 205, 0.6) 100%);
    border-color: rgba(200, 240, 255, 0.85);
    box-shadow: 0 0 14px rgba(70, 190, 255, 0.55);
  }
  .tog:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .counts {
    margin-left: auto;
    font-size: 12px;
    color: #bfe0f5;
  }
  .nextorb {
    width: 60px;
    height: 60px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: #ffffff;
    cursor: pointer;
    border: 1px solid rgba(200, 240, 255, 0.8);
    background: radial-gradient(circle at 50% 120%, #8ff0ff 0%, #1aa6e6 50%, #0a5fa3 100%);
    box-shadow: 0 0 18px rgba(70, 190, 255, 0.6);
  }
  .counts + .nextorb,
  .pill.small + .nextorb {
    margin-left: auto;
  }
  .bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 3px;
    background: linear-gradient(90deg, #7fd8ff, #b9f27a);
    box-shadow: 0 0 8px rgba(127, 216, 255, 0.8);
  }
  /* "Previously on…", on the left: the explain card is on the right. */
  .recap {
    position: absolute;
    z-index: 6;
    left: 40px;
    bottom: calc(100% - 4px);
    width: min(430px, calc(100% - 60px));
    color: #1f1747;
  }
  .card {
    position: absolute;
    z-index: 5;
    right: 40px;
    bottom: calc(100% - 4px);
    width: min(430px, calc(100% - 60px));
    padding: 12px 16px 14px;
    border-radius: 16px;
    color: #1f1747;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.95), rgba(240, 236, 255, 0.92));
    box-shadow: 0 0 0 1px rgba(110, 80, 210, 0.35), 0 0 24px rgba(150, 120, 255, 0.35), 0 22px 48px rgba(0, 0, 0, 0.45);
    animation: rise 0.3s ease;
  }
  .card header {
    padding: 0 0 8px;
    gap: 8px;
  }
  .card header b {
    font-size: 13px;
    font-weight: 800;
    color: #3b2a8a;
  }
  .card header small {
    font-size: 11.5px;
    color: #4b4470;
  }
  .x {
    margin-left: auto;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: #4b4470;
    cursor: pointer;
  }
  .card ul {
    margin: 0 0 10px;
    padding-left: 18px;
    font-size: 13.5px;
    line-height: 1.5;
  }
  .card li + li {
    margin-top: 4px;
  }
  .scene {
    margin: 0;
    padding: 8px 10px;
    border-radius: 10px;
    font-size: 13px;
    background: rgba(236, 230, 255, 0.85);
    border: 1px solid #d6cbfa;
  }
  .raw {
    white-space: pre-wrap;
    font-size: 13.5px;
  }
  .shimmer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 4px 0 8px;
  }
  .shimmer i {
    height: 12px;
    border-radius: 6px;
    background: linear-gradient(90deg, #e3dcff 0%, #f6f3ff 50%, #e3dcff 100%);
    background-size: 200% 100%;
    animation: shimmer 1.2s linear infinite;
  }
  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }
  .err {
    margin: 8px 0;
    color: #ffb9a8;
  }
  .card .err {
    color: #9c2a14;
  }
  .retry {
    height: 34px;
    padding: 0 14px;
    border-radius: 999px;
    border: 1px solid #b9a8f0;
    background: #ffffff;
    cursor: pointer;
  }
  .show {
    position: absolute;
    z-index: 3;
    right: 20px;
    bottom: 20px;
  }
  .toast {
    position: absolute;
    z-index: 7;
    left: 50%;
    top: 84px;
    transform: translateX(-50%);
    padding: 10px 16px;
    border-radius: 999px;
    background: rgba(6, 18, 38, 0.86);
    border: 1px solid rgba(190, 230, 255, 0.45);
  }
  .vn :global(:focus-visible) {
    outline: 3px solid #7fd8ff;
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .vn :global(*) {
      animation: none !important;
    }
  }
</style>

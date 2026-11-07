<script lang="ts">
  import { onMount } from "svelte";
  import { api, bookUrl, type Book, type ReadingStats } from "$lib/api";
  import { primaryLanguage } from "$lib/books";
  import { count } from "$lib/format";
  import { strings, i18n, ago } from "$lib/i18n.svelte";
  import { settings } from "$lib/settings.svelte";
  import { status, syncNow, syncConfigured, deviceSummaries, refreshDevices } from "$lib/status.svelte";
  import { addDays, bestDay, dayKey, formatDay, hoursMinutes, minutes, secondsByDay, streak, weekSeconds, weekStart } from "$lib/stats";
  import { setDocumentTitle } from "$lib/ui.svelte";
  import Page from "$lib/Page.svelte";
  import Orb from "$lib/Orb.svelte";
  import Icon from "$lib/Icon.svelte";

  const t = strings({
    en: {
      title: "Insights",
      subtitle: (n: number) => (n ? `Matcha-compatible · this PC plus ${n} Matcha ${n === 1 ? "device" : "devices"}` : "Matcha-compatible · this PC"),
      language: "Book language",
      allLanguages: "All languages",
      langName: (code: string) => ({ ja: "Japanese", en: "English", zh: "Chinese", ko: "Korean" })[code] ?? code.toUpperCase(),
      today: "Today",
      goal: (n: number) => `goal ${n} min`,
      streak: "Streak",
      since: (d: string) => `since ${d}`,
      noStreak: "read today to start one",
      week: "Minutes this week",
      weekRange: (to: string) => `Mon–${to} so far`,
      finished: "Books finished",
      inYear: (y: number) => `in ${y}`,
      best: "Best day",
      speed: "Reading speed",
      charsH: "chars/h",
      wpm: "wpm",
      speedSub: "from your page times",
      min: "min",
      days: (n: number): string => (n === 1 ? "day" : "days"),
      books: (n: number): string => (n === 1 ? "book" : "books"),
      thisWeek: "This week",
      table: "Table",
      chart: "Chart",
      day: "Day",
      total: "Total",
      notYet: "not yet",
      todayShort: "Today",
      dayAria: (d: string, v: number) => `${d}: ${v} min`,
      board: "Reading board",
      boardStyle: "Matcha “Departures” style",
      hoursRead: "HOURS READ",
      dayStreak: "DAY STREAK",
      minWeek: "MIN THIS WEEK",
      calendar: "Reading calendar",
      calendarSub: "26 weeks · all languages",
      bestDayCaption: (d: string, m: number) => `Best day: ${d} · ${m} min`,
      dayCaption: (d: string, m: number) => (m ? `${d} · ${m} min` : `${d} · no reading`),
      less: "Less",
      more: "More",
      devices: "Synced devices",
      thisPC: "This PC · Gromit Reader",
      justNow: "Gromit Reader · just now",
      viaMatcha: (ago: string) => `Matcha · ${ago}`,
      weekMin: (m: number) => `${m} min this week`,
      syncNow: "Sync now",
      syncing: "Syncing…",
      upToDate: "Up to date",
      setUp: "Set up sync in Settings to see your Matcha devices here.",
      perBook: "Per book",
      book: "Book",
      progress: "Progress",
      time: "Time",
      read: "Read",
      finishedNote: " · finished",
      words: (n: string) => `${n} words`,
      finishedTitle: (title: string) => `Finished ${title}`,
      over: (d: number) => (d === 1 ? "in a day" : `over ${d} days`),
      perHour: "chars per hour",
      sessions: "sessions",
      noData: "Nothing read yet. Pages you read show up here.",
    },
    ja: {
      title: "読書記録",
      subtitle: (n: number) => (n ? `Matcha互換 · このPCとMatcha端末${n}台` : "Matcha互換 · このPC"),
      language: "本の言語",
      allLanguages: "すべての言語",
      langName: (code: string) => ({ ja: "日本語", en: "英語", zh: "中国語", ko: "韓国語" })[code] ?? code.toUpperCase(),
      today: "今日",
      goal: (n: number) => `目標 ${n}分`,
      streak: "連続記録",
      since: (d: string) => `${d}から`,
      noStreak: "今日読むと始まります",
      week: "今週の読書時間",
      weekRange: (to: string) => `月〜${to}`,
      finished: "読了した本",
      inYear: (y: number) => `${y}年`,
      best: "最高記録の日",
      speed: "読書速度",
      charsH: "字/時",
      wpm: "語/分",
      speedSub: "ページの表示時間から",
      min: "分",
      days: (_n: number) => "日",
      books: (_n: number) => "冊",
      thisWeek: "今週",
      table: "表",
      chart: "グラフ",
      day: "日",
      total: "合計",
      notYet: "まだ",
      todayShort: "今日",
      dayAria: (d: string, v: number) => `${d}: ${v}分`,
      board: "読書ボード",
      boardStyle: "Matcha「発車標」スタイル",
      hoursRead: "読書時間",
      dayStreak: "連続日数",
      minWeek: "今週の分数",
      calendar: "読書カレンダー",
      calendarSub: "26週間 · すべての言語",
      bestDayCaption: (d: string, m: number) => `最高記録: ${d} · ${m}分`,
      dayCaption: (d: string, m: number) => (m ? `${d} · ${m}分` : `${d} · 読書なし`),
      less: "少",
      more: "多",
      devices: "同期した端末",
      thisPC: "このPC · Gromit Reader",
      justNow: "Gromit Reader · たった今",
      viaMatcha: (ago: string) => `Matcha · ${ago}`,
      weekMin: (m: number) => `今週${m}分`,
      syncNow: "今すぐ同期",
      syncing: "同期中…",
      upToDate: "最新の状態",
      setUp: "設定で同期を有効にすると、Matcha端末がここに表示されます。",
      perBook: "本ごと",
      book: "本",
      progress: "進み具合",
      time: "時間",
      read: "読んだ量",
      finishedNote: " · 読了",
      words: (n: string) => `${n}語`,
      finishedTitle: (title: string) => `『${title}』読了`,
      over: (d: number) => `${d}日間で`,
      perHour: "字/時",
      sessions: "回",
      noData: "まだ読書記録がありません。読んだページがここに表示されます。",
    },
  });

  let stats = $state<ReadingStats>({ days: [], books: [] });
  let books = $state<Book[]>([]);
  let filter = $state<string>("all");
  let tableView = $state(false);
  let hoverDay = $state<string | null>(null);
  let calendarCaption = $state<string | null>(null);
  let loaded = $state(false);

  const today = new Date();
  const todayKey = dayKey(today);
  const languages = $derived([...new Set(stats.days.map((d) => d.language).filter(Boolean))].sort());
  const byDay = $derived(secondsByDay(stats.days, filter));
  const allByDay = $derived(secondsByDay(stats.days));
  const goal = $derived(Math.max(1, settings["insights.dailyGoalMin"]));
  const run = $derived(streak(byDay, today));
  const best = $derived(bestDay(byDay));
  const allBest = $derived(bestDay(allByDay));
  const booksById = $derived(new Map(books.map((b) => [b.id, b])));
  const statBooks = $derived(stats.books.filter((b) => filter === "all" || primaryLanguage(b.language) === filter));
  const totals = $derived(statBooks.reduce((a, b) => ({ s: a.s + b.seconds, c: a.c + b.chars, w: a.w + b.words }), { s: 0, c: 0, w: 0 }));
  const english = $derived(filter === "en");
  const speed = $derived(
    totals.s < 600 ? null : english ? Math.round(totals.w / (totals.s / 60)) : Math.round(totals.c / (totals.s / 3600)),
  );
  const finishedThisYear = $derived(
    books.filter((b) => b.finishedAt && new Date(b.finishedAt).getFullYear() === today.getFullYear() && (filter === "all" || primaryLanguage(b.language) === filter)),
  );
  const lastFinished = $derived(
    books.filter((b) => b.finishedAt).sort((a, b) => (b.finishedAt ?? 0) - (a.finishedAt ?? 0))[0] ?? null,
  );
  const lastFinishedStat = $derived(lastFinished ? stats.books.find((s) => s.bookId === lastFinished.id) : undefined);

  // This week, Monday first.
  const week = $derived.by(() => {
    const start = weekStart(today);
    return Array.from({ length: 7 }, (_, i) => {
      const d = addDays(start, i);
      const key = dayKey(d);
      return { key, future: key > todayKey, today: key === todayKey, min: minutes(byDay.get(key) ?? 0), date: d };
    });
  });
  // The scale tops out at a multiple of 20, so the quarter ticks are round numbers.
  const weekMax = $derived(Math.max(20, Math.ceil(Math.max(...week.map((d) => d.min)) / 20) * 20));
  const weekMin = $derived(minutes(weekSeconds(byDay, today)));
  const dayNames = $derived(i18n.lang === "ja" ? ["月", "火", "水", "木", "金", "土", "日"] : ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);

  // The calendar: 26 weeks ending with this one, Monday at the top.
  const calendar = $derived.by(() => {
    const start = addDays(weekStart(today), -25 * 7);
    return Array.from({ length: 26 }, (_, w) => {
      const days = Array.from({ length: 7 }, (_, d) => {
        const date = addDays(start, w * 7 + d);
        const key = dayKey(date);
        const m = minutes(allByDay.get(key) ?? 0);
        const level = m === 0 ? 0 : m <= 30 ? 1 : m <= 60 ? 2 : m <= 95 ? 3 : 4;
        return { key, date, m, level, future: key > todayKey };
      });
      // A month's name over the week its 1st falls in (and over the first week).
      const labelled = days.find((d) => d.date.getDate() === 1)?.date ?? (w === 0 ? days[0].date : null);
      return { days, month: labelled ? labelled.toLocaleDateString(i18n.lang === "ja" ? "ja-JP" : "en-US", { month: "short" }) : "" };
    });
  });

  const board = $derived([
    { label: t.s.hoursRead, value: Math.floor(totals.s / 3600) },
    { label: t.s.dayStreak, value: run.days },
    { label: t.s.minWeek, value: weekMin },
  ]);

  function pad3(n: number): string[] {
    return String(n).padStart(3, "0").split("");
  }

  function speedOf(seconds: number, chars: number, words: number, language: string): string {
    if (seconds < 600) return "—";
    return primaryLanguage(language) === "en"
      ? `${count(words / (seconds / 60))} ${t.s.wpm}`
      : `${count(chars / (seconds / 3600))} ${t.s.charsH}`;
  }

  onMount(() => {
    setDocumentTitle("");
    Promise.all([api.readingStats(), api.listBooks()])
      .then(([s, b]) => {
        stats = s;
        books = b;
      })
      .catch((e) => console.error("insights:", e))
      .finally(() => (loaded = true));
    if (syncConfigured()) refreshDevices();
  });
</script>

<Page current="insights" variant="icons">
  <section class="panel head">
    <div>
      <h1>{t.s.title}</h1>
      <p class="sub">{t.s.subtitle(deviceSummaries(status.devices).length)}</p>
    </div>
    {#if languages.length > 1}
      <div class="seg" role="group" aria-label={t.s.language}>
        <button type="button" class="gel toggle" aria-pressed={filter === "all"} onclick={() => (filter = "all")}>{t.s.allLanguages}</button>
        {#each languages as code (code)}
          <button type="button" class="gel toggle" aria-pressed={filter === code} onclick={() => (filter = code)}>{t.s.langName(code)}</button>
        {/each}
      </div>
    {/if}
  </section>

  {#if loaded && stats.days.length === 0}
    <p class="panel quiet">{t.s.noData}</p>
  {/if}

  <div class="tiles">
    <div class="tile">
      <span class="label"><Orb color="aqua" icon="clock" size={26} />{t.s.today}</span>
      <span class="value">{minutes(byDay.get(todayKey) ?? 0)}<small>{t.s.min}</small></span>
      <span class="tsub">{t.s.goal(goal)}</span>
    </div>
    <div class="tile">
      <span class="label"><Orb color="amber" icon="flame" size={26} />{t.s.streak}</span>
      <span class="value">{run.days}<small>{t.s.days(run.days)}</small></span>
      <span class="tsub">{run.since ? t.s.since(formatDay(run.since, i18n.lang)) : t.s.noStreak}</span>
    </div>
    <div class="tile">
      <span class="label"><Orb color="teal" icon="calendar" size={26} />{t.s.week}</span>
      <span class="value">{weekMin}<small>{t.s.min}</small></span>
      <span class="tsub">{t.s.weekRange(dayNames[(today.getDay() + 6) % 7])}</span>
    </div>
    <div class="tile">
      <span class="label"><Orb color="lime" icon="book-open" size={26} />{t.s.finished}</span>
      <span class="value">{finishedThisYear.length}<small>{t.s.books(finishedThisYear.length)}</small></span>
      <span class="tsub">{t.s.inYear(today.getFullYear())}</span>
    </div>
    <div class="tile">
      <span class="label"><Orb color="amber" icon="star" size={26} />{t.s.best}</span>
      <span class="value">{best ? minutes(best.seconds) : 0}<small>{t.s.min}</small></span>
      <span class="tsub">{best ? formatDay(best.day, i18n.lang) : "—"}</span>
    </div>
    <div class="tile">
      <span class="label"><Orb color="aqua" icon="bolt" size={26} />{t.s.speed}</span>
      <span class="value">{speed === null ? "—" : count(speed)}<small>{english ? t.s.wpm : t.s.charsH}</small></span>
      <span class="tsub">{t.s.speedSub}</span>
    </div>
  </div>

  <div class="pair">
    <section class="panel week" aria-labelledby="week-title">
      <header>
        <h2 id="week-title">{t.s.thisWeek}</h2>
        <span class="legend"><span class="key" aria-hidden="true"></span>{t.s.thisPC.split(" · ")[0]} · {weekMin} {t.s.min}</span>
        <button type="button" class="gel toggle small" aria-pressed={tableView} onclick={() => (tableView = !tableView)}>{tableView ? t.s.chart : t.s.table}</button>
      </header>
      {#if tableView}
        <table>
          <thead><tr><th>{t.s.day}</th><th>{t.s.thisPC.split(" · ")[0]}</th><th>{t.s.total}</th></tr></thead>
          <tbody>
            {#each week.filter((d) => !d.future) as d (d.key)}
              <tr><td>{formatDay(d.key, i18n.lang)}</td><td>{d.min}</td><td><b>{d.min}</b></td></tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <div class="chart" role="group" aria-label={t.s.thisWeek}>
          <div class="axis" aria-hidden="true">
            {#each [1, 0.75, 0.5, 0.25, 0] as f (f)}<span>{Math.round(weekMax * f)}</span>{/each}
          </div>
          <div class="plot">
            {#each [0.25, 0.5, 0.75, 1] as f (f)}<span class="grid" style:bottom="{f * 100}%"></span>{/each}
            <span class="grid base"></span>
            {#each week as d, i (d.key)}
              <button
                type="button"
                class="col"
                class:hover={hoverDay === d.key}
                aria-label={d.future ? `${formatDay(d.key, i18n.lang)}: ${t.s.notYet}` : t.s.dayAria(formatDay(d.key, i18n.lang), d.min)}
                onmouseenter={() => (hoverDay = d.key)}
                onmouseleave={() => (hoverDay = null)}
                onfocus={() => (hoverDay = d.key)}
                onblur={() => (hoverDay = null)}
              >
                {#if d.future}
                  <span class="stub"></span>
                {:else}
                  {#if d.min > 0}<span class="total">{d.min}</span>{/if}
                  <span class="bar" style:height="{Math.max(d.min > 0 ? 2 : 0, (d.min / weekMax) * 200)}px"></span>
                {/if}
                <span class="dname" class:today={d.today}>{d.today ? t.s.todayShort : dayNames[i]}</span>
                {#if hoverDay === d.key && !d.future}
                  <span class="tip" role="presentation">
                    <b>{formatDay(d.key, i18n.lang)} · {d.min} {t.s.min}</b>
                    <span><i class="key" aria-hidden="true"></i>{t.s.thisPC.split(" · ")[0]} {d.min}</span>
                  </span>
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </section>

    <section class="board" aria-labelledby="board-title">
      <header><h2 id="board-title">{t.s.board}</h2><span>{t.s.boardStyle}</span></header>
      {#each board as row (row.label)}
        <div class="board-row" role="img" aria-label="{row.label} {row.value}">
          <span class="board-label">{row.label}</span>
          <span class="flaps">
            {#each pad3(row.value) as digit, i (i + digit + row.value)}
              <span class="flap" style:animation-delay="{i * 0.07}s">{digit}</span>
            {/each}
          </span>
        </div>
      {/each}
    </section>
  </div>

  <div class="pair">
    <section class="panel calendar" aria-labelledby="cal-title">
      <header>
        <div>
          <h2 id="cal-title">{t.s.calendar}</h2>
          <span class="sub">{t.s.calendarSub}</span>
        </div>
        <span class="caption" aria-live="polite">
          {calendarCaption ?? (allBest ? t.s.bestDayCaption(formatDay(allBest.day, i18n.lang), minutes(allBest.seconds)) : "")}
        </span>
      </header>
      <div class="cal-scroll">
        <div class="cal" role="group" aria-label={t.s.calendar} onmouseleave={() => (calendarCaption = null)}>
          <span class="weekday" style:grid-row="2">{dayNames[0]}</span>
          <span class="weekday" style:grid-row="4">{dayNames[2]}</span>
          <span class="weekday" style:grid-row="6">{dayNames[4]}</span>
          {#each calendar as col, w (w)}
            <span class="month" style:grid-column={w + 2} style:grid-row="1">{col.month}</span>
            {#each col.days as d, i (d.key)}
              <button
                type="button"
                class="cell l{d.level}"
                class:future={d.future}
                disabled={d.future}
                style:grid-column={w + 2}
                style:grid-row={i + 2}
                aria-label={t.s.dayCaption(formatDay(d.key, i18n.lang), d.m)}
                onmouseenter={() => !d.future && (calendarCaption = t.s.dayCaption(formatDay(d.key, i18n.lang), d.m))}
                onfocus={() => (calendarCaption = t.s.dayCaption(formatDay(d.key, i18n.lang), d.m))}
              ></button>
            {/each}
          {/each}
        </div>
      </div>
      <div class="legend-row" aria-hidden="true">
        {t.s.less}
        {#each [0, 1, 2, 3, 4] as l (l)}<span class="cell l{l}"></span>{/each}
        {t.s.more}
      </div>
    </section>

    <section class="panel devices" aria-labelledby="dev-title">
      <h2 id="dev-title">{t.s.devices}</h2>
      <div class="device">
        <span class="dbar" style:background="#1676c0"></span>
        <span class="dtext"><b>{t.s.thisPC}</b><small>{t.s.justNow}</small></span>
        <span class="dmin">{t.s.weekMin(weekMin)}</span>
      </div>
      {#each deviceSummaries(status.devices) as d, i (d.device)}
        <div class="device">
          <span class="dbar" style:background={["#e8821e", "#14a39a", "#8b6cf0"][i % 3]}></span>
          <span class="dtext"><b>{d.device}</b><small>{t.s.viaMatcha(ago(d.at))}</small></span>
        </div>
      {/each}
      {#if syncConfigured()}
        <button type="button" class="gel" disabled={status.sync.state === "syncing"} onclick={syncNow}>
          <Icon name="sync" size={16} />
          {status.sync.state === "syncing" ? t.s.syncing : status.sync.state === "done" ? t.s.upToDate : t.s.syncNow}
        </button>
        {#if status.sync.state === "error"}<p class="err" role="alert">{status.sync.error}</p>{/if}
      {:else}
        <p class="sub">{t.s.setUp}</p>
      {/if}
    </section>
  </div>

  <div class="pair">
    <section class="panel per-book" aria-labelledby="pb-title">
      <h2 id="pb-title">{t.s.perBook}</h2>
      <div class="table-scroll">
        <table>
          <thead>
            <tr><th>{t.s.book}</th><th>{t.s.progress}</th><th>{t.s.time}</th><th>{t.s.read}</th><th>{t.s.speed}</th></tr>
          </thead>
          <tbody>
            {#each statBooks as s (s.bookId)}
              {@const b = booksById.get(s.bookId)}
              <tr>
                <td class="bookcell">
                  <span class="mini">{#if b?.cover}<img src={bookUrl(b.id, b.cover)} alt="" loading="lazy" />{/if}</span>
                  <span class="btext">
                    <b lang={s.language}>{s.title}</b>
                    <small>{t.s.thisPC.split(" · ")[0]}{b?.finishedAt ? t.s.finishedNote : ""} · {s.sessions} {t.s.sessions}</small>
                  </span>
                </td>
                <td>{b ? `${Math.round(b.progress * 100)}%` : "—"}</td>
                <td>{hoursMinutes(s.seconds)}</td>
                <td>{primaryLanguage(s.language) === "en" ? t.s.words(count(s.words)) : count(s.chars)}</td>
                <td>{speedOf(s.seconds, s.chars, s.words, s.language)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>

    {#if lastFinished}
      <section class="panel finished" aria-labelledby="fin-title">
        <h2 id="fin-title" lang={lastFinished.language}>{t.s.finishedTitle(lastFinished.title)}</h2>
        <span class="sub">{lastFinished.finishedAt ? formatDay(dayKey(new Date(lastFinished.finishedAt)), i18n.lang) : ""}{lastFinished.author ? ` · ${lastFinished.author}` : ""}</span>
        <div class="fin-grid">
          <div><b>{hoursMinutes(lastFinishedStat?.seconds ?? 0)}</b><small>{lastFinishedStat && lastFinished.finishedAt ? t.s.over(Math.max(1, Math.round((lastFinished.finishedAt - lastFinishedStat.firstAt) / 86_400_000))) : ""}</small></div>
          <div><b>{lastFinishedStat && lastFinishedStat.seconds >= 600 ? count(lastFinishedStat.chars / (lastFinishedStat.seconds / 3600)) : "—"}</b><small>{t.s.perHour}</small></div>
          <div><b>{lastFinishedStat?.sessions ?? 0}</b><small>{t.s.sessions}</small></div>
          <div><b>{count(lastFinishedStat?.chars ?? 0)}</b><small>{t.s.read}</small></div>
        </div>
      </section>
    {/if}
  </div>
</Page>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
  }
  .sub {
    margin: 0;
    font-size: 13px;
    color: #31506a;
  }
  .quiet {
    margin: 0;
    color: var(--ink-soft);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(160px, 100%), 1fr));
    gap: 12px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px 16px;
    border-radius: 16px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.86) 0%, rgba(255, 255, 255, 0.62) 50%, rgba(240, 249, 255, 0.56) 51%, rgba(255, 255, 255, 0.66) 100%);
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 10px 24px rgba(3, 58, 104, 0.12), inset 0 1px 0 #ffffff;
  }
  .label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    font-weight: 700;
    color: #31506a;
  }
  .value {
    font-family: var(--round);
    font-weight: 800;
    font-size: 32px;
    line-height: 1.1;
  }
  .value small {
    margin-left: 4px;
    font-family: var(--ui);
    font-size: 13px;
    font-weight: 700;
    color: #31506a;
  }
  .tsub {
    font-size: 12px;
    color: #31506a;
  }
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .week,
  .calendar,
  .per-book {
    flex: 2 1 460px;
    min-width: 0;
  }
  .board,
  .devices,
  .finished {
    flex: 1 1 300px;
    min-width: 0;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    margin-bottom: 12px;
  }
  .week header .gel {
    margin-left: auto;
  }
  .legend {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: #31506a;
  }
  .key {
    display: inline-block;
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: #1676c0;
  }
  .chart {
    display: flex;
    gap: 6px;
    height: 236px;
  }
  .axis {
    width: 30px;
    height: 200px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    text-align: right;
    font-size: 11.5px;
    color: #31506a;
    line-height: 0;
  }
  .plot {
    position: relative;
    flex: 1;
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 8px;
    height: 200px;
  }
  .grid {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: rgba(11, 42, 69, 0.1);
  }
  .grid.base {
    bottom: 0;
    background: rgba(11, 42, 69, 0.35);
  }
  .col {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-end;
    height: 200px;
    padding: 0;
    border: 0;
    border-radius: 8px 8px 0 0;
    background: transparent;
    cursor: default;
  }
  .col.hover {
    background: rgba(160, 215, 245, 0.25);
  }
  .bar {
    width: min(46px, 70%);
    border-radius: 6px 6px 0 0;
    background: linear-gradient(90deg, rgba(255, 255, 255, 0.38) 0%, rgba(255, 255, 255, 0.08) 45%, rgba(255, 255, 255, 0) 46%), #1676c0;
  }
  .col.hover .bar {
    filter: brightness(1.08);
  }
  .stub {
    width: min(46px, 70%);
    height: 10px;
    border: 1.5px dashed rgba(11, 42, 69, 0.3);
    border-bottom: 0;
    border-radius: 6px 6px 0 0;
  }
  .total {
    margin-bottom: 4px;
    font-family: var(--round);
    font-weight: 800;
    font-size: 13px;
  }
  .dname {
    position: absolute;
    bottom: -28px;
    font-size: 12.5px;
    font-weight: 600;
    color: #31506a;
  }
  .dname.today {
    font-weight: 800;
    color: var(--ink);
  }
  .tip {
    position: absolute;
    bottom: calc(100% - 20px);
    z-index: 3;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 150px;
    padding: 8px 10px;
    border-radius: 10px;
    background: #ffffff;
    border: 1px solid #b9dcef;
    box-shadow: 0 10px 24px rgba(3, 45, 85, 0.22);
    font-size: 12.5px;
    text-align: left;
    pointer-events: none;
  }
  .tip span {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    background: #ffffff;
    border: 1px solid #c9e3f2;
    border-radius: 12px;
    overflow: hidden;
    font-size: 13px;
  }
  th {
    background: #eef7fc;
    text-align: left;
    font-weight: 700;
    color: #31506a;
  }
  th,
  td {
    padding: 8px 10px;
    border-bottom: 1px solid #e3eef6;
  }
  .board {
    padding: 18px 20px;
    border-radius: 18px;
    color: #ffffff;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.16) 0%, rgba(255, 255, 255, 0.04) 22%, rgba(255, 255, 255, 0) 23%), linear-gradient(180deg, #1d2a3a 0%, #0e1621 100%);
    border: 1px solid #3b5068;
    box-shadow: 0 14px 34px rgba(3, 30, 60, 0.35);
  }
  .board header h2 {
    margin: 0;
    font-size: 17px;
  }
  .board header span {
    margin-left: auto;
    font-size: 12px;
    color: #a9c4dc;
  }
  .board-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 0;
  }
  .board-label {
    font-size: 12.5px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: #a9c4dc;
  }
  .flaps {
    display: flex;
    gap: 4px;
    perspective: 400px;
  }
  .flap {
    position: relative;
    width: 32px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    font-weight: 800;
    font-size: 26px;
    font-variant-numeric: tabular-nums;
    color: #ffd36b;
    background: linear-gradient(180deg, #303c4b 0%, #1f2833 49%, #121920 50%, #1c242e 100%);
    animation: flap 0.5s cubic-bezier(0.2, 0.8, 0.3, 1.2) both;
  }
  .flap::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 1px;
    background: rgba(0, 0, 0, 0.75);
  }
  @keyframes flap {
    from {
      transform: rotateX(-90deg);
    }
  }
  .calendar header {
    justify-content: space-between;
  }
  .caption {
    font-size: 13px;
    font-weight: 600;
  }
  .cal-scroll {
    overflow-x: auto;
  }
  .cal {
    display: grid;
    grid-template-columns: 30px repeat(26, 18px);
    grid-template-rows: 16px repeat(7, 18px);
    gap: 4px;
  }
  .weekday,
  .month {
    font-size: 11px;
    color: #31506a;
    white-space: nowrap;
  }
  .weekday {
    grid-column: 1;
    align-self: center;
  }
  .cell {
    display: inline-block;
    padding: 0;
    cursor: default;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    border: 1px solid rgba(255, 255, 255, 0.6);
  }
  .cell:hover,
  .cell:focus-visible {
    outline: 2px solid #0b2a45;
    outline-offset: 0;
  }
  .l0 {
    background: #e8f2f8;
    border-color: #cfe1ec;
  }
  .l1 {
    background: #bfe6f8;
  }
  .l2 {
    background: #7fcdf2;
  }
  .l3 {
    background: #2ea4e0;
  }
  .l4 {
    background: #0b6fae;
  }
  .cell.future {
    background: transparent;
    border-color: rgba(11, 42, 69, 0.18);
  }
  .legend-row {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 10px;
    font-size: 12px;
    color: #31506a;
  }
  .devices {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .device {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .dbar {
    width: 12px;
    height: 32px;
    border-radius: 4px;
  }
  .dtext {
    flex: 1;
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .dtext small,
  .dmin {
    font-size: 12px;
    color: #31506a;
  }
  .err {
    margin: 0;
    font-size: 12px;
    color: #7a1f0c;
  }
  .per-book h2,
  .devices h2,
  .finished h2 {
    margin-bottom: 12px;
  }
  .table-scroll {
    overflow-x: auto;
  }
  .bookcell {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .mini {
    flex: none;
    width: 22px;
    height: 32px;
    border-radius: 2px 4px 4px 2px;
    overflow: hidden;
    background: linear-gradient(165deg, #fff7e6, #e9b871);
  }
  .mini img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .btext {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .btext small {
    font-size: 11.5px;
    color: #31506a;
  }
  .finished {
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.9) 0%, rgba(255, 255, 255, 0.7) 48%, rgba(232, 250, 214, 0.66) 52%, rgba(214, 245, 186, 0.7) 100%);
  }
  .finished h2 {
    margin-bottom: 2px;
    font-family: var(--serif-ja);
  }
  .fin-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    margin-top: 12px;
  }
  .fin-grid div {
    display: flex;
    flex-direction: column;
    padding: 10px 12px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.7);
  }
  .fin-grid b {
    font-family: var(--round);
    font-weight: 800;
    font-size: 20px;
  }
  .fin-grid small {
    font-size: 12px;
    color: #31506a;
  }
  @media (prefers-reduced-motion: reduce) {
    .flap {
      animation: none;
    }
  }

  /* Teatime: knitted bars, a heatmap from milky to strong tea, cream tables.
     The split-flap board stays: a railway departures board suits it. */
  :global(:root[data-theme="teatime"]) {
    .sub,
    .label,
    .value small,
    .tsub,
    .legend,
    .axis,
    .dname,
    .month,
    .legend-row,
    .dmin,
    .btext small,
    .fin-grid small {
      color: var(--tt-milky);
    }
    .tile {
      background: var(--tt-custard);
      border: 2px solid var(--tt-biscuit);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.8), 0 3px 0 var(--tt-biscuit-deep), 0 10px 18px rgba(60, 30, 8, 0.18);
    }
    .key {
      background: var(--tt-moss);
    }
    .grid {
      background: rgba(90, 50, 20, 0.12);
    }
    .grid.base {
      background: rgba(90, 50, 20, 0.35);
    }
    .col.hover {
      background: rgba(233, 180, 76, 0.22);
    }
    .bar {
      background: linear-gradient(180deg, rgba(255, 255, 255, 0.12), rgba(0, 0, 0, 0.1)), var(--tt-knit);
    }
    .stub {
      border-color: rgba(90, 50, 20, 0.3);
    }
    .tip {
      background: #fff8e8;
      border: 2px solid var(--tt-biscuit);
      box-shadow: 0 3px 0 var(--tt-biscuit-deep), 0 10px 20px rgba(60, 30, 8, 0.25);
    }
    table {
      background: #fff8e8;
      border: 2px solid var(--tt-dimple);
    }
    th {
      background: var(--tt-oat);
      color: var(--tt-label);
    }
    td {
      border-bottom-color: var(--tt-dimple);
    }
    .cell {
      border-color: rgba(255, 248, 230, 0.6);
    }
    .cell:focus-visible {
      outline-color: var(--tt-tea);
    }
    .l0 {
      background: #f3e6c8;
      border-color: #e3d0a6;
    }
    .l1 {
      background: #e6c99a;
    }
    .l2 {
      background: #c99560;
    }
    .l3 {
      background: #9c5b2e;
    }
    .l4 {
      background: #5a3519;
    }
    .cell.future {
      border-color: rgba(90, 50, 20, 0.18);
    }
    .err {
      color: var(--tt-jam-deep);
    }
    .mini {
      background: var(--tt-jam);
    }
    .finished {
      background: #eef1d8;
    }
    .fin-grid div {
      background: #fff8e8;
    }
  }
</style>

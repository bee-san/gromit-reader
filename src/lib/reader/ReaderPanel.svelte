<script lang="ts">
  import { rs } from "$lib/reader/strings";
  import type { Snippet } from "svelte";
  import type { TocEntry } from "$lib/api";
  import Contents from "./Contents.svelte";
  import SessionStats from "./SessionStats.svelte";
  import type { ReadingSession } from "./session.svelte";

  interface Props {
    title: string;
    lang: string;
    where: string;
    progress: number;
    left: string;
    session: ReadingSession;
    popups: boolean;
    toc: TocEntry[];
    chapter: number;
    display: Snippet;
    onseek: (progress: number) => void;
    onpick: (entry: TocEntry) => void;
    onnotes: () => void;
    onclose: () => void;
    onexit: () => void;
  }
  let { title, lang, where, progress, left, session, popups, toc, chapter, display, onseek, onpick, onnotes, onclose, onexit }: Props =
    $props();
</script>

<aside class="sheet" aria-labelledby="panel-title">
  <div class="sheet-head">
    <h2 id="panel-title">{rs.s.settingsAndStatsTitle}</h2>
    <button type="button" class="icon-btn" aria-label={rs.s.closePanel} onclick={onclose} style="margin-left: auto">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </div>
  <div class="book">
    <span class="title" {lang}>{title}</span>
    <span class="where" {lang}>{where}</span>
  </div>

  <section>
    <span class="eyebrow">{rs.s.display}</span>
    {@render display()}
  </section>

  <section class="position">
    <span class="eyebrow split"><span>{rs.s.position}</span><span class="pct">{Math.round(progress * 100)}%</span></span>
    <input
      type="range"
      min="0"
      max="1000"
      value={Math.round(progress * 1000)}
      aria-label={rs.s.positionInBook}
      onchange={(e) => onseek(Number(e.currentTarget.value) / 1000)}
    />
    <span class="left" {lang}>{left}</span>
  </section>

  <section>
    <span class="eyebrow">{rs.s.thisSession}</span>
    <SessionStats {session} {popups} compact />
  </section>

  <section>
    <span class="eyebrow">{rs.s.contents}</span>
    <Contents {toc} {chapter} {lang} {onpick} />
  </section>

  <div class="foot">
    <button type="button" class="gel silver" onclick={onnotes}>{rs.s.notes}</button>
    <button type="button" class="gel exit" onclick={onexit}>{rs.s.exitFullScreen}</button>
  </div>
</aside>

<style>
  .book {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  .title {
    font-family: var(--serif-ja);
    font-weight: 700;
    font-size: 18px;
  }
  .where,
  .left {
    font-size: 12.5px;
    color: #31506a;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .position {
    gap: 2px;
  }
  .split {
    display: flex;
    justify-content: space-between;
  }
  .pct {
    letter-spacing: 0;
    color: var(--ink);
  }
  input[type="range"] {
    width: 100%;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid rgba(10, 70, 120, 0.12);
  }
  .foot .gel {
    flex: 1 1 auto;
  }
  .foot .exit {
    flex-basis: 100%;
  }

  :global(:root[data-theme="teatime"]) {
    .left {
      color: var(--tt-milky);
    }
    .foot {
      border-top: 2px dashed var(--tt-seam);
    }
  }
</style>

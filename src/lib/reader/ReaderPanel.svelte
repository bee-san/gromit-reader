<script lang="ts">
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
    <h2 id="panel-title">Reader settings &amp; stats</h2>
    <button type="button" class="icon-btn" aria-label="Close panel" onclick={onclose} style="margin-left: auto">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </div>
  <div class="book">
    <span class="title" {lang}>{title}</span>
    <span class="where" {lang}>{where}</span>
  </div>

  <section>
    <span class="eyebrow">Display</span>
    {@render display()}
  </section>

  <section class="position">
    <span class="eyebrow split"><span>Position</span><span class="pct">{Math.round(progress * 100)}%</span></span>
    <input
      type="range"
      min="0"
      max="1000"
      value={Math.round(progress * 1000)}
      aria-label="Position in the book"
      onchange={(e) => onseek(Number(e.currentTarget.value) / 1000)}
    />
    <span class="left" {lang}>{left}</span>
  </section>

  <section>
    <span class="eyebrow">This session</span>
    <SessionStats {session} {popups} compact />
  </section>

  <section>
    <span class="eyebrow">Contents</span>
    <Contents {toc} {chapter} {lang} {onpick} />
  </section>

  <div class="foot">
    <button type="button" class="gel silver" onclick={onnotes}>Notes</button>
    <button type="button" class="gel exit" onclick={onexit}>Exit full screen</button>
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
</style>

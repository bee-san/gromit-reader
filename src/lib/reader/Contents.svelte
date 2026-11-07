<script lang="ts">
  import { rs } from "$lib/reader/strings";
  import type { TocEntry } from "$lib/api";

  interface Props {
    toc: TocEntry[];
    /** The spine item on screen. */
    chapter: number;
    lang: string;
    onpick: (entry: TocEntry) => void;
  }
  let { toc, chapter, lang, onpick }: Props = $props();

  // The entry to mark as "you are here": the last one at or before the chapter on screen.
  const current = $derived.by(() => {
    let at = -1;
    toc.forEach((entry, i) => {
      if (entry.chapter <= chapter && (at < 0 || entry.chapter >= toc[at].chapter)) at = i;
    });
    return at;
  });
</script>

{#if toc.length === 0}
  <p class="none">{rs.s.noToc}</p>
{:else}
  <ol class="toc" {lang}>
    {#each toc as entry, i (i)}
      <li style:--depth={entry.depth}>
        <button type="button" aria-current={i === current ? "location" : undefined} onclick={() => onpick(entry)}>{entry.title}</button>
      </li>
    {/each}
  </ol>
{/if}

<style>
  .toc {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  button {
    width: 100%;
    min-height: 36px;
    padding: 6px 10px 6px calc(10px + var(--depth) * 16px);
    border: 1px solid transparent;
    border-radius: 10px;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-family: var(--serif-ja);
    font-size: 14px;
  }
  button:hover {
    background: rgba(255, 255, 255, 0.7);
    border-color: rgba(255, 255, 255, 0.95);
  }
  button[aria-current] {
    font-weight: 700;
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    border-color: #4ea7d8;
  }
  .none {
    margin: 0;
    color: var(--ink-soft);
  }

  :global(:root[data-theme="teatime"]) {
    button:hover {
      background: #f6e6c2;
      border-color: transparent;
    }
    button[aria-current] {
      background: #f1dcae;
      border-color: var(--tt-moss);
    }
  }
</style>

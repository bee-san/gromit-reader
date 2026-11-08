<script lang="ts" module>
  import type { TextLine, TextPage } from "$lib/api";

  export interface Region {
    id: number;
    lines: TextLine[];
    box: [number, number, number, number];
    text: string;
    vertical: boolean;
  }

  const KANA = /^[\p{Script=Hiragana}\p{Script=Katakana}ー・\s]+$/u;

  /**
   * The text layer's regions (speech bubbles, captions): lines grouped by
   * block, furigana boxes left out (so Hachidori sees 親譲り, not 親譲おやゆずり),
   * ordered right to left for vertical pages, else top to bottom.
   */
  export function regionsOf(page: TextPage): Region[] {
    const thickness = (l: TextLine) => (l.vertical ? l.bbox[2] : l.bbox[3]);
    const sizes = page.lines.filter((l) => [...l.text].length >= 3).map(thickness).sort((a, b) => a - b);
    const median = sizes.length ? sizes[Math.floor(sizes.length / 2)] : 0;
    const lines = page.lines.filter(
      (l) => !(median && thickness(l) < median * 0.55 && [...l.text].length <= 6 && KANA.test(l.text)),
    );
    const groups = new Map<number, TextLine[]>();
    for (const l of lines) groups.set(l.block, [...(groups.get(l.block) ?? []), l]);
    const regions = [...groups.values()].map((ls, i) => {
      const x0 = Math.min(...ls.map((l) => l.bbox[0]));
      const y0 = Math.min(...ls.map((l) => l.bbox[1]));
      const x1 = Math.max(...ls.map((l) => l.bbox[0] + l.bbox[2]));
      const y1 = Math.max(...ls.map((l) => l.bbox[1] + l.bbox[3]));
      const vertical = ls.filter((l) => l.vertical).length * 2 >= ls.length;
      // Vertical columns read right to left within a bubble.
      const ordered = vertical ? [...ls].sort((a, b) => b.bbox[0] - a.bbox[0]) : ls;
      return { id: i, lines: ordered, box: [x0, y0, x1 - x0, y1 - y0] as [number, number, number, number], text: ordered.map((l) => l.text).join(""), vertical };
    });
    // Manga reads in bands down the page, right to left within each; horizontal text top to bottom.
    const vertical = regions.filter((r) => r.vertical).length * 2 >= regions.length;
    const band = (r: { box: number[] }) => Math.floor(r.box[1] / Math.max(1, page.height / 3));
    regions.sort((a, b) =>
      vertical
        ? band(a) - band(b) || b.box[0] + b.box[2] - (a.box[0] + a.box[2])
        : a.box[1] - b.box[1] || a.box[0] - b.box[0],
    );
    return regions.map((r, i) => ({ ...r, id: i }));
  }

  /** Font size and spacing that lay a line's characters along its box, as mokuro does. */
  export function fit(l: TextLine): { size: number; spacing: number } {
    const n = Math.max(1, [...l.text].length);
    const [, , w, h] = l.bbox;
    const across = l.vertical ? w : h;
    const along = l.vertical ? h : w;
    const size = Math.max(6, Math.min(across * 0.92, l.fontSize ?? Infinity, along / n));
    return { size, spacing: Math.max(0, (along - n * size) / n) };
  }
</script>

<script lang="ts">
  interface Props {
    page: TextPage;
    selected: number | null;
    lang: string;
    regionLabel: (n: number, text: string) => string;
    onselect: (id: number | null) => void;
    /** Outline the boxes, for checking alignment. */
    debug?: boolean;
  }
  let { page, selected, lang, regionLabel, onselect, debug = false }: Props = $props();
  const regions = $derived(regionsOf(page));
</script>

<div class="layer" class:debug style:width="{page.width}px" style:height="{page.height}px" {lang}>
  {#each regions as r (r.id)}
    <div
      class="region"
      class:v={r.vertical}
      role="button"
      tabindex="0"
      aria-pressed={selected === r.id}
      aria-label={regionLabel(r.id + 1, r.text)}
      style:left="{r.box[0] - 6}px"
      style:top="{r.box[1] - 6}px"
      style:width="{r.box[2] + 12}px"
      style:height="{r.box[3] + 12}px"
      onclick={() => onselect(r.id)}
      onkeydown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onselect(r.id);
        }
      }}
    >
      {#each r.lines as l, i (i)}
        {#if l.chars?.length === [...l.text.replace(/\s/g, "")].length}
          <!-- One span per character, on its own box (PP-OCR). -->
          {#each [...l.text.replace(/\s/g, "")] as ch, k (k)}
            {@const b = l.chars[k]}
            <span
              class="ch"
              class:v={l.vertical}
              style:left="{b[0] - r.box[0] + 6}px"
              style:top="{b[1] - r.box[1] + 6}px"
              style:width="{b[2]}px"
              style:height="{b[3]}px"
              style:font-size="{Math.max(6, Math.min(b[2], b[3]))}px">{ch}</span>
          {/each}
        {:else}
          {@const f = fit(l)}
          <span
            class="ln"
            class:v={l.vertical}
            style:left="{l.bbox[0] - r.box[0] + 6}px"
            style:top="{l.bbox[1] - r.box[1] + 6}px"
            style:width="{l.bbox[2]}px"
            style:height="{l.bbox[3]}px"
            style:font-size="{f.size}px"
            style:letter-spacing="{f.spacing}px">{l.text}</span>
        {/if}
      {/each}
      <!-- Hachidori takes a sentence up to a line break, so a bubble ends one. -->
      <span class="sep">{"\n"}</span>
    </div>
  {/each}
</div>

<style>
  .layer {
    position: absolute;
    left: 0;
    top: 0;
  }
  .region {
    position: absolute;
    border-radius: 8px;
    border: 1px solid transparent;
    transition: background-color 0.15s ease;
    cursor: text;
  }
  .region:hover {
    background: rgba(120, 205, 255, 0.2);
  }
  .region[aria-pressed="true"] {
    background: rgba(120, 205, 255, 0.22);
    border: 2px solid #1a8fd6;
    box-shadow: 0 0 0 3px rgba(255, 255, 255, 0.8), 0 0 16px rgba(30, 150, 225, 0.55);
  }
  .ln,
  .ch {
    position: absolute;
    color: transparent;
    line-height: 1;
    white-space: pre;
    font-family: var(--ui);
    font-weight: 700;
  }
  .ln.v {
    writing-mode: vertical-rl;
    text-orientation: upright;
  }
  .ch {
    display: grid;
    place-items: center;
  }
  .ln::selection,
  .ch::selection {
    background: rgba(26, 143, 214, 0.35);
    color: transparent;
  }
  .sep {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
    white-space: pre;
  }
  .debug .region {
    outline: 1.5px dashed rgba(10, 132, 214, 0.75);
  }
  .debug .ln {
    outline: 1px dashed rgba(10, 132, 214, 0.8);
    color: rgba(10, 80, 160, 0.55);
  }
  .debug .ch {
    outline: 1px solid rgba(10, 132, 214, 0.6);
    color: rgba(10, 80, 160, 0.55);
  }
</style>

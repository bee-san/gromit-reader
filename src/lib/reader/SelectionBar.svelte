<script lang="ts">
  import { HIGHLIGHT_COLORS, type HighlightColor } from "$lib/api";
  import { strings } from "$lib/i18n.svelte";
  import Icon from "$lib/Icon.svelte";

  interface Props {
    /** Where to show the bar: the selection's (or highlight's) box on screen. */
    rect: DOMRect;
    /** The colour of the highlight under the click, when editing one. */
    current?: HighlightColor | null;
    explain: boolean;
    oncolor: (color: HighlightColor) => void;
    onnote?: () => void;
    onexplain?: () => void;
    oncopy?: () => void;
    ondelete?: () => void;
  }
  let { rect, current = null, explain, oncolor, onnote, onexplain, oncopy, ondelete }: Props = $props();

  const t = strings({
    en: {
      label: "Selection",
      colors: { yellow: "Yellow", green: "Green", blue: "Blue", pink: "Pink" } as Record<HighlightColor, string>,
      highlight: (c: string) => `Highlight in ${c.toLowerCase()}`,
      recolor: (c: string) => `Make it ${c.toLowerCase()}`,
      note: "Note",
      explain: "Explain",
      copy: "Copy",
      remove: "Remove highlight",
    },
    ja: {
      label: "選択範囲",
      colors: { yellow: "黄", green: "緑", blue: "青", pink: "ピンク" } as Record<HighlightColor, string>,
      highlight: (c: string) => `${c}でハイライト`,
      recolor: (c: string) => `${c}に変更`,
      note: "メモ",
      explain: "解説",
      copy: "コピー",
      remove: "ハイライトを削除",
    },
  });

  // Above the selection when there's room, else below; kept inside the window.
  const top = $derived(rect.top > 70 ? rect.top - 58 : rect.bottom + 10);
  const left = $derived(Math.min(Math.max(8, rect.left + rect.width / 2 - 170), window.innerWidth - 348));
</script>

<div class="bar glass" role="toolbar" aria-label={t.s.label} style:top="{top}px" style:left="{left}px">
  <div class="swatches">
    {#each HIGHLIGHT_COLORS as color (color)}
      <button
        type="button"
        class="swatch swatch-{color}"
        aria-pressed={current === color}
        aria-label={current ? t.s.recolor(t.s.colors[color]) : t.s.highlight(t.s.colors[color])}
        title={current ? t.s.recolor(t.s.colors[color]) : t.s.highlight(t.s.colors[color])}
        onclick={() => oncolor(color)}
      ></button>
    {/each}
  </div>
  {#if onnote}<button type="button" class="act" onclick={onnote}><Icon name="note" size={16} />{t.s.note}</button>{/if}
  {#if explain && onexplain}<button type="button" class="act" onclick={onexplain}><Icon name="sparkles" size={16} />{t.s.explain}</button>{/if}
  {#if oncopy}<button type="button" class="act icon" aria-label={t.s.copy} title={t.s.copy} onclick={oncopy}><Icon name="cards" size={16} /></button>{/if}
  {#if ondelete}<button type="button" class="act icon" aria-label={t.s.remove} title={t.s.remove} onclick={ondelete}><Icon name="trash" size={16} /></button>{/if}
</div>

<style>
  .bar {
    position: fixed;
    z-index: 70;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 5px 6px;
    border-radius: 999px;
    animation: pop 0.14s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .swatches {
    display: flex;
    gap: 4px;
    padding-right: 6px;
    margin-right: 2px;
    border-right: 1px solid rgba(10, 70, 120, 0.15);
  }
  .swatch {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 1px solid;
    cursor: pointer;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.8);
  }
  .swatch[aria-pressed="true"] {
    outline: 2px solid #0b2a45;
    outline-offset: 2px;
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    padding: 0 12px;
    border: 0;
    border-radius: 999px;
    background: transparent;
    font-weight: 600;
    font-size: 13px;
    cursor: pointer;
  }
  .act.icon {
    width: 34px;
    padding: 0;
    justify-content: center;
  }
  .act:hover {
    background: rgba(10, 120, 200, 0.1);
  }

  :global(:root[data-theme="teatime"]) {
    .swatches {
      border-right: 2px solid var(--tt-dimple);
    }
    .swatch[aria-pressed="true"] {
      outline-color: var(--tt-tea);
    }
    .act:hover {
      background: rgba(150, 100, 45, 0.14);
    }
  }
</style>

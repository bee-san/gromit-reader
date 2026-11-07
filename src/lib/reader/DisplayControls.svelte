<script lang="ts">
  import { rs } from "$lib/reader/strings";
  interface Props {
    vertical: boolean;
    furigana: boolean;
    bookmarked: boolean;
    /** Lay out for the drawer: full-width rows. */
    stacked?: boolean;
    onvertical: (vertical: boolean) => void;
    onfurigana: (furigana: boolean) => void;
    onsmaller: () => void;
    onlarger: () => void;
    onbookmark: () => void;
  }
  let { vertical, furigana, bookmarked, stacked = false, onvertical, onfurigana, onsmaller, onlarger, onbookmark }: Props =
    $props();
</script>

<div class="display" class:stacked>
  <div class="seg layout" role="group" aria-label={rs.s.textDirection}>
    <button type="button" class="gel toggle" lang="ja" aria-pressed={vertical} onclick={() => onvertical(true)}>縦書き</button>
    <button type="button" class="gel toggle" lang="ja" aria-pressed={!vertical} onclick={() => onvertical(false)}>横書き</button>
  </div>
  <div class="row">
    <button type="button" class="gel toggle furigana" aria-pressed={furigana} onclick={() => onfurigana(!furigana)}>
      <ruby lang="ja">字<rt>じ</rt></ruby>{rs.s.furigana}
    </button>
    <div class="seg" role="group" aria-label={rs.s.textSize}>
      <button type="button" class="gel" aria-label={rs.s.smaller} onclick={onsmaller}>A−</button>
      <button type="button" class="gel big" aria-label={rs.s.larger} onclick={onlarger}>A+</button>
    </div>
    <button type="button" class="gel toggle mark" aria-pressed={bookmarked} aria-label={rs.s.bookmarkPage} title={rs.s.bookmarkPage} onclick={onbookmark}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6.5 3.5h11v17L12 16.5l-5.5 4z" fill={bookmarked ? "#e2442a" : "none"} /></svg>
    </button>
  </div>
</div>

<style>
  .display,
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .stacked {
    flex-direction: column;
    align-items: stretch;
  }
  .stacked .layout .gel {
    flex: 1;
  }
  .stacked .furigana {
    flex: 1 1 auto;
  }
  .gel {
    height: 42px;
  }
  .seg .gel {
    height: 36px;
  }
  .big {
    font-size: 16px;
  }
  .furigana ruby {
    font-weight: 700;
  }
  .furigana rt {
    font-size: 9px;
  }
  .mark {
    width: 42px;
    padding: 0;
  }
  .mark svg {
    width: 20px;
    height: 20px;
    stroke: #0b2a45;
    stroke-width: 2;
    stroke-linejoin: round;
  }

  :global(:root[data-theme="teatime"]) {
    .mark svg {
      stroke: var(--tt-tea);
    }
  }
</style>

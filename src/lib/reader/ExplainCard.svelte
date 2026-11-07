<script lang="ts" module>
  type Kind = "line" | "scene" | "recap" | "vn";
  /** awayDays: a recap's days since the book was last opened. */
  export type ExplainState =
    | { kind: Kind; line: string; awayDays?: number; phase: "loading" }
    | { kind: Kind; line: string; awayDays?: number; phase: "done"; text: string }
    | { kind: Kind; line: string; awayDays?: number; phase: "error"; error: string };
</script>

<script lang="ts">
  import { strings } from "$lib/i18n.svelte";
  import Orb from "$lib/Orb.svelte";
  import Icon from "$lib/Icon.svelte";

  interface Props {
    state: ExplainState;
    lang: string;
    /** "Explain the scene so far" from a line's card, when allowed. */
    onscene?: () => void;
    onretry: () => void;
    onclose: () => void;
    /** Where it sits: the reader's bottom-right corner, or VN mode's dialogue area. */
    placement?: "corner" | "inline";
  }
  let { state, lang, onscene, onretry, onclose, placement = "corner" }: Props = $props();

  const t = strings({
    en: {
      line: "Explain this line",
      scene: "The scene so far",
      thinking: "Asking Claude…",
      thinkingScene: "Reading back through the chapter…",
      retry: "Try again",
      close: "Close explanation",
      sceneSoFar: "Explain the scene so far",
      spoilerFree: "Only uses what you've already read",
      by: "Claude, through Claude Code on this PC",
      recap: "Previously on…",
      thinkingRecap: "Looking back at where you stopped…",
      away: (days: number) => `You last opened this ${days} days ago · only what you've read`,
    },
    ja: {
      line: "この行の解説",
      scene: "ここまでのあらすじ",
      thinking: "Claudeに問い合わせ中…",
      thinkingScene: "章を読み返しています…",
      retry: "もう一度",
      close: "解説を閉じる",
      sceneSoFar: "ここまでのあらすじを見る",
      spoilerFree: "読んだところまでの内容だけを使います",
      by: "このPCのClaude Code経由のClaude",
      recap: "前回までのあらすじ",
      thinkingRecap: "前回読んだところを振り返っています…",
      away: (days: number) => `${days}日ぶりです · 読んだところまでの内容だけを使います`,
    },
  });
</script>

<section class="card glass {placement}" aria-live="polite" aria-labelledby="explain-title">
  <header>
    <Orb color="violet" icon="sparkles" size={30} />
    <div class="titles">
      <h2 id="explain-title">{state.kind === "recap" ? t.s.recap : state.kind === "scene" ? t.s.scene : t.s.line}</h2>
      <small>
        {state.kind === "recap" && state.awayDays
          ? t.s.away(state.awayDays)
          : state.kind === "scene" || state.kind === "recap"
            ? t.s.spoilerFree
            : t.s.by}
      </small>
    </div>
    <button type="button" class="icon-btn" aria-label={t.s.close} onclick={onclose}><Icon name="x" /></button>
  </header>
  {#if state.line && state.kind === "line"}
    <blockquote {lang}>{state.line}</blockquote>
  {/if}
  {#if state.phase === "loading"}
    <p class="loading">
      <span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>{state.kind === "recap"
        ? t.s.thinkingRecap
        : state.kind === "scene"
          ? t.s.thinkingScene
          : t.s.thinking}
    </p>
  {:else if state.phase === "error"}
    <p class="error" role="alert">{state.error}</p>
    <button type="button" class="gel silver small" onclick={onretry}>{t.s.retry}</button>
  {:else}
    <div class="text">{state.text}</div>
  {/if}
  {#if state.kind === "line" && onscene && state.phase !== "loading"}
    <button type="button" class="scene gel toggle small" onclick={onscene}><Icon name="bubble" size={15} />{t.s.sceneSoFar}</button>
  {/if}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px 16px;
    max-height: min(70vh, 560px);
    overflow-y: auto;
    animation: rise 0.2s ease-out;
  }
  .card.corner {
    position: fixed;
    z-index: 65;
    right: 20px;
    bottom: 76px;
    width: min(420px, calc(100% - 40px));
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .titles {
    flex: 1;
    display: flex;
    flex-direction: column;
    line-height: 1.25;
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
  }
  small {
    font-size: 12px;
    color: #31506a;
  }
  blockquote {
    margin: 0;
    padding: 8px 12px;
    border-radius: 10px;
    background: #f4f9fc;
    border: 1px solid #d6e8f4;
    font-family: var(--serif-ja);
    font-size: 16px;
    line-height: 1.7;
  }
  .text {
    white-space: pre-wrap;
    font-size: 14px;
    line-height: 1.65;
  }
  .loading {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 4px 0;
    color: #31506a;
  }
  .dots {
    display: inline-flex;
    gap: 4px;
  }
  .dots i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #8b6cf0;
    animation: blink 1s ease-in-out infinite;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }
  @keyframes blink {
    50% {
      opacity: 0.25;
    }
  }
  .error {
    margin: 0;
    color: #7a1f0c;
  }
  .scene {
    align-self: flex-start;
  }

  :global(:root[data-theme="teatime"]) {
    small,
    .loading {
      color: var(--tt-milky);
    }
    blockquote {
      background: #fff8e8;
      border: 2px solid var(--tt-dimple);
    }
    .dots i {
      background: var(--tt-jam);
    }
    .error {
      color: var(--tt-jam-deep);
    }
  }
</style>

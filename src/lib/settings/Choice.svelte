<script lang="ts" generics="T extends string">
  interface Props {
    name: string;
    value: T;
    options: { value: T; label: string; sub?: string; lang?: string }[];
    onchange: (value: T) => void;
  }
  let { name, value, options, onchange }: Props = $props();
</script>

<div class="choices">
  {#each options as o (o.value)}
    <label class="choice" class:on={value === o.value}>
      <input type="radio" {name} value={o.value} checked={value === o.value} onchange={() => onchange(o.value)} />
      <span class="words">
        <b lang={o.lang}>{o.label}</b>
        {#if o.sub}<small>{o.sub}</small>{/if}
      </span>
    </label>
  {/each}
</div>

<style>
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .choice {
    flex: 1 1 140px;
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 8px 12px;
    border-radius: 12px;
    cursor: pointer;
    background: rgba(255, 255, 255, 0.6);
    border: 1px solid rgba(170, 205, 228, 0.9);
  }
  .choice:hover {
    background: rgba(255, 255, 255, 0.85);
  }
  .choice.on {
    background: linear-gradient(180deg, #f2fbff 0%, #c9ecfd 48%, #94d7f7 52%, #bfe9fc 100%);
    border-color: #4ea7d8;
  }
  input {
    flex: none;
    width: 20px;
    height: 20px;
    margin: 0;
    accent-color: #1a8fd6;
  }
  .words {
    display: flex;
    flex-direction: column;
    line-height: 1.3;
  }
  small {
    font-size: 12px;
    color: #31506a;
  }

  :global(:root[data-theme="teatime"]) {
    .choice {
      border-radius: 14px;
      background: var(--tt-oat);
      border: 2px solid #d6b77b;
    }
    .choice:hover {
      background: #f6e6c2;
    }
    .choice.on {
      background: #f1dcae;
      border-color: var(--tt-moss);
      box-shadow: inset 0 2px 4px rgba(120, 80, 30, 0.2);
    }
    input {
      accent-color: var(--tt-moss);
    }
    small {
      color: var(--tt-milky);
    }
  }
</style>

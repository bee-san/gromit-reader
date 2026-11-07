<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    sub?: string;
    disabled?: boolean;
    onchange: (checked: boolean) => void;
  }
  let { checked, label, sub = "", disabled = false, onchange }: Props = $props();
</script>

<label class="sw" class:disabled>
  <input type="checkbox" {checked} {disabled} onchange={(e) => onchange(e.currentTarget.checked)} />
  <span class="track" aria-hidden="true"><span class="knob"></span></span>
  <span class="words">
    <span>{label}</span>
    {#if sub}<small>{sub}</small>{/if}
  </span>
</label>

<style>
  .sw {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    cursor: pointer;
  }
  .sw.disabled {
    opacity: 0.55;
    cursor: default;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
  }
  .track {
    position: relative;
    flex: none;
    width: 46px;
    height: 24px;
    border-radius: 999px;
    background: linear-gradient(180deg, #cfd9e2, #eef3f7);
    border: 1px solid #93a9bb;
    box-shadow: inset 0 1px 2px rgba(0, 40, 80, 0.18);
    transition: background 0.2s ease;
  }
  input:checked + .track {
    background: linear-gradient(180deg, #bff0a0 0%, #6fd544 46%, #36b21f 54%, #63d43f 100%);
    border-color: #3f8f20;
  }
  input:focus-visible + .track {
    outline: 3px solid var(--accent);
    outline-offset: 2px;
  }
  .knob {
    position: absolute;
    top: 1px;
    left: 1px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: radial-gradient(circle at 50% 30%, #ffffff, #dfe8ef 60%, #b8c8d6);
    box-shadow: 0 1px 3px rgba(0, 30, 60, 0.35);
    transition: left 0.2s ease;
  }
  input:checked + .track .knob {
    left: 23px;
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

  /* Teatime: a dimple that fills with ribbed knitting, and a cream button. */
  :global(:root[data-theme="teatime"]) {
    .track {
      width: 48px;
      height: 26px;
      background: var(--tt-dimple);
      border: 2px solid #d6b77b;
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.3);
    }
    input:checked + .track {
      background: var(--tt-rib);
      border-color: var(--tt-moss-deep);
    }
    .knob {
      background: #fff4da;
      box-shadow: 0 2px 0 rgba(60, 30, 8, 0.3);
    }
    input:checked + .track .knob {
      left: 22px;
    }
    small {
      color: var(--tt-milky);
    }
  }
</style>

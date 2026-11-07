<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { ui } from "$lib/ui.svelte";

  const win = getCurrentWindow();
</script>

<!-- Our own title bar (the window has no Windows frame). Dragging works on
     anything marked data-tauri-drag-region; double-click maximises. -->
<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    <span class="orb" aria-hidden="true"></span>
    <b data-tauri-drag-region>Gromit Reader</b>
    {#if ui.title}<span class="doc" lang="ja" data-tauri-drag-region>— {ui.title}</span>{/if}
  </div>
  <div class="controls">
    <button type="button" class="ctl" aria-label="Minimise" onclick={() => win.minimize()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1 7.5h8" /></svg>
    </button>
    <button type="button" class="ctl" aria-label="Maximise" onclick={() => win.toggleMaximize()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7" rx="1" /></svg>
    </button>
    <button type="button" class="ctl close" aria-label="Close" onclick={() => win.close()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6" /></svg>
    </button>
  </div>
</header>

<style>
  .titlebar {
    position: relative;
    z-index: 10;
    display: flex;
    align-items: center;
    height: 40px;
    padding-left: 14px;
    background: var(--bar);
    border-bottom: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 1px 0 rgba(4, 70, 124, 0.16), 0 6px 18px rgba(4, 70, 124, 0.1);
    backdrop-filter: blur(22px) saturate(1.6);
    user-select: none;
  }
  .brand {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    height: 100%;
    font-family: var(--round);
    font-size: 15px;
  }
  .brand b {
    font-weight: 800;
    color: #063f6b;
    letter-spacing: 0.01em;
  }
  .doc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-soft);
    font-family: var(--ui);
    font-weight: 600;
  }
  .orb {
    width: 20px;
    height: 20px;
    flex: none;
    border-radius: 50%;
    background: radial-gradient(circle at 35% 28%, #ffffff 0 14%, #9ce2ff 30%, #1593d8 70%, #0a5f9e);
    box-shadow: 0 1px 3px rgba(3, 58, 104, 0.4), inset 0 -2px 4px rgba(0, 40, 80, 0.3);
  }
  .controls {
    display: flex;
    gap: 6px;
    padding: 0 8px;
  }
  .ctl {
    width: 34px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    cursor: pointer;
    background: var(--gel-silver);
    border: 1px solid rgba(47, 143, 198, 0.45);
    box-shadow: inset 0 1px 0 #ffffff;
  }
  .ctl:hover {
    filter: brightness(1.06) saturate(1.2);
  }
  .ctl.close {
    width: 44px;
    background: var(--gel-red);
    border-color: #9c2a14;
  }
  .ctl svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: #0b2a45;
    stroke-width: 1.4;
    stroke-linecap: round;
  }
  .ctl.close svg {
    stroke: #ffffff;
    stroke-width: 1.8;
  }
</style>

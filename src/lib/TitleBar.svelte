<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { ui } from "$lib/ui.svelte";
  import { tr, ago, i18n } from "$lib/i18n.svelte";
  import { settings, setSetting } from "$lib/settings.svelte";
  import { status, syncConfigured } from "$lib/status.svelte";
  import Icon from "$lib/Icon.svelte";
  import { theme } from "$lib/theme.svelte";

  const win = getCurrentWindow();
  // Re-render "Synced 2 min ago" every half minute.
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });
  const syncLabel = $derived(
    status.sync.state === "syncing"
      ? tr.s.syncing
      : settings["sync.lastAt"]
        ? tr.s.syncedAgo(ago(settings["sync.lastAt"], now))
        : tr.s.notSyncedYet,
  );
</script>

<!-- Our own title bar (the window has no Windows frame). Dragging works on
     anything marked data-tauri-drag-region; double-click maximises. -->
<header class="titlebar" data-tauri-drag-region>
  <div class="brand" data-tauri-drag-region>
    {#if theme.current === "teatime"}
      <svg class="cup" viewBox="0 0 32 32" aria-hidden="true">
        <path class="steam" d="M12 9c-2-2.5 2-3.5 0-6" />
        <path class="steam late" d="M18 9c-2-2.5 2-3.5 0-6" />
        <ellipse cx="15" cy="27.5" rx="12.5" ry="3" fill="#f3e3bf" stroke="#4a2a12" stroke-width="1.4" />
        <path d="M25 15c4.5 0 4.5 6.5-1 6.5" fill="none" stroke="#fff8e8" stroke-width="2.4" />
        <path d="M4.5 12.5h21v4a10.5 9.5 0 0 1-21 0z" fill="#fff8e8" stroke="#4a2a12" stroke-width="1.4" />
        <path d="M4.8 17h20.4" stroke="#b8432f" stroke-width="2.4" />
        <ellipse cx="15" cy="12.5" rx="10.5" ry="1.9" fill="#9c5b2e" stroke="#4a2a12" stroke-width="1.2" />
      </svg>
    {:else}
      <span class="orb" aria-hidden="true">
        <span class="gloss"></span>
        <Icon name="book-open" size={19} stroke="#ffffff" />
      </span>
    {/if}
    <b data-tauri-drag-region>{tr.s.appName}</b>
    {#if ui.title}<span class="doc" lang="ja" data-tauri-drag-region>— {ui.title}</span>{/if}
  </div>

  {#if !ui.title}
    <label class="search">
      <Icon name="search" size={17} stroke="#31506a" />
      <span class="sr">{tr.s.searchLabel}</span>
      <input type="search" bind:value={ui.search} placeholder={tr.s.search} />
    </label>
  {/if}

  <div class="right" data-tauri-drag-region>
    {#if syncConfigured()}
      <span class="sync" class:error={status.sync.state === "error"} title={status.sync.error || syncLabel}>
        <span class="led" aria-hidden="true"></span>{syncLabel}
      </span>
    {/if}
    <div class="seg lang" role="group" aria-label={tr.s.interfaceLanguage}>
      <button type="button" class="gel toggle" aria-pressed={i18n.lang === "en"} onclick={() => setSetting("ui.lang", "en")}>EN</button>
      <button type="button" class="gel toggle" lang="ja" aria-pressed={i18n.lang === "ja"} onclick={() => setSetting("ui.lang", "ja")}>日本語</button>
    </div>
    <div class="caption">
      <button type="button" class="cap min" aria-label={tr.s.minimize} title={tr.s.minimize} onclick={() => win.minimize()}>
        <span><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 7.5h7" /></svg></span>
      </button>
      <button type="button" class="cap max" aria-label={tr.s.maximize} title={tr.s.maximize} onclick={() => win.toggleMaximize()}>
        <span><svg viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7" rx="1" /></svg></span>
      </button>
      <button type="button" class="cap close" aria-label={tr.s.close} title={tr.s.close} onclick={() => win.close()}>
        <span><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 2l6 6M8 2l-6 6" /></svg></span>
      </button>
    </div>
  </div>
</header>

<style>
  .titlebar {
    position: relative;
    z-index: 10;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 16px;
    min-height: 56px;
    padding: 6px 0 6px 16px;
    background: var(--bar);
    border-bottom: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 1px 0 rgba(4, 70, 124, 0.16), 0 6px 18px rgba(4, 70, 124, 0.1);
    backdrop-filter: blur(22px) saturate(1.6);
    user-select: none;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    font-family: var(--round);
  }
  .brand b {
    font-size: 19px;
    font-weight: 700;
    color: #063f6b;
    white-space: nowrap;
  }
  .doc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--ui);
    font-size: 15px;
    font-weight: 600;
    color: var(--ink-soft);
  }
  .orb {
    position: relative;
    flex: none;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: radial-gradient(circle at 50% 118%, #9af3ff 0%, #18aee8 46%, #0563a6 100%);
    border: 1px solid #04558f;
    box-shadow: 0 2px 5px rgba(3, 58, 104, 0.35);
  }
  .orb .gloss {
    position: absolute;
    left: 4px;
    right: 4px;
    top: 2px;
    height: 46%;
    border-radius: 999px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.95), rgba(255, 255, 255, 0.12));
  }
  .orb :global(svg) {
    position: relative;
  }
  .search {
    flex: 1 1 240px;
    max-width: 520px;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 14px;
    border-radius: 999px;
    background: linear-gradient(180deg, #ffffff, #f0f8fd);
    border: 1px solid #9cc8e4;
    box-shadow: inset 0 1px 3px rgba(0, 50, 90, 0.12);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    font: inherit;
    color: var(--ink);
    outline: none;
  }
  .search:focus-within {
    outline: 3px solid var(--accent);
    outline-offset: 1px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
  .right {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 12px;
    align-self: stretch;
  }
  .sync {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 600;
    color: #183f0a;
    background: linear-gradient(180deg, #ffffff, #e6f5fd);
    border: 1px solid #a9d5ee;
    white-space: nowrap;
  }
  .led {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: radial-gradient(circle at 40% 35%, #eaffcf 0%, #52c726 55%, #2a8c10 100%);
    box-shadow: 0 0 6px rgba(82, 199, 38, 0.85);
  }
  .sync.error .led {
    background: radial-gradient(circle at 40% 35%, #fff4cc 0%, #f2b524 55%, #b77a06 100%);
    box-shadow: 0 0 6px rgba(242, 181, 36, 0.8);
  }
  .lang .gel {
    height: 32px;
    min-width: 44px;
    padding: 0 12px;
  }
  .caption {
    align-self: flex-start;
    margin-top: -6px;
    display: flex;
  }
  .cap {
    height: 44px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
    display: flex;
    align-items: flex-start;
  }
  .cap span {
    display: grid;
    place-items: center;
    width: 100%;
    height: 26px;
    border: 1px solid rgba(28, 64, 100, 0.5);
    border-top: 0;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.92) 0%, rgba(226, 239, 250, 0.8) 50%, rgba(188, 213, 237, 0.8) 51%, rgba(219, 236, 250, 0.9) 100%);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.8);
  }
  .cap.min,
  .cap.max {
    width: 44px;
  }
  .cap.min span {
    border-bottom-left-radius: 7px;
  }
  .cap.max span {
    border-left: 0;
  }
  .cap.close {
    width: 58px;
  }
  .cap.close span {
    border-left: 0;
    border-bottom-right-radius: 7px;
    background: linear-gradient(180deg, #f7c6ba 0%, #e8806a 50%, #cf3d22 51%, #ea6f52 100%);
    border-color: #7e2210;
  }
  .cap:hover span {
    filter: brightness(1.08) saturate(1.2);
  }
  .cap svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: #0b2a45;
    stroke-width: 1.5;
    stroke-linecap: round;
  }
  .cap.close svg {
    stroke: #ffffff;
    stroke-width: 1.8;
  }

  /* Teatime: a band of moss-green knitting with a ribbed hem. */
  .cup {
    flex: none;
    width: 34px;
    height: 34px;
    overflow: visible;
  }
  .steam {
    fill: none;
    stroke: #fff4da;
    stroke-width: 1.8;
    stroke-linecap: round;
    animation: steam 3.2s ease-in-out infinite;
  }
  .steam.late {
    animation-delay: 1.5s;
  }
  @keyframes steam {
    0% {
      transform: translateY(3px);
      opacity: 0;
    }
    40% {
      opacity: 0.9;
    }
    100% {
      transform: translateY(-5px);
      opacity: 0;
    }
  }
  :global(:root[data-theme="teatime"]) {
    .titlebar {
      padding-bottom: 14px;
      background:
        linear-gradient(180deg, rgba(255, 255, 255, 0.1), rgba(0, 0, 0, 0.14)),
        var(--tt-knit);
      border-bottom: 0;
      box-shadow: 0 4px 0 rgba(40, 24, 8, 0.28), 0 10px 20px rgba(40, 24, 8, 0.22);
      backdrop-filter: none;
    }
    .titlebar::after {
      content: "";
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      height: 8px;
      background: var(--tt-rib);
      box-shadow: inset 0 2px 0 rgba(0, 0, 0, 0.2);
      pointer-events: none;
    }
    .brand b {
      font-size: 21px;
      font-weight: 800;
      color: #fff4da;
      text-shadow: 0 2px 0 rgba(30, 20, 5, 0.4);
    }
    .doc {
      color: #eaf0c8;
      text-shadow: 0 1px 0 rgba(0, 0, 0, 0.3);
    }
    .search {
      height: 38px;
      border: 2px solid var(--tt-moss-deep);
      background: #fff8e8;
      box-shadow: inset 0 2px 3px rgba(60, 30, 10, 0.22);
    }
    .search :global(svg) {
      stroke: var(--tt-milky);
    }
    .sync {
      color: var(--tt-tea);
      background: var(--tt-custard);
      border: 2px solid var(--tt-moss-deep);
      font-weight: 800;
    }
    .led {
      background: radial-gradient(circle at 35% 30%, #f4fbe0, #7dae3e 50%, #3f611e);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .sync.error .led {
      background: radial-gradient(circle at 35% 30%, #fff6d6, #e9b44c 50%, #9a6a12);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .lang {
      background: rgba(25, 40, 8, 0.5);
      box-shadow: inset 0 2px 3px rgba(0, 0, 0, 0.3);
    }
    .lang .gel:not([aria-pressed="true"]) {
      color: #fff4da;
    }
    .lang .gel[aria-pressed="true"] {
      --clay: #fff4da;
      --clay-edge: #fff4da;
      color: var(--tt-tea);
    }
    .caption {
      align-self: center;
      margin: 0 10px 0 0;
      gap: 6px;
    }
    .cap {
      height: 32px;
      align-items: center;
    }
    .cap.min,
    .cap.max {
      width: 38px;
    }
    .cap.close {
      width: 48px;
    }
    .cap span {
      height: 28px;
      border: 2px solid var(--tt-moss-deep);
      border-radius: 9px;
      background: var(--tt-oat);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.6), 0 2px 0 var(--tt-moss-deep);
    }
    .cap.close span {
      border: 2px solid var(--tt-jam-deep);
      border-radius: 9px;
      background: var(--tt-jam);
      box-shadow: inset 0 2px 0 rgba(255, 255, 255, 0.3), 0 2px 0 var(--tt-jam-deep);
    }
    .cap:active span {
      transform: translateY(2px);
      box-shadow: none;
    }
    .cap svg {
      stroke: var(--tt-tea);
      stroke-width: 1.8;
    }
    .cap.close svg {
      stroke: #fff4da;
    }
  }
</style>

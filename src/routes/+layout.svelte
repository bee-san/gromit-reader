<script lang="ts">
  import "@fontsource-variable/fraunces/full.css";
  import "@fontsource-variable/nunito";
  import "$lib/aero.css";
  import "$lib/teatime.css";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Sky from "$lib/Sky.svelte";
  import Parlour from "$lib/Parlour.svelte";
  import TitleBar from "$lib/TitleBar.svelte";
  import { theme, applyTheme } from "$lib/theme.svelte";
  import { api } from "$lib/api";
  import { ui } from "$lib/ui.svelte";
  import { i18n } from "$lib/i18n.svelte";
  import { loadSettings } from "$lib/settings.svelte";
  import { refreshHachidori } from "$lib/status.svelte";
  import { settings } from "$lib/settings.svelte";
  import { updates, checkForUpdates, installUpdate } from "$lib/updates.svelte";
  import { strings } from "$lib/i18n.svelte";

  const u = strings({
    en: { ready: (v: string) => `Gromit Reader ${v} is ready`, install: "Install and restart", later: "Later", downloading: (p: number) => `Downloading · ${p}%` },
    ja: { ready: (v: string) => `Gromit Reader ${v}を利用できます`, install: "インストールして再起動", later: "後で", downloading: (p: number) => `ダウンロード中 · ${p}%` },
  });

  let { children } = $props();
  let ready = $state(false);

  // The interface language decides the page's language too (for fonts and screen readers).
  $effect(() => {
    document.documentElement.lang = i18n.lang;
  });

  // Until settings load, the theme last used on this computer shows (theme.svelte.ts).
  $effect(() => {
    if (ready) applyTheme(settings["ui.theme"] === "aero" ? "aero" : "teatime");
  });

  /**
   * Hachidori's link buttons, in overlay mode, ask the host page to open their
   * URL (docs/overlay-mode.md in Hachidori). Only plain web links go to the
   * system browser.
   */
  function onOpenExternal(event: Event) {
    const detail = (event as CustomEvent).detail;
    const requestId = detail?.requestId;
    if (typeof requestId !== "string") return;
    const reply = (ok: boolean, error?: string) =>
      window.dispatchEvent(
        new CustomEvent("hachidori-open-external-result", { detail: error ? { requestId, ok, error } : { requestId, ok } }),
      );
    let url: URL;
    try {
      url = new URL(String(detail.url));
    } catch {
      reply(false, "That link is not a valid URL.");
      return;
    }
    if ((url.protocol !== "https:" && url.protocol !== "http:") || url.username || url.password) {
      reply(false, "Gromit Reader only opens web links.");
      return;
    }
    openUrl(url.href).then(
      () => reply(true),
      (e) => reply(false, String(e)),
    );
  }

  onMount(() => {
    // Start Hachidori's engine once this page is up: by then WebView2 has
    // loaded the extension, so its page can open.
    loadSettings().finally(() => {
      ready = true;
      // A quiet look for a new version, a few seconds after starting.
      if (settings["updates.check"]) setTimeout(checkForUpdates, 5000);
    });
    const timer = setTimeout(() => {
      api
        .hachidoriStart()
        .catch((e) => console.error("Hachidori engine:", e))
        .finally(refreshHachidori);
    }, 800);
    window.addEventListener("hachidori-open-external", onOpenExternal);
    // A book opened from Explorer while the app runs (the single-instance
    // plugin passes it on): whatever is showing, the Library opens it.
    let stopOpen: (() => void) | undefined;
    listen<string[]>("open-files", (e) => {
      ui.openFiles = [...ui.openFiles, ...e.payload];
      if (page.url.pathname !== "/") goto("/");
    })
      .then((u) => (stopOpen = u))
      .catch(() => {});
    return () => {
      clearTimeout(timer);
      stopOpen?.();
      window.removeEventListener("hachidori-open-external", onOpenExternal);
    };
  });
</script>

<!-- Full screen covers the backdrop, and leaving it in costs: Chromium kept
     repainting the parlour's grain under Hachidori's pop-up as it moved. -->
{#if !ui.focus}
  {#if theme.current === "teatime"}<Parlour />{:else}<Sky />{/if}
{/if}
<div class="shell">
  {#if !ui.focus}
    <TitleBar />
  {/if}
  {#if updates.available && !updates.dismissed && !ui.focus}
    <div class="update" role="status">
      <b>{u.s.ready(updates.available.version)}</b>
      {#if updates.installing}
        <span>{u.s.downloading(Math.round(updates.progress * 100))}</span>
      {:else}
        <button type="button" class="gel green small" onclick={installUpdate}>{u.s.install}</button>
        <button type="button" class="gel small" onclick={() => (updates.dismissed = true)}>{u.s.later}</button>
      {/if}
    </div>
  {/if}
  <main>{#if ready}{@render children()}{/if}</main>
</div>

<style>
  .shell {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    height: 100vh;
  }
  .update {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 10px 16px 0;
    padding: 8px 10px 8px 16px;
    border-radius: 14px;
    background: linear-gradient(180deg, rgba(240, 255, 225, 0.95), rgba(214, 245, 190, 0.9));
    border: 1px solid #8fd05a;
    box-shadow: 0 8px 20px rgba(47, 138, 18, 0.18);
    color: #1d4d0b;
  }
  .update b {
    margin-right: auto;
  }
  main {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  :global(:root[data-theme="teatime"]) {
    .update {
      border-radius: 18px;
      background: var(--tt-custard);
      border: 2px solid var(--tt-biscuit);
      box-shadow: var(--tt-clay-shadow);
      color: var(--tt-tea);
    }
  }
</style>

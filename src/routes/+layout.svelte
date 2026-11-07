<script lang="ts">
  import "$lib/aero.css";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { listen } from "@tauri-apps/api/event";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import Sky from "$lib/Sky.svelte";
  import TitleBar from "$lib/TitleBar.svelte";
  import { api } from "$lib/api";
  import { ui } from "$lib/ui.svelte";
  import { i18n } from "$lib/i18n.svelte";
  import { loadSettings } from "$lib/settings.svelte";
  import { refreshHachidori } from "$lib/status.svelte";

  let { children } = $props();
  let ready = $state(false);

  // The interface language decides the page's language too (for fonts and screen readers).
  $effect(() => {
    document.documentElement.lang = i18n.lang;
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
    loadSettings().finally(() => (ready = true));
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

<Sky />
<div class="shell">
  {#if !ui.focus}
    <TitleBar />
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
  main {
    position: relative;
    flex: 1;
    min-height: 0;
  }
</style>

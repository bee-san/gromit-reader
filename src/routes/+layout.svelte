<script lang="ts">
  import "$lib/aero.css";
  import { onMount } from "svelte";
  import Sky from "$lib/Sky.svelte";
  import TitleBar from "$lib/TitleBar.svelte";
  import { api } from "$lib/api";
  import { ui } from "$lib/ui.svelte";

  let { children } = $props();

  onMount(() => {
    // Start Hachidori's engine once this page is up: by then WebView2 has
    // loaded the extension, so its page can open.
    const timer = setTimeout(() => {
      api.hachidoriStart().catch((e) => console.error("Hachidori engine:", e));
    }, 800);
    return () => clearTimeout(timer);
  });
</script>

<Sky />
<div class="shell">
  {#if !ui.focus}
    <TitleBar />
  {/if}
  <main>{@render children()}</main>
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

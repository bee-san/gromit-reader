<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type HachidoriInfo, type HostStatus } from "$lib/api";
  import { setSetting } from "$lib/settings.svelte";

  let info = $state<HachidoriInfo | null>(null);
  let open = $state(false);
  let error = $state("");

  type Tone = "good" | "wait" | "bad";

  const view = $derived.by((): { tone: Tone; label: string; about: string } => {
    if (!info) return { tone: "wait", label: "Hachidori", about: "" };
    if (!info.supported) {
      return {
        tone: "wait",
        label: "Hachidori: Windows only",
        about: "Hachidori runs inside WebView2, so pop-ups only work in the Windows app.",
      };
    }
    if (!info.prepared) {
      return {
        tone: "bad",
        label: "Hachidori not set up",
        about: "This build has no Hachidori. Run npm run prepare:hachidori, then restart Gromit Reader.",
      };
    }
    const s: HostStatus | null = info.status;
    const name = s?.host || "your browser";
    switch (s?.state) {
      case "linked":
        return { tone: "good", label: "Hachidori · linked", about: `Using the dictionaries and settings from Hachidori in ${name}.` };
      case "connecting":
        return {
          tone: "wait",
          label: "Hachidori · reconnecting",
          about: `Linked to Hachidori in ${name}, but it isn't reachable right now. Look-ups work again once Anki and that browser are open.`,
        };
      case "standalone":
        return { tone: "good", label: `Hachidori ${info.version ?? ""}`, about: "Using Gromit Reader's own Hachidori and its dictionaries." };
      case "link-failed":
        return {
          tone: "wait",
          label: "Hachidori · not linked yet",
          about: "Couldn't reach the Hachidori in your browser. It keeps trying, so opening Anki is enough.",
        };
      case "error":
        return { tone: "bad", label: "Hachidori · error", about: "Hachidori's engine didn't start." };
      default:
        return { tone: "wait", label: "Hachidori · starting", about: "Starting Hachidori's dictionary engine…" };
    }
  });

  async function refresh() {
    try {
      info = await api.hachidoriInfo();
    } catch (e) {
      error = String(e);
    }
  }

  async function setLink(link: boolean) {
    error = "";
    await setSetting("hachidori.link", link);
    await restart();
  }

  async function restart() {
    error = "";
    try {
      await api.hachidoriStart();
    } catch (e) {
      error = String(e);
    }
    await refresh();
  }

  async function settings() {
    error = "";
    try {
      await api.openHachidoriSettings();
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    refresh();
    const stop = listen<HostStatus>("hachidori-status", (event) => {
      if (info) info.status = event.payload;
    });
    return () => {
      stop.then((f) => f());
    };
  });
</script>

<div class="hachidori">
  <button type="button" class="chip" aria-expanded={open} onclick={() => (open = !open)} title={view.about}>
    <span class="dot {view.tone}"></span>{view.label}
  </button>
  {#if open && info}
    <button type="button" class="scrim" aria-label="Close" onclick={() => (open = false)}></button>
    <div class="pop glass" role="dialog" aria-label="Hachidori">
      <b>Hachidori {info.version ?? ""}</b>
      <p>{view.about}</p>
      {#if info.status?.detail && info.status.state !== "standalone"}
        <p class="detail">{info.status.detail}</p>
      {/if}
      {#if info.supported && info.prepared}
        <label class="link">
          <input type="checkbox" checked={info.link} onchange={(e) => setLink(e.currentTarget.checked)} />
          <span>
            Use the dictionaries from Hachidori in my browser
            <small>Needs Anki open with the Hachidori Relay add-on, which Hachidori's Settings → Sharing offers to download.</small>
          </span>
        </label>
        <div class="actions">
          <button type="button" class="gel silver small" onclick={restart}>Restart Hachidori</button>
          <button type="button" class="gel silver small" onclick={settings}>Hachidori settings</button>
        </div>
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .hachidori {
    position: relative;
  }
  .chip {
    cursor: pointer;
    font: inherit;
    font-size: 12px;
    font-weight: 600;
  }
  .chip:hover {
    background: rgba(255, 255, 255, 0.85);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .dot.good {
    background: radial-gradient(circle at 35% 30%, #ffffff, #4cc24a 45%, #1f7d1d);
  }
  .dot.wait {
    background: radial-gradient(circle at 35% 30%, #ffffff, #f0b43c 45%, #b06f00);
  }
  .dot.bad {
    background: radial-gradient(circle at 35% 30%, #ffffff, #ef6a4c 45%, #a0260f);
  }
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 30;
    border: 0;
    background: transparent;
    cursor: default;
  }
  .pop {
    position: absolute;
    z-index: 31;
    top: calc(100% + 8px);
    right: 0;
    width: 340px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    font-size: 13px;
  }
  .pop p {
    margin: 0;
    color: var(--ink-soft);
  }
  .detail {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  .link {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    cursor: pointer;
  }
  .link input {
    margin-top: 3px;
  }
  .link small {
    display: block;
    margin-top: 2px;
    color: var(--ink-soft);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .error {
    color: #7a1f0c;
  }
</style>

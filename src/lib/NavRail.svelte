<script lang="ts" module>
  export type Section = "library" | "mokuro" | "highlights" | "insights" | "settings";
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { readHref } from "$lib/books";
  import { api, bookUrl, type Book } from "$lib/api";
  import { tr, ago, strings } from "$lib/i18n.svelte";
  import { status, syncNow, syncConfigured, deviceSummaries, hachidoriTone, refreshAnki, refreshDevices, refreshHachidori } from "$lib/status.svelte";
  import Orb, { type OrbColor } from "$lib/Orb.svelte";
  import Icon from "$lib/Icon.svelte";

  interface Props {
    current: Section;
    /** "wide": labelled links; "icons": a narrow rail of icons (Insights). */
    variant?: "wide" | "icons";
    connections?: boolean;
    devices?: boolean;
  }
  let { current, variant = "wide", connections = false, devices = false }: Props = $props();

  const local = strings({
    en: {
      linked: (host: string) => `Linked${host ? ` to ${host}` : ""} · relay on :8771`,
      standalone: "Gromit's own dictionaries",
      connecting: "Reconnecting…",
      notLinked: "Not linked: waiting for your browser",
      starting: "Starting…",
      error: "Engine didn't start",
      windowsOnly: "Windows only",
      notSetUp: "Not set up",
      vnMode: "VN mode",
      mangaOcr: "Manga · OCR",
      pdfOcr: "PDF · OCR",
    },
    ja: {
      linked: (host: string) => `${host ? `${host}と` : ""}連携中 · リレー :8771`,
      standalone: "Gromitの辞書を使用",
      connecting: "再接続中…",
      notLinked: "未連携: ブラウザを待っています",
      starting: "起動中…",
      error: "エンジンが起動しません",
      windowsOnly: "Windows専用",
      notSetUp: "未設定",
      vnMode: "VNモード",
      mangaOcr: "漫画 · OCR",
      pdfOcr: "PDF · OCR",
    },
  });

  const links: { id: Section; href: string; color: OrbColor; icon: string; label: () => string }[] = [
    { id: "library", href: "/", color: "blue", icon: "books", label: () => tr.s.library },
    { id: "mokuro", href: "/mokuro", color: "lime", icon: "cloud", label: () => tr.s.mokuro },
    { id: "highlights", href: "/highlights", color: "amber", icon: "highlighter", label: () => tr.s.highlights },
    { id: "insights", href: "/insights", color: "teal", icon: "bars", label: () => tr.s.insights },
    { id: "settings", href: "/settings", color: "silver", icon: "sync", label: () => tr.s.settings },
  ];

  let recent = $state<Book[]>([]);
  let now = $state(Date.now());

  function sub(book: Book): string {
    if (book.format === "comic") return local.s.mangaOcr;
    if (book.format === "pdf") return local.s.pdfOcr;
    return `${Math.round(book.progress * 100)}%`;
  }

  const hachidoriText = $derived.by(() => {
    const h = status.hachidori;
    if (!h) return "";
    if (!h.supported) return local.s.windowsOnly;
    if (!h.prepared) return local.s.notSetUp;
    switch (h.status?.state) {
      case "linked":
        return local.s.linked(h.status.host);
      case "standalone":
        return local.s.standalone;
      case "connecting":
        return local.s.connecting;
      case "link-failed":
        return local.s.notLinked;
      case "error":
        return local.s.error;
      default:
        return local.s.starting;
    }
  });

  onMount(() => {
    api
      .listBooks()
      .then((books) => (recent = books.filter((b) => b.lastOpenedAt).slice(0, 3)))
      .catch(() => {});
    if (connections) {
      refreshHachidori();
      refreshAnki();
    }
    if (devices) refreshDevices();
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });
</script>

<nav class="rail glass {variant}" aria-label={tr.s.navLabel}>
  <ul class="links">
    {#each links as link (link.id)}
      <li>
        <a href={link.href} aria-current={current === link.id ? "page" : undefined} title={link.label()} aria-label={variant === "icons" ? link.label() : undefined}>
          <Orb color={link.color} icon={link.icon} size={variant === "icons" ? 34 : 30} />
          {#if variant === "wide"}<span>{link.label()}</span>{/if}
        </a>
      </li>
    {/each}
  </ul>

  {#if recent.length}
    {#if variant === "wide"}
      <div class="section">
        <span class="eyebrow">{tr.s.readingNow}</span>
        {#each recent as book (book.id)}
          <a class="recent" href={readHref(book)}>
            <span class="mini">
              {#if book.cover}<img src={bookUrl(book.id, book.cover)} alt="" loading="lazy" />{/if}
            </span>
            <span class="text">
              <b lang={book.language}>{book.title}</b>
              <small>{sub(book)}</small>
            </span>
          </a>
        {/each}
      </div>
    {:else}
      <span class="divider" aria-hidden="true"></span>
      {#each recent as book (book.id)}
        <a class="cover-link" href={readHref(book)} title={book.title} aria-label={book.title}>
          {#if book.cover}<img src={bookUrl(book.id, book.cover)} alt="" loading="lazy" />{/if}
        </a>
      {/each}
    {/if}
  {/if}

  {#if variant === "wide" && (connections || devices)}
    <div class="bottom">
      {#if connections}
        <div class="box">
          <span class="eyebrow">{tr.s.connections}</span>
          <div class="row">
            <span class="led {hachidoriTone(status.hachidori)}"></span>
            <span class="text"><b>{tr.s.hachidori}</b><small>{hachidoriText}</small></span>
          </div>
          <div class="row">
            <span class="led {status.anki?.available ? 'good' : 'wait'}"></span>
            <span class="text">
              <b>{tr.s.ankiConnect}</b>
              <small>{status.anki ? (status.anki.available ? tr.s.ankiReady(status.anki.version) : tr.s.ankiOff) : "…"}</small>
            </span>
          </div>
        </div>
      {/if}
      {#if devices}
        <div class="box">
          <span class="eyebrow with-icon"><Icon name="sync" size={14} />{tr.s.syncDevices}</span>
          {#if !syncConfigured()}
            <p class="quiet">{tr.s.syncNotSetUp}</p>
            <a class="gel silver small full" href="/settings">{tr.s.setUpSync}</a>
          {:else}
            {#each deviceSummaries(status.devices) as d (d.device)}
              <div class="row">
                <Icon name="ereader" size={18} stroke="#0b2a45" />
                <span class="text"><b>{d.device}</b><small>{tr.s.syncedAgo(ago(d.at, now))}</small></span>
              </div>
            {:else}
              <p class="quiet">{tr.s.noDevicesYet}</p>
            {/each}
            {#if status.sync.state === "error"}<p class="error" role="alert">{status.sync.error}</p>{/if}
            <button type="button" class="gel full" disabled={status.sync.state === "syncing"} onclick={syncNow}>
              <Icon name="sync" size={16} />
              {status.sync.state === "syncing" ? tr.s.syncing : status.sync.state === "done" ? tr.s.upToDate : tr.s.syncNow}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  {/if}
</nav>

<style>
  .rail {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.76), rgba(255, 255, 255, 0.52));
  }
  .rail.wide {
    flex: 1 1 240px;
  }
  .rail.icons {
    flex: 0 0 76px;
    align-items: center;
  }
  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .links a {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 48px;
    padding: 6px 10px;
    border-radius: 12px;
    border: 1px solid transparent;
    color: var(--ink);
    text-decoration: none;
    font-weight: 600;
    transition: background-color 0.15s ease;
  }
  .icons .links a {
    width: 52px;
    height: 52px;
    justify-content: center;
    padding: 0;
  }
  .links a:hover {
    background: rgba(255, 255, 255, 0.62);
    border-color: rgba(255, 255, 255, 0.95);
  }
  .links a[aria-current="page"] {
    font-weight: 700;
    background: var(--gel-silver);
    border-color: #7fc3ea;
    box-shadow: inset 0 1px 0 #ffffff, 0 2px 6px rgba(0, 80, 140, 0.14);
  }
  .section {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 6px;
  }
  .section .eyebrow {
    padding: 0 10px 4px;
  }
  .recent {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 52px;
    padding: 4px 10px;
    border-radius: 12px;
    color: var(--ink);
    text-decoration: none;
  }
  .recent:hover {
    background: rgba(255, 255, 255, 0.62);
  }
  .mini,
  .cover-link {
    flex: none;
    width: 28px;
    height: 40px;
    border-radius: 3px 5px 5px 3px;
    overflow: hidden;
    background: linear-gradient(165deg, #fff7e6, #e9b871);
    box-shadow: 0 2px 5px rgba(0, 40, 80, 0.3);
  }
  .cover-link {
    width: 34px;
    height: 48px;
    margin: 4px 0;
  }
  .mini img,
  .cover-link img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .divider {
    width: 44px;
    height: 1px;
    margin: 4px 0;
    background: rgba(10, 70, 120, 0.2);
  }
  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
    line-height: 1.3;
  }
  .text b {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .text small {
    font-size: 12px;
    color: #31506a;
  }
  .bottom {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 10px;
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.58);
    border: 1px solid rgba(255, 255, 255, 0.9);
  }
  .with-icon {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .led {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .led.good {
    background: radial-gradient(circle at 40% 35%, #eaffcf 0%, #52c726 55%, #2a8c10 100%);
    box-shadow: 0 0 6px rgba(82, 199, 38, 0.85);
  }
  .led.wait {
    background: radial-gradient(circle at 40% 35%, #fff4cc 0%, #f2b524 55%, #b77a06 100%);
    box-shadow: 0 0 6px rgba(242, 181, 36, 0.8);
  }
  .led.bad {
    background: radial-gradient(circle at 40% 35%, #ffd9cc 0%, #ef6a4c 55%, #a0260f 100%);
  }
  .quiet {
    margin: 0;
    font-size: 12.5px;
    color: #31506a;
  }
  .error {
    margin: 0;
    font-size: 12px;
    color: #7a1f0c;
  }
  .full {
    width: 100%;
    height: 40px;
    text-decoration: none;
  }
  @media (max-width: 848px) {
    .rail.wide {
      flex-basis: 100%;
    }
    .rail.wide .links {
      flex-direction: row;
      flex-wrap: wrap;
    }
    .rail.wide .links li {
      flex: 1 1 140px;
    }
    .rail.wide .section,
    .rail.wide .bottom {
      display: none;
    }
  }
  @media (max-width: 652px) {
    .rail.icons {
      flex-basis: 100%;
      flex-direction: row;
      justify-content: center;
    }
    .rail.icons .links {
      flex-direction: row;
    }
  }

  :global(:root[data-theme="teatime"]) {
    .rail {
      padding: 14px;
    }
    .links a {
      border-width: 2px;
      border-radius: 14px;
      font-weight: 700;
    }
    .links a:hover,
    .recent:hover {
      background: #f6e6c2;
      border-color: transparent;
    }
    .links a[aria-current="page"] {
      font-weight: 800;
      background: #f1dcae;
      border-color: #d6b77b;
      box-shadow: inset 0 2px 4px rgba(120, 80, 30, 0.22);
    }
    .mini,
    .cover-link {
      background: var(--tt-jam);
      box-shadow: inset 3px 0 0 rgba(0, 0, 0, 0.22), 0 2px 3px rgba(40, 20, 5, 0.3);
    }
    .divider {
      background: var(--tt-biscuit);
      height: 2px;
    }
    .text small,
    .quiet {
      color: var(--tt-milky);
    }
    .error {
      color: var(--tt-jam-deep);
    }
    .box {
      background: rgba(243, 226, 188, 0.55);
      border: 2px solid var(--tt-biscuit);
      border-radius: 16px;
    }
    .row :global(svg) {
      stroke: var(--tt-tea);
    }
    .led.good {
      background: radial-gradient(circle at 35% 30%, #f4fbe0, #7dae3e 50%, #3f611e);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .led.wait {
      background: radial-gradient(circle at 35% 30%, #fff6d6, #e9b44c 50%, #9a6a12);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .led.bad {
      background: radial-gradient(circle at 35% 30%, #f8c8bb, #b8432f 50%, #6e2416);
    }
  }
</style>

<script lang="ts">
  import type { Snippet } from "svelte";
  import Orb, { type OrbColor } from "$lib/Orb.svelte";

  interface Props {
    id: string;
    title: string;
    color: OrbColor;
    icon: string;
    /** Shown at the header's right: a status pill or LED. */
    aside?: Snippet;
    children: Snippet;
  }
  let { id, title, color, icon, aside, children }: Props = $props();
</script>

<section class="card" aria-labelledby={id}>
  <header>
    <Orb {color} {icon} size={32} />
    <h2 {id}>{title}</h2>
    {#if aside}<div class="aside">{@render aside()}</div>{/if}
  </header>
  {@render children()}
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 18px 20px;
    border-radius: 18px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.88), rgba(255, 255, 255, 0.66));
    border: 1px solid rgba(255, 255, 255, 0.95);
    box-shadow: 0 14px 34px rgba(3, 58, 104, 0.14), inset 0 1px 0 #ffffff;
    backdrop-filter: blur(18px) saturate(1.5);
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 700;
  }
  .aside {
    margin-left: auto;
  }
  .card :global(.divider) {
    border-top: 1px solid rgba(10, 70, 120, 0.12);
    padding-top: 10px;
  }
  .card :global(.banner) {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 12px;
    background: linear-gradient(180deg, #f7fff0, #e3f8d0);
    border: 1px solid #a6d98a;
  }
  .card :global(.banner.warn) {
    background: linear-gradient(180deg, #fffbea, #fdeec2);
    border-color: #e5c66b;
  }
  .card :global(.banner b) {
    display: block;
    color: #183f0a;
  }
  .card :global(.banner.warn b) {
    color: #5a3d00;
  }
  .card :global(.banner small) {
    font-size: 12px;
    color: #2c5418;
    overflow-wrap: anywhere;
  }
  .card :global(.banner.warn small) {
    color: #6b4a00;
  }
  .card :global(.field) {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12.5px;
    font-weight: 700;
  }
  .card :global(.field input:not([type="range"])),
  .card :global(.field select) {
    height: 44px;
    padding: 0 12px;
    border-radius: 10px;
    border: 1px solid #9cc8e4;
    background: linear-gradient(180deg, #ffffff, #f2f9fd);
    font: inherit;
    font-weight: 400;
    font-size: 14px;
    color: var(--ink);
  }
  .card :global(.field input[readonly]) {
    background: rgba(255, 255, 255, 0.5);
    color: #31506a;
  }
  .card :global(.row) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .card :global(.grow) {
    flex: 1 1 200px;
  }
  .card :global(.hint) {
    margin: 0;
    font-size: 12.5px;
    color: #31506a;
  }
  .card :global(.led) {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: radial-gradient(circle at 40% 35%, #eaffcf 0%, #52c726 55%, #2a8c10 100%);
    box-shadow: 0 0 6px rgba(82, 199, 38, 0.85);
  }
  .card :global(.led.stale) {
    background: radial-gradient(circle at 40% 35%, #fff4cc 0%, #f2b524 55%, #b77a06 100%);
    box-shadow: 0 0 6px rgba(242, 181, 36, 0.8);
  }
  .card :global(fieldset) {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .card :global(legend) {
    padding: 0;
    margin-bottom: 8px;
  }

  /* Teatime: a stitched custard card, cream fields and clay banners. */
  :global(:root[data-theme="teatime"]) {
    .card {
      position: relative;
      isolation: isolate;
      border-radius: 22px;
      background: var(--tt-custard);
      border: 2px solid var(--tt-biscuit);
      box-shadow: var(--tt-clay-shadow);
      backdrop-filter: none;
    }
    .card::before {
      content: "";
      position: absolute;
      inset: 5px;
      z-index: -1;
      border: 2px dashed var(--tt-seam);
      border-radius: 16px;
      pointer-events: none;
    }
    h2 {
      font-family: var(--round);
      font-size: 21px;
      font-weight: 800;
      color: #4a2a12;
    }
    .card :global(.divider) {
      border-top: 2px dashed var(--tt-seam);
    }
    .card :global(.banner) {
      border-radius: 14px;
      background: #eef1d8;
      border: 2px solid #b7c98a;
    }
    .card :global(.banner.warn) {
      background: #fbefcf;
      border-color: #e2c27a;
    }
    .card :global(.banner b) {
      color: #2f4716;
    }
    .card :global(.banner.warn b) {
      color: #5a3d00;
    }
    .card :global(.banner small) {
      color: #455a2a;
    }
    .card :global(.field input:not([type="range"])),
    .card :global(.field select) {
      border-radius: 12px;
      border: 2px solid #d6b77b;
      background: #fff8e8;
      box-shadow: inset 0 2px 3px rgba(110, 70, 25, 0.15);
    }
    .card :global(.field input[readonly]) {
      background: var(--tt-oat);
      color: var(--tt-milky);
    }
    .card :global(.hint) {
      color: var(--tt-milky);
    }
    .card :global(.led) {
      background: radial-gradient(circle at 35% 30%, #f4fbe0, #7dae3e 50%, #3f611e);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .card :global(.led.stale) {
      background: radial-gradient(circle at 35% 30%, #fff6d6, #e9b44c 50%, #9a6a12);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
  }
</style>

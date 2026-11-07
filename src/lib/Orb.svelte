<script lang="ts" module>
  /** The gel orb colours from the design canvas: light, mid, dark, border, icon stroke. */
  export const ORBS = {
    blue: ["#92f1ff", "#1aa6e6", "#0a62a6", "#0a5592", "#ffffff"],
    amber: ["#fff3a8", "#f6b21f", "#c46f05", "#a65d06", "#ffffff"],
    teal: ["#9ffff0", "#19c2b4", "#0a7f86", "#0a6e74", "#ffffff"],
    silver: ["#ffffff", "#c3d3e1", "#7a90a4", "#5b7084", "#163049"],
    lime: ["#e8ffa8", "#6cc82c", "#2f8a12", "#2a7a10", "#ffffff"],
    violet: ["#e2d4ff", "#8b6cf0", "#4b2fb0", "#40289a", "#ffffff"],
    navy: ["#8fb3ff", "#3a5fd0", "#1a2f7a", "#1a2f7a", "#ffffff"],
    aqua: ["#c4f6ff", "#3cc6ef", "#0a7fb8", "#086a9c", "#ffffff"],
  } as const;
  export type OrbColor = keyof typeof ORBS;

  /** Teatime's plasticine beads, in wool colours, for the same names. */
  const CLAY: Record<OrbColor, readonly string[]> = {
    blue: ["#f2a08c", "#b8432f", "#7e2b1d", "#6e2416", "#fff4da"],
    amber: ["#ffe6a8", "#e9b44c", "#a9791f", "#8a5f12", "#3b2615"],
    teal: ["#bfe0d6", "#4f8a7e", "#2e5a51", "#244a42", "#fff4da"],
    silver: ["#fff8e6", "#e8d3a6", "#c9a86e", "#a88a55", "#3b2615"],
    lime: ["#c6de95", "#6e9a3a", "#3f611e", "#34501a", "#fff4da"],
    violet: ["#e3c2d8", "#8a5a7e", "#5a3352", "#4a2a44", "#fff4da"],
    navy: ["#b8c4e6", "#4a5d8c", "#2c3a5e", "#24304f", "#fff4da"],
    aqua: ["#d6ecea", "#7fb3ae", "#4f837e", "#3e6b66", "#fff4da"],
  };
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";
  import { theme } from "./theme.svelte";

  interface Props {
    color: OrbColor;
    icon: string;
    size?: number;
  }
  let { color, icon, size = 30 }: Props = $props();
  const clay = $derived(theme.current === "teatime");
  const c = $derived(clay ? CLAY[color] : ORBS[color]);
</script>

<span
  class="orb"
  class:clay
  aria-hidden="true"
  style:--size="{size}px"
  style:background={clay
    ? `radial-gradient(circle at 35% 28%, ${c[0]} 0%, ${c[1]} 55%, ${c[2]} 100%)`
    : `radial-gradient(circle at 50% 120%, ${c[0]} 0%, ${c[1]} 52%, ${c[2]} 100%)`}
  style:border-color={c[3]}
>
  <span class="gloss"></span>
  <Icon name={icon} size={Math.round(size * 0.55)} stroke={c[4]} />
</span>

<style>
  .orb {
    position: relative;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    border: 1px solid;
    box-shadow: 0 2px 4px rgba(0, 40, 80, 0.28);
  }
  .gloss {
    position: absolute;
    left: 10%;
    right: 10%;
    top: 2px;
    height: 46%;
    border-radius: 999px;
    background: linear-gradient(180deg, rgba(255, 255, 255, 0.95), rgba(255, 255, 255, 0.12));
  }
  .orb :global(svg) {
    position: relative;
  }
  .orb.clay {
    border-width: 2px;
    box-shadow: inset 0 -2px 3px rgba(0, 0, 0, 0.18), 0 2px 0 var(--tt-teak, #7a4a26);
  }
  .orb.clay .gloss {
    display: none;
  }
</style>

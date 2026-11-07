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
</script>

<script lang="ts">
  import Icon from "./Icon.svelte";

  interface Props {
    color: OrbColor;
    icon: string;
    size?: number;
  }
  let { color, icon, size = 30 }: Props = $props();
  const c = $derived(ORBS[color]);
</script>

<span
  class="orb"
  aria-hidden="true"
  style:--size="{size}px"
  style:background="radial-gradient(circle at 50% 120%, {c[0]} 0%, {c[1]} 52%, {c[2]} 100%)"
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
</style>

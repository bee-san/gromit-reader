<script lang="ts">
  import type { Snippet } from "svelte";
  import NavRail, { type Section } from "$lib/NavRail.svelte";

  interface Props {
    current: Section;
    variant?: "wide" | "icons";
    connections?: boolean;
    devices?: boolean;
    children: Snippet;
  }
  let { current, variant = "wide", connections = false, devices = false, children }: Props = $props();
</script>

<!-- A screen with the nav rail: the rail beside the content, wrapping above it on narrow windows. -->
<div class="page">
  <NavRail {current} {variant} {connections} {devices} />
  <div class="content">{@render children()}</div>
</div>

<style>
  .page {
    height: 100%;
    overflow: auto;
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
    gap: 16px;
    padding: 16px;
  }
  .content {
    flex: 999 1 560px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>

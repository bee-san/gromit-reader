<script lang="ts">
  import { rs } from "$lib/reader/strings";
  import { clock, count } from "$lib/format";
  import type { ReadingSession } from "./session.svelte";

  interface Props {
    session: ReadingSession;
    /** Hachidori is running, so pop-ups can be counted. */
    popups?: boolean;
    compact?: boolean;
  }
  let { session, popups = false, compact = false }: Props = $props();
  const speed = $derived(session.charsPerHour);
</script>

<div class="stats" class:compact>
  <div class="timer" title={rs.s.sessionHelp}>
    <span class="live" aria-hidden="true"></span>
    <span class="time">{clock(session.activeMs)}</span>
  </div>
  <div class="tiles">
    <div class="tile"><span>{rs.s.characters}</span><b>{count(session.chars)}</b></div>
    <div class="tile">
      <span>{rs.s.speed}</span>
      <b>{speed === null ? "—" : count(speed)}{#if speed !== null}<small> {rs.s.perHour}</small>{/if}</b>
    </div>
    {#if popups}
      <div class="tile" title={rs.s.popupsHelp}><span>{rs.s.popups}</span><b>{count(session.popups)}</b></div>
    {/if}
  </div>
</div>

<style>
  .stats {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .timer {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .live {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: radial-gradient(circle at 40% 35%, #eaffcf 0%, #52c726 55%, #2a8c10 100%);
    box-shadow: 0 0 8px rgba(82, 199, 38, 0.9);
  }
  .time {
    font-family: var(--round);
    font-weight: 800;
    font-size: 38px;
    line-height: 1;
    letter-spacing: 0.02em;
  }
  .compact .time {
    font-size: 30px;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .tile {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.62);
    border: 1px solid rgba(255, 255, 255, 0.95);
  }
  .tile span {
    font-size: 12px;
    color: #31506a;
  }
  .tile b {
    font-family: var(--round);
    font-weight: 800;
    font-size: 20px;
  }
  .compact .tile b {
    font-size: 17px;
  }
  .tile small {
    font-size: 12px;
    color: #31506a;
  }

  :global(:root[data-theme="teatime"]) {
    .live {
      background: radial-gradient(circle at 35% 30%, #f4fbe0, #7dae3e 50%, #3f611e);
      box-shadow: 0 1px 0 rgba(0, 0, 0, 0.25);
    }
    .tile {
      border-radius: 14px;
      background: var(--tt-oat);
      border: 0;
      box-shadow: inset 0 2px 3px rgba(120, 80, 30, 0.18);
    }
    .tile span,
    .tile small {
      color: var(--tt-label);
    }
  }
</style>

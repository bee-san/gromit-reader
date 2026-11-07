<script lang="ts">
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
  <div class="timer" title="Time spent reading this session. It pauses after five minutes without input.">
    <span class="live" aria-hidden="true"></span>
    <span class="time">{clock(session.activeMs)}</span>
  </div>
  <div class="tiles">
    <div class="tile"><span>Characters</span><b>{count(session.chars)}</b></div>
    <div class="tile">
      <span>Speed</span>
      <b>{speed === null ? "—" : count(speed)}{#if speed !== null}<small> /h</small>{/if}</b>
    </div>
    {#if popups}
      <div class="tile" title="Hachidori pop-ups opened this session"><span>Pop-ups</span><b>{count(session.popups)}</b></div>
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
</style>

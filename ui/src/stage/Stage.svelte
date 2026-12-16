<script lang="ts">
  import { onMount } from "svelte";
  import { onFrame, onStageMessage, stage } from "../lib/api";
  import FrameView from "../lib/FrameView.svelte";
  import type { Frame } from "../lib/types";

  let current = $state<Frame | null>(null);
  let next = $state<Frame | null>(null);
  let message = $state("");
  let notes = $state<string | null>(null);
  let clock = $state("");
  const tick = () => (clock = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));

  async function refresh() {
    try {
      ({ current, next, message, notes } = await stage());
    } catch {
      // keep what is showing; the operator window reports errors
    }
  }

  onMount(() => {
    refresh();
    tick();
    const timer = setInterval(tick, 1000);
    const offMessage = onStageMessage(refresh);
    // `frame` fires on every change that could move the live slide or the one after it.
    const offFrame = onFrame(refresh);
    return () => {
      clearInterval(timer);
      offMessage();
      offFrame();
    };
  });
</script>

<main>
  <header><span class="clock">{clock}</span>{#if message}<span class="message">{message}</span>{/if}</header>
  {#if notes}<div class="notes">{notes}</div>{/if}
  <section class="now">
    <h2>Now</h2>
    <div class="box">{#if current}<FrameView frame={current} />{/if}</div>
  </section>
  <section class="next">
    <h2>Next</h2>
    <div class="box">{#if next}<FrameView frame={next} />{:else}<p>End of service</p>{/if}</div>
  </section>
</main>

<style>
  :global(html, body) { margin: 0; background: #000; color: #9aa0aa; font-family: system-ui, sans-serif; height: 100%; }
  main { display: grid; grid-template-rows: auto auto 3fr 1.3fr; gap: 0.5rem; height: 100vh; padding: 0.5rem; box-sizing: border-box; }
  header { display: flex; gap: 1rem; align-items: baseline; }
  .clock { font-size: 1.6rem; color: #e8eaed; font-variant-numeric: tabular-nums; }
  .message { flex: 1; font-size: 1.6rem; font-weight: 600; color: #111; background: #fbbf24; padding: 0 0.6rem; border-radius: 4px; }
  .notes { font-size: 1.3rem; color: #e8eaed; background: #1d2a3a; padding: 0.3rem 0.6rem; border-radius: 4px; white-space: pre-wrap; }
  section { display: flex; flex-direction: column; min-height: 0; }
  h2 { margin: 0 0 0.25rem; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.1em; }
  .box { position: relative; flex: 1; min-height: 0; border: 1px solid #2a2e35; overflow: hidden; }
  p { margin: 0; padding: 1rem; }
  .next { opacity: 0.85; }
</style>

<script lang="ts">
  import { onMount } from "svelte";
  import { currentFrame, onFrame } from "../lib/api";
  import FrameView from "../lib/FrameView.svelte";
  import type { Frame } from "../lib/types";

  // Shown until the first frame arrives; matches the host's default theme.
  let frame = $state<Frame>({
    title: null,
    lines: [],
    countdown_to: null,
    alert: null,
    ink: [],
    lower_third: false,
    transparent: false,
    second: null,
    media: null,
    boxes: [],
    fill: null,
    timer: null,
    poll: null,
    theme: {
      name: "Default",
      font: "Georgia, serif",
      text_color: "#ffffff",
      background: { kind: "color", value: "#000000" },
      dim: 0,
      text_size: 100,
    },
  });

  onMount(() => {
    // On failure keep the last frame: the audience never sees an error (ARCHITECTURE.md 8.6).
    currentFrame().then((f) => (frame = f), () => {});
    return onFrame((f) => (frame = f));
  });
</script>

<div class="screen"><FrameView {frame} live /></div>

<style>
  :global(html, body) {
    margin: 0;
    background: #000;
    cursor: none;
    overflow: hidden;
  }
  .screen { width: 100vw; height: 100vh; }
</style>

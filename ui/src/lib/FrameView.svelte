<script lang="ts">
  import { onMount } from "svelte";
  import { mediaUrl, screenFrame } from "./api";
  import type { Frame, FrameLine } from "./types";

  // Draws a frame (text, theme, background) to fill its parent, whatever size that is: the output
  // windows and the operator's preview both use it, so the preview shows what the audience sees.
  // `live` is the audience output: only it plays video, loads web pages and shares the screen. Previews
  // (operator, stage) draw pictures and show a tile for the rest, so nothing plays twice.
  let { frame, live = false }: { frame: Frame; live?: boolean } = $props();

  // Remaining time of a countdown, redrawn each second.
  let now = $state(Date.now());
  const left = $derived(frame.countdown_to === null ? null : Math.max(0, Math.ceil((frame.countdown_to - now) / 1000)));
  const clock = $derived(left === null ? "" : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`);

  const mmss = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor(secs / 60) % 60;
    const s = String(secs % 60).padStart(2, "0");
    return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
  };
  const timerText = $derived.by(() => {
    const t = frame.timer;
    if (!t) return "";
    const elapsed = t.paused_ms ?? Math.max(0, now - t.started_at_ms);
    return mmss(t.up ? Math.floor(elapsed / 1000) : Math.max(0, Math.ceil((t.total_ms - elapsed) / 1000)));
  });
  const pollTotal = $derived(frame.poll ? frame.poll.options.reduce((a, o) => a + o[1], 0) : 0);

  const media = $derived(frame.media);
  const embed = $derived(media?.kind === "youtube" ? `${media.src}?autoplay=1&rel=0` : media?.src);
  let video = $state<HTMLVideoElement>();
  $effect(() => {
    if (!video || !media) return;
    media.seq; // restart: bump from the operator
    video.currentTime = 0;
  });
  $effect(() => {
    if (!video || !media) return;
    if (media.paused) video.pause();
    else video.play().catch(() => {});
  });
  // Screen share: a new picture of the display a few times a second, while it is live.
  let shot = $state("");
  $effect(() => {
    if (!(live && media?.kind === "screen")) return;
    let stop = false;
    let url = "";
    (async () => {
      while (!stop) {
        try {
          const next = URL.createObjectURL(new Blob([await screenFrame()], { type: "image/jpeg" }));
          if (url) URL.revokeObjectURL(url);
          shot = url = next;
        } catch {
          await new Promise((r) => setTimeout(r, 2000));
        }
      }
    })();
    return () => {
      stop = true;
      if (url) URL.revokeObjectURL(url);
      shot = "";
    };
  });

  const bg = $derived(frame.theme.background);
  const dim = $derived(frame.theme.dim / 100);

  let main: HTMLElement;
  let content: HTMLElement;

  // Largest font size (px) at which the text fits the screen's padded box: bisect between a
  // readable floor and a cap, measuring the real layout. Text that overflows even at the floor is clipped.
  function fit() {
    const style = getComputedStyle(main);
    const w = main.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const h = main.clientHeight * (frame.lower_third ? 0.34 : 1) - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
    if (w <= 0 || h <= 0) return;
    const fits = (px: number) => {
      content.style.fontSize = `${px}px`;
      return content.offsetHeight <= h && content.scrollWidth <= content.clientWidth;
    };
    let lo = w * 0.02;
    let hi = w * (frame.lower_third ? 0.05 : 0.09);
    const scale = frame.theme.text_size / 100;
    if (fits(hi)) return void (content.style.fontSize = `${hi * scale}px`);
    for (let i = 0; i < 14; i++) {
      const mid = (lo + hi) / 2;
      if (fits(mid)) lo = mid;
      else hi = mid;
    }
    content.style.fontSize = `${lo * scale}px`;
  }

  // Runs after the DOM shows the new frame (and again when its font changes with it).
  $effect(() => {
    frame;
    clock;
    timerText;
    fit();
  });

  onMount(() => {
    const tick = setInterval(() => (now = Date.now()), 250);
    const resize = new ResizeObserver(fit);
    resize.observe(main);
    return () => {
      clearInterval(tick);
      resize.disconnect();
    };
  });
</script>

{#snippet words(line: FrameLine)}{#if line.runs?.length}{#each line.runs as r}<span style:color={r.color}>{r.text}</span>{/each}{:else}{line.text}{/if}{/snippet}

<div class="box">
  <main
    bind:this={main}
    style:color={frame.theme.text_color}
    style:font-family={frame.theme.font}
    class:lt={frame.lower_third}
    style:background-color={frame.transparent ? "transparent" : (frame.fill ?? (bg.kind === "color" ? bg.value : "#000"))}
    style:background-image={bg.kind === "image" && !frame.transparent
      ? `linear-gradient(rgba(0,0,0,${dim}), rgba(0,0,0,${dim})), url("${mediaUrl(bg.value)}")`
      : "none"}
  >
    {#if bg.kind === "video" && !frame.transparent}
      <video src={mediaUrl(bg.value)} muted loop autoplay playsinline></video>
      <div class="dim" style:background="rgba(0,0,0,{dim})"></div>
    {/if}
    {#if media}
      {#if media.kind === "image"}
        <img class="media" src={mediaUrl(media.src)} alt={frame.title ?? ""} />
      {:else if live && media.kind === "video"}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video class="media" bind:this={video} src={mediaUrl(media.src)} autoplay playsinline></video>
      {:else if live && media.kind === "screen"}
        {#if shot}<img class="media" src={shot} alt="" />{/if}
      {:else if live && (media.kind === "youtube" || media.kind === "web")}
        <iframe class="media" src={embed} title={frame.title ?? ""} allow="autoplay; fullscreen"></iframe>
      {:else}
        <div class="media tile"><span>{frame.title ?? media.kind}</span></div>
      {/if}
    {/if}
    <div class="content" bind:this={content}>
      {#if frame.poll}
        <h1>{frame.poll.question}</h1>
        <div class="poll">
          {#each frame.poll.options as [text, n]}
            <div class="row"><span>{text}</span><span>{n}</span><i style:width="{pollTotal ? (100 * n) / pollTotal : 0}%"></i></div>
          {/each}
        </div>
      {:else if frame.timer}
        <h1>{timerText}</h1>
      {:else if media && !frame.lines.length}
        <!-- the picture or video is the slide -->
      {:else if left !== null}
        <h1>{clock}</h1>
      {:else if frame.boxes.length}
        <!-- drawn below, positioned -->
      {:else if frame.lines.length}
        <p>
          {#each frame.lines as line}
            <span class:verse={line.number !== null}>
              {#if line.number !== null}<sup>{line.number}</sup>{/if}{@render words(line)}
            </span>{" "}
          {/each}
        </p>
        {#if frame.title}<h2>{frame.title}</h2>{/if}
        {#if frame.second}
          <p class="second">
            {#each frame.second.lines as line}
              <span class:verse={line.number !== null}>
                {#if line.number !== null}<sup>{line.number}</sup>{/if}{@render words(line)}
              </span>{" "}
            {/each}
          </p>
          {#if frame.second.title}<h2>{frame.second.title}</h2>{/if}
        {/if}
      {:else if frame.title}
        <h1>{frame.title}</h1>
      {/if}
    </div>
    {#each frame.boxes as b}
      <div
        class="sbox"
        style:left="{b.x / 10}%"
        style:top="{b.y / 10}%"
        style:width="{b.w / 10}%"
        style:height="{b.h / 10}%"
        style:font-size="{b.size / 10}cqh"
        style:color={b.color ?? undefined}
        style:text-align={b.align}
        style:font-weight={b.bold ? 700 : 400}
        style:font-style={b.italic ? "italic" : "normal"}
      >{b.text}</div>
    {/each}
    {#if frame.ink.length}
      <svg class="ink" viewBox="0 0 1000 1000" preserveAspectRatio="none">
        {#each frame.ink as s}
          <polyline points={s.points.map((p) => p.join(",")).join(" ")} stroke={s.color} stroke-width={s.width} fill="none" stroke-linecap="round" stroke-linejoin="round" />
        {/each}
      </svg>
    {/if}
    {#if frame.alert}<div class="alert">{frame.alert}</div>{/if}
  </main>
</div>

<style>
  /* A size container, so the padding scales with this box rather than with the window. */
  .box { container-type: size; width: 100%; height: 100%; }
  main {
    position: relative;
    height: 100%;
    overflow: hidden;
    box-sizing: border-box;
    padding: 4cqw;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    text-align: center;
    background-size: cover;
    background-position: center;
  }
  .alert { position: absolute; left: 0; right: 0; bottom: 0; padding: 0.4em 4cqw; font: 600 4.5cqw system-ui, sans-serif; background: #fbbf24; color: #111; }
  .ink { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
  video, .dim { position: absolute; inset: 0; width: 100%; height: 100%; }
  video { object-fit: cover; }
  .media { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; border: 0; background: var(--slide-base, #000); }
  .tile { display: grid; place-items: center; color: #9aa0aa; font: 600 4cqw system-ui, sans-serif; }
  .poll { font-size: 0.55em; text-align: left; }
  .row { display: grid; grid-template-columns: 1fr auto; gap: 0 0.6em; margin: 0.3em 0; }
  .row i { grid-column: 1 / -1; height: 0.35em; background: currentColor; }
  .content { position: relative; width: 100%; }
  .sbox { position: absolute; overflow: hidden; white-space: pre-wrap; line-height: 1.2; overflow-wrap: anywhere; }
  .lt { justify-content: flex-end; padding-bottom: 3cqw; }
  .lt .content { background: rgba(0, 0, 0, 0.45); border-radius: 0.3em; padding: 0.3em 0.6em; box-sizing: border-box; }
  .second { margin-top: 0.5em; opacity: 0.9; }
  p { margin: 0 0 0.6em; line-height: 1.25; }
  span:not(.verse) { display: block; }
  sup { font-size: 0.5em; opacity: 0.6; margin-right: 0.2em; }
  h1 { font-size: 1em; margin: 0; }
  h2 { font-size: 0.6em; margin: 0; font-weight: 400; opacity: 0.7; }
</style>

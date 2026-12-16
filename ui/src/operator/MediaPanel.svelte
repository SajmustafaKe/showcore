<script lang="ts">
  import { onDestroy } from "svelte";
  import { audienceAct, audienceLink, audienceOverview, deleteShow, getShow, importDeck, listShows, type ShowSummary, listRecordings, mediaControl, mediaUrl, pickMedia, recordStart, recordStop, startRemote, type AudienceOverview, type MediaPick } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import { t } from "../lib/i18n.svelte";
  import { createPads, PAD_KEYS, type PadKey } from "../lib/pads";
  import type { Command, DeckSlide, Frame, ServiceItem } from "../lib/types";

  // Media, slides, sound and audience tools. The sound of the live item plays here, in the operator
  // window, so it never doubles when there are several output windows.
  let { frame, count, visible, command, fail, showsVersion, editShow }: { frame: Frame | undefined; count: number; visible: boolean; command: (c: Command) => Promise<unknown>; fail: (e: unknown) => void; showsVersion: number; editShow: (title: string, slides: DeckSlide[], showId: number | null) => void } = $props();

  let part = $state<"media" | "slides" | "sound" | "audience">("media");
  let showNow = $state(false);
  let link = $state("");
  let deckTitle = $state("");
  let deckText = $state("");
  const media = $derived(frame?.media ?? null);
  const playing = $derived(media?.kind === "video" || media?.kind === "audio");

  async function add(items: ServiceItem[]) {
    const first = count;
    for (const item of items) await command({ type: "add_item", ...item } as Command);
    if (showNow && items.length) await command({ type: "goto", index: first });
  }
  const attempt = async (f: () => Promise<unknown>) => {
    try {
      await f();
    } catch (e) {
      fail(e);
    }
  };
  const fromPick = (p: MediaPick): ServiceItem => ({ kind: "media", title: p.title, media: p.kind, src: p.src });

  function youtubeEmbed(url: string): string | null {
    try {
      const u = new URL(url);
      const id = u.hostname === "youtu.be" ? u.pathname.slice(1) : /(^|\.)youtube\.com$/.test(u.hostname) ? (u.searchParams.get("v") ?? u.pathname.match(/^\/(?:embed|shorts|live)\/([\w-]+)/)?.[1] ?? "") : "";
      return /^[\w-]{6,20}$/.test(id) ? `https://www.youtube.com/embed/${id}` : null;
    } catch {
      return null;
    }
  }
  let linkError = $state("");
  function addLink() {
    const text = link.trim();
    const yt = youtubeEmbed(text);
    linkError = "";
    if (yt) add([{ kind: "media", title: t("YouTube video"), media: "youtube", src: yt }]);
    else if (/^https?:\/\/[^\s]+$/.test(text)) add([{ kind: "media", title: new URL(text).hostname, media: "web", src: text }]);
    else return void (linkError = t("Enter a web address starting with http:// or https://"));
    link = "";
  }

  // Saved shows (the library of slide shows made in the editor)
  let shows = $state<ShowSummary[]>([]);
  let confirmShow = $state<number | null>(null);
  $effect(() => {
    showsVersion;
    if (visible) listShows().then((l) => (shows = l)).catch(fail);
  });
  const withShow = (id: number, f: (title: string, slides: DeckSlide[]) => unknown) => attempt(async () => {
    const show = await getShow(id);
    if (show) f(show.title, show.slides);
  });

  // Slides
  const typedSlides = (): DeckSlide[] => deckText.split(/\n\s*\n/).map((s) => s.trim()).filter(Boolean).map((text) => ({ text }));
  function addDeck() {
    const slides = typedSlides();
    if (!slides.length) return;
    add([{ kind: "deck", title: deckTitle.trim() || t("Slides"), slides }]);
    deckText = deckTitle = "";
  }
  const importSlides = () => attempt(async () => {
    const item = await importDeck();
    if (item) await add([item]);
  });
  const slideshow = () => attempt(async () => {
    const pics = await pickMedia(true);
    if (pics.length) await add([{ kind: "deck", title: t("Slideshow"), slides: pics.map((p) => ({ text: "", image: p.src })) }]);
  });

  // Sound: pads, radio, recorder
  const pads = createPads();
  let padKey = $state<PadKey | null>(null);
  let padVolume = $state(0.6);
  function togglePad(key: PadKey) {
    if (padKey === key) {
      pads.stop();
      padKey = null;
    } else {
      pads.play(key);
      padKey = key;
    }
  }
  $effect(() => pads.setVolume(padVolume));
  onDestroy(() => pads.stop());

  type Station = { name: string; url: string };
  let stations = $state<Station[]>(JSON.parse(localStorage.getItem("radio") ?? "[]"));
  let stationName = $state("");
  let stationUrl = $state("");
  let stationError = $state("");
  const saveStations = () => localStorage.setItem("radio", JSON.stringify(stations));
  function addStation() {
    if (!/^https?:\/\/[^\s]+$/.test(stationUrl.trim())) return void (stationError = t("Enter a web address starting with http:// or https://"));
    stationError = "";
    stations = [...stations, { name: stationName.trim() || new URL(stationUrl.trim()).hostname, url: stationUrl.trim() }];
    saveStations();
    stationName = stationUrl = "";
  }
  const removeStation = (i: number) => {
    stations = stations.filter((_, j) => j !== i);
    saveStations();
  };

  let recording = $state(false);
  let recordings = $state<MediaPick[]>([]);
  const loadRecordings = () => attempt(async () => (recordings = await listRecordings()));
  const toggleRecording = () => attempt(async () => {
    if (recording) {
      recording = false;
      await recordStop();
      await loadRecordings();
    } else {
      await recordStart();
      recording = true;
    }
  });
  $effect(() => {
    if (visible && part === "sound") loadRecordings();
  });

  // The live sound
  let audio = $state<HTMLAudioElement>();
  const audioSrc = $derived(media?.kind === "audio" ? (/^https?:/.test(media.src) ? media.src : mediaUrl(media.src)) : "");
  $effect(() => {
    if (!audio || !media) return;
    media.seq;
    audio.currentTime = 0;
  });
  $effect(() => {
    if (!audio || !media) return;
    if (media.paused) audio.pause();
    else audio.play().catch((e) => fail(`${t("Could not play this sound")}: ${e}`));
  });

  // Audience
  let overview = $state<AudienceOverview | null>(null);
  let audienceUrl = $state<{ url: string; qr: string | null } | null>(null);
  let pollQuestion = $state("");
  let pollOptions = $state("");
  const refreshAudience = async () => {
    try {
      [overview, audienceUrl] = await Promise.all([audienceOverview(), audienceLink()]);
    } catch (e) {
      fail(e);
    }
  };
  $effect(() => {
    if (!(visible && part === "audience")) return;
    refreshAudience();
    const timer = setInterval(refreshAudience, 2000);
    return () => clearInterval(timer);
  });
  const act = (action: string, args: { id?: number; question?: string; options?: string[] } = {}) => attempt(async () => {
    await audienceAct(action, args);
    await refreshAudience();
  });
  const startAudiencePage = () => attempt(async () => {
    await startRemote();
    await refreshAudience();
  });
  const pollTotal = $derived(overview?.poll?.options.reduce((a, o) => a + o[1], 0) ?? 0);

  const PARTS = [["media", "Files"], ["slides", "Slides"], ["sound", "Sound"], ["audience", "Audience"]] as const;
</script>

{#if media?.kind === "audio"}<audio bind:this={audio} src={audioSrc} onerror={() => fail(t("Could not play this sound"))}></audio>{/if}

<div class="seg" role="group" aria-label={t("Media tools")}>
  {#each PARTS as [id, name]}
    <button class:active={part === id} aria-pressed={part === id} onclick={() => (part = id)}>{t(name)}</button>
  {/each}
</div>

{#if playing}
  <div class="card row">
    <span class="grow">{t("Now playing")}: {frame?.title}</span>
    <button onclick={() => attempt(() => mediaControl("toggle"))}>{media?.paused ? t("Play") : t("Pause")}</button>
    <button onclick={() => attempt(() => mediaControl("restart"))}>{t("Restart")}</button>
  </div>
{/if}

{#if part === "media"}
  <label class="check"><input type="checkbox" bind:checked={showNow} /> {t("Show on screen when added")}</label>
  <div class="card">
    <button onclick={() => attempt(async () => add((await pickMedia(false)).map(fromPick)))}>{t("Add pictures, video or sound…")}</button>
    <div class="row">
      <input class="grow" aria-label={t("YouTube or web address")} placeholder={t("YouTube or web address")} bind:value={link} onkeydown={(e) => e.key === "Enter" && addLink()} />
      <button onclick={addLink}>{t("Add")}</button>
    </div>
    {#if linkError}<p class="error" role="alert">{linkError}</p>{/if}
    <button onclick={() => add([{ kind: "media", title: t("Screen share"), media: "screen", src: "screen" }])}>{t("Share this computer's screen")}</button>
    <p class="muted">{t("Screen share needs Screen Recording permission. Some websites refuse to be shown inside another page.")}</p>
  </div>
{:else if part === "slides"}
  <label class="check"><input type="checkbox" bind:checked={showNow} /> {t("Show on screen when added")}</label>
  <div class="card">
    <input aria-label={t("Title")} placeholder={t("Title")} bind:value={deckTitle} />
    <textarea rows="5" aria-label={t("Slides, separated by a blank line")} placeholder={t("Slides, separated by a blank line")} bind:value={deckText}></textarea>
    <button onclick={addDeck} disabled={!typedSlides().length}>{t("Add slides")}</button>
  </div>
  <h3>{t("Slide shows")}</h3>
  <div class="card">
    <button onclick={() => editShow("", [{ text: "" }], null)}>{t("New slide show")}</button>
    {#each shows as show (show.id)}
      <div class="show">
        <button class="grow" title={t("Add to service")} onclick={() => withShow(show.id, (title, slides) => add([{ kind: "deck", title, slides }]))}>{show.title} <span class="muted">· {show.slides}</span></button>
        <button aria-label={t("Edit")} title={t("Edit")} onclick={() => withShow(show.id, (title, slides) => editShow(title, slides, show.id))}><Icon name="pen" size={14} /></button>
        <button
          aria-label={confirmShow === show.id ? t("Click again to delete") : t("Delete")}
          title={confirmShow === show.id ? t("Click again to delete") : t("Delete")}
          class:armed={confirmShow === show.id}
          onblur={() => (confirmShow = null)}
          onclick={() => (confirmShow === show.id ? attempt(async () => { await deleteShow(show.id); confirmShow = null; shows = await listShows(); }) : (confirmShow = show.id))}
        ><Icon name="x" size={14} /></button>
      </div>
    {:else}
      <p class="muted">{t("No saved shows yet. Save one from the editor to reuse it in any service.")}</p>
    {/each}
  </div>
  <div class="card">
    <button onclick={importSlides}>{t("Import PowerPoint, PDF or text…")}</button>
    <button onclick={slideshow}>{t("Slideshow from images…")}</button>
    <p class="muted">{t("Importing keeps the words only. To keep pictures, export the slides as images and make a slideshow.")}</p>
  </div>
{:else if part === "sound"}
  <label class="check"><input type="checkbox" bind:checked={showNow} /> {t("Show on screen when added")}</label>
  <h3>{t("Worship pads")}</h3>
  <div class="card">
    <div class="pads" role="group" aria-label={t("Worship pads")}>
      {#each PAD_KEYS as key}
        <button class:active={padKey === key} aria-pressed={padKey === key} onclick={() => togglePad(key)}>{key}</button>
      {/each}
    </div>
    <div class="row">
      <input type="range" min="0" max="1" step="0.05" aria-label={t("Pad volume")} bind:value={padVolume} class="grow" />
      <button onclick={() => (pads.stop(), (padKey = null))} disabled={!padKey}>{t("Stop")}</button>
    </div>
  </div>
  <h3>{t("Radio")}</h3>
  <div class="card">
    {#each stations as s, i}
      <div class="row nowrap">
        <span class="grow">{s.name}</span>
        <button onclick={() => add([{ kind: "media", title: s.name, media: "audio", src: s.url }])}>{t("Add")}</button>
        <button aria-label={`${t("Remove")} ${s.name}`} onclick={() => removeStation(i)}>×</button>
      </div>
    {:else}
      <p class="muted">{t("No stations yet. Add the stream address of a station you have the right to play.")}</p>
    {/each}
    <input aria-label={t("Station name")} placeholder={t("Station name")} bind:value={stationName} />
    <div class="row">
      <input class="grow" aria-label={t("Stream address")} placeholder={t("Stream address (http://…)")} bind:value={stationUrl} />
      <button onclick={addStation}>{t("Save")}</button>
    </div>
    {#if stationError}<p class="error" role="alert">{stationError}</p>{/if}
  </div>
  <h3>{t("Recorder")}</h3>
  <div class="card">
    <button class:armed={recording} aria-pressed={recording} onclick={toggleRecording}>{recording ? t("Stop recording") : t("Record from the microphone")}</button>
    {#each recordings as r}
      <div class="row nowrap"><span class="grow">{r.title}</span><button onclick={() => add([fromPick(r)])}>{t("Add")}</button></div>
    {:else}
      <p class="muted">{t("No recordings yet.")}</p>
    {/each}
  </div>
{:else}
  <h3>{t("Phones")}</h3>
  <div class="card">
    {#if audienceUrl}
      {#if audienceUrl.qr}<div class="qr">{@html audienceUrl.qr}</div>{/if}
      <code class="muted">{audienceUrl.url}</code>
    {:else}
      <p class="muted">{t("Phones on this network open a page to ask questions and vote.")}</p>
      <button onclick={startAudiencePage}>{t("Start the audience page")}</button>
    {/if}
  </div>
  {#if overview?.showing !== "nothing" && overview}
    <button class="armed" onclick={() => act("hide")}>{t("Hide from screen")}</button>
  {/if}
  <h3>{t("Questions")}</h3>
  <div class="card">
    {#each overview?.questions ?? [] as q (q.id)}
      <div class="row nowrap">
        <span class="grow">{q.text}</span>
        <button onclick={() => act("show_question", { id: q.id })}>{t("Show")}</button>
        <button aria-label={t("Remove question")} onclick={() => act("remove", { id: q.id })}>×</button>
      </div>
    {:else}
      <p class="muted">{t("No questions yet.")}</p>
    {/each}
  </div>
  <h3>{t("Poll")}</h3>
  <div class="card">
    {#if overview?.poll}
      <strong>{overview.poll.question}</strong>
      {#each overview.poll.options as [text, n]}
        <div class="bar"><span>{text}</span><span>{n}</span><i style:width="{pollTotal ? (100 * n) / pollTotal : 0}%"></i></div>
      {/each}
      <div class="row">
        <button class="grow" onclick={() => act("show_poll")}>{t("Show poll")}</button>
        {#if overview.poll.open}<button onclick={() => act("close_poll")}>{t("Close voting")}</button>{/if}
        <button onclick={() => act("end_poll")}>{t("End poll")}</button>
      </div>
    {:else}
      <input aria-label={t("Poll question")} placeholder={t("Poll question")} bind:value={pollQuestion} />
      <textarea rows="4" aria-label={t("Options, one per line")} placeholder={t("Options, one per line (2 to 8)")} bind:value={pollOptions}></textarea>
      <button onclick={() => act("start_poll", { question: pollQuestion, options: pollOptions.split("\n") }).then(() => (pollQuestion = pollOptions = ""))}>{t("Start poll")}</button>
    {/if}
  </div>
{/if}

<style>
  .card { background: var(--surface-card); border-radius: 6px; padding: 0.5rem; display: flex; flex-direction: column; gap: 0.4rem; }
  .card.row { flex-direction: row; flex-wrap: wrap; align-items: center; }
  .row { display: flex; gap: 0.4rem; align-items: center; flex-wrap: wrap; }
  .row.nowrap { flex-wrap: nowrap; }
  .row.nowrap > button[aria-label] { min-width: 2rem; }
  .grow { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .muted { color: var(--ink-5); margin: 0; }
  .show { display: flex; gap: 0.3rem; }
  .show .grow { flex: 1; text-align: left; overflow-wrap: anywhere; }
  .error { color: var(--danger); margin: 0; }
  .check { display: flex; gap: 0.4rem; align-items: center; font-size: 0.85rem; }
  .seg { display: flex; border-radius: 8px; overflow: hidden; }
  .seg button { flex: 1; border-radius: 0; padding: 0.35rem 0.2rem; font-size: 0.8rem; }
  .seg button.active, .pads button.active { background: var(--primary); color: var(--on-primary); }
  .pads { display: grid; grid-template-columns: repeat(4, 1fr); gap: 0.3rem; }
  h3 { margin: 0.4rem 0 0; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--ink-5); }
  .armed { background: var(--danger); color: var(--on-danger); }
  /* A QR code needs a white quiet zone to scan, in every theme. */
  .qr { width: 9rem; background: var(--qr-paper); padding: 0.4rem; border-radius: 8px; align-self: center; }
  .qr :global(svg) { width: 100%; height: auto; display: block; }
  code { word-break: break-all; font-size: 0.75rem; }
  .bar { display: grid; grid-template-columns: 1fr auto; gap: 0 0.5rem; }
  .bar i { grid-column: 1 / -1; height: 0.3rem; background: var(--primary); border-radius: 2px; }
  input:not([type]), textarea { padding: 0.5rem; font-size: 1rem; min-width: 0; box-sizing: border-box; width: 100%; }
  .row > input:not([type]) { width: auto; }
  textarea { resize: vertical; }
</style>

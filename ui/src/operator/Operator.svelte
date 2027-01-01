<script lang="ts">
  import { onMount, tick } from "svelte";
  import { completeReference, voiceConfig, voiceSetConfig, type VoiceSettings, importBibles, openStage, remoteQr, remoteUrl, onVoice, setAlert, setInk, voiceDownload, voiceStart, voiceStatus, voiceStop, setStageMessage, startTimer, pauseTimer, startRemote, stopRemote, remoteNewAddress, checkUpdate, openReleasePage, type Update, outputAspect, searchVerses, listTranslations, setTranslation, listThemes, onEngineEvent, onFrame, parseReference, send, setItemVersesPerSlide, setVersesPerSlide, snapshot, syncOutputs, updateSong } from "../lib/api";
  import FrameView from "../lib/FrameView.svelte";
  import ServicePanel from "./ServicePanel.svelte";
  import ThemePanel from "./ThemePanel.svelte";
  import Icon from "../lib/Icon.svelte";
  import { i18n, t } from "../lib/i18n.svelte";
  import { prefs, setColumn, setCue } from "../lib/prefs.svelte";
  import Help from "./Help.svelte";
  import Settings from "./Settings.svelte";
  import MediaPanel from "./MediaPanel.svelte";
  import SongPanel from "./SongPanel.svelte";
  import SlideEditor from "./SlideEditor.svelte";
  import InputSettings from "./InputSettings.svelte";
  import PcoSettings from "./PcoSettings.svelte";
  import AssistantSettings from "./AssistantSettings.svelte";
  import AssistantPanel from "./AssistantPanel.svelte";
  import ObsSettings from "./ObsSettings.svelte";
  import UpdateSettings from "./UpdateSettings.svelte";
  import ObsScenes from "./ObsScenes.svelte";
  import LookStrip from "./LookStrip.svelte";
  import TextOptions from "./TextOptions.svelte";
  import type { Command, DeckSlide, ParsedReference, PassageRef, Snapshot, Stroke, ThemeEntry, Translations, VerseHit } from "../lib/types";

  let settings = $state(false);
  let help = $state(false);
  const fail = (e: unknown) => (error = String(e));
  let tab = $state<"bible" | "songs" | "services" | "themes" | "media" | "assistant">("bible");
  let snap = $state<Snapshot | null>(null) ;
  let query = $state("");
  let suggestion = $state<ParsedReference | null>(null);
  /** An output window is open, so what is live is really on a screen. */
  let projecting = $state(false);
  /** What Take sends live next. Rows, search hits and heard scripture only cue; Take/Next/Enter sends. */
  let cue = $state<{ label: string; take: () => void; index?: number } | null>(null);
  /** The service row whose edit controls are open. */
  let editRow = $state<number | null>(null);
  // The slide editor: `index` is the service item being edited, or null for a show that is not in the service yet.
  let slideEditor = $state<{ index: number | null; title: string; slides: DeckSlide[]; showId: number | null } | null>(null);
  let showsVersion = $state(0);
  async function applySlides(title: string, slides: DeckSlide[]) {
    const e = slideEditor;
    if (!e) return;
    if (e.index === null) await command({ type: "add_item", kind: "deck", title, slides } as Command);
    else await command({ type: "set_deck", index: e.index, title, slides });
  }
  /** The button that was clicked once and now asks for a second click ("clear" or "song:<id>"). */
  let confirming = $state<string | null>(null);
  let error = $state("");
  let bibleNote = $state("");
  let noteFor = $state<number | null>(null);
  let alertText = $state("");
  let stageText = $state("");
  let timerMinutes = $state(5);
  let timerUp = $state(false);
  let remote = $state<string | null>(null);
  // A newer release than this one, found at start-up or from Settings.
  let update = $state<Update | null>(null);
  let qr = $state<string | null>(null);
  $effect(() => {
    if (remote) remoteQr().then((s) => (qr = s), () => (qr = null));
    else qr = null;
  });
  let aspect = $state(16 / 9);
  const refreshAspect = async () => {
    const a = await outputAspect();
    projecting = a !== null;
    aspect = a ?? 16 / 9;
  };
  const openOutputs = () =>
    run(async () => {
      await syncOutputs();
      await refreshAspect();
    });

  // Drag-to-reorder: the row being dragged and the row it hovers over (its drop position).
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  const endDrag = () => (dragFrom = dragOver = null);
  // Drag a column divider. The width is read from the live grid track, so it is right in every layout.
  function trackWidth(which: "svc" | "out") {
    const tracks = getComputedStyle(document.querySelector("main")!).gridTemplateColumns.split(" ").map(parseFloat);
    return which === "svc" ? tracks[tracks.length === 4 ? 1 : 0] : tracks[tracks.length - 1];
  }
  function gripDown(e: PointerEvent, which: "svc" | "out") {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const w0 = trackWidth(which);
    const sign = which === "svc" ? 1 : -1;
    const move = (m: PointerEvent) => setColumn(which, w0 + sign * (m.clientX - x0));
    const up = () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  }
  function gripKey(e: KeyboardEvent, which: "svc" | "out") {
    const dir = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (!dir) return;
    e.preventDefault();
    setColumn(which, trackWidth(which) + dir * (which === "svc" ? 1 : -1) * 24);
  }

  function drop(to: number) {
    const from = dragFrom;
    endDrag();
    if (from !== null && from !== to) command({ type: "move_item", from, to });
  }

  let themes = $state<ThemeEntry[]>([]);
  const refresh = () =>
    Promise.all([snapshot(), listThemes()]).then(([s, t]) => {
      [snap, themes] = [s, t.themes];
      ink = s.frame.ink; // the host clears annotations when what is live changes
    });

  // Annotate: strokes drawn on the preview go to every output. Points are per-mille of the screen.
  let drawing = $state(false);
  let ink = $state<Stroke[]>([]);
  let pen = $state("#ffe14d");
  let current = $state<Stroke | null>(null);
  const spot = (e: PointerEvent): [number, number] => {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const k = (v: number) => Math.round(Math.min(1, Math.max(0, v)) * 1000);
    return [k((e.clientX - r.left) / r.width), k((e.clientY - r.top) / r.height)];
  };
  const penDown = (e: PointerEvent) => {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    current = { color: pen, width: 6, points: [spot(e)] };
  };
  const penMove = (e: PointerEvent) => current?.points.push(spot(e));
  const penUp = () => {
    if (!current) return;
    ink = [...ink, current];
    current = null;
    run(() => setInk(ink));
  };
  const setStrokes = (next: Stroke[]) => {
    ink = next;
    run(() => setInk(ink));
  };
  const live = $derived(snap?.live.on_screen);
  const onAir = $derived(projecting && live?.kind !== "blank");

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
      error = "";
    } catch (e) {
      error = String(e);
    }
  }
  const command = (cmd: Command) => run(() => send(cmd));

  let verseHits = $state<VerseHit[]>([]);
  let verseSeq = 0;
  let verseLimit = $state(30);
  // The reference box's ghost text: the typed book prefix completed. Tab takes it.
  let ghost = $state<string | null>(null);
  function onRefKey(e: KeyboardEvent) {
    if (e.key === "Tab" && ghost) {
      e.preventDefault();
      query = ghost + " ";
      onQuery();
    } else if (e.key === "Enter") confirmSuggestion();
  }
  async function onQuery(more = false) {
    verseLimit = more === true ? (verseLimit < 90 ? 90 : 300) : 30;
    const seq = ++verseSeq;
    const [ghostText, found] = await Promise.all([completeReference(query), query.trim() ? parseReference(query) : null]);
    // No reference parsed: treat 3+ letters as words to find in the text.
    const words = !found && query.trim().length >= 3 ? await searchVerses(query, verseLimit) : [];
    if (seq !== verseSeq) return; // a slower, older answer must not overwrite a newer one
    suggestion = found;
    verseHits = words;
    ghost = ghostText;
  }

  /** Runs `action` on the second click; the first only arms the button, and leaving it disarms. */
  function twice(key: string, action: () => void) {
    if (confirming === key) {
      confirming = null;
      action();
    } else confirming = key;
  }

  let refInput: HTMLInputElement | undefined;

  function addPassage(passage: PassageRef) {
    command({ type: "add_item", kind: "passage", ...passage });
    refInput?.focus(); // keep typing: Enter still acts on the box
  }

  /** Cue `take` (the default), or run it at once when cueing is switched off in Settings. */
  function go(label: string, take: () => void, index?: number) {
    if (prefs.cue) cue = { label, take, index };
    else take();
  }
  function takeCue() {
    const c = cue;
    cue = null;
    c?.take();
  }
  /** Next slide; with something cued, send that instead. */
  const advance = () => (cue ? takeCue() : command({ type: "next" }));
  const showPassage = (passage: PassageRef) => command({ type: "show_passage", ...passage });

  function showHit(hit: VerseHit) {
    go(hit.label, () => showPassage(hit.passage));
    query = "";
    verseHits = [];
  }

  function confirmSuggestion() {
    if (!suggestion && verseHits.length) return showHit(verseHits[0]);
    if (!suggestion) return cue && takeCue(); // Enter in an empty box sends the cue
    const { passage, label } = suggestion;
    go(label, () => showPassage(passage));
    suggestion = null;
    query = "";
  }

  /** A service row only cues; the label check drops the cue if the running order changed meanwhile. */
  const cueRow = (i: number) => {
    const label = snap?.labels[i] ?? "";
    go(label, () => snap?.labels[i] === label && command({ type: "goto", index: i }), i);
  };

  /** Puts a song in the service (once) and cues it, or only adds it. */
  async function addSongItem(id: number, title: string, cueIt: boolean) {
    let index = snap?.service.items.findIndex((it) => it.kind === "song" && it.id === id) ?? -1;
    if (index < 0) {
      index = snap?.labels.length ?? 0;
      await command({ type: "add_item", kind: "song", id, title });
    }
    if (cueIt) go(title, () => command({ type: "goto", index }), index);
  }

  async function focusSearch() {
    tab = "bible";
    await tick();
    refInput?.focus();
  }

  function onKey(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key === "k") {
      e.preventDefault();
      focusSearch();
      return;
    }
    if (e.key === "F1") {
      e.preventDefault();
      help = true;
      return;
    }
    const tag = (e.target as HTMLElement).tagName;
    if (settings || help || ["INPUT", "TEXTAREA", "SELECT"].includes(tag)) return;
    if ((e.metaKey || e.ctrlKey) && e.key === "z") {
      e.preventDefault();
      command({ type: "undo" });
      return;
    }
    if (e.metaKey || e.ctrlKey || e.altKey || e.repeat) return; // Cmd+C must not blank the screen
    if (e.key === " " && tag === "BUTTON") return; // Space presses the focused button
    const keys: Record<string, () => void> = {
      "?": () => (help = true),
      " ": advance,
      ArrowRight: advance,
      ArrowLeft: () => command({ type: "prev" }),
      c: () => command({ type: "clear" }),
      Escape: () => (cue = null),
    };
    const act = keys[e.key];
    if (act) {
      e.preventDefault();
      act();
    }
  }

  // Keep the live slide visible when the grid is long (a whole psalm).
  $effect(() => {
    snap?.live.slide;
    document.querySelector(".slides .active")?.scrollIntoView({ block: "nearest" });
  });

  // Live Scripture: the microphone only ever *suggests*; the operator presses Show.
  let voice = $state({ model: false, running: false, cloud: false });
  let voiceCfg = $state<VoiceSettings>({ engine: "local", has_key: false });
  let voiceKey = $state("");
  const downloadLabel = $derived(voiceCfg.engine === "tinyasr" ? t("Download speech model (34 MB)") : t("Download speech model (142 MB)"));
  async function chooseEngine(engine: string, key?: string) {
    if (voice.running) await voiceStop();
    await voiceSetConfig(engine, key);
    voiceCfg = await voiceConfig();
    voiceKey = "";
    voice = await voiceStatus();
  }
  let heard = $state("");
  let heardRef = $state<ParsedReference | null>(null);
  let downloading = $state<number | null>(null);
  const showHeard = () => {
    if (!heardRef) return;
    const { passage, label } = heardRef;
    go(label, () => showPassage(passage));
    heardRef = null;
  };
  const toggleVoice = () =>
    run(async () => {
      if (voice.running) await voiceStop();
      else await voiceStart(i18n.lang);
      voice = await voiceStatus();
    });
  const fetchModel = () =>
    run(async () => {
      downloading = 0;
      try {
        await voiceDownload();
      } finally {
        downloading = null;
        voice = await voiceStatus();
      }
    });

  let translations = $state<Translations>({ names: [], active: "" });

  onMount(() => {
    refresh();
    run(async () => (translations = await listTranslations()));
    refreshAspect();
    remoteUrl().then((u) => (remote = u), () => {});
    // A failed check at start-up (offline church network) is silent; the Settings button reports errors.
    if (prefs.updateCheck) checkUpdate().then((u) => { if (u.newer) update = u; }, () => {});
    voiceStatus().then((s) => (voice = s), () => {});
    voiceConfig().then((c) => (voiceCfg = c), () => {});
    const offVoice = onVoice(
      (h) => {
        heard = h.text;
        if (h.suggestion) heardRef = h.suggestion;
      },
      (d) => (downloading = d.total ? Math.round((d.done / d.total) * 100) : 0),
    );
    const offEngine = onEngineEvent(refresh);
    const offFrame = onFrame(refresh); // play and pause change the frame without an engine event
    const poll = setInterval(refreshAspect, 3000); // the operator can close an output window by hand
    return () => (offVoice(), offEngine(), offFrame(), clearInterval(poll));
  });
</script>

<svelte:window onkeydown={onKey} />

{#snippet outputButtons()}
  <button title={t("Open / refresh outputs")} onclick={openOutputs}><Icon name="monitor" /><span class="lbl">{t("Open / refresh outputs")}</span></button>
  <button onclick={() => run(openStage)} title={t("Current and next slide, for the worship team")}><Icon name="layout" /><span class="lbl">{t("Stage monitor")}</span></button>
{/snippet}

{#snippet tabButtons(size: number)}
  {#each [["bible", "Bible", "book"], ["songs", "Songs", "music"], ["services", "Services", "list"], ["themes", "Themes", "palette"], ["media", "Media", "image"], ["assistant", "Assistant", "sparkles"]] as [id, name, icon]}
    <button role="tab" aria-selected={tab === id} class:active={tab === id} title={t(name)} aria-label={t(name)} onclick={() => (tab = id as typeof tab)}><Icon name={icon} class="ico" {size} /><span class="lbl">{t(name)}</span></button>
  {/each}
{/snippet}

{#snippet voiceButton()}
  <button class:on={voice.running} disabled={downloading !== null} title={voice.running ? t("Stop listening") : voice.model || voice.cloud ? t("Start listening") : downloadLabel} onclick={voice.model || voice.cloud ? toggleVoice : fetchModel}><Icon name="mic" /><span class="lbl">{prefs.layout === "c" ? t("Listen") : voice.running ? t("Stop listening") : voice.model ? t("Start listening") : downloadLabel}</span></button>
{/snippet}

{#if slideEditor}
  <SlideEditor
    title={slideEditor.title}
    slides={slideEditor.slides}
    showId={slideEditor.showId}
    theme={snap?.frame.theme ?? ({ name: "", font: "Georgia, serif", text_color: "#ffffff", background: { kind: "color", value: "#000000" }, dim: 0, text_size: 100 })}
    {aspect}
    applyLabel={slideEditor.index === null ? t("Add to service") : t("Apply")}
    apply={applySlides}
    close={() => {
      slideEditor = null;
      showsVersion += 1;
    }}
  />
{/if}
{#if help}
  <Help close={() => (help = false)} />
{/if}
{#if settings}
  <Settings close={() => (settings = false)}>
    <h3>{t("Going live")}</h3>
    <label class="check">
      <input type="checkbox" checked={prefs.cue} onchange={(e) => setCue(e.currentTarget.checked)} />
      {t("Cue before going live (Enter or a click only cues; Next or Take sends)")}
    </label>
    {#if snap}
      <h3>{t("Verses per slide")}</h3>
      <span class="seg">
        {#each [1, 2, 3, 4, 5, 6] as n}
          <button class:active={snap.verses_per_slide === n} onclick={() => run(() => setVersesPerSlide(n))}>{n}</button>
        {/each}
      </span>
      <h3>{t("Text")}</h3>
      <TextOptions look={snap.look} {translations} {fail} />
      <h3>{t("Output")}</h3>
      <LookStrip part="output" look={snap.look} tick={JSON.stringify(snap.frame.theme.background)} {fail} />
    {/if}
    <h3>{t("Listen for scripture")}</h3>
    <div class="card">
      <label class="muted">
        {t("Speech engine")}
        <select value={voiceCfg.engine} onchange={(e) => run(() => chooseEngine(e.currentTarget.value))}>
          <option value="local">{t("On this computer (whisper)")}</option>
          <option value="tinyasr">{t("TinyASR (English only, small)")}</option>
          <option value="deepgram">{t("Deepgram (online)")}</option>
        </select>
      </label>
      {#if voiceCfg.engine === "deepgram"}
        <div class="row">
          <input type="password" class="grow" autocomplete="off" aria-label={t("Deepgram API key")} placeholder={voiceCfg.has_key ? t("Key saved; paste a new one to replace it") : t("Deepgram API key")} bind:value={voiceKey} />
          <button disabled={!voiceKey.trim()} onclick={() => run(() => chooseEngine("deepgram", voiceKey))}>{t("Save")}</button>
        </div>
        <div class="muted">{t("Sends the microphone audio to Deepgram while listening. Needs internet.")}</div>
      {:else if voice.model}
        <div class="muted">{t("Speech model installed")}</div>
        {#if voiceCfg.engine === "tinyasr"}<div class="muted">{t("Hears English only and shows each sentence after a pause. Use whisper for Swahili.")}</div>{/if}
      {:else}
        <button disabled={downloading !== null} onclick={fetchModel}>{downloading === null ? downloadLabel : `${downloading}%`}</button>
      {/if}
    </div>
    <h3>{t("Updates")}</h3>
    <UpdateSettings {update} found={(u) => (update = u)} />
    <h3>{t("Phone remote")}</h3>
    <div class="card">
      <button
        onclick={() => run(async () => (remote = remote ? (await stopRemote(), null) : await startRemote()))}
        title={t("Control Next / Prev / Clear from a phone on the same Wi-Fi")}
      >
        {remote ? t("Stop remote") : t("Start phone remote")}
      </button>
      {#if remote}
        <button onclick={() => run(async () => (remote = await remoteNewAddress()))} title={t("Makes the old links stop working")}>{t("New address")}</button>
      {/if}
      {#if remote}
        <div class="muted">{t("Same Wi-Fi; anyone with this link can control the slides. It stays the same each time you start the remote; press New address if it leaks:")}</div>
        <code>{remote}</code>
        <div class="muted">{t("OBS / vMix: add a Browser source (or browser input) with this URL, any size; “Off” behind the text makes it transparent:")}</div>
        <code>{remote.replace("/?t=", "/obs?t=")}</code>
        <div class="muted">{t("OBS dock: View > Docks > Custom Browser Docks, paste the first link. Hotkeys: the obs/showcore.lua script.")}</div>
        {#if qr}<div class="qr">{@html qr}</div>{/if}
      {/if}
    </div>
    <h3>{t("OBS Studio")}</h3>
    <ObsSettings />
    <h3>{t("Outside controls")}</h3>
    <InputSettings remote={remote ?? ""} />
    <h3>{t("Planning Center")}</h3>
    <PcoSettings />
    <h3>{t("Assistant")}</h3>
    <AssistantSettings />
  </Settings>
{/if}

<div class="app">
<header class:topbar={prefs.layout === "c"}>
  <strong>{snap?.service.name ?? "…"}</strong>
  <button
    onclick={() => command({ type: "undo" })}
    disabled={!snap?.undo_depth}
    title={t("Take back the last edit to the service (Cmd/Ctrl+Z)")}
  >
    {t("Undo")}{snap?.undo_depth ? ` (${snap.undo_depth})` : ""}
  </button>
  <span class="grow"></span>
  {#if prefs.layout === "c"}
    <button class="awesome" onclick={focusSearch} aria-label={t("Search scripture")}>
      <Icon name="search" size={14} /><span>{t("Search scripture")}…</span><kbd>⌘</kbd><kbd>K</kbd>
    </button>
  {/if}
  {#if translations.names.length > 1}
    <label class="muted">
      {t("Bible")}
      <select
        value={translations.active}
        onchange={(e) =>
          run(async () => {
            await setTranslation(e.currentTarget.value);
            translations = await listTranslations();
            onQuery(); // re-run the word search in the new translation
          })}
      >
        {#each translations.names as name}<option value={name}>{name}</option>{/each}
      </select>
    </label>
  {/if}
  {#if prefs.layout !== "b"}
    {@render outputButtons()}
  {/if}
  <button onclick={() => { tab = "assistant"; }} title={t("Assistant")} aria-label={t("Assistant")}><Icon name="sparkles" /></button>
  <button onclick={() => (help = true)} title={t("Help (F1)")} aria-label={t("Help")}><Icon name="help" /></button>
  <button onclick={() => (settings = true)} title={t("Settings")} aria-label={t("Settings")}><Icon name="settings" /></button>
</header>
{#if prefs.layout === "b"}
  <div class="cmdbar">
    {@render outputButtons()}
    <span class="sep"></span>
    <button class:on={drawing} onclick={() => (drawing = !drawing)}><Icon name="pen" /><span class="lbl">{t("Annotate")}</span></button>
    {@render voiceButton()}
  </div>
{/if}

<main style:--svc={prefs.svc ? `${prefs.svc}px` : undefined} style:--out={prefs.out ? `${prefs.out}px` : undefined}>
  {#if prefs.layout === "c"}
    <nav class="rail" aria-label={t("Primary navigation")}>
      <div role="tablist" aria-label={t("Library")}>{@render tabButtons(20)}</div>
      <div>
        <button class:on={drawing} title={t("Annotate")} onclick={() => (drawing = !drawing)}><Icon name="pen" size={20} /><span class="lbl">{t("Annotate")}</span></button>
        {@render voiceButton()}
      </div>
    </nav>
  {/if}
  <div class="centre">
    {#if snap && snap.slides.length > 1}
      <section class="slidepane">
      <div class="slides" role="group" aria-label={t("Slides")}>
        <h3>{snap.frame.title}</h3>
        <div class="grid">
          {#each snap.slides as cell, i}
            <button
              class:active={i === snap.live.slide}
              aria-current={i === snap.live.slide ? "true" : undefined}
              onclick={() => command({ type: "goto_slide", slide: i })}
            >
              <span class="head"><b>{cell.label || t("Slide")}{i > 0 && cell.label && cell.label === snap.slides[i - 1].label ? ` ${t("(cont.)")}` : ""}</b><span>{i + 1}</span></span>
              <span class="body">{cell.text}</span>
              {#if cell.second}<span class="body second">{cell.second}</span>{/if}
            </button>
          {/each}
        </div>
      </div>
      </section>
    {/if}
  <nav class="library">
    {#if prefs.layout !== "c"}<div class="tabs" role="tablist" aria-label={t("Library")}>{@render tabButtons(16)}</div>{/if}
    <div class="tabbody" role="tabpanel" aria-label={t("Bible")} class:off={tab !== "bible"}>
      <div class="refbox">
        {#if ghost}<span class="ghost" aria-hidden="true"><i>{query}</i>{ghost.slice(query.length)}<kbd>Tab</kbd></span>{/if}
        <input
          bind:this={refInput}
          aria-label={t("Scripture reference or words, e.g. john 3:16")}
          placeholder={t("Scripture reference or words, e.g. john 3:16")}
          bind:value={query}
          oninput={() => onQuery()}
          onkeydown={onRefKey}
        />
      </div>
      {#if suggestion}
        <div class="row">
          <button class="primary grow" onclick={confirmSuggestion}>{prefs.cue ? t("Cue") : t("Show")} {suggestion.label} (Enter)</button>
          <button onclick={() => addPassage(suggestion!.passage)}>{t("Add to service")}</button>
        </div>
      {/if}
      {#if verseHits.length}
        <ul class="verse-hits">
          {#each verseHits as hit}
            <li>
              <button onclick={() => showHit(hit)}><b>{hit.label}</b> {hit.text}</button>
              <button title={t("Add to the service without showing it")} aria-label={t("Add to the service without showing it")} onclick={() => addPassage(hit.passage)}>+</button>
            </li>
          {/each}
        </ul>
        {#if verseHits.length === verseLimit && verseLimit < 300}<button onclick={() => onQuery(true)}>{t("Show more results")}</button>{/if}
      {/if}
      {#if !query.trim()}<p class="muted empty">{t("Type a book, chapter and verse, or words from a verse.")}</p>{/if}
      <button
        onclick={() =>
          run(async () => {
            const notes = await importBibles();
            translations = await listTranslations();
            bibleNote = notes.join("; ");
          })}
      >
        {t("Import a Bible…")}
      </button>
      <span class="muted">{t("Your own NKJV, NLT, NASB or any Bible XML file (Zefania works). Name the file after the version, e.g. NKJV.xml.")} {bibleNote}</span>
    </div>
    <div class="tabbody" role="tabpanel" aria-label={t("Songs")} class:off={tab !== "songs"}>
      <SongPanel addSong={addSongItem} {run} />
    </div>
    <div class="tabbody bare" role="tabpanel" aria-label={t("Services")} class:off={tab !== "services"}><ServicePanel>
      <button
        class:armed={confirming === "clear"}
        onclick={() => twice("clear", () => command({ type: "clear_service" }))}
        onblur={() => (confirming = null)}
        disabled={!snap?.labels.length}
      >
        {confirming === "clear" ? t("Really empty the service?") : t("Empty service")}
      </button>
    </ServicePanel></div>
    <div class="tabbody bare" role="tabpanel" aria-label={t("Themes")} class:off={tab !== "themes"}><ThemePanel /></div>
    <div class="tabbody" role="tabpanel" aria-label={t("Media")} class:off={tab !== "media"}>
      <MediaPanel frame={snap?.frame} count={snap?.labels.length ?? 0} visible={tab === "media"} {command} {fail} {showsVersion} editShow={(title, slides, showId) => (slideEditor = { index: null, title, slides, showId })} />
    </div>
    <div class="tabbody" role="tabpanel" aria-label={t("Assistant")} class:off={tab !== "assistant"}>
      <AssistantPanel active={tab === "assistant"} {heard} live={JSON.stringify(snap?.live)} />
    </div>
  </nav>
  </div>

  <section class="service">
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <ol class="items" class:split={snap && snap.slides.length > 1}>
  {#each snap?.labels ?? [] as label, i}
    {@const item = snap?.service.items[i]}
    {@const isLive = live?.kind === "item" && live.index === i}
    {@const isCued = cue?.index === i}
    <li
      class:live={isLive}
      class:cued={isCued}
      class:drop-above={dragFrom !== null && dragOver === i && i < dragFrom}
      class:drop-below={dragFrom !== null && dragOver === i && i > dragFrom}
      draggable="true"
      ondragstart={(e) => {
        dragFrom = i;
        if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
      }}
      ondragover={(e) => {
        e.preventDefault();
        dragOver = i;
      }}
      ondrop={(e) => {
        e.preventDefault();
        drop(i);
      }}
      ondragend={endDrag}
    >
      <div class="rowmain">
        <button class="label" onclick={() => cueRow(i)} title={prefs.cue ? t("Cue this item") : t("Show this item")}>
          <Icon name={item?.kind === "song" ? "music" : item?.kind === "media" || item?.kind === "deck" ? "image" : "book"} size={14} />
          <span class="text">{label}</span>
          {#if isLive}<span class="tag live">{t("LIVE")}</span>{/if}
          {#if isCued}<span class="tag cued">{t("CUED")}</span>{/if}
          {#if item?.notes}<span class="notedot" role="img" aria-label={t("Has a stage cue note")} title={item.notes}></span>{/if}
        </button>
        <button
          class="more"
          class:on={editRow === i}
          aria-expanded={editRow === i}
          aria-label={t("Edit this item")}
          title={t("Edit this item")}
          onclick={() => (editRow = editRow === i ? null : i)}>⋯</button>
      </div>
      {#if editRow === i}
        <div class="rowedit">
          {#if item?.kind === "passage"}
            <select
              title={t("Verses per slide for this passage")}
              aria-label={t("Verses per slide for this passage")}
              value={String(item.verses_per_slide ?? "")}
              onchange={(e) => {
                const value = e.currentTarget.value;
                run(() => setItemVersesPerSlide(i, value === "" ? null : Number(value)));
              }}
            >
              <option value="">{t("Default verses")}</option>
              {#each [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] as n}<option value={String(n)}>{n} {t("per slide")}</option>{/each}
            </select>
            {#if translations.names.length > 1}
              <select
                title={t("Bible translation for this passage")}
                aria-label={t("Bible translation for this passage")}
                value={item.translation ?? ""}
                onchange={(e) => {
                  const value = e.currentTarget.value;
                  command({ type: "set_item_translation", index: i, translation: value || null });
                }}
              >
                <option value="">{t("Default Bible")}</option>
                {#each translations.names as name}<option value={name}>{name}</option>{/each}
              </select>
            {/if}
          {/if}
          <select
            title={t("Theme for this item")}
            aria-label={t("Theme for this item")}
            value={String(themes.find((th) => th.id === item?.theme)?.id ?? "")}
            onchange={(e) => {
              const value = e.currentTarget.value;
              command({ type: "set_item_theme", index: i, theme: value === "" ? null : Number(value) });
            }}
          >
            <option value="">{t("Active theme")}</option>
            {#each themes as th}<option value={String(th.id)}>{th.theme.name}</option>{/each}
          </select>
          {#if item?.kind === "deck"}
            <button onclick={() => (slideEditor = { index: i, title: item.title, slides: item.slides, showId: null })}>{t("Edit slides")}</button>
          {/if}
          <button
            class:has-notes={item?.notes}
            title={item?.notes ?? t("Add a cue for the stage monitor")}
            onclick={() => (noteFor = noteFor === i ? null : i)}
          >{t("Note")}</button>
          <span class="grow"></span>
          <button title={t("Move up")} aria-label={t("Move up")} disabled={i === 0} onclick={() => command({ type: "move_item", from: i, to: i - 1 })}>↑</button>
          <button
            title={t("Move down")}
            aria-label={t("Move down")}
            disabled={i === (snap?.labels.length ?? 0) - 1}
            onclick={() => command({ type: "move_item", from: i, to: i + 1 })}
          >↓</button>
          <button
            class:armed={confirming === `item:${i}`}
            title={t("Remove from service")}
            aria-label={t("Remove from service")}
            onclick={() => twice(`item:${i}`, () => command({ type: "remove_item", index: i }))}
            onblur={() => (confirming = null)}
          >{confirming === `item:${i}` ? t("Remove?") : "✕"}</button>
        </div>
      {/if}
    </li>
    {#if noteFor === i}
      <li>
        <!-- svelte-ignore a11y_autofocus -->
        <textarea rows="3"
          class="grow"
          autofocus
          aria-label={t("Cue for the stage monitor while this is live (Shift+Enter for a new line)")}
          placeholder={t("Cue for the stage monitor while this is live (Shift+Enter for a new line)")}
          value={snap?.service.items[i]?.notes ?? ""}
          onkeydown={(e) => {
            if (e.key === "Escape") noteFor = null;
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              command({ type: "set_item_notes", index: i, notes: e.currentTarget.value });
              noteFor = null;
            }
          }}
        ></textarea>
      </li>
    {/if}
  {/each}
</ol>
  </section>

  <aside class="side">
    <div class="tally" class:air={onAir} class:warn={!projecting}>
      <span class="dot" aria-hidden="true"></span>
      <strong role="status">{onAir ? t("ON AIR") : projecting ? t("Screen blank") : t("No output open")}</strong>
      {#if !projecting}<button class="mini" onclick={openOutputs}>{t("Open output")}</button>{/if}
      <span class="grow"></span>
      {#if snap && snap.slide_count > 1}<span class="muted">{t("slide")} {snap.live.slide + 1} {t("of")} {snap.slide_count}</span>{/if}
    </div>
    {#if snap}
      <div class="screen" class:air={onAir} style:aspect-ratio={aspect} title={t("What the audience sees")}>
        <FrameView frame={{ ...snap.frame, ink: [] }} />
        <svg class="pen" role="img" aria-label={t("Annotation layer")} class:on={drawing} viewBox="0 0 1000 1000" preserveAspectRatio="none" onpointerdown={penDown} onpointermove={penMove} onpointerup={penUp}>
          {#each current ? [...ink, current] : ink as s}
            <polyline points={s.points.map((p) => p.join(",")).join(" ")} stroke={s.color} stroke-width={s.width} fill="none" stroke-linecap="round" stroke-linejoin="round" />
          {/each}
        </svg>
      </div>
      {#if prefs.layout === "a" || drawing}
        <div class="row pens">
          {#if prefs.layout === "a"}<button class:active={drawing} title={t("Draw on the output")} onclick={() => (drawing = !drawing)}>{t("Annotate")}</button>{/if}
          {#if drawing}
            <input class="pen-color" type="color" bind:value={pen} title={t("Pen colour")} aria-label={t("Pen colour")} />
            <button disabled={!ink.length} onclick={() => setStrokes(ink.slice(0, -1))}>{t("Undo stroke")}</button>
            <button disabled={!ink.length} onclick={() => setStrokes([])}>{t("Wipe")}</button>
          {/if}
        </div>
      {/if}
    {/if}
    {#if snap?.frame.title}
      <strong>{snap.frame.title}</strong>
      {#if snap.missing_text}<p class="error" role="alert">{t("No text found for this item; the audience sees only its title.")}</p>{/if}
    {:else}
      <strong>{t("(blank)")}</strong>
    {/if}
    {#if snap}<LookStrip part="mode" look={snap.look} tick={JSON.stringify(snap.frame.theme.background)} {fail} />{/if}
    <h3>{t("Alert")}</h3>
    <div class="card">
      <input class="msg" aria-label={t("Alert on screen")} placeholder={t("Alert on screen")} bind:value={alertText} onkeydown={(e) => e.key === "Enter" && run(() => setAlert(alertText))} />
      <div class="row">
        <button class="grow" title={t("Over the bottom of every output")} onclick={() => run(() => setAlert(alertText))}>{t("Alert")}</button>
        <button onclick={() => run(() => ((alertText = ""), setAlert("")))}>{t("Clear alert")}</button>
      </div>
    </div>
    {#if prefs.layout === "a" || voice.running || heard || heardRef}
    <h3>{t("Listen for scripture")}</h3>
    <div class="card">
      {#if !voice.model && !voice.cloud}
        <div class="muted">{t("Download the speech model in Settings")}</div>
      {:else}
        <div class="row">
          <button class="grow" class:active={voice.running} onclick={toggleVoice}>{voice.running ? t("Stop listening") : t("Start listening")}</button>
        </div>
        {#if heard}<div class="muted">“{heard}”</div>{/if}
        {#if heardRef}<button onclick={showHeard}>{prefs.cue ? t("Cue") : t("Show")} {heardRef.label}</button>{/if}
      {/if}
    </div>
    {/if}
    <h3>{t("Stage message")}</h3>
    <div class="card">
      <input class="msg" aria-label={t("Message for the worship team")} placeholder={t("Message for the worship team")} bind:value={stageText} onkeydown={(e) => e.key === "Enter" && run(() => setStageMessage(stageText))} />
      <div class="row">
        <button class="grow" onclick={() => run(() => setStageMessage(stageText))}>{t("Show")}</button>
        <button onclick={() => run(() => ((stageText = ""), setStageMessage("")))}>{t("Hide")}</button>
      </div>
    </div>
    <h3>{t("Timer")}</h3>
    <div class="card">
      <div class="row">
        <div class="seg" role="group" aria-label={t("Timer direction")}>
          <button class:active={!timerUp} aria-pressed={!timerUp} onclick={() => (timerUp = false)}>{t("Count down")}</button>
          <button class:active={timerUp} aria-pressed={timerUp} onclick={() => (timerUp = true)}>{t("Count up")}</button>
        </div>
      </div>
      <div class="row" style="flex-wrap: wrap">
        <input type="number" min="0" max="1440" aria-label={t("Timer minutes")} bind:value={timerMinutes} style="width: 4rem; flex: none" /> <span class="muted">{t("min")}</span>
        <button class="grow" onclick={() => run(() => startTimer(timerUp, Math.round(timerMinutes * 60)))}>{t("Start")}</button>
        <button disabled={live?.kind !== "timer"} onclick={() => run(pauseTimer)}>{live?.kind === "timer" && live.paused_ms !== null ? t("Resume") : t("Pause")}</button>
      </div>
    </div>
    <h3>{t("OBS")}</h3>
    <ObsScenes />
  </aside>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="grip l" role="separator" aria-orientation="vertical" tabindex="0" aria-label={t("Resize the service column")} aria-valuenow={prefs.svc || undefined} onpointerdown={(e) => gripDown(e, "svc")} onkeydown={(e) => gripKey(e, "svc")} ondblclick={() => setColumn("svc", 0)}></div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="grip r" role="separator" aria-orientation="vertical" tabindex="0" aria-label={t("Resize the output column")} aria-valuenow={prefs.out || undefined} onpointerdown={(e) => gripDown(e, "out")} onkeydown={(e) => gripKey(e, "out")} ondblclick={() => setColumn("out", 0)}></div>
</main>

<footer>
  <div class="transport">
    <button onclick={() => command({ type: "clear" })} title={t("Blank the screen (C)")}>{t("Blank screen")}</button>
    <button onclick={() => command({ type: "prev" })}>◀ {t("Prev")}</button>
    <button class="go" class:take={!!cue} onclick={advance}>{cue ? t("Take") : t("Next")} ▶</button>
    {#if cue}
      <button onclick={() => (cue = null)} aria-label={t("Cancel the cue")} title={t("Cancel the cue (Esc)")}>✕</button>
      <span class="upnext" role="status"><b>{t("Cued")}:</b> {cue.label}</span>
    {:else if snap?.next_up}
      <span class="upnext"><b>{t("Next up")}:</b> {snap.next_up}</span>
    {/if}
    <span class="grow"></span>
    {#if update}<button class="mini" onclick={() => openReleasePage()} title={t("Open the download page")}>{t("Update available")}: {update.latest}</button>{/if}
    <span class="muted hint">{t("Space/→ next · ← prev · C blank · Enter cues, Space takes")}</span>
  </div>
</footer>
</div>

<style>
  .app { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; grid-template-columns: minmax(0, 1fr); height: 100vh; }
  header { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; padding: 0.5rem 1rem; background: var(--surface-gray-1); border-bottom: 1px solid var(--outline-2); }
  main { display: grid; grid-template-columns: var(--svc, 22rem) minmax(0, 1fr) var(--out, 20rem); min-height: 0; }
  /* The service plan comes first, the library (Bible, songs, ...) sits in the middle. */
  .service { order: 1; }
  .centre { order: 2; display: flex; flex-direction: column; gap: 0.5rem; min-height: 0; min-width: 0; }
  .centre > .library { flex: 1; }
  .slidepane { flex: 0 1 45%; min-height: 8rem; overflow-y: auto; }
  .side { order: 3; }
  main { position: relative; }
  .grip { position: absolute; grid-row: 1; top: 0; bottom: 0; width: 8px; z-index: 2; cursor: col-resize; touch-action: none; }
  .grip:hover, .grip:focus-visible { background: var(--outline-3); opacity: 0.5; }
  .grip.l { grid-column: 1 / 2; right: -4px; }
  .grip.r { grid-column: 3 / 4; left: -4px; }
  .library, .service, .side { min-height: 0; overflow-y: auto; }
  .library { border-right: 1px solid var(--outline-2); }
  .side { border-left: 1px solid var(--outline-2); padding: 0.75rem; display: flex; flex-direction: column; gap: 0.4rem; }
  .side > * { flex: none; }
  .side { overflow-x: hidden; }
  .side h3 { margin: 0.5rem 0 0; font-size: 0.75rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-5); }
  .card { background: var(--surface-card); border-radius: 6px; padding: 0.5rem; display: flex; flex-direction: column; gap: 0.4rem; }
  .pen { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; touch-action: none; }
  .pen.on { pointer-events: auto; cursor: crosshair; }
  .row > button.active { background: var(--primary); color: var(--on-primary); }
  .row { display: flex; gap: 0.4rem; align-items: center; }
  .screen { position: relative; width: 100%; border: 1px solid var(--outline-2); border-radius: 4px; overflow: hidden; }
  .tabs { display: flex; border-bottom: 1px solid var(--outline-2); position: sticky; top: 0; background: var(--surface-app); z-index: 1; }
  .tabs button { flex: 1; border: 0; border-bottom: 2px solid transparent; background: none; color: var(--ink-5); border-radius: 0; font-size: 0.8rem; letter-spacing: 0.06em; text-transform: uppercase; }
  .tabs button.active { color: var(--ink-9); border-bottom-color: var(--primary); }
  .tabbody { padding: 0.6rem; display: flex; flex-direction: column; gap: 0.4rem; }
  .tabbody.off { display: none; }
  .tabbody.bare { padding: 0; }
  .tabbody :global(summary) { display: none; }
  .tabbody :global(details) { padding: 0.6rem; }
  .service { padding: 0.75rem 0; display: flex; flex-direction: column; overflow: hidden; }
  .items { overflow-y: auto; flex: none; }
  .items.split { max-height: 40%; min-height: 5rem; }
  .slides { padding: 0.75rem 1rem; }
  .slides h3 { margin: 0 0 0.4rem; font-size: 0.8rem; text-transform: uppercase; letter-spacing: 0.06em; color: var(--ink-5); }
  .slides .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr)); gap: 0.4rem; }
  .slides button { display: flex; flex-direction: column; gap: 0.25rem; align-items: stretch; text-align: left; padding: 0.5rem 0.6rem; font-size: 0.9rem; min-width: 0; }
  .slides .head { display: flex; justify-content: space-between; gap: 0.5rem; font-size: 0.75rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-5); }
  .slides .body { white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; }
  .slides .second { font-style: italic; color: var(--ink-6); }
  .slides .active { background: var(--danger); color: var(--on-danger); border-color: var(--danger); }
  .slides .active .head, .slides .active .second { color: inherit; }
  footer { background: var(--surface-gray-1); border-top: 1px solid var(--outline-2); }
  .transport { display: flex; gap: 0.5rem; align-items: center; padding: 0.5rem 1rem; }
  .transport button { white-space: nowrap; }
  /* The global hover fill must not wipe the colour that says live / selected / armed. */
  .go:active:not(:disabled) { background: var(--ok); filter: brightness(0.92); }
  .go:hover:not(:disabled) { background: var(--ok); filter: brightness(1.1); }
  .primary:hover:not(:disabled), .seg button.active:hover:not(:disabled), .row > button.active:hover:not(:disabled) { background: var(--primary); filter: brightness(1.1); }
  button.armed:hover:not(:disabled), .slides button.active:hover { background: var(--danger); filter: brightness(1.1); }
  .empty { margin: 0.25rem 0.1rem; font-size: 0.85rem; }
  .hint { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .go { background: var(--ok); color: var(--on-ok); font-weight: 700; padding: 0.6rem 2rem; border: 0; border-radius: 8px; }
  .seg { display: inline-flex; border-radius: 8px; overflow: hidden; }
  .seg button { border-radius: 0; padding: 0.35rem 0.7rem; }
  .seg button.active { background: var(--primary); color: var(--on-primary); }
  .qr :global(svg) { width: 100%; height: auto; display: block; }
  .qr { width: 10rem; background: var(--qr-paper); padding: 0.25rem; }
  code { user-select: all; word-break: break-all; font-size: 0.8rem; }
  .refbox { position: relative; display: flex; }
  .refbox input { position: relative; background: transparent; }
  .refbox .ghost { position: absolute; inset: 0; box-sizing: border-box; padding: 0.5rem; border: 1px solid transparent; font-size: 1rem; white-space: pre; overflow: hidden; background: var(--surface-card); border-radius: inherit; color: var(--ink-5); pointer-events: none; }
  .refbox .ghost i { font-style: normal; visibility: hidden; }
  .refbox .ghost kbd { margin-left: 0.5rem; }
  .verse-hits { list-style: none; margin: 0; padding: 0; }
  .verse-hits li { display: flex; gap: 0.3rem; padding: 0; }
  .verse-hits li button:first-child { flex: 1; text-align: left; white-space: normal; margin-bottom: 0.2rem; }
  .verse-hits li button:last-child { margin-bottom: 0.2rem; }
  .has-notes { border-color: var(--warn); box-shadow: inset 0 0 0 1px var(--warn); }
  .tally { display: flex; align-items: center; gap: 0.4rem; font-size: 0.8rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-6); }
  .tally .dot { width: 0.6rem; height: 0.6rem; border-radius: 50%; border: 2px solid var(--ink-5); box-sizing: border-box; }
  .tally.air { color: var(--danger); }
  .tally.air .dot { background: var(--danger); border-color: var(--danger); }
  .tally.warn { color: var(--warn); }
  .tally.warn .dot { border-color: var(--warn); }
  .tally .muted { letter-spacing: 0; text-transform: none; }
  .mini { padding: 0.35rem 0.6rem; font-size: 0.8rem; }
  .screen.air { border-color: var(--danger); box-shadow: 0 0 0 2px var(--danger); }
  .pens { flex-wrap: wrap; }
  .pens button { white-space: nowrap; }
  .pen-color { flex: none; width: 2rem; height: 2rem; padding: 0.1rem; }
  .check { display: flex; gap: 0.5rem; align-items: flex-start; font-size: 0.9rem; }
  .check input { flex: none; margin-top: 0.2rem; }
  .upnext { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; color: var(--ink-6); font-size: 0.9rem; }
  .go.take { box-shadow: 0 0 0 2px var(--ok); }
  button.armed { background: var(--danger); color: var(--on-danger); border-color: var(--danger); }
  ol { list-style: none; margin: 0; padding: 0 1rem; }
  li { display: flex; flex-direction: column; gap: 0.3rem; margin-bottom: 0.3rem; }
  .rowmain { display: flex; gap: 0.3rem; }
  .rowmain .label { flex: 1; min-width: 0; display: flex; align-items: center; gap: 0.5rem; text-align: left; padding: 0.5rem 0.75rem; font-size: 0.95rem; }
  .rowmain .text { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .rowmain .more { flex: none; padding: 0.3rem 0.7rem; font-size: 1rem; }
  .more.on { background: var(--surface-gray-3); }
  .tag { flex: none; padding: 0.05rem 0.4rem; border-radius: 4px; font-size: 0.75rem; font-weight: 700; letter-spacing: 0.06em; }
  .tag.live { background: var(--danger); color: var(--on-danger); }
  .tag.cued { border: 1px solid var(--ok-line); color: var(--ink-9); }
  .notedot { flex: none; width: 0.5rem; height: 0.5rem; border-radius: 50%; background: var(--warn); }
  li.live .label { border-color: var(--danger); box-shadow: inset 0 0 0 1px var(--danger); }
  li.cued .label { border-color: var(--ok-line); box-shadow: inset 0 0 0 1px var(--ok-line); }
  .rowedit { display: flex; flex-wrap: wrap; gap: 0.3rem; align-items: center; padding: 0.4rem; border-radius: 8px; background: var(--surface-gray-2); }
  .rowedit button { margin: 0; padding: 0.3rem 0.5rem; font-size: 0.8rem; }
  .rowedit select { font-size: 0.8rem; max-width: 9rem; }
  li.drop-above { box-shadow: 0 -3px 0 var(--primary); }
  li.drop-below { box-shadow: 0 3px 0 var(--primary); }
  .grow { flex: 1; }
  textarea { display: block; width: 100%; box-sizing: border-box; margin: 0.4rem 0; font: inherit; padding: 0.5rem; }
  .muted { color: var(--ink-5); }
  .error { color: var(--danger); padding: 0 1rem; }
  input { flex: 1; padding: 0.5rem; font-size: 1rem; min-width: 0; }
  button { padding: 0.5rem 0.9rem; font-size: 0.95rem; cursor: pointer; }
  .primary { background: var(--primary); color: var(--on-primary); border: 0; border-radius: 8px; }
</style>

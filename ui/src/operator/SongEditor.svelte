<script lang="ts">
  import { onMount } from "svelte";
  import { addSong, findLyrics, getSong, importLyricsPage, searchSongs, updateSong, type LyricsHit } from "../lib/api";
  import { trapTab } from "../lib/dialog";
  import { i18n, t } from "../lib/i18n.svelte";
  import type { SongHit } from "../lib/types";

  // One dialog for a new or an existing song: find the words online (BSP's Auto-Lyrics Search), type
  // or paste them with section chips (BSP's Quick bar), and add a translation under the same sections.
  let { id, close, saved }: { id: number | null; close: () => void; saved: () => void } = $props();

  let title = $state("");
  let artist = $state("");
  let lyrics = $state("");
  let translation = $state("");
  let size = $state(100);
  let colour = $state("#ffd700");
  let hits = $state<LyricsHit[] | null>(null);
  let mine = $state<SongHit[]>([]); // songs already in the library that match the title
  let url = $state("");
  let error = $state("");
  let busy = $state(false);
  let dialog: HTMLElement;
  let area = $state<HTMLTextAreaElement>();
  const opener = document.activeElement as HTMLElement | null;

  onMount(() => {
    (async () => {
      if (id !== null) {
        const song = await getSong(id);
        if (!song) return void (error = t("That song no longer exists."));
        [title, lyrics, translation, size] = [song.title, song.lyrics, song.translation, song.text_size];
      }
      dialog.focus();
    })().catch((e) => (error = String(e)));
    return () => opener?.focus();
  });

  async function attempt(f: () => Promise<unknown>) {
    busy = true;
    try {
      await f();
      error = "";
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
  const search = () =>
    attempt(async () => {
      mine = (await searchSongs(title.trim())).filter((h) => h.id !== id).slice(0, 5);
      hits = await findLyrics(title, artist, i18n.lang);
    });
  const fromPage = () =>
    attempt(async () => {
      mine = [];
      hits = [await importLyricsPage(url)];
    });
  async function useMine(hit: SongHit) {
    const song = await getSong(hit.id);
    if (song) lyrics = song.lyrics;
    hits = null;
    mine = [];
  }
  const LANGS: Record<string, string> = { sw: "Swahili", en: "English" };
  function use(hit: LyricsHit) {
    lyrics = hit.lyrics;
    if (!title.trim()) title = hit.title;
    hits = null;
    mine = [];
  }
  const save = () => attempt(async () => {
    if (id === null) await addSong(title, lyrics, translation, size);
    else await updateSong(id, title, lyrics, translation, size);
    saved();
    close();
  });

  /** Replaces the selected lyrics with `change(selection)`, or says to select some first. */
  function onSelection(change: (picked: string) => string) {
    const a = area?.selectionStart ?? 0;
    const b = area?.selectionEnd ?? 0;
    if (a === b) return void (error = t("Select some words first."));
    error = "";
    lyrics = lyrics.slice(0, a) + change(lyrics.slice(a, b)) + lyrics.slice(b);
    queueMicrotask(() => area?.focus());
  }
  const MARKS = /\{#[0-9a-fA-F]{6}\}|\{\/\}/g;
  // shortcut: colouring the middle of an already coloured stretch ends that colour at the selection.
  const paint = (c: string | null) =>
    onSelection((picked) =>
      picked.split("\n").map((l) => (l.trim() ? (c ? `{${c}}${l.replace(MARKS, "")}{/}` : l.replace(MARKS, "")) : l)).join("\n"));
  /** A blank line at the cursor: the words after it start a new slide. */
  function splitHere() {
    const at = area?.selectionStart ?? lyrics.length;
    const before = lyrics.slice(0, at).trimEnd();
    lyrics = `${before}\n\n${lyrics.slice(at).trimStart()}`;
    queueMicrotask(() => {
      area?.focus();
      area?.setSelectionRange(before.length + 2, before.length + 2);
    });
  }

  const SECTIONS = ["Verse", "Pre-Chorus", "Chorus", "Bridge"] as const;
  /** Puts a `[Section]` header at the cursor, numbering verses; a lone [Chorus] later repeats it. */
  function insert(section: (typeof SECTIONS)[number]) {
    const name = section === "Verse" ? `Verse ${(lyrics.match(/^\[Verse\b/gim) ?? []).length + 1}` : section;
    const at = area?.selectionStart ?? lyrics.length;
    const before = lyrics.slice(0, at);
    const lead = before && !before.endsWith("\n\n") ? (before.endsWith("\n") ? "\n" : "\n\n") : "";
    const head = `${lead}[${name}]\n`;
    lyrics = before + head + lyrics.slice(at);
    queueMicrotask(() => {
      area?.focus();
      area?.setSelectionRange(at + head.length, at + head.length);
    });
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="song-title" tabindex="-1" bind:this={dialog} onkeydown={(e) => trapTab(e, dialog)}>
    <header>
      <h2 id="song-title">{id === null ? t("New song") : t("Edit song")}</h2>
      <button onclick={close} aria-label={t("Close")}>✕</button>
    </header>

    <div class="row">
      <input class="grow" aria-label={t("Title")} placeholder={t("Title")} bind:value={title} onkeydown={(e) => e.key === "Enter" && title.trim().length > 1 && search()} />
      <input class="grow" aria-label={t("Artist (optional)")} placeholder={t("Artist (optional)")} bind:value={artist} onkeydown={(e) => e.key === "Enter" && title.trim().length > 1 && search()} />
      <button disabled={title.trim().length < 2 || busy} onclick={search}>{t("Find lyrics online")}</button>
    </div>
    <div class="row">
      <input class="grow" type="url" aria-label={t("Web page with the lyrics")} placeholder={t("Or paste the address of a web page with the lyrics")} bind:value={url} onkeydown={(e) => e.key === "Enter" && url.trim() && fromPage()} />
      <button disabled={!url.trim() || busy} onclick={fromPage}>{t("Import page text")}</button>
    </div>
    {#if hits}
      <div class="hits" role="list" aria-label={t("Lyrics found online")}>
        {#each mine as m}
          <div class="hit" role="listitem">
            <span class="grow">{m.title} <span class="muted">· {t("In your library")}</span></span>
            <button aria-label={`${t("Use")}: ${m.title}`} onclick={() => useMine(m)}>{t("Use")}</button>
          </div>
        {/each}
        {#each hits as hit}
          <div class="hit" role="listitem">
            <span class="grow">
              {hit.title}
              <span class="muted">· {[hit.artist, LANGS[hit.language] && t(LANGS[hit.language]), hit.source].filter(Boolean).join(" · ")}</span>
            </span>
            <button aria-label={`${t("Use")}: ${hit.title}`} onclick={() => use(hit)}>{t("Use")}</button>
          </div>
        {/each}
        {#if !hits.length && !mine.length}
          <p class="muted">{t("No lyrics found.")}</p>
        {/if}
        <p class="muted">{t("Check your church's licence before projecting lyrics. Text imported from a web page may include menus: delete what is not the song.")}</p>
      </div>
    {/if}

    <div class="chips" role="group" aria-label={t("Add a section header")}>
      {#each SECTIONS as s}<button onclick={() => insert(s)}>+ {t(s)}</button>{/each}
    </div>
    <div class="chips" role="group" aria-label={t("Slides and colours")}>
      <button onclick={splitHere}>{t("Split slide here")}</button>
      <input type="color" aria-label={t("Text colour")} bind:value={colour} />
      <button onclick={() => paint(colour)}>{t("Colour selection")}</button>
      <button onclick={() => paint(null)}>{t("Clear colour")}</button>
    </div>
    <textarea
      rows="12"
      bind:this={area}
      aria-label={t("Lyrics")}
      placeholder={t("[Verse 1]\nlines...\n\n(blank line = next slide; a lone [Chorus] repeats that section)")}
      bind:value={lyrics}
    ></textarea>
    <textarea rows="4" aria-label={t("Translation (optional, same sections)")} placeholder={t("Translation (optional, same sections)")} bind:value={translation}></textarea>

    <label class="size">{t("Text size")} {size}% <input type="range" min="40" max="100" step="5" bind:value={size} /></label>

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <footer>
      <button onclick={close}>{t("Cancel")}</button>
      <button class="primary" disabled={title.trim().length < 2 || busy} onclick={save}>{id === null ? t("Save song") : t("Update song")}</button>
    </footer>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); }
  .dialog { width: min(40rem, 92vw); max-height: 90vh; overflow-y: auto; padding: 1.25rem; background: var(--surface-app); border: 1px solid var(--outline-2); border-radius: 12px; box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5); display: flex; flex-direction: column; gap: 0.6rem; }
  .dialog:focus { outline: none; }
  .dialog > :global(*) { flex-shrink: 0; }
  header, footer { display: flex; align-items: center; gap: 0.5rem; }
  header { justify-content: space-between; }
  footer { justify-content: flex-end; }
  h2 { margin: 0; font-size: 1.1rem; }
  .row { display: flex; gap: 0.4rem; align-items: center; flex-wrap: wrap; }
  .grow { flex: 1; min-width: 8rem; overflow-wrap: anywhere; }
  .chips { display: flex; gap: 0.3rem; flex-wrap: wrap; }
  .chips button { padding: 0.3rem 0.6rem; font-size: 0.85rem; }
  .size { display: flex; align-items: center; gap: 0.6rem; }
  .hits { display: flex; flex-direction: column; gap: 0.3rem; max-height: 11rem; overflow-y: auto; padding: 0.5rem; background: var(--surface-card); border-radius: 8px; }
  .hit { display: flex; gap: 0.5rem; align-items: center; }
  input, textarea { padding: 0.5rem; font-size: 1rem; box-sizing: border-box; }
  textarea { width: 100%; resize: vertical; }
  button { padding: 0.5rem 0.9rem; font-size: 0.95rem; cursor: pointer; }
  .primary { background: var(--primary); color: var(--on-primary); border: 0; border-radius: 8px; }
  .muted { color: var(--ink-5); margin: 0; }
  .error { color: var(--danger); margin: 0; }
</style>

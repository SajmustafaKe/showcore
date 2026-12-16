<script lang="ts">
  import { onMount } from "svelte";
  import { deleteSong, importSongs, listSongs, searchSongs } from "../lib/api";
  import type { SongHit, SongSummary } from "../lib/types";
  import { t } from "../lib/i18n.svelte";
  import Icon from "../lib/Icon.svelte";
  import SongEditor from "./SongEditor.svelte";

  // The song library: a compact list like Bible Song Pro's (title, add, remove) with TOP's one-click
  // "put it in the service". Clicking a title adds the song (once) and cues it; + only adds.
  let { addSong, run }: { addSong: (id: number, title: string, cue: boolean) => Promise<unknown>; run: (f: () => Promise<unknown>) => Promise<unknown> } = $props();

  let songs = $state<SongSummary[]>([]);
  let query = $state("");
  let hits = $state<SongHit[]>([]);
  let note = $state("");
  let editor = $state<{ id: number | null } | null>(null);
  let confirming = $state<number | null>(null);
  let seq = 0;
  const shown = $derived(query.trim() ? hits : songs.map((s) => ({ ...s, snippet: "" })));
  const reload = () => run(async () => (songs = await listSongs()));

  onMount(() => void reload());
  // Re-runs when the words change and when a song is added, edited or deleted.
  $effect(() => {
    void songs;
    const mine = ++seq;
    const q = query.trim();
    run(async () => {
      const found = q ? await searchSongs(q) : [];
      if (mine === seq) hits = found; // a slower, older answer must not overwrite a newer one
    });
  });

  const importFiles = () =>
    run(async () => {
      const r = await importSongs();
      songs = await listSongs();
      note = r.added + r.duplicates + r.failed.length ? `${t("Imported")} ${r.added}, ${t("already had")} ${r.duplicates}` + (r.failed.length ? `; ${t("failed")}: ${r.failed.join("; ")}` : "") : "";
    });
  const remove = (id: number) =>
    run(async () => {
      await deleteSong(id);
      confirming = null;
      songs = await listSongs();
    });
</script>

<div class="bar">
  <input aria-label={t("Search songs by title or words…")} placeholder={t("Search songs by title or words…")} bind:value={query} />
  <button class="icon" title={t("New song")} aria-label={t("New song")} onclick={() => (editor = { id: null })}><Icon name="plus" /></button>
</div>

<ul>
  {#each shown as song (song.id)}
    <li>
      <button class="title" title={t("Add to the service and cue it")} onclick={() => addSong(song.id, song.title, true)}>
        <span class="name">{song.title}</span>
        {#if song.snippet}<span class="muted snippet">{song.snippet}</span>{/if}
      </button>
      <button class="icon" title={t("Add to service")} aria-label={`${t("Add to service")}: ${song.title}`} onclick={() => addSong(song.id, song.title, false)}><Icon name="plus" /></button>
      <button class="icon" title={t("Edit")} aria-label={`${t("Edit")}: ${song.title}`} onclick={() => (editor = { id: song.id })}><Icon name="pen" /></button>
      <button
        class="icon"
        class:armed={confirming === song.id}
        title={confirming === song.id ? t("Really delete?") : t("Delete")}
        aria-label={`${confirming === song.id ? t("Really delete?") : t("Delete")}: ${song.title}`}
        onclick={() => (confirming === song.id ? remove(song.id) : (confirming = song.id))}
        onblur={() => (confirming = null)}><Icon name="x" /></button>
    </li>
  {:else}
    <li class="muted empty">{query.trim() ? t("No songs match.") : t("No songs yet. Add one with +, or import files.")}</li>
  {/each}
</ul>

<div class="foot">
  <button onclick={importFiles}>{t("Import songs…")}</button>
  <span class="muted">{t(".txt (SongSelect or plain; plain uses the file name as title), SongSelect .usr or OpenLyrics .xml")} {note}</span>
</div>

{#if editor}<SongEditor id={editor.id} close={() => (editor = null)} saved={reload} />{/if}

<style>
  .bar { display: flex; gap: 0.3rem; }
  .bar input { flex: 1; padding: 0.5rem; font-size: 1rem; min-width: 0; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.2rem; }
  li { display: flex; gap: 0.2rem; align-items: stretch; }
  .title { flex: 1; min-width: 0; display: flex; flex-direction: column; align-items: flex-start; text-align: left; padding: 0.45rem 0.6rem; font-size: 0.95rem; }
  .name { overflow-wrap: anywhere; }
  .snippet { font-size: 0.8rem; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; max-width: 100%; }
  .icon { flex: none; width: 2rem; height: 2rem; padding: 0; display: grid; place-items: center; align-self: flex-start; }
  .armed { background: var(--danger); color: var(--on-danger); border-color: var(--danger); }
  .muted { color: var(--ink-5); }
  .empty { padding: 0.5rem 0.2rem; }
  .foot { display: flex; flex-direction: column; gap: 0.3rem; align-items: flex-start; }
  button { cursor: pointer; }
</style>

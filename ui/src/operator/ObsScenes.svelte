<script lang="ts">
  import { onMount } from "svelte";
  import { obsScenes, obsSetScene, onObsStatus } from "../lib/api";
  import { t } from "../lib/i18n.svelte";

  // Scene buttons for OBS: the current program scene is red (on air), like a live slide.
  let scenes = $state<string[] | null>(null);
  let current = $state("");
  let error = $state("");

  async function load() {
    try {
      ({ scenes, current } = await obsScenes());
      error = "";
    } catch (e) {
      error = String(e);
    }
  }
  async function pick(name: string) {
    try {
      await obsSetScene(name);
      current = name;
      error = "";
    } catch (e) {
      error = String(e);
    }
  }
  // An automatic switch (going live or blank) reports here; refresh so the red button follows it.
  onMount(() => onObsStatus((e) => ((error = e), !e && scenes && load())));
</script>

<div class="card">
  {#if scenes}
    <div class="scenes" role="group" aria-label={t("OBS scenes")}>
      {#each scenes as s}
        <button class:on={s === current} aria-pressed={s === current} onclick={() => pick(s)}>{s}</button>
      {:else}
        <span class="muted">{t("OBS has no scenes.")}</span>
      {/each}
    </div>
  {/if}
  <button onclick={load}>{scenes ? t("Refresh scenes") : t("Load OBS scenes")}</button>
  {#if error}<div class="error" role="alert">{error}</div>{/if}
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  .scenes { display: flex; flex-wrap: wrap; gap: 0.3rem; }
  .scenes button { overflow-wrap: anywhere; }
  .on { background: var(--danger); color: var(--on-danger); border-color: var(--danger); }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); font-size: 0.85rem; }
</style>

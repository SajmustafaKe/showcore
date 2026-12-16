<script lang="ts">
  import { onMount } from "svelte";
  import { obsConfig, obsScenes, obsSetConfig } from "../lib/api";
  import { t } from "../lib/i18n.svelte";

  // OBS Studio over its WebSocket: where it is, and which scene to show when something goes live or
  // the screen is blanked. Leave a scene on "Leave OBS alone" to switch by hand only.
  let host = $state("127.0.0.1");
  let port = $state(4455);
  let password = $state("");
  let hasPassword = $state(false);
  let onLive = $state("");
  let onBlank = $state("");
  let scenes = $state<string[]>([]);
  let note = $state("");
  let error = $state("");

  onMount(async () => {
    const c = await obsConfig();
    [host, port, hasPassword, onLive, onBlank] = [c.host, c.port, c.has_password, c.on_live, c.on_blank];
  });

  async function attempt(f: () => Promise<void>) {
    note = error = "";
    try {
      await f();
    } catch (e) {
      error = String(e);
    }
  }
  const save = () =>
    attempt(async () => {
      await obsSetConfig({ host, port, password: password || null, on_live: onLive, on_blank: onBlank });
      hasPassword = hasPassword || !!password;
      password = "";
      note = t("Saved.");
    });
  /** Saves first so the connection uses what is on screen, then reads OBS's scenes. */
  const connect = () =>
    attempt(async () => {
      await save();
      if (error) return;
      scenes = (await obsScenes()).scenes;
      note = t("Connected to OBS.");
    });
  // A saved scene OBS no longer lists must stay selectable, or saving would silently drop it.
  const choices = (current: string) => (current && !scenes.includes(current) ? [current, ...scenes] : scenes);
</script>

<div class="card">
  <div class="muted">{t("In OBS: Tools > WebSocket Server Settings > Enable WebSocket server. Use OBS 33.0.2 or later.")}</div>
  <div class="row">
    <input aria-label={t("OBS address")} bind:value={host} />
    <input type="number" min="1" max="65535" aria-label={t("OBS port")} bind:value={port} style="width: 5.5rem; flex: none" />
  </div>
  <input type="password" autocomplete="off" aria-label={t("OBS WebSocket password")} placeholder={hasPassword ? t("Password saved (type to replace)") : t("Password (if OBS asks for one)")} bind:value={password} />
  <button onclick={connect}>{t("Connect and load scenes")}</button>
  <label class="muted">
    {t("When something goes live, show scene")}
    <select value={onLive} onchange={(e) => ((onLive = e.currentTarget.value), save())}>
      <option value="">{t("Leave OBS alone")}</option>
      {#each choices(onLive) as s}<option value={s}>{s}</option>{/each}
    </select>
  </label>
  <label class="muted">
    {t("When the screen is blanked, show scene")}
    <select value={onBlank} onchange={(e) => ((onBlank = e.currentTarget.value), save())}>
      <option value="">{t("Leave OBS alone")}</option>
      {#each choices(onBlank) as s}<option value={s}>{s}</option>{/each}
    </select>
  </label>
  {#if note}<div class="muted" role="status">{note}</div>{/if}
  {#if error}<div class="error" role="alert">{error}</div>{/if}
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  .row { display: flex; gap: 0.4rem; }
  label { display: flex; flex-direction: column; gap: 0.25rem; }
  input { padding: 0.5rem; font-size: 1rem; min-width: 0; }
  select { padding: 0.4rem 0.5rem; }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); }
</style>

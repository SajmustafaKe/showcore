<script lang="ts">
  import { checkUpdate, openReleasePage, type Update } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import { prefs, setUpdateCheck } from "../lib/prefs.svelte";

  // The update found at start-up (or by the button) is owned by the operator window, which shows it in the bottom bar.
  let { update, found }: { update: Update | null; found: (u: Update) => void } = $props();
  let busy = $state(false);
  let upToDate = $state("");
  let error = $state("");

  async function check() {
    busy = true;
    upToDate = error = "";
    try {
      const u = await checkUpdate();
      if (u.newer) found(u);
      else upToDate = `${t("You have the latest version.")} ${u.current}`;
    } catch (e) {
      error = `${t("Could not check for updates.")} ${e}`;
    } finally {
      busy = false;
    }
  }
</script>

<div class="card">
  <div class="row">
    <button disabled={busy} onclick={check}>{busy ? t("Working…") : t("Check for updates")}</button>
    {#if update}<button onclick={() => openReleasePage()}>{t("Download")} {update.latest}</button>{/if}
  </div>
  <label class="check"><input type="checkbox" checked={prefs.updateCheck} onchange={(e) => setUpdateCheck(e.currentTarget.checked)} /> {t("Check when showcore starts")}</label>
  <div class="muted">{t("This only asks GitHub which version is newest. Nothing is downloaded or installed until you do it.")}</div>
  {#if update}<div role="status">{t("A new version is out:")} {update.latest} ({t("you have")} {update.current})</div>{/if}
  {#if upToDate}<div class="muted" role="status">{upToDate}</div>{/if}
  {#if error}<div class="error" role="alert">{error}</div>{/if}
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  .row { display: flex; gap: 0.4rem; flex-wrap: wrap; }
  .check { display: flex; gap: 0.4rem; align-items: center; font-size: 0.9rem; }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); }
</style>

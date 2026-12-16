<script lang="ts">
  import { onMount } from "svelte";
  import { pcoConfig, pcoImport, pcoPlans, pcoServiceTypes, pcoSetConfig, type PcoNamed } from "../lib/api";
  import { t } from "../lib/i18n.svelte";

  // Planning Center Services: a Personal Access Token, then pick a plan to turn into a new service.
  let appId = $state("");
  let secret = $state("");
  let hasSecret = $state(false);
  let types = $state<PcoNamed[]>([]);
  let plans = $state<PcoNamed[]>([]);
  let type = $state("");
  let plan = $state("");
  let busy = $state(false);
  let note = $state("");
  let skipped = $state<string[]>([]);
  let error = $state("");

  onMount(async () => {
    const c = await pcoConfig();
    [appId, hasSecret] = [c.app_id, c.has_secret];
  });

  async function attempt(f: () => Promise<void>) {
    note = error = "";
    skipped = [];
    busy = true;
    try {
      await f();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
  /** Saves what is on screen first, so the lookup uses it. */
  const connect = () =>
    attempt(async () => {
      await pcoSetConfig(appId, secret || null);
      hasSecret = hasSecret || !!secret;
      secret = "";
      types = await pcoServiceTypes();
      plans = [];
      plan = "";
      type = types[0]?.id ?? "";
      if (type) plans = await pcoPlans(type);
      plan = plans[0]?.id ?? "";
    });
  const pickType = (id: string) =>
    attempt(async () => {
      type = id;
      plans = await pcoPlans(id);
      plan = plans[0]?.id ?? "";
    });
  const doImport = () =>
    attempt(async () => {
      const name = plans.find((p) => p.id === plan)?.name ?? "";
      const r = await pcoImport(type, plan, name);
      skipped = r.skipped;
      note = `${t("New service made.")} ${t("Songs")}: ${r.songs}. ${t("Other items")}: ${r.texts}.`;
    });
</script>

<div class="card" aria-busy={busy}>
  <div class="muted">{t("In Planning Center: api.planningcenteronline.com/oauth/applications > Personal Access Token. Paste the Application ID and Secret.")}</div>
  <input aria-label={t("Planning Center application ID")} placeholder={t("Application ID")} autocomplete="off" bind:value={appId} />
  <input type="password" autocomplete="off" aria-label={t("Planning Center secret")} placeholder={hasSecret ? t("Secret saved (type to replace)") : t("Secret")} bind:value={secret} />
  <button onclick={connect} disabled={busy}>{busy ? t("Working…") : t("Connect and load plans")}</button>
  {#if types.length}
    <label class="muted">
      {t("Service type")}
      <select value={type} onchange={(e) => pickType(e.currentTarget.value)} disabled={busy}>
        {#each types as s}<option value={s.id}>{s.name}</option>{/each}
      </select>
    </label>
    <label class="muted">
      {t("Plan")}
      <select bind:value={plan} disabled={busy}>
        {#each plans as p}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
    <button onclick={doImport} disabled={busy || !plan}>{busy ? t("Working…") : t("Import as a new service")}</button>
  {/if}
  {#if note}<div class="muted" role="status">{note}</div>{/if}
  {#if skipped.length}
    <div class="muted">{t("Left out:")}</div>
    <ul class="muted">{#each skipped as s}<li>{s}</li>{/each}</ul>
  {/if}
  {#if error}<div class="error" role="alert">{error}</div>{/if}
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  label { display: flex; flex-direction: column; gap: 0.25rem; }
  input { padding: 0.5rem; font-size: 1rem; min-width: 0; }
  select { padding: 0.4rem 0.5rem; }
  ul { margin: 0; padding-left: 1.2rem; }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); }
</style>

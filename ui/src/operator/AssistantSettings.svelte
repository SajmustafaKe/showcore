<script lang="ts">
  import { onMount } from "svelte";
  import { assistantConfig, assistantModels, assistantSetConfig, assistantTest } from "../lib/api";
  import { t } from "../lib/i18n.svelte";

  // Which model answers the Assistant. The key stays on this computer and is only sent to the service chosen.
  let { onsaved }: { onsaved?: () => void } = $props();
  const providers = [
    ["nvidia", "NVIDIA (free developer API)", "nvidia/nemotron-3.5-lightning-30b-a3b"],
    ["anthropic", "Anthropic (Claude)", "claude-sonnet-4-5"],
    ["openai", "OpenAI or compatible", "gpt-4o-mini"],
  ] as const;
  let provider = $state("nvidia");
  let baseUrl = $state("");
  let model = $state("");
  let notes = $state("");
  let key = $state("");
  let hasKey = $state(false);
  let models = $state<string[]>([]);
  let note = $state("");
  let error = $state("");
  let busy = $state(false);

  // The service lists embedding, safety and speech models too; they cannot chat.
  const chatty = (id: string) => !/embed|rerank|reward|guard|clip|parakeet|riva|detector|gliner|nemoguard|nemoretriever/i.test(id);
  const example = $derived(providers.find((p) => p[0] === provider)?.[2] ?? "");

  onMount(async () => {
    const c = await assistantConfig();
    [provider, baseUrl, model, notes, hasKey] = [c.provider || "nvidia", c.base_url, c.model, c.notes, c.has_key];
    if (hasKey) await loadModels();
  });

  /** Fills the model list from the service itself; a failure only leaves the list empty. */
  async function loadModels() {
    try {
      // Newest Nemotron first (3.5 sorts after 3 in reverse), then the rest.
      const found = (await assistantModels(provider, baseUrl, key || null)).filter(chatty);
      models = [...found.filter((m) => /nemotron/i.test(m)).reverse(), ...found.filter((m) => !/nemotron/i.test(m))];
      // A saved name the service does not list (a typo, or a model since withdrawn) is replaced.
      if (!models.includes(model)) model = models.includes(example) ? example : "";
    } catch {
      models = [];
    }
  }
  function pickProvider(id: string) {
    provider = id;
    models = [];
    model = "";
    if (hasKey) void loadModels();
  }
  async function save() {
    await assistantSetConfig(provider, baseUrl, model || example, key || null, notes);
    hasKey = hasKey || !!key;
    model ||= example;
    key = "";
  }
  async function attempt(f: () => Promise<string>) {
    note = error = "";
    busy = true;
    try {
      note = await f();
      onsaved?.();
    } catch (e) {
      error = String(e);
    }
    busy = false;
  }
  const saveOnly = () => attempt(async () => (await save(), await loadModels(), t("Saved.")));
  /** Tests what is typed, saved or not; a connection that works is kept. */
  const test = () =>
    attempt(async () => {
      const said = await assistantTest(provider, baseUrl, model || example, key || null);
      await save();
      await loadModels();
      return `${t("Connected and saved. The model said:")} ${said}`;
    });
</script>

<div class="card" aria-busy={busy}>
  <label class="muted">
    {t("Provider")}
    <select value={provider} onchange={(e) => pickProvider(e.currentTarget.value)} aria-label={t("Assistant provider")}>
      {#each providers as [id, name]}<option value={id}>{name}</option>{/each}
    </select>
  </label>
  {#if provider === "nvidia"}
    <div class="muted">{t("Get a key at build.nvidia.com (it starts with nvapi-). Free access is for development and may be rate limited; Swahili may be weaker than with the paid services.")}</div>
  {/if}
  {#if provider !== "nvidia"}
    <input aria-label={t("Assistant address")} placeholder={provider === "anthropic" ? "https://api.anthropic.com" : "https://api.openai.com/v1"} autocomplete="off" bind:value={baseUrl} />
  {/if}
  <input type="password" autocomplete="off" aria-label={t("Assistant key")} placeholder={hasKey ? t("Key saved (type to replace)") : t("Paste your key")} bind:value={key} />
  {#if hasKey}<div class="muted" role="status">{t("A key is saved on this computer.")}</div>{/if}
  {#if models.length}
    <label class="muted">
      {t("Model")}
      <select bind:value={model} aria-label={t("Assistant model")}>
        {#if !model}<option value="">{t("Choose a model")}</option>{/if}
        {#each models as m}<option value={m}>{m}</option>{/each}
      </select>
    </label>
  {:else}
    <input aria-label={t("Assistant model")} placeholder={example} autocomplete="off" bind:value={model} />
    <div class="muted">{t("The model list appears once a key is saved.")}</div>
  {/if}
  <label class="muted">
    {t("House notes: tell the Assistant how your church works")}
    <textarea rows="4" maxlength="2000" aria-label={t("House notes")} placeholder={t("Our offering slide is titled Sadaka. Announcements come after the second song.")} bind:value={notes}></textarea>
  </label>
  <div class="row">
    <button onclick={test} disabled={busy || (!key && !hasKey)}>{busy ? t("Working…") : t("Test connection")}</button>
    <button onclick={saveOnly} disabled={busy}>{t("Save")}</button>
  </div>
  {#if note}<div class="muted" role="status">{note}</div>{/if}
  {#if error}<div class="error" role="alert">{error}</div>{/if}
  <p class="muted privacy">{t("The Assistant sends your messages, the service order, song titles and (if you tick it) what the microphone heard to the service you choose above.")}</p>
</div>

<style>
  .card { display: flex; flex-direction: column; gap: 0.5rem; }
  label { display: flex; flex-direction: column; gap: 0.25rem; }
  input { padding: 0.5rem; font-size: 1rem; min-width: 0; }
  select { padding: 0.4rem 0.5rem; }
  textarea { padding: 0.5rem; font: inherit; resize: vertical; }
  .row { display: flex; gap: 0.5rem; }
  .privacy { margin: 0.4rem 0 0; padding-top: 0.6rem; border-top: 1px solid var(--outline-1); }
  .muted { color: var(--ink-5); font-size: 0.85rem; }
  .error { color: var(--danger); }
</style>

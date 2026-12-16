<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { deleteService, exportService, importService, listServices, newService, onEngineEvent, openService, renameService } from "../lib/api";
  import type { ServiceList } from "../lib/types";

  // Destructive service-wide actions (e.g. emptying the open service) are passed in by the operator.
  let { children }: { children?: Snippet } = $props();

  let list = $state<ServiceList>({ services: [], current: null });
  let name = $state("");
  let armed = $state<number | null>(null);
  let error = $state("");
  let notice = $state("");

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
      error = "";
    } catch (e) {
      error = String(e);
    }
    list = await listServices();
  }

  // Run an action that makes `name` the typed name, then clear the box on success.
  const withName = (action: (name: string) => Promise<unknown>) =>
    run(async () => {
      await action(name);
      name = "";
    });

  const exportOpen = () =>
    run(async () => {
      const done = await exportService();
      notice = done
        ? `${t("Saved to")} ${done.path}` + (done.skipped ? ` (${done.skipped} ${t("song item(s) left out: the song was deleted")})` : "")
        : "";
    });

  onMount(() => {
    run(async () => {});
    // Item counts change as the running order is edited.
    return onEngineEvent(() => run(async () => {}));
  });
</script>

<details class="services" open>
  <summary>{t("Services")} ({list.services.length})</summary>
  {#each list.services as service}
    <div class="row">
      <span class="grow" class:current={service.id === list.current}>
        {service.name} <span class="muted">· {service.items} {service.items === 1 ? t("item") : t("items")}</span>
      </span>
      {#if service.id === list.current}
        <span class="muted">{t("open")}</span>
      {:else}
        <button onclick={() => run(() => openService(service.id))}>{t("Open")}</button>
        <button
          onclick={() => (armed === service.id ? ((armed = null), run(() => deleteService(service.id))) : (armed = service.id))}
          onblur={() => (armed = null)}
        >
          {armed === service.id ? t("Really delete?") : t("Delete")}
        </button>
      {/if}
    </div>
  {/each}
  <div class="row">
    <input class="grow" aria-label={t("Service name")} placeholder={t("Service name")} bind:value={name} />
    <button onclick={() => withName((n) => newService(n, false))}>{t("New empty")}</button>
    <button onclick={() => withName((n) => newService(n, true))}>{t("Copy open service as…")}</button>
    <button onclick={() => withName(renameService)}>{t("Rename open service")}</button>
  </div>
  <div class="row">
    <button onclick={exportOpen}>{t("Export open service…")}</button>
    <button onclick={() => run(async () => { notice = ""; await importService(); })}>{t("Import service…")}</button>
    {#if notice}<span class="muted">{notice}</span>{/if}
  </div>
  {@render children?.()}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</details>

<style>
  .services { padding: 0 1rem; }
  .row { display: flex; flex-wrap: wrap; gap: 0.5rem 0.75rem; align-items: center; margin: 0.2rem 0; }
  .grow { flex: 1; }
  .current { font-weight: 600; }
  .muted { color: var(--ink-5); }
  button { padding: 0.5rem 0.9rem; font-size: 0.95rem; cursor: pointer; }
  input { padding: 0.5rem; font-size: 1rem; min-width: 0; }
  .error { color: var(--danger); }
</style>

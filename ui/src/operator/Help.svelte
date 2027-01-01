<script lang="ts">
  import { onMount } from "svelte";
  import { trapTab } from "../lib/dialog";
  import { render, search } from "../lib/help";
  import { i18n, t } from "../lib/i18n.svelte";

  let { close }: { close: () => void } = $props();

  let dialog: HTMLElement;
  let input: HTMLInputElement;
  let content: HTMLElement;
  let q = $state("");
  let picked = $state("");
  const opener = document.activeElement as HTMLElement | null;
  onMount(() => {
    input.focus();
    return () => opener?.focus();
  });

  const shown = $derived(search(q));
  const current = $derived(shown.find((s) => s.id === picked) ?? shown[0]);
  const groups = $derived([...new Set(shown.map((s) => s.group))]);

  function go(id: string) {
    picked = id;
    content.scrollTop = 0;
  }
  function follow(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest<HTMLElement>("a[data-go]");
    if (!a) return;
    e.preventDefault();
    q = "";
    go(a.dataset.go!);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="help-title" tabindex="-1" bind:this={dialog} onkeydown={(e) => trapTab(e, dialog)}>
    <header>
      <h2 id="help-title">{t("Help")}</h2>
      <button onclick={close} aria-label={t("Close")}>✕</button>
    </header>
    <div class="body">
      <nav aria-label={t("Help topics")}>
        <input type="search" bind:this={input} bind:value={q} placeholder={t("Search the guide")} aria-label={t("Search the guide")} />
        <div class="list">
        {#each groups as group}
          <h3>{t(group)}</h3>
          {#each shown.filter((s) => s.group === group) as s}
            <button class="topic" class:on={s.id === current?.id} aria-current={s.id === current?.id} onclick={() => go(s.id)}>{s.title}</button>
          {/each}
        {:else}
          <p class="none">{t("Nothing matches.")}</p>
        {/each}
        {#if i18n.lang === "sw"}<p class="none">{t("The guide is written in English.")}</p>{/if}
        </div>
      </nav>
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
      <article bind:this={content} onclick={follow}>
        {#if current}
          <h2>{current.title}</h2>
          {@html render(current.body)}
        {/if}
      </article>
    </div>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); }
  .dialog { width: min(64rem, 94vw); height: min(44rem, 88vh); padding: 1.25rem; background: var(--surface-app); border: 1px solid var(--outline-2); border-radius: 12px; box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5); display: flex; flex-direction: column; gap: 0.75rem; }
  .dialog:focus { outline: none; }
  header { display: flex; align-items: center; justify-content: space-between; }
  header h2 { margin: 0; font-size: 1.1rem; }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: 15rem 1fr; gap: 1.25rem; }
  nav { min-height: 0; display: flex; flex-direction: column; }
  nav input { margin-bottom: 0.5rem; }
  .list { overflow-y: auto; display: flex; flex-direction: column; gap: 0.15rem; padding-right: 0.25rem; }
  nav h3 { margin: 0.75rem 0 0.25rem; font-size: 0.75rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-5); }
  .topic { text-align: left; border: 0; box-shadow: none; background: none; padding: 0.35rem 0.5rem; border-radius: 6px; }
  .topic.on { background: var(--surface-card); box-shadow: var(--shadow); border-left: 0; outline: 1px solid var(--primary); }
  .none { color: var(--ink-5); font-size: 0.85rem; }
  article { overflow-y: auto; padding-right: 0.5rem; line-height: 1.55; max-width: 46rem; }
  article h2 { margin: 0 0 0.75rem; font-size: 1.25rem; }
  article :global(h3) { margin: 1.25rem 0 0.35rem; font-size: 1rem; }
  article :global(p), article :global(ul), article :global(ol) { margin: 0.5rem 0; }
  article :global(table) { border-collapse: collapse; margin: 0.75rem 0; font-size: 0.9rem; }
  article :global(th), article :global(td) { text-align: left; vertical-align: top; padding: 0.35rem 0.6rem; border-bottom: 1px solid var(--outline-2); }
  article :global(code) { font-family: ui-monospace, Menlo, monospace; font-size: 0.85em; background: var(--surface-gray-2); padding: 0.1em 0.3em; border-radius: 4px; }
  article :global(pre) { overflow-x: auto; padding: 0.6rem 0.8rem; background: var(--surface-gray-2); border-radius: 8px; }
  article :global(pre code) { background: none; padding: 0; }
  article :global(a) { color: var(--primary); }
</style>

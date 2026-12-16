<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import { trapTab } from "../lib/dialog";
  import { i18n, setLang, t } from "../lib/i18n.svelte";
  import { prefs, setLayout, setTheme, type Layout, type Theme } from "../lib/prefs.svelte";

  // `children` holds the operator's set-once options, which share the operator's state.
  let { close, children }: { close: () => void; children?: Snippet } = $props();

  const layouts: [Layout, string, string][] = [
    ["a", "A · Cards", "Classic three columns with a plain header, restyled with cards."],
    ["b", "B · Command bar", "Outlook-style command bar with icons, and the library tabs as a side rail."],
    ["c", "C · Island", "Fcode style: top bar with search, labelled icon rail, flat sidebar and floating cards."],
  ];
  let dialog: HTMLElement;
  const opener = document.activeElement as HTMLElement | null;
  onMount(() => {
    dialog.focus();
    return () => opener?.focus();
  });
  const themes: [Theme, string][] = [["dark", "Dark"], ["light", "Light"], ["system", "System"]];
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="settings-title" tabindex="-1" bind:this={dialog} onkeydown={(e) => trapTab(e, dialog)}>
    <header>
      <h2 id="settings-title">{t("Settings")}</h2>
      <button onclick={close} aria-label={t("Close")}>✕</button>
    </header>

    <h3>{t("Layout")}</h3>
    <div class="cards">
      {#each layouts as [id, name, blurb]}
        <button class="choice" class:on={prefs.layout === id} onclick={() => setLayout(id)}>
          <b>{name}</b>
          <span>{t(blurb)}</span>
        </button>
      {/each}
    </div>

    <h3>{t("Theme")}</h3>
    <div class="seg">
      {#each themes as [id, name]}
        <button class:on={prefs.theme === id} onclick={() => setTheme(id)}>{t(name)}</button>
      {/each}
    </div>

    <h3>{t("Language")}</h3>
    <select value={i18n.lang} onchange={(e) => setLang(e.currentTarget.value === "sw" ? "sw" : "en")}>
      <option value="en">English</option>
      <option value="sw">Kiswahili</option>
    </select>

    {@render children?.()}
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); }
  .dialog { width: min(40rem, 92vw); max-height: 90vh; overflow-y: auto; padding: 1.25rem; background: var(--surface-app); border: 1px solid var(--outline-2); border-radius: 12px; box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5); display: flex; flex-direction: column; gap: 0.5rem; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font-size: 1.1rem; }
  .dialog:focus { outline: none; }
  .dialog > :global(*) { flex-shrink: 0; }
  .dialog :global(h3) { margin: 0.75rem 0 0; font-size: 0.75rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-5); }
  .cards { display: grid; grid-template-columns: repeat(3, 1fr); gap: 0.6rem; }
  .choice { display: flex; flex-direction: column; gap: 0.25rem; align-items: flex-start; text-align: left; padding: 0.75rem; border-radius: 8px; }
  .choice span { color: var(--ink-5); font-size: 0.8rem; }
  .choice.on { border-color: var(--primary); box-shadow: 0 0 0 1px var(--primary); }
  .seg { display: inline-flex; align-self: flex-start; background: var(--surface-gray-2); border-radius: 8px; padding: 2px; }
  .seg button { border: 0; box-shadow: none; background: none; padding: 0.35rem 0.9rem; border-radius: 6px; }
  .seg button.on { background: var(--surface-card); box-shadow: var(--shadow); }
  select { align-self: flex-start; padding: 0.35rem 0.5rem; }
</style>

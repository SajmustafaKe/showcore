<script lang="ts">
  import { addMedia, listThemes, setLook, updateTheme } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import type { Look, ThemeEntry } from "../lib/types";

  // BSP-style strip: output mode, what sits behind the text, and the active theme's background type.
  // "mode" is the live Full / Lower third switch; "output" is the set-once backdrop and theme background (in Settings).
  let { look, tick, fail, part }: { look: Look; tick: string; fail: (e: unknown) => void; part: "mode" | "output" } = $props();

  let active = $state<ThemeEntry | null>(null);
  $effect(() => {
    void tick; // a theme edit elsewhere (Themes tab) changes what this shows
    listThemes().then((l) => (active = l.themes.find((t) => t.id === l.active) ?? null), fail);
  });

  const save = (next: Look) => setLook(next).catch(fail);
  const backdrops = [
    ["theme", "Theme"],
    ["green", "Green"],
    ["transparent", "Off"],
  ] as const;
  const colorValue = $derived(look.backdrop.kind === "color" ? look.backdrop.value : "#0b3d91");

  async function setBackground(kind: "color" | "image" | "video", value: string) {
    if (!active) return;
    try {
      await updateTheme(active.id, { ...active.theme, background: { kind, value } });
    } catch (e) {
      fail(e);
    }
  }
  const pick = (kind: "image" | "video") => (e: Event) => {
    const input = e.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (file) addMedia(file).then((path) => setBackground(kind, path), fail);
  };
</script>

<div class="strip2">
  {#if part === "mode"}
  <div class="line">
    <span class="muted">{t("Mode")}</span>
    <span class="seg">
      <button class:active={!look.lower_third} onclick={() => save({ ...look, lower_third: false })}>{t("Full")}</button>
      <button class:active={look.lower_third} onclick={() => save({ ...look, lower_third: true })}>{t("Lower third")}</button>
    </span>
  </div>
  {:else}
  <div class="line">
    <span class="muted">{t("Behind")}</span>
    <span class="seg">
      {#each backdrops as [kind, label]}
        <button class:active={look.backdrop.kind === kind} onclick={() => save({ ...look, backdrop: { kind } })}>{t(label)}</button>
      {/each}
      <input
        type="color"
        class:active={look.backdrop.kind === "color"}
        title={t("A plain colour behind the text")}
        value={colorValue}
        onchange={(e) => save({ ...look, backdrop: { kind: "color", value: e.currentTarget.value } })}
      />
    </span>
  </div>
  <div class="line">
    <span class="muted">{t("Theme background")}</span>
    <span class="seg">
      <input
        type="color"
        class:active={active?.theme.background.kind === "color"}
        title={t("Plain colour")}
        value={active?.theme.background.kind === "color" ? active.theme.background.value : "#000000"}
        onchange={(e) => setBackground("color", e.currentTarget.value)}
      />
      <label class:active={active?.theme.background.kind === "image"}>{t("Image")}<input type="file" accept="image/*" onchange={pick("image")} /></label>
      <label class:active={active?.theme.background.kind === "video"}>{t("Video")}<input type="file" accept="video/*" onchange={pick("video")} /></label>
    </span>
  </div>
  {/if}
</div>

<style>
  .strip2 { display: grid; gap: 0.35rem; padding: 0.5rem; background: var(--surface-card); border-radius: 6px; }
  .line { display: flex; align-items: center; gap: 0.5rem; justify-content: space-between; font-size: 0.85rem; }
  .seg { display: inline-flex; align-items: stretch; }
  .seg > :global(*) { border-radius: 0; margin: 0; padding: 0.25rem 0.6rem; font-size: 0.8rem; border: 1px solid var(--outline-3); cursor: pointer; background: var(--surface-gray-2); color: var(--ink-9); }
  .seg > :global(*:first-child) { border-radius: 8px 0 0 8px; }
  .seg > :global(*:last-child) { border-radius: 0 8px 8px 0; }
  .seg > :global(.active) { background: var(--primary); color: var(--on-primary); }
  .seg > :global(.active:hover) { background: var(--primary); filter: brightness(1.1); }
  /* File pickers stay in the tab order; the label shows the focus ring. */
  label { position: relative; }
  label > input[type="file"] { position: absolute; inset: 0; opacity: 0; width: 100%; height: 100%; padding: 0; border: 0; cursor: pointer; }
  label:focus-within { outline: 2px solid var(--primary); outline-offset: 2px; }
  input[type="color"] { padding: 0; width: 2rem; height: auto; }
</style>

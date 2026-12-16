<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { addMedia, addTheme, deleteTheme, listThemes, mediaUrl, setActiveTheme, updateTheme } from "../lib/api";
  import type { Theme, ThemeEntry } from "../lib/types";

  const FONTS = [
    "Georgia, serif",
    "Times New Roman, serif",
    "Arial, sans-serif",
    "Verdana, sans-serif",
    "Trebuchet MS, sans-serif",
    "Courier New, monospace",
  ];

  let themes = $state<ThemeEntry[]>([]);
  let active = $state(0);
  let editingId = $state<number | null>(null);
  let name = $state("");
  let font = $state(FONTS[0]);
  let textColor = $state("#ffffff");
  let bgKind = $state<"color" | "image" | "video">("color");
  let bgColor = $state("#000000");
  let bgImage = $state("");
  let bgVideo = $state("");
  let dim = $state(40);
  let textSize = $state(100);
  let armed = $state(false);
  let error = $state("");

  const draft = $derived<Theme>({
    name,
    font,
    text_color: textColor,
    background: {
      kind: bgKind,
      value: bgKind === "color" ? bgColor : bgKind === "image" ? bgImage : bgVideo,
    },
    dim,
    text_size: textSize,
  });
  const swatchBackground = $derived(
    bgKind === "color" || bgKind === "video"
      ? bgKind === "color"
        ? bgColor
        : "#000"
      : bgImage
        ? `linear-gradient(rgba(0,0,0,${dim / 100}), rgba(0,0,0,${dim / 100})), center / cover url("${mediaUrl(bgImage)}")`
        : "#000",
  );

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
      error = "";
    } catch (e) {
      error = String(e);
    }
  }

  async function reload() {
    const list = await listThemes();
    themes = list.themes;
    active = list.active;
  }

  function fill(theme: Theme) {
    name = theme.name;
    font = theme.font;
    textColor = theme.text_color;
    bgKind = theme.background.kind;
    if (theme.background.kind === "color") bgColor = theme.background.value;
    else if (theme.background.kind === "image") bgImage = theme.background.value;
    else bgVideo = theme.background.value;
    dim = theme.dim;
    textSize = theme.text_size ?? 100;
  }

  function edit(entry: ThemeEntry) {
    editingId = entry.id;
    fill(entry.theme);
  }

  function reset() {
    editingId = null;
    fill({ name: "", font: FONTS[0], text_color: "#ffffff", background: { kind: "color", value: "#000000" }, dim: 40, text_size: 100 });
    bgImage = "";
    bgVideo = "";
  }

  const save = () =>
    run(async () => {
      if (editingId === null) await addTheme(draft);
      else await updateTheme(editingId, draft);
      reset();
      await reload();
    });

  const choose = (id: number) =>
    run(async () => {
      await setActiveTheme(id);
      await reload();
    });

  const remove = (id: number) =>
    run(async () => {
      await deleteTheme(id);
      if (editingId === id) reset();
      await reload();
    });

  const pickImage = (e: Event) => {
    const file = (e.target as HTMLInputElement).files?.[0];
    if (file)
      run(async () => {
        bgImage = await addMedia(file);
        bgKind = "image";
      });
  };

  const pickVideo = (e: Event) => {
    const file = (e.target as HTMLInputElement).files?.[0];
    if (file)
      run(async () => {
        bgVideo = await addMedia(file);
        bgKind = "video";
      });
  };

  onMount(() => {
    reset();
    run(reload);
  });
</script>

<details class="themes" open>
  <summary>{t("Themes")} ({themes.length})</summary>
  {#each themes as entry}
    <div class="row">
      <label class="grow">
        <input type="radio" name="active-theme" checked={entry.id === active} onchange={() => choose(entry.id)} />
        {entry.theme.name}
      </label>
      <button onclick={() => edit(entry)}>{t("Edit")}</button>
      {#if entry.id !== 1}
        <button onclick={() => (armed ? ((armed = false), remove(entry.id)) : (armed = true))} onblur={() => (armed = false)}>
          {armed ? t("Really delete?") : t("Delete")}
        </button>
      {/if}
    </div>
  {/each}

  <h3>{editingId === null ? t("New theme") : t("Edit theme")}</h3>
  <div class="form">
    <input aria-label={t("Name")} placeholder={t("Name")} bind:value={name} />
    <label>{t("Font")} <select bind:value={font}>{#each FONTS as f}<option>{f}</option>{/each}</select></label>
    <label>{t("Text")} <input type="color" bind:value={textColor} /></label>
    <label><input type="radio" value="color" bind:group={bgKind} /> {t("Colour")} <input type="color" bind:value={bgColor} /></label>
    <label>
      <input type="radio" value="image" bind:group={bgKind} /> {t("Image")}
      <input type="file" accept=".png,.jpg,.jpeg,.webp,.gif" onchange={pickImage} />
    </label>
    <label>
      <input type="radio" value="video" bind:group={bgKind} /> {t("Video")}
      <input type="file" accept=".mp4,.m4v,.mov,.webm" onchange={pickVideo} />
    </label>
    <label>{t("Text size")} {textSize}% <input type="range" min="40" max="100" step="5" bind:value={textSize} /></label>
    <label>{t("Dim image/video")} {dim}% <input type="range" min="0" max="100" bind:value={dim} /></label>
  </div>
  <div class="swatch" style:background={swatchBackground} style:color={textColor} style:font-family={font} style:font-size="{1.2 * textSize / 100}rem">
    {#if bgKind === "video" && bgVideo}
      <video src={mediaUrl(bgVideo)} muted loop autoplay playsinline></video>
      <div class="dim" style:background="rgba(0,0,0,{dim / 100})"></div>
    {/if}
    <span>{t("Amazing grace! how sweet the sound")}</span>
  </div>
  <button onclick={save}>{editingId === null ? t("Save theme") : t("Update theme")}</button>
  {#if editingId !== null}<button onclick={reset}>{t("Cancel")}</button>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</details>

<style>
  .themes { padding: 0 1rem; }
  .row { display: flex; flex-wrap: wrap; gap: 0.5rem 0.75rem; align-items: center; margin: 0.2rem 0; }
  .grow { flex: 1; }
  .form input[type="file"] { max-width: 100%; font-size: 0.8rem; }
  .form { display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center; margin: 0.4rem 0; }
  .swatch { position: relative; overflow: hidden; padding: 1.2rem; margin: 0.4rem 0; text-align: center; font-size: 1.2rem; border-radius: 4px; }
  .swatch video, .swatch .dim { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .swatch span { position: relative; }
  button { padding: 0.5rem 0.9rem; font-size: 0.95rem; cursor: pointer; }
  input:not([type]) { padding: 0.5rem; font-size: 1rem; }
  .error { color: var(--danger); }
</style>

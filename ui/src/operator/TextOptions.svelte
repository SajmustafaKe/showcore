<script lang="ts">
  import { setLook } from "../lib/api";
  import { t } from "../lib/i18n.svelte";
  import type { Look, Translations } from "../lib/types";

  // Settings that change how text is worded or drawn on every output.
  let { look, translations, fail }: { look: Look; translations: Translations; fail: (e: unknown) => void } = $props();

  const save = (next: Look) => setLook(next).catch(fail);
  const others = $derived(translations.names.filter((n) => n !== translations.active));
</script>

<div class="opts">
  <label><input type="checkbox" checked={look.short_book_names} onchange={(e) => save({ ...look, short_book_names: e.currentTarget.checked })} /> {t("Short book names (Gen 1:1)")}</label>
  <label><input type="checkbox" checked={look.hide_version} onchange={(e) => save({ ...look, hide_version: e.currentTarget.checked })} /> {t("Hide Bible version in the reference")}</label>
  <label><input type="checkbox" checked={look.upper_songs} onchange={(e) => save({ ...look, upper_songs: e.currentTarget.checked })} /> {t("Song text in CAPITALS")}</label>
  <label><input type="checkbox" checked={look.hide_song_translation} onchange={(e) => save({ ...look, hide_song_translation: e.currentTarget.checked })} /> {t("Hide song translation")}</label>
  <label>
    {t("Second Bible")}
    <select
      value={look.second_translation ?? ""}
      onchange={(e) => save({ ...look, second_translation: e.currentTarget.value || null })}
    >
      <option value="">{t("None")}</option>
      {#each others as name}<option value={name}>{name}</option>{/each}
    </select>
  </label>
</div>

<style>
  .opts { display: grid; gap: 0.5rem; font-size: 0.9rem; }
  label { display: flex; align-items: center; gap: 0.5rem; justify-content: flex-start; }
  select { margin-left: auto; }
</style>

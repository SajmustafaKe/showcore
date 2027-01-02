import type { Page } from "@playwright/test";

/** Calls the page made to the (stubbed) Tauri backend, as `{ cmd, args }`. Read with `calls(page)`. */
export type Call = { cmd: string; args: Record<string, unknown> };

/**
 * Replaces the Tauri bridge before the app loads so the real UI runs in a plain browser.
 * Anything not listed answers `[]` for `list_*` and `null` otherwise. Fixture: one song, two themes.
 */
export async function stubBackend(page: Page) {
  await page.addInitScript(() => {
    const w = window as any;
    const theme = { name: "Default", font: "Georgia, serif", text_color: "#ffffff", background: { kind: "color", value: "#000000" }, dim: 0, text_size: 100 };
    const frame = {
      title: null, lines: [], theme, countdown_to: null, alert: null, lower_third: false, transparent: false,
      second: null, ink: [], media: null, boxes: [], fill: null, timer: null, poll: null,
    };
    const look = { lower_third: false, backdrop: "theme", second_translation: null, short_book_names: false, hide_version: false, upper_songs: false, hide_song_translation: false };
    const snapshot = {
      service: { name: "Test service", items: [] }, live: { on_screen: { kind: "blank" }, slide: 0 }, labels: [], frame,
      slides: [], verses_per_slide: 1, slide_count: 0, missing_text: false, undo_depth: 0, look, next_up: null,
    };
    const song = { title: "Amazing Grace", lyrics: "[Verse 1]\nAmazing grace\nHow sweet the sound", translation: "", text_size: 100 };
    const answers: Record<string, unknown> = {
      snapshot, current_frame: frame, list_translations: { names: [], active: "" }, check_update: { current: "0.0.0", latest: "0.0.0", newer: false, url: "" }, list_themes: { themes: [{ id: 1, theme }], active: 1 },
      list_services: { services: [], current: null }, list_songs: [{ id: 1, title: song.title }], get_song: song,
      search_songs: [{ id: 7, title: "Upewe Sifa (mine)", snippet: "" }],
      find_lyrics: [{ title: "Upewe Sifa", artist: "Papa Smile", lyrics: "[Verse 1]\nWewe ni mkuu", source: "lrclib.net", language: "sw" }],
      import_lyrics_page: { title: "Page song", artist: "", lyrics: "Line one\nLine two", source: "example.org", language: "" },
      voice_status: { model: false, running: false, cloud: false }, voice_config: { engine: "local", has_key: false },
    };
    w.__calls = [];
    w.__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        w.__calls.push({ cmd, args });
        if (cmd in answers) return answers[cmd];
        return cmd.startsWith("list_") ? [] : null;
      },
    };
  });
}

export const calls = (page: Page, cmd: string) =>
  page.evaluate((c) => (window as any).__calls.filter((x: Call) => x.cmd === c) as Call[], cmd);

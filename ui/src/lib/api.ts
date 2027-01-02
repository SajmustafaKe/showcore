import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Command, PassageRef, DeckSlide, Frame, MediaKind, ServiceItem, Look, ParsedReference, ServiceList, Snapshot, Stroke, Song, SongHit, SongSummary, Theme, ThemeList, Translations, VerseHit } from "./types";

export const snapshot = () => invoke<Snapshot>("snapshot");
export const currentFrame = () => invoke<Frame>("current_frame");
export const setLook = (look: Look) => invoke<void>("set_look", { look });
export const send = (cmd: Command) => invoke<void>("send", { cmd });
export const completeReference = (text: string) => invoke<string | null>("complete_reference", { text });
export type LyricsHit = { title: string; artist: string; lyrics: string; source: string; language: string };
export const findLyrics = (title: string, artist: string, lang: string) => invoke<LyricsHit[]>("find_lyrics", { title, artist, lang });
export const importLyricsPage = (url: string) => invoke<LyricsHit>("import_lyrics_page", { url });
export const importBibles = () => invoke<string[]>("import_bibles");
export const parseReference = (text: string) => invoke<ParsedReference | null>("parse_reference", { text });
/** Songs whose title or lyrics contain every word typed. */
export const searchVerses = (query: string, limit = 30) => invoke<VerseHit[]>("search_verses", { query, limit });
export const listTranslations = () => invoke<Translations>("list_translations");
export const setTranslation = (name: string) => invoke<void>("set_translation", { name });
export const searchSongs = (query: string) => invoke<SongHit[]>("search_songs", { query });
export const stage = () => invoke<{ current: Frame; next: Frame | null; message: string; notes: string | null }>("stage");
export const setInk = (strokes: Stroke[]) => invoke<void>("set_ink", { strokes });
export type VoiceStatus = { model: boolean; running: boolean; cloud: boolean };
export type VoiceSettings = { engine: "local" | "tinyasr" | "deepgram"; has_key: boolean };
export type Heard = { text: string; suggestion: ParsedReference | null };
export const voiceConfig = () => invoke<VoiceSettings>("voice_config");
export const voiceSetConfig = (engine: string, key?: string) => invoke<void>("voice_set_config", { engine, key });
export const voiceStatus = () => invoke<VoiceStatus>("voice_status");
export const voiceDownload = () => invoke<void>("voice_download");
export const voiceStart = (lang: string) => invoke<void>("voice_start", { lang });
export const voiceStop = () => invoke<void>("voice_stop");
export function onVoice(heard: (h: Heard) => void, download: (d: { done: number; total: number }) => void): () => void {
  const a = listen<Heard>("voice-heard", (e) => heard(e.payload));
  const b = listen<{ done: number; total: number }>("voice-download", (e) => download(e.payload));
  return () => void Promise.all([a, b]).then((fs) => fs.forEach((f) => f()));
}
export const setAlert = (text: string) => invoke<void>("set_alert", { text });
export const setStageMessage = (text: string) => invoke<void>("set_stage_message", { text });
export function onStageMessage(cb: () => void): () => void {
  const unlisten = listen("stage-message", cb);
  return () => void unlisten.then((f) => f());
}
export const openStage = () => invoke<void>("open_stage");
/** Starts the phone remote; resolves to the address to open on the phone. */
export const startTimer = (up: boolean, seconds: number) => invoke<void>("start_timer", { up, seconds });
export const pauseTimer = () => invoke<void>("pause_timer");
/** `toggle` pauses or resumes the live video or sound; `restart` plays it from the start. */
export const mediaControl = (action: "toggle" | "restart") => invoke<void>("media_control", { action });
export type MediaPick = { title: string; kind: MediaKind; src: string };
/** Picks image, video and sound files (images only for a slideshow) and copies them into the app. Empty: cancelled. */
export const pickMedia = (imagesOnly: boolean) => invoke<MediaPick[]>("pick_media", { imagesOnly });
/** Picks a PowerPoint, PDF or text file and returns its text as a deck. Null: cancelled. */
export const importDeck = () => invoke<ServiceItem | null>("import_deck");
/** A JPEG of the main display, for the screen-share item. */
export const screenFrame = () => invoke<ArrayBuffer>("screen_frame");
export const recordStart = () => invoke<void>("record_start");
export const recordStop = () => invoke<MediaPick | null>("record_stop");
export const listRecordings = () => invoke<MediaPick[]>("list_recordings");
export type AudienceOverview = {
  questions: { id: number; text: string }[];
  poll: { question: string; options: [string, number][]; open: boolean } | null;
  showing: "nothing" | "question" | "poll";
};
export const audienceOverview = () => invoke<AudienceOverview>("audience_overview");
export const audienceAct = (action: string, args: { id?: number; question?: string; options?: string[] } = {}) => invoke<void>("audience_act", { action, ...args });
export const audienceLink = () => invoke<{ url: string; qr: string | null } | null>("audience_link");
export const startRemote = () => invoke<string>("start_remote");
export const remoteNewAddress = () => invoke<string>("remote_new_address");
export type Update = { current: string; latest: string; newer: boolean };
export const checkUpdate = () => invoke<Update>("check_update");
export const openReleasePage = () => invoke<void>("open_release_page");
export const stopRemote = () => invoke<void>("stop_remote");
export const remoteQr = () => invoke<string | null>("remote_qr");
export const remoteUrl = () => invoke<string | null>("remote_url");
export const listSongs = () => invoke<SongSummary[]>("list_songs");
/** Imports song files the user picks (.txt, SongSelect .usr, OpenLyrics .xml); all zero if they cancel. */
export const importSongs = () => invoke<{ added: number; duplicates: number; failed: string[] }>("import_songs");

/** Width / height of the open output window; null when none is open. */
export const outputAspect = () => invoke<number | null>("output_aspect");

export const addSong = (title: string, lyrics: string, translation: string, textSize: number) =>
  invoke<SongSummary>("add_song", { title, lyrics, translation, textSize });
export const getSong = (id: number) => invoke<Song | null>("get_song", { id });
export const updateSong = (id: number, title: string, lyrics: string, translation: string, textSize: number) =>
  invoke<SongSummary>("update_song", { id, title, lyrics, translation, textSize });
export const deleteSong = (id: number) => invoke<void>("delete_song", { id });
export const listServices = () => invoke<ServiceList>("list_services");
export const newService = (name: string, copy: boolean) => invoke<void>("new_service", { name, copy });
export const openService = (id: number) => invoke<void>("open_service", { id });
export const renameService = (name: string) => invoke<void>("rename_service", { name });
export const deleteService = (id: number) => invoke<void>("delete_service", { id });
/** Saves the open service to a file the user picks; null if they cancel. */
export const exportService = () => invoke<{ path: string; skipped: number } | null>("export_service");

/** Opens a service file the user picks as a new service; false if they cancel. */
export const importService = () => invoke<boolean>("import_service");

export const setVersesPerSlide = (count: number) => invoke<void>("set_verses_per_slide", { count });

/** `null` follows the global setting. Only passages have one. */
export const setItemVersesPerSlide = (index: number, count: number | null) =>
  invoke<void>("set_item_verses_per_slide", { index, count });
export const listThemes = () => invoke<ThemeList>("list_themes");
export const addTheme = (theme: Theme) => invoke<void>("add_theme", { theme });
export const updateTheme = (id: number, theme: Theme) => invoke<void>("update_theme", { id, theme });
export const deleteTheme = (id: number) => invoke<void>("delete_theme", { id });
export const setActiveTheme = (id: number) => invoke<void>("set_active_theme", { id });

/** Stores an image or video file in the app's media folder; resolves to its absolute path. */
export async function addMedia(file: File): Promise<string> {
  const ext = file.name.split(".").pop() ?? "";
  return invoke<string>("add_media", await file.arrayBuffer(), { headers: { "x-ext": ext } });
}

/** A URL a window can load an image or video from, given a path returned by `addMedia`. */
export const mediaUrl = (path: string) => convertFileSrc(path);

export const syncOutputs = () => invoke<string[]>("sync_outputs");

/** Calls `cb` after every engine state change. Returns an unsubscribe function. */
export function onEngineEvent(cb: () => void): () => void {
  const unlisten = listen("engine-event", cb);
  return () => void unlisten.then((f) => f());
}

/** Calls `cb` with every frame the host pushes. Returns an unsubscribe function. */
export function onFrame(cb: (frame: Frame) => void): () => void {
  const unlisten = listen<Frame>("frame", (e) => cb(e.payload));
  return () => void unlisten.then((f) => f());
}

export type ObsSettings = { host: string; port: number; has_password: boolean; on_live: string; on_blank: string };
export const obsConfig = () => invoke<ObsSettings>("obs_config");
/** A `password` replaces the stored one (empty clears it); `null` keeps it. */
export const obsSetConfig = (c: Omit<ObsSettings, "has_password"> & { password: string | null }) => invoke<void>("obs_set_config", c);
export const obsScenes = () => invoke<{ scenes: string[]; current: string }>("obs_scenes");
export const obsSetScene = (name: string) => invoke<void>("obs_set_scene", { name });
/** The outcome of an automatic scene switch: empty when it worked, else why it did not. */
export function onObsStatus(cb: (error: string) => void): () => void {
  const unlisten = listen<string>("obs-status", (e) => cb(e.payload));
  return () => void unlisten.then((f) => f());
}

export type ShowSummary = { id: number; title: string; slides: number };
export const listShows = () => invoke<ShowSummary[]>("list_shows");
export const getShow = (id: number) => invoke<{ title: string; slides: DeckSlide[] } | null>("get_show", { id });
/** Saves over `id`, or as a new show when `id` is null; resolves to the show's id. */
export const saveShow = (id: number | null, title: string, slides: DeckSlide[]) => invoke<number>("save_show", { id, title, slides });
export const deleteShow = (id: number) => invoke<void>("delete_show", { id });

export type MidiBinding = { kind: "note" | "cc"; channel: number; number: number; action: string };
export type InputConfig = { osc_port: number; osc_lan: boolean; midi_device: string; bindings: MidiBinding[] };
export const inputConfig = () => invoke<InputConfig>("input_config");
/** Saves and restarts the OSC and MIDI listeners; rejects with the first thing that would not start. */
export const inputSetConfig = (config: InputConfig) => invoke<void>("input_set_config", { config });
export const midiPorts = () => invoke<string[]>("midi_ports");
export const midiLearn = (on: boolean) => invoke<void>("midi_learn", { on });
export type MidiKey = { kind: "note" | "cc"; channel: number; number: number };
export function onMidiLearn(cb: (key: MidiKey) => void): () => void {
  const unlisten = listen<MidiKey>("midi-learn", (e) => cb(e.payload));
  return () => void unlisten.then((f) => f());
}
export type InputEvent = { source: string; action: string; error: string | null };
export function onInputEvent(cb: (e: InputEvent) => void): () => void {
  const unlisten = listen<InputEvent>("input-event", (e) => cb(e.payload));
  return () => void unlisten.then((f) => f());
}

export type PcoNamed = { id: string; name: string };
export type PcoImport = { songs: number; texts: number; skipped: string[] };
export const pcoConfig = () => invoke<{ app_id: string; has_secret: boolean }>("pco_config");
export const pcoSetConfig = (appId: string, secret: string | null) => invoke<void>("pco_set_config", { appId, secret });
export const pcoServiceTypes = () => invoke<PcoNamed[]>("pco_service_types");
export const pcoPlans = (serviceType: string) => invoke<PcoNamed[]>("pco_plans", { serviceType });
export const pcoImport = (serviceType: string, plan: string, name: string) => invoke<PcoImport>("pco_import", { serviceType, plan, name });

export type AssistantSettings = { provider: string; base_url: string; model: string; notes: string; has_key: boolean };
export type Proposal =
  | { kind: "add_song"; id: number; title: string }
  | { kind: "new_song"; title: string; lyrics: string }
  | { kind: "update_song"; id: number; title: string; lyrics: string }
  | { kind: "translate"; id: number; title: string; translation: string }
  | { kind: "add_passage"; passage: PassageRef; label: string }
  | { kind: "add_text"; title: string; text: string }
  | { kind: "do"; action: string };
export type AssistantMsg = { role: "user" | "assistant"; content: string };
export type AssistantAnswer = { reply: string; proposals: Proposal[]; notes: string[] };
export const assistantConfig = () => invoke<AssistantSettings>("assistant_config");
export const assistantSetConfig = (provider: string, baseUrl: string, model: string, key: string | null, notes: string) => invoke<void>("assistant_set_config", { provider, baseUrl, model, key, notes });
export const assistantAsk = (messages: AssistantMsg[], heard: string) => invoke<AssistantAnswer>("assistant_ask", { messages, heard });
export const assistantApply = (proposal: Proposal) => invoke<void>("assistant_apply", { proposal });
export const assistantTest = (provider: string, baseUrl: string, model: string, key: string | null) => invoke<string>("assistant_test", { provider, baseUrl, model, key });
export const assistantModels = (provider: string, baseUrl: string, key: string | null) => invoke<string[]>("assistant_models", { provider, baseUrl, key });

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod assistant;
#[cfg(test)]
mod assistant_eval;
mod audience;
mod docimport;
mod inputs;
mod lyrics;
mod obs;
mod outputs;
mod pco;
mod recorder;
mod remote;
mod screen;
mod secrets;
mod updates;
mod voice;

use audience::{Audience, Shown};
use outputs::{LABEL_PREFIX, MonitorInfo, OutputPlan, Placement};
use serde::Serialize;
use showcore_engine::Engine;
use showcore_model::{DeckSlide, MediaKind, PassageRef, Service, ServiceItem};
use showcore_model::{song::Song, theme::Theme};
use showcore_protocol::{
    Command, Event, Frame, FrameLine, LiveState, Look, OnScreen, Stroke, Timer,
};
use showcore_store::{
    Library, Resolved, ServiceEntry, ShowSummary, SlideSummary, SongHit, SongSummary, ThemeEntry,
};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindowBuilder,
};
use tauri_plugin_dialog::DialogExt;

/// Lock order is always engine, then library.
struct AppState {
    engine: Mutex<Engine>,
    library: Mutex<Library>,
    /// Text for the stage monitor only; in memory, so a stale one never survives a restart.
    stage_message: Mutex<String>,
    /// Shown over every output until cleared; in memory like the stage message.
    alert: Mutex<String>,
    /// Annotations over the output; cleared whenever what is live changes.
    ink: Mutex<Vec<Stroke>>,
    /// The library's chosen translation, cached so the hot paths do not hit the database for it.
    translation: Mutex<String>,
    /// Playback of the live video or sound: paused, and a counter that restarts it when bumped.
    media_ctl: Mutex<(bool, u32)>,
    audience: std::sync::Arc<Audience>,
}

impl AppState {
    fn lock(&self) -> (MutexGuard<'_, Engine>, MutexGuard<'_, Library>) {
        (self.engine.lock().unwrap(), self.library.lock().unwrap())
    }

    fn resolve(&self) -> Result<Resolved, String> {
        let (engine, library) = self.lock();
        let mut resolved = library
            .resolve(&self.tr(), engine.service(), engine.live())
            .map_err(|e| e.to_string())?;
        resolved.frame.alert = self.current_alert();
        self.decorate(&mut resolved.frame);
        Ok(resolved)
    }

    /// What sits on top of the service content: annotations, playback state, and a question or poll
    /// the operator put on the screen.
    fn decorate(&self, frame: &mut Frame) {
        frame.ink = self.ink.lock().unwrap().clone();
        let (paused, seq) = *self.media_ctl.lock().unwrap();
        if let Some(m) = frame.media.as_mut() {
            m.paused = paused;
            m.seq = seq;
        }
        let shown = self.audience.shown();
        if shown == Shown::Nothing {
            return;
        }
        (frame.media, frame.timer, frame.countdown_to, frame.second) = (None, None, None, None);
        (frame.boxes, frame.fill) = (vec![], None);
        match shown {
            Shown::Question(text) => {
                frame.title = Some("Question".into());
                frame.lines = vec![FrameLine {
                    number: None,
                    text,
                    runs: vec![],
                }];
            }
            _ => {
                frame.poll = self.audience.poll_view();
                frame.title = None;
                frame.lines = vec![];
            }
        }
    }

    fn tr(&self) -> String {
        self.translation.lock().unwrap().clone()
    }

    fn current_alert(&self) -> Option<String> {
        Some(self.alert.lock().unwrap().clone()).filter(|a| !a.is_empty())
    }
}

/// What the operator window needs to draw itself. Output windows only use `Frame`s.
// shortcut: the operator re-fetches this on every `engine-event`; push it when it gets heavy.
#[derive(Serialize)]
struct Snapshot {
    service: Service,
    live: LiveState,
    labels: Vec<String>,
    frame: Frame,
    /// The live item's slides, for the slide strip.
    slides: Vec<SlideSummary>,
    verses_per_slide: usize,
    /// Slides in the live item; `live.slide` is the one showing.
    slide_count: usize,
    /// A passage is live but no text is installed for it: the audience sees only the reference.
    missing_text: bool,
    /// Edits `undo` can take back.
    undo_depth: usize,
    look: Look,
    /// Title and first line of what Next would bring up, so the operator is not blind at an item boundary.
    next_up: Option<String>,
}

#[derive(Serialize, Clone)]
struct ParsedReference {
    passage: PassageRef,
    label: String,
}

/// Title and first line of what Next would bring up.
fn next_up(state: &AppState, engine: &Engine, library: &Library) -> Option<String> {
    let live = engine.next_live(|item| library.slide_count(&state.tr(), item).unwrap_or(1))?;
    let r = library.resolve(&state.tr(), engine.service(), &live).ok()?;
    let first = r.frame.lines.first().map(|l| l.text.clone());
    let text = [r.frame.title, first]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    (!text.is_empty()).then_some(text)
}

#[tauri::command]
fn snapshot(state: State<AppState>) -> Result<Snapshot, String> {
    let (engine, library) = state.lock();
    let resolved = library
        .resolve(&state.tr(), engine.service(), engine.live())
        .map_err(|e| e.to_string())?;
    let mut frame = resolved.frame;
    state.decorate(&mut frame);
    let slides = library
        .outline(&state.tr(), engine.service(), engine.live())
        .map_err(|e| e.to_string())?;
    let next_up = next_up(&state, &engine, &library);
    Ok(Snapshot {
        service: engine.service().clone(),
        live: engine.live().clone(),
        labels: engine
            .service()
            .items
            .iter()
            .map(ServiceItem::label)
            .collect(),
        frame,
        slides,
        verses_per_slide: library.verses_per_slide().map_err(|e| e.to_string())?,
        slide_count: resolved.slide_count,
        missing_text: resolved.missing_text,
        undo_depth: engine.undo_depth(),
        look: library.look().map_err(|e| e.to_string())?,
        next_up,
    })
}

/// Saves the output's quick toggles and redraws every output with them.
#[tauri::command]
fn set_look(app: AppHandle, state: State<AppState>, look: Look) -> Result<(), String> {
    state
        .library
        .lock()
        .unwrap()
        .set_look(&look)
        .map_err(|e| e.to_string())?;
    publish(&app, &state)
}

/// The frame an output window draws when it opens, before any `frame` event arrives.
#[tauri::command]
fn current_frame(state: State<AppState>) -> Result<Frame, String> {
    state.resolve().map(|r| r.frame)
}

#[tauri::command]
fn send(app: AppHandle, state: State<AppState>, cmd: Command) -> Result<(), String> {
    dispatch(&app, &state, cmd)
}

/// Re-sends what is live after the library changed under it (a song was edited or deleted).
fn publish(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let live = state.engine.lock().unwrap().live().clone();
    let frame = state.resolve()?.frame;
    app.emit("engine-event", &Event::LiveChanged(live))
        .map_err(|e| e.to_string())?;
    app.emit("frame", &frame).map_err(|e| e.to_string())
}

fn dispatch(app: &AppHandle, state: &AppState, cmd: Command) -> Result<(), String> {
    let events = {
        let (mut engine, library) = state.lock();
        // A failed count falls back to one slide; the `resolve` below hits the same database
        // and reports the error to the operator.
        engine
            .apply(cmd, |item| {
                library.slide_count(&state.tr(), item).unwrap_or(1)
            })
            .map_err(|e| e.to_string())?
    };
    if events.is_empty() {
        return Ok(());
    }
    if events.iter().any(|e| matches!(e, Event::LiveChanged(_))) {
        state.ink.lock().unwrap().clear();
        *state.media_ctl.lock().unwrap() = (false, 0);
        state.audience.hide();
    }
    // Persist the running order; the in-memory change stands even if this fails, so the error is
    // reported after the outputs are updated.
    let saved = events
        .iter()
        .find_map(|e| match e {
            Event::ServiceChanged(service) => {
                Some(state.library.lock().unwrap().save_service(service))
            }
            _ => None,
        })
        .transpose();
    // `engine-event` tells the operator to re-fetch; `frame` is what outputs draw. If the library
    // fails the error goes to the operator and outputs keep showing their last frame.
    let frame = state.resolve()?.frame;
    for event in events {
        if let Event::LiveChanged(live) = &event {
            obs_follow(app, matches!(live.on_screen, OnScreen::Blank));
        }
        app.emit("engine-event", &event)
            .map_err(|e| e.to_string())?;
    }
    app.emit("frame", &frame).map_err(|e| e.to_string())?;
    saved
        .map(drop)
        .map_err(|e| format!("service not saved: {e}"))
}

fn obs_config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("obs.json"))
}

fn obs_config_of(app: &AppHandle) -> obs::Config {
    secrets::load(
        obs_config_file(app),
        "obs-password",
        |c: &mut obs::Config| &mut c.password,
    )
}

/// Switches OBS's scene when the screen goes live or blank. Runs off-thread so a slow or absent
/// OBS never delays the slide; the outcome (empty = fine) goes to the operator as `obs-status`.
fn obs_follow(app: &AppHandle, blank: bool) {
    let config = obs_config_of(app);
    let Some(scene) = obs::scene_for(&config, blank) else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let status = obs::set_scene(&config, &scene).err().unwrap_or_default();
        let _ = app.emit("obs-status", status);
    });
}

#[derive(Serialize)]
struct ObsSettings {
    host: String,
    port: u16,
    has_password: bool,
    on_live: String,
    on_blank: String,
}

#[tauri::command]
fn obs_config(app: AppHandle) -> ObsSettings {
    let c = obs_config_of(&app);
    ObsSettings {
        host: c.host,
        port: c.port,
        has_password: !c.password.is_empty(),
        on_live: c.on_live,
        on_blank: c.on_blank,
    }
}

/// Saves the OBS settings; a `password` replaces the stored one (empty clears it), `None` keeps it.
#[tauri::command]
fn obs_set_config(
    app: AppHandle,
    host: String,
    port: u16,
    password: Option<String>,
    on_live: String,
    on_blank: String,
) -> Result<(), String> {
    let mut c = obs_config_of(&app);
    c.host = host.trim().to_string();
    c.port = port;
    c.on_live = on_live;
    c.on_blank = on_blank;
    if let Some(password) = password {
        c.password = password;
    }
    if c.host.is_empty() {
        return Err("Enter the OBS address".into());
    }
    secrets::save(obs_config_file(&app), &c, "obs-password", &c.password)
}

#[tauri::command]
async fn obs_scenes(app: AppHandle) -> Result<obs::Scenes, String> {
    let c = obs_config_of(&app);
    tauri::async_runtime::spawn_blocking(move || obs::scenes(&c))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn obs_set_scene(app: AppHandle, name: String) -> Result<(), String> {
    let c = obs_config_of(&app);
    tauri::async_runtime::spawn_blocking(move || obs::set_scene(&c, &name))
        .await
        .map_err(|e| e.to_string())?
}

fn assistant_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("assistant.json"))
}

fn assistant_creds(app: &AppHandle) -> assistant::Config {
    secrets::load(
        assistant_file(app),
        "assistant-key",
        |c: &mut assistant::Config| &mut c.key,
    )
}

#[derive(Serialize)]
struct AssistantSettings {
    provider: String,
    base_url: String,
    model: String,
    notes: String,
    has_key: bool,
}

#[tauri::command]
fn assistant_config(app: AppHandle) -> AssistantSettings {
    let c = assistant_creds(&app);
    AssistantSettings {
        provider: c.provider,
        base_url: c.base_url,
        model: c.model,
        notes: c.notes,
        has_key: !c.key.is_empty(),
    }
}

/// Saves the assistant's provider, address and model; a `key` replaces the stored one, `None` keeps it.
#[tauri::command]
fn assistant_set_config(
    app: AppHandle,
    provider: String,
    base_url: String,
    model: String,
    key: Option<String>,
    notes: String,
) -> Result<(), String> {
    let mut c = assistant_creds(&app);
    c.notes = notes.chars().take(assistant::MAX_NOTES).collect();
    c.provider = provider;
    c.base_url = base_url.trim().to_string();
    c.model = model.trim().to_string();
    if let Some(key) = key {
        c.key = key.trim().to_string();
    }
    if !c.provider.is_empty() {
        assistant::base(&c)?; // refuse an address the key must not be sent to
    }
    secrets::save(assistant_file(&app), &c, "assistant-key", &c.key)
}

/// Makes one tiny request with the settings as typed (a blank `key` uses the saved one), so a key or
/// model can be checked before it is saved. Returns the start of the model's answer.
#[tauri::command]
async fn assistant_test(
    app: AppHandle,
    provider: String,
    base_url: String,
    model: String,
    key: Option<String>,
) -> Result<String, String> {
    let saved = assistant_creds(&app);
    let config = assistant::Config {
        provider,
        base_url: base_url.trim().to_string(),
        model,
        key: key
            .filter(|k| !k.trim().is_empty())
            .map_or(saved.key, |k| k.trim().to_string()),
        notes: String::new(),
    };
    let ask = vec![assistant::Msg {
        role: "user".into(),
        content: "Say hello in one short sentence.".into(),
    }];
    tauri::async_runtime::spawn_blocking(move || {
        let text = assistant::complete(&config, "You are a connection test.", &ask)?;
        Ok(text.trim().chars().take(120).collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The models the service offers, for the settings' model list. A blank `key` uses the saved one.
#[tauri::command]
async fn assistant_models(
    app: AppHandle,
    provider: String,
    base_url: String,
    key: Option<String>,
) -> Result<Vec<String>, String> {
    let saved = assistant_creds(&app);
    let config = assistant::Config {
        provider,
        base_url: base_url.trim().to_string(),
        model: String::new(),
        key: key
            .filter(|k| !k.trim().is_empty())
            .map_or(saved.key, |k| k.trim().to_string()),
        notes: String::new(),
    };
    tauri::async_runtime::spawn_blocking(move || assistant::models(&config))
        .await
        .map_err(|e| e.to_string())?
}

/// Sends the conversation, with the service, the song titles and what the room just said, to the
/// assistant's model; returns its reply and the changes it proposes. Nothing changes until `assistant_apply`.
#[tauri::command]
async fn assistant_ask(
    app: AppHandle,
    state: State<'_, AppState>,
    messages: Vec<assistant::Msg>,
    heard: String,
) -> Result<assistant::Answer, String> {
    let config = assistant_creds(&app);
    let history = assistant::clean(messages)?;
    let (items, live, slide, slides, next, songs, texts) = {
        let (engine, library) = state.lock();
        let items: Vec<String> = engine
            .service()
            .items
            .iter()
            .map(ServiceItem::label)
            .collect();
        let live = match engine.live().on_screen {
            showcore_protocol::OnScreen::Item { index } => Some(index),
            _ => None,
        };
        let slides: Vec<(String, String)> = library
            .outline(&state.tr(), engine.service(), engine.live())
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|s| (s.label, s.text))
            .collect();
        let next = next_up(&state, &engine, &library);
        let songs = library.songs().map_err(|e| e.to_string())?;
        // Full text only for songs the operator just named, so cleanups and translations can see it.
        let asked = history
            .last()
            .map(|m| m.content.to_lowercase())
            .unwrap_or_default();
        let mut texts = vec![];
        for s in songs
            .iter()
            .filter(|s| asked.contains(&s.title.to_lowercase()))
            .take(3)
        {
            if let Some(song) = library.song(s.id).map_err(|e| e.to_string())? {
                texts.push((
                    song.title,
                    song.lyrics.chars().take(6000).collect(),
                    song.translation.chars().take(6000).collect(),
                ));
            }
        }
        (items, live, engine.live().slide, slides, next, songs, texts)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let system = assistant::system_prompt(&assistant::Facts {
            items: &items,
            live,
            slides: &slides,
            slide,
            next_up: next.as_deref(),
            songs: &songs,
            texts: &texts,
            heard: &heard,
            notes: &config.notes,
        });
        let text = assistant::complete(&config, &system, &history)?;
        Ok(assistant::parse_reply(&text, &songs))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Carries out one proposal the operator accepted, through the same commands the buttons use.
#[tauri::command]
fn assistant_apply(
    app: AppHandle,
    state: State<AppState>,
    proposal: assistant::Proposal,
) -> Result<(), String> {
    use assistant::Proposal as P;
    let add = |item| dispatch(&app, &state, Command::AddItem(item));
    // A song edited in the library must be re-read by whatever shows it.
    let refresh = |id: i64| -> Result<(), String> {
        let title = state
            .library
            .lock()
            .unwrap()
            .song(id)
            .map_err(|e| e.to_string())?
            .ok_or("that song is gone")?
            .title;
        dispatch(&app, &state, Command::RenameSong { id, title })?;
        publish(&app, &state)
    };
    match proposal {
        P::AddSong { id, title } => {
            let known = state
                .library
                .lock()
                .unwrap()
                .song(id)
                .map_err(|e| e.to_string())?;
            known.ok_or("that song is gone")?;
            add(ServiceItem::song(id, title))
        }
        P::NewSong { title, lyrics } => {
            let id = {
                let library = state.library.lock().unwrap();
                match library
                    .find_song(&title, &lyrics)
                    .map_err(|e| e.to_string())?
                {
                    Some(id) => id,
                    None => library
                        .add_song(&title, &lyrics)
                        .map_err(|e| e.to_string())?,
                }
            };
            add(ServiceItem::song(id, title))
        }
        P::UpdateSong {
            id,
            title: _,
            lyrics,
        } => {
            {
                let library = state.library.lock().unwrap();
                let current = library
                    .song(id)
                    .map_err(|e| e.to_string())?
                    .ok_or("that song is gone")?;
                library
                    .update_song(id, &current.title, &lyrics)
                    .map_err(|e| e.to_string())?;
            }
            refresh(id)
        }
        P::Translate {
            id, translation, ..
        } => {
            state
                .library
                .lock()
                .unwrap()
                .set_song_translation(id, &translation)
                .map_err(|e| e.to_string())?;
            refresh(id)
        }
        P::AddPassage { passage, .. } => add(ServiceItem::passage(passage)),
        P::AddText { title, text } => add(ServiceItem::Deck {
            title,
            slides: vec![DeckSlide {
                text,
                ..DeckSlide::default()
            }],
            theme: None,
            notes: None,
        }),
        P::Do { action } => match actions::parse(&action) {
            Some(a) => inputs::run(&app, a),
            None => Err(format!("Unknown action \"{action}\"")),
        },
    }
}

fn pco_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("pco.json"))
}

fn pco_creds(app: &AppHandle) -> pco::Creds {
    secrets::load(pco_file(app), "pco-secret", |c: &mut pco::Creds| {
        &mut c.secret
    })
}

#[derive(Serialize)]
struct PcoSettings {
    app_id: String,
    has_secret: bool,
}

#[tauri::command]
fn pco_config(app: AppHandle) -> PcoSettings {
    let c = pco_creds(&app);
    PcoSettings {
        app_id: c.app_id,
        has_secret: !c.secret.is_empty(),
    }
}

/// Saves the Planning Center token; a `secret` replaces the stored one, `None` keeps it.
#[tauri::command]
fn pco_set_config(app: AppHandle, app_id: String, secret: Option<String>) -> Result<(), String> {
    let mut c = pco_creds(&app);
    c.app_id = app_id.trim().to_string();
    if let Some(secret) = secret {
        c.secret = secret.trim().to_string();
    }
    secrets::save(pco_file(&app), &c, "pco-secret", &c.secret)
}

#[tauri::command]
async fn pco_service_types(app: AppHandle) -> Result<Vec<pco::Named>, String> {
    let c = pco_creds(&app);
    tauri::async_runtime::spawn_blocking(move || pco::service_types(pco::BASE, &c))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pco_plans(app: AppHandle, service_type: String) -> Result<Vec<pco::Named>, String> {
    let c = pco_creds(&app);
    tauri::async_runtime::spawn_blocking(move || pco::plans(pco::BASE, &c, &service_type))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct PcoImport {
    songs: usize,
    texts: usize,
    /// Items left out, each with the reason.
    skipped: Vec<String>,
}

/// Turns a Planning Center plan into a new service: songs go into the library (an identical song
/// already there is reused), every other item becomes a one-slide show.
#[tauri::command]
async fn pco_import(
    app: AppHandle,
    state: State<'_, AppState>,
    service_type: String,
    plan: String,
    name: String,
) -> Result<PcoImport, String> {
    let c = pco_creds(&app);
    let entries = tauri::async_runtime::spawn_blocking(move || {
        pco::items(pco::BASE, &c, &service_type, &plan)
    })
    .await
    .map_err(|e| e.to_string())??;
    let mut report = PcoImport {
        songs: 0,
        texts: 0,
        skipped: vec![],
    };
    switch_service(&app, &state, |library, _| {
        let mut items = vec![];
        for entry in entries {
            match entry {
                pco::Entry::Song { title, lyrics } => {
                    let id = match library.find_song(&title, &lyrics)? {
                        Some(id) => Ok(id),
                        None => library.add_song(&title, &lyrics),
                    };
                    match id {
                        Ok(id) => {
                            items.push(ServiceItem::song(id, &title));
                            report.songs += 1;
                        }
                        Err(e) => report.skipped.push(format!("{title}: {e}")),
                    }
                }
                pco::Entry::Text { title, text } => {
                    items.push(ServiceItem::Deck {
                        title,
                        slides: vec![DeckSlide {
                            text,
                            ..DeckSlide::default()
                        }],
                        theme: None,
                        notes: None,
                    });
                    report.texts += 1;
                }
                pco::Entry::Skipped(why) => report.skipped.push(why),
            }
        }
        let name = if name.trim().is_empty() {
            "Planning Center"
        } else {
            name.trim()
        };
        library.create_service(name, items)
    })?;
    Ok(report)
}

/// What the stage monitor shows: the live slide and the one `Next` would bring up.
#[derive(Serialize)]
struct Stage {
    current: Frame,
    next: Option<Frame>,
    message: String,
    /// The live service item's cue, if it has one.
    notes: Option<String>,
}

#[tauri::command]
fn stage(state: State<AppState>) -> Result<Stage, String> {
    stage_of(&state)
}

fn stage_of(state: &AppState) -> Result<Stage, String> {
    let (engine, library) = state.lock();
    let resolve = |live: &LiveState| {
        library
            .resolve(&state.tr(), engine.service(), live)
            .map(|mut r| {
                r.frame.alert = state.current_alert();
                state.decorate(&mut r.frame);
                r.frame
            })
            .map_err(|e| e.to_string())
    };
    let next = engine
        .next_live(|item| library.slide_count(&state.tr(), item).unwrap_or(1))
        .map(|live| resolve(&live))
        .transpose()?;
    Ok(Stage {
        current: resolve(engine.live())?,
        next,
        message: state.stage_message.lock().unwrap().clone(),
        notes: match engine.live().on_screen {
            OnScreen::Item { index } => engine
                .service()
                .items
                .get(index)
                .and_then(|i| i.notes().map(str::to_string)),
            _ => None,
        },
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Puts a countdown of `seconds`, or a stopwatch counting up, on the outputs.
#[tauri::command]
fn start_timer(
    app: AppHandle,
    state: State<AppState>,
    up: bool,
    seconds: u64,
) -> Result<(), String> {
    let timer = Timer {
        up,
        total_ms: seconds.min(24 * 3600) * 1000,
        started_at_ms: now_ms(),
        paused_ms: None,
    };
    dispatch(&app, &state, Command::ShowTimer(timer))
}

/// Pauses the timer on screen, or resumes it if it is paused.
#[tauri::command]
fn pause_timer(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let OnScreen::Timer(timer) = state.engine.lock().unwrap().live().on_screen.clone() else {
        return Ok(());
    };
    let now = now_ms();
    let next = if timer.paused_ms.is_some() {
        timer.resumed(now)
    } else {
        timer.paused(now)
    };
    dispatch(&app, &state, Command::ShowTimer(next))
}

/// Pauses or resumes the live video or sound, or plays it again from the start.
#[tauri::command]
fn media_control(app: AppHandle, state: State<AppState>, action: String) -> Result<(), String> {
    {
        let mut ctl = state.media_ctl.lock().unwrap();
        match action.as_str() {
            "toggle" => ctl.0 = !ctl.0,
            "restart" => *ctl = (false, ctl.1.wrapping_add(1)),
            other => return Err(format!("unknown media action {other}")),
        }
    }
    publish(&app, &state)
}

/// Puts a line over the bottom of every output; empty text takes it down.
#[tauri::command]
fn set_alert(app: AppHandle, state: State<AppState>, text: String) -> Result<(), String> {
    *state.alert.lock().unwrap() = text.trim().chars().take(200).collect();
    publish(&app, &state)
}

/// Replaces the annotations on every output; an empty list wipes them.
#[tauri::command]
fn set_ink(app: AppHandle, state: State<AppState>, mut strokes: Vec<Stroke>) -> Result<(), String> {
    // shortcut: fixed caps keep a runaway drag from flooding the outputs; raise if a long sermon needs more.
    strokes.truncate(200);
    for s in &mut strokes {
        s.points.truncate(2000);
        s.points
            .iter_mut()
            .for_each(|p| *p = p.map(|v| v.min(1000)));
        s.color.truncate(9);
        s.width = s.width.clamp(1, 100);
    }
    *state.ink.lock().unwrap() = strokes;
    publish(&app, &state)
}

/// Sets (or, when empty, hides) the message on the stage monitor.
#[tauri::command]
fn set_stage_message(app: AppHandle, state: State<AppState>, text: String) -> Result<(), String> {
    *state.stage_message.lock().unwrap() = text.trim().chars().take(300).collect();
    app.emit("stage-message", ()).map_err(|e| e.to_string())
}

/// The running microphone listener, if the operator started it.
struct Voice(Mutex<Option<voice::Running>>);

/// What the microphone heard, and the Bible reference it may contain. Only ever a suggestion.
#[derive(Serialize, Clone)]
struct Heard {
    text: String,
    suggestion: Option<ParsedReference>,
}

#[derive(Serialize)]
struct VoiceStatus {
    model: bool,
    running: bool,
    /// Deepgram is the chosen engine and has a key, so no local model is needed.
    cloud: bool,
}

/// Which speech engine Live Scripture uses. A file in the data folder; the key itself is in the Keychain (see `secrets`).
#[derive(Serialize, serde::Deserialize, Default)]
struct VoiceConfig {
    /// "local", "tinyasr" or "deepgram".
    #[serde(default)]
    engine: String,
    #[serde(default, skip_serializing)]
    key: String,
}

fn voice_config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("voice.json"))
}

fn voice_config_of(app: &AppHandle) -> VoiceConfig {
    secrets::load(
        voice_config_file(app),
        "voice-key",
        |c: &mut VoiceConfig| &mut c.key,
    )
}

#[derive(Serialize)]
struct VoiceSettings {
    engine: String,
    has_key: bool,
}

fn known_engine(engine: &str) -> String {
    match engine {
        "deepgram" | "tinyasr" => engine.into(),
        _ => "local".into(),
    }
}

#[tauri::command]
fn voice_config(app: AppHandle) -> VoiceSettings {
    let c = voice_config_of(&app);
    VoiceSettings {
        engine: known_engine(&c.engine),
        has_key: !c.key.is_empty(),
    }
}

/// Chooses the engine; a `key` replaces the stored one (empty clears it), `None` keeps it.
#[tauri::command]
fn voice_set_config(app: AppHandle, engine: String, key: Option<String>) -> Result<(), String> {
    let mut c = voice_config_of(&app);
    c.engine = known_engine(&engine);
    if let Some(key) = key {
        c.key = key.trim().to_string();
    }
    secrets::save(voice_config_file(&app), &c, "voice-key", &c.key)
}

#[tauri::command]
fn voice_status(app: AppHandle, voice: State<Voice>) -> Result<VoiceStatus, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let config = voice_config(app);
    Ok(VoiceStatus {
        model: if config.engine == "tinyasr" {
            let (asr, vad) = voice::tiny_paths(&dir);
            asr.exists() && vad.exists()
        } else {
            voice::model_path(&dir).exists()
        },
        running: voice.0.lock().unwrap().is_some(),
        cloud: config.engine == "deepgram" && config.has_key,
    })
}

/// Downloads the speech model (once), reporting `voice-download` `{done, total}` as it goes.
#[tauri::command]
async fn voice_download(app: AppHandle) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let tiny = voice_config(app.clone()).engine == "tinyasr";
    tauri::async_runtime::spawn_blocking(move || {
        let progress = |done, total| {
            let _ = app.emit(
                "voice-download",
                serde_json::json!({ "done": done, "total": total }),
            );
        };
        if tiny {
            voice::download_tiny(&dir, progress)
        } else {
            voice::download_whisper(&dir, progress)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Starts listening in `lang` ("en" or "sw"); each piece of speech arrives as a `voice-heard` event.
#[tauri::command]
fn voice_start(app: AppHandle, voice: State<Voice>, lang: String) -> Result<(), String> {
    let mut running = voice.0.lock().unwrap();
    if running.is_some() {
        return Ok(());
    }
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let lang = if lang == "sw" { "sw" } else { "en" };
    let config = voice_config_of(&app);
    let engine = if config.engine == "deepgram" {
        if config.key.is_empty() {
            return Err("add a Deepgram API key first".into());
        }
        voice::Engine::Deepgram(config.key)
    } else if config.engine == "tinyasr" {
        if lang == "sw" {
            return Err("TinyASR hears English only; choose the whisper engine for Swahili".into());
        }
        let (asr, vad) = voice::tiny_paths(&dir);
        voice::Engine::Tiny { asr, vad }
    } else {
        voice::Engine::Local(voice::model_path(&dir))
    };
    let previous = Mutex::new(String::new());
    let emitter = app.clone();
    *running = Some(voice::start(engine, lang, move |text| {
        // A reference is often split across two pieces ("John chapter 3" / "verse 16"): try this
        // piece alone first, then joined to the one before.
        let mut prev = previous.lock().unwrap();
        let found = showcore_scripture::parse(&text)
            .or_else(|| showcore_scripture::parse(&format!("{prev} {text}")));
        *prev = text.clone();
        let suggestion = found.map(|passage| ParsedReference {
            label: passage.to_string(),
            passage,
        });
        let _ = emitter.emit("voice-heard", Heard { text, suggestion });
    })?);
    Ok(())
}

#[tauri::command]
fn voice_stop(voice: State<Voice>) {
    if let Some(r) = voice.0.lock().unwrap().take() {
        r.stop();
    }
}

/// The running phone remote, if the operator started it.
struct Remote(Mutex<Option<remote::Running>>);

/// Starts the phone remote (or returns the address of the one running).
#[tauri::command]
fn start_remote(app: AppHandle, remote: State<Remote>) -> Result<String, String> {
    let mut running = remote.0.lock().unwrap();
    if let Some(r) = running.as_ref() {
        return Ok(r.url.clone());
    }
    let media_dir = app
        .path()
        .app_data_dir()
        .and_then(|d| d.join("media").canonicalize().map_err(Into::into))
        .ok();
    let (for_media, for_state, for_stage, for_frame, for_cmd, for_changed) = (
        app.clone(),
        app.clone(),
        app.clone(),
        app.clone(),
        app.clone(),
        app.clone(),
    );
    let audience = app.state::<AppState>().audience.clone();
    let started = remote::start(remote::Hooks {
        // Only files inside the media folder are served, whatever a service file or theme names.
        media: Box::new(move || {
            let frame = for_media.state::<AppState>().resolve().ok()?.frame;
            let path: PathBuf = match (frame.media, frame.theme.background) {
                (Some(m), _) if matches!(m.kind, MediaKind::Image | MediaKind::Video) => {
                    m.src.into()
                }
                (_, showcore_model::theme::Background::Image(p))
                | (_, showcore_model::theme::Background::Video(p)) => p.into(),
                _ => return None,
            };
            let path = path.canonicalize().ok()?;
            path.starts_with(media_dir.as_ref()?).then_some(path)
        }),
        state_json: Box::new(move || {
            let state = for_state.state::<AppState>();
            let mut json = serde_json::to_value(stage_of(&state)?).map_err(|e| e.to_string())?;
            let engine = state.engine.lock().unwrap();
            json["items"] = engine.service().items.iter().map(|i| i.label()).collect();
            json["live"] = match engine.live().on_screen {
                OnScreen::Item { index } => index.into(),
                _ => serde_json::Value::Null,
            };
            Ok(json.to_string())
        }),
        stage_json: Box::new(move || {
            let state = for_stage.state::<AppState>();
            serde_json::to_string(&stage_of(&state)?).map_err(|e| e.to_string())
        }),
        frame_json: Box::new(move || {
            let frame = for_frame.state::<AppState>().resolve()?.frame;
            serde_json::to_string(&frame).map_err(|e| e.to_string())
        }),
        screen: Box::new(screen::capture),
        run: Box::new(move |action| inputs::run(&for_cmd, action)),
        audience,
        changed: Box::new(move || {
            let _ = publish(&for_changed, &for_changed.state::<AppState>());
        }),
        token: secrets::keep("remote-token", remote::random_token)?,
        audience_token: secrets::keep("remote-audience-token", remote::random_token)?,
    })?;
    let url = started.url.clone();
    *running = Some(started);
    Ok(url)
}

#[tauri::command]
fn stop_remote(remote: State<Remote>) {
    if let Some(r) = remote.0.lock().unwrap().take() {
        r.stop();
    }
}

/// Stops the remote and starts it again on new links, so a link that leaked or sits on an old phone stops working.
#[tauri::command]
fn remote_new_address(app: AppHandle, remote: State<Remote>) -> Result<String, String> {
    stop_remote(remote.clone());
    secrets::forget("remote-token")?;
    secrets::forget("remote-audience-token")?;
    start_remote(app, remote)
}

/// The remote's link as an SVG QR code, so the phone only has to scan it.
#[tauri::command]
fn remote_qr(remote: State<Remote>) -> Option<String> {
    qr_svg(&remote.0.lock().unwrap().as_ref()?.url)
}

/// The phone remote's address while it runs.
#[tauri::command]
fn remote_url(remote: State<Remote>) -> Option<String> {
    remote.0.lock().unwrap().as_ref().map(|r| r.url.clone())
}

/// Opens the stage monitor window, or brings it forward. Sync, so it runs on the main thread.
#[tauri::command]
fn open_stage(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("stage") {
        return window.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(&app, "stage", WebviewUrl::App("stage.html".into()))
        .title("ShowCore stage")
        .inner_size(960.0, 540.0)
        .build()
        .map(drop)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn parse_reference(text: String) -> Option<ParsedReference> {
    showcore_scripture::parse(&text).map(|passage| ParsedReference {
        label: passage.to_string(),
        passage,
    })
}

/// Imports the Bible XML files the user picks (ShowCore, Zefania or numbered `<book>` layout), named by file.
/// Returns what happened per file; empty when the dialog was cancelled.
#[tauri::command]
async fn import_bibles(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let paths = app
        .dialog()
        .file()
        .add_filter("Bible XML", &["xml"])
        .blocking_pick_files()
        .unwrap_or_default();
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("bibles");
    let mut notes = vec![];
    for path in paths {
        let path = path.into_path().map_err(|e| e.to_string())?;
        let name = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().to_uppercase());
        let done = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|xml| {
                let n = state
                    .library
                    .lock()
                    .unwrap()
                    .import_bible_xml(&name, &xml)
                    .map_err(|e| e.to_string())?;
                // A copy in the data folder keeps it for the next launch (and a library rebuild).
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(dir.join(format!("{name}.xml")), xml).map_err(|e| e.to_string())?;
                Ok(n)
            });
        notes.push(match done {
            Ok(n) => format!("{name}: {n}"),
            Err(e) => format!("{name}: {e}"),
        });
    }
    Ok(notes)
}

/// Lyrics for a title (and artist) from the hymn pack and the online sources, best match first.
#[tauri::command]
async fn find_lyrics(
    title: String,
    artist: String,
    lang: String,
) -> Result<Vec<lyrics::LyricsHit>, String> {
    tauri::async_runtime::spawn_blocking(move || lyrics::search(&title, &artist, &lang))
        .await
        .map_err(|e| e.to_string())?
}

/// The plain text of one web page, to tidy into a song.
#[tauri::command]
async fn import_lyrics_page(url: String) -> Result<lyrics::LyricsHit, String> {
    tauri::async_runtime::spawn_blocking(move || lyrics::import_page(&url))
        .await
        .map_err(|e| e.to_string())?
}

/// Whether a newer release than this one is out.
#[tauri::command]
async fn check_update() -> Result<updates::Update, String> {
    tauri::async_runtime::spawn_blocking(updates::check)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_release_page() -> Result<(), String> {
    updates::open_release_page()
}

/// The rest of a half-typed book name, for the reference box's ghost text.
#[tauri::command]
fn complete_reference(text: String) -> Option<String> {
    showcore_scripture::complete(&text)
}

#[tauri::command]
fn search_verses(
    state: State<AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<showcore_store::VerseHit>, String> {
    state
        .library
        .lock()
        .unwrap()
        .search_verses(&state.tr(), &query, limit.unwrap_or(30).clamp(1, 300))
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Translations {
    names: Vec<String>,
    active: String,
}

#[tauri::command]
fn list_translations(state: State<AppState>) -> Result<Translations, String> {
    let names = state
        .library
        .lock()
        .unwrap()
        .translations()
        .map_err(|e| e.to_string())?;
    Ok(Translations {
        names,
        active: state.tr(),
    })
}

/// Switches the Bible translation; what is on screen is redrawn in it.
#[tauri::command]
fn set_translation(app: AppHandle, state: State<AppState>, name: String) -> Result<(), String> {
    state
        .library
        .lock()
        .unwrap()
        .set_translation(&name)
        .map_err(|e| e.to_string())?;
    *state.translation.lock().unwrap() = name;
    publish(&app, &state)
}

#[tauri::command]
fn search_songs(state: State<AppState>, query: String) -> Result<Vec<SongHit>, String> {
    state
        .library
        .lock()
        .unwrap()
        .search_songs(&query)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_songs(state: State<AppState>) -> Result<Vec<SongSummary>, String> {
    state
        .library
        .lock()
        .unwrap()
        .songs()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_song(state: State<AppState>, id: i64) -> Result<Option<Song>, String> {
    state
        .library
        .lock()
        .unwrap()
        .song(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn update_song(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    title: String,
    lyrics: String,
    translation: String,
    text_size: u8,
) -> Result<SongSummary, String> {
    {
        let library = state.library.lock().unwrap();
        library
            .update_song(id, &title, &lyrics)
            .and_then(|()| library.set_song_translation(id, &translation))
            .and_then(|()| library.set_song_text_size(id, text_size))
            .map_err(|e| e.to_string())?;
    }
    let title = title.trim().to_string();
    dispatch(
        &app,
        &state,
        Command::RenameSong {
            id,
            title: title.clone(),
        },
    )?;
    publish(&app, &state)?;
    Ok(SongSummary { id, title })
}

/// Service items that point at the song stay in the running order and show as missing text.
#[tauri::command]
fn delete_song(app: AppHandle, state: State<AppState>, id: i64) -> Result<(), String> {
    state
        .library
        .lock()
        .unwrap()
        .delete_song(id)
        .map_err(|e| e.to_string())?;
    publish(&app, &state)
}

#[tauri::command]
fn list_shows(state: State<AppState>) -> Result<Vec<ShowSummary>, String> {
    state
        .library
        .lock()
        .unwrap()
        .shows()
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ShowBody {
    title: String,
    slides: Vec<DeckSlide>,
}

#[tauri::command]
fn get_show(state: State<AppState>, id: i64) -> Result<Option<ShowBody>, String> {
    Ok(state
        .library
        .lock()
        .unwrap()
        .show(id)
        .map_err(|e| e.to_string())?
        .map(|(title, slides)| ShowBody { title, slides }))
}

/// Saves a slide show over `id`, or as a new one; returns its id.
#[tauri::command]
fn save_show(
    state: State<AppState>,
    id: Option<i64>,
    title: String,
    slides: Vec<DeckSlide>,
) -> Result<i64, String> {
    state
        .library
        .lock()
        .unwrap()
        .save_show(id, &title, &slides)
        .map_err(|e| e.to_string())
}

/// Service items made from the show keep their own copy of the slides.
#[tauri::command]
fn delete_show(state: State<AppState>, id: i64) -> Result<(), String> {
    state
        .library
        .lock()
        .unwrap()
        .delete_show(id)
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ServiceList {
    services: Vec<ServiceEntry>,
    current: Option<i64>,
}

#[tauri::command]
fn list_services(state: State<AppState>) -> Result<ServiceList, String> {
    let library = state.library.lock().unwrap();
    let list = |library: &Library| -> Result<ServiceList, showcore_store::Error> {
        Ok(ServiceList {
            services: library.services()?,
            current: library.current_service_id()?,
        })
    };
    list(&library).map_err(|e| e.to_string())
}

/// Makes the service `make` returns the open one: the outputs go blank and the operator reloads.
/// The service being left was already saved by every change made to it.
fn switch_service(
    app: &AppHandle,
    state: &AppState,
    make: impl FnOnce(&Library, &Service) -> Result<Service, showcore_store::Error>,
) -> Result<(), String> {
    let service = {
        let (engine, library) = state.lock();
        make(&library, engine.service()).map_err(|e| e.to_string())?
    };
    dispatch(app, state, Command::SetService(service))
}

/// A new service, empty or (`copy`) holding a copy of the open one's items, becomes the open one.
#[tauri::command]
fn new_service(
    app: AppHandle,
    state: State<AppState>,
    name: String,
    copy: bool,
) -> Result<(), String> {
    switch_service(&app, &state, |library, open| {
        let items = if copy { open.items.clone() } else { vec![] };
        library.create_service(&name, items)
    })
}

#[tauri::command]
fn open_service(app: AppHandle, state: State<AppState>, id: i64) -> Result<(), String> {
    switch_service(&app, &state, |library, _| library.open_service(id))
}

#[tauri::command]
fn rename_service(app: AppHandle, state: State<AppState>, name: String) -> Result<(), String> {
    // Refuse a taken name before the engine changes, so the screen and the saved copy agree.
    {
        let library = state.library.lock().unwrap();
        let current = library.current_service_id().map_err(|e| e.to_string())?;
        library
            .free_service_name(&name, current)
            .map_err(|e| e.to_string())?;
    }
    dispatch(&app, &state, Command::RenameService { name })
}

#[derive(Serialize)]
struct Exported {
    path: String,
    skipped: usize,
}

/// Saves the open service, with the songs and themes it uses, to a file the user picks.
/// `None`: the dialog was cancelled. Async so the blocking dialog does not run on the main thread.
#[tauri::command]
async fn export_service(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<Exported>, String> {
    let (name, file) = {
        let (engine, library) = state.lock();
        let service = engine.service();
        (
            service.name.clone(),
            library.export_service(service).map_err(|e| e.to_string())?,
        )
    };
    let file_name = format!(
        "{}.json",
        name.replace(|c: char| c.is_control() || "/\\:*?\"<>|".contains(c), "-")
    );
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("Service", &["json"])
        .set_file_name(file_name)
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, file.json).map_err(|e| e.to_string())?;
    Ok(Some(Exported {
        path: path.to_string_lossy().into_owned(),
        skipped: file.skipped,
    }))
}

/// Opens a service file the user picks as a new service and makes it the open one. `false`: cancelled.
#[tauri::command]
async fn import_service(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("Service", &["json"])
        .blocking_pick_file()
    else {
        return Ok(false);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    let json = std::fs::read_to_string(&path).map_err(|e| format!("cannot read the file: {e}"))?;
    switch_service(&app, &state, |library, _| library.import_service(&json))?;
    Ok(true)
}

#[derive(Serialize)]
struct SongImport {
    added: usize,
    duplicates: usize,
    /// "file: reason" for each file that could not be imported.
    failed: Vec<String>,
}

/// Imports the .txt / SongSelect .usr / OpenLyrics .xml song files the user picks. All zero: cancelled.
#[tauri::command]
async fn import_songs(app: AppHandle, state: State<'_, AppState>) -> Result<SongImport, String> {
    let paths = app
        .dialog()
        .file()
        // No filter: OpenSong files have no extension. A file that cannot be read as text is listed as failed.
        .blocking_pick_files()
        .unwrap_or_default();
    let mut result = SongImport {
        added: 0,
        duplicates: 0,
        failed: vec![],
    };
    for path in paths {
        let path = path.into_path().map_err(|e| e.to_string())?;
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let imported = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                let library = state.library.lock().unwrap();
                library
                    .import_song_file(&name, &text)
                    .map_err(|e| e.to_string())
            });
        match imported {
            Ok(Some(_)) => result.added += 1,
            Ok(None) => result.duplicates += 1,
            Err(e) => result.failed.push(format!("{name}: {e}")),
        }
    }
    Ok(result)
}

#[tauri::command]
fn delete_service(state: State<AppState>, id: i64) -> Result<(), String> {
    state
        .library
        .lock()
        .unwrap()
        .delete_service(id)
        .map_err(|e| e.to_string())
}

/// Changes how many verses share a slide. A passage on screen that follows the global setting stays on
/// the slide that holds the verse it was showing first; anything else is untouched.
#[tauri::command]
fn set_verses_per_slide(
    app: AppHandle,
    state: State<AppState>,
    count: usize,
) -> Result<(), String> {
    let jump = {
        let (engine, library) = state.lock();
        let old = library.verses_per_slide().map_err(|e| e.to_string())?;
        library
            .set_verses_per_slide(count)
            .map_err(|e| e.to_string())?;
        let live = engine.live();
        let on_passage = match &live.on_screen {
            OnScreen::Blank | OnScreen::Countdown { .. } | OnScreen::Timer(_) => false,
            OnScreen::Passage(_) => true,
            OnScreen::Item { index } => matches!(
                engine.service().items.get(*index),
                Some(item @ ServiceItem::Passage { .. }) if item.verses_per_slide().is_none()
            ),
        };
        on_passage.then(|| live.slide * old / count)
    };
    if let Some(slide) = jump {
        dispatch(&app, &state, Command::GotoSlide { slide })?;
    }
    publish(&app, &state)
}

/// Gives a passage in the service its own verses per slide (`None`: the global setting). If it is on
/// screen it stays on the slide that holds the verse it was showing first.
#[tauri::command]
fn set_item_verses_per_slide(
    app: AppHandle,
    state: State<AppState>,
    index: usize,
    count: Option<usize>,
) -> Result<(), String> {
    let (old, new, slide) = {
        let (engine, library) = state.lock();
        let live = engine.live();
        let Some(item) = engine.service().items.get(index) else {
            drop((engine, library));
            return dispatch(
                &app,
                &state,
                Command::SetItemVersesPerSlide { index, count },
            );
        };
        let old = library
            .item_verses_per_slide(item)
            .map_err(|e| e.to_string())?;
        let new = match count {
            Some(n) => n,
            None => library.verses_per_slide().map_err(|e| e.to_string())?,
        };
        let on_it = live.on_screen == OnScreen::Item { index };
        (old, new, on_it.then_some(live.slide))
    };
    dispatch(
        &app,
        &state,
        Command::SetItemVersesPerSlide { index, count },
    )?;
    if let Some(slide) = slide {
        // A refused count never reaches here, so `new` is 1-10.
        dispatch(
            &app,
            &state,
            Command::GotoSlide {
                slide: slide * old / new,
            },
        )?;
    }
    Ok(())
}

#[derive(Serialize)]
struct ThemeList {
    themes: Vec<ThemeEntry>,
    active: i64,
}

#[tauri::command]
fn list_themes(state: State<AppState>) -> Result<ThemeList, String> {
    let library = state.library.lock().unwrap();
    let list = |library: &Library| -> Result<ThemeList, showcore_store::Error> {
        Ok(ThemeList {
            themes: library.themes()?,
            active: library.active_theme_id()?,
        })
    };
    list(&library).map_err(|e| e.to_string())
}

/// Runs a library change to the themes, then redraws every output with it.
fn change_themes(
    app: &AppHandle,
    state: &AppState,
    change: impl FnOnce(&Library) -> Result<(), showcore_store::Error>,
) -> Result<(), String> {
    change(&state.library.lock().unwrap()).map_err(|e| e.to_string())?;
    publish(app, state)
}

#[tauri::command]
fn add_theme(app: AppHandle, state: State<AppState>, theme: Theme) -> Result<(), String> {
    change_themes(&app, &state, |l| l.add_theme(&theme).map(drop))
}

#[tauri::command]
fn update_theme(
    app: AppHandle,
    state: State<AppState>,
    id: i64,
    theme: Theme,
) -> Result<(), String> {
    change_themes(&app, &state, |l| l.update_theme(id, &theme))
}

#[tauri::command]
fn delete_theme(app: AppHandle, state: State<AppState>, id: i64) -> Result<(), String> {
    change_themes(&app, &state, |l| l.delete_theme(id))
}

#[tauri::command]
fn set_active_theme(app: AppHandle, state: State<AppState>, id: i64) -> Result<(), String> {
    change_themes(&app, &state, |l| l.set_active_theme(id))
}

const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const VIDEO_EXTENSIONS: [&str; 4] = ["mp4", "m4v", "mov", "webm"];
const IMAGE_MAX_BYTES: usize = 40 << 20;
// shortcut: the whole file crosses IPC in memory; copy by path (dialog plugin) for bigger videos.
const VIDEO_MAX_BYTES: usize = 300 << 20;

/// Stores an image or video (raw request body, extension in the `x-ext` header) in the media folder and
/// returns its absolute path, which the asset protocol scope in `tauri.conf.json` allows outputs to load.
#[tauri::command]
fn add_media(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected the file as raw bytes".into());
    };
    let ext = request
        .headers()
        .get("x-ext")
        .and_then(|v| v.to_str().ok())
        .map(str::to_lowercase)
        .filter(|e| {
            IMAGE_EXTENSIONS.contains(&e.as_str()) || VIDEO_EXTENSIONS.contains(&e.as_str())
        })
        .ok_or_else(|| {
            format!(
                "media must be {} or {}",
                IMAGE_EXTENSIONS.join(", "),
                VIDEO_EXTENSIONS.join(", ")
            )
        })?;
    let (max, what) = if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        (VIDEO_MAX_BYTES, "video")
    } else {
        (IMAGE_MAX_BYTES, "image")
    };
    if bytes.is_empty() || bytes.len() > max {
        return Err(format!(
            "the {what} must be between 1 byte and {} MB",
            max >> 20
        ));
    }
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let path = dir.join(format!("{nanos}.{ext}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn add_song(
    state: State<AppState>,
    title: String,
    lyrics: String,
    translation: String,
    text_size: u8,
) -> Result<SongSummary, String> {
    let library = state.library.lock().unwrap();
    let id = library
        .add_song(&title, &lyrics)
        .map_err(|e| e.to_string())?;
    library
        .set_song_translation(id, &translation)
        .and_then(|()| library.set_song_text_size(id, text_size))
        .map_err(|e| e.to_string())?;
    Ok(SongSummary {
        id,
        title: title.trim().to_string(),
    })
}

/// Sync command: Tauri runs it on the main thread, which window creation requires on some platforms.
#[tauri::command]
fn sync_outputs(app: AppHandle) -> Result<Vec<String>, String> {
    sync_output_windows(&app).map_err(|e| e.to_string())
}

/// Width / height of the first open output window, or None when no output is open.
// shortcut: with outputs of different shapes only the first is matched.
#[tauri::command]
fn output_aspect(app: AppHandle) -> Option<f64> {
    let mut labels: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(l, _)| l.starts_with(LABEL_PREFIX))
        .collect();
    labels.sort_by(|a, b| a.0.cmp(&b.0));
    let size = labels.first()?.1.inner_size().ok()?;
    (size.height > 0).then(|| f64::from(size.width) / f64::from(size.height))
}

fn sync_output_windows(app: &AppHandle) -> tauri::Result<Vec<String>> {
    let to_info = |m: &tauri::Monitor| MonitorInfo {
        x: m.position().x,
        y: m.position().y,
        width: m.size().width,
        height: m.size().height,
    };
    let monitors: Vec<MonitorInfo> = app.available_monitors()?.iter().map(to_info).collect();
    let window_monitor = match app.get_webview_window("main") {
        Some(w) => w.current_monitor()?.as_ref().map(to_info),
        None => None,
    };
    let plans = outputs::plan(
        &monitors,
        outputs::operator_index(&monitors, window_monitor.as_ref()),
    );

    for (label, window) in app.webview_windows() {
        if label.starts_with(LABEL_PREFIX) && !plans.iter().any(|p| p.label == label) {
            window.close()?;
        }
    }
    for plan in &plans {
        if app.get_webview_window(&plan.label).is_none() {
            open_output(app, plan)?;
        }
    }
    Ok(plans.into_iter().map(|p| p.label).collect())
}

fn open_output(app: &AppHandle, plan: &OutputPlan) -> tauri::Result<()> {
    let builder =
        WebviewWindowBuilder::new(app, &plan.label, WebviewUrl::App("output.html".into()))
            .title("ShowCore output");
    match &plan.placement {
        Placement::Preview => {
            builder.inner_size(960.0, 540.0).build()?;
        }
        Placement::Fullscreen(m) => {
            let window = builder.decorations(false).visible(false).build()?;
            // Position on the target monitor first so fullscreen picks that monitor.
            // Logical units of the target monitor: a physical position would be scaled by the
            // window's own monitor, which lands on the wrong screen when the two differ (Retina + external).
            let scale = app
                .available_monitors()?
                .iter()
                .find(|mon| mon.position().x == m.x && mon.position().y == m.y)
                .map_or(1.0, tauri::Monitor::scale_factor);
            window.set_position(LogicalPosition::new(
                f64::from(m.x) / scale,
                f64::from(m.y) / scale,
            ))?;
            window.set_size(LogicalSize::new(
                f64::from(m.width) / scale,
                f64::from(m.height) / scale,
            ))?;
            #[cfg(target_os = "macos")]
            window.set_simple_fullscreen(true)?; // no Spaces animation, hides menu bar on that screen
            #[cfg(not(target_os = "macos"))]
            window.set_fullscreen(true)?;
            window.show()?;
        }
    }
    Ok(())
}

const DEMO_AMAZING_GRACE: &str = "[Verse 1]
Amazing grace! how sweet the sound,
That saved a wretch like me!
I once was lost, but now am found,
Was blind, but now I see.

[Verse 2]
'Twas grace that taught my heart to fear,
And grace my fears relieved;
How precious did that grace appear
The hour I first believed!

[Verse 3]
Through many dangers, toils and snares,
I have already come;
'Tis grace hath brought me safe thus far,
And grace will lead me home.
";

const DEMO_HOLY_HOLY_HOLY: &str = "[Verse 1]
Holy, holy, holy! Lord God Almighty!
Early in the morning our song shall rise to Thee;
Holy, holy, holy! merciful and mighty,
God in three Persons, blessed Trinity!

[Verse 2]
Holy, holy, holy! all the saints adore Thee,
Casting down their golden crowns around the glassy sea;
Cherubim and seraphim falling down before Thee,
Which wert, and art, and evermore shalt be.

[Verse 1]
";

/// A service item for the library song called `title`, adding the song from `lyrics` first if missing.
fn demo_song(
    library: &Library,
    title: &str,
    lyrics: &str,
) -> Result<ServiceItem, showcore_store::Error> {
    let existing = library.songs()?.into_iter().find(|s| s.title == title);
    let id = match existing {
        Some(song) => song.id,
        None => library.add_song(title, lyrics)?,
    };
    Ok(ServiceItem::song(id, title))
}

fn demo_service(library: &Library) -> Result<Service, showcore_store::Error> {
    use showcore_model::Book;
    let passage = |book, chapter| {
        ServiceItem::passage(PassageRef {
            book: Book::new(book).unwrap(),
            chapter,
            verses: None,
        })
    };
    Ok(Service {
        name: "Demo service".into(),
        items: vec![
            demo_song(library, "Amazing Grace", DEMO_AMAZING_GRACE)?,
            passage(43, 3),
            demo_song(library, "Holy, Holy, Holy", DEMO_HOLY_HOLY_HOLY)?,
            passage(19, 23),
        ],
    })
}

/// Imports every `*.xml` in `dir` whose translation (file stem) is not in the library yet.
fn import_missing_bibles(library: &mut Library, dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return; // no such folder: nothing to import
    };
    for path in entries.flatten().map(|e| e.path()) {
        let (Some("xml"), Some(stem)) = (
            path.extension().and_then(|e| e.to_str()),
            path.file_stem().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        let name = stem.to_uppercase();
        if library.has_translation(&name).unwrap_or(false) {
            continue;
        }
        let imported = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|xml| {
                library
                    .import_bible_xml(&name, &xml)
                    .map_err(|e| e.to_string())
            });
        match imported {
            Ok(n) => eprintln!("imported {name}: {n} verses from {}", path.display()),
            Err(e) => eprintln!("could not import {}: {e}", path.display()),
        }
    }
}

const AUDIO_EXTENSIONS: [&str; 5] = ["mp3", "m4a", "wav", "aac", "ogg"];

fn media_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("media");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

#[derive(Serialize)]
struct MediaPick {
    title: String,
    kind: MediaKind,
    src: String,
}

fn media_kind(ext: &str) -> Option<MediaKind> {
    let ext = ext.to_lowercase();
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        Some(MediaKind::Image)
    } else if VIDEO_EXTENSIONS.contains(&ext.as_str()) {
        Some(MediaKind::Video)
    } else if AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        Some(MediaKind::Audio)
    } else {
        None
    }
}

/// Lets the user pick image, video and sound files (images only for a slideshow), copies them into the
/// media folder, where outputs may load them from, and returns where they went. Empty: cancelled.
#[tauri::command]
async fn pick_media(app: AppHandle, images_only: bool) -> Result<Vec<MediaPick>, String> {
    let mut exts: Vec<&str> = IMAGE_EXTENSIONS.to_vec();
    if !images_only {
        exts.extend(VIDEO_EXTENSIONS);
        exts.extend(AUDIO_EXTENSIONS);
    }
    let picked = app
        .dialog()
        .file()
        .add_filter("Media", &exts)
        .blocking_pick_files()
        .unwrap_or_default();
    let dir = media_dir(&app)?;
    let mut out = vec![];
    for (n, file) in picked.into_iter().enumerate() {
        let path = file.into_path().map_err(|e| e.to_string())?;
        let ext = path
            .extension()
            .map_or_else(String::new, |e| e.to_string_lossy().into_owned());
        let Some(kind) = media_kind(&ext) else {
            continue;
        };
        let dest = dir.join(format!("{}-{n}.{}", now_ms(), ext.to_lowercase()));
        std::fs::copy(&path, &dest).map_err(|e| format!("{}: {e}", path.display()))?;
        let title = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        out.push(MediaPick {
            title,
            kind,
            src: dest.to_string_lossy().into_owned(),
        });
    }
    Ok(out)
}

/// Lets the user pick a PowerPoint, PDF or text file and returns it as a text-slide deck. None: cancelled.
// shortcut: text only. Pictures and layout in a .pptx or .pdf are dropped; export them as images and use "Slideshow from images".
#[tauri::command]
async fn import_deck(app: AppHandle) -> Result<Option<ServiceItem>, String> {
    let Some(file) = app
        .dialog()
        .file()
        .add_filter("Slides", &["pptx", "pdf", "txt"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let title = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let texts = tauri::async_runtime::spawn_blocking(move || docimport::import_slides(&path))
        .await
        .map_err(|e| e.to_string())??;
    if texts.iter().all(|t| t.trim().is_empty()) {
        return Err("no text found in that file".into());
    }
    Ok(Some(ServiceItem::Deck {
        title,
        slides: texts
            .into_iter()
            .map(|text| DeckSlide {
                text,
                ..DeckSlide::default()
            })
            .collect(),
        theme: None,
        notes: None,
    }))
}

/// The main display as a JPEG, for the screen-share item.
#[tauri::command]
async fn screen_frame() -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(screen::capture)
        .await
        .map_err(|e| e.to_string())?
        .map(tauri::ipc::Response::new)
}

struct Recording(Mutex<Option<recorder::Recorder>>);

#[tauri::command]
fn record_start(app: AppHandle, rec: State<Recording>) -> Result<(), String> {
    let mut slot = rec.0.lock().unwrap();
    if slot.is_some() {
        return Ok(());
    }
    let path = media_dir(&app)?.join(format!("rec-{}.wav", now_ms()));
    *slot = Some(recorder::Recorder::start(path)?);
    Ok(())
}

/// Stops the recording; it is a sound file in the media folder like any other.
#[tauri::command]
fn record_stop(rec: State<Recording>) -> Result<Option<MediaPick>, String> {
    let Some(recorder) = rec.0.lock().unwrap().take() else {
        return Ok(None);
    };
    let (path, secs) = recorder.stop()?;
    Ok(Some(MediaPick {
        title: format!("Recording {}:{:02}", secs / 60, secs % 60),
        kind: MediaKind::Audio,
        src: path.to_string_lossy().into_owned(),
    }))
}

#[tauri::command]
fn list_recordings(app: AppHandle) -> Result<Vec<MediaPick>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(media_dir(&app)?)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("rec-"))
        })
        .collect();
    files.sort();
    files.reverse(); // newest first
    let total = files.len();
    Ok(files
        .into_iter()
        .enumerate()
        .map(|(i, p)| MediaPick {
            title: format!("Recording {}", total - i),
            kind: MediaKind::Audio,
            src: p.to_string_lossy().into_owned(),
        })
        .collect())
}

#[tauri::command]
fn audience_overview(state: State<AppState>) -> audience::Overview {
    state.audience.overview()
}

/// Q&A and poll buttons: `remove`/`show_question` (with `id`), `start_poll` (question, options),
/// `close_poll`, `end_poll`, `show_poll`, `hide`.
#[tauri::command]
fn audience_act(
    app: AppHandle,
    state: State<AppState>,
    action: String,
    id: Option<u64>,
    question: Option<String>,
    options: Option<Vec<String>>,
) -> Result<(), String> {
    let a = &state.audience;
    match action.as_str() {
        "remove" => a.remove(id.unwrap_or(0)),
        "show_question" if !a.show_question(id.unwrap_or(0)) => {
            return Err("that question is gone".into());
        }
        "show_question" => {}
        "start_poll" => a
            .start_poll(&question.unwrap_or_default(), options.unwrap_or_default())
            .map_err(str::to_string)?,
        "close_poll" => a.close_poll(),
        "end_poll" => a.end_poll(),
        "show_poll" if !a.show_poll() => return Err("start a poll first".into()),
        "show_poll" => {}
        "hide" => a.hide(),
        other => return Err(format!("unknown audience action {other}")),
    }
    publish(&app, &state)
}

#[derive(Serialize)]
struct AudienceLink {
    url: String,
    qr: Option<String>,
}

/// Where phones go to ask questions and vote (the remote must be running).
#[tauri::command]
fn audience_link(remote: State<Remote>) -> Option<AudienceLink> {
    let url = remote.0.lock().unwrap().as_ref()?.audience_url.clone();
    Some(AudienceLink {
        qr: qr_svg(&url),
        url,
    })
}

fn qr_svg(url: &str) -> Option<String> {
    let code = qrcode::QrCode::new(url).ok()?;
    Some(
        code.render::<qrcode::render::svg::Color>()
            .min_dimensions(160, 160)
            .build(),
    )
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Remote(Mutex::new(None)))
        .manage(Voice(Mutex::new(None)))
        .manage(Recording(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            snapshot,
            current_frame,
            set_look,
            send,
            parse_reference,
            list_songs,
            list_shows,
            get_show,
            save_show,
            delete_show,
            get_song,
            add_song,
            update_song,
            delete_song,
            set_verses_per_slide,
            set_item_verses_per_slide,
            export_service,
            import_songs,
            search_songs,
            search_verses,
            complete_reference,
            find_lyrics,
            import_lyrics_page,
            check_update,
            open_release_page,
            obs_config,
            obs_set_config,
            obs_scenes,
            obs_set_scene,
            assistant_config,
            assistant_set_config,
            assistant_ask,
            assistant_test,
            assistant_models,
            assistant_apply,
            pco_config,
            pco_set_config,
            pco_service_types,
            pco_plans,
            pco_import,
            inputs::input_config,
            inputs::input_set_config,
            inputs::midi_ports,
            inputs::midi_learn,
            voice_config,
            voice_set_config,
            import_bibles,
            list_translations,
            set_translation,
            stage,
            start_timer,
            pause_timer,
            media_control,
            pick_media,
            import_deck,
            screen_frame,
            record_start,
            record_stop,
            list_recordings,
            audience_overview,
            audience_act,
            audience_link,
            set_stage_message,
            set_alert,
            set_ink,
            voice_status,
            voice_download,
            voice_start,
            voice_stop,
            start_remote,
            stop_remote,
            remote_new_address,
            remote_url,
            remote_qr,
            open_stage,
            import_service,
            list_services,
            new_service,
            open_service,
            rename_service,
            delete_service,
            list_themes,
            add_theme,
            update_theme,
            delete_theme,
            set_active_theme,
            add_media,
            sync_outputs,
            output_aspect
        ])
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            // Read every secret now: moves old plain-text ones into the Keychain, and any Keychain
            // permission prompt appears at start-up rather than during a service.
            let h = app.handle();
            let _ = (
                obs_config_of(h),
                assistant_creds(h),
                pco_creds(h),
                voice_config_of(h),
            );
            let mut library = Library::open(&data_dir.join("showcore.db"))?;
            import_missing_bibles(&mut library, &data_dir.join("bibles"));
            if let Ok(res) = app.path().resource_dir() {
                import_missing_bibles(&mut library, &res.join("bibles")); // the Bibles shipped in the bundle
            }
            if cfg!(debug_assertions) {
                // Dev builds also pick up the Bible shipped in the repo.
                let repo_bibles = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/bibles");
                import_missing_bibles(&mut library, &repo_bibles);
            }

            let mut engine = Engine::default();
            let saved = library.load_service().unwrap_or_else(|e| {
                eprintln!("starting with a fresh service: {e}");
                None
            });
            let service = match saved {
                Some(service) => service,
                None => {
                    // First dev launch: seed a demo service to have something to drive.
                    let (name, items) = if cfg!(debug_assertions) {
                        let demo = demo_service(&library)?;
                        (library.unused_service_name(&demo.name)?, demo.items)
                    } else {
                        (library.unused_service_name("New service")?, vec![])
                    };
                    library.create_service(&name, items)?
                }
            };
            engine.apply(Command::SetService(service), |_| 1)?;
            let translation = library.translation()?;
            app.manage(AppState {
                engine: Mutex::new(engine),
                library: Mutex::new(library),
                stage_message: Mutex::new(String::new()),
                alert: Mutex::new(String::new()),
                ink: Mutex::new(vec![]),
                translation: Mutex::new(translation),
                media_ctl: Mutex::new((false, 0)),
                audience: std::sync::Arc::default(),
            });

            app.manage(inputs::Inputs::default());
            if let Err(e) = inputs::start(app.handle()) {
                eprintln!("inputs: {e}");
            }

            if std::env::var_os("SHOWCORE_AUTO_OUTPUTS").is_some() {
                sync_output_windows(app.handle())?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running ShowCore");
}

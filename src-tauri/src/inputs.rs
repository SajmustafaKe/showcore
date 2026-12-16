//! Listens for OSC (UDP) and MIDI so a Stream Deck, TouchOSC, Companion or a keyboard with pads can
//! drive the service. Both turn what they hear into an [`actions`](crate::actions) text and run it.
//! The phone remote's REST routes use the same vocabulary.

use crate::actions::{self, Action, MidiBinding};
use crate::{AppState, dispatch, obs, obs_config_of};
use midir::{MidiInput, MidiInputConnection};
use serde::{Deserialize, Serialize};
use std::{
    net::UdpSocket,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_BINDINGS: usize = 128;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Config {
    /// UDP port to listen on for OSC; 0 is off.
    pub osc_port: u16,
    /// Also accept OSC from other devices on the network. Off, only this computer can send.
    pub osc_lan: bool,
    /// Name of the MIDI input to listen to; empty is off.
    pub midi_device: String,
    pub bindings: Vec<MidiBinding>,
}

impl Config {
    fn check(&self) -> Result<(), String> {
        if self.bindings.len() > MAX_BINDINGS {
            return Err(format!("At most {MAX_BINDINGS} MIDI buttons"));
        }
        for b in &self.bindings {
            if !matches!(b.kind.as_str(), "note" | "cc") || b.channel > 16 || b.number > 127 {
                return Err("A MIDI button is not valid".into());
            }
            if actions::parse(&b.action).is_none() {
                return Err(format!("Unknown action \"{}\"", b.action));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Running {
    stop: Option<Arc<AtomicBool>>,
    osc: Option<JoinHandle<()>>,
    // Held so the MIDI port stays open; dropping it closes the port.
    midi: Option<MidiInputConnection<()>>,
}

#[derive(Default)]
pub struct Inputs {
    running: Mutex<Running>,
    learning: Arc<AtomicBool>,
}

#[derive(Serialize, Clone)]
struct InputEvent {
    source: String,
    action: String,
    error: Option<String>,
}

fn config_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("inputs.json"))
}

fn config_of(app: &AppHandle) -> Config {
    config_file(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Runs an action; the one place REST, OSC and MIDI all end up.
pub fn run(app: &AppHandle, action: Action) -> Result<(), String> {
    match action {
        Action::Cmd(cmd) => dispatch(app, &app.state::<AppState>(), cmd),
        Action::ObsScene(name) => {
            // Off-thread so a slow or absent OBS never holds up the controller.
            let (app, config) = (app.clone(), obs_config_of(app));
            std::thread::spawn(move || {
                let status = obs::set_scene(&config, &name).err().unwrap_or_default();
                let _ = app.emit("obs-status", status);
            });
            Ok(())
        }
    }
}

fn fire(app: &AppHandle, source: String, text: String) {
    let error = match actions::parse(&text) {
        Some(action) => run(app, action).err(),
        None => Some(format!("Unknown action \"{text}\"")),
    };
    let _ = app.emit(
        "input-event",
        InputEvent {
            source,
            action: text,
            error,
        },
    );
}

fn listen_osc(
    app: &AppHandle,
    config: &Config,
    stop: Arc<AtomicBool>,
) -> Result<Option<JoinHandle<()>>, String> {
    if config.osc_port == 0 {
        return Ok(None);
    }
    let host = if config.osc_lan {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };
    let socket = UdpSocket::bind((host, config.osc_port))
        .map_err(|e| format!("OSC port {}: {e}", config.osc_port))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|e| e.to_string())?;
    let app = app.clone();
    Ok(Some(std::thread::spawn(move || {
        let mut buf = [0u8; 2048];
        while !stop.load(Ordering::Relaxed) {
            let Ok((n, from)) = socket.recv_from(&mut buf) else {
                continue;
            };
            for text in actions::osc_actions(&buf[..n]) {
                fire(&app, format!("OSC {from}"), text);
            }
        }
    })))
}

fn listen_midi(
    app: &AppHandle,
    config: &Config,
    learning: Arc<AtomicBool>,
) -> Result<Option<MidiInputConnection<()>>, String> {
    if config.midi_device.is_empty() {
        return Ok(None);
    }
    let input = MidiInput::new("showcore").map_err(|e| e.to_string())?;
    let port = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).is_ok_and(|n| n == config.midi_device))
        .ok_or_else(|| format!("MIDI device \"{}\" is not connected", config.midi_device))?;
    let (app, bindings) = (app.clone(), config.bindings.clone());
    input
        .connect(
            &port,
            "showcore-in",
            move |_, msg, ()| {
                let Some(key) = actions::midi_key(msg) else {
                    return;
                };
                if learning.swap(false, Ordering::Relaxed) {
                    let _ = app.emit("midi-learn", key);
                } else if let Some(action) = actions::midi_action(&bindings, &key) {
                    fire(
                        &app,
                        format!("MIDI {} {} ch {}", key.kind, key.number, key.channel),
                        action.to_string(),
                    );
                }
            },
            (),
        )
        .map(Some)
        .map_err(|e| e.to_string())
}

/// (Re)starts the listeners from the saved settings. Both are tried, so a missing MIDI device does
/// not keep OSC from starting; the first problem is returned.
pub fn start(app: &AppHandle) -> Result<(), String> {
    let inputs = app.state::<Inputs>();
    let mut running = inputs.running.lock().unwrap();
    if let Some(stop) = running.stop.take() {
        stop.store(true, Ordering::Relaxed);
    }
    if let Some(thread) = running.osc.take() {
        let _ = thread.join();
    }
    running.midi = None;
    inputs.learning.store(false, Ordering::Relaxed);
    let config = config_of(app);
    let stop = Arc::new(AtomicBool::new(false));
    let osc = listen_osc(app, &config, stop.clone());
    let midi = listen_midi(app, &config, inputs.learning.clone());
    running.stop = Some(stop);
    let (osc, midi) = match (osc, midi) {
        (Ok(o), Ok(m)) => (o, m),
        (o, m) => {
            let first = o.as_ref().err().or(m.as_ref().err()).cloned();
            running.osc = o.ok().flatten();
            running.midi = m.ok().flatten();
            return Err(first.unwrap_or_default());
        }
    };
    running.osc = osc;
    running.midi = midi;
    Ok(())
}

#[tauri::command]
pub fn input_config(app: AppHandle) -> Config {
    config_of(&app)
}

#[tauri::command]
pub async fn input_set_config(app: AppHandle, config: Config) -> Result<(), String> {
    config.check()?;
    let path = config_file(&app)?;
    std::fs::write(
        path,
        serde_json::to_string(&config).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || start(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn midi_ports() -> Vec<String> {
    let Ok(input) = MidiInput::new("showcore") else {
        return vec![];
    };
    input
        .ports()
        .iter()
        .filter_map(|p| input.port_name(p).ok())
        .collect()
}

/// While on, the next MIDI press is reported as `midi-learn` instead of running its action.
#[tauri::command]
pub fn midi_learn(inputs: State<Inputs>, on: bool) {
    inputs.learning.store(on, Ordering::Relaxed);
}

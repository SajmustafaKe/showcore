//! Live Scripture: listens on the default microphone, transcribes it and hands each piece of text to a
//! callback. The default engine is local (whisper.cpp): nothing leaves the machine. The operator can
//! choose Deepgram instead, which sends each non-silent 4-second piece of audio to api.deepgram.com, or
//! TinyASR (English only, ~34 MB, runs locally too).
//! Nothing reaches the screen from here; the host turns the text into a *suggestion* the operator confirms.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

const RATE: usize = 16_000;
/// Audio is transcribed in pieces of this many seconds.
const CHUNK_SECS: usize = 4;
/// Seconds of the previous piece kept in front of the next, so a reference cut by a chunk edge survives.
const OVERLAP_SECS: usize = 1;
/// Below this RMS a chunk is treated as silence: whisper invents text for silence.
const SILENCE: f32 = 0.004;
// shortcut: the multilingual "base" model (~142 MB) is fast on a CPU but misses names; offer "small" (~466 MB) if accuracy disappoints.
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin";

// TinyASR (Telegram, Apache-2.0): the English pack also holds Spanish, Italian and Portuguese; only "en" is used.
const TINY_ASR_URL: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/en-es-it-pt.tzf.gz";
const TINY_VAD_URL: &str =
    "https://huggingface.co/TelegramMessenger/TinyASR/resolve/main/models/silero_vad.onnx.gz";

pub fn model_path(data_dir: &Path) -> PathBuf {
    data_dir.join("models").join("ggml-base.bin")
}

/// The TinyASR recogniser and its voice-activity model.
pub fn tiny_paths(data_dir: &Path) -> (PathBuf, PathBuf) {
    let dir = data_dir.join("models");
    (dir.join("tinyasr-en.tzf"), dir.join("silero_vad.onnx"))
}

pub fn download_whisper(data_dir: &Path, progress: impl Fn(u64, u64)) -> Result<(), String> {
    download_model(MODEL_URL, &model_path(data_dir), false, progress)
}

/// Fetches both TinyASR files; progress restarts for each.
pub fn download_tiny(data_dir: &Path, progress: impl Fn(u64, u64)) -> Result<(), String> {
    let (asr, vad) = tiny_paths(data_dir);
    download_model(TINY_VAD_URL, &vad, true, &progress)?;
    download_model(TINY_ASR_URL, &asr, true, &progress)
}

/// Downloads `url` to `path` (through a `.part` file, so a half download is never used), unzipping a
/// `.gz` when `gunzip`, reporting `(bytes so far, total)`.
fn download_model(
    url: &str,
    path: &Path,
    gunzip: bool,
    progress: impl Fn(u64, u64),
) -> Result<(), String> {
    std::fs::create_dir_all(path.parent().ok_or("bad model path")?).map_err(|e| e.to_string())?;
    let response = ureq::get(url).call().map_err(|e| e.to_string())?;
    let total = response.body().content_length().unwrap_or(0);
    let part = path.with_extension("part");
    let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
    let mut body = response.into_body().into_reader();
    let (mut buf, mut done, mut reported) = (vec![0u8; 64 * 1024], 0u64, 0u64);
    loop {
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - reported >= 1 << 20 {
            reported = done;
            progress(done, total);
        }
    }
    if total != 0 && done != total {
        return Err(format!("download cut short ({done} of {total} bytes)"));
    }
    file.sync_all().map_err(|e| e.to_string())?;
    if gunzip {
        let unzipped = path.with_extension("unzipped");
        let mut out = std::fs::File::create(&unzipped).map_err(|e| e.to_string())?;
        let input = std::fs::File::open(&part).map_err(|e| e.to_string())?;
        std::io::copy(&mut flate2::read::GzDecoder::new(input), &mut out)
            .map_err(|e| format!("unzipping the model: {e}"))?;
        out.sync_all().map_err(|e| e.to_string())?;
        std::fs::remove_file(&part).map_err(|e| e.to_string())?;
        std::fs::rename(&unzipped, path).map_err(|e| e.to_string())?;
    } else {
        std::fs::rename(&part, path).map_err(|e| e.to_string())?;
    }
    progress(done, total);
    Ok(())
}

/// Which recogniser turns audio into text.
pub enum Engine {
    /// whisper.cpp with the model file at this path.
    Local(PathBuf),
    /// Deepgram's hosted speech-to-text with this API key.
    Deepgram(String),
    /// TinyASR (English only) with the recogniser and voice-activity files.
    Tiny { asr: PathBuf, vad: PathBuf },
}

enum Recognizer {
    Local(Box<whisper_rs::WhisperState>),
    Cloud(String),
}

pub struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Running {
    pub fn stop(self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.thread.join();
    }
}

/// Starts listening. `lang` is a language code ("en", "sw"). Setup errors (no model,
/// no microphone, permission denied) come back here; `heard` gets every non-silent piece of text
/// (and, for Deepgram, a line saying why a piece could not be transcribed).
pub fn start(
    engine: Engine,
    lang: &'static str,
    heard: impl Fn(String) + Send + 'static,
) -> Result<Running, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    // The audio stream is not `Send` on every platform, so it is built and dropped on this thread.
    let thread = std::thread::spawn(move || {
        let setup = open(&engine);
        let (ctx, tiny, stream, samples) = match setup {
            Ok(s) => s,
            Err(e) => {
                let _ = ready_tx.send(Err(e));
                return;
            }
        };
        let _ = ready_tx.send(Ok(()));
        if let Some(models) = tiny {
            run_tiny(&models, &samples, &flag, &heard);
            drop(stream);
            return;
        }
        let mut recognizer = match (&engine, &ctx) {
            (Engine::Deepgram(key), _) => Recognizer::Cloud(key.clone()),
            (Engine::Tiny { .. }, _) => return,
            (Engine::Local(_), Some(ctx)) => match ctx.create_state() {
                Ok(s) => Recognizer::Local(Box::new(s)),
                Err(_) => return,
            },
            (Engine::Local(_), None) => return,
        };
        let mut last_error = String::new();
        let prompt = if lang == "sw" {
            "Yohana sura ya 3 aya ya 16. Zaburi 23. Warumi 8:28."
        } else {
            "John chapter 3 verse 16. Psalm 23. Romans 8:28. First Corinthians 13."
        };
        let mut tail: Vec<f32> = vec![];
        while !flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            let fresh = {
                let mut s = samples.lock().unwrap();
                if s.len() < CHUNK_SECS * RATE {
                    continue;
                }
                std::mem::take(&mut *s)
            };
            let mut audio = std::mem::take(&mut tail);
            audio.extend_from_slice(&fresh);
            tail = audio[audio.len().saturating_sub(OVERLAP_SECS * RATE)..].to_vec();
            if rms(&fresh) < SILENCE {
                continue;
            }
            let text = match &mut recognizer {
                Recognizer::Local(state) => transcribe_local(state, lang, prompt, &audio),
                Recognizer::Cloud(key) => match transcribe_cloud(key, lang, &audio) {
                    Ok(text) => text,
                    Err(e) => {
                        // Say so once per distinct failure; a dead network must not flood the screen.
                        if e != last_error {
                            heard(format!("(Deepgram: {e})"));
                            last_error = e;
                        }
                        continue;
                    }
                },
            };
            let text = text.trim();
            if !text.is_empty() {
                heard(text.to_string());
            }
        }
        drop(stream);
    });
    ready_rx
        .recv()
        .map_err(|_| "voice thread died".to_string())??;
    Ok(Running { stop, thread })
}

/// TinyASR streams: it hears speech through its own voice-activity model and commits a sentence when
/// the speaker pauses, so no silence gate or overlap is needed here.
// shortcut: only committed sentences are sent on, so text arrives at each pause, not word by word; use `Event::Partial` if that is too late.
fn run_tiny(
    models: &tinyasr::Models,
    samples: &Mutex<Vec<f32>>,
    stop: &AtomicBool,
    heard: &impl Fn(String),
) {
    let mut session = tinyasr::Session::new(models, &["en"], tinyasr::Options::default());
    let say = |events: Vec<tinyasr::Event>| {
        for event in events {
            if let tinyasr::Event::Commit(words) = event {
                let text = join_words(&words);
                if !text.is_empty() {
                    heard(text);
                }
            }
        }
    };
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        let fresh = std::mem::take(&mut *samples.lock().unwrap());
        if !fresh.is_empty() {
            say(session.push(&fresh));
        }
    }
    say(session.finish());
}

/// Words with their punctuation, a space between them unless the word is marked `join`.
fn join_words(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for w in words {
        if !out.is_empty() && !w.join {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out.trim().to_string()
}

fn transcribe_local(
    state: &mut whisper_rs::WhisperState,
    lang: &str,
    prompt: &str,
    audio: &[f32],
) -> String {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(lang));
    params.set_initial_prompt(prompt);
    params.set_n_threads(4);
    params.set_no_context(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    if state.full(params, audio).is_err() {
        return String::new();
    }
    (0..state.full_n_segments())
        .filter_map(|i| state.get_segment(i))
        .filter_map(|s| s.to_str().ok().map(str::to_owned))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 16 kHz mono 16-bit WAV, which Deepgram detects without further parameters.
fn wav(samples: &[f32]) -> Vec<u8> {
    let data = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&(RATE as u32).to_le_bytes());
    out.extend_from_slice(&(RATE as u32 * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for v in samples {
        out.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

/// The transcript in a Deepgram `/v1/listen` response.
fn deepgram_transcript(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    v["results"]["channels"][0]["alternatives"][0]["transcript"]
        .as_str()
        .map(str::to_owned)
}

// shortcut: one HTTPS request per 4-second piece (not a websocket stream), so words arrive a second or two late; stream when that is too slow.
fn transcribe_cloud(key: &str, lang: &str, audio: &[f32]) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .post("https://api.deepgram.com/v1/listen")
        .query("model", "nova-3")
        .query("language", lang)
        .header("Authorization", format!("Token {key}"))
        .header("Content-Type", "audio/wav")
        .send(&wav(audio))
        .map_err(|e| e.to_string())?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    if status != 200 {
        let why = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v["err_msg"].as_str().map(str::to_owned))
            .unwrap_or_default();
        return Err(format!("HTTP {status} {why}").trim().to_string());
    }
    deepgram_transcript(&body).ok_or_else(|| "unexpected reply".to_string())
}

type Opened = (
    Option<WhisperContext>,
    Option<tinyasr::Models>,
    cpal::Stream,
    Arc<Mutex<Vec<f32>>>,
);

fn open(engine: &Engine) -> Result<Opened, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let mut tiny = None;
    let ctx = match engine {
        Engine::Local(model) => {
            if !model.exists() {
                return Err("the speech model is not downloaded yet".into());
            }
            let path = model.to_str().ok_or("model path is not UTF-8")?;
            Some(
                WhisperContext::new_with_params(path, WhisperContextParameters::default())
                    .map_err(|e| format!("loading the speech model: {e}"))?,
            )
        }
        Engine::Deepgram(_) => None,
        Engine::Tiny { asr, vad } => {
            if !asr.exists() || !vad.exists() {
                return Err("the speech model is not downloaded yet".into());
            }
            let read = |p: &Path| std::fs::read(p).map_err(|e| e.to_string());
            let (asr, vad) = (read(asr)?, read(vad)?);
            let mut models = tinyasr::Models::load(tinyasr::Files {
                asr: &asr,
                vad: &vad,
            })
            .map_err(|e| format!("loading the speech model: {e}"))?;
            models.set_threads(2);
            tiny = Some(models);
            None
        }
    };
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("no microphone found")?;
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    if config.sample_format() != cpal::SampleFormat::F32 {
        // shortcut: only f32 microphones (every Mac, most PCs); convert other formats when one turns up.
        return Err(format!(
            "unsupported microphone format {}",
            config.sample_format()
        ));
    }
    let (channels, rate) = (config.channels() as usize, config.sample_rate() as usize);
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let sink = samples.clone();
    let stream = device
        .build_input_stream::<f32, _, _>(
            config.into(),
            move |data, _| {
                let mono: Vec<f32> = data
                    .chunks(channels)
                    .map(|f| f.iter().sum::<f32>() / channels as f32)
                    .collect();
                sink.lock().unwrap().extend(resample(&mono, rate));
            },
            |e| eprintln!("microphone: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((ctx, tiny, stream, samples))
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Linear resampling of one callback's worth of mono audio to 16 kHz.
// shortcut: each callback is resampled on its own, so a sub-sample seam sits between them; inaudible to whisper.
fn resample(mono: &[f32], rate: usize) -> Vec<f32> {
    if rate == RATE {
        return mono.to_vec();
    }
    let out_len = mono.len() * RATE / rate;
    (0..out_len)
        .map(|i| {
            let pos = i as f32 * rate as f32 / RATE as f32;
            let (a, frac) = (pos as usize, pos.fract());
            let b = (a + 1).min(mono.len() - 1);
            mono[a] * (1.0 - frac) + mono[b] * frac
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_has_a_correct_header_and_one_sample_pair_of_bytes_each() {
        let bytes = wav(&[0.0, 1.0, -1.0, 2.0]);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 36 + 8);
        assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 8);
        let pcm: Vec<i16> = bytes[44..]
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect();
        assert_eq!(
            pcm,
            [0, 32767, -32767, 32767],
            "out-of-range input is clipped, not wrapped"
        );
    }

    #[test]
    fn deepgram_reply_yields_its_transcript() {
        let ok =
            r#"{"results":{"channels":[{"alternatives":[{"transcript":"john chapter three"}]}]}}"#;
        assert_eq!(
            deepgram_transcript(ok).as_deref(),
            Some("john chapter three")
        );
        assert_eq!(deepgram_transcript("{}"), None);
    }

    #[test]
    fn resampling_changes_length_by_the_rate_ratio_and_keeps_the_shape() {
        let up: Vec<f32> = (0..480).map(|i| i as f32).collect(); // 48 kHz ramp
        let down = resample(&up, 48_000);
        assert_eq!(down.len(), 160);
        assert!(down.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(resample(&[0.5, 0.25], RATE), vec![0.5, 0.25]);
        assert!(resample(&[], 44_100).is_empty());
    }

    #[test]
    fn silence_is_below_the_gate_and_speech_level_is_above() {
        assert!(rms(&[0.0; 100]) < SILENCE);
        assert!(rms(&[0.1, -0.1, 0.1, -0.1]) > SILENCE);
    }

    #[test]
    fn tiny_words_join_with_spaces_except_marked_ones() {
        let w = |text: &str, join| tinyasr::Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        };
        assert_eq!(
            join_words(&[w("John", false), w("3,", false), w("16", false)]),
            "John 3, 16"
        );
        assert_eq!(join_words(&[w("好", false), w("的", true)]), "好的");
        assert_eq!(join_words(&[]), "");
    }
}

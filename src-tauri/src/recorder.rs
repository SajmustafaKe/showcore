//! Records the default microphone to a 16-bit PCM WAV file (mono, or stereo when the device is).

use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

/// A recording stops growing after this long.
const MAX_SECS: u64 = 3 * 60 * 60;
/// A RIFF data chunk size is a u32.
const MAX_DATA_BYTES: u64 = u32::MAX as u64 - 36;

pub struct Recorder {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<Result<u64, String>>>,
}

impl Recorder {
    /// Starts capturing to `path` (parent dir exists). Errors are short human strings.
    pub fn start(path: PathBuf) -> Result<Recorder, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let target = path.clone();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
        // The audio stream is not `Send` on every platform, so it is built and dropped on this thread.
        let thread = std::thread::spawn(move || {
            let (stream, samples, rate, channels, mut out) = match open(&target) {
                Ok(o) => o,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return Err(String::new());
                }
            };
            let _ = ready_tx.send(Ok(()));
            let cap =
                (MAX_SECS * u64::from(rate) * u64::from(channels) * 2).min(MAX_DATA_BYTES) / 2;
            let mut written: u64 = 0;
            let mut failure = None;
            let drain = |out: &mut BufWriter<File>, written: &mut u64| {
                let chunk = std::mem::take(&mut *samples.lock().unwrap());
                let room = (cap - *written) as usize;
                let chunk = &chunk[..chunk.len().min(room)];
                let bytes: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
                *written += chunk.len() as u64;
                out.write_all(&bytes)
                    .map_err(|e| format!("writing the recording: {e}"))
            };
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
                if let Err(e) = drain(&mut out, &mut written) {
                    failure = Some(e);
                    break;
                }
            }
            drop(stream); // stop the callback before the last drain
            let last = drain(&mut out, &mut written);
            if let Some(e) = failure.or(last.err()) {
                return Err(e);
            }
            finish(out, rate, channels, written * 2)?;
            Ok(written / u64::from(channels) / u64::from(rate))
        });
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Recorder {
                path,
                stop,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("the microphone thread stopped unexpectedly".into()),
        }
    }

    /// Stops, finalises the WAV header, returns the path and the duration in whole seconds.
    pub fn stop(mut self) -> Result<(PathBuf, u64), String> {
        let secs = self.join()?;
        Ok((self.path.clone(), secs))
    }

    fn join(&mut self) -> Result<u64, String> {
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(t) => t
                .join()
                .map_err(|_| "the recording thread crashed".to_string())?,
            None => Ok(0),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

type Opened = (
    cpal::Stream,
    Arc<Mutex<Vec<i16>>>,
    u32,
    u16,
    BufWriter<File>,
);

fn open(path: &std::path::Path) -> Result<Opened, String> {
    use cpal::{
        SampleFormat,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    };
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("no microphone found")?;
    let config = device.default_input_config().map_err(|e| e.to_string())?;
    let (rate, in_channels) = (config.sample_rate(), config.channels() as usize);
    // Mono stays mono; anything wider keeps its first two channels.
    let channels = in_channels.min(2);
    let samples = Arc::new(Mutex::new(Vec::<i16>::new()));
    let sink = samples.clone();
    let err = |e| eprintln!("microphone: {e}");
    let cfg = config.into();
    let stream = match config.sample_format() {
        SampleFormat::F32 => device.build_input_stream::<f32, _, _>(
            cfg,
            move |d, _| push(&sink, d, in_channels, channels),
            err,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream::<i16, _, _>(
            cfg,
            move |d, _| push(&sink, d, in_channels, channels),
            err,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream::<u16, _, _>(
            cfg,
            move |d, _| push(&sink, d, in_channels, channels),
            err,
            None,
        ),
        f => return Err(format!("unsupported microphone format {f}")),
    }
    .map_err(|e| e.to_string())?;
    let mut out =
        BufWriter::new(File::create(path).map_err(|e| format!("creating the file: {e}"))?);
    out.write_all(&write_header(rate, channels as u16, 0))
        .map_err(|e| format!("writing the recording: {e}"))?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, samples, rate, channels as u16, out))
}

/// Appends one callback's interleaved input, converted to i16 and cut to `channels` per frame.
fn push<T: cpal::Sample>(sink: &Mutex<Vec<i16>>, data: &[T], in_channels: usize, channels: usize)
where
    i16: cpal::FromSample<T>,
{
    let mut buf = sink.lock().unwrap();
    for frame in data.chunks(in_channels) {
        buf.extend(frame.iter().take(channels).map(|s| s.to_sample::<i16>()));
    }
}

/// Flushes the samples and patches the real sizes into the header.
fn finish(mut out: BufWriter<File>, rate: u32, channels: u16, data_len: u64) -> Result<(), String> {
    let io = |e: std::io::Error| format!("finishing the recording: {e}");
    out.flush().map_err(io)?;
    let file = out.get_mut();
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    file.write_all(&write_header(rate, channels, data_len as u32))
        .map_err(io)?;
    file.sync_all().map_err(io)
}

/// The 44-byte RIFF/WAVE header of 16-bit PCM with `data_len` bytes of samples after it.
fn write_header(sample_rate: u32, channels: u16, data_len: u32) -> [u8; 44] {
    let block = channels * 2;
    let mut h = [0u8; 44];
    h[..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data_len).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    h[22..24].copy_from_slice(&channels.to_le_bytes());
    h[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    h[28..32].copy_from_slice(&(sample_rate * u32::from(block)).to_le_bytes());
    h[32..34].copy_from_slice(&block.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data_len.to_le_bytes());
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32_at(b: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
    }

    #[test]
    fn header_describes_the_format_and_sizes() {
        let h = write_header(44_100, 2, 1000);
        assert_eq!(&h[..4], b"RIFF");
        assert_eq!(u32_at(&h, 4), 1036);
        assert_eq!(&h[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([h[22], h[23]]), 2);
        assert_eq!(u32_at(&h, 24), 44_100);
        assert_eq!(u32_at(&h, 28), 44_100 * 4);
        assert_eq!(u16::from_le_bytes([h[32], h[33]]), 4);
        assert_eq!(&h[36..40], b"data");
        assert_eq!(u32_at(&h, 40), 1000);
    }

    #[test]
    fn finishing_patches_the_sizes_of_a_synthetic_recording() {
        let path = std::env::temp_dir().join(format!("showcore-rec-{}.wav", std::process::id()));
        let mut out = BufWriter::new(File::create(&path).unwrap());
        out.write_all(&write_header(8000, 1, 0)).unwrap();
        let samples: Vec<i16> = (0..8000).map(|i| (i % 100) as i16).collect();
        for s in &samples {
            out.write_all(&s.to_le_bytes()).unwrap();
        }
        finish(out, 8000, 1, samples.len() as u64 * 2).unwrap();
        let b = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(b.len(), 44 + 16_000);
        assert_eq!(u32_at(&b, 4) as usize, b.len() - 8);
        assert_eq!(u32_at(&b, 40), 16_000);
        assert_eq!(i16::from_le_bytes([b[44 + 2 * 99], b[45 + 2 * 99]]), 99);
    }
}

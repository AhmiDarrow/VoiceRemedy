//! Sound out (coach clips, reference notes, the person's own section), sound in (the
//! microphone as pitch readings) and reading the person's audio file. All of it goes through
//! the engine's [`MediaHost`], so tests can supply their own.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::task::{Context, Poll, Wake, Waker};

use remedy_ui::playback::{
    AudioFeed, AudioFormat, Latency, MediaError, MediaHost, MediaSource, Microphone, MicrophoneOptions, MicrophoneState,
    Sample, open_source, resample,
};

use crate::pitch::{Pitch, analysis_factor, decimate, detect_pitch, frequency};

pub const RATE: u32 = 48_000;
/// Imported songs are held and analysed at this rate.
pub const SONG_RATE: u32 = 16_000;
const SPEECH_FAILED: &str = "The coach audio could not play. The full instructions are available on screen.";

pub type Host = Arc<dyn MediaHost>;

include!(concat!(env!("OUT_DIR"), "/clips.rs"));

/// One sound being played. Dropping it stops it.
pub struct Playback {
    feed: AudioFeed,
    frames: u64,
}

impl Playback {
    pub fn start(host: &Host, samples: Vec<f32>) -> Result<Playback, String> {
        let frames = samples.len() as u64;
        let feed = AudioFeed::start(
            host.clone(),
            AudioFormat::new(RATE, 1),
            Latency::Interactive,
            move |out, at| {
                for (i, v) in out.iter_mut().enumerate() {
                    *v = samples.get(at as usize + i).copied().unwrap_or(0.0);
                }
            },
        )
        .map_err(|e| e.to_string())?;
        Ok(Playback { feed, frames })
    }

    /// True once all of it has been heard.
    pub fn finished(&self) -> bool {
        self.feed.played() >= self.frames
    }

    pub fn error(&self) -> Option<String> {
        self.feed.error().map(|e| e.to_string())
    }
}

/// The samples of a 16-bit PCM mono or stereo WAV file, as mono at [`RATE`].
pub fn wav(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut at, mut format) = (12usize, None);
    loop {
        let id = bytes.get(at..at + 4)?;
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let body = bytes.get(at + 8..(at + 8).checked_add(size)?)?;
        if id == b"fmt " {
            let word = |i: usize| Some(u16::from_le_bytes(body.get(i..i + 2)?.try_into().ok()?));
            let rate = u32::from_le_bytes(body.get(4..8)?.try_into().ok()?);
            if word(0)? != 1 || word(14)? != 16 {
                return None;
            }
            format = Some((word(2)?.max(1), rate));
        } else if id == b"data" {
            let (channels, rate) = format?;
            let all: Vec<f32> =
                body.as_chunks().0.iter().map(|&b| f32::from(i16::from_le_bytes(b)) / 32_768.0).collect();
            let mono: Vec<f32> = all
                .chunks_exact(usize::from(channels))
                .map(|f| f.iter().sum::<f32>() / f.len() as f32)
                .collect();
            return Some(resample(&mono, 1, rate, RATE));
        }
        at += 8 + size + (size & 1);
    }
}

/// A spoken coach clip, ready to play.
pub fn clip(key: &str) -> Result<Vec<f32>, String> {
    clip_bytes(key).and_then(wav).ok_or_else(|| SPEECH_FAILED.to_owned())
}

/// A soft reference note: a quick rise, then an exponential fall.
fn note(out: &mut [f32], midi: f64, seconds: f64, peak: f64, attack: f64, triangle: bool) {
    let rate = f64::from(RATE);
    let step = frequency(midi) / rate;
    let fall_end = (seconds - 0.04).max(attack + 0.01);
    for (i, v) in out.iter_mut().enumerate().take((seconds * rate) as usize) {
        let t = i as f64 / rate;
        let level = if t < attack {
            peak * t / attack
        } else {
            peak * (0.001 / peak).powf(((t - attack) / (fall_end - attack)).min(1.0))
        };
        let phase = (i as f64 * step).fract();
        let wave = if triangle {
            1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs()
        } else {
            (phase * std::f64::consts::TAU).sin()
        };
        *v += (wave * level) as f32;
    }
}

/// One reference note of a practice turn (also the chime before singing).
pub fn reference(midi: f64, seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * f64::from(RATE)) as usize];
    note(&mut out, midi, seconds, 0.1, 0.035, true);
    out
}

/// A whole melody, with breathing spaces after the phrase breaks.
pub fn melody(midis: &[i32], beats: Option<&[f64]>, bpm: Option<f64>, breaks: &[usize]) -> Vec<f32> {
    let rate = f64::from(RATE);
    let lengths: Vec<f64> = (0..midis.len())
        .map(|i| beats.and_then(|b| b.get(i)).copied().unwrap_or(1.0) * 60.0 / bpm.unwrap_or(75.0))
        .collect();
    let pause = |i: usize| if breaks.contains(&i) { 1.5 } else { 0.0 };
    let total: f64 = lengths.iter().enumerate().map(|(i, d)| d + pause(i)).sum();
    let mut out = vec![0.0; ((total + 0.1) * rate) as usize];
    let mut at = 0.0;
    for (i, (&midi, &duration)) in midis.iter().zip(&lengths).enumerate() {
        let from = (at * rate) as usize;
        note(&mut out[from..], f64::from(midi), duration - 0.04, 0.18, 0.04, false);
        at += duration + pause(i);
    }
    out
}

/// The microphone, giving a pitch reading about every 90 ms.
pub struct Listener {
    mic: Microphone,
    readings: Receiver<Pitch>,
    /// It has been listening, so a failure now means the device went away.
    heard: std::cell::Cell<bool>,
}

impl Listener {
    pub fn open(host: &Host) -> Listener {
        let (send, readings) = channel();
        let factor = analysis_factor(RATE);
        let window = 2048 * factor;
        let every = RATE as usize * 9 / 100;
        let mut held: Vec<f32> = Vec::new();
        let mut since = 0;
        let mic = Microphone::open(host.clone(), MicrophoneOptions::default(), move |samples| {
            for &s in samples {
                held.push(s);
                since += 1;
                if since >= every && held.len() >= window {
                    since = 0;
                    let frame = decimate(&held[held.len() - window..], factor);
                    let _ = send.send(detect_pitch(&frame, f64::from(RATE) / factor as f64));
                }
            }
            if held.len() > window * 2 {
                held.drain(..held.len() - window);
            }
        });
        Listener { mic, readings, heard: std::cell::Cell::new(false) }
    }

    pub fn is_listening(&self) -> bool {
        let on = self.mic.state() == MicrophoneState::Listening;
        if on {
            self.heard.set(true);
        }
        on
    }

    /// Why it cannot be heard, once the device failed (`lost` once it had been listening), in
    /// the shipped app's words, which the catalogs translate.
    pub fn failure(&self, lost: &str) -> Option<String> {
        if self.mic.state() != MicrophoneState::Failed {
            return None;
        }
        Some(if self.heard.get() {
            lost.to_owned()
        } else {
            match self.mic.error() {
                Some(MediaError::Denied(_)) => "Microphone access was declined. Allow the microphone in your app or browser settings, then try again.",
                Some(MediaError::NotFound(_)) => "No microphone was found. Connect a microphone, then try again.",
                Some(MediaError::Device(_)) => "The microphone is busy or unavailable. Close other recording apps and try again.",
                _ => "We could not start the microphone. Please try again.",
            }
            .to_owned()
        })
    }

    pub fn readings(&self) -> Vec<Pitch> {
        self.readings.try_iter().collect()
    }
}

/// The person's recording, kept only in memory.
pub struct SongAudio {
    pub channels: Vec<Vec<f32>>,
}

impl SongAudio {
    pub fn seconds(&self) -> f64 {
        self.channels.first().map_or(0.0, |c| c.len() as f64 / f64::from(SONG_RATE))
    }

    /// The chosen section of the strongest channel: averaging can cancel a centred voice in
    /// phase-inverted recordings.
    pub fn section(&self, start: f64, length: f64) -> Vec<f32> {
        let cut = |c: &'_ [f32]| {
            let from = ((start * f64::from(SONG_RATE)) as usize).min(c.len());
            let count = (length * f64::from(SONG_RATE)) as usize;
            c[from..from.saturating_add(count).min(c.len())].to_vec()
        };
        self.channels
            .iter()
            .map(|c| cut(c))
            .max_by(|a, b| energy(a).total_cmp(&energy(b)))
            .unwrap_or_default()
    }
}

fn energy(samples: &[f32]) -> f32 {
    samples.iter().step_by(16).map(|v| v * v).sum()
}

struct Unpark(std::thread::Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Reads an audio file with the platform's decoders, keeping its channels apart. Waits on
/// the calling thread, so it belongs on a background one.
pub fn load_song(host: &Host, path: &std::path::Path, cancelled: &dyn Fn() -> bool) -> Result<SongAudio, String> {
    const MAX_BYTES: u64 = 15 * 1024 * 1024;
    const OPEN: &str = "This audio format could not be opened. Try a WAV or MP3 file.";
    const LENGTH: &str = "Choose a song between 1 second and 10 minutes long.";
    if std::fs::metadata(path).map_err(|_| OPEN)?.len() > MAX_BYTES {
        return Err("Choose an audio file smaller than 15 MB.".into());
    }
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let began = std::time::Instant::now();
    let wait = || {
        if cancelled() || began.elapsed().as_secs() >= 30 {
            return Err("Opening this file took too long. Try a smaller WAV or MP3 file.".to_owned());
        }
        std::thread::park_timeout(std::time::Duration::from_millis(5));
        Ok(())
    };
    let source = MediaSource::File(path.to_path_buf());
    let mut decoder = open_source(host.as_ref(), &source).map_err(|_| OPEN)?;
    loop {
        match decoder.poll_ready(&mut cx) {
            Poll::Ready(r) => break r.map_err(|_| OPEN)?,
            Poll::Pending => wait()?,
        }
    }
    let format = decoder.info().audio.ok_or(OPEN)?;
    if !(8_000..=384_000).contains(&format.sample_rate) || !(1..=16).contains(&format.channels) {
        return Err(OPEN.into());
    }
    let count = usize::from(format.channels);
    let most = format.sample_rate as usize * 601;
    let mut raw: Vec<Vec<f32>> = vec![Vec::new(); count];
    loop {
        match decoder.poll_read(&mut cx) {
            Poll::Ready(read) => match read.map_err(|_| OPEN)? {
                Some(Sample::Audio { samples, .. }) => {
                    for frame in samples.chunks_exact(count) {
                        for (channel, &v) in raw.iter_mut().zip(frame) {
                            channel.push(v);
                        }
                    }
                    if raw[0].len() > most {
                        return Err(LENGTH.into());
                    }
                }
                Some(_) => {}
                None => break,
            },
            Poll::Pending => wait()?,
        }
    }
    let audio = SongAudio {
        channels: raw.iter().map(|c| resample(c, 1, format.sample_rate, SONG_RATE)).collect(),
    };
    if !(1.0..=600.0).contains(&audio.seconds()) {
        return Err(LENGTH.into());
    }
    Ok(audio)
}

//! Sound out (coach clips, reference notes, the person's own section), sound in (the
//! microphone as pitch readings) and reading the person's audio file. All of it goes through
//! the engine's [`MediaHost`], so tests can supply their own.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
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

/// The chime before a singing turn: the note about to be sung, octaves up, so the last
/// sound heard before singing agrees with the note in mind instead of pulling the ear to
/// another one (a tone between hearing a note and singing it disturbs the memory of its
/// pitch; a sound with no pitch barely does). With no note to sing, as before a hum, it is a
/// soft tick with no pitch, so it cannot suggest one.
pub fn chime(midi: Option<f64>) -> Vec<f32> {
    let seconds = 0.1;
    let mut out = vec![0.0; (seconds * f64::from(RATE)) as usize];
    match midi {
        Some(midi) => {
            let high = midi + 12.0 * ((79.0 - midi) / 12.0).ceil().max(0.0);
            note(&mut out, high, seconds, 0.1, 0.035, true);
        }
        None => {
            // Noise from a fixed sequence, fading fast.
            let mut state = 0x2545_f491u32;
            let count = out.len() as f32;
            for (i, v) in out.iter_mut().enumerate() {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (state >> 8) as f32 / 8_388_608.0 - 1.0;
                *v = noise * 0.06 * (1.0 - i as f32 / count).powi(4);
            }
        }
    }
    out
}

/// A note with a voice's shape added to `out`: harmonics under the formants of an open "ah",
/// a soft start and a held level. People match a voice-like sound more closely than a plain
/// or fading tone (TEACHING-EVIDENCE.md), so this is what the coach sings to be copied.
fn voiced(out: &mut [f32], midi: f64, seconds: f64, peak: f64) {
    voiced_path(out, midi, |_| midi, seconds, peak);
}

/// The same sound following `pitch` (a note for each moment, in seconds): a slide. Its colour
/// is worked out for `midi`, the middle of the path.
fn voiced_path(out: &mut [f32], midi: f64, pitch: impl Fn(f64) -> f64, seconds: f64, peak: f64) {
    let rate = f64::from(RATE);
    let hz = frequency(midi);
    // About 700, 1100 and 2600 Hz: (centre, width, strength).
    let formants = [(700.0, 130.0, 1.0), (1100.0, 150.0, 0.5), (2600.0, 200.0, 0.18)];
    let shape = |f: f64| 0.06 + formants.iter().map(|(c, w, a)| a / (1.0 + ((f - c) / w).powi(2))).sum::<f64>();
    let parts: Vec<(f64, f64)> = (1u32..)
        .map(f64::from)
        .take_while(|k| k * hz < 5_000.0)
        .map(|k| (k, shape(k * hz) / k))
        .collect();
    let scale = peak / parts.iter().map(|p| p.1).sum::<f64>().max(1e-9);
    // One cycle worked out once and read back, so a long or low note costs no more per sample
    // than a plain tone (this runs between frames, and on phones).
    const CYCLE: usize = 2048;
    let cycle: Vec<f32> = (0..CYCLE)
        .map(|i| {
            let turn = i as f64 / CYCLE as f64 * std::f64::consts::TAU;
            (parts.iter().map(|(k, a)| a * (k * turn).sin()).sum::<f64>() * scale) as f32
        })
        .collect();
    let (rise, fall) = (0.06f64.min(seconds / 4.0), 0.08f64.min(seconds / 4.0));
    let mut turns = 0.0f64;
    for (i, v) in out.iter_mut().enumerate().take((seconds * rate) as usize) {
        let t = i as f64 / rate;
        let level = (t / rise).min(1.0).min(((seconds - t) / fall).max(0.0));
        // A raised cosine at each end, so the note neither clicks nor fades while it is heard.
        let level = (1.0 - (level * std::f64::consts::PI).cos()) / 2.0;
        turns = (turns + frequency(pitch(t)) / rate).fract();
        let place = turns * CYCLE as f64;
        let (at, part) = (place as usize % CYCLE, place.fract() as f32);
        let wave = cycle[at] + (cycle[(at + 1) % CYCLE] - cycle[at]) * part;
        *v += wave * level as f32;
    }
}

/// A slide from one note up (or down) to another and back, as the coach shows a siren.
pub fn slide(from: f64, to: f64, seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * f64::from(RATE)) as usize];
    let path = |t: f64| from + (to - from) * (1.0 - (t / seconds * std::f64::consts::TAU).cos()) / 2.0;
    voiced_path(&mut out, (from + to) / 2.0, path, seconds, 0.16);
    out
}

/// Spoken clips one after another, with a breath between them.
pub fn speech(keys: &[&str]) -> Result<Vec<f32>, String> {
    let mut out = Vec::new();
    for key in keys {
        if !out.is_empty() {
            out.resize(out.len() + (0.35 * f64::from(RATE)) as usize, 0.0);
        }
        out.extend(clip(key)?);
    }
    Ok(out)
}

/// Notes for the person to copy, as one sound: each is (when it starts, how long it lasts,
/// the note). Played as one buffer, they start exactly on their beats.
pub fn phrase(notes: &[(f64, f64, f64)]) -> Vec<f32> {
    let rate = f64::from(RATE);
    let end = notes.iter().map(|n| n.0 + n.1).fold(0.0, f64::max);
    let mut out = vec![0.0; (end * rate) as usize + 1];
    for &(start, seconds, midi) in notes {
        let from = ((start.max(0.0) * rate) as usize).min(out.len());
        voiced(&mut out[from..], midi, seconds, 0.16);
    }
    out
}

/// One note for the person to copy.
pub fn sung(midi: f64, seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * f64::from(RATE)) as usize];
    voiced(&mut out, midi, seconds, 0.16);
    out
}

/// The singing turns of a round, each with the note it was meant to be sounding quietly under
/// it, so the person hears where their voice sat against the tune. `turns` are (start, end)
/// in seconds of `take` and the note (0 for a turn that had no note to copy).
pub fn take_review(take: &[f32], turns: &[(f64, f64, i32)]) -> Vec<f32> {
    let rate = f64::from(RATE);
    let cut = |start: f64, end: f64| {
        let from = ((start * rate) as usize).min(take.len());
        &take[from..((end * rate) as usize).clamp(from, take.len())]
    };
    let loudest = turns.iter().flat_map(|t| cut(t.0, t.1)).fold(0f32, |m, v| m.max(v.abs()));
    let gain = if loudest > 0.0 { (0.5 / loudest).min(8.0) } else { 0.0 };
    let edge = (0.01 * rate) as usize;
    let mut out = Vec::new();
    let mut last_end = None;
    for &(start, end, midi) in turns {
        if last_end.is_some_and(|e: f64| start - e > 0.01) {
            out.resize(out.len() + (0.15 * rate) as usize, 0.0);
        }
        last_end = Some(end);
        let piece = cut(start, end);
        let from = out.len();
        out.extend(piece.iter().enumerate().map(|(i, v)| {
            // A short fade at each cut.
            let fade = (i.min(piece.len() - 1 - i) as f32 / edge as f32).min(1.0);
            v * gain * fade
        }));
        if midi > 0 {
            voiced(&mut out[from..], f64::from(midi), piece.len() as f64 / rate, 0.05);
        }
    }
    out
}

/// A whole melody, with breathing spaces after the phrase breaks.
pub fn melody(midis: &[i32], beats: Option<&[f64]>, bpm: Option<f64>, breaks: &[usize]) -> Vec<f32> {
    let rate = f64::from(RATE);
    let lengths: Vec<f64> = (0..midis.len())
        .map(|i| beats.and_then(|b| b.get(i)).copied().unwrap_or(1.0) * 60.0 / bpm.unwrap_or(60.0))
        .collect();
    let pause = |i: usize| if breaks.contains(&i) && i + 1 < midis.len() { 1.5 } else { 0.0 };
    let total: f64 = lengths.iter().enumerate().map(|(i, d)| d + pause(i)).sum();
    let mut out = vec![0.0; ((total + 0.1) * rate) as usize];
    let mut at = 0.0;
    for (i, (&midi, &duration)) in midis.iter().zip(&lengths).enumerate() {
        let from = (at * rate) as usize;
        voiced(&mut out[from..], f64::from(midi), duration - 0.04, 0.18);
        at += duration + pause(i);
    }
    out
}

/// The microphone, giving a pitch reading every 30 ms. Every third one is `scored`, which
/// keeps scoring at the 90 ms the thresholds were set for; the rest only make the display smooth.
pub struct Listener {
    mic: Microphone,
    readings: Receiver<Pitch>,
    /// What was heard, when the person lets the last round be kept for playing back. In
    /// memory only.
    take: Option<Arc<Mutex<Vec<f32>>>>,
    /// It has been listening, so a failure now means the device went away.
    heard: std::cell::Cell<bool>,
}

impl Listener {
    pub fn open(host: &Host, keep: bool) -> Listener {
        let (send, readings) = channel();
        let factor = analysis_factor(RATE);
        let window = 2048 * factor;
        let every = RATE as usize * 3 / 100;
        let mut held: Vec<f32> = Vec::new();
        let mut since = 0;
        let mut count = 0u32;
        let take = keep.then(|| Arc::new(Mutex::new(Vec::new())));
        let kept = take.clone();
        let mic = Microphone::open(host.clone(), MicrophoneOptions::default(), move |samples| {
            if let Some(kept) = &kept
                && let Ok(mut kept) = kept.lock()
            {
                kept.extend_from_slice(samples);
            }
            for &s in samples {
                held.push(s);
                since += 1;
                if since >= every && held.len() >= window {
                    since = 0;
                    let frame = decimate(&held[held.len() - window..], factor);
                    let scored = count.is_multiple_of(3);
                    count = count.wrapping_add(1);
                    let _ = send.send(Pitch { scored, ..detect_pitch(&frame, f64::from(RATE) / factor as f64) });
                }
            }
            if held.len() > window * 2 {
                held.drain(..held.len() - window);
            }
        });
        Listener { mic, readings, take, heard: std::cell::Cell::new(false) }
    }

    /// How many samples have been kept so far.
    pub fn kept(&self) -> usize {
        self.take.as_ref().and_then(|t| t.lock().ok().map(|t| t.len())).unwrap_or(0)
    }

    /// What was kept, handed over.
    pub fn take(&self) -> Vec<f32> {
        self.take.as_ref().and_then(|t| t.lock().ok().map(|mut t| std::mem::take(&mut *t))).unwrap_or_default()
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

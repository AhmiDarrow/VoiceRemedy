//! A melody estimate from a section of the person's own recording.

use crate::data::Lesson;
use crate::pitch::{detect_pitch, midi_number, round};

pub const MAX_NOTES: usize = 32;
pub const MAX_SECTION_SECONDS: f64 = 12.0;
pub const MAX_SONGS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SongNote {
    pub midi: i32,
    pub start: f64,
    pub duration: f64,
}

#[derive(Debug, Default)]
pub struct Estimate {
    pub notes: Vec<SongNote>,
    pub clarity: f64,
}

pub fn estimate_melody(samples: &[f32], sample_rate: u32) -> Result<Estimate, &'static str> {
    let rate = f64::from(sample_rate);
    if !(8_000.0..=96_000.0).contains(&rate) || samples.len() as f64 / rate > 12.1 {
        return Err("Choose a section of up to 12 seconds.");
    }
    let hop = round(rate * 0.04) as usize;
    let size = 1024;
    let frames: Vec<(Option<i32>, f64)> = (0..)
        .map(|i| i * hop)
        .take_while(|o| o + size <= samples.len())
        .map(|o| {
            let p = detect_pitch(&samples[o..o + size], rate);
            // Only the notes a lesson can hold; one outside them is not turned into another.
            let midi = (p.hz > 0.0 && p.clarity >= 0.9)
                .then(|| round(midi_number(p.hz)) as i32)
                .filter(|m| (36..=83).contains(m));
            (midi, o as f64 / rate)
        })
        .collect();
    // A three-frame majority rejects isolated octave errors without bridging silence.
    let smooth: Vec<(Option<i32>, f64)> = frames
        .iter()
        .enumerate()
        .map(|(i, &(midi, time))| {
            let near = &frames[i.saturating_sub(1)..(i + 2).min(frames.len())];
            (midi.filter(|m| near.iter().filter(|n| n.0 == Some(*m)).count() >= 2), time)
        })
        .collect();
    let mut notes = Vec::new();
    let mut run: Option<SongNote> = None;
    let mut flush = |run: &mut Option<SongNote>| {
        if let Some(n) = run.take().filter(|n| n.duration >= 0.155) {
            notes.push(SongNote { duration: round(n.duration * 100.0) / 100.0, ..n });
        }
    };
    for &(midi, time) in &smooth {
        match (midi, run.as_mut()) {
            (Some(m), Some(n)) if n.midi == m => n.duration = time - n.start + 0.04,
            (Some(m), _) => {
                flush(&mut run);
                run = Some(SongNote { midi: m, start: time, duration: 0.04 });
            }
            (None, _) => flush(&mut run),
        }
    }
    flush(&mut run);
    // One unclear frame in a held note ends the run above; the two halves are one note.
    let mut joined: Vec<SongNote> = Vec::new();
    for note in notes {
        match joined.last_mut() {
            // (One frame apart and no more: a wider gap is a note sung again.)
            Some(last) if last.midi == note.midi && note.start - (last.start + last.duration) <= 0.045 => {
                last.duration = round((note.start + note.duration - last.start) * 100.0) / 100.0;
            }
            _ => joined.push(note),
        }
    }
    let notes = joined;
    let heard = smooth.iter().filter(|f| f.0.is_some()).count();
    let clarity = if frames.is_empty() { 0.0 } else { heard as f64 / frames.len() as f64 };
    Ok(Estimate { notes, clarity })
}

/// The lowest and highest base that keep every note of the melody singable.
pub fn starting_bounds(intervals: &[i32]) -> (i32, i32) {
    let low = intervals.iter().copied().min().unwrap_or(0);
    let high = intervals.iter().copied().max().unwrap_or(0);
    ((36 - low).max(36), (83 - high).min(83))
}

pub fn stamp(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn imported_lesson(
    id: String,
    title: &str,
    notes: &[SongNote],
    words: &str,
    section_start: f64,
) -> Result<Lesson, &'static str> {
    const REVIEW: &str = "Review between 1 and 32 notes, with valid pitches and lengths.";
    let valid = |n: &SongNote| {
        (36..=83).contains(&n.midi) && n.start >= 0.0 && n.start.is_finite() && (0.16..=12.0).contains(&n.duration)
    };
    if !(0.0..=600.0).contains(&section_start) || notes.is_empty() || notes.len() > MAX_NOTES || !notes.iter().all(valid) {
        return Err(REVIEW);
    }
    let lyrics: Vec<String> = words.split_whitespace().map(str::to_owned).collect();
    if !lyrics.is_empty() && lyrics.len() != notes.len() {
        return Err("Use one word or syllable for each note, or leave the words blank to hum.");
    }
    let first = notes[0].midi;
    let intervals: Vec<i32> = notes.iter().map(|n| n.midi - first).collect();
    let span = intervals.iter().max().unwrap_or(&0) - intervals.iter().min().unwrap_or(&0);
    if span > 24 {
        return Err("This estimate spans more than two octaves. Check the notes or choose a shorter, clearer section.");
    }
    let (min, max) = starting_bounds(&intervals);
    if min > max {
        return Err(REVIEW);
    }
    let title: String = title.trim().chars().take(100).collect();
    let phrase_breaks = notes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[1].start - w[0].start - w[0].duration > 0.25)
        .map(|(i, _)| i)
        .collect();
    Ok(Lesson {
        id,
        title: if title.is_empty() { "My song".into() } else { title },
        label: format!("Your song · {}", stamp(section_start)),
        minutes: "Short section".into(),
        tag: "YOUR SONG".into(),
        chapter: 2,
        description: "Learn this section of your song, one note at a time.".into(),
        syllable: "mm".into(),
        beats: Some(notes.iter().map(|n| (n.duration / 0.7).max(0.6)).collect()),
        bpm: Some(60.0),
        lyrics: (!lyrics.is_empty()).then_some(lyrics),
        phrase_breaks: Some(phrase_breaks),
        tip: "The melody is an estimate you reviewed. Practice timing is slowed and short notes are lengthened. Keep every note comfortable.".into(),
        why: "Learn your own song in manageable sections.".into(),
        listen_for: "The musical shape of the phrase, with an easy sound.".into(),
        coach_key: Some("imported".into()),
        suggested_base: Some(first.clamp(min, max)),
        intervals,
        ..Lesson::default()
    })
}

/// A saved song is taken back only when every field is still within bounds.
pub fn valid_saved(l: &Lesson) -> bool {
    let n = l.intervals.len();
    l.id.starts_with("import-")
        && l.imported()
        && (1..=MAX_NOTES).contains(&n)
        && l.intervals[0] == 0
        && l.intervals.iter().all(|v| (-48..=48).contains(v))
        && {
            let (min, max) = starting_bounds(&l.intervals);
            min <= max
        }
        && l.beats.as_ref().is_some_and(|b| b.len() == n && b.iter().all(|v| (0.6..=18.0).contains(v)))
        && l.bpm == Some(60.0)
        && l.suggested_base.is_some_and(|b| (36..=83).contains(&b))
        && l.lyrics.as_ref().is_none_or(|w| w.len() == n)
        && l.phrase_breaks.as_ref().is_some_and(|b| b.iter().all(|v| *v < n))
}

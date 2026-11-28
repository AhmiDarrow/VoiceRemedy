//! The practice plan, scoring and what the coach says next.

use serde::{Deserialize, Serialize};

use crate::data::{self, Lesson};
use crate::pitch::round;
use crate::song::starting_bounds;

pub const MIN_SAMPLES: usize = 20;
pub const CLOSE_CENTS: f64 = 35.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Echo,
    Phrase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Prepare,
    Listen,
    Settle,
    Sing,
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub kind: Kind,
    pub start: f64,
    pub end: f64,
    pub step: usize,
    pub midi: i32,
}

pub fn make_plan(lesson: &Lesson, base: i32, mode: Mode, gentle: bool, cue_seconds: Option<f64>) -> Vec<Phase> {
    let intervals = &lesson.intervals;
    let breaks = |step: usize| lesson.phrase_breaks.as_ref().is_some_and(|b| b.contains(&step));
    let mut plan = Vec::new();
    let mut time = 0.0;
    let mut add = |kind, duration: f64, step: usize| {
        let midi = base + intervals.get(step).copied().unwrap_or(0);
        plan.push(Phase { kind, start: time, end: time + duration, step, midi });
        time += duration;
    };
    let rounds = match intervals.len() {
        1 => 5,
        n if n <= 5 => 2,
        _ => 1,
    };
    add(Kind::Prepare, 2.0, 0);
    for _ in 0..rounds {
        if mode == Mode::Echo {
            for step in 0..intervals.len() {
                add(Kind::Listen, 0.9, step);
                add(Kind::Settle, cue_seconds.unwrap_or(0.65), step);
                add(Kind::Sing, if gentle { 2.0 } else { 3.0 }, step);
                add(Kind::Rest, if gentle { 1.4 } else { 1.0 }, step);
            }
        } else {
            let beat = 60.0 / lesson.bpm.unwrap_or(if gentle { 50.0 } else { 60.0 });
            let duration =
                |step: usize| lesson.beats.as_ref().and_then(|b| b.get(step)).copied().unwrap_or(1.0) * beat;
            for step in 0..intervals.len() {
                add(Kind::Listen, duration(step), step);
                if breaks(step) {
                    add(Kind::Rest, 1.5, step);
                }
            }
            add(Kind::Settle, cue_seconds.unwrap_or(1.2), 0);
            for step in 0..intervals.len() {
                add(Kind::Sing, duration(step), step);
                if breaks(step) {
                    add(Kind::Rest, if gentle { 2.5 } else { 1.5 }, step);
                }
            }
            add(Kind::Rest, 2.5, intervals.len().saturating_sub(1));
        }
    }
    plan
}

pub fn phase_at(plan: &[Phase], seconds: f64) -> Option<(usize, Phase)> {
    plan.iter().copied().enumerate().find(|(_, p)| seconds >= p.start && seconds < p.end)
}

pub fn can_measure(phase: Option<Phase>, seconds: f64) -> bool {
    phase.is_some_and(|p| p.kind == Kind::Sing && seconds >= p.start + 0.25)
}

pub fn participation(plan: &[Phase], samples: usize) -> f64 {
    let available: f64 =
        plan.iter().filter(|p| p.kind == Kind::Sing).map(|p| (p.end - p.start - 0.25).max(0.0)).sum();
    if available > 0.0 { (samples as f64 * 0.09 / available).min(1.0) } else { 0.0 }
}

pub fn median(values: &[f64]) -> f64 {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    let m = s.len() / 2;
    match s.len() {
        0 => 0.0,
        n if n % 2 == 1 => s[m],
        _ => (s[m - 1] + s[m]) / 2.0,
    }
}

pub fn comfortable_note(midis: &[f64]) -> Option<i32> {
    if midis.len() < MIN_SAMPLES {
        return None;
    }
    let mut s = midis.to_vec();
    s.sort_by(f64::total_cmp);
    if s[s.len() * 3 / 4] - s[s.len() / 4] > 1.5 {
        return None;
    }
    let note = round(median(midis)) as i32;
    (36..=83).contains(&note).then_some(note)
}

/// One measured moment of singing.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub cents: f64,
    pub midi: f64,
    pub step: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteReview {
    pub step: usize,
    pub midi: i32,
    pub samples: usize,
    pub accuracy: Option<f64>,
    pub offset: Option<f64>,
}

fn close_percent(cents: &[f64]) -> f64 {
    round(100.0 * cents.iter().filter(|c| c.abs() <= CLOSE_CENTS).count() as f64 / cents.len() as f64)
}

pub fn review_notes(intervals: &[i32], base: i32, values: &[Sample]) -> Vec<NoteReview> {
    intervals
        .iter()
        .enumerate()
        .map(|(step, &interval)| {
            let cents: Vec<f64> = values.iter().filter(|v| v.step == step).map(|v| v.cents).collect();
            let enough = cents.len() >= 4;
            NoteReview {
                step,
                midi: base + interval,
                samples: cents.len(),
                accuracy: enough.then(|| close_percent(&cents)),
                offset: enough.then(|| round(median(&cents))),
            }
        })
        .collect()
}

/// A finished round, stored with the same field names the previous releases saved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SingingResult {
    // Kept for rounds carried over from the earlier app, which dated them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub exercise: String,
    pub seconds: f64,
    pub samples: usize,
    pub accuracy: Option<f64>,
    pub offset: Option<f64>,
    pub steadiness: Option<f64>,
    pub low: Option<f64>,
    pub high: Option<f64>,
    #[serde(default)]
    pub base: i32,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub gentle: bool,
    #[serde(default)]
    pub notes: Vec<NoteReview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<f64>,
    #[serde(default)]
    pub voiced_seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participation: Option<f64>,
}

/// Scores a round of `lesson` sung from `base`.
pub fn summarize_round(
    lesson: &Lesson,
    base: i32,
    mode: Mode,
    gentle: bool,
    plan: &[Phase],
    seconds: f64,
    values: &[Sample],
) -> SingingResult {
    let notes = review_notes(&lesson.intervals, base, values);
    let measured = notes.iter().filter(|n| n.samples >= 4).count();
    let mut r = SingingResult {
        exercise: lesson.id.clone(),
        seconds: round(seconds),
        samples: values.len(),
        base,
        mode,
        gentle,
        coverage: Some(measured as f64 / notes.len().max(1) as f64),
        voiced_seconds: round(values.len() as f64 * 0.09 * 10.0) / 10.0,
        participation: Some(participation(plan, values.len())),
        notes,
        ..SingingResult::default()
    };
    if !values.is_empty() {
        let cents: Vec<f64> = values.iter().map(|v| v.cents).collect();
        let mean = cents.iter().sum::<f64>() / cents.len() as f64;
        let spread = cents.iter().map(|c| (c - mean).powi(2)).sum::<f64>() / cents.len() as f64;
        r.accuracy = Some(close_percent(&cents));
        r.offset = Some(round(median(&cents)));
        r.steadiness = Some(round(spread.sqrt()));
        r.low = values.iter().map(|v| v.midi).reduce(f64::min);
        r.high = values.iter().map(|v| v.midi).reduce(f64::max);
    }
    r
}

/// What the coach concludes: the key of the spoken clip and of the `assess.*` text.
pub fn assessment(r: &SingingResult) -> &'static str {
    let offset = r.offset.unwrap_or(0.0);
    if r.samples < MIN_SAMPLES {
        "no-signal"
    } else if r.coverage.is_some_and(|c| c < 0.6) || r.participation.is_some_and(|p| p < 0.45) {
        "coverage"
    } else if offset.abs() > 700.0 {
        "octave"
    } else if r.accuracy.unwrap_or(0.0) >= 75.0 {
        "great"
    } else if offset < -35.0 {
        "low"
    } else if offset > 35.0 {
        "high"
    } else {
        "steady"
    }
}

/// The base an octave away that the singing agrees with. Several measured notes must agree;
/// a single harmonic jump is not enough.
pub fn octave_adjustment(r: &SingingResult, intervals: &[i32]) -> Option<i32> {
    if r.samples < MIN_SAMPLES || r.coverage.unwrap_or(0.0) < 0.6 || r.participation.unwrap_or(0.0) < 0.45 {
        return None;
    }
    let notes: Vec<(f64, usize)> = r
        .notes
        .iter()
        .filter(|n| n.samples >= 4)
        .filter_map(|n| n.offset.map(|o| (o, n.samples)))
        .collect();
    let total: usize = notes.iter().map(|n| n.1).sum();
    if total == 0 {
        return None;
    }
    let (min, max) = starting_bounds(intervals);
    [-12i32, 12].into_iter().find_map(|shift| {
        let aligned: usize =
            notes.iter().filter(|n| (n.0 - f64::from(shift) * 100.0).abs() <= 100.0).map(|n| n.1).sum();
        let base = r.base + shift;
        (aligned as f64 / total as f64 >= 0.8 && base >= min && base <= max).then_some(base)
    })
}

/// The start for a hummed note: the base, the melody's first note, and whether it is exact.
pub fn place_starting_note(heard: i32, intervals: &[i32]) -> (i32, i32, bool) {
    let (min, max) = starting_bounds(intervals);
    let first = intervals.first().copied().unwrap_or(0);
    let desired = heard - first;
    let base = desired.clamp(min, max.max(min));
    (base, base + first, base == desired)
}

pub fn ready_for_next(id: &str, results: &[SingingResult]) -> bool {
    let whole = id == "song" || data::lesson(id).is_some_and(|l| l.whole_song);
    results
        .iter()
        .filter(|r| r.exercise == id)
        .take(3)
        .filter(|r| {
            r.samples >= MIN_SAMPLES
                && r.accuracy.unwrap_or(0.0) >= 75.0
                && r.coverage.unwrap_or(0.0) >= 0.8
                && r.participation.unwrap_or(0.0) >= 0.45
                && (!whole || r.mode == Mode::Phrase)
        })
        .count()
        >= 2
}

pub fn recommended_lesson(results: &[SingingResult]) -> &'static Lesson {
    data::lessons()
        .iter()
        .find(|l| l.id != "cool" && !ready_for_next(&l.id, results))
        .or_else(|| data::lesson("song"))
        .unwrap_or(&data::lessons()[0])
}

/// The line of a song that needs the most help, rather than repeating a long verse.
pub fn song_line_to_review(song_id: &str, notes: &[NoteReview]) -> Option<&'static Lesson> {
    let mut offset = 0;
    let mut best: Option<(&'static Lesson, f64)> = None;
    for line in data::lessons().iter().filter(|l| l.song_id.as_deref() == Some(song_id) && !l.whole_song) {
        let end = offset + line.intervals.len();
        let score = notes
            .iter()
            .filter(|n| n.step >= offset && n.step < end)
            .map(|n| n.accuracy.unwrap_or(0.0))
            .sum::<f64>()
            / line.intervals.len() as f64;
        if best.is_none_or(|b| score < b.1) {
            best = Some((line, score));
        }
        offset = end;
    }
    best.map(|b| b.0)
}

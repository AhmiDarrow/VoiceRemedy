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

/// The timed turns of one round. `recall` is a round from memory: only the first note is
/// played, then the whole tune is sung in one go.
pub fn make_plan(
    lesson: &Lesson,
    base: i32,
    mode: Mode,
    gentle: bool,
    cue_seconds: Option<f64>,
    recall: bool,
) -> Vec<Phase> {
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
        _ if recall => 1,
        1 => 5,
        n if n <= 5 => 2,
        _ => 1,
    };
    add(Kind::Prepare, 2.0, 0);
    for _ in 0..rounds {
        if mode == Mode::Echo && !recall {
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
            if recall {
                add(Kind::Listen, 1.2, 0);
            }
            let played = if recall { 0 } else { intervals.len() };
            for step in 0..played {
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
    /// Seconds since this note's turn began.
    pub at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct NoteReview {
    pub step: usize,
    pub midi: i32,
    pub samples: usize,
    pub accuracy: Option<f64>,
    pub offset: Option<f64>,
    /// The typical offset in the first and in the last third of the note, in cents: how the
    /// note was found and how it was held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<f64>,
}

fn close_percent(cents: &[f64]) -> f64 {
    round(100.0 * cents.iter().filter(|c| c.abs() <= CLOSE_CENTS).count() as f64 / cents.len() as f64)
}

pub fn review_notes(intervals: &[i32], base: i32, values: &[Sample]) -> Vec<NoteReview> {
    intervals
        .iter()
        .enumerate()
        .map(|(step, &interval)| {
            let mut heard: Vec<&Sample> = values.iter().filter(|v| v.step == step).collect();
            heard.sort_by(|a, b| a.at.total_cmp(&b.at));
            let cents: Vec<f64> = heard.iter().map(|v| v.cents).collect();
            let enough = cents.len() >= 4;
            let third = cents.len() / 3;
            let ends = cents.len() >= 6;
            NoteReview {
                step,
                midi: base + interval,
                samples: cents.len(),
                accuracy: enough.then(|| close_percent(&cents)),
                offset: enough.then(|| round(median(&cents))),
                first: ends.then(|| round(median(&cents[..third]))),
                last: ends.then(|| round(median(&cents[cents.len() - third..]))),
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
    /// Sung from memory: only the first note was played.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recall: bool,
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
    } else if !r.exercise.contains(DRILL) && trouble_note(r).is_some() {
        // Before "great": a teacher does not wave a plainly wrong note through because the
        // rest was close. Not inside a drill, which is already the two notes on their own.
        "note"
    } else if r.accuracy.unwrap_or(0.0) >= 75.0 {
        "great"
    } else if key_shift(r).is_some() {
        "key"
    } else if narrow_leaps(r) {
        "leaps"
    } else if let Some(held) = how_notes_were_held(r) {
        held
    } else if offset < -35.0 {
        "low"
    } else if offset > 35.0 {
        "high"
    } else {
        "steady"
    }
}

/// The measured notes: (target, typical offset in cents, frames heard).
fn measured(r: &SingingResult) -> Vec<(i32, f64, usize)> {
    r.notes.iter().filter_map(|n| n.offset.map(|o| (n.midi, o, n.samples))).collect()
}

fn distinct_pitches(notes: &[(i32, f64, usize)]) -> Vec<i32> {
    let mut pitches: Vec<i32> = notes.iter().map(|n| n.0).collect();
    pitches.sort_unstable();
    pitches.dedup();
    pitches
}

/// The semitones by which the whole tune was sung away from the reference with its shape
/// kept: the right tune in another key. A tune needs three different notes to have a shape,
/// and within a semitone and a half the plain "a little low" is the better advice.
pub fn key_shift(r: &SingingResult) -> Option<i32> {
    let notes = measured(r);
    let offset = r.offset?;
    if distinct_pitches(&notes).len() < 3 || !(150.0..=700.0).contains(&offset.abs()) {
        return None;
    }
    let shift = round(offset / 100.0);
    let total: usize = notes.iter().map(|n| n.2).sum();
    let near: usize = notes.iter().filter(|n| (n.1 - shift * 100.0).abs() <= 50.0).map(|n| n.2).sum();
    (near as f64 >= 0.8 * total as f64).then_some(shift as i32)
}

/// The one note that went plainly wrong in a round whose other notes were close: heard for
/// at least six frames (half a second), mostly off, and typically more than 50 cents away.
/// A quick note with a frame or two astray is not that.
pub fn trouble_note(r: &SingingResult) -> Option<usize> {
    let scored: Vec<(&NoteReview, f64)> = r.notes.iter().filter_map(|n| n.accuracy.map(|a| (n, a))).collect();
    if scored.len() < 3 || scored.iter().all(|s| s.0.midi == scored[0].0.midi) {
        return None;
    }
    let (worst, accuracy) = scored.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1))?;
    let others = (scored.iter().map(|s| s.1).sum::<f64>() - accuracy) / (scored.len() - 1) as f64;
    let plain = accuracy < 50.0 && worst.samples >= 6 && worst.offset.is_some_and(|o| o.abs() > 50.0);
    (plain && others >= 75.0).then_some(worst.step)
}

/// The voice moved the right way but not far enough: the tune's upper notes were sung flat
/// and its lower notes sharp, so every interval came out smaller. Inaccurate singers often
/// compress a tune like this (TEACHING-EVIDENCE.md, item 6).
pub fn narrow_leaps(r: &SingingResult) -> bool {
    let notes = measured(r);
    let pitches = distinct_pitches(&notes);
    let (Some(&low), Some(&high)) = (pitches.first(), pitches.last()) else { return false };
    if pitches.len() < 3 || high - low < 4 {
        return false;
    }
    let weight: f64 = notes.iter().map(|n| n.2 as f64).sum();
    let x = notes.iter().map(|n| f64::from(n.0) * n.2 as f64).sum::<f64>() / weight;
    let y = notes.iter().map(|n| n.1 * n.2 as f64).sum::<f64>() / weight;
    let spread: f64 = notes.iter().map(|n| n.2 as f64 * (f64::from(n.0) - x).powi(2)).sum();
    let together: f64 = notes.iter().map(|n| n.2 as f64 * (f64::from(n.0) - x) * (n.1 - y)).sum();
    // Cents lost for each semitone climbed.
    let slope = together / spread;
    // Both halves of the tune must lean inward; flat top notes alone are just "low" up there.
    let middle = f64::from(low + high) / 2.0;
    let lean = |upper: bool| {
        let part: Vec<&(i32, f64, usize)> = notes.iter().filter(|n| (f64::from(n.0) > middle) == upper).collect();
        part.iter().map(|n| n.1 * n.2 as f64).sum::<f64>() / part.iter().map(|n| n.2 as f64).sum::<f64>().max(1.0)
    };
    slope <= -20.0 && slope * f64::from(high - low) <= -70.0 && lean(true) <= -20.0 && lean(false) >= 20.0
}

/// How the notes were held, when at least half of the tune's notes agree: "settle" (found
/// only after a moment of searching) or "sink" (started in place, then fell). Only for rounds
/// sung one note at a time: there each note has seconds of its own, while in a connected
/// phrase a singer a little behind the beat would look like someone searching for every note.
fn how_notes_were_held(r: &SingingResult) -> Option<&'static str> {
    if r.mode != Mode::Echo || r.recall {
        return None;
    }
    let ends: Vec<(f64, f64)> = r.notes.iter().filter_map(|n| n.first.zip(n.last)).collect();
    let half = |n: usize| n > 0 && n * 2 >= r.notes.len();
    let late = ends.iter().filter(|e| e.0.abs() > CLOSE_CENTS && e.1.abs() <= CLOSE_CENTS).count();
    let sunk = ends.iter().filter(|e| e.0.abs() <= CLOSE_CENTS && e.1 < -CLOSE_CENTS).count();
    if half(late) {
        Some("settle")
    } else if half(sunk) {
        Some("sink")
    } else {
        None
    }
}

/// What marks a drill's id (after its tune's id, before the note it starts on).
const DRILL: &str = "~drill";

/// Note `step` of `lesson` with the nearest note of another pitch (the one before it when
/// that differs, else the one after, else the nearest), in the tune's order, sung there and
/// back as a short lesson of their own. None when the tune has only one pitch.
pub fn drill_for(lesson: &Lesson, step: usize) -> Option<Lesson> {
    let notes = &lesson.intervals;
    let own = *notes.get(step)?;
    let differs = |i: &usize| notes[*i] != own;
    let before = (0..step).rev().find(differs);
    let after = (step + 1..notes.len()).find(differs);
    let partner = match (before, after) {
        (Some(b), _) if b + 1 == step => b,
        (_, Some(a)) if a == step + 1 => a,
        (Some(b), Some(a)) => if step - b <= a - step { b } else { a },
        (b, a) => b.or(a)?,
    };
    let (from, to) = (step.min(partner), step.max(partner));
    let (a, b) = (notes[from], notes[to]);
    // A drill has no words of its own: it is sung on a plain syllable.
    let syllable = if lesson.lyrics.is_some() || lesson.syllable == "vowels" { "doo".into() } else { lesson.syllable.clone() };
    Some(Lesson {
        id: format!("{}{DRILL}{from}", lesson.id),
        drill_of: Some(lesson.id.clone()),
        coach_key: Some("drill".into()),
        syllable,
        intervals: vec![a, b, a, b],
        song_id: None,
        whole_song: false,
        suggested_base: None,
        beats: None,
        lyrics: None,
        bpm: None,
        phrase_breaks: None,
        ..lesson.clone()
    })
}

/// Where the widest jump of a tune starts.
pub fn widest_leap(intervals: &[i32]) -> usize {
    (0..intervals.len().saturating_sub(1)).max_by_key(|&i| (intervals[i + 1] - intervals[i]).abs()).unwrap_or(0)
}

/// The lowest and highest notes sung close in the latest twelve rounds, once three different
/// ones are known. Only the latest, so a voice that has since moved an octave is not placed
/// between its old register and its new one.
pub fn sung_range(results: &[SingingResult]) -> Option<(i32, i32)> {
    let mut notes: Vec<i32> = results
        .iter()
        .filter(|r| r.samples >= MIN_SAMPLES)
        .take(12)
        .flat_map(|r| &r.notes)
        .filter(|n| n.accuracy.is_some_and(|a| a >= 75.0))
        .map(|n| n.midi)
        .collect();
    notes.sort_unstable();
    notes.dedup();
    (notes.len() >= 3).then(|| (notes[0], notes[notes.len() - 1]))
}

/// The starting note that puts a tune in the middle of the notes the person sings well.
pub fn fit_to_range(intervals: &[i32], range: (i32, i32)) -> i32 {
    let (min, max) = starting_bounds(intervals);
    let low = intervals.iter().min().copied().unwrap_or(0);
    let high = intervals.iter().max().copied().unwrap_or(0);
    let base = round(f64::from(range.0 + range.1) / 2.0 - f64::from(low + high) / 2.0) as i32;
    base.clamp(min, max.max(min))
}

/// `YYYY-MM-DDTHH:MM:SS.000Z` for seconds since 1970, as the earlier releases dated rounds.
pub fn iso_date(seconds: i64) -> String {
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days to a calendar date (Howard Hinnant's civil_from_days).
    let z = days + 719_468;
    let (era, day_of_era) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// The day a round was sung, when it is dated.
fn day(r: &SingingResult) -> Option<&str> {
    r.date.as_deref().map(|d| d.get(..10).unwrap_or(d))
}

/// The tune to sing from memory before anything new: a short tune (not a whole song, not a
/// one-pitch pattern) already sung well as a connected phrase before today, the one left
/// alone the longest. Nothing once a round has been sung today.
// shortcut: days are UTC days, so "today" turns over at UTC midnight; use the local date if
// the engine ever gives one.
pub fn review_due(results: &[SingingResult], today: &str) -> Option<&'static Lesson> {
    if results.iter().any(|r| day(r) == Some(today.get(..10).unwrap_or(today))) {
        return None;
    }
    let mut due: Option<(&'static Lesson, usize)> = None;
    for lesson in data::lessons().iter().filter(|l| l.is_tune() && !l.whole_song) {
        let Some(latest) = results.iter().position(|r| r.exercise == lesson.id) else { continue };
        let sung_well = results.iter().any(|r| {
            r.exercise == lesson.id
                && r.mode == Mode::Phrase
                && r.samples >= MIN_SAMPLES
                && r.accuracy.unwrap_or(0.0) >= 75.0
        });
        if sung_well && due.is_none_or(|d| latest > d.1) {
            due = Some((lesson, latest));
        }
    }
    due.map(|d| d.0)
}

/// What the history says about the voice so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub rounds: usize,
    pub days: usize,
    pub range: Option<(i32, i32)>,
    /// The share of close singing in the first five rounds and in the latest five.
    pub growth: Option<(f64, f64)>,
    /// How close notes were after a small step (or a repeat) and after a leap.
    pub steps: Option<f64>,
    pub leaps: Option<f64>,
    /// Tunes sung well from memory.
    pub remembered: usize,
}

pub fn progress(results: &[SingingResult]) -> Progress {
    let rounds: Vec<&SingingResult> = results.iter().filter(|r| r.samples >= MIN_SAMPLES).collect();
    let mut days: Vec<&str> = rounds.iter().filter_map(|r| day(r)).collect();
    days.sort_unstable();
    days.dedup();
    let share = |rounds: &[&SingingResult]| {
        rounds.iter().map(|r| r.accuracy.unwrap_or(0.0)).sum::<f64>() / rounds.len().max(1) as f64
    };
    // Newest first, as the history is kept.
    let growth = (rounds.len() >= 10).then(|| (share(&rounds[rounds.len() - 5..]), share(&rounds[..5])));
    let (mut steps, mut leaps) = (Vec::new(), Vec::new());
    for r in &rounds {
        for pair in r.notes.windows(2) {
            if let Some(accuracy) = pair[1].accuracy {
                let kind = if (pair[1].midi - pair[0].midi).abs() <= 2 { &mut steps } else { &mut leaps };
                kind.push(accuracy);
            }
        }
    }
    let typical = |v: &[f64]| (v.len() >= 10).then(|| v.iter().sum::<f64>() / v.len() as f64);
    let mut remembered: Vec<&str> = rounds
        .iter()
        .filter(|r| r.recall && r.accuracy.unwrap_or(0.0) >= 75.0)
        .map(|r| r.exercise.as_str())
        .collect();
    remembered.sort_unstable();
    remembered.dedup();
    Progress {
        rounds: rounds.len(),
        days: days.len(),
        range: sung_range(results),
        growth,
        steps: typical(&steps),
        leaps: typical(&leaps),
        remembered: remembered.len(),
    }
}

/// The share of close singing in the first round of this exercise, once it has been sung at
/// least three times.
pub fn first_try(results: &[SingingResult], exercise: &str) -> Option<f64> {
    let mine: Vec<&SingingResult> = results.iter().filter(|r| r.exercise == exercise).collect();
    if mine.len() < 3 { None } else { mine[mine.len() - 1].accuracy }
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

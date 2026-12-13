//! The practice plan, scoring and what the coach says next.

use serde::{Deserialize, Serialize};

use crate::data::{self, Lesson};
use crate::pitch::round;
use crate::song::starting_bounds;

pub const MIN_SAMPLES: usize = 20;
/// The start of every sung note that is not measured, in seconds: the voice is still arriving.
pub const ONSET: f64 = 0.2;
/// How many readings make a note measured. The shortest notes in the songs last 0.6 s, which
/// leaves four after the onset; three lets one be lost to a consonant or a breath.
pub const MEASURED: usize = 3;
/// How long the coach's own slide lasts when she shows one.
pub const GLIDE_SECONDS: f64 = 3.0;
/// How near the note counts as on it, to begin with.
pub const CLOSE_CENTS: f64 = 35.0;
/// The bands a learner moves through as rounds land: a beginner's, a singer's, a careful
/// singer's. (A trained ear hears about 10 cents; a consumer microphone and a moving voice
/// do not support asking for less than this.)
pub const TOLERANCES: [f64; 3] = [35.0, 25.0, 18.0];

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
    // A hum has no note to copy: one easy turn. A slide is shown once, then tried, twice.
    if lesson.kind == "hum" {
        add(Kind::Prepare, 1.0, 0);
        // The beat before a turn, which is what the chime follows.
        add(Kind::Settle, 0.6, 0);
        add(Kind::Sing, 5.0, 0);
        add(Kind::Rest, 1.0, 0);
        return plan;
    }
    if lesson.kind == "glide" {
        add(Kind::Prepare, 1.5, 0);
        add(Kind::Listen, GLIDE_SECONDS, 0);
        for _ in 0..2 {
            add(Kind::Settle, 1.0, 0);
            add(Kind::Sing, 5.0, 0);
            add(Kind::Rest, 1.5, 0);
        }
        return plan;
    }
    // "hold" is the same note as "match", held longer and so fewer times.
    let held = lesson.id == "hold";
    let rounds = match intervals.len() {
        _ if recall || mode == Mode::Phrase => 1,
        1 if held => 3,
        1 => 5,
        n if n <= 5 => 2,
        _ => 1,
    };
    add(Kind::Prepare, 2.0, 0);
    for _ in 0..rounds {
        if mode == Mode::Echo && !recall {
            for step in 0..intervals.len() {
                add(Kind::Listen, 0.9, step);
                // A second of quiet to hear the note inwardly before singing it.
                add(Kind::Settle, cue_seconds.unwrap_or(1.0), step);
                add(Kind::Sing, if gentle { 2.0 } else { 3.0 } * if held { 1.5 } else { 1.0 }, step);
                add(Kind::Rest, if gentle { 1.4 } else { 1.0 }, step);
            }
        } else {
            // The tune's own tempo (the same one "Hear the melody" plays it at). "hold" is held.
            let beat = 60.0 / lesson.bpm.unwrap_or(60.0) * if held { 3.0 } else { 1.0 };
            let duration =
                |step: usize| lesson.beats.as_ref().and_then(|b| b.get(step)).copied().unwrap_or(1.0) * beat;
            if recall {
                add(Kind::Listen, 1.2, 0);
            }
            let played = if recall { 0 } else { intervals.len() };
            let last = intervals.len().saturating_sub(1);
            for step in 0..played {
                add(Kind::Listen, duration(step), step);
                if breaks(step) && step < last {
                    add(Kind::Rest, 1.5, step);
                }
            }
            add(Kind::Settle, cue_seconds.unwrap_or(1.2), 0);
            for step in 0..intervals.len() {
                add(Kind::Sing, duration(step), step);
                if breaks(step) && step < last {
                    add(Kind::Rest, if gentle { 2.5 } else { 1.5 }, step);
                }
            }
            add(Kind::Rest, 2.5, intervals.len().saturating_sub(1));
        }
    }
    plan
}

/// Enough was heard to say something about the round: twenty readings, or, in a round too
/// short to give twenty (a few quick notes sung once), most of what there was to hear.
pub fn heard_enough(r: &SingingResult) -> bool {
    r.samples >= MIN_SAMPLES || (r.samples >= 6 && r.participation.is_some_and(|p| p >= 0.6))
}

/// The readings of one sung note, as the ones that count toward the score, each given as the
/// centre of the voice around it. `heard` is (seconds into the turn, pitch, whether it
/// counts); `before` is the note sung just before in the same breath, if any.
///
/// Three things are done, in this order, so that what is judged is whether the note was in
/// tune and nothing else:
/// - Readings at the start that are still nearer the note before are set aside (up to 0.45 s
///   of them): a singer who changes note a little late is late, not out of tune.
/// - Each reading is replaced by the middle one of itself and its neighbours, which drops a
///   single misheard reading (an octave slip of the detector).
/// - Each counted reading becomes the mean of the seven around it (210 ms, about one cycle of
///   a vibrato), so a voice moving evenly around the note is judged by where it is centred.
///
/// Stretches separated by a gap in the voice are treated apart.
pub fn centre_turn(heard: &[(f64, f64, bool)], target: f64, before: Option<f64>) -> Vec<(f64, f64)> {
    let lead = before.filter(|b| (b - target).abs() >= 1.0).map_or(0, |b| {
        heard.iter().take_while(|h| h.0 < 0.45 && (h.1 - b).abs() < (h.1 - target).abs()).count()
    });
    let mut out = Vec::new();
    for stretch in heard[lead..].chunk_by(|a, b| b.0 - a.0 <= 0.1) {
        let raw: Vec<f64> = stretch.iter().map(|h| h.1).collect();
        let steady: Vec<f64> = (0..raw.len())
            .map(|i| {
                let mut near = raw[i.saturating_sub(1)..(i + 2).min(raw.len())].to_vec();
                near.sort_by(f64::total_cmp);
                // Of two (at an edge), the one that is this reading's own.
                if near.len() == 2 { raw[i] } else { near[near.len() / 2] }
            })
            .collect();
        // Two misreadings in a row (an octave slip of the detector) pass the median of three:
        // readings half an octave or more from where the stretch sat stay out of the mean.
        let mut sorted = steady.clone();
        sorted.sort_by(f64::total_cmp);
        let middle = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        for (i, h) in stretch.iter().enumerate().filter(|(_, h)| h.2) {
            let around: Vec<f64> = steady[i.saturating_sub(3)..(i + 4).min(steady.len())]
                .iter()
                .copied()
                .filter(|v| (v - middle).abs() < 6.0)
                .collect();
            if !around.is_empty() {
                out.push((h.0, around.iter().sum::<f64>() / around.len() as f64));
            }
        }
    }
    out
}

pub fn phase_at(plan: &[Phase], seconds: f64) -> Option<(usize, Phase)> {
    plan.iter().copied().enumerate().find(|(_, p)| seconds >= p.start && seconds < p.end)
}

pub fn can_measure(phase: Option<Phase>, seconds: f64) -> bool {
    phase.is_some_and(|p| p.kind == Kind::Sing && seconds >= p.start + ONSET)
}

pub fn participation(plan: &[Phase], samples: usize) -> f64 {
    let available: f64 =
        plan.iter().filter(|p| p.kind == Kind::Sing).map(|p| (p.end - p.start - ONSET).max(0.0)).sum();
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

fn close_percent(cents: &[f64], tolerance: f64) -> f64 {
    round(100.0 * cents.iter().filter(|c| c.abs() <= tolerance).count() as f64 / cents.len() as f64)
}

/// The band to ask for next, from the latest rounds sung at the band `now`: five of six on
/// the note and it narrows a step; one of six or none and it widens again.
pub fn next_tolerance(results: &[SingingResult], now: f64) -> f64 {
    let at = TOLERANCES.iter().position(|t| (t - now).abs() < 0.5).unwrap_or(0);
    // Newest first, and only back to where the band last changed: a band just arrived at
    // starts its count afresh.
    let recent: Vec<bool> = results
        .iter()
        .filter(|r| r.accuracy.is_some() && r.samples >= MIN_SAMPLES)
        .take_while(|r| (r.tolerance() - now).abs() < 0.5)
        .take(6)
        .map(|r| assessment(r) == "great")
        .collect();
    let landed = recent.iter().filter(|&&on| on).count();
    if recent.len() < 6 {
        now
    } else if landed >= 5 && recent[0] {
        TOLERANCES[(at + 1).min(TOLERANCES.len() - 1)]
    } else if landed <= 1 {
        TOLERANCES[at.saturating_sub(1)]
    } else {
        now
    }
}

pub fn review_notes(intervals: &[i32], base: i32, values: &[Sample], tolerance: f64) -> Vec<NoteReview> {
    intervals
        .iter()
        .enumerate()
        .map(|(step, &interval)| {
            let mut heard: Vec<&Sample> = values.iter().filter(|v| v.step == step).collect();
            heard.sort_by(|a, b| a.at.total_cmp(&b.at));
            let cents: Vec<f64> = heard.iter().map(|v| v.cents).collect();
            let enough = cents.len() >= MEASURED;
            let third = cents.len() / 3;
            let ends = cents.len() >= 6;
            NoteReview {
                step,
                midi: base + interval,
                samples: cents.len(),
                accuracy: enough.then(|| close_percent(&cents, tolerance)),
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
    /// For a round with no note to copy (a hum, a slide): how far the voice travelled, in
    /// semitones, leaving out the outermost twentieth at each end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<f64>,
    /// In a slide: how many times the voice jumped instead of sliding (a change of register,
    /// or the microphone mishearing an octave).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub flips: usize,
    /// The note a hum rested on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<i32>,
    /// How near the note counted as on it in this round, in cents, when narrower than the
    /// beginner's band (`TOLERANCES`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<f64>,
}

impl SingingResult {
    /// How near the note counted as on it in this round.
    pub fn tolerance(&self) -> f64 {
        self.band.unwrap_or(CLOSE_CENTS)
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Scores a round of `lesson` sung from `base`, with the beginner's band.
pub fn summarize_round(
    lesson: &Lesson,
    base: i32,
    mode: Mode,
    gentle: bool,
    plan: &[Phase],
    seconds: f64,
    values: &[Sample],
) -> SingingResult {
    summarize_within(lesson, base, mode, gentle, plan, seconds, values, CLOSE_CENTS)
}

/// Scores a round of `lesson` sung from `base`, counting within `tolerance` cents as on the note.
#[allow(clippy::too_many_arguments)]
pub fn summarize_within(
    lesson: &Lesson,
    base: i32,
    mode: Mode,
    gentle: bool,
    plan: &[Phase],
    seconds: f64,
    values: &[Sample],
    tolerance: f64,
) -> SingingResult {
    if lesson.free() {
        return summarize_free(lesson, base, plan, seconds, values);
    }
    let notes = review_notes(&lesson.intervals, base, values, tolerance);
    let measured = notes.iter().filter(|n| n.samples >= MEASURED).count();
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
        r.accuracy = Some(close_percent(&cents, tolerance));
        r.band = (tolerance < CLOSE_CENTS).then_some(tolerance);
        r.offset = Some(round(median(&cents)));
        r.steadiness = Some(round(spread.sqrt()));
        r.low = values.iter().map(|v| v.midi).reduce(f64::min);
        r.high = values.iter().map(|v| v.midi).reduce(f64::max);
    }
    r
}

/// A round with no note to copy: where the voice sat and how far it travelled.
fn summarize_free(lesson: &Lesson, base: i32, plan: &[Phase], seconds: f64, values: &[Sample]) -> SingingResult {
    let mut r = SingingResult {
        exercise: lesson.id.clone(),
        seconds: round(seconds),
        samples: values.len(),
        base,
        coverage: Some(1.0),
        voiced_seconds: round(values.len() as f64 * 0.09 * 10.0) / 10.0,
        participation: Some(participation(plan, values.len())),
        ..SingingResult::default()
    };
    if values.is_empty() {
        return r;
    }
    let mut sorted: Vec<f64> = values.iter().map(|v| v.midi).collect();
    sorted.sort_by(f64::total_cmp);
    let edge = sorted.len() / 20;
    let middle = median(&sorted);
    let spread = sorted.iter().map(|m| ((m - middle) * 100.0).powi(2)).sum::<f64>() / sorted.len() as f64;
    r.low = sorted.first().copied();
    r.high = sorted.last().copied();
    r.span = Some(round((sorted[sorted.len() - 1 - edge] - sorted[edge]) * 10.0) / 10.0);
    r.steadiness = Some(round(spread.sqrt()));
    // Readings next to each other in time that are far apart in pitch: a jump, not a slide.
    r.flips = values
        .windows(2)
        .filter(|w| w[0].step == w[1].step && (0.0..0.2).contains(&(w[1].at - w[0].at)) && (w[1].midi - w[0].midi).abs() > 2.5)
        .count();
    if lesson.kind == "hum" {
        r.home = comfortable_note(&sorted);
    }
    r
}

/// What the coach concludes: the key of the spoken clip and of the `assess.*` text.
pub fn assessment(r: &SingingResult) -> &'static str {
    // Whether it was low or high is asked of the notes, not of the readings: a long note sung
    // right must not hide four quick ones sung flat.
    let offset = typical_offset(r);
    if !heard_enough(r) {
        "no-signal"
    } else if let Some(span) = r.span {
        // No note was asked for, so nothing here is right or wrong pitch.
        if r.exercise == "hum" {
            if r.home.is_some() { "humfound" } else { "humwander" }
        } else if span < 4.0 {
            "glideshort"
        } else if r.flips > 0 {
            "glideflip"
        } else {
            "glidesmooth"
        }
    } else if r.coverage.is_some_and(|c| c < 0.6) || r.participation.is_some_and(|p| p < 0.45) {
        "coverage"
    } else if !r.exercise.contains(DRILL) && trouble_note(r).is_some() {
        // Before anything else: a teacher does not wave a plainly wrong note through because
        // the rest was close. Not inside a drill, which is already the two notes on their own.
        "note"
    } else if r.accuracy.unwrap_or(0.0) >= 75.0 {
        "great"
    } else if key_shift(r).is_some() {
        "key"
    } else if r.offset.unwrap_or(0.0).abs() > 200.0 {
        // More than a tone away and not the tune in another key: "a little under" would not
        // be true. Find where the voice sits.
        "octave"
    } else if narrow_leaps(r) {
        "leaps"
    } else if notes_sank(r) {
        "sink"
    // (From half the band: a round centred there that still was not "great" was under or over
    // the note, not wandering about it.)
    } else if offset < -r.tolerance() / 2.0 {
        "low"
    } else if offset > r.tolerance() / 2.0 {
        "high"
    } else {
        "steady"
    }
}

/// Where the round typically sat against its notes, in cents: the middle of the notes' own
/// offsets when there are several, else of all the readings.
fn typical_offset(r: &SingingResult) -> f64 {
    let notes: Vec<f64> = r.notes.iter().filter_map(|n| n.offset).collect();
    if notes.len() >= 2 { median(&notes) } else { r.offset.unwrap_or(0.0) }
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
/// kept: the right tune in another key. A tune needs two different notes to have a shape,
/// and within a semitone and a half the plain "a little low" is the better advice.
pub fn key_shift(r: &SingingResult) -> Option<i32> {
    let notes = measured(r);
    let offset = r.offset?;
    if distinct_pitches(&notes).len() < 2 || !(150.0..=700.0).contains(&offset.abs()) {
        return None;
    }
    let shift = round(offset / 100.0);
    let total: usize = notes.iter().map(|n| n.2).sum();
    let near: usize = notes.iter().filter(|n| (n.1 - shift * 100.0).abs() <= 50.0).map(|n| n.2).sum();
    (near as f64 >= 0.8 * total as f64).then_some(shift as i32)
}

/// The one note that went plainly wrong in a round whose other notes were close: counted in
/// at least four readings (or more than 80 cents away), mostly off, and typically more than
/// 50 cents away.
/// A quick note with a frame or two astray is not that.
pub fn trouble_note(r: &SingingResult) -> Option<usize> {
    let scored: Vec<&NoteReview> = r.notes.iter().filter(|n| n.accuracy.is_some()).collect();
    if scored.len() < 3 || scored.iter().all(|n| n.midi == scored[0].midi) {
        return None;
    }
    // Plainly wrong: mostly off, typically more than 50 cents away, and either heard in four
    // readings (each is already the centre of the voice around it) or so far off that three
    // leave no doubt. A note is judged on its own, so a short one cannot hide among long ones.
    let wrong = |n: &&NoteReview| {
        let off = n.offset.map_or(0.0, f64::abs);
        n.accuracy.unwrap_or(100.0) < 50.0 && off > 50.0 && (n.samples >= 4 || off > 80.0)
    };
    let (bad, fine): (Vec<&NoteReview>, Vec<&NoteReview>) = scored.iter().copied().partition(wrong);
    let well = fine.iter().map(|n| n.accuracy.unwrap_or(0.0)).sum::<f64>() / fine.len().max(1) as f64;
    // The rest of the round has to have been sung: at least as many notes right as wrong.
    if bad.is_empty() || fine.len() < bad.len() || well < 75.0 {
        return None;
    }
    bad.iter().min_by(|a, b| a.accuracy.unwrap_or(0.0).total_cmp(&b.accuracy.unwrap_or(0.0))).map(|n| n.step)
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

/// At least half of the tune's notes started in place and then fell. Only for rounds sung one
/// note at a time, where each note has seconds of its own. (A note found only after a moment
/// of searching is not counted against anyone: untrained singers normally take longer to
/// settle on a pitch, and it shortens with practice on its own.)
fn notes_sank(r: &SingingResult) -> bool {
    if r.mode != Mode::Echo || r.recall {
        return false;
    }
    let sunk = r
        .notes
        .iter()
        .filter_map(|n| n.first.zip(n.last))
        .filter(|e| e.0.abs() <= r.tolerance() && e.1 < -r.tolerance())
        .count();
    sunk > 0 && sunk * 2 >= r.notes.len()
}

/// The part of a round that went right, to be said before the one thing to change: the
/// start, the top note or the ending. None when there is no part to single out.
pub fn best_moment(r: &SingingResult) -> Option<&'static str> {
    let close = |n: &NoteReview| n.accuracy.is_some_and(|a| a >= 75.0);
    let (first, last) = (r.notes.first()?, r.notes.last()?);
    if r.notes.len() < 2 {
        return None;
    }
    // The top note is one thing to point at only when one note is the highest.
    let highest = r.notes.iter().map(|n| n.midi).max()?;
    let mut tops = r.notes.iter().filter(|n| n.midi == highest);
    let top = tops.next().filter(|_| tops.next().is_none() && highest > first.midi.min(last.midi));
    if close(first) {
        Some("goodstart")
    } else if top.is_some_and(close) {
        Some("goodtop")
    } else if close(last) {
        Some("goodend")
    } else {
        None
    }
}

/// What the coach says after a round, as clips in order: at most what went right, then one
/// thing to do. `turn` (how many rounds have been kept) picks among the ways of saying
/// "that's it", so the same words do not come every time.
pub fn feedback(r: &SingingResult, intervals: &[i32], turn: usize) -> Vec<&'static str> {
    if let Some(base) = octave_adjustment(r, intervals) {
        return vec![if base < r.base { "octavelower" } else { "octavehigher" }];
    }
    match assessment(r) {
        "great" => vec![["great", "great2", "great3"][(turn + r.samples) % 3]],
        // (Not before "it drifts down" or the leaps: those begin with what went right.)
        cue @ ("low" | "high" | "steady") => best_moment(r).into_iter().chain([cue]).collect(),
        other => vec![other],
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
        .filter(|r| r.samples >= MIN_SAMPLES && !r.notes.is_empty())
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

/// Seconds since 1970 for a date as `iso_date` writes it; the time of day may be left off.
pub fn parse_iso(date: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = date.get(range)?;
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten()
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if date.get(4..5) != Some("-") || date.get(7..8) != Some("-") || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from a calendar date (Howard Hinnant's days_from_civil).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    let time = match date.get(10..11) {
        Some("T") => {
            let (hours, minutes, seconds) = (number(11..13)?, number(14..16)?, number(17..19)?);
            if hours > 23 || minutes > 59 || seconds > 60 {
                return None;
            }
            hours * 3600 + minutes * 60 + seconds
        }
        _ => 0,
    };
    Some(days * 86_400 + time)
}

/// The person's clock: how far it is from UTC, in seconds east, at a moment (seconds since
/// 1970). Daylight saving makes it differ from one moment to another.
pub type Clock<'a> = &'a dyn Fn(i64) -> i32;

/// The UTC clock, for callers with no time zone to go by.
pub fn utc(_: i64) -> i32 {
    0
}

/// The calendar day (`YYYY-MM-DD`) a moment falls on by the person's own clock.
pub fn local_day(seconds: i64, clock: Clock) -> String {
    let local = iso_date(seconds.saturating_add(i64::from(clock(seconds))));
    local.get(..10).unwrap_or(&local).to_owned()
}

/// The day a round was sung by the person's own clock, when it is dated. (Rounds are dated in
/// UTC, so one sung in the evening west of Greenwich has the next day's date.)
fn day(r: &SingingResult, clock: Clock) -> Option<String> {
    let date = r.date.as_deref()?;
    Some(parse_iso(date).map_or_else(|| date.get(..10).unwrap_or(date).to_owned(), |at| local_day(at, clock)))
}

/// The tune to sing from memory before anything new ("what stayed from last time"): the
/// short tune most lately practised among those already sung well as a connected phrase,
/// leaving out whole songs, one-pitch patterns and the lesson the person is on. Nothing once
/// a round has been sung today. `today` is a UTC date or moment (`iso_date`); see
/// `review_due_on` for the person's own calendar.
pub fn review_due(results: &[SingingResult], today: &str, current: &str) -> Option<&'static Lesson> {
    review_due_on(results, today.get(..10).unwrap_or(today), current, &utc)
}

/// `review_due` by the person's own calendar: `today` is their day (`local_day`), and each
/// round's day is read on `clock`, so the new day starts at their midnight, not UTC's.
pub fn review_due_on(results: &[SingingResult], today: &str, current: &str, clock: Clock) -> Option<&'static Lesson> {
    if results.iter().any(|r| day(r, clock).as_deref() == Some(today)) {
        return None;
    }
    let mut due: Option<(&'static Lesson, usize)> = None;
    let short = |l: &&Lesson| l.is_tune() && !l.whole_song && l.id != "song" && !l.free() && l.id != current;
    for lesson in data::lessons().iter().filter(short) {
        let Some(latest) = results.iter().position(|r| r.exercise == lesson.id) else { continue };
        let sung_well = results.iter().any(|r| {
            r.exercise == lesson.id
                && r.mode == Mode::Phrase
                && r.samples >= MIN_SAMPLES
                && r.accuracy.unwrap_or(0.0) >= 75.0
        });
        if sung_well && due.is_none_or(|d| latest < d.1) {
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
    progress_on(results, &utc)
}

/// `progress`, counting days by the person's own calendar (`clock`).
pub fn progress_on(results: &[SingingResult], clock: Clock) -> Progress {
    let rounds: Vec<&SingingResult> = results.iter().filter(|r| r.samples >= MIN_SAMPLES).collect();
    let mut days: Vec<String> = rounds.iter().filter_map(|r| day(r, clock)).collect();
    days.sort_unstable();
    days.dedup();
    let share = |rounds: &[&SingingResult]| {
        rounds.iter().map(|r| r.accuracy.unwrap_or(0.0)).sum::<f64>() / rounds.len().max(1) as f64
    };
    // Newest first, as the history is kept. Only rounds that had notes to be close to: a hum
    // or a slide has no share of close singing.
    let scored: Vec<&SingingResult> = rounds.iter().copied().filter(|r| r.accuracy.is_some()).collect();
    let growth = (scored.len() >= 10).then(|| (share(&scored[scored.len() - 5..]), share(&scored[..5])));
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
        .filter(|n| n.samples >= MEASURED)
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
    if data::lesson(id).is_some_and(Lesson::free) {
        // Done once it has gone well, and for anyone who was already singing tunes before
        // these two lessons existed.
        return results.iter().any(|r| {
            r.accuracy.is_some() || (r.exercise == id && matches!(assessment(r), "humfound" | "glidesmooth" | "glideflip"))
        });
    }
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

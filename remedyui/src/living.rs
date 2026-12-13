//! The living page: the backdrop behind everything (`data/resonance.rfx`), driven by the voice.
//!
//! Its lines swing with how loud the singing is, drift upward while the voice is sharp and
//! downward while it is flat, and settle into one even wave when the note is found, so what
//! moves on the page is the singing itself and stillness means "there". Between rounds it
//! barely stirs. The engine holds a still picture under reduced motion, without a graphics
//! card and while the window is in the background; "Living page" in the settings does the same.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use remedy_ui::Ui;
use remedy_ui::effects::{Backdrop, BackdropQuality, Limits, backdrop_from_source};
use remedy_ui::reactive::untrack;

use crate::coaching::Kind;
use crate::pitch::midi_number;
use crate::session::{Session, Stage, State};

pub const SOURCE: &str = include_str!("../data/resonance.rfx");
/// The page is told about the voice this often at most: plenty for a page, and cheap where
/// there is no graphics card and every change is drawn by the processor.
const EVERY: Duration = Duration::from_millis(100);

/// What the page was last told, to move on from: where its lines sit, how loud it took the
/// voice to be, the note last heard and when.
#[derive(Clone, Copy)]
struct Told {
    flow: f32,
    level: f32,
    heard: Option<f64>,
    at: Instant,
}

struct Page {
    ui: Ui,
    s: State,
    backdrop: Backdrop,
    told: Cell<Told>,
    /// A later telling is already arranged.
    waiting: Cell<bool>,
    /// Whether the page was last set moving (None before it has been set at all).
    moving: Cell<Option<bool>>,
}

impl Page {
    /// The page moves when its setting is on, the system does not ask for less motion, and
    /// there is a graphics card to draw it (without one every change would be drawn by the
    /// processor, between the frames of the lesson). Otherwise it is a still picture. Tracked.
    fn wanted(&self) -> bool {
        self.s.living.get() && !self.ui.reduced_motion() && self.ui.gpu_rendering().get()
    }
}

/// Puts the page behind the window's content. Call before the content is added.
pub fn add(ui: &Ui, x: &Rc<Session>) {
    let s = x.s;
    let quality = |on: bool| if on { BackdropQuality::Auto } else { BackdropQuality::Off };
    // The source ships with the app; if it ever failed to compile the page is plain paper.
    let Ok((el, backdrop)) = backdrop_from_source(ui, SOURCE, &Limits::default(), quality(s.living.get())) else {
        return;
    };
    ui.root().child(el);
    let told = Told { flow: 0.0, level: 0.0, heard: None, at: Instant::now() };
    let page = Rc::new(Page {
        ui: ui.clone(),
        s,
        backdrop,
        told: Cell::new(told),
        waiting: Cell::new(false),
        moving: Cell::new(None),
    });
    ui.root().bind(move || {
        // Only on a change: setting the quality redraws the page whether or not it changed.
        let on = page.wanted();
        if page.moving.replace(Some(on)) != Some(on) {
            page.backdrop.set_quality(quality(on));
        }
        // Read here so the page hears of every change; what is told is worked out in `tell`.
        let _ = (s.pitch.get(), s.phase.get(), s.stage.get());
        tell(&page);
    });
}

/// Tells the page where the voice is. When called too soon after the last telling, or while
/// the page is still settling after a round, it arranges to be called again, so the page is
/// never left showing a voice that has stopped.
fn tell(page: &Rc<Page>) {
    let before = page.told.get();
    let now = Instant::now();
    let since = now.duration_since(before.at);
    let again = |wait: Duration| {
        if !page.waiting.replace(true) {
            let later = page.clone();
            page.ui.after(wait, move || {
                later.waiting.set(false);
                tell(&later);
            });
        }
    };
    if since < EVERY {
        again(EVERY - since);
        return;
    }
    let s = page.s;
    let (pitch, phase, stage, on) = untrack(|| (s.pitch.get(), s.phase.get(), s.stage.get(), page.wanted()));
    // With hints off, or in a round from memory, the page may show that there is a voice but
    // not where it is against the note.
    let hinting = untrack(|| s.hints.get() && !s.recall.get());
    let turn = phase.filter(|p| on && stage == Stage::Practice && p.kind == Kind::Sing);
    let heard = turn.filter(|_| pitch.hz > 0.0 && pitch.clarity >= 0.84).map(|_| midi_number(pitch.hz));
    let passed = since.as_secs_f32().min(0.25);
    let (free, hum) = untrack(|| s.lesson.with(|l| (l.free(), l.kind == "hum")));
    // Which way the page drifts (up is sharp) and how settled it is.
    let (drift, calm) = match (heard.filter(|_| hinting), turn) {
        (Some(note), Some(p)) if !free => {
            // Where the voice is centred, as the word and the dot on the page read it (a
            // vibrato around the note is on it), else the reading itself.
            let cents = untrack(|| s.centre.get()).unwrap_or((note - f64::from(p.midi)) * 100.0);
            let off = (cents.abs() - untrack(|| s.tolerance.get())).max(0.0);
            (if off > 0.0 { (cents / 150.0).clamp(-1.0, 1.0) } else { 0.0 }, (1.0 - off / 165.0).clamp(0.0, 1.0))
        }
        // A hum has no note to be off from: holding one is being settled.
        (Some(_), _) if hum => (0.0, 1.0),
        // A slide carries the page with it.
        (Some(note), _) => match before.heard {
            Some(last) => (((note - last) / f64::from(passed.max(0.01)) / 6.0).clamp(-1.0, 1.0), 0.5),
            None => (0.0, 0.5),
        },
        _ => (0.0, 0.0),
    };
    let loud = if turn.is_some() { (pitch.level as f32 * 9.0).min(1.0) } else { 0.0 };
    let level = before.level + (loud - before.level) * 0.45;
    let level = if level < 0.004 { 0.0 } else { level };
    let flow = (before.flow + drift as f32 * passed * 0.6).rem_euclid(1.0);
    page.told.set(Told { flow, level, heard, at: now });
    // Nothing to say between rounds once the page has settled: it is left to itself.
    if turn.is_none() && level == 0.0 && before.level == 0.0 {
        return;
    }
    let view = page.backdrop.view();
    // The names are the effect's own, so setting them cannot fail.
    let _ = view.set("level", level);
    let _ = view.set("calm", calm as f32);
    let _ = view.set("flow", flow);
    // Still settling after the voice stopped: come back until it has.
    if turn.is_none() && level > 0.0 {
        again(EVERY);
    }
}

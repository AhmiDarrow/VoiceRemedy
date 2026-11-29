//! What the coach is doing: teaching, listening, giving feedback, finding a note and
//! previewing sound. One 40 ms tick drives all of it while anything is under way, and a
//! generation number retires whatever a Pause or a new request left behind.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use remedy_ui::core::host::Permission;
use remedy_ui::reactive::{Signal, batch};
use remedy_ui::{App, Ui};

use crate::audio::{self, Host, Listener, Playback};
use crate::coaching::{self, Kind, MIN_SAMPLES, Mode, Phase, Sample, SingingResult};
use crate::data::{self, Lesson};
use crate::pitch::{Pitch, midi_number, note_name};
use crate::song::{MAX_SONGS, starting_bounds};
use crate::store::{MAX_RESULTS, Preferences, Store};

const NO_MICROPHONE: &str = "Microphone access was declined. Allow the microphone in your app or browser settings, then try again.";

fn sig<T: Clone + 'static>(value: T) -> Signal<T> {
    Signal::new(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Stage {
    Ready,
    Teaching,
    Practice,
    Feedback,
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Panel {
    None,
    Songbook,
    Importer,
    Finder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MicStatus {
    Off,
    Opening,
    Listening,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Finder {
    Ready,
    Explaining,
    Opening,
    Listening,
    Done,
}

/// How the last change of starting note is explained.
#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    Moved { lower: bool },
    Hum { note: String, exact: bool, nearest: String },
}

/// What happens when the current voice clip or preview ends.
#[derive(Clone, Copy, Debug, PartialEq)]
enum After {
    Teach,
    Feedback,
    Preview,
    FindExplain,
    Hear,
}

struct Practice {
    lesson: Lesson,
    base: i32,
    mode: Mode,
    gentle: bool,
    spoken: bool,
    plan: Vec<Phase>,
    listener: Option<Listener>,
    started: Option<Instant>,
    last_tick: Instant,
    phase: Option<usize>,
    values: Vec<Sample>,
    last_sample: f64,
    cue: Option<Playback>,
    cue_ended: f64,
    tone: Option<Playback>,
}

#[derive(Default)]
struct Find {
    listener: Option<Listener>,
    started: Option<Instant>,
    values: Vec<f64>,
}

#[derive(Default)]
struct Live {
    voice: Option<(Playback, After)>,
    practice: Option<Practice>,
    find: Option<Find>,
    ticking: bool,
}

#[derive(Clone, Copy)]
pub struct State {
    pub lesson: Signal<Lesson>,
    pub songs: Signal<Vec<Lesson>>,
    pub history: Signal<Vec<SingingResult>>,
    pub base: Signal<i32>,
    pub voice: Signal<bool>,
    pub gentle: Signal<bool>,
    pub hints: Signal<bool>,
    pub mode: Signal<Mode>,
    pub locale: Signal<usize>,
    pub stage: Signal<Stage>,
    pub panel: Signal<Panel>,
    pub speaking: Signal<bool>,
    pub previewing: Signal<bool>,
    /// A panel's own sound (a found note, a section of a recording) is playing.
    pub hearing: Signal<bool>,
    pub error: Signal<String>,
    pub result: Signal<Option<SingingResult>>,
    pub placement: Signal<Option<Placement>>,
    pub mic: Signal<MicStatus>,
    pub phase: Signal<Option<Phase>>,
    pub pitch: Signal<Pitch>,
    pub elapsed: Signal<f64>,
    pub finder: Signal<Finder>,
    pub finder_seconds: Signal<f64>,
    pub finder_live: Signal<Option<f64>>,
    pub finder_note: Signal<Option<i32>>,
    pub finder_error: Signal<String>,
    /// Updates install without asking.
    pub auto_update: Signal<bool>,
    /// The typeface's id in `look::FONTS`.
    pub font: Signal<String>,
    /// A song is being opened or analysed, or one is loaded in the open importer.
    pub importing: Signal<bool>,
}

pub struct Session {
    pub app: App,
    pub ui: Ui,
    pub s: State,
    pub store: Store,
    pub host: Option<Host>,
    pub updates: crate::update::Updates,
    live: RefCell<Live>,
    generation: Cell<u64>,
}

impl Session {
    pub fn new(app: App, ui: Ui, store: Store, host: Option<Host>, locale: usize, prefs: &Preferences) -> Rc<Self> {
        let history = store.results();
        let songs = store.songs();
        let lesson = prefs
            .lesson_id
            .as_deref()
            .and_then(|id| data::lesson(id).or_else(|| songs.iter().find(|l| l.id == id)))
            .unwrap_or_else(|| coaching::recommended_lesson(&history))
            .clone();
        let (min, max) = starting_bounds(&lesson.intervals);
        let s = State {
            base: sig(prefs.base.clamp(min, max.max(min))),
            voice: sig(prefs.voice),
            gentle: sig(prefs.gentle),
            hints: sig(prefs.live_hints),
            mode: sig(prefs.mode),
            locale: sig(locale),
            lesson: sig(lesson),
            songs: sig(songs),
            history: sig(history),
            stage: sig(Stage::Ready),
            panel: sig(Panel::None),
            speaking: sig(false),
            previewing: sig(false),
            hearing: sig(false),
            error: sig(String::new()),
            result: sig(None),
            placement: sig(None),
            mic: sig(MicStatus::Off),
            phase: sig(None),
            pitch: sig(Pitch::default()),
            elapsed: sig(0.0),
            finder: sig(Finder::Ready),
            finder_seconds: sig(0.0),
            finder_live: sig(None),
            finder_note: sig(None),
            finder_error: sig(String::new()),
            auto_update: sig(prefs.auto_update),
            font: sig(prefs.font.clone()),
            importing: sig(false),
        };
        let updates = crate::update::Updates::new();
        Rc::new(Session { app, ui, s, store, host, updates, live: RefCell::default(), generation: Cell::new(0) })
    }

    pub fn finding(&self) -> bool {
        matches!(self.s.finder.get(), Finder::Explaining | Finder::Opening | Finder::Listening)
    }

    /// True while the coach is busy; settings wait until it is not.
    pub fn active(&self) -> bool {
        matches!(self.s.stage.get(), Stage::Teaching | Stage::Practice)
            || self.s.speaking.get()
            || self.s.previewing.get()
            || self.finding()
    }

    /// Nothing would be cut off by the app restarting: no lesson, microphone, preview, sound
    /// or song import under way. Tracked.
    pub fn safe_to_restart(&self) -> bool {
        !self.active() && !self.s.hearing.get() && !self.s.importing.get()
    }

    fn busy_now(&self) -> bool {
        remedy_ui::reactive::untrack(|| self.active())
    }

    fn retire(&self) -> u64 {
        self.generation.set(self.generation.get() + 1);
        self.generation.get()
    }

    /// Stops every sound and lets go of the microphone.
    fn silence(&self) {
        self.retire();
        let live = std::mem::take(&mut *self.live.borrow_mut());
        // The tick that is already scheduled keeps its claim.
        self.live.borrow_mut().ticking = live.ticking;
        drop(live);
        batch(|| {
            self.s.speaking.set(false);
            self.s.previewing.set(false);
            self.s.hearing.set(false);
            self.s.mic.set(MicStatus::Off);
            self.s.phase.set(None);
            self.s.pitch.set(Pitch::default());
            if matches!(untracked(self.s.finder), Finder::Explaining | Finder::Opening | Finder::Listening) {
                self.s.finder.set(Finder::Ready);
            }
        });
    }

    pub fn stop(&self) {
        self.silence();
        batch(|| {
            if untracked(self.s.panel) == Panel::Finder {
                self.s.panel.set(Panel::None);
            }
            self.s.stage.set(Stage::Paused);
        });
    }

    /// The app went out of sight: nothing keeps playing or listening.
    pub fn leave(&self) {
        let stage = untracked(self.s.stage);
        self.silence();
        if matches!(stage, Stage::Teaching | Stage::Practice) {
            self.s.stage.set(Stage::Paused);
        }
    }

    fn fail(&self, message: String) {
        self.silence();
        batch(|| {
            self.s.stage.set(Stage::Paused);
            self.s.error.set(message);
        });
    }

    /// Plays `samples` as the one voice, replacing whatever was playing.
    fn say(self: &Rc<Self>, samples: Result<Vec<f32>, String>, after: After) -> Result<(), String> {
        let host = self.host.as_ref().ok_or("The coach audio could not play. The full instructions are available on screen.")?;
        let playback = Playback::start(host, samples?)?;
        self.live.borrow_mut().voice = Some((playback, after));
        self.ensure_tick();
        Ok(())
    }

    pub fn stop_voice(&self) {
        let voice = self.live.borrow_mut().voice.take();
        drop(voice);
        self.s.speaking.set(false);
    }

    pub fn begin(self: &Rc<Self>) {
        if untracked(self.s.stage) == Stage::Teaching || untracked(self.s.stage) == Stage::Practice || self.finding_now() {
            return;
        }
        self.silence();
        let voice = untracked(self.s.voice);
        batch(|| {
            self.s.panel.set(Panel::None);
            self.s.result.set(None);
            self.s.error.set(String::new());
            self.s.stage.set(Stage::Teaching);
            self.s.speaking.set(voice);
        });
        if voice {
            let key = self.s.lesson.with(|l| l.voice_key().to_owned());
            if let Err(message) = self.say(audio::clip(&key), After::Teach) {
                // Carry on with the written instructions.
                batch(|| {
                    self.s.voice.set(false);
                    self.s.speaking.set(false);
                    self.s.error.set(message);
                });
            }
        }
    }

    fn finding_now(&self) -> bool {
        remedy_ui::reactive::untrack(|| self.finding())
    }

    pub fn ready_to_sing(self: &Rc<Self>) {
        self.s.error.set(String::new());
        self.s.stage.set(Stage::Practice);
        self.start_practice();
    }

    /// The plan the current settings make.
    pub fn plan(&self) -> Vec<Phase> {
        let cue = self.s.voice.get().then_some(2.5);
        self.s.lesson.with(|l| {
            coaching::make_plan(l, self.s.base.get(), self.s.mode.get(), self.s.gentle.get(), cue)
        })
    }

    fn start_practice(self: &Rc<Self>) {
        let generation = self.retire();
        let practice = remedy_ui::reactive::untrack(|| Practice {
            lesson: self.s.lesson.get(),
            base: self.s.base.get(),
            mode: self.s.mode.get(),
            gentle: self.s.gentle.get(),
            spoken: self.s.voice.get(),
            plan: self.plan(),
            listener: None,
            started: None,
            last_tick: Instant::now(),
            phase: None,
            values: Vec::new(),
            last_sample: -1.0,
            cue: None,
            cue_ended: -1.0,
            tone: None,
        });
        self.live.borrow_mut().practice = Some(practice);
        batch(|| {
            self.s.mic.set(MicStatus::Opening);
            self.s.elapsed.set(0.0);
            self.s.pitch.set(Pitch::default());
        });
        let me = self.clone();
        self.app.request_permission(Permission::Microphone, move |granted| {
            if me.generation.get() != generation {
                return;
            }
            let Some(host) = me.host.as_ref().filter(|_| granted) else {
                me.fail(NO_MICROPHONE.into());
                return;
            };
            let listener = Listener::open(host);
            if let Some(p) = me.live.borrow_mut().practice.as_mut() {
                p.listener = Some(listener);
            }
            me.ensure_tick();
        });
    }

    fn ensure_tick(self: &Rc<Self>) {
        let mut live = self.live.borrow_mut();
        if !live.ticking {
            live.ticking = true;
            drop(live);
            self.schedule();
        }
    }

    fn schedule(self: &Rc<Self>) {
        let me = self.clone();
        self.ui.after(Duration::from_millis(40), move || me.tick());
    }

    fn tick(self: &Rc<Self>) {
        self.tick_voice();
        self.tick_practice();
        self.tick_find();
        let mut live = self.live.borrow_mut();
        let more = live.voice.is_some() || live.practice.is_some() || live.find.is_some();
        live.ticking = more;
        drop(live);
        if more {
            self.schedule();
        }
    }

    fn tick_voice(self: &Rc<Self>) {
        let ended = {
            let mut live = self.live.borrow_mut();
            match &live.voice {
                Some((p, _)) if p.finished() || p.error().is_some() => {
                    live.voice.take().map(|(p, after)| (p.error(), after))
                }
                _ => None,
            }
        };
        let Some((error, after)) = ended else { return };
        if let Some(message) = error {
            match after {
                After::FindExplain => {
                    self.end_find(Finder::Ready);
                    self.s.finder_error.set(message);
                }
                _ => self.fail(message),
            }
            return;
        }
        match after {
            After::Teach => {
                batch(|| {
                    self.s.speaking.set(false);
                    self.s.stage.set(Stage::Practice);
                });
                self.start_practice();
            }
            After::Feedback => self.s.speaking.set(false),
            After::Preview => self.s.previewing.set(false),
            After::FindExplain => self.open_finder_microphone(),
            After::Hear => self.s.hearing.set(false),
        }
    }

    fn tick_practice(self: &Rc<Self>) {
        let mut live = self.live.borrow_mut();
        let Some(p) = live.practice.as_mut() else { return };
        let Some(listener) = p.listener.as_ref() else { return };
        if let Some(message) = listener.failure("The microphone disconnected. Reconnect it and start again.") {
            drop(live);
            self.fail(message);
            return;
        }
        let started = match p.started {
            Some(at) => at,
            None => {
                if !listener.is_listening() {
                    return;
                }
                let now = Instant::now();
                p.started = Some(now);
                p.last_tick = now;
                self.s.mic.set(MicStatus::Listening);
                now
            }
        };
        if p.last_tick.elapsed() > Duration::from_secs(1) {
            drop(live);
            self.fail("Practice paused because the audio timing was interrupted. Start again when your device is ready.".into());
            return;
        }
        p.last_tick = Instant::now();
        let seconds = started.elapsed().as_secs_f64();
        let current = coaching::phase_at(&p.plan, seconds);
        let readings = listener.readings();
        for reading in &readings {
            let cents = current.and_then(|(_, phase)| {
                (reading.hz > 0.0).then(|| (midi_number(reading.hz) - f64::from(phase.midi)) * 100.0)
            });
            let eligible = coaching::can_measure(current.map(|c| c.1), seconds)
                && p.cue.is_none()
                && seconds >= p.cue_ended + 0.25
                && reading.clarity >= 0.84;
            // A frame counts only once per analysis interval, even when readings bunch up.
            if let (true, Some(cents), Some((_, phase))) = (eligible, cents, current)
                && seconds - p.last_sample >= 0.075
            {
                p.values.push(Sample { cents, midi: midi_number(reading.hz), step: phase.step });
                p.last_sample = seconds;
            }
        }
        if let Some(last) = readings.last() {
            self.s.pitch.set(*last);
        }
        self.s.elapsed.set(seconds);
        if p.cue.as_ref().is_some_and(|c| c.finished() || c.error().is_some()) {
            p.cue = None;
            p.cue_ended = seconds;
        }
        let Some((index, phase)) = current else {
            drop(live);
            self.finish(seconds);
            return;
        };
        if p.phase == Some(index) {
            return;
        }
        let previous = p.phase.and_then(|i| p.plan.get(i)).map(|q| q.kind);
        p.phase = Some(index);
        let mut failed = None;
        if let Some(host) = &self.host {
            if p.spoken && phase.kind == Kind::Settle {
                match audio::clip("getready").and_then(|c| Playback::start(host, c)) {
                    Ok(cue) => p.cue = Some(cue),
                    Err(e) => failed = Some(e),
                }
            }
            let tone = if phase.kind == Kind::Sing && previous == Some(Kind::Settle) {
                Some(audio::reference(84.0, 0.1))
            } else if phase.kind == Kind::Listen {
                let length = (phase.end - seconds - 0.08).max(0.1);
                Some(audio::reference(f64::from(phase.midi), length))
            } else {
                None
            };
            if let Some(tone) = tone {
                match Playback::start(host, tone) {
                    Ok(tone) => p.tone = Some(tone),
                    Err(e) => failed = Some(e),
                }
            }
        }
        drop(live);
        if let Some(message) = failed {
            self.fail(message);
        } else {
            self.s.phase.set(Some(phase));
        }
    }

    /// Ends the round in progress with what has been heard so far.
    fn finish(self: &Rc<Self>, seconds: f64) {
        let Some(p) = self.live.borrow_mut().practice.take() else { return };
        let seconds = seconds.min(p.plan.last().map_or(0.0, |q| q.end));
        let result =
            coaching::summarize_round(&p.lesson, p.base, p.mode, p.gentle, &p.plan, seconds, &p.values);
        drop(p);
        self.silence();
        self.complete(result);
    }

    /// Shows a round's result, keeps it when enough was heard, and speaks the feedback.
    pub fn complete(self: &Rc<Self>, result: SingingResult) {
        batch(|| {
            self.s.result.set(Some(result.clone()));
            self.s.stage.set(Stage::Feedback);
        });
        if result.samples >= MIN_SAMPLES {
            self.s.history.update(|h| {
                h.insert(0, result.clone());
                h.truncate(MAX_RESULTS);
            });
            if self.s.history.with(|h| self.store.save_results(h)).is_err() {
                self.s.error.set("Your feedback is ready, but this device could not save the practice.".into());
            }
        }
        if untracked(self.s.voice) {
            let adjust = self.s.lesson.with(|l| coaching::octave_adjustment(&result, &l.intervals));
            let key = match adjust {
                Some(_) if result.offset.unwrap_or(0.0) < 0.0 => "octavelower",
                Some(_) => "octavehigher",
                None => coaching::assessment(&result),
            };
            self.s.speaking.set(true);
            if let Err(message) = self.say(audio::clip(key), After::Feedback) {
                batch(|| {
                    self.s.speaking.set(false);
                    self.s.error.set(message);
                });
            }
        }
    }

    pub fn preview_melody(self: &Rc<Self>) {
        if self.busy_now() {
            return;
        }
        self.silence();
        batch(|| {
            self.s.previewing.set(true);
            self.s.error.set(String::new());
            self.s.panel.set(Panel::None);
        });
        let base = untracked(self.s.base);
        let samples = self.s.lesson.with(|l| {
            let midis: Vec<i32> = l.intervals.iter().map(|i| base + i).collect();
            audio::melody(&midis, l.beats.as_deref(), l.bpm, l.phrase_breaks.as_deref().unwrap_or(&[]))
        });
        if let Err(message) = self.say(Ok(samples), After::Preview) {
            batch(|| {
                self.s.previewing.set(false);
                self.s.error.set(message);
            });
        }
    }

    /// Stopping a preview does not pause or discard the session.
    pub fn stop_preview(&self) {
        let voice = self.live.borrow_mut().voice.take();
        drop(voice);
        self.s.previewing.set(false);
    }

    /// Plays other sound for a panel (a found note, a section of a recording).
    pub fn hear(self: &Rc<Self>, samples: Vec<f32>) -> Result<(), String> {
        self.say(Ok(samples), After::Hear)?;
        self.s.hearing.set(true);
        Ok(())
    }

    pub fn stop_hearing(&self) {
        let voice = {
            let mut live = self.live.borrow_mut();
            match live.voice {
                Some((_, After::Hear)) => live.voice.take(),
                _ => None,
            }
        };
        drop(voice);
        self.s.hearing.set(false);
    }

    pub fn reset_feedback(&self) {
        batch(|| {
            self.s.placement.set(None);
            self.s.result.set(None);
            self.s.stage.set(Stage::Ready);
            self.s.error.set(String::new());
        });
    }

    /// Keeps the starting note inside what the melody allows.
    fn fit_base(&self, wanted: i32) {
        let (min, max) = self.s.lesson.with(|l| starting_bounds(&l.intervals));
        self.s.base.set(wanted.clamp(min, max.max(min)));
    }

    fn set_lesson(&self, lesson: Lesson, mode: Mode) {
        batch(|| {
            self.s.lesson.set(lesson);
            self.s.mode.set(mode);
            self.fit_base(untracked(self.s.base));
        });
    }

    pub fn choose(&self, next: &Lesson) {
        self.stop();
        let mode = if next.whole_song { Mode::Phrase } else { Mode::Echo };
        batch(|| {
            self.s.placement.set(None);
            self.s.panel.set(Panel::None);
            if let Some(base) = next.suggested_base {
                self.s.base.set(base);
            }
            self.set_lesson(next.clone(), mode);
            self.s.result.set(None);
            self.s.error.set(String::new());
            self.s.stage.set(Stage::Ready);
        });
    }

    /// Takes a reviewed melody from the importer as the next lesson.
    pub fn add_song(&self, song: Lesson) {
        self.s.songs.update(|songs| {
            songs.insert(0, song.clone());
            songs.truncate(MAX_SONGS);
        });
        self.choose(&song);
        if self.s.songs.with(|s| self.store.save_songs(s)).is_err() {
            self.s.error.set("You can practise this melody now, but it could not be saved on this device.".into());
        }
    }

    /// The feedback's main button: move on, or practise what needs help.
    pub fn next_step(self: &Rc<Self>) {
        let Some(result) = untracked(self.s.result) else { return };
        let key = coaching::assessment(&result);
        self.stop_voice();
        self.s.placement.set(None);
        if key == "octave" || key == "no-signal" {
            // Opens the finder; one already open stays open.
            if untracked(self.s.panel) != Panel::Finder {
                self.open_panel(Panel::Finder);
            }
            return;
        }
        let lesson = untracked(self.s.lesson);
        let mode = untracked(self.s.mode);
        let great = key == "great";
        if great && mode == Mode::Echo && lesson.intervals.len() > 1 {
            self.s.mode.set(Mode::Phrase);
        } else if great && lesson.whole_song {
            self.s.panel.set(Panel::Songbook);
            return;
        } else if great && lesson.imported() {
            self.s.panel.set(Panel::Importer);
            return;
        } else if great {
            let all = data::lessons();
            let next = all.iter().position(|l| l.id == lesson.id).map_or(0, |i| i + 1);
            let next = all[next.min(all.len() - 1)].clone();
            let mode = if next.whole_song { Mode::Phrase } else { Mode::Echo };
            self.set_lesson(next, mode);
        } else if let (true, Some(song)) = (lesson.whole_song, &lesson.song_id) {
            if let Some(line) = coaching::song_line_to_review(song, &result.notes) {
                self.set_lesson(line.clone(), Mode::Echo);
                self.s.gentle.set(true);
            }
        } else if key == "coverage" {
            batch(|| {
                self.s.mode.set(Mode::Echo);
                self.s.gentle.set(true);
            });
        } else if key == "steady" {
            self.s.gentle.set(true);
        }
        batch(|| {
            self.s.result.set(None);
            self.s.stage.set(Stage::Ready);
        });
        self.begin();
    }

    pub fn match_octave(self: &Rc<Self>, base: i32) {
        let lower = base < untracked(self.s.base);
        self.stop_voice();
        batch(|| {
            self.s.base.set(base);
            self.s.result.set(None);
            self.s.stage.set(Stage::Ready);
            self.s.error.set(String::new());
            self.s.placement.set(Some(Placement::Moved { lower }));
        });
        self.begin();
    }

    /// Opens a panel, or closes it when it is already open.
    pub fn open_panel(&self, panel: Panel) {
        let was = untracked(self.s.panel);
        self.end_find(Finder::Ready);
        self.stop_hearing();
        batch(|| {
            self.s.finder.set(Finder::Ready);
            self.s.finder_note.set(None);
            self.s.finder_error.set(String::new());
            self.s.panel.set(if was == panel { Panel::None } else { panel });
        });
    }

    pub fn find_note(self: &Rc<Self>) {
        if self.finding_now() {
            return;
        }
        self.silence();
        let spoken = untracked(self.s.voice);
        batch(|| {
            self.s.finder_error.set(String::new());
            self.s.finder_note.set(None);
            self.s.finder_seconds.set(0.0);
            self.s.finder_live.set(None);
            self.s.finder.set(if spoken { Finder::Explaining } else { Finder::Opening });
        });
        self.live.borrow_mut().find = Some(Find::default());
        if spoken {
            if let Err(message) = self.say(audio::clip("findoctave"), After::FindExplain) {
                self.end_find(Finder::Ready);
                self.s.finder_error.set(message);
            }
        } else {
            self.open_finder_microphone();
        }
    }

    fn open_finder_microphone(self: &Rc<Self>) {
        self.s.finder.set(Finder::Opening);
        let generation = self.generation.get();
        let me = self.clone();
        self.app.request_permission(Permission::Microphone, move |granted| {
            if me.generation.get() != generation || untracked(me.s.finder) != Finder::Opening {
                return;
            }
            let Some(host) = me.host.as_ref().filter(|_| granted) else {
                me.end_find(Finder::Ready);
                me.s.finder_error.set(NO_MICROPHONE.into());
                return;
            };
            let listener = Listener::open(host);
            if let Some(find) = me.live.borrow_mut().find.as_mut() {
                find.listener = Some(listener);
            }
            me.ensure_tick();
        });
    }

    pub fn end_find(&self, state: Finder) {
        let (find, voice) = {
            let mut live = self.live.borrow_mut();
            let voice = match live.voice {
                Some((_, After::FindExplain)) => live.voice.take(),
                _ => None,
            };
            (live.find.take(), voice)
        };
        if find.is_some() || voice.is_some() {
            self.retire();
        }
        self.s.finder.set(state);
    }

    fn tick_find(self: &Rc<Self>) {
        let mut live = self.live.borrow_mut();
        let Some(find) = live.find.as_mut() else { return };
        let Some(listener) = find.listener.as_ref() else { return };
        if let Some(message) = listener.failure("The microphone disconnected. Please try again.") {
            drop(live);
            self.end_find(Finder::Ready);
            self.s.finder_error.set(message);
            return;
        }
        if find.started.is_none() {
            if !listener.is_listening() {
                return;
            }
            find.started = Some(Instant::now());
            self.s.finder.set(Finder::Listening);
        }
        for reading in listener.readings() {
            let note = (reading.hz > 0.0 && reading.clarity >= 0.84).then(|| midi_number(reading.hz));
            self.s.finder_live.set(note);
            find.values.extend(note);
        }
        let elapsed = find.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
        self.s.finder_seconds.set(elapsed.min(5.0));
        if elapsed >= 5.0 {
            let note = coaching::comfortable_note(&find.values);
            drop(live);
            self.s.finder_note.set(note);
            self.end_find(Finder::Done);
        }
    }

    /// Moves the lesson to suit a hummed note.
    pub fn use_note(&self, note: i32) {
        self.stop_hearing();
        let (base, first, exact) = self.s.lesson.with(|l| coaching::place_starting_note(note, &l.intervals));
        batch(|| {
            self.s.base.set(base);
            self.s.placement.set(Some(Placement::Hum {
                note: note_name(f64::from(note)),
                exact,
                nearest: note_name(f64::from(first)),
            }));
            self.s.panel.set(Panel::None);
            self.s.result.set(None);
            self.s.stage.set(Stage::Ready);
        });
    }

    pub fn save_preferences(&self) {
        let prefs = Preferences {
            live_hints: self.s.hints.get(),
            base: self.s.base.get(),
            voice: self.s.voice.get(),
            gentle: self.s.gentle.get(),
            mode: self.s.mode.get(),
            lesson_id: Some(self.s.lesson.with(|l| l.id.clone())),
            locale: Some(crate::i18n::LOCALES[self.s.locale.get()].0.to_owned()),
            auto_update: self.s.auto_update.get(),
            font: self.s.font.get(),
        };
        if self.store.save_preferences(&prefs).is_err() {
            self.s.error.set("Your session is ready, but its settings could not be saved on this device.".into());
        }
    }

    pub fn unique_id() -> String {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        format!("import-{nanos}")
    }
}

fn untracked<T: Clone + 'static>(s: Signal<T>) -> T {
    remedy_ui::reactive::untrack(|| s.get())
}

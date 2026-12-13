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
use crate::coaching::{self, Kind, Mode, Phase, Sample, SingingResult};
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
    Progress,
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
    /// Put in the middle of the notes the person sings well.
    Fitted,
    /// Moved to the key the person sang the tune in.
    Key,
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
    recall: bool,
    /// How near the note counts as on it in this round.
    tolerance: f64,
    /// How much of the kept sound came before the round's clock started.
    take_from: usize,
    plan: Vec<Phase>,
    listener: Option<Listener>,
    started: Option<Instant>,
    last_tick: Instant,
    phase: Option<usize>,
    values: Vec<Sample>,
    /// The readings of the note being sung (seconds into its turn, pitch, whether it counts),
    /// and which turn that is. When the turn ends they become samples (`close_turn`).
    turn: Vec<(f64, f64, bool)>,
    turn_of: Option<(usize, Phase)>,
    /// The end of what she is already playing: its notes are one sound.
    listen_until: f64,
    tone: Option<Playback>,
    chime: Option<Playback>,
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
    /// The typeface's id in `look::FONTS`.
    pub font: Signal<String>,
    /// A song is being opened or analysed, or one is loaded in the open importer.
    pub importing: Signal<bool>,
    /// The next round is sung from memory: only the first note is played and no hints show.
    pub recall: Signal<bool>,
    /// That round is the day's look back at an earlier tune.
    pub review: Signal<bool>,
    /// The last round's sound is kept (in memory) so it can be played back.
    pub keep: Signal<bool>,
    pub has_take: Signal<bool>,
    /// The note the person's own hum rested on: where lessons start from.
    pub home: Signal<Option<i32>>,
    /// This round's feedback ends by saying the session has been a good length.
    pub enough: Signal<bool>,
    /// The page behind everything moves with the voice.
    pub living: Signal<bool>,
    /// How near the note counts as on it, in cents: it narrows as rounds land (`TOLERANCES`).
    pub tolerance: Signal<f64>,
    /// This round's feedback ends by saying the band has narrowed.
    pub closer: Signal<bool>,
    /// The day's look back is under way: one good round of its tune leads back.
    pub looking_back: Signal<bool>,
    /// The clips that introduce the round being taught, as they were chosen when it began.
    pub intro: Signal<Vec<String>>,
    /// The coach asked for shorter turns for this lesson (the person's own setting is `gentle`).
    pub eased: Signal<bool>,
    /// Where the voice is centred against the note being sung, in cents, while it sings.
    pub centre: Signal<Option<f64>>,
    /// The microphone has been opened once in this sitting, so its opening needs no words.
    pub mic_known: Signal<bool>,
    /// The day (the person's own) the look back was last sung or skipped.
    pub looked_back: Signal<String>,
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
    /// Where to go back to after a drill or the day's look back, innermost last.
    resume: RefCell<Vec<(Lesson, Mode, i32)>>,
    /// Seconds of rounds sung in this sitting, and whether its length has been remarked on.
    practised: Cell<f64>,
    said_enough: Cell<bool>,
    /// How far the person has moved tunes lower or higher themselves, in semitones: it is
    /// kept from one tune to the next.
    bias: Cell<i32>,
    /// What else has to stop when the app goes out of sight (the engine keeps one handler).
    pub leaving: RefCell<Vec<Rc<dyn Fn()>>>,
    /// The welcome has been spoken in this sitting.
    welcomed: Cell<bool>,
    /// The voice was switched off because a clip could not play, not by the person: not saved.
    pub voice_lost: Cell<bool>,
    pub marks: RefCell<StaveMarks>,
    /// The last round's singing turns over their notes, ready to play. Never saved.
    take: RefCell<Option<Vec<f32>>>,
}

/// What is written on the stave for the round on the page: a trace for each note (how far
/// through its turn, and how many semitones from the note), every pass of it; the reading last
/// written; whether a round was under way; and where a hum began (it is drawn around that).
#[derive(Default)]
pub struct StaveMarks {
    pub traces: Vec<Vec<(f32, f32)>>,
    pub last: Pitch,
    pub singing: bool,
    pub origin: Option<f64>,
}

/// The turn just sung becomes samples: the readings that count, each as the centre of the
/// voice around it (`coaching::centre_turn`). A hum or a slide is kept as it was heard, so a
/// jump stays a jump.
fn close_turn(p: &mut Practice) {
    let heard = std::mem::take(&mut p.turn);
    let Some((index, phase)) = p.turn_of.take() else { return };
    let free = p.lesson.free();
    let target = f64::from(phase.midi);
    // The note sung just before in the same breath, if there was one.
    let before = index
        .checked_sub(1)
        .and_then(|i| p.plan.get(i))
        .filter(|q| q.kind == Kind::Sing && !free)
        .map(|q| f64::from(q.midi));
    let counted: Vec<(f64, f64)> = if free {
        heard.iter().filter(|h| h.2).map(|h| (h.0, h.1)).collect()
    } else {
        coaching::centre_turn(&heard, target, before)
    };
    for (at, midi) in counted {
        p.values.push(Sample {
            cents: (midi - target) * 100.0,
            midi,
            // With no notes to tell apart, a free lesson's readings carry their turn.
            step: if free { index } else { phase.step },
            at,
        });
    }
}

fn now_seconds() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The person's clock (`coaching::Clock`): the window's time zone at any moment.
pub fn clock(ui: &Ui) -> impl Fn(i64) -> i32 + 'static {
    let ui = ui.clone();
    move |at| remedy_ui::reactive::untrack(|| ui.local_time_at(at).utc_offset)
}

/// Today, by the person's own calendar.
fn today(ui: &Ui) -> String {
    coaching::local_day(now_seconds(), &clock(ui))
}

impl Session {
    pub fn new(app: App, ui: Ui, store: Store, host: Option<Host>, locale: usize, prefs: &Preferences) -> Rc<Self> {
        let history = store.results();
        let songs = store.songs();
        let saved = prefs
            .lesson_id
            .as_deref()
            .and_then(|id| data::lesson(id).or_else(|| songs.iter().find(|l| l.id == id)))
            .unwrap_or_else(|| coaching::recommended_lesson(&history))
            .clone();
        // A new day (the person's own, from their midnight) starts by singing an earlier tune
        // from memory, then goes on where it was.
        let today = today(&ui);
        let review = coaching::review_due_on(&history, &today, &saved.id, &clock(&ui))
            .filter(|_| today != prefs.looked_back);
        let mut resume = Vec::new();
        let (lesson, mode) = match review {
            Some(due) => {
                resume.push((saved, prefs.mode, prefs.base));
                (due.clone(), Mode::Phrase)
            }
            None => (saved, prefs.mode),
        };
        let (min, max) = starting_bounds(&lesson.intervals);
        let placed = review
            .and_then(|due| coaching::sung_range(&history).map(|range| coaching::fit_to_range(&due.intervals, range)))
            .unwrap_or(prefs.base);
        let s = State {
            base: sig(placed.clamp(min, max.max(min))),
            voice: sig(prefs.voice),
            gentle: sig(prefs.gentle),
            hints: sig(prefs.live_hints),
            mode: sig(mode),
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
            font: sig(prefs.font.clone()),
            importing: sig(false),
            recall: sig(review.is_some()),
            review: sig(review.is_some()),
            keep: sig(prefs.keep_take),
            has_take: sig(false),
            home: sig(prefs.home),
            enough: sig(false),
            living: sig(prefs.living),
            tolerance: sig(prefs.tolerance),
            closer: sig(false),
            looking_back: sig(review.is_some()),
            intro: sig(Vec::new()),
            eased: sig(false),
            centre: sig(None),
            mic_known: sig(false),
            looked_back: sig(prefs.looked_back.clone()),
        };
        let updates = crate::update::Updates::new();
        Rc::new(Session {
            app,
            ui,
            s,
            store,
            host,
            updates,
            live: RefCell::default(),
            generation: Cell::new(0),
            resume: RefCell::new(resume),
            practised: Cell::new(0.0),
            said_enough: Cell::new(false),
            bias: Cell::new(0),
            leaving: RefCell::default(),
            welcomed: Cell::new(false),
            voice_lost: Cell::new(false),
            marks: RefCell::default(),
            take: RefCell::default(),
        })
    }

    /// The spoken clips (and their texts) that introduce the next round, in order: a welcome
    /// before the very first one, how a turn works during the first few, then the lesson's
    /// own. Tracked.
    pub fn intro_keys(&self) -> Vec<String> {
        if self.s.recall.get() {
            return vec![if self.s.review.get() { "review" } else { "recall" }.to_owned()];
        }
        let lesson = self.s.lesson.get();
        let free = lesson.free();
        // Rounds that had a note to copy: how a turn works is said until there have been two.
        let noted = self.s.history.with(|h| h.iter().filter(|r| r.accuracy.is_some()).count());
        let mut keys = Vec::new();
        if self.s.history.with(Vec::is_empty) && !self.welcomed.get() {
            keys.push("welcome".to_owned());
        }
        let echo = self.s.mode.get() == Mode::Echo;
        if noted < 2 && !free && echo {
            keys.push("howto".to_owned());
        }
        // A tune learned a note at a time and now sung in one go has its own few words; the
        // lesson's own were about taking it a note at a time.
        // And a lesson made to be sung as a phrase, taken a note at a time, has others.
        let own = free || (lesson.first_mode() == Mode::Echo) == echo || lesson.drill_of.is_some();
        keys.push(if own { lesson.voice_key() } else if echo { "onebyone" } else { "phrase" }.to_owned());
        keys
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

    /// The clips (and their texts) that answer a round, in order. Tracked.
    pub fn feedback_keys(&self, result: &SingingResult) -> Vec<&'static str> {
        let turn = self.s.history.with(Vec::len);
        let mut keys = self.s.lesson.with(|l| coaching::feedback(result, &l.intervals, turn));
        if self.s.closer.get() {
            keys.push("closer");
        }
        if self.s.enough.get() {
            keys.push("enough");
        }
        keys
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
            if untracked(self.s.stage) != Stage::Ready {
                self.s.stage.set(Stage::Paused);
            }
        });
    }

    /// The app went out of sight: nothing keeps playing or listening.
    pub fn leave(&self) {
        let stage = untracked(self.s.stage);
        let also: Vec<Rc<dyn Fn()>> = self.leaving.borrow().clone();
        for stop in also {
            stop();
        }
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
        self.s.hearing.set(false);
    }

    pub fn drop_take(&self) {
        self.take.borrow_mut().take();
        self.s.has_take.set(false);
    }

    /// Plays the last round back: the person's singing turns, each over its note. Pressed
    /// again while it plays, it stops.
    pub fn hear_take(self: &Rc<Self>) {
        if untracked(self.s.hearing) {
            self.stop_hearing();
            return;
        }
        let Some(take) = self.take.borrow().clone() else { return };
        self.stop_voice();
        if let Err(message) = self.hear(take) {
            self.s.error.set(message);
        }
    }

    pub fn begin(self: &Rc<Self>) {
        if untracked(self.s.stage) == Stage::Teaching || untracked(self.s.stage) == Stage::Practice || self.finding_now() {
            return;
        }
        self.silence();
        self.drop_take();
        self.s.enough.set(false);
        self.s.closer.set(false);
        let voice = untracked(self.s.voice);
        batch(|| {
            self.s.panel.set(Panel::None);
            self.s.result.set(None);
            self.s.error.set(String::new());
            self.s.stage.set(Stage::Teaching);
            self.s.speaking.set(voice);
        });
        // What introduces this round, spoken or only shown.
        let keys = remedy_ui::reactive::untrack(|| self.intro_keys());
        self.welcomed.set(true);
        self.s.intro.set(keys.clone());
        if voice {
            let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
            if let Err(message) = self.say(audio::speech(&keys), After::Teach) {
                // Carry on with the written instructions.
                self.voice_lost.set(true);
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
        self.s.lesson.with(|l| {
            let gentle = self.s.gentle.get() || self.s.eased.get();
            coaching::make_plan(l, self.s.base.get(), self.s.mode.get(), gentle, None, self.s.recall.get())
        })
    }

    fn start_practice(self: &Rc<Self>) {
        let generation = self.retire();
        let practice = remedy_ui::reactive::untrack(|| Practice {
            lesson: self.s.lesson.get(),
            base: self.s.base.get(),
            mode: self.s.mode.get(),
            gentle: self.s.gentle.get() || self.s.eased.get(),
            recall: self.s.recall.get(),
            tolerance: self.s.tolerance.get(),
            take_from: 0,
            plan: self.plan(),
            listener: None,
            started: None,
            last_tick: Instant::now(),
            phase: None,
            values: Vec::new(),
            turn: Vec::new(),
            turn_of: None,
            listen_until: -1.0,
            tone: None,
            chime: None,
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
            let listener = Listener::open(host, untracked(me.s.keep));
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
                After::Teach => self.fail(message),
                // The round is over or was never under way: say what went wrong and keep
                // what is on the page.
                After::Feedback | After::Preview | After::Hear => batch(|| {
                    self.s.speaking.set(false);
                    self.s.previewing.set(false);
                    self.s.hearing.set(false);
                    self.s.error.set(message);
                }),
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
                p.take_from = listener.kept();
                self.s.mic_known.set(true);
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
        let turn = current.filter(|c| coaching::can_measure(Some(c.1), seconds));
        if p.turn_of.map(|t| t.0) != turn.map(|c| c.0) {
            close_turn(p);
            p.turn_of = turn;
        }
        let mut centre = None;
        if let Some((_, phase)) = turn {
            for reading in readings.iter().filter(|r| r.hz > 0.0 && r.clarity >= 0.84) {
                p.turn.push((seconds - phase.start, midi_number(reading.hz), reading.scored));
            }
            // For the page, as it happens: where the voice is centred just now (the last six
            // readings, about one cycle of a vibrato), so the word on the page agrees with how
            // the note will be judged.
            let voiced_now = readings.last().is_some_and(|r| r.hz > 0.0 && r.clarity >= 0.84);
            let late: Vec<f64> = p.turn.iter().rev().take(6).map(|h| h.1).collect();
            if voiced_now && !late.is_empty() {
                centre = Some((late.iter().sum::<f64>() / late.len() as f64 - f64::from(phase.midi)) * 100.0);
            }
        }
        self.s.centre.set(centre);
        if let Some(last) = readings.last() {
            self.s.pitch.set(*last);
        }
        self.s.elapsed.set(seconds);
        let Some((index, phase)) = current else {
            drop(live);
            self.finish(seconds);
            return;
        };
        if p.phase == Some(index) {
            return;
        }
        p.phase = Some(index);
        let mut failed = None;
        if let Some(host) = &self.host {
            // The chime ends the beat of quiet before a turn: it is the note about to be sung
            // (before a hum, which has none, a tick), and it is over when the turn begins, so
            // the microphone cannot take it for the singer.
            let next = p.plan.get(index + 1).filter(|q| phase.kind == Kind::Settle && q.kind == Kind::Sing);
            if let Some(turn) = next {
                let quiet = (phase.end - seconds - 0.1).max(0.0);
                let mut sound = vec![0.0; (quiet * f64::from(audio::RATE)) as usize];
                sound.extend(audio::chime((p.lesson.kind != "hum").then_some(f64::from(turn.midi))));
                match Playback::start(host, sound) {
                    Ok(chime) => p.chime = Some(chime),
                    Err(e) => failed = Some(e),
                }
            }
            let tone = if phase.kind == Kind::Listen && phase.start >= p.listen_until - 1e-6 {
                if p.lesson.kind == "glide" {
                    // The coach's own slide: from the starting note up to the tune's top and back.
                    let top = p.lesson.intervals.iter().max().copied().unwrap_or(7);
                    p.listen_until = phase.end;
                    Some(audio::slide(f64::from(p.base), f64::from(p.base + top), (phase.end - seconds - 0.08).max(0.1)))
                } else {
                    // Everything she plays before the next turn, as one sound: a tune started
                    // note by note from this clock would have each note up to a tick late.
                    let run: Vec<Phase> = p.plan[index..]
                        .iter()
                        .copied()
                        .take_while(|q| matches!(q.kind, Kind::Listen | Kind::Rest))
                        .collect();
                    p.listen_until = run.last().map_or(phase.end, |q| q.end);
                    let notes: Vec<(f64, f64, f64)> = run
                        .iter()
                        .filter(|q| q.kind == Kind::Listen)
                        .map(|q| ((q.start - seconds).max(0.0), (q.end - q.start.max(seconds) - 0.08).max(0.1), f64::from(q.midi)))
                        .collect();
                    Some(audio::phrase(&notes))
                }
            } else {
                None
            };
            if let Some(tone) = tone {
                match Playback::start(host, tone) {
                    Ok(tone) => p.tone = Some(tone),
                    Err(e) => failed = Some(e),
                }
                // Making a long tune's sound takes a moment; it is not the clock stalling.
                p.last_tick = Instant::now();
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
        let Some(mut p) = self.live.borrow_mut().practice.take() else { return };
        close_turn(&mut p);
        let seconds = seconds.min(p.plan.last().map_or(0.0, |q| q.end));
        let mut result =
            coaching::summarize_within(&p.lesson, p.base, p.mode, p.gentle, &p.plan, seconds, &p.values, p.tolerance);
        result.recall = p.recall;
        result.date = Some(coaching::iso_date(now_seconds()));
        let take = p.listener.as_ref().map(Listener::take).filter(|t| !t.is_empty()).map(|take| {
            let from = p.take_from as f64 / f64::from(audio::RATE);
            let turns: Vec<(f64, f64, i32)> = p
                .plan
                .iter()
                .filter(|q| q.kind == Kind::Sing && q.start < seconds)
                .map(|q| (from + q.start, from + q.end.min(seconds), if p.lesson.free() { 0 } else { q.midi }))
                .collect();
            audio::take_review(&take, &turns)
        });
        drop(p);
        self.silence();
        let take = take.filter(|t| !t.is_empty() && coaching::heard_enough(&result));
        self.s.has_take.set(take.is_some());
        *self.take.borrow_mut() = take;
        self.complete(result);
    }

    /// Shows a round's result, keeps it when enough was heard, and speaks the feedback.
    pub fn complete(self: &Rc<Self>, result: SingingResult) {
        batch(|| {
            self.s.result.set(Some(result.clone()));
            self.s.stage.set(Stage::Feedback);
            self.s.review.set(false);
        });
        if coaching::heard_enough(&result) {
            self.s.history.update(|h| {
                h.insert(0, result.clone());
                h.truncate(MAX_RESULTS);
            });
            if self.s.history.with(|h| self.store.save_results(h)).is_err() {
                self.s.error.set("Your feedback is ready, but this device could not save the practice.".into());
            }
        }
        // A hum that rested on a note gives the lessons their starting place.
        if let Some(home) = result.home {
            self.s.home.set(Some(home));
            self.fit_base(home);
        }
        // The band narrows once rounds keep landing in it (and widens again if they stop).
        let band = untracked(self.s.tolerance);
        let next = self.s.history.with(|h| coaching::next_tolerance(h, band));
        if (next - band).abs() > 0.5 {
            self.s.tolerance.set(next);
            self.s.closer.set(next < band);
        }
        // A wish for lower or higher has done its work once a round at that key went well: from
        // then on the rounds sung there place the tunes, and counting the wish again would
        // keep moving them.
        if result.accuracy.unwrap_or(0.0) >= 75.0 {
            self.bias.set(0);
        }
        // After a quarter of an hour, once: that is a good session, and stopping is a choice.
        self.practised.set(self.practised.get() + result.seconds);
        // Eight minutes of rounds is about a quarter of an hour at the app.
        let long = self.practised.get() >= 8.0 * 60.0 && coaching::heard_enough(&result);
        if long && !self.said_enough.replace(true) {
            self.s.enough.set(true);
        }
        if untracked(self.s.voice) {
            let keys = remedy_ui::reactive::untrack(|| self.feedback_keys(&result));
            self.s.speaking.set(true);
            if let Err(message) = self.say(audio::speech(&keys), After::Feedback) {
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

    /// Puts a tune without a key of its own in the middle of the notes the person has sung
    /// well, as a teacher picks the key for the singer, and says so when that moves it.
    fn fit_to_voice(&self) {
        if self.s.lesson.with(|l| l.suggested_base.is_some()) {
            return;
        }
        if self.s.lesson.with(Lesson::free) {
            return;
        }
        let lesson = untracked(self.s.lesson);
        // A line of a song is placed as its whole verse is, so every line of one song is in
        // one key.
        let whole = lesson.song_id.as_ref().and_then(|song| {
            data::lessons().iter().find(|l| l.whole_song && l.song_id.as_ref() == Some(song))
        });
        let shape = whole.map_or(&lesson.intervals, |w| &w.intervals);
        let (low, high) = (shape.iter().min().copied().unwrap_or(0), shape.iter().max().copied().unwrap_or(0));
        let fitted = match (self.s.history.with(|h| coaching::sung_range(h)), untracked(self.s.home)) {
            (Some(range), _) => coaching::fit_to_range(shape, range),
            // Only a hum to go on: a single note is the hum; a tune sits from a little under
            // it upward, since a hum is near the bottom of where a voice is comfortable.
            (None, Some(home)) => home - if high > low { 2 + low } else { low },
            (None, None) => return,
        };
        // A step further out with each round sung well, then back: singing over a wider range
        // is what improves matching, so the comfortable middle is a start and not a fence. A
        // song keeps one key from line to line, so it is not moved about like this.
        let well = self.s.history.with(|h| h.iter().filter(|r| r.accuracy.unwrap_or(0.0) >= 75.0).count());
        let widen = if lesson.song_id.is_some() { 0 } else { [0, 1, -1, 2, -2][well % 5] };
        // (The verse's bounds, which hold for each of its lines.)
        let (min, max) = starting_bounds(shape);
        let base = (fitted + widen + self.bias.get()).clamp(min, max.max(min));
        if base != untracked(self.s.base) {
            self.s.base.set(base);
            self.s.placement.set(Some(Placement::Fitted));
        }
    }

    fn set_lesson(&self, lesson: Lesson, mode: Mode) {
        batch(|| {
            // Shorter turns asked for by the coach belong to the lesson they were asked in
            // (and to its drills).
            let same = |a: &Lesson, b: &Lesson| a.drill_of.as_ref().unwrap_or(&a.id) == b.drill_of.as_ref().unwrap_or(&b.id);
            if !self.s.lesson.with(|now| same(now, &lesson)) {
                self.s.eased.set(false);
            }
            self.s.lesson.set(lesson);
            self.s.mode.set(mode);
            self.fit_base(untracked(self.s.base));
        });
    }

    pub fn choose(&self, next: &Lesson) {
        self.stop();
        let mode = next.first_mode();
        self.resume.borrow_mut().clear();
        self.s.looking_back.set(false);
        self.drop_take();
        batch(|| {
            self.s.placement.set(None);
            self.s.panel.set(Panel::None);
            self.s.recall.set(false);
            self.s.review.set(false);
            if let Some(base) = next.suggested_base {
                self.s.base.set(base);
            }
            // Another line of the song being sung stays in the song's key.
            let same_song = next.song_id.is_some() && self.s.lesson.with(|l| l.song_id == next.song_id);
            self.set_lesson(next.clone(), mode);
            if !same_song {
                self.fit_to_voice();
            }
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
        if let Some(base) = self.s.lesson.with(|l| coaching::octave_adjustment(&result, &l.intervals)) {
            self.match_octave(base);
            return;
        }
        if key == "octave" || key == "no-signal" {
            // Opens the finder; one already open stays open.
            if untracked(self.s.panel) != Panel::Finder {
                self.open_panel(Panel::Finder);
            }
            return;
        }
        let lesson = untracked(self.s.lesson);
        let mode = untracked(self.s.mode);
        let recall = untracked(self.s.recall);
        // A hum that found its note and a slide that travelled are done; a flip on the way is
        // the voice changing gears, not something to repeat the round for.
        let great = matches!(key, "great" | "humfound" | "glidesmooth" | "glideflip") || self.stuck(&lesson, key);
        let drilling = lesson.drill_of.is_some();
        // (A whole verse is not asked for from memory: its lines were.)
        let tune = lesson.is_tune() && !lesson.free() && !lesson.whole_song && lesson.id != "song";
        self.s.recall.set(false);
        // A drill sung well leads back to its tune, and so does a tune sung well from memory
        // or, on the day's look back, sung well at all: the look back is one good round, not
        // the lesson over again.
        let looking_back = !drilling && untracked(self.s.looking_back);
        let back = if great && (drilling || recall || looking_back) { self.resume.borrow_mut().pop() } else { None };
        // The two notes that need care, when the round calls for a drill and the tune has one.
        let drill = (!drilling && (key == "note" || key == "leaps"))
            .then(|| match key {
                "note" => coaching::trouble_note(&result),
                _ => Some(coaching::widest_leap(&lesson.intervals) + 1),
            })
            .flatten()
            .and_then(|step| coaching::drill_for(&lesson, step));
        if let Some((parent, parent_mode, base)) = back {
            if !drilling {
                self.looked_back_today();
            }
            self.set_lesson(parent, parent_mode);
            self.fit_base(if drilling { untracked(self.s.base) } else { base });
        } else if let (true, Some(shift)) = (key == "key", coaching::key_shift(&result)) {
            // The right tune in another key: the tune goes to the singer, as far as it can.
            let before = untracked(self.s.base);
            self.fit_base(before + shift);
            if untracked(self.s.base) != before {
                self.s.placement.set(Some(Placement::Key));
            }
        } else if let Some(drill) = drill {
            // Part before whole, then back to the tune.
            self.resume.borrow_mut().push((lesson.clone(), mode, untracked(self.s.base)));
            self.set_lesson(drill, Mode::Echo);
        } else if great && lesson.id == "cool" {
            // The last lesson is an ending: nothing follows it, and its button says "again".
        } else if great && mode == Mode::Echo && lesson.intervals.len() > 1 && !recall && !lesson.free() {
            self.s.mode.set(Mode::Phrase);
        } else if great && tune && !recall && !drilling {
            // Sung well right after hearing it: now from memory, which is what shows it stayed.
            self.s.recall.set(true);
        } else if great && (lesson.whole_song || lesson.imported()) {
            // The song is learned: back to choosing one. The round is put away, so the button
            // that led here cannot be pressed again for it.
            self.reset_feedback();
            self.s.panel.set(if lesson.whole_song { Panel::Songbook } else { Panel::Importer });
            return;
        } else if great {
            let all = data::lessons();
            let next = all.iter().position(|l| l.id == lesson.id).map_or(0, |i| i + 1);
            let next = all[next.min(all.len() - 1)].clone();
            let mode = next.first_mode();
            // The next line of the same song stays in the song's key.
            let same_song = next.song_id.is_some() && next.song_id == lesson.song_id;
            self.set_lesson(next, mode);
            if !same_song {
                self.fit_to_voice();
            }
        } else if let (true, Some(song)) = (lesson.whole_song, &lesson.song_id) {
            if let Some(line) = coaching::song_line_to_review(song, &result.notes) {
                let base = untracked(self.s.base);
                self.set_lesson(line.clone(), Mode::Echo);
                // The line stays in the verse's key.
                self.fit_base(base);
                self.s.eased.set(true);
            }
        } else if key == "coverage" {
            batch(|| {
                self.s.mode.set(Mode::Echo);
                self.s.eased.set(true);
            });
        } else if matches!(key, "steady" | "sink" | "low" | "high") {
            // What helps is less to hold at once. From memory, hearing the tune again is the
            // help; otherwise a note at a time, and for a wavering or sinking note shorter
            // turns (for this lesson: the person's own setting is theirs).
            batch(|| {
                if !recall {
                    self.s.mode.set(Mode::Echo);
                }
                if matches!(key, "steady" | "sink") && !untracked(self.s.gentle) {
                    self.s.eased.set(true);
                }
            });
        }
        batch(|| {
            self.s.result.set(None);
            self.s.stage.set(Stage::Ready);
        });
        self.begin();
    }

    /// Leaves a drill for the tune it was cut from, or the day's look back for the lesson the
    /// person was on, without having to pass it.
    pub fn leave_drill(&self) {
        let drilling = untracked(self.s.lesson).drill_of.is_some();
        if !drilling && !untracked(self.s.looking_back) {
            return;
        }
        let Some((parent, mode, base)) = self.resume.borrow_mut().pop() else { return };
        self.stop_voice();
        self.drop_take();
        batch(|| {
            if !drilling {
                self.looked_back_today();
            }
            self.s.recall.set(false);
            self.s.review.set(false);
            self.set_lesson(parent, mode);
            self.fit_base(if drilling { untracked(self.s.base) } else { base });
            self.reset_feedback();
        });
    }

    /// The look back is over for today, sung or skipped.
    fn looked_back_today(&self) {
        self.s.looking_back.set(false);
        self.s.looked_back.set(today(&self.ui));
    }

    /// Moves the tune lower or higher at the person's own wish, which is kept for the tunes
    /// that follow.
    pub fn nudge(&self, by: i32) {
        let before = untracked(self.s.base);
        self.fit_base(before + by);
        self.bias.set((self.bias.get() + untracked(self.s.base) - before).clamp(-12, 12));
        self.reset_feedback();
    }

    /// A hum that keeps moving or a slide that stays short, three rounds running: the lessons go
    /// on rather than hold the person at the door. Tracked.
    fn stuck(&self, lesson: &Lesson, key: &str) -> bool {
        matches!(key, "humwander" | "glideshort")
            && self.s.history.with(|h| {
                h.iter().take(3).filter(|r| r.exercise == lesson.id && coaching::assessment(r) == key).count() == 3
            })
    }

    /// Whether the feedback's main button would do anything for this round beyond singing it
    /// again; when it would not, the button says "again". Tracked. It follows `next_step`.
    pub fn helps(&self, result: &SingingResult) -> bool {
        let lesson = self.s.lesson.get();
        let (phrase, recall) = (self.s.mode.get() == Mode::Phrase, self.s.recall.get());
        let eased = self.s.gentle.get() || self.s.eased.get();
        match coaching::assessment(result) {
            "great" => lesson.id != "cool" || self.s.looking_back.get(),
            "humfound" | "glidesmooth" | "glideflip" | "no-signal" | "octave" => true,
            key @ ("humwander" | "glideshort") => self.stuck(&lesson, key),
            "key" => {
                let (min, max) = starting_bounds(&lesson.intervals);
                let base = self.s.base.get();
                recall || coaching::key_shift(result).is_some_and(|shift| (base + shift).clamp(min, max.max(min)) != base)
            }
            "note" | "leaps" if lesson.drill_of.is_none() => true,
            // A verse that went wrong goes to its hardest line.
            _ if lesson.whole_song && lesson.song_id.is_some() => true,
            "coverage" => phrase || !eased,
            "low" | "high" => recall || phrase,
            "steady" | "sink" => recall || phrase || !eased,
            _ => recall,
        }
    }

    pub fn match_octave(self: &Rc<Self>, base: i32) {
        let moved = base - untracked(self.s.base);
        let lower = moved < 0;
        self.stop_voice();
        batch(|| {
            // Where the voice sits has moved with it, so the next lessons start there too.
            self.s.home.update(|home| *home = home.map(|h| (h + moved).clamp(36, 83)));
            for place in self.resume.borrow_mut().iter_mut() {
                place.2 = (place.2 + moved).clamp(36, 83);
            }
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
            let listener = Listener::open(host, false);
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
            if reading.scored {
                find.values.extend(note);
            }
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
            // A note found by humming is where the voice sits, whichever way it was found.
            self.bias.set(0);
            self.s.home.set(Some(note));
            // The lesson a drill or a look back leads back to moves with it.
            let moved = base - untracked(self.s.base);
            for place in self.resume.borrow_mut().iter_mut() {
                place.2 = (place.2 + moved).clamp(36, 83);
            }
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
        // During a drill or a look back, the place kept is the one they lead back to.
        // (All three are read whether or not they are used: this runs again only for the
        // signals it read the last time.)
        let now = (self.s.lesson.with(|l| l.id.clone()), self.s.mode.get(), self.s.base.get());
        let place = self.resume.borrow().first().map(|(lesson, mode, base)| (lesson.id.clone(), *mode, *base));
        let (lesson_id, mode, base) = place.unwrap_or(now);
        let prefs = Preferences {
            live_hints: self.s.hints.get(),
            base,
            voice: self.s.voice.get() || self.voice_lost.get(),
            gentle: self.s.gentle.get(),
            mode,
            keep_take: self.s.keep.get(),
            home: self.s.home.get(),
            living: self.s.living.get(),
            tolerance: self.s.tolerance.get(),
            looked_back: self.s.looked_back.get(),
            lesson_id: Some(lesson_id),
            locale: Some(crate::i18n::LOCALES[self.s.locale.get()].0.to_owned()),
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

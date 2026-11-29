//! The coaching logic against the shipped content, and the real app run headless with sound
//! hardware of the test's own.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use remedy_ui::a11y::Role;
use remedy_ui::core::Size;
use remedy_ui::input::{Key, KeyEvent};
use remedy_ui::devtools::audit;
use remedy_ui::playback::{AudioFormat, AudioInput, AudioOutput, Decoder, MediaError, MediaHost, MediaSource};
use remedy_ui::testing::TestApp;

use voice_remedy::coaching::{self, Kind, Mode, Sample};
use voice_remedy::data::{self, CONTENT};
use voice_remedy::i18n::{LOCALES, Tr};
use voice_remedy::pitch::{detect_pitch, frequency, note_name};
use voice_remedy::session::{Finder, Panel, Session, Stage};
use voice_remedy::song::{estimate_melody, imported_lesson, valid_saved};
use voice_remedy::store::{Preferences, Store};
use voice_remedy::{audio, config, look};

fn sine(hz: f64, rate: u32, seconds: f64) -> Vec<f32> {
    (0..(seconds * f64::from(rate)) as usize)
        .map(|i| (0.3 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin()) as f32)
        .collect()
}

#[test]
fn every_lesson_has_its_clip_and_a_plan() {
    assert!(CONTENT.lessons.len() > 40);
    for lesson in data::lessons() {
        assert!(audio::clip(lesson.voice_key()).is_ok(), "no clip for {}", lesson.id);
        let plan = coaching::make_plan(lesson, 60, Mode::Phrase, false, None);
        assert!(plan.windows(2).all(|w| w[0].end <= w[1].start + 1e-9), "{}", lesson.id);
    }
    for key in ["getready", "findoctave", "octavelower", "octavehigher", "great", "no-signal", "coverage"] {
        assert!(audio::clip(key).is_ok(), "{key}");
    }
}

#[test]
fn pitch_notes_and_scores() {
    for midi in [40.0, 60.0, 69.0, 81.0] {
        let found = detect_pitch(&sine(frequency(midi), 48_000, 0.05)[..2048], 48_000.0);
        assert!((found.hz / frequency(midi) - 1.0).abs() < 0.01, "{midi}: {}", found.hz);
    }
    assert_eq!(detect_pitch(&[0.0; 2048], 48_000.0).hz, 0.0);
    assert_eq!(note_name(60.0), "C4");

    let lesson = data::lesson("three").unwrap();
    let plan = coaching::make_plan(lesson, 60, Mode::Echo, false, None);
    let values = |cents: f64| -> Vec<Sample> {
        (0..300).map(|i| Sample { cents, midi: 60.0, step: i % lesson.intervals.len() }).collect()
    };
    let round = |cents| coaching::summarize_round(lesson, 60, Mode::Echo, false, &plan, 30.0, &values(cents));
    assert_eq!(coaching::assessment(&round(0.0)), "great");
    assert_eq!(coaching::assessment(&round(-80.0)), "low");
    assert_eq!(coaching::assessment(&round(80.0)), "high");
    assert_eq!(coaching::assessment(&round(-1200.0)), "octave");
    assert_eq!(coaching::octave_adjustment(&round(-1200.0), &lesson.intervals), Some(48));
    assert!(coaching::ready_for_next("three", &[round(0.0), round(0.0)]));
    assert_eq!(coaching::recommended_lesson(&[]).id, "match");
}

#[test]
fn a_hummed_section_becomes_a_saved_lesson() {
    let mut recording = sine(frequency(60.0), 16_000, 1.0);
    recording.extend(vec![0.0; 8_000]);
    recording.extend(sine(frequency(64.0), 16_000, 1.0));
    let estimate = estimate_melody(&recording, 16_000).unwrap();
    assert_eq!(estimate.notes.iter().map(|n| n.midi).collect::<Vec<_>>(), [60, 64]);
    let lesson = imported_lesson("import-1".into(), " Mine ", &estimate.notes, "la la", 75.0).unwrap();
    assert_eq!((lesson.title.as_str(), lesson.label.as_str()), ("Mine", "Your song · 1:15"));
    assert_eq!(lesson.phrase_breaks, Some(vec![0]));
    assert!(valid_saved(&lesson));
    assert!(imported_lesson("import-2".into(), "", &estimate.notes, "one", 0.0).is_err());

    let dir = std::env::temp_dir().join(format!("voice-remedy-store-{}", std::process::id()));
    let store = Store(Some(dir.clone()));
    store.save_songs(std::slice::from_ref(&lesson)).unwrap();
    assert_eq!(store.songs(), [lesson]);
    std::fs::write(dir.join("preferences.json"), r#"{"base":200,"voice":false}"#).unwrap();
    assert_eq!(store.preferences(), Preferences { voice: false, ..Preferences::default() });
    std::fs::write(dir.join("sessions.json"), r#"[{"bad":1}, 4]"#).unwrap();
    assert!(store.results().is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn wav_reading_refuses_what_is_not_pcm() {
    assert!(audio::wav(b"RIFF\0\0\0\0WAVEdata\xff\xff\xff\xff").is_none());
    assert!(audio::wav(b"not a wav").is_none());
    assert!(audio::clip("welcome").unwrap().len() > 48_000);
}

/// Speakers that hear everything at once, a microphone that hums the test's tone, and the
/// platform's decoders for opening songs.
struct FakeSound {
    tone: Arc<Tone>,
    decoder: Option<audio::Host>,
}

/// What the fake microphone hums: `hz`, or silence while `on` is false.
struct Tone {
    hz: AtomicU32,
    on: AtomicBool,
}

impl Tone {
    fn new(hz: f32) -> Arc<Tone> {
        Arc::new(Tone { hz: AtomicU32::new(hz.to_bits()), on: AtomicBool::new(true) })
    }
    fn set(&self, hz: f32, on: bool) {
        self.hz.store(hz.to_bits(), Ordering::Relaxed);
        self.on.store(on, Ordering::Relaxed);
    }
}

struct Speaker(u64);

impl AudioOutput for Speaker {
    fn format(&self) -> AudioFormat {
        AudioFormat::new(48_000, 1)
    }
    fn buffer(&self) -> Duration {
        Duration::from_millis(40)
    }
    fn room(&mut self) -> Result<usize, MediaError> {
        Ok(4_800)
    }
    fn write(&mut self, samples: &[f32]) -> Result<(), MediaError> {
        self.0 += samples.len() as u64;
        Ok(())
    }
    fn played(&mut self) -> Result<u64, MediaError> {
        Ok(self.0)
    }
    fn pause(&mut self) -> Result<(), MediaError> {
        Ok(())
    }
    fn resume(&mut self) -> Result<(), MediaError> {
        Ok(())
    }
    fn flush(&mut self) -> Result<(), MediaError> {
        Ok(())
    }
}

struct Hum {
    began: Instant,
    given: usize,
    phase: f64,
    tone: Arc<Tone>,
}

impl AudioInput for Hum {
    fn format(&self) -> AudioFormat {
        AudioFormat::new(48_000, 1)
    }
    fn period(&self) -> Duration {
        Duration::from_millis(10)
    }
    fn read(&mut self, into: &mut Vec<f32>) -> Result<usize, MediaError> {
        let due = (self.began.elapsed().as_secs_f64() * 48_000.0) as usize;
        let count = due.saturating_sub(self.given);
        let hz = f64::from(f32::from_bits(self.tone.hz.load(Ordering::Relaxed)));
        let gain = if self.tone.on.load(Ordering::Relaxed) { 0.3 } else { 0.0 };
        for _ in 0..count {
            self.phase = (self.phase + std::f64::consts::TAU * hz / 48_000.0) % std::f64::consts::TAU;
            into.push((gain * self.phase.sin()) as f32);
        }
        self.given = due;
        Ok(count)
    }
}

impl MediaHost for FakeSound {
    fn name(&self) -> &str {
        "test sound"
    }
    fn open(&self, source: &MediaSource) -> Result<Box<dyn Decoder>, MediaError> {
        match &self.decoder {
            Some(host) => host.open(source),
            None => Err(MediaError::Unsupported("no decoder in this test".into())),
        }
    }
    fn audio_output(&self, _: AudioFormat) -> Result<Box<dyn AudioOutput>, MediaError> {
        Ok(Box::new(Speaker(0)))
    }
    fn audio_input(&self, _: AudioFormat) -> Result<Box<dyn AudioInput>, MediaError> {
        Ok(Box::new(Hum { began: Instant::now(), given: 0, phase: 0.0, tone: self.tone.clone() }))
    }
}

type Slot = Rc<RefCell<Option<Rc<Session>>>>;

fn start() -> (TestApp, Rc<Session>) {
    let (test, x, _) = start_tuned();
    (test, x)
}

/// The app on fake sound whose hum the test tunes.
fn start_tuned() -> (TestApp, Rc<Session>, Arc<Tone>) {
    let slot: Slot = Rc::default();
    let given = slot.clone();
    let tone = Tone::new(440.0);
    let sound = Arc::new(FakeSound { tone: tone.clone(), decoder: remedy_ui::playback::platform_host().ok() });
    let mut test = TestApp::new(config(), move |app| {
        voice_remedy::open(app, Some(sound), move |x| *given.borrow_mut() = Some(x));
    });
    test.frames(2);
    let x = slot.borrow().clone().expect("the window opened");
    (test, x, tone)
}

/// Lets real time and the headless clock pass together until `done`.
fn wait(test: &mut TestApp, what: &str, done: impl Fn(&TestApp) -> bool) {
    for _ in 0..600 {
        if done(test) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        test.host().advance(Duration::from_millis(40));
        test.frames(1);
    }
    panic!("never happened: {what}\n{:?}", names(test));
}

fn names(test: &TestApp) -> Vec<String> {
    test.reader_view().into_iter().filter_map(|n| n.name).collect()
}

fn press(test: &mut TestApp, name: &str) {
    assert!(test.press(Role::Button, name), "no button {name}: {:?}", names(test));
    test.frames(2);
}

fn picture(test: &mut TestApp, file: &str) {
    let Some(dir) = std::env::var_os("APP_SHOTS") else { return };
    let window = test.runner().app().windows()[0].clone();
    let path = std::path::Path::new(&dir).join(file);
    std::fs::create_dir_all(&dir).unwrap();
    window.snapshot_png(move |png| std::fs::write(path, png.expect("a picture")).unwrap());
    test.frames(3);
}

fn clean(test: &TestApp, what: &str) {
    let problems = audit(&test.ui().unwrap());
    assert!(problems.is_empty(), "{what}: {problems:#?}");
}

/// The font setting: Remedy Sans UI by default, every Remedy face offered and bundled, the
/// choice applied at once to text and headings, saved, kept through a change of language, and
/// every face fitting at both sizes in English, German, Japanese and Russian.
#[test]
fn the_font_setting() {
    let (mut test, x) = start();
    let ui = test.ui().unwrap();
    let theme = ui.theme();
    assert_eq!(theme.families(false, false), ["Remedy Sans UI"]);
    assert_eq!(theme.families(false, true), ["Remedy Sans UI"], "headings and the caption too");
    let bundled = ui.font_families();
    for (_, family, _) in look::FONTS {
        assert!(bundled.iter().any(|f| f == family), "{family} is not bundled: {bundled:?}");
    }
    press(&mut test, "Adjust my session");
    let font = |test: &TestApp| test.node(Role::ComboBox, &Tr(x.s.locale).t("app.font")).and_then(|n| n.value);
    assert_eq!(font(&test).as_deref(), Some("Remedy Sans UI"));

    for (id, family, name) in look::FONTS {
        x.s.font.set(id.to_owned());
        test.frames(2);
        assert_eq!(test.ui().unwrap().theme().families(false, true).first().map(String::as_str), Some(family));
        assert_eq!(x.store.preferences().font, id, "saved for the next start");
        for code in ["en", "de", "ja", "ru"] {
            x.s.locale.set(voice_remedy::i18n::index_of(code).unwrap());
            test.frames(3);
            assert_eq!(font(&test).as_deref(), Some(name), "{code}: the choice survives the language");
            let tag = name.replace(' ', "").to_lowercase();
            pair(&mut test, &format!("font-{tag}-{code}"), None);
            let comfort = Tr(x.s.locale).t("app.comfort");
            pair(&mut test, &format!("font-{tag}-{code}-tools"), Some((Role::Group, comfort.as_str())));
            let label = Tr(x.s.locale).t("app.font");
            pair(&mut test, &format!("font-{tag}-{code}-settings"), Some((Role::ComboBox, label.as_str())));
        }
        x.s.locale.set(0);
        test.frames(2);
    }
    x.s.font.set("from-a-newer-version".into());
    test.frames(2);
    assert_eq!(test.ui().unwrap().theme().families(false, false), ["Remedy Sans UI"]);
}

#[test]
fn a_session_teaches_listens_and_pauses() {
    let (mut test, x) = start();
    picture(&mut test, "vr-home.png");
    clean(&test, "home");
    press(&mut test, "Start my lesson");
    // The spoken introduction plays out, then the microphone opens.
    wait(&mut test, "listening", |t| names(t).iter().any(|n| n.contains("Microphone on")));
    wait(&mut test, "a singing turn", |_| x.s.phase.get().is_some_and(|p| p.kind == coaching::Kind::Sing));
    wait(&mut test, "the hum is heard", |_| x.s.pitch.get().hz > 430.0);
    picture(&mut test, "vr-singing.png");
    clean(&test, "singing");
    press(&mut test, "Pause session");
    assert_eq!(x.s.stage.get(), Stage::Paused);
    assert!(names(&test).iter().any(|n| n.contains("Microphone off") || n.contains("mic")), "{:?}", names(&test));
}

#[test]
fn feedback_panels_and_every_language() {
    let (mut test, x) = start();
    x.s.voice.set(false);
    let lesson = x.s.lesson.get();
    let plan = x.plan();
    let values: Vec<Sample> = (0..100).map(|_| Sample { cents: -90.0, midi: 59.0, step: 0 }).collect();
    let result = coaching::summarize_round(&lesson, 60, Mode::Echo, false, &plan, 20.0, &values);
    x.complete(result);
    test.frames(3);
    picture(&mut test, "vr-feedback.png");
    assert_eq!(x.store.results().len(), 1);
    press(&mut test, "Help me with that");
    assert_eq!(x.s.stage.get(), Stage::Teaching);
    press(&mut test, "Pause session");

    press(&mut test, "Teach me a song");
    picture(&mut test, "vr-songbook.png");
    clean(&test, "songbook");
    press(&mut test, "Close songbook");
    press(&mut test, "Upload a song");
    clean(&test, "importer");
    press(&mut test, "Find my note and octave");
    clean(&test, "finder");
    press(&mut test, "Find my note");
    wait(&mut test, "a found note", |t| names(t).iter().any(|n| n.contains("A4")));

    // A narrow phone-sized window in every language: nothing leaves the window unnamed or cut.
    let id = test.host().window_ids()[0];
    test.host().user_resize(id, Size::new(360.0, 720.0));
    for (i, (code, _)) in LOCALES.iter().enumerate() {
        x.s.locale.set(i);
        test.frames(3);
        let start = Tr(x.s.locale).t("app.footer");
        assert!(names(&test).contains(&start), "{code}: footer not shown");
        clean(&test, code);
        if ["de", "ja"].contains(code) {
            picture(&mut test, &format!("vr-narrow-{code}.png"));
        }
    }
}

/// A verdict's name, the cents of its i-th sample, the note heard, and how many samples.
type Verdict = (&'static str, Box<dyn Fn(usize) -> f64>, f64, usize);

const SIZES: [(f32, f32); 2] = [(900.0, 880.0), (390.0, 800.0)];

fn resize(test: &mut TestApp, width: f32, height: f32) {
    let id = test.host().window_ids()[0];
    test.host().user_resize(id, Size::new(width, height));
    test.frames(3);
}

/// One picture per size of the state on screen, named as `tools/capture-old.mjs` names the
/// shipped app's, after the element named `at` is scrolled to the top; and the devtools audit
/// of that state at each size.
fn pair(test: &mut TestApp, state: &str, at: Option<(Role, &str)>) {
    for (width, height) in SIZES {
        resize(test, width, height);
        // To the end first, so a target above comes to the top as `scrollIntoView` puts it.
        let footer = |i| Tr(remedy_ui::reactive::Signal::new(i)).t("app.footer");
        if let Some(end) = (0..LOCALES.len()).find_map(|i| test.find(Role::Label, &footer(i))) {
            end.scroll_into_view();
            test.frames(2);
        }
        let target = at.map_or_else(|| test.find(Role::Group, "VoiceRemedy"), |(role, name)| test.find(role, name));
        target.unwrap_or_else(|| panic!("{state}: nothing named {at:?}: {:?}", names(test))).scroll_into_view();
        test.frames(3);
        clean(test, &format!("{state} at {width}"));
        picture(test, &format!("vr-new-{state}-{width}.png"));
    }
    resize(test, 900.0, 880.0);
}

fn result_of(lesson: &data::Lesson, cents: impl Fn(usize) -> f64, midi: f64, count: usize) -> coaching::SingingResult {
    let plan = coaching::make_plan(lesson, 60, Mode::Echo, false, None);
    let values: Vec<Sample> =
        (0..count).map(|i| Sample { cents: cents(i), midi, step: i % lesson.intervals.len() }).collect();
    coaching::summarize_round(lesson, 60, Mode::Echo, false, &plan, 30.0, &values)
}

fn wav(path: &std::path::Path, notes: &[(f64, f64)]) {
    let rate = 16_000u32;
    let mut samples: Vec<i16> = Vec::new();
    for &(midi, seconds) in notes {
        let hz = frequency(midi);
        let n = (seconds * f64::from(rate)) as usize;
        samples.extend((0..n).map(|i| {
            if midi > 0.0 { (0.3 * (std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin() * 32767.0) as i16 } else { 0 }
        }));
    }
    let data = (samples.len() * 2) as u32;
    let mut b: Vec<u8> = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for s in samples {
        b.extend(s.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

fn finder_is(x: &Session, state: Finder) -> bool {
    x.s.finder.get() == state
}

/// Every state of PARITY.md that can be driven, pictured beside the shipped app's, with the
/// devtools audit in each.
#[test]
fn parity_pictures() {
    let (mut test, x, tone) = start_tuned();
    let melody = data::lesson("melody").unwrap();
    let one = data::lesson("match").unwrap();
    pair(&mut test, "ready", None);
    for (state, head) in [("options", "Adjust my session"), ("how", "How to practise well"), ("about", "About")] {
        press(&mut test, head);
        pair(&mut test, &format!("open-{state}"), Some((Role::Button, head)));
        press(&mut test, head);
    }
    for (i, (code, _)) in LOCALES.iter().enumerate() {
        x.s.locale.set(i);
        test.frames(3);
        pair(&mut test, &format!("lang-{code}"), None);
    }
    x.s.locale.set(0);
    test.frames(3);

    // Teaching with the voice, then each practice phase on a lesson with words.
    x.choose(melody);
    test.frames(2);
    press(&mut test, "Start my lesson");
    pair(&mut test, "teaching-voice", None);
    for (width, height) in SIZES {
        resize(&mut test, width, height);
        for (name, kind) in [("listen", Kind::Listen), ("settle", Kind::Settle), ("sing", Kind::Sing), ("rest", Kind::Rest)] {
            wait(&mut test, name, |_| x.s.phase.get().is_some_and(|p| p.kind == kind));
            clean(&test, name);
            picture(&mut test, &format!("vr-new-practice-{name}-{width}.png"));
        }
    }
    resize(&mut test, 900.0, 880.0);
    press(&mut test, "Pause session");
    pair(&mut test, "paused", None);

    // Without the voice, the microphone opening, and a preview.
    x.s.voice.set(false);
    x.choose(melody);
    test.frames(2);
    press(&mut test, "Start my lesson");
    pair(&mut test, "teaching-silent", None);
    test.host().permissions_answer_later(true);
    press(&mut test, "I’m ready to sing");
    pair(&mut test, "practice-opening", None);
    press(&mut test, "Pause session");
    test.host().permissions_answer_later(false);
    press(&mut test, "Hear the melody");
    assert!(x.s.previewing.get());
    pair(&mut test, "previewing", None);
    press(&mut test, "Stop melody");
    assert!(!x.s.previewing.get() && x.s.stage.get() == Stage::Paused, "stopping a preview keeps the session");

    // Feedback for each verdict, on the one-note lesson.
    x.choose(one);
    let verdicts: [Verdict; 7] = [
        ("great", Box::new(|_| 0.0), 60.0, 100),
        ("low", Box::new(|_| -80.0), 59.2, 100),
        ("high", Box::new(|_| 80.0), 60.8, 100),
        ("steady", Box::new(|i| [-60.0, 0.0, 60.0][i % 3]), 60.0, 99),
        ("coverage", Box::new(|_| 0.0), 60.0, 30),
        ("octave", Box::new(|_| -1200.0), 48.0, 100),
        ("no-signal", Box::new(|_| 0.0), 60.0, 5),
    ];
    for (name, cents, midi, count) in verdicts {
        let result = result_of(one, cents, midi, count);
        assert_eq!(coaching::assessment(&result), name, "the {name} round");
        x.s.voice.set(name == "great");
        x.complete(result);
        test.frames(3);
        if name == "great" {
            pair(&mut test, "feedback-speaking", None);
            press(&mut test, "Stop coach voice");
        }
        pair(&mut test, &format!("feedback-{name}"), None);
        if name == "octave" {
            press(&mut test, "Match my octave");
            pair(&mut test, "placement-moved", None);
            press(&mut test, "Pause session");
            x.choose(one);
        }
    }
    x.s.voice.set(false);
    x.choose(one);
    test.frames(2);

    // The note finder's five states.
    let finder = Some((Role::Heading(2), "Find your note and octave."));
    press(&mut test, "Find my note and octave");
    pair(&mut test, "finder-ready", finder);
    test.host().permissions_answer_later(true);
    press(&mut test, "Find my note");
    pair(&mut test, "finder-opening", finder);
    press(&mut test, "Cancel note finder");
    test.host().permissions_answer_later(false);
    press(&mut test, "Find my note");
    wait(&mut test, "finder listening", |_| finder_is(&x, Finder::Listening));
    for (width, height) in [(390.0, 800.0), (900.0, 880.0)] {
        resize(&mut test, width, height);
        test.find(Role::Heading(2), "Find your note and octave.").unwrap().scroll_into_view();
        test.frames(3);
        clean(&test, "finder listening");
        picture(&mut test, &format!("vr-new-finder-listening-{width}.png"));
    }
    wait(&mut test, "a found note", |_| finder_is(&x, Finder::Done));
    pair(&mut test, "finder-done", finder);
    press(&mut test, "Use A4");
    pair(&mut test, "placement-hum", None);
    press(&mut test, "Find my note and octave");
    tone.set(440.0, false);
    press(&mut test, "Find my note");
    wait(&mut test, "no note", |_| finder_is(&x, Finder::Done));
    assert_eq!(x.s.finder_note.get(), None);
    pair(&mut test, "finder-retry", finder);
    tone.set(440.0, true);
    x.s.voice.set(true);
    press(&mut test, "Try the hum again");
    pair(&mut test, "finder-explaining", finder);
    press(&mut test, "Cancel note finder");
    x.s.voice.set(false);
    press(&mut test, "Close note finder");

    // The songbook: progress marks, a search and nothing found.
    let done = |id: &str| result_of(data::lesson(id).unwrap(), |_| 0.0, 60.0, 60);
    x.s.history.set(vec![done("mary-1"), done("mary-2"), done("twinkle-whole")]);
    let book = Some((Role::Heading(2), "Sing a familiar song"));
    press(&mut test, "Teach me a song");
    pair(&mut test, "songbook", book);
    assert!(names(&test).iter().any(|n| n.starts_with("Continue ")), "{:?}", names(&test));
    assert!(names(&test).iter().any(|n| n.ends_with("· previously practised")));
    test.find(Role::SearchInput, "Find a song").unwrap().focus();
    test.type_text("twin");
    test.frames(2);
    assert!(names(&test).contains(&"1 song found".to_string()), "{:?}", names(&test));
    pair(&mut test, "songbook-search", book);
    test.type_text("zzzz");
    test.frames(2);
    pair(&mut test, "songbook-empty", book);
    press(&mut test, "Show all songs");
    press(&mut test, "Close songbook");

    // The importer: empty, too short, loaded, estimated, edited, refused.
    let dir = std::env::temp_dir().join(format!("vr-parity-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (short, hum) = (dir.join("short.wav"), dir.join("My hum.wav"));
    wav(&short, &[(60.0, 0.5)]);
    wav(&hum, &[(60.0, 1.0), (0.0, 0.3), (64.0, 1.0), (0.0, 0.3), (67.0, 1.0), (0.0, 0.4)]);
    let panel = Some((Role::Heading(2), "Teach me my song"));
    press(&mut test, "Upload a song");
    pair(&mut test, "importer", panel);
    test.host().answer_dialog(vec![short]);
    press(&mut test, "Choose a song");
    wait(&mut test, "the length is refused", |t| names(t).iter().any(|n| n.starts_with("Choose a song between")));
    pair(&mut test, "importer-error-duration", panel);
    test.host().answer_dialog(vec![hum]);
    press(&mut test, "Choose a song");
    wait(&mut test, "loaded", |t| t.find(Role::Button, "Find the melody").is_some());
    pair(&mut test, "importer-loaded", panel);
    // A change of language keeps the loaded song.
    x.s.locale.set(3);
    test.frames(3);
    x.s.locale.set(0);
    test.frames(3);
    assert!(test.find(Role::Button, "Find the melody").is_some(), "the song survived a change of language");
    press(&mut test, "Find the melody");
    wait(&mut test, "notes", |t| t.find(Role::Button, "Remove note 1").is_some());
    pair(&mut test, "importer-notes", panel);
    press(&mut test, "Remove note 2");
    press(&mut test, "Add a note");
    pair(&mut test, "importer-edited", panel);
    test.find(Role::TextInput, "Optional words · one word or syllable per note").unwrap().focus();
    test.type_text("la");
    press(&mut test, "Teach me this melody");
    wait(&mut test, "refused", |t| names(t).iter().any(|n| n.starts_with("Use one word or syllable")));
    pair(&mut test, "importer-error", panel);
    press(&mut test, "Close");
    std::fs::remove_dir_all(&dir).unwrap();

    // The microphone declined, and settings that cannot be saved.
    x.choose(one);
    test.frames(2);
    test.host().answer_permission(false);
    press(&mut test, "Start my lesson");
    press(&mut test, "I’m ready to sing");
    wait(&mut test, "declined", |t| names(t).iter().any(|n| n.starts_with("Microphone access was declined")));
    pair(&mut test, "mic-error", None);
    let folder = x.store.0.clone().expect("a data folder");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, b"not a folder").unwrap();
    press(&mut test, "A little higher");
    wait(&mut test, "not saved", |t| names(t).iter().any(|n| n.starts_with("Your session is ready, but")));
    pair(&mut test, "storage-error", None);
    std::fs::remove_file(&folder).unwrap();
}

fn disabled(test: &TestApp, role: Role, name: &str) -> bool {
    test.node(role, name).unwrap_or_else(|| panic!("no {name}: {:?}", names(test))).states.contains(&"disabled")
}

fn gone(test: &TestApp, name: &str) -> bool {
    !names(test).iter().any(|n| n == name)
}

/// What is enabled, hidden, announced and reachable follows the shipped app's rules.
#[test]
fn enable_rules_and_the_keyboard() {
    let (mut test, x) = start();
    x.s.voice.set(false);
    let one = data::lesson("match").unwrap();
    x.choose(one);
    test.frames(2);
    // The starting note's bounds disable lower and higher at the ends.
    let (min, max) = voice_remedy::song::starting_bounds(&one.intervals);
    x.s.base.set(min);
    test.frames(2);
    assert!(disabled(&test, Role::Button, "A little lower") && !disabled(&test, Role::Button, "A little higher"));
    x.s.base.set(max);
    test.frames(2);
    assert!(disabled(&test, Role::Button, "A little higher"));
    x.s.base.set(60);
    test.frames(2);

    // Tab reaches the voice button, the lesson, the requests and the settings, in order.
    let mut seen = Vec::new();
    for _ in 0..40 {
        test.key(KeyEvent::press(Key::Tab));
        if let Some(n) = test.reader_view().into_iter().find(|n| n.focused).and_then(|n| n.name) {
            seen.push(n);
        }
    }
    let at = |name: &str| seen.iter().position(|n| n == name).unwrap_or_else(|| panic!("Tab never reached {name}: {seen:?}"));
    assert!(at("Turn voice on") < at("Start my lesson"));
    assert!(at("Start my lesson") < at("Hear the melody"));
    assert!(at("Hear the melody") < at("I’m new to singing"));
    assert!(at("Find my note and octave") < at("Adjust my session"));
    assert!(at("Adjust my session") < at("About"));

    // While the coach is busy the voice button and settings are disabled, and the tools and
    // requests hidden.
    press(&mut test, "Adjust my session");
    press(&mut test, "Start my lesson");
    assert_eq!(x.s.stage.get(), Stage::Teaching);
    assert!(disabled(&test, Role::Button, "Turn voice on"));
    assert!(disabled(&test, Role::ComboBox, "Language") && disabled(&test, Role::Check, "Shorter singing turns"));
    assert!(disabled(&test, Role::ComboBox, "Font"));
    assert!(gone(&test, "Hear the melody") && gone(&test, "Teach me a song"));
    press(&mut test, "Pause session");
    assert!(!disabled(&test, Role::ComboBox, "Language") && !disabled(&test, Role::ComboBox, "Font"));

    // The caption is announced while the voice is off, and not while it would speak.
    let live = |test: &TestApp| {
        test.reader_view()
            .into_iter()
            .find(|n| n.name.as_deref().is_some_and(|t| t.starts_with("We can take a break")))
            .map(|n| n.live)
    };
    assert_eq!(live(&test), Some(remedy_ui::a11y::Live::Polite));
    x.s.voice.set(true);
    test.frames(2);
    assert_eq!(live(&test), Some(remedy_ui::a11y::Live::Off));
    x.s.voice.set(false);

    // "Help me find my note" opens the finder, and leaves it open when it already is.
    press(&mut test, "Find my note and octave");
    x.complete(result_of(one, |_| 0.0, 60.0, 5));
    test.frames(2);
    press(&mut test, "Help me find my note");
    assert_eq!(x.s.panel.get(), Panel::Finder);

    // Out of sight: the finder stops listening and goes back to ready.
    press(&mut test, "Find my note");
    assert!(x.finding());
    x.leave();
    test.frames(2);
    assert!(!x.finding() && x.s.panel.get() == Panel::Finder);
}

/// Percentages as the shipped app's `Intl.NumberFormat` wrote them.
#[test]
fn percents_by_language() {
    let locale = remedy_ui::reactive::Signal::new(0);
    let tr = Tr(locale);
    let mut got = Vec::new();
    for i in 0..LOCALES.len() {
        locale.set(i);
        got.push(tr.percent(75.4));
    }
    assert_eq!(got, ["75%", "75\u{a0}%", "75\u{202f}%", "75\u{a0}%", "75%", "75%", "75\u{a0}%", "75%", "75%", "75%", "75%"]);
}

/// The platform's own decoders, playing nothing: a WAV and an MP3 become a song whose
/// melody is found.
#[test]
fn platform_audio_decodes_real_files() {
    let host = remedy_ui::playback::platform_host().unwrap_or_else(|e| panic!("no platform media host: {e}"));
    // Whether this machine has sound devices; nothing is written to either.
    let format = AudioFormat::new(48_000, 1);
    let output = host.audio_output(format).map(|_| "yes".to_owned()).unwrap_or_else(|e| format!("no ({e})"));
    let input = host.audio_input(format).map(|_| "yes".to_owned()).unwrap_or_else(|e| format!("no ({e})"));
    eprintln!("platform host {}: output device {output}, input device {input}", host.name());

    let dir = std::env::temp_dir().join(format!("vr-platform-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hum.wav");
    wav(&path, &[(60.0, 1.0), (0.0, 0.3), (64.0, 1.0), (0.0, 0.3), (67.0, 1.0), (0.0, 0.3)]);
    let mp3 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hum.mp3");
    for file in [path.as_path(), mp3.as_path()] {
        let song = audio::load_song(&host, file, &|| false).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        assert!((3.8..4.1).contains(&song.seconds()), "{}: {} s", file.display(), song.seconds());
        let estimate = estimate_melody(&song.section(0.0, song.seconds()), audio::SONG_RATE).unwrap();
        let notes: Vec<i32> = estimate.notes.iter().map(|n| n.midi).collect();
        assert_eq!(notes, [60, 64, 67], "{}", file.display());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

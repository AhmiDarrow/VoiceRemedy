//! The coaching logic against the shipped content, and the real app run headless with sound
//! hardware of the test's own.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use remedy_ui::a11y::Role;
use remedy_ui::core::Size;
use remedy_ui::devtools::audit;
use remedy_ui::playback::{AudioFormat, AudioInput, AudioOutput, Decoder, MediaError, MediaHost, MediaSource};
use remedy_ui::testing::TestApp;

use voice_remedy::coaching::{self, Mode, Sample};
use voice_remedy::data::{self, CONTENT};
use voice_remedy::i18n::{LOCALES, Tr};
use voice_remedy::pitch::{detect_pitch, frequency, note_name};
use voice_remedy::session::{Session, Stage};
use voice_remedy::song::{estimate_melody, imported_lesson, valid_saved};
use voice_remedy::store::{Preferences, Store};
use voice_remedy::{audio, config};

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

/// Speakers that hear everything at once, and a microphone that hums an A.
struct FakeSound;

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

struct Hum(Instant, usize);

impl AudioInput for Hum {
    fn format(&self) -> AudioFormat {
        AudioFormat::new(48_000, 1)
    }
    fn period(&self) -> Duration {
        Duration::from_millis(10)
    }
    fn read(&mut self, into: &mut Vec<f32>) -> Result<usize, MediaError> {
        let due = (self.0.elapsed().as_secs_f64() * 48_000.0) as usize;
        let count = due.saturating_sub(self.1);
        into.extend((self.1..due).map(|i| (0.3 * (std::f64::consts::TAU * 440.0 * i as f64 / 48_000.0).sin()) as f32));
        self.1 = due;
        Ok(count)
    }
}

impl MediaHost for FakeSound {
    fn name(&self) -> &str {
        "test sound"
    }
    fn open(&self, _: &MediaSource) -> Result<Box<dyn Decoder>, MediaError> {
        Err(MediaError::Unsupported("no decoder in this test".into()))
    }
    fn audio_output(&self, _: AudioFormat) -> Result<Box<dyn AudioOutput>, MediaError> {
        Ok(Box::new(Speaker(0)))
    }
    fn audio_input(&self, _: AudioFormat) -> Result<Box<dyn AudioInput>, MediaError> {
        Ok(Box::new(Hum(Instant::now(), 0)))
    }
}

type Slot = Rc<RefCell<Option<Rc<Session>>>>;

fn start() -> (TestApp, Rc<Session>) {
    let slot: Slot = Rc::default();
    let given = slot.clone();
    let mut test = TestApp::new(config(), move |app| {
        voice_remedy::open(app, Some(Arc::new(FakeSound)), move |x| *given.borrow_mut() = Some(x));
    });
    test.frames(2);
    let x = slot.borrow().clone().expect("the window opened");
    (test, x)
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

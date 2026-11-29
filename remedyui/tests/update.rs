//! The updater: its key, its trust, its timing, its words, and the rule that it never cuts
//! off a lesson. Signatures here use a throwaway key made by the test, never the release key.

use std::cell::RefCell;
use std::io::Cursor;
use std::rc::Rc;
use std::time::Duration;

use remedy_ui::a11y::Role;
use remedy_ui::testing::TestApp;
use remedy_ui::update::{self as up, Release, UpdateState};

use voice_remedy::i18n::{LOCALES, Tr};
use voice_remedy::session::{Panel, Session, Stage};
use voice_remedy::update::{self, EVERY, FEED, PUBLIC_KEY, config, config_with, describe_state, next_check};
use voice_remedy::{config as app_config, open};

#[test]
fn the_built_in_key_is_pack_update_pub() {
    let file = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/pack/update.pub")).unwrap();
    let key = file.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.starts_with("untrusted"));
    assert_eq!(PUBLIC_KEY, key, "the program carries pack/update.pub");
    let config = config().expect("a build with the key offers updates");
    assert!(matches!(config.trust, up::Trust::Minisign(ref k) if Some(k.as_str()) == PUBLIC_KEY));
    assert!(matches!(config.feed, up::Feed::Json(ref url) if url == FEED));
}

#[test]
fn failed_checks_back_off() {
    assert_eq!(next_check(0), Duration::from_secs(4 * 3600));
    assert_eq!(next_check(1), Duration::from_secs(15 * 60));
    assert_eq!(next_check(2), Duration::from_secs(30 * 60));
    assert_eq!(next_check(5), EVERY);
    assert_eq!(next_check(40), EVERY);
    assert_eq!(update::FIRST_CHECK, Duration::from_secs(20));
}

#[test]
fn only_downloads_signed_with_the_update_key_are_trusted() {
    let ours = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let theirs = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let config = config_with(&ours.pk.to_base64()).unwrap();
    let setup = b"VoiceRemedy setup".to_vec();
    let signed = |key: &minisign::KeyPair, bytes: &[u8]| {
        let mut release = Release::new("9.9.9", "https://example.com/VoiceRemedy_9.9.9_x64-setup.exe");
        release.signature = minisign::sign(Some(&key.pk), &key.sk, Cursor::new(bytes), None, None).unwrap().into_string();
        release
    };
    assert!(up::verify(&config, &signed(&ours, &setup), &setup).is_ok(), "our own signature");
    assert!(up::verify(&config, &signed(&ours, &setup), b"VoiceRemedy setup, changed").is_err(), "changed bytes");
    assert!(up::verify(&config, &signed(&theirs, &setup), &setup).is_err(), "another key");
    let mut unsigned = signed(&ours, &setup);
    unsigned.signature = "not a signature".into();
    assert!(up::verify(&config, &unsigned, &setup).is_err(), "no signature");
}

#[test]
fn every_language_has_the_updater_words() {
    let locale = remedy_ui::reactive::Signal::new(0);
    let tr = Tr(locale);
    let keys = ["update.check", "update.auto", "update.unavailable", "update.install", "update.progress", "update.allowInstalls"];
    let english: Vec<String> = keys.iter().map(|k| tr.t(k)).collect();
    for (i, (code, _)) in LOCALES.iter().enumerate() {
        locale.set(i);
        for (key, en) in keys.iter().zip(&english) {
            let text = tr.t(key);
            assert!(!text.starts_with("update."), "{code}: {key} missing");
            assert!(i == 0 || &text != en, "{code}: {key} is untranslated");
        }
        let states = [
            UpdateState::Checking,
            UpdateState::UpToDate,
            UpdateState::Available(Release::new("v2.0.0", "https://example.com/x")),
            UpdateState::Downloading(Some(0.5)),
            UpdateState::Downloading(None),
            UpdateState::Ready,
            UpdateState::Failed("network down".into()),
        ];
        for state in &states {
            let text = describe_state(state, tr);
            assert!(!text.is_empty() && !text.contains('{') && !text.starts_with("update."), "{code}: {state:?}: {text}");
        }
        assert!(describe_state(&states[2], tr).contains("2.0.0"), "{code}");
        assert!(describe_state(&states[6], tr).contains("network down"), "{code}");
    }
}

fn start() -> (TestApp, Rc<Session>) {
    let slot: Rc<RefCell<Option<Rc<Session>>>> = Rc::default();
    let given = slot.clone();
    let mut test = TestApp::new(app_config(), move |app| open(app, None, move |x| *given.borrow_mut() = Some(x)));
    test.frames(2);
    let x = slot.borrow().clone().expect("open");
    (test, x)
}

fn names(test: &TestApp) -> Vec<String> {
    test.reader_view().into_iter().filter_map(|n| n.name).collect()
}

#[test]
fn about_offers_the_check_and_full_auto_on_by_default() {
    let (mut test, x) = start();
    assert!(x.s.auto_update.get(), "full automatic install is on by default");
    assert!(test.press(Role::Button, "About"));
    test.frames(2);
    assert!(test.find(Role::Button, "Check for updates").is_some(), "{:?}", names(&test));
    let auto = test.node(Role::Check, "Install updates automatically").expect("the setting");
    assert!(auto.states.contains(&"checked"));
    assert!(test.press(Role::Check, "Install updates automatically"));
    test.frames(2);
    assert!(!x.s.auto_update.get());
    assert!(!x.store.preferences().auto_update, "the setting is saved");

    // The banner and About follow the updater's state, in the chosen language.
    x.updates.state.set(UpdateState::Available(Release::new("1.2.0", "https://example.com/x")));
    test.frames(2);
    assert!(names(&test).iter().any(|n| n == "Version 1.2.0 is available."), "{:?}", names(&test));
    assert!(test.find(Role::Button, "Install").is_some());
    x.s.locale.set(3);
    test.frames(3);
    assert!(names(&test).iter().any(|n| n == "Version 1.2.0 ist verfügbar."), "{:?}", names(&test));
}

#[test]
fn an_update_never_cuts_off_practice_sound_or_an_import() {
    let (mut test, x) = start();
    assert!(x.safe_to_restart());
    x.s.voice.set(false);
    x.begin();
    test.frames(2);
    assert_eq!(x.s.stage.get(), Stage::Teaching);
    assert!(!x.safe_to_restart(), "a lesson");
    x.stop();
    assert!(x.safe_to_restart());
    x.s.previewing.set(true);
    assert!(!x.safe_to_restart(), "a preview");
    x.s.previewing.set(false);
    x.s.hearing.set(true);
    assert!(!x.safe_to_restart(), "a sound");
    x.s.hearing.set(false);
    x.s.importing.set(true);
    assert!(!x.safe_to_restart(), "a song import");
    x.s.importing.set(false);
    x.s.finder.set(voice_remedy::session::Finder::Listening);
    assert!(!x.safe_to_restart(), "the microphone");
    x.s.finder.set(voice_remedy::session::Finder::Ready);
    // Ready with nothing safe to do waits rather than installing.
    x.s.panel.set(Panel::None);
    x.updates.state.set(UpdateState::Ready);
    update::install_when_safe(&x);
    assert_eq!(x.updates.state.get(), UpdateState::Ready, "nothing downloaded: nothing run");
}

//! The updater: its key, its trust, its timing, its words, and the rule that it never cuts
//! off a lesson. Signatures here use a throwaway key made by the test, never the release key.

use std::cell::RefCell;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use remedy_ui::a11y::Role;
use remedy_ui::testing::TestApp;
use remedy_ui::update::{self as up, Feed, Release, UpdateConfig, UpdateState};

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
        release.signature = minisign::sign(Some(&key.pk), &key.sk, Cursor::new(bytes), Some("version:9.9.9"), None).unwrap().into_string();
        release
    };
    assert!(up::verify(&config, &signed(&ours, &setup), &setup).is_ok(), "our own signature");
    let mut renamed = signed(&ours, &setup);
    renamed.version = "9.9.10".into();
    assert!(up::verify(&config, &renamed, &setup).is_err(), "a signature for another version");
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
    let keys = [
        "update.check",
        "update.unavailable",
        "update.install",
        "update.cancel",
        "update.retry",
        "update.progress",
        "update.allowInstalls",
    ];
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
fn about_offers_the_check_and_update_and_no_automatic_install() {
    let (mut test, x) = start();
    assert!(test.press(Role::Button, "About"));
    test.frames(2);
    assert!(test.find(Role::Button, "Check for updates").is_some(), "{:?}", names(&test));
    assert!(test.find(Role::Check, "Install updates automatically").is_none(), "the setting is gone");
    assert!(test.find(Role::Button, "Update").is_none(), "nothing to update to yet");

    // The banner and About follow the updater's state, in the chosen language.
    x.updates.state.set(UpdateState::Available(Release::new("1.2.0", "https://example.com/x")));
    test.frames(2);
    assert!(names(&test).iter().any(|n| n == "Version 1.2.0 is available."), "{:?}", names(&test));
    assert!(test.find(Role::Button, "Update").is_some());
    x.s.locale.set(3);
    test.frames(3);
    assert!(names(&test).iter().any(|n| n == "Version 1.2.0 ist verfügbar."), "{:?}", names(&test));
    assert!(test.find(Role::Button, "Aktualisieren").is_some(), "{:?}", names(&test));
}

#[test]
fn saved_preferences_from_before_still_load() {
    let dir = std::env::temp_dir().join(format!("voice-remedy-old-prefs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // Written while "Install updates automatically" existed.
    std::fs::write(dir.join("preferences.json"), r#"{"autoUpdate":false,"base":50,"gentle":true}"#).unwrap();
    let prefs = voice_remedy::store::Store(Some(dir.clone())).preferences();
    assert_eq!((prefs.base, prefs.gentle), (50, true));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn setup_runs_silently_and_reopens_the_app() {
    for arg in ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/CLOSEAPPLICATIONS", "/CURRENTUSER"] {
        assert!(update::INSTALLER_ARGS.contains(&arg), "{arg}");
    }
    // cargo-remedy then leaves `skipifsilent` off Setup's launch entry: a silent Setup reopens
    // the app.
    let toml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/remedy.toml")).unwrap();
    assert!(toml.lines().any(|l| l.trim() == "relaunch_after_update = true"));
}

/// A tiny HTTP server: routes are `(path, body)`; `{base}` in a body becomes its address. It
/// keeps the paths asked for.
fn serve(routes: Vec<(&'static str, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let routes: Vec<(&str, Vec<u8>)> = routes
        .into_iter()
        .map(|(p, b)| (p, String::from_utf8_lossy(&b).replace("{base}", &base).into_bytes()))
        .collect();
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = asked.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_owned();
            log.lock().unwrap().push(path.clone());
            let (status, body) = match routes.iter().find(|(p, _)| *p == path) {
                Some((_, b)) => ("200 OK", b.clone()),
                None => ("404 Not Found", Vec::new()),
            };
            let head =
                format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        }
    });
    (base, asked)
}

/// A latest.json for each desktop platform (the signature as minisign text, which the updater
/// reads as well as base64 of it).
fn feed_json(version: &str, file: &str, signature: &str) -> Vec<u8> {
    let entry = serde_json::json!({ "url": format!("{{base}}/{file}"), "signature": signature });
    serde_json::json!({
        "version": version,
        "platforms": {"windows-x86_64": entry, "linux-x86_64": entry, "darwin-aarch64": entry, "darwin-x86_64": entry},
    })
    .to_string()
    .into_bytes()
}

fn wait(test: &mut TestApp, what: &str, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
        test.host().advance(Duration::from_millis(20));
        test.frames(1);
    }
    panic!("never happened: {what}\n{:?}", names(test));
}

fn local(feed: String, key: &minisign::KeyPair) -> Option<UpdateConfig> {
    Some(UpdateConfig::new("1.0.0", Feed::Json(feed), key.pk.to_base64()))
}

type Installed = Rc<RefCell<Vec<Vec<u8>>>>;

/// A session whose updater reads a local feed trusting `key`, and records what it would install.
fn updating(feed: String, key: &minisign::KeyPair) -> (TestApp, Rc<Session>, Installed) {
    let (mut test, x) = start();
    *x.updates.custom.borrow_mut() = local(feed, key);
    let installed: Installed = Rc::default();
    let got = installed.clone();
    *x.updates.installer.borrow_mut() = Some(Rc::new(move |file: &Path| {
        got.borrow_mut().push(std::fs::read(file).map_err(|e| e.to_string())?);
        Ok(())
    }));
    update::start(&x);
    // The runner sets the first check's timer on the next frame.
    test.frames(1);
    (test, x, installed)
}

/// Signed as RemedyUI's packager signs: the version is in the signed comment, and the updater
/// refuses a signature that is not for the version on offer.
fn signed(key: &minisign::KeyPair, bytes: &[u8]) -> String {
    minisign::sign(None, &key.sk, Cursor::new(bytes), Some("version:9.9.9"), None).unwrap().to_string()
}

#[test]
fn nothing_downloads_or_installs_until_update_is_pressed_then_one_press_installs() {
    // Throwaway keys: never the release key.
    let ours = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let theirs = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let setup = b"VoiceRemedy 9.9.9 setup".to_vec();
    let (base, asked) = serve(vec![
        ("/latest.json", feed_json("9.9.9", "setup.exe", &signed(&ours, &setup))),
        ("/bad/latest.json", feed_json("9.9.9", "setup.exe", &signed(&theirs, &setup))),
        ("/setup.exe", setup.clone()),
    ]);
    let (mut test, x, installed) = updating(format!("{base}/bad/latest.json"), &ours);
    let state = x.updates.state;

    // The automatic check (20 s after start) finds the release and only offers it.
    test.host().advance(update::FIRST_CHECK + Duration::from_secs(1));
    wait(&mut test, "the offer", || matches!(state.get(), UpdateState::Available(_)));
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(10));
        test.host().advance(Duration::from_millis(500));
        test.frames(1);
    }
    assert!(matches!(state.get(), UpdateState::Available(_)), "{:?}", state.get());
    assert_eq!(*asked.lock().unwrap(), ["/bad/latest.json"], "only the feed was read: nothing downloaded");
    assert!(installed.borrow().is_empty(), "nothing installed without a press");

    // A download that fails its check: the error shows, nothing runs, About offers Try again.
    assert!(test.press(Role::Button, "Update"));
    wait(&mut test, "the refusal", || matches!(state.get(), UpdateState::Failed(_)));
    assert!(installed.borrow().is_empty(), "a download signed with another key never runs");
    assert!(test.press(Role::Button, "About"));
    test.frames(2);
    assert!(names(&test).iter().any(|n| n.starts_with("The update could not finish")), "{:?}", names(&test));
    assert!(test.find(Role::Button, "Try again").is_some(), "{:?}", names(&test));

    // Correctly signed now: one press downloads, verifies and installs (the real installer is
    // Setup, run silently, which reopens the app).
    *x.updates.custom.borrow_mut() = local(format!("{base}/latest.json"), &ours);
    assert!(test.press(Role::Button, "Check for updates"));
    wait(&mut test, "the offer again", || matches!(state.get(), UpdateState::Available(_)));
    assert!(test.find(Role::Button, "Try again").is_none());
    assert!(test.press(Role::Button, "Update"));
    wait(&mut test, "the install", || !installed.borrow().is_empty());
    assert_eq!(installed.borrow().as_slice(), [setup]);
    assert!(asked.lock().unwrap().iter().any(|p| p == "/setup.exe"));
}

#[test]
fn update_pressed_over_work_waits_for_it_and_can_be_cancelled() {
    let key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
    let setup = b"VoiceRemedy 9.9.9 setup".to_vec();
    let (base, _) = serve(vec![
        ("/latest.json", feed_json("9.9.9", "setup.exe", &signed(&key, &setup))),
        ("/setup.exe", setup.clone()),
    ]);
    let (mut test, x, installed) = updating(format!("{base}/latest.json"), &key);
    let state = x.updates.state;
    update::check_now(&x);
    wait(&mut test, "the offer", || matches!(state.get(), UpdateState::Available(_)));

    // A sound is playing: the press downloads, says it waits, and installs nothing yet.
    x.s.hearing.set(true);
    assert!(test.press(Role::Button, "Update"));
    wait(&mut test, "downloaded", || state.get() == UpdateState::Ready);
    test.frames(2);
    assert!(installed.borrow().is_empty(), "never over work in progress");
    let waiting = "Update downloaded. It installs when your practice is finished.";
    assert!(names(&test).iter().any(|n| n == waiting), "{:?}", names(&test));
    // Cancel: nothing installs when the sound ends, and Update is offered again.
    assert!(test.press(Role::Button, "Cancel"));
    test.frames(2);
    assert!(matches!(state.get(), UpdateState::Available(_)));
    x.s.hearing.set(false);
    test.frames(3);
    assert!(installed.borrow().is_empty(), "a cancelled update stays uninstalled");

    // Pressed again over work, it installs the moment the work ends.
    x.s.hearing.set(true);
    assert!(test.press(Role::Button, "Update"));
    wait(&mut test, "downloaded again", || state.get() == UpdateState::Ready);
    assert!(installed.borrow().is_empty());
    x.s.hearing.set(false);
    wait(&mut test, "the install", || !installed.borrow().is_empty());
    assert_eq!(installed.borrow().as_slice(), [setup]);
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

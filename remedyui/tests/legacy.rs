//! Carrying over the earlier app's data, from a `localStorage` database that headless Edge
//! wrote (`fixtures/make-fixture.js`).

use std::path::{Path, PathBuf};

use voice_remedy::coaching::Mode;
use voice_remedy::legacy::import;
use voice_remedy::store::{Preferences, Store};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/leveldb")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("voiceremedy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.clone(), std::fs::read(p).unwrap()))
        .collect();
    all.sort();
    all
}

#[test]
fn a_first_launch_brings_over_checked_data_and_leaves_the_old_alone() {
    let before = files(&fixture());
    let data = scratch("import");
    let store = Store(Some(data.clone()));
    import(&store, &[data.join("no-such-profile"), fixture()]);

    // The second browser run's value, not the first's.
    assert_eq!(
        store.preferences(),
        Preferences {
            live_hints: false,
            base: 55,
            voice: false,
            gentle: true,
            mode: Mode::Phrase,
            lesson_id: Some("import-fixture-1".into()),
            locale: Some("de".into()),
            font: String::new(),
            keep_take: true,
            home: None,
            living: true,
            tolerance: 35.0,
            looked_back: String::new(),
        }
    );
    // Stored as Latin-1; the out-of-bounds row is left out.
    let results = store.results();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].exercise, "café");
    assert_eq!(results[0].date.as_deref(), Some("2026-01-02T03:04:05.000Z"));
    assert_eq!(results[0].notes.len(), 1);
    // Stored as UTF-16; the broken song is left out.
    let songs = store.songs();
    assert_eq!(songs.len(), 1);
    assert_eq!(songs[0].title, "Test song ひばりの歌 🎵 Ünïcode");
    assert_eq!(songs[0].lyrics.as_ref().unwrap()[..2], ["ら", "Ωμέγα"]);
    // What was written holds only what passed.
    let saved = std::fs::read_to_string(data.join("sessions.json")).unwrap();
    assert!(!saved.contains("\"bad\""), "{saved}");

    assert_eq!(files(&fixture()), before);
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn it_runs_only_before_the_app_has_files_of_its_own() {
    let data = scratch("once");
    let store = Store(Some(data.clone()));
    store.save_preferences(&Preferences::default()).unwrap();
    import(&store, &[fixture()]);
    assert_eq!(store.preferences(), Preferences::default());
    assert!(store.songs().is_empty() && store.results().is_empty());
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn a_damaged_database_never_fails_the_start() {
    let (old, data) = (scratch("damaged"), scratch("damaged-data"));
    let log = std::fs::read(fixture().join("000003.log")).unwrap();
    for length in (0..log.len()).step_by(97) {
        std::fs::write(old.join("000003.log"), &log[..length]).unwrap();
        import(&Store(Some(data.clone())), std::slice::from_ref(&old));
        let _ = std::fs::remove_dir_all(&data);
    }
    std::fs::write(old.join("000003.log"), vec![0xff; 70_000]).unwrap();
    std::fs::write(old.join("000005.ldb"), vec![0xff; 4_000]).unwrap();
    import(&Store(Some(data.clone())), std::slice::from_ref(&old));
    assert!(!data.join("preferences.json").exists());
    import(&Store(None), &[fixture()]);
    std::fs::remove_dir_all(old).unwrap();
}

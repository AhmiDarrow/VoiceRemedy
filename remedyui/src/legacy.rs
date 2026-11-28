//! Carries over what the earlier Tauri (Windows) and Capacitor (Android) app kept in its
//! WebView's `localStorage`, a Chromium LevelDB. The old files are only read: the reader
//! loads each into memory, takes no lock and writes nothing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::store::{PREFERENCES, Preferences, SESSIONS, SONGS, Store};

const KEYS: [(&str, &str); 3] = [
    ("voiceremedy.preferences.v1", PREFERENCES),
    ("voiceremedy.sessions.v1", SESSIONS),
    ("voiceremedy.songs.v1", SONGS),
];

/// The origins the shipped builds served their page from: Tauri 2 on Windows (either
/// `useHttpsScheme` setting), Tauri elsewhere, and Capacitor's default. Any other origin in
/// the app's own profile is used only for a key none of these hold.
const ORIGINS: [&str; 4] =
    ["http://tauri.localhost", "https://tauri.localhost", "tauri://localhost", "https://localhost"];

/// Where the earlier app's `localStorage` can be, for an app whose data folder is `data`.
pub fn profiles(data: &Path) -> Vec<PathBuf> {
    let leveldb = |base: PathBuf| base.join("Local Storage").join("leveldb");
    if cfg!(target_os = "android") {
        // `data` is the package's `files` folder; the WebView's profile is beside it.
        let Some(webview) = data.parent().map(|p| p.join("app_webview")) else { return Vec::new() };
        vec![leveldb(webview.join("Default")), leveldb(webview)]
    } else if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA")
            .map(|d| leveldb(PathBuf::from(d).join("com.ahmidarrow.voiceremedy/EBWebView/Default")))
            .into_iter()
            .collect()
    } else {
        Vec::new()
    }
}

/// Chromium's string encoding: a format byte, then UTF-16LE (0) or Latin-1 (1).
fn text(bytes: &[u8]) -> Option<String> {
    match bytes.split_first()? {
        (0, rest) if rest.len() % 2 == 0 => String::from_utf16(
            &rest.as_chunks().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<_>>(),
        )
        .ok(),
        (1, rest) => Some(rest.iter().map(|&b| char::from(b)).collect()),
        _ => None,
    }
}

/// The newest value of each of our keys, keyed by the file it becomes.
fn read(profile: &Path) -> HashMap<&'static str, String> {
    let mut records = leveldb_core::read_dir(profile).unwrap_or_default();
    records.sort_by_key(|r| r.seq);
    // A later write or deletion replaces an earlier one under the same key.
    let latest: HashMap<_, _> =
        records.into_iter().map(|r| (r.key, (!r.deleted).then_some((r.seq, r.value)))).collect();
    let mut best = HashMap::new();
    for (key, value) in latest {
        // `_<origin>\0<encoded name>`
        let Some((seq, value)) = value else { continue };
        let Some(rest) = key.strip_prefix(b"_") else { continue };
        let Some(zero) = rest.iter().position(|&b| b == 0) else { continue };
        let Some(name) = text(&rest[zero + 1..]) else { continue };
        let Some(&(_, file)) = KEYS.iter().find(|k| k.0 == name) else { continue };
        let Some(value) = text(&value) else { continue };
        let known = ORIGINS.iter().any(|o| o.as_bytes() == &rest[..zero]);
        let rank = (known, seq);
        if best.get(file).is_none_or(|(r, _)| *r < rank) {
            best.insert(file, (rank, value));
        }
    }
    best.into_iter().map(|(file, (_, value))| (file, value)).collect()
}

/// Each field is taken on its own, as the earlier app did, so one bad one costs only itself.
fn preferences(fields: Map<String, Value>) -> Value {
    Value::Object(
        fields
            .into_iter()
            .filter(|(k, v)| {
                serde_json::from_value::<Preferences>(Value::Object(
                    [(k.clone(), v.clone())].into_iter().collect(),
                ))
                .is_ok()
            })
            .collect(),
    )
}

/// On a first launch (none of this app's files exist yet), brings over the earlier app's
/// data from the first profile that has any. Everything goes through the same checks as the
/// app's own files. Failures are skipped: this never stops the app from starting.
pub fn import(store: &Store, profiles: &[PathBuf]) {
    let Some(dir) = &store.0 else { return };
    if KEYS.iter().any(|k| dir.join(k.1).exists()) {
        return;
    }
    let Some(found) = profiles.iter().map(|p| read(p)).find(|f| !f.is_empty()) else { return };
    for (file, value) in found {
        let Ok(value) = serde_json::from_str::<Value>(&value) else { continue };
        let value = match value {
            Value::Object(fields) if file == PREFERENCES => preferences(fields),
            other => other,
        };
        // Written as found, then rewritten with only what the Store accepts.
        if store.write(file, &value).is_err() {
            continue;
        }
        let checked = match file {
            PREFERENCES => store.save_preferences(&store.preferences()),
            SESSIONS => store.save_results(&store.results()),
            _ => store.save_songs(&store.songs()),
        };
        // The unchecked copy is harmless if this fails: every load runs the same checks.
        drop(checked);
    }
}

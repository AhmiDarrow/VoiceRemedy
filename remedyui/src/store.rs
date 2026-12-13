//! Preferences, practice history and imported songs, as files in the app's data folder.
//! Anything damaged or out of bounds is left out rather than trusted.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::coaching::{Mode, SingingResult};
use crate::data::Lesson;
use crate::song::{MAX_SONGS, valid_saved};

pub const MAX_RESULTS: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub live_hints: bool,
    pub base: i32,
    pub voice: bool,
    pub gentle: bool,
    pub mode: Mode,
    pub lesson_id: Option<String>,
    pub locale: Option<String>,
    // An older `autoUpdate` (the removed "Install updates automatically") is ignored on read.
    /// The typeface's id in `look::FONTS` (empty: the default).
    pub font: String,
    /// Keep the last round's sound in memory so it can be played back. Never written to disk.
    pub keep_take: bool,
    /// The note the person's hum rested on (`coaching` "hum"), where lessons start from.
    pub home: Option<i32>,
    /// The page behind everything moves with the voice (`living`); off, it is still.
    pub living: bool,
    /// How near the note counts as on it, in cents (`coaching::TOLERANCES`).
    pub tolerance: f64,
    /// The day (the person's own, `YYYY-MM-DD`) the look back was last sung or skipped.
    pub looked_back: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            live_hints: true,
            base: 60,
            voice: true,
            gentle: false,
            mode: Mode::Echo,
            lesson_id: None,
            locale: None,
            font: String::new(),
            keep_take: true,
            home: None,
            living: true,
            tolerance: crate::coaching::CLOSE_CENTS,
            looked_back: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Store(pub Option<PathBuf>);

pub(crate) const PREFERENCES: &str = "preferences.json";
pub(crate) const SESSIONS: &str = "sessions.json";
pub(crate) const SONGS: &str = "songs.json";

impl Store {
    fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = std::fs::read_to_string(self.0.as_ref()?.join(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Rows are checked one by one, so one bad row does not lose the rest.
    fn rows<T: DeserializeOwned>(&self, name: &str, valid: impl Fn(&T) -> bool, most: usize) -> Vec<T> {
        let rows: Vec<serde_json::Value> = self.read(name).unwrap_or_default();
        rows.into_iter()
            .filter_map(|v| serde_json::from_value::<T>(v).ok())
            .filter(|v| valid(v))
            .take(most)
            .collect()
    }

    pub(crate) fn write(&self, name: &str, value: &impl Serialize) -> std::io::Result<()> {
        let dir: &Path = self
            .0
            .as_deref()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no data folder"))?;
        std::fs::create_dir_all(dir)?;
        let temp = dir.join(format!("{name}.tmp"));
        std::fs::write(&temp, serde_json::to_vec(value)?)?;
        std::fs::rename(temp, dir.join(name))
    }

    pub fn preferences(&self) -> Preferences {
        // Field by field, so one that cannot be read (written by a later version, or damaged)
        // costs only itself.
        let fields: serde_json::Map<String, serde_json::Value> = self.read(PREFERENCES).unwrap_or_default();
        let readable = fields.into_iter().filter(|(key, value)| {
            let alone: serde_json::Map<String, serde_json::Value> = [(key.clone(), value.clone())].into_iter().collect();
            serde_json::from_value::<Preferences>(serde_json::Value::Object(alone)).is_ok()
        });
        let mut p: Preferences = serde_json::from_value(serde_json::Value::Object(readable.collect())).unwrap_or_default();
        if !(36..=83).contains(&p.base) {
            p.base = 60;
        }
        p.home = p.home.filter(|h| (36..=83).contains(h));
        if !crate::coaching::TOLERANCES.iter().any(|t| (t - p.tolerance).abs() < 0.5) {
            p.tolerance = crate::coaching::CLOSE_CENTS;
        }
        p
    }

    pub fn save_preferences(&self, p: &Preferences) -> std::io::Result<()> {
        self.write(PREFERENCES, p)
    }

    pub fn results(&self) -> Vec<SingingResult> {
        let share = |v: Option<f64>| v.is_none_or(|v| (0.0..=1.0).contains(&v));
        self.rows(
            SESSIONS,
            |r: &SingingResult| {
                r.seconds >= 0.0
                    && r.accuracy.is_none_or(|a| (0.0..=100.0).contains(&a))
                    && share(r.coverage)
                    && share(r.participation)
            },
            MAX_RESULTS,
        )
    }

    pub fn save_results(&self, results: &[SingingResult]) -> std::io::Result<()> {
        self.write(SESSIONS, &&results[..results.len().min(MAX_RESULTS)])
    }

    pub fn songs(&self) -> Vec<Lesson> {
        self.rows(SONGS, valid_saved, MAX_SONGS)
    }

    pub fn save_songs(&self, songs: &[Lesson]) -> std::io::Result<()> {
        self.write(SONGS, &&songs[..songs.len().min(MAX_SONGS)])
    }
}

//! Built-in lessons and songs, exported from the TypeScript by `tools/export-data.ts`.

use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_song: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coach_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_base: Option<i32>,
    pub id: String,
    pub title: String,
    pub label: String,
    pub minutes: String,
    pub tag: String,
    pub description: String,
    pub syllable: String,
    pub intervals: Vec<i32>,
    #[serde(default)]
    pub steps: Vec<String>,
    pub tip: String,
    #[serde(default)]
    pub chapter: u8,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub listen_for: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beats: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lyrics: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrase_breaks: Option<Vec<usize>>,
    /// The lesson this short drill was cut from (`coaching::drill`); drills are never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_of: Option<String>,
    /// "hum" and "glide" are sung freely, with no note to copy; everything else is a tune.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

impl Lesson {
    pub fn imported(&self) -> bool {
        self.coach_key.as_deref() == Some("imported")
    }
    /// More than one pitch: something to remember, to drill and to sing from memory. The
    /// one-note lessons and the one-pitch patterns (pulse, vowels) are not.
    pub fn is_tune(&self) -> bool {
        self.intervals.iter().any(|i| Some(i) != self.intervals.first())
    }
    /// How the lesson is first practised: a whole song, and the lessons about rhythm and
    /// joining notes, as one connected phrase; the rest a note at a time.
    pub fn first_mode(&self) -> crate::coaching::Mode {
        if self.whole_song || ["pulse", "connect", "song"].contains(&self.id.as_str()) {
            crate::coaching::Mode::Phrase
        } else {
            crate::coaching::Mode::Echo
        }
    }
    /// Sung freely: there is no note to copy and nothing to be off from.
    pub fn free(&self) -> bool {
        self.kind == "hum" || self.kind == "glide"
    }
    /// The name of the spoken clip that introduces this lesson.
    pub fn voice_key(&self) -> &str {
        self.coach_key.as_deref().unwrap_or(&self.id)
    }
}

#[derive(Debug, Deserialize)]
pub struct SongLine {
    pub words: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub id: String,
    pub title: String,
    pub skill: String,
    #[serde(default)]
    pub melody_only: bool,
    pub lines: Vec<SongLine>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub lessons: Vec<Lesson>,
    pub songs: Vec<Song>,
    pub coach_text: HashMap<String, String>,
}

pub static CONTENT: LazyLock<Content> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/content.json")).expect("built-in content (checked by tests)")
});

pub fn lessons() -> &'static [Lesson] {
    &CONTENT.lessons
}

pub fn lesson(id: &str) -> Option<&'static Lesson> {
    lessons().iter().find(|l| l.id == id)
}

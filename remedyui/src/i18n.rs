//! The app's own catalogs, the same JSON files the previous releases shipped.

use std::collections::HashMap;
use std::sync::LazyLock;

use remedy_ui::reactive::Signal;

use crate::data::{CONTENT, Lesson, Song};

/// (id, name in its own language), English first.
pub const LOCALES: [(&str, &str); 11] = [
    ("en", "English"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("pt-BR", "Português (Brasil)"),
    ("it", "Italiano"),
    ("ru", "Русский"),
    ("pl", "Polski"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh-CN", "简体中文"),
];

macro_rules! catalog {
    ($file:literal) => {
        serde_json::from_str::<HashMap<String, String>>(include_str!(concat!("../../src/i18n/", $file)))
            .expect("built-in catalog (checked by tests)")
    };
}

static CATALOGS: LazyLock<[HashMap<String, String>; 11]> = LazyLock::new(|| {
    [
        catalog!("en.json"),
        catalog!("es.json"),
        catalog!("fr.json"),
        catalog!("de.json"),
        catalog!("pt-BR.json"),
        catalog!("it.json"),
        catalog!("ru.json"),
        catalog!("pl.json"),
        catalog!("ja.json"),
        catalog!("ko.json"),
        catalog!("zh-CN.json"),
    ]
});

/// The port's own words (the updater and the teaching added since), kept apart from the
/// shipped app's catalogs.
static OWN: LazyLock<HashMap<String, HashMap<String, String>>> = LazyLock::new(|| {
    let read = |text: &str| -> HashMap<String, HashMap<String, String>> {
        serde_json::from_str(text).expect("built-in catalog (checked by tests)")
    };
    let mut own = read(include_str!("../data/update-i18n.json"));
    for (locale, words) in read(include_str!("../data/teach-i18n.json")) {
        own.entry(locale).or_default().extend(words);
    }
    own
});

pub fn index_of(id: &str) -> Option<usize> {
    LOCALES.iter().position(|l| l.0 == id)
}

/// The first of the system's languages the app speaks, else English.
pub fn detect(languages: &[String]) -> usize {
    languages
        .iter()
        .find_map(|raw| {
            let tag = raw.trim().to_lowercase().replace('_', "-");
            // Traditional Chinese readers are not given Simplified text.
            if ["zh-tw", "zh-hk", "zh-mo"].contains(&tag.as_str()) || tag.starts_with("zh-hant") {
                return None;
            }
            let id = match tag.split('-').next()? {
                "zh" => "zh-CN",
                "pt" => "pt-BR",
                base => return index_of(base),
            };
            index_of(id)
        })
        .unwrap_or(0)
}

/// The chosen language. Reading it subscribes, so text follows a change at once.
#[derive(Clone, Copy)]
pub struct Tr(pub Signal<usize>);

impl Tr {
    fn locale(self) -> usize {
        self.0.get().min(LOCALES.len() - 1)
    }

    fn find(self, key: &str) -> Option<&'static str> {
        let filled = |i: usize| {
            let own = || OWN.get(LOCALES[i].0).and_then(|c| c.get(key));
            CATALOGS[i].get(key).or_else(own).map(String::as_str).filter(|s| !s.trim().is_empty())
        };
        filled(self.locale()).or_else(|| filled(0))
    }

    pub fn t(self, key: &str) -> String {
        self.find(key).map_or_else(|| key.to_owned(), str::to_owned)
    }

    pub fn fill(self, key: &str, vars: &[(&str, &str)]) -> String {
        let mut s = self.t(key);
        for (name, value) in vars {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }

    /// Translates a message the app raised in English; others pass through.
    pub fn known(self, message: &str) -> String {
        CATALOGS[0]
            .iter()
            .find(|(k, v)| k.starts_with("err.") && v.as_str() == message)
            .map_or_else(|| message.to_owned(), |(k, _)| self.t(k))
    }

    /// The text of a spoken clip.
    pub fn coach(self, key: &str) -> String {
        let english = CONTENT.coach_text.get(key);
        if self.locale() == 0
            && let Some(line) = english
        {
            return line.clone();
        }
        let full = format!("coach.{key}");
        self.find(&full).map(str::to_owned).or_else(|| english.cloned()).unwrap_or(full)
    }

    /// A whole percentage as `Intl.NumberFormat` writes it in each language (English keeps
    /// the shipped app's plain "75%").
    pub fn percent(self, value: f64) -> String {
        let n = value.round();
        match LOCALES[self.locale()].0 {
            "es" | "de" | "ru" => format!("{n}\u{a0}%"),
            "fr" => format!("{n}\u{202f}%"),
            _ => format!("{n}%"),
        }
    }

    pub fn plural_key(self, prefix: &str, count: usize) -> String {
        let (m10, m100) = (count % 10, count % 100);
        let form = match LOCALES[self.locale()].0 {
            "ru" | "pl" => {
                if m10 == 1 && m100 != 11 {
                    "one"
                } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
                    "few"
                } else {
                    "many"
                }
            }
            _ if count == 1 => "one",
            _ => "other",
        };
        format!("{prefix}.{form}")
    }

    /// Translated syllables, only when there is exactly one for each note.
    fn tokens(self, key: &str, fallback: Vec<String>) -> Vec<String> {
        let Some(value) = self.find(key) else { return fallback };
        let parts: Vec<String> = value.split(' ').map(str::to_owned).collect();
        if parts.len() == fallback.len() { parts } else { fallback }
    }

    pub fn song_title(self, song: &Song) -> String {
        if self.locale() == 0 { song.title.clone() } else { self.t(&format!("song.{}.title", song.id)) }
    }

    pub fn song_skill(self, song: &Song) -> String {
        if self.locale() == 0 { song.skill.clone() } else { self.t(&format!("song.{}.skill", song.id)) }
    }

    pub fn song_matches(self, song: &Song, query: &str) -> bool {
        let hay = format!("{} {} {} {}", song.title, song.skill, self.song_title(song), self.song_skill(song));
        hay.to_lowercase().contains(&query.trim().to_lowercase())
    }

    /// A lesson as shown in the chosen language.
    pub fn lesson(self, lesson: &Lesson) -> Lesson {
        let mut out = lesson.clone();
        if let Some(parent) = &lesson.drill_of {
            // A drill is described the same way in every language; it names its tune.
            let tune = crate::data::lesson(parent).map_or_else(|| lesson.title.clone(), |l| self.lesson(l).title);
            out.title = self.t("drill.title");
            out.label = self.fill("drill.label", &[("title", &tune)]);
            out.description = self.t("drill.description");
            out.tip = self.t("drill.tip");
            return out;
        }
        if self.locale() == 0 {
            return out;
        }
        if lesson.imported() {
            if let Some(time) = lesson.label.strip_prefix("Your song · ") {
                out.label = self.fill("import.label", &[("time", time)]);
            }
            out.minutes = self.t("import.minutes");
            out.tag = self.t("import.tag");
            out.description = self.t("import.description");
            out.tip = self.t("import.tip");
            out.why = self.t("import.why");
            out.listen_for = self.t("import.listenFor");
        } else if let Some(id) = &lesson.song_id {
            let Some(song) = CONTENT.songs.iter().find(|s| &s.id == id) else { return out };
            let title = self.t(&format!("song.{id}.title"));
            let skill = self.t(&format!("song.{id}.skill"));
            let n = lesson.id.rsplit('-').next().unwrap_or_default().to_owned();
            let lines = song.lines.iter().enumerate().map(|(i, l)| (i + 1, l.words.split(' ')));
            let lyrics: Vec<String> = if lesson.whole_song {
                lines
                    .flat_map(|(i, words)| {
                        self.tokens(&format!("lyric.{id}.{i}"), words.map(str::to_owned).collect())
                    })
                    .collect()
            } else {
                self.tokens(&format!("lyric.{id}.{n}"), lesson.lyrics.clone().unwrap_or_default())
            };
            if lesson.whole_song {
                let key = if song.melody_only { "themeTitle" } else { "verseTitle" };
                out.title = self.fill(&format!("songbook.whole.{key}"), &[("title", &title)]);
                out.label = self.t("songbook.whole.label");
                out.minutes = self.t("songbook.whole.minutes");
                out.tag = self.t("songbook.whole.tag");
                let key = if song.melody_only { "themeDescription" } else { "verseDescription" };
                out.description = self.t(&format!("songbook.whole.{key}"));
            } else {
                out.title = self.fill("songbook.lineTitle", &[("title", &title), ("n", &n)]);
                let total = song.lines.len().to_string();
                out.label = self.fill("songbook.lineLabel", &[("n", &n), ("total", &total)]);
                out.minutes = self.t("songbook.minutes");
                out.tag = self.t("songbook.tag");
                out.description =
                    self.fill("songbook.lineDescription", &[("line", &lyrics.join(" ").replace("- ", ""))]);
            }
            out.tip = self.fill("songbook.tip", &[("skill", &skill)]);
            out.why = skill;
            out.listen_for = self.t("songbook.listenFor");
            out.lyrics = Some(lyrics);
        } else {
            let id = &lesson.id;
            let of = |field: &str| self.t(&format!("lesson.{id}.{field}"));
            out.title = of("title");
            out.label = of("label");
            out.minutes = of("minutes");
            out.tag = of("tag");
            out.description = of("description");
            out.tip = of("tip");
            out.why = of("why");
            out.listen_for = of("listenFor");
            if lesson.syllable == "vowels" {
                out.syllable = self.t("syllable.vowels");
            }
            if ["melody", "answer", "song"].contains(&id.as_str()) {
                out.lyrics = Some(
                    self.tokens(&format!("lyric.course.{id}"), lesson.lyrics.clone().unwrap_or_default()),
                );
            }
        }
        out
    }
}

//! The one coaching screen. A change of language rebuilds the page; within it, text follows
//! the session and only the parts whose shape changes are rebuilt.

use std::cell::Cell;
use std::hash::Hash;
use std::rc::Rc;

use remedy_ui::core::Insets;
use remedy_ui::layout::{Align, Justify};
use remedy_ui::reactive::{Signal, untrack};
use remedy_ui::widgets as w;
use remedy_ui::{El, Ui};

use crate::coaching::{self, Kind, MIN_SAMPLES, Mode};
use crate::data;
use crate::i18n::{LOCALES, Tr};
use crate::importer::Importer;
use crate::pitch::{midi_number, note_name, octave_number, round};
use crate::session::{Finder, MicStatus, Panel, Placement, Session, Stage};
use crate::song::starting_bounds;

pub const SOURCE_URL: &str = "https://github.com/AhmiDarrow/VoiceRemedy";
/// Not translated.
pub const SIGN_OFF: &str = "\"Hope this helps\" - Ahmi";

/// A part rebuilt when `key` changes.
pub fn region<K: Clone + PartialEq + Eq + Hash + 'static>(
    ui: &Ui,
    key: impl Fn() -> K + 'static,
    build: impl Fn(&K) -> El + 'static,
) -> El {
    let items = Signal::new(Vec::new());
    let holder = w::column(ui);
    holder.clone().bind(move || {
        let key = key();
        if untrack(|| items.with(|v: &Vec<K>| v.first() != Some(&key))) {
            items.set(vec![key]);
        }
    });
    w::for_each(&holder, items, K::clone, move |k| build(k))
}

/// `el`, hidden while `visible` is false.
pub fn visible_when(el: El, visible: impl Fn() -> bool + 'static) -> El {
    let target = el.clone();
    el.clone().bind(move || {
        let _ = target.clone().hidden(!visible());
    });
    el
}

/// A signal for a widget that follows `read`, and sends the person's changes to `write`.
pub fn linked<T: Clone + PartialEq + 'static>(
    owner: &El,
    read: impl Fn() -> T + 'static,
    write: impl Fn(T) + 'static,
) -> Signal<T> {
    let value = Signal::new(untrack(&read));
    let last = Rc::new(std::cell::RefCell::new(untrack(|| value.get())));
    let seen = last.clone();
    owner.clone().bind(move || {
        let now = read();
        if *seen.borrow() != now {
            seen.borrow_mut().clone_from(&now);
            value.set(now);
        }
    });
    owner.clone().bind(move || {
        let now = value.get();
        let changed = *last.borrow() != now;
        if changed {
            last.borrow_mut().clone_from(&now);
            untrack(|| write(now));
        }
    });
    value
}

fn centered(ui: &Ui) -> El {
    w::wrap(ui).gap(10.0).justify(Justify::Center).align(Align::Center)
}

fn small(ui: &Ui, text: impl remedy_ui::view::IntoProp<String>) -> El {
    w::text(ui, text).variant("muted")
}

#[derive(Clone)]
struct Page {
    ui: Ui,
    x: Rc<Session>,
    tr: Tr,
}

impl Page {
    fn button(&self, key: &'static str, on_press: impl Fn() + 'static) -> El {
        w::button(&self.ui, self.tr.t(key), on_press)
    }

    fn shown(&self, visible: impl Fn() -> bool + 'static, el: El) -> El {
        visible_when(el, visible)
    }

    fn header(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let toggle = w::button(
            ui,
            move || tr.t(if s.voice.get() { "app.voiceOff" } else { "app.voiceOn" }),
            move || s.voice.update(|v| *v = !*v),
        )
        .disabled(move || x.active());
        w::row(ui)
            .gap(16.0)
            .align(Align::Center)
            .child(w::heading(ui, 1, "VoiceRemedy"))
            .child(w::spacer(ui))
            .child(toggle)
    }

    fn intro(&self) -> El {
        let (ui, tr, s) = (&self.ui, self.tr, self.x.s);
        let title = move || {
            tr.t(match s.stage.get() {
                Stage::Ready => "app.h1.ready",
                Stage::Feedback => "app.h1.feedback",
                Stage::Paused => "app.h1.paused",
                Stage::Teaching | Stage::Practice => "app.h1.active",
            })
        };
        w::column(ui)
            .gap(6.0)
            .align(Align::Center)
            .child(small(ui, tr.t("app.tagline")))
            .child(small(ui, tr.t("app.kicker")))
            .child(w::heading(ui, 2, title))
            .child(w::text(ui, tr.t("app.intro")))
    }

    fn caption(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let lesson = s.lesson.get();
        let shown = tr.lesson(&lesson);
        if s.previewing.get() {
            return tr.t("app.caption.preview");
        }
        match s.stage.get() {
            Stage::Teaching if s.voice.get() => tr.coach(lesson.voice_key()),
            Stage::Teaching => tr.fill(
                "app.caption.voiceoff",
                &[("description", &shown.description), ("tip", &shown.tip)],
            ),
            Stage::Feedback => match s.result.get() {
                Some(r) => tr.coach(match coaching::octave_adjustment(&r, &lesson.intervals) {
                    Some(_) if r.offset.unwrap_or(0.0) < 0.0 => "octavelower",
                    Some(_) => "octavehigher",
                    None => coaching::assessment(&r),
                }),
                None => tr.t("app.caption.ready"),
            },
            Stage::Paused => tr.t("app.caption.paused"),
            Stage::Practice => match s.phase.get() {
                Some(p) if p.kind == Kind::Sing => {
                    let sound = shown.lyrics.as_ref().and_then(|l| l.get(p.step)).unwrap_or(&shown.syllable);
                    tr.fill("app.caption.turn", &[("sound", sound)])
                }
                Some(p) => tr.t(match p.kind {
                    Kind::Listen => "app.caption.listen",
                    Kind::Settle => "app.caption.settle",
                    Kind::Rest => "app.caption.rest",
                    _ => "app.caption.practice",
                }),
                None => tr.t("app.caption.practice"),
            },
            Stage::Ready => tr.t("app.caption.ready"),
        }
    }

    fn presence(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let kind = s.phase.get().map(|p| p.kind);
        tr.t(if s.previewing.get() {
            "app.presence.playing"
        } else if s.speaking.get() || (s.voice.get() && kind == Some(Kind::Settle)) {
            "app.presence.speaking"
        } else {
            match kind {
                Some(Kind::Sing) => "app.presence.listening",
                Some(Kind::Listen) => "app.presence.playing",
                _ => "app.presence.here",
            }
        })
    }

    fn conversation(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let (a, b) = (x.clone(), x.clone());
        let state = move || {
            tr.t(if a.finding() {
                "app.state.finding"
            } else {
                match s.mic.get() {
                    MicStatus::Opening => "app.state.opening",
                    MicStatus::Listening => "app.state.listening",
                    MicStatus::Off => "app.state.micOff",
                }
            })
        };
        let topic = move || {
            let lesson = tr.lesson(&s.lesson.get());
            let mode = tr.t(if s.mode.get() == Mode::Echo { "app.mode.echo" } else { "app.mode.phrase" });
            if lesson.imported() {
                format!("{} · {} · {mode}", lesson.title, lesson.label)
            } else {
                format!("{} · {mode}", lesson.title)
            }
        };
        let placement = move || match s.placement.get() {
            Some(Placement::Moved { lower }) => {
                let direction = tr.t(if lower { "app.place.lower" } else { "app.place.higher" });
                tr.fill("app.place.moved", &[("direction", &direction)])
            }
            Some(Placement::Hum { note, exact, nearest }) => {
                let rest = if exact {
                    tr.t("app.place.exact")
                } else {
                    tr.fill("app.place.nearest", &[("note", &nearest)])
                };
                tr.fill("app.place.hummed", &[("note", &note)]) + &rest
            }
            None => String::new(),
        };
        let privacy = move || {
            let first = tr.t(if b.active() { "app.privacy.active" } else { "app.privacy.idle" });
            format!("{first} {}", tr.t("app.privacy.device"))
        };
        let teacher = {
            let x = x.clone();
            move || format!("{} · {}", tr.t("app.coach"), Self::presence(&x, tr))
        };
        let caption = {
            let x = x.clone();
            move || Self::caption(&x, tr)
        };
        let page = self.clone();
        w::card(ui)
            .gap(12.0)
            .padding(Insets::all(24.0))
            .align(Align::Stretch)
            .child(small(ui, teacher))
            .child(w::heading(ui, 3, caption))
            .child(small(ui, state))
            .child(small(ui, topic))
            .child(self.shown(move || s.placement.get().is_some(), w::text(ui, placement)))
            .child(self.shown(
                move || !s.error.with(String::is_empty),
                w::text(ui, move || tr.known(&s.error.get())).variant("error"),
            ))
            .child(region(ui, move || s.stage.get() == Stage::Practice, {
                let page = page.clone();
                move |&on| if on { page.listening() } else { w::column(&page.ui) }
            }))
            .child(self.shown(
                move || s.stage.get() == Stage::Feedback && s.result.get().is_some(),
                w::text(ui, move || heard(tr, &s.result.get(), s.base.get(), &s.lesson.get().intervals)),
            ))
            .child(self.lyrics())
            .child(self.actions())
            .child(self.melody_tools())
            .child(small(ui, privacy))
    }

    fn listening(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let strong = move || {
            if s.mic.get() == MicStatus::Opening {
                return tr.t("app.strong.opening");
            }
            let shown = tr.lesson(&s.lesson.get());
            let phase = s.phase.get();
            let word = phase.and_then(|p| shown.lyrics.as_ref().and_then(|l| l.get(p.step).cloned()));
            match phase.map(|p| p.kind) {
                Some(Kind::Sing) => word
                    .unwrap_or_else(|| tr.fill("app.strong.sing", &[("syllable", &shown.syllable)])),
                Some(Kind::Listen) => word.unwrap_or_else(|| tr.t("app.strong.listen")),
                Some(Kind::Settle) => tr.t("app.strong.settle"),
                _ => tr.t("app.strong.rest"),
            }
        };
        let hint = move || {
            if !s.hints.get() {
                return tr.t("app.hint.off");
            }
            let pitch = s.pitch.get();
            let cents = s
                .phase
                .get()
                .filter(|p| p.kind == Kind::Sing && pitch.hz > 0.0)
                .map(|p| (midi_number(pitch.hz) - f64::from(p.midi)) * 100.0);
            tr.t(match cents {
                None => "app.hint.wait",
                Some(c) if c.abs() < 35.0 => "app.hint.close",
                Some(c) if c.abs() > 700.0 => "app.hint.octave",
                Some(c) if c < 0.0 => "app.hint.low",
                Some(_) => "app.hint.high",
            })
        };
        let total = {
            let x = x.clone();
            move || x.plan().last().map_or(0.0, |p| p.end)
        };
        let left = {
            let total = total.clone();
            move || {
                let n = (total() - s.elapsed.get()).ceil().max(0.0);
                tr.fill("app.time", &[("n", &format!("{n}"))])
            }
        };
        let column = w::column(ui).gap(8.0);
        let level = Signal::new(Some(0.0f32));
        column.clone().bind(move || level.set(Some((s.pitch.get().level * 8.0).min(1.0) as f32)));
        let progress = Signal::new(Some(0.0f32));
        column.clone().bind(move || {
            let end = total().max(0.001);
            progress.set(Some((s.elapsed.get() / end).clamp(0.0, 1.0) as f32));
        });
        column
            .child(w::progress(ui, tr.t("app.presence.listening"), level))
            .child(w::heading(ui, 3, strong))
            .child(w::text(ui, hint))
            .child(small(ui, left))
            .child(w::progress(ui, tr.t("app.progress"), progress))
    }

    fn lyrics(&self) -> El {
        let (ui, tr, s) = (self.ui.clone(), self.tr, self.x.s);
        region(&self.ui, move || tr.lesson(&s.lesson.get()).lyrics.unwrap_or_default(), move |words| {
            let row = centered(&ui);
            for (i, word) in words.iter().enumerate() {
                let current = move || {
                    s.stage.get() == Stage::Practice && s.phase.get().is_some_and(|p| p.step == i)
                };
                // The marker keeps the current word visible without relying on color.
                let word = word.clone();
                let _ = row.clone().child(w::text(&ui, move || {
                    if current() { format!("▸ {word}") } else { word.clone() }
                }));
            }
            row
        })
    }

    fn actions(&self) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let key = move || {
            let teaching_silent = s.stage.get() == Stage::Teaching && !s.voice.get();
            let result = s.result.get().map(|r| {
                (coaching::assessment(&r), s.lesson.with(|l| coaching::octave_adjustment(&r, &l.intervals)))
            });
            (
                s.stage.get(),
                teaching_silent,
                s.speaking.get(),
                s.previewing.get(),
                x.active(),
                result,
            )
        };
        region(&self.ui, key, move |&(stage, silent, speaking, previewing, active, result)| {
            let (ui, x) = (&page.ui, &page.x);
            let row = centered(ui);
            let act = |key: &'static str, f: fn(&Rc<Session>)| {
                let x = x.clone();
                page.button(key, move || f(&x))
            };
            let primary = |el: El| el.variant("primary");
            if silent {
                row.child(primary(act("app.ready", Session::ready_to_sing)))
                    .child(act("app.pause", |x| x.stop()))
            } else if speaking && stage == Stage::Feedback {
                row.child(primary(act("app.stopVoice", |x| x.stop_voice())))
            } else if active {
                row.child(primary(if previewing {
                    act("app.stopMelody", |x| x.stop_preview())
                } else {
                    act("app.pause", |x| x.stop())
                }))
            } else if let (Stage::Feedback, Some((verdict, adjusted))) = (stage, result) {
                let next = match verdict {
                    "great" => "app.next.great",
                    "no-signal" | "octave" => "app.next.find",
                    _ => "app.next.help",
                };
                let row = row.child(primary(act(next, Session::next_step)));
                if let Some(base) = adjusted {
                    let x = x.clone();
                    let _ = row.clone().child(page.button("app.matchOctave", move || x.match_octave(base)));
                }
                row.child(act("app.again", Session::begin))
            } else {
                let label = if stage == Stage::Paused { "app.resume" } else { "app.start" };
                row.child(primary(act(label, Session::begin)))
            }
        })
    }

    fn melody_tools(&self) -> El {
        let (ui, x) = (&self.ui, self.x.clone());
        let s = x.s;
        let bounds = move || s.lesson.with(|l| starting_bounds(&l.intervals));
        let step = |key: &'static str, by: i32| {
            let x = x.clone();
            self.button(key, move || {
                s.base.update(|b| *b += by);
                x.reset_feedback();
            })
            .disabled(move || {
                let (min, max) = bounds();
                if by < 0 { s.base.get() <= min } else { s.base.get() >= max }
            })
        };
        let hear = {
            let x = x.clone();
            self.button("app.hearMelody", move || x.preview_melody())
        };
        let tools = centered(ui).child(hear).child(step("app.lower", -1)).child(step("app.higher", 1));
        self.shown(move || !x.active(), tools)
    }

    fn panels(&self) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let importer = Importer::new(x.clone(), self.tr);
        let key = move || {
            let panel = s.panel.get();
            if x.active() && panel != Panel::Finder { Panel::None } else { panel }
        };
        region(&self.ui, key, move |panel| match panel {
            Panel::None => w::column(&page.ui),
            Panel::Songbook => page.songbook(),
            Panel::Importer => importer.view(),
            Panel::Finder => page.finder(),
        })
    }

    fn songbook(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let query = Signal::new(String::new());
        let field = w::text_input(ui, tr.t("songbook.find")).placeholder(tr.t("songbook.placeholder"));
        let typed = field.clone();
        let field = field.on_change(move || query.set(typed.value()));
        let matching = move || {
            let q = query.get();
            data::CONTENT.songs.iter().enumerate().filter(|(_, s)| tr.song_matches(s, &q)).map(|(i, _)| i).collect::<Vec<_>>()
        };
        let count = {
            let matching = matching.clone();
            move || {
                let n = matching().len();
                tr.fill(&tr.plural_key("songbook.count", n), &[("count", &n.to_string())])
            }
        };
        let page = self.clone();
        let list = region(ui, matching, move |found| page.songs(found));
        let clear = field.clone();
        let empty = {
            let matching = matching.clone();
            self.shown(
                move || matching().is_empty(),
                centered(ui).child(w::text(ui, tr.t("songbook.empty"))).child(self.button("songbook.showAll", move || {
                    clear.set_value("");
                    query.set(String::new());
                })),
            )
        };
        w::card(ui)
            .gap(12.0)
            .padding(Insets::all(20.0))
            .child(self.panel_title("songbook.title", "songbook.close", move || x.open_panel(Panel::Songbook)))
            .child(w::text(ui, tr.t("songbook.lead")))
            .child(field.el())
            .child(small(ui, count))
            .child(list)
            .child(empty)
            .child(small(ui, tr.t("songbook.footer")))
    }

    fn songs(&self, found: &[usize]) -> El {
        let (ui, x, tr) = (&self.ui, &self.x, self.tr);
        let practised: Vec<String> = untrack(|| {
            x.s.history.with(|h| h.iter().filter(|r| r.samples >= MIN_SAMPLES).map(|r| r.exercise.clone()).collect())
        });
        let column = w::column(ui).gap(18.0);
        for song in found.iter().filter_map(|&i| data::CONTENT.songs.get(i)) {
            let entries: Vec<_> =
                data::lessons().iter().filter(|l| l.song_id.as_deref() == Some(&song.id)).collect();
            let Some(&whole) = entries.last() else { continue };
            let lines: Vec<_> = entries.iter().copied().filter(|l| !l.whole_song).collect();
            let count = lines.iter().filter(|l| practised.contains(&l.id)).count();
            let next = lines.iter().copied().find(|l| !practised.contains(&l.id)).unwrap_or(whole);
            let title = tr.song_title(song);
            let progress = tr.fill(
                "songbook.progress",
                &[("count", &count.to_string()), ("total", &lines.len().to_string())],
            );
            let tried =
                tr.t(if practised.contains(&whole.id) { "songbook.wholeTried" } else { "songbook.wholeReady" });
            let start = if count > 0 { "songbook.continue" } else { "songbook.start" };
            let choose = x.clone();
            let buttons = w::wrap(ui).gap(8.0);
            for &lesson in &entries {
                let view = tr.lesson(lesson);
                let mut label = if lesson.whole_song {
                    tr.t(if song.melody_only { "songbook.theme" } else { "songbook.verse" })
                } else {
                    view.label.clone()
                };
                let mut name = format!("{title} · {}", view.label);
                if practised.contains(&lesson.id) {
                    label.push_str(" ✓");
                    name = format!("{name} · {}", tr.t("songbook.previously"));
                }
                let choose = x.clone();
                let button = w::button(ui, label, move || choose.choose(lesson)).semantics(
                    remedy_ui::a11y::Semantics::new(remedy_ui::a11y::Role::Button)
                        .label(name)
                        .action(remedy_ui::a11y::Action::Click),
                );
                let _ = buttons.clone().child(button);
            }
            let entry = w::column(ui)
                .gap(6.0)
                .child(w::heading(ui, 3, title.clone()))
                .child(w::text(ui, tr.song_skill(song)))
                .child(small(ui, format!("{progress} · {tried}")))
                .child(
                    w::row(ui).child(
                        w::button(ui, tr.fill(start, &[("title", &title)]), move || choose.choose(next))
                            .variant("primary"),
                    ),
                )
                .child(buttons);
            let _ = column.clone().child(entry);
        }
        column
    }

    pub fn panel_title(&self, title: &str, close: &'static str, on_close: impl Fn() + 'static) -> El {
        w::row(&self.ui)
            .gap(12.0)
            .align(Align::Center)
            .child(w::heading(&self.ui, 2, self.tr.t(title)))
            .child(w::spacer(&self.ui))
            .child(self.button(close, on_close))
    }

    fn finder(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let live = move || {
            s.finder_live.get().map_or_else(|| tr.t("finder.listening"), note_name)
        };
        let keep = move || {
            let n = (5.0 - s.finder_seconds.get()).ceil();
            tr.fill("finder.keep", &[("n", &format!("{n}"))])
        };
        let answer = move || match s.finder_note.get() {
            Some(n) => tr.fill(
                "finder.heard",
                &[
                    ("note", &note_name(f64::from(n))),
                    ("octave", &octave_number(f64::from(n)).to_string()),
                ],
            ),
            None => tr.t("finder.retry"),
        };
        let explain = move || {
            tr.t(if s.finder_note.get().is_some() { "finder.explainDone" } else { "finder.need" })
        };
        let page = self.clone();
        let actions = region(ui, move || (s.finder.get(), s.finder_note.get()), move |&(state, note)| {
            let (ui, x) = (&page.ui, page.x.clone());
            let row = centered(ui);
            match (state, note) {
                (Finder::Explaining | Finder::Opening | Finder::Listening, _) => {
                    row.child(page.button("finder.cancel", move || x.end_find(Finder::Ready)))
                }
                (_, Some(note)) => {
                    let name = note_name(f64::from(note));
                    let (use_it, hear, again) = (x.clone(), x.clone(), x);
                    row.child(
                        w::button(ui, tr.fill("finder.use", &[("note", &name)]), move || use_it.use_note(note))
                            .variant("primary"),
                    )
                    .child(page.button("finder.hear", move || {
                        let sound = crate::audio::melody(&[note], None, None, &[]);
                        if let Err(e) = hear.hear(sound) {
                            hear.s.finder_error.set(e);
                        }
                    }))
                    .child(page.button("finder.another", move || again.find_note()))
                }
                (state, None) => {
                    let key = if state == Finder::Done { "finder.again" } else { "finder.find" };
                    row.child(page.button(key, move || x.find_note()).variant("primary"))
                }
            }
        });
        let seconds = Signal::new(Some(0.0f32));
        let card = w::card(ui).gap(10.0).padding(Insets::all(20.0));
        card.clone().bind(move || seconds.set(Some((s.finder_seconds.get() / 5.0) as f32)));
        let listening = w::column(ui)
            .gap(6.0)
            .child(w::heading(ui, 3, live))
            .child(w::text(ui, keep))
            .child(w::progress(ui, tr.t("finder.eyebrow"), seconds));
        card.child(self.panel_title("finder.title", "finder.close", move || x.open_panel(Panel::Finder)))
            .child(w::text(ui, tr.t("finder.lead")))
            .child(self.shown(move || s.finder.get() == Finder::Explaining, w::text(ui, tr.t("finder.explain"))))
            .child(self.shown(
                move || !s.finder_error.with(String::is_empty),
                w::text(ui, move || tr.known(&s.finder_error.get())).variant("error"),
            ))
            .child(self.shown(move || s.finder.get() == Finder::Listening, listening))
            .child(self.shown(
                move || s.finder.get() == Finder::Done,
                w::column(ui).gap(4.0).child(w::heading(ui, 3, answer)).child(w::text(ui, explain)),
            ))
            .child(actions)
    }

    fn requests(&self) -> El {
        let (ui, x) = (&self.ui, self.x.clone());
        let open = |key: &'static str, panel: Panel| {
            let x = x.clone();
            self.button(key, move || x.open_panel(panel))
        };
        let new = {
            let x = x.clone();
            self.button("app.new", move || x.choose(&data::lessons()[0]))
        };
        let column = w::column(ui)
            .gap(10.0)
            .align(Align::Center)
            .child(small(ui, self.tr.t("app.choose")))
            .child(
                centered(ui)
                    .child(new)
                    .child(open("app.teachSong", Panel::Songbook))
                    .child(open("app.upload", Panel::Importer))
                    .child(open("app.findNote", Panel::Finder)),
            );
        self.shown(move || !x.active(), column)
    }

    fn options(&self, open: Signal<bool>) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let body = w::column(ui).gap(12.0);
        let locked = {
            let x = x.clone();
            move |el: El| {
                let x = x.clone();
                el.disabled(move || x.active())
            }
        };
        let reset = {
            let x = x.clone();
            move || x.reset_feedback()
        };

        let language = linked(&body, move || s.locale.get(), move |i| s.locale.set(i));
        let names = LOCALES.iter().map(|l| l.1.to_owned()).collect();

        // The notes the current melody can start on.
        let base = {
            let (ui, locked, reset) = (ui.clone(), locked.clone(), reset.clone());
            region(&ui.clone(), move || s.lesson.with(|l| starting_bounds(&l.intervals)), move |&(min, max)| {
                let holder = w::column(&ui);
                let reset = reset.clone();
                let chosen = linked(
                    &holder,
                    move || (s.base.get() - min).max(0) as usize,
                    move |i| {
                        s.base.set(min + i as i32);
                        reset();
                    },
                );
                let notes = (min..=max).map(|n| note_name(f64::from(n))).collect();
                holder.child(w::field(
                    &ui,
                    tr.t("app.starting"),
                    locked(w::select(&ui, tr.t("app.starting"), notes, chosen)),
                ))
            })
        };

        let gentle = {
            let reset = reset.clone();
            linked(&body, move || s.gentle.get(), move |v| {
                s.gentle.set(v);
                reset();
            })
        };
        let hints = linked(&body, move || s.hints.get(), move |v| s.hints.set(v));
        let style = {
            let reset = reset.clone();
            linked(
                &body,
                move || usize::from(s.mode.get() == Mode::Phrase),
                move |i| {
                    s.mode.set(if i == 1 { Mode::Phrase } else { Mode::Echo });
                    reset();
                },
            )
        };
        let styles = vec![tr.t("app.style.echo"), tr.t("app.style.phrase")];

        let work = {
            let (ui, locked, x) = (ui.clone(), locked.clone(), x.clone());
            region(&ui.clone(), move || s.songs.with(|v| v.iter().map(|l| l.id.clone()).collect::<Vec<_>>()), move |_| {
                let library = Rc::new(untrack(|| {
                    let mut all = data::lessons().to_vec();
                    all.extend(s.songs.get());
                    all
                }));
                let titles = library
                    .iter()
                    .map(|l| {
                        let view = tr.lesson(l);
                        if l.imported() { format!("{} · {}", view.title, view.label) } else { view.title }
                    })
                    .collect();
                let holder = w::column(&ui);
                let (lib, find, x) = (library.clone(), library.clone(), x.clone());
                let chosen = linked(
                    &holder,
                    move || {
                        let id = s.lesson.with(|l| l.id.clone());
                        find.iter().position(|l| l.id == id).unwrap_or(0)
                    },
                    move |i| {
                        if let Some(next) = lib.get(i) {
                            x.choose(next);
                        }
                    },
                );
                holder.child(w::field(&ui, tr.t("app.work"), locked(w::select(&ui, tr.t("app.work"), titles, chosen))))
            })
        };

        let body = body
            .child(w::field(ui, tr.t("app.language"), locked(w::select(ui, tr.t("app.language"), names, language))))
            .child(base)
            .child(locked(w::check(ui, tr.t("app.shorter"), gentle)))
            .child(locked(w::check(ui, tr.t("app.hints"), hints)))
            .child(w::field(ui, tr.t("app.style"), locked(w::select(ui, tr.t("app.style"), styles, style))))
            .child(work)
            .child(small(ui, tr.t("app.options.hints")))
            .child(small(ui, tr.t("app.options.score")));
        w::disclosure(ui, tr.t("app.adjust"), body, open)
    }

    fn how(&self, open: Signal<bool>) -> El {
        let ui = &self.ui;
        let mut body = w::column(ui).gap(10.0);
        for key in ["app.how.p1", "app.how.p2", "app.how.p3", "app.spoken"] {
            body = body.child(small(ui, self.tr.t(key)));
        }
        w::disclosure(ui, self.tr.t("app.how"), body, open)
    }

    fn about(&self, open: Signal<bool>) -> El {
        let (ui, tr) = (&self.ui, self.tr);
        let app = self.x.app.clone();
        let body = w::column(ui)
            .gap(8.0)
            .align(Align::Center)
            .child(w::heading(ui, 3, "VoiceRemedy"))
            .child(w::text(ui, format!("{} {}", tr.t("app.about.version"), env!("CARGO_PKG_VERSION"))))
            .child(w::link(ui, tr.t("app.about.source"), move || app.open_url(SOURCE_URL, |_| {})))
            .child(w::text(ui, SIGN_OFF));
        w::disclosure(ui, tr.t("app.about"), body, open)
    }
}

/// What the coach heard, in one or two sentences.
fn heard(tr: Tr, result: &Option<coaching::SingingResult>, base: i32, intervals: &[i32]) -> String {
    let Some(r) = result else { return String::new() };
    if let Some(adjusted) = coaching::octave_adjustment(r, intervals) {
        let side = tr.t(if adjusted < base { "app.side.below" } else { "app.side.above" });
        return tr.fill("app.heard.octave", &[("side", &side)]);
    }
    if r.samples < MIN_SAMPLES {
        return tr.t("app.heard.short");
    }
    let percent = format!("{}%", round(r.accuracy.unwrap_or(0.0)));
    let verdict = coaching::assessment(r).replace('-', "");
    tr.fill("app.heard.score", &[("percent", &percent)]) + &tr.t(&format!("assess.{verdict}.detail"))
}

/// The whole window's content.
pub fn root(ui: &Ui, x: Rc<Session>) -> El {
    let s = x.s;
    // Which sections are open survives a change of language.
    let open = [Signal::new(false), Signal::new(false), Signal::new(false)];
    let built = Cell::new(0u32);
    let ui2 = ui.clone();
    let page = region(ui, move || s.locale.get(), move |&locale| {
        built.set(built.get() + 1);
        let _ = locale;
        let page = Page { ui: ui2.clone(), x: x.clone(), tr: Tr(s.locale) };
        let tr = page.tr;
        w::column(&ui2)
            .gap(20.0)
            .align(Align::Stretch)
            .child(page.header())
            .child(page.intro())
            .child(page.conversation())
            .child(page.panels())
            .child(page.requests())
            .child(page.options(open[0]))
            .child(page.how(open[1]))
            .child(page.about(open[2]))
            .child(small(&ui2, tr.t("app.footer")))
    });
    w::scroll(ui)
        .grow(1.0)
        .align(Align::Center)
        .child(page.layout(|l| l.max_width = remedy_ui::layout::Length::Px(760.0)).fill_width().padding(Insets::all(18.0)))
}

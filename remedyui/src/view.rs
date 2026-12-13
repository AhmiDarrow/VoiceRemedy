//! The one coaching screen. A change of language rebuilds the page; within it, text follows
//! the session and only the parts whose shape changes are rebuilt.

use std::cell::Cell;

use std::hash::Hash;
use std::rc::Rc;

use remedy_ui::a11y::{Action, Current, Live, Role, Semantics};
use remedy_ui::core::{CornerRadii, Insets, Rect};
use remedy_ui::layout::{Align, Justify, Length};
use remedy_ui::motion::{Pace, Target};
use remedy_ui::paint::{Origin3d, Perspective, Transform3d};
use remedy_ui::paint::Brush;
use remedy_ui::reactive::{Signal, untrack};
use remedy_ui::style::{States, StylePatch};
use remedy_ui::text::TextStylePatch;
use remedy_ui::view::RichText;
use remedy_ui::widgets::{self as w, Icon};
use remedy_ui::{El, Ui};

use crate::coaching::{self, Kind, Mode};
use crate::data;
use crate::i18n::{LOCALES, Tr};
use crate::importer::Importer;
use crate::look;
use crate::pitch::{midi_number, note_name, octave_number};
use crate::session::{Finder, MicStatus, Panel, Placement, Session, Stage};
use crate::song::starting_bounds;

pub const SOURCE_URL: &str = "https://github.com/AhmiDarrow/VoiceRemedy";
/// Not translated.
pub const SIGN_OFF: &str = "\"Hope this helps\" - Ahmi";
/// Below this width the page takes its phone layout (coach.css `max-width: 600px`).
pub const NARROW: f32 = 600.0;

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

/// CSS margins for elements: space kept outside the box.
pub trait Margin {
    fn margin_top(self, px: f32) -> Self;
}

impl Margin for El {
    fn margin_top(self, px: f32) -> El {
        self.layout(move |l| l.margin.top = px)
    }
}

thread_local! {
    /// Whether the window has the phone layout, kept by `root` from the window's size. Style
    /// and variant closures read this rather than the window (which is busy while it styles).
    static PHONE: std::cell::RefCell<Option<Signal<bool>>> = const { std::cell::RefCell::new(None) };
}

/// True while the window has the phone layout. Tracked.
pub fn narrow(_ui: &Ui) -> impl Fn() -> bool + Clone + 'static {
    let phone = PHONE.with(|p| *p.borrow());
    move || phone.is_some_and(|p| p.get())
}

/// The variant `wide`, or `slim` in the phone layout.
pub fn responsive(ui: &Ui, wide: &'static str, slim: &'static str) -> impl Fn() -> &'static str + 'static {
    let narrow = narrow(ui);
    move || if narrow() { slim } else { wide }
}

/// Text in one of the look's variants.
pub fn label(ui: &Ui, text: impl remedy_ui::view::IntoProp<String>, variant: &'static str) -> El {
    w::text(ui, text).variant(variant)
}

/// A button with an icon before (or, `trailing`, after) its label, in one of the look's
/// variants.
pub fn icon_button(
    ui: &Ui,
    icon: Option<Icon>,
    trailing: bool,
    text: impl remedy_ui::view::IntoProp<String>,
    variant: &'static str,
    on_press: impl Fn() + 'static,
) -> El {
    let text = text.into_prop();
    let words = ui.el("button_label").text(text.clone().map(RichText::plain));
    let mut b = ui
        .el("button")
        .variant(variant)
        .row()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(10.0)
        .layout(|l| l.min_height = Length::Px(44.0));
    let glyph = icon.map(|i| w::icon(ui, i, 17.0));
    if let (Some(g), false) = (&glyph, trailing) {
        b = b.child(g.clone());
    }
    b = b.child(words);
    if let (Some(g), true) = (glyph, trailing) {
        b = b.child(g);
    }
    let b = b.on_click(on_press).semantics(text.map(|l| Semantics::new(Role::Button).label(l).action(Action::Click)));
    if variant != "vr_primary" {
        return b;
    }
    // coach.css: on a phone, a primary button takes the whole width.
    let (slim, held) = (narrow(ui), b.clone());
    b.bind(move || {
        let width = if slim() { Length::Percent(1.0) } else { Length::Auto };
        let _ = held.clone().layout(move |l| l.width = width);
    })
}

#[derive(Clone)]
struct Page {
    ui: Ui,
    x: Rc<Session>,
    tr: Tr,
}

impl Page {
    fn button(&self, key: &'static str, variant: &'static str, on_press: impl Fn() + 'static) -> El {
        icon_button(&self.ui, None, false, self.tr.t(key), variant, on_press)
    }

    /// The top line: the name, and the coach's voice on or off.
    fn header(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        // One button whose icon and name follow the setting, so focus stays on it.
        let (on, off) = (w::icon(ui, Icon::Volume, 20.0), w::icon(ui, Icon::VolumeMuted, 20.0));
        let (a, b) = (on.clone(), off.clone());
        let toggle = ui
            .el("icon_button")
            .variant("vr_header")
            .row()
            .align(Align::Center)
            .justify(Justify::Center)
            .layout(|l| {
                l.min_width = Length::Px(44.0);
                l.min_height = Length::Px(44.0);
            })
            .child(on)
            .child(off)
            .on_click({
                let x = x.clone();
                move || {
                    x.voice_lost.set(false);
                    s.voice.update(|v| *v = !*v);
                }
            })
            .semantics(move || {
                Semantics::new(Role::Button)
                    .label(tr.t(if s.voice.get() { "app.voiceOff" } else { "app.voiceOn" }))
                    .action(Action::Click)
            })
            .bind(move || {
                let voice = s.voice.get();
                let _ = a.clone().hidden(!voice);
                let _ = b.clone().hidden(voice);
            })
            .disabled(move || x.active());
        w::row(ui)
            .semantics(Semantics::new(Role::Group).label("VoiceRemedy"))
            .variant("vr_header")
            .align(Align::Center)
            .child(label(ui, "VoiceRemedy", "vr_brand"))
            .child(w::spacer(ui))
            .child(toggle)
            .fill_width()
    }

    /// What the coach is saying, as the words on the page.
    fn caption(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let lesson = s.lesson.get();
        let shown = tr.lesson(&lesson);
        let said = |keys: Vec<String>| keys.iter().map(|key| tr.coach(key)).collect::<Vec<_>>().join(" ");
        if s.previewing.get() {
            return tr.t("app.caption.preview");
        }
        match s.stage.get() {
            Stage::Teaching if s.voice.get() || s.recall.get() => {
                let chosen = s.intro.get();
                said(if chosen.is_empty() { x.intro_keys() } else { chosen })
            }
            // The written guide: what the voice would say around the lesson's own words (how a
            // turn works, that the round is now one phrase), then the lesson.
            Stage::Teaching => {
                let chosen = s.intro.get();
                let keys = if chosen.is_empty() { x.intro_keys() } else { chosen };
                let around = said(keys.into_iter().filter(|k| k != lesson.voice_key()).collect());
                format!("{around} {} {}", shown.description, shown.tip).trim().to_owned()
            }
            Stage::Feedback => match s.result.get() {
                Some(r) => said(x.feedback_keys(&r).iter().map(|k| (*k).to_owned()).collect()),
                None => tr.t("app.caption.ready"),
            },
            Stage::Paused => tr.t("app.caption.paused"),
            // Waiting for the microphone is a sentence, not an instruction to glance at.
            Stage::Practice if s.mic.get() == MicStatus::Opening && !s.mic_known.get() => tr.t("app.strong.opening"),
            Stage::Practice => String::new(),
            // The day's look back says what it is before it starts, and a first visit is greeted.
            Stage::Ready if s.review.get() => tr.coach("review"),
            Stage::Ready if s.history.with(Vec::is_empty) => tr.coach("welcome"),
            // A hum or a slide is not "I'll play a note": it has its own few words.
            Stage::Ready if lesson.free() => shown.description,
            Stage::Ready => tr.t("app.caption.ready"),
        }
    }

    /// The one thing to read at a glance during a round: listen, sing this, breathe.
    fn instruction(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let shown = tr.lesson(&s.lesson.get());
        let phase = s.phase.get();
        let word = phase.and_then(|p| shown.lyrics.as_ref().and_then(|l| l.get(p.step).cloned()));
        match phase.map(|p| p.kind) {
            Some(Kind::Sing) => word.unwrap_or_else(|| tr.fill("app.strong.sing", &[("syllable", &shown.syllable)])),
            Some(Kind::Listen) => tr.t("app.strong.listen"),
            // "Hear it" is for a note just played; a hum has none.
            Some(Kind::Settle) if !s.lesson.with(|l| l.kind == "hum") => tr.t("app.strong.settle"),
            _ => tr.t("app.strong.rest"),
        }
    }

    /// Which way to go, in a word, where the eyes already are. Empty when there is nothing to
    /// say: between turns, with hints off, from memory, or when no note was asked for.
    fn direction(x: &Session, tr: Tr) -> String {
        let s = x.s;
        if !s.hints.get() || s.recall.get() || s.lesson.with(|l| l.free()) {
            return String::new();
        }
        // The same centre the note will be judged by, so a vibrato does not flicker the word.
        let cents = s
            .phase
            .get()
            .filter(|p| p.kind == Kind::Sing && s.elapsed.get() - p.start >= coaching::ONSET)
            .and_then(|_| s.centre.get());
        match cents {
            None => String::new(),
            Some(c) if c.abs() <= s.tolerance.get() => tr.t("app.dir.there"),
            Some(c) if c.abs() > 700.0 => tr.t("app.dir.far"),
            Some(c) if c < 0.0 => tr.t("app.dir.higher"),
            Some(_) => tr.t("app.dir.lower"),
        }
    }

    /// What a finished round is marked with under the stave: the note that needs care, and how
    /// much of the singing sat on the note.
    fn mark(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let Some(r) = s.result.get().filter(|r| s.stage.get() == Stage::Feedback && coaching::heard_enough(r)) else {
            return String::new();
        };
        if r.span.is_some() {
            return String::new();
        }
        let close = tr.fill("app.mark.close", &[("percent", &tr.percent(r.accuracy.unwrap_or(0.0)))]);
        match coaching::trouble_note(&r).filter(|_| coaching::assessment(&r) == "note") {
            Some(step) => format!("{} · {close}", tr.fill("app.mark.note", &[("n", &(step + 1).to_string())])),
            None => close,
        }
    }

    /// The lesson: its name, the coach's words (or, during a round, the one instruction), the
    /// stave, and what can be done next. During a round nothing moves.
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
        let placement = move || match s.placement.get() {
            Some(Placement::Fitted) => tr.t("app.place.fitted"),
            Some(Placement::Key) => tr.t("app.place.key"),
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
        let practising = move || s.stage.get() == Stage::Practice;
        let caption = {
            let x = x.clone();
            move || Self::caption(&x, tr)
        };
        let spoken_caption = caption.clone();
        let caption_el = label(ui, caption, "vr_caption")
            .variant(responsive(ui, "vr_caption", "vr_caption_narrow"))
            .fill_width()
            .semantics(move || {
                // Read out as it changes, except the sentences the coach's voice is saying.
                let spoken = matches!(s.stage.get(), Stage::Teaching | Stage::Feedback) && !s.previewing.get();
                let live = if s.voice.get() && s.locale.get() == 0 && spoken { Live::Off } else { Live::Polite };
                Semantics::new(Role::Label).label(spoken_caption()).live(live)
            });
        let instruction = {
            let x = x.clone();
            move || Self::instruction(&x, tr)
        };
        let read = instruction.clone();
        let instruction_el = w::heading(ui, 2, instruction)
            .variant(responsive(ui, "vr_instruction", "vr_instruction_narrow"))
            .semantics(move || Semantics::new(Role::Status).label(read()).live(Live::Polite));
        // One block, one place: the coach's sentence between rounds, the instruction during one.
        let slim = narrow(ui);
        let opening = move || s.mic.get() == MicStatus::Opening && !s.mic_known.get();
        let words = w::column(ui)
            .fill_width()
            .child(visible_when(caption_el, move || !practising() || opening()))
            .child(visible_when(instruction_el, move || practising() && !opening()));
        let held = words.clone();
        let words = words.bind(move || {
            // Room for two lines of the instruction at either size.
            let tall = if slim() { 116.0 } else { 150.0 };
            let _ = held.clone().layout(move |l| l.min_height = Length::Px(tall));
        });
        let status = |text: Rc<dyn Fn() -> String>, variant: &'static str| {
            let read = text.clone();
            label(ui, move || text(), variant).semantics(move || Semantics::new(Role::Status).label(read()).live(Live::Polite))
        };
        let left = {
            let x = x.clone();
            move || {
                if !practising() {
                    return String::new();
                }
                let n = (x.plan().last().map_or(0.0, |p| p.end) - s.elapsed.get()).ceil().max(0.0);
                tr.fill("app.time", &[("n", &format!("{n}"))])
            }
        };
        let direction = {
            let x = x.clone();
            move || Self::direction(&x, tr)
        };
        let mark = {
            let x = x.clone();
            move || Self::mark(&x, tr)
        };
        let progress = Signal::new(Some(0.0f32));
        let total = {
            let x = x.clone();
            move || x.plan().last().map_or(0.0, |p| p.end)
        };
        let stage = w::column(ui).variant("vr_stage").gap(0.0).align(Align::Stretch).fill_width();
        // A new lesson is a new leaf of the book: it swings in from its spine. (Not on a phone,
        // where the buttons stay fixed to the screen's edge; instant under reduced motion.)
        {
            let (leaf, ui, slim) = (stage.clone(), ui.clone(), narrow(ui));
            let shown = Cell::new(None::<String>);
            stage.clone().bind(move || {
                let id = s.lesson.with(|l| l.id.clone());
                let before = shown.replace(Some(id.clone()));
                if before.is_some_and(|b| b != id) && !untrack(&slim) {
                    leaf.set_transform_3d(
                        Transform3d::new().origin(Origin3d::LEFT).rotate_y(-24.0).perspective(Perspective::Distance(1600.0)),
                    );
                    let flat = leaf.clone();
                    leaf.animate_then(Target::RotateY(0.0), ui.motion(Pace::Emphasized), move || flat.clear_transform_3d());
                }
            });
        }
        stage.clone().bind(move || {
            let done = if practising() { (s.elapsed.get() / total().max(0.001)).clamp(0.0, 1.0) } else { 0.0 };
            progress.set(Some(done as f32));
        });
        let stave_height = narrow(ui);
        let stave_el = stave(ui, x.clone());
        let stave_held = stave_el.clone();
        let stave_el = stave_el.bind(move || {
            let _ = stave_held.clone().height(if stave_height() { 168.0 } else { 208.0 });
        });
        stage
            .semantics(Semantics::new(Role::Group).label(tr.t("app.sessionLabel")))
            .child(self.topic())
            .child(words.margin_top(14.0))
            .child(
                w::row(ui)
                    .fill_width()
                    .align(Align::Center)
                    .layout(|l| l.min_height = Length::Px(24.0))
                    .child(status(Rc::new(state), "vr_state")),
            )
            // Which way to go, in its own fixed place just above the notes, and how long is left.
            .child(
                w::row(ui)
                    .fill_width()
                    .align(Align::Center)
                    .layout(|l| l.min_height = Length::Px(26.0))
                    .child(status(Rc::new(direction), "vr_direction"))
                    .child(w::spacer(ui))
                    .child(label(ui, left, "vr_state")),
            )
            .child(stave_el.margin_top(6.0))
            .child(w::progress(ui, tr.t("app.progress"), progress))
            .child(visible_when(status(Rc::new(mark), "vr_state").margin_top(8.0), {
                let x = x.clone();
                move || !Self::mark(&x, tr).is_empty()
            }))
            .child(self.lyrics())
            .child(visible_when(status(Rc::new(placement), "vr_state").margin_top(12.0), move || {
                s.placement.get().is_some()
            }))
            .child(visible_when(
                label(ui, move || tr.known(&s.error.get()), "vr_error").fill_width().margin_top(12.0).semantics(move || {
                    Semantics::new(Role::Alert).label(tr.known(&s.error.get())).live(Live::Assertive)
                }),
                move || !s.error.with(String::is_empty),
            ))
            .child(self.actions())
            .child(self.melody_tools())
            .child(label(ui, privacy, "vr_privacy").fill_width().margin_top(18.0))
    }

    /// The lesson's name and how it is being practised, as one line of text.
    fn topic(&self) -> El {
        let (ui, tr, s) = (&self.ui, self.tr, self.x.s);
        let title = move || tr.lesson(&s.lesson.get()).title;
        // An imported section's label says where it starts; a drill's names its tune.
        let labelled = move || s.lesson.with(|l| l.imported() || l.drill_of.is_some());
        let small = move || tr.lesson(&s.lesson.get()).label;
        let mode = move || {
            if s.lesson.with(|l| l.free()) {
                return String::new();
            }
            tr.t(if s.recall.get() {
                "app.mode.recall"
            } else if s.mode.get() == Mode::Echo {
                "app.mode.echo"
            } else {
                "app.mode.phrase"
            })
        };
        w::wrap(ui)
            .gap(12.0)
            .align(Align::End)
            .child(w::heading(ui, 1, title).variant(responsive(ui, "vr_topic", "vr_topic_narrow")))
            .child(visible_when(label(ui, small, "vr_topic_small"), labelled))
            .child(label(ui, mode, "vr_topic_small"))
    }

    /// The words of a song, the one being sung set in ink.
    fn lyrics(&self) -> El {
        let (ui, tr, s) = (self.ui.clone(), self.tr, self.x.s);
        region(&self.ui, move || tr.lesson(&s.lesson.get()).lyrics.unwrap_or_default(), move |words| {
            let row = w::wrap(&ui)
                .gap(10.0)
                .align(Align::Center)
                .margin_top(12.0)
                .semantics(Semantics::new(Role::Group).label(tr.t("app.lyrics")));
            for (i, word) in words.iter().enumerate() {
                let current = move || s.stage.get() == Stage::Practice && s.phase.get().is_some_and(|p| p.step == i);
                let chip = label(&ui, word.clone(), "vr_word");
                let (held, name) = (chip.clone(), word.clone());
                let chip = chip
                    .bind(move || held.state(States::SELECTED, current()))
                    .semantics(move || {
                        let s = Semantics::new(Role::Label).label(name.clone());
                        if current() { s.current(Current::Step) } else { s }
                    });
                let _ = row.clone().child(chip);
            }
            if words.is_empty() { w::column(&ui) } else { row }
        })
    }

    /// What can be done now: one filled button, always first and in the same place, and the
    /// alternatives as plain text beside it.
    fn actions(&self) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let key = move || {
            let teaching_silent = s.stage.get() == Stage::Teaching && !s.voice.get();
            let result = s.result.get().map(|r| {
                (coaching::assessment(&r), s.lesson.with(|l| coaching::octave_adjustment(&r, &l.intervals)))
            });
            // 1: a drill can be left for its tune; 2: the day's look back for the person's lesson.
            let leave = if s.lesson.with(|l| l.drill_of.is_some()) { 1u8 } else { u8::from(s.looking_back.get()) * 2 };
            // Whether the main button would do more for this round than sing it again.
            let helps = s.result.get().is_some_and(|r| x.helps(&r));
            let busy = (x.active(), x.finding());
            // The take, if kept, and whether it is playing.
            let take = s.has_take.get().then(|| s.hearing.get());
            (s.stage.get(), teaching_silent, s.speaking.get(), s.previewing.get(), busy, result, take, leave, helps)
        };
        let sticky = narrow(&self.ui);
        let actions = region(&self.ui, key, move |&(stage, silent, speaking, previewing, (active, finding), result, take, leave, helps)| {
            let back = ["", "app.backToTune", "app.skipLookBack"][usize::from(leave)];
            let (ui, x, tr) = (&page.ui, &page.x, page.tr);
            let row = w::wrap(ui).gap(8.0).align(Align::Center).fill_width();
            let act = |key: &'static str, icon: Option<Icon>, trailing: bool, primary: bool, f: fn(&Rc<Session>)| {
                let x = x.clone();
                icon_button(ui, icon, trailing, tr.t(key), if primary { "vr_primary" } else { "vr_secondary" }, move || f(&x))
            };
            if silent {
                row.child(act("app.ready", Some(Icon::Mic), false, true, Session::ready_to_sing))
                    .child(act("app.pause", None, false, false, |x| x.stop()))
            } else if speaking && stage == Stage::Feedback {
                row.child(act("app.stopVoice", Some(Icon::Stop), false, true, |x| x.stop_voice()))
            } else if finding {
                row.child(act("finder.cancel", Some(Icon::Stop), false, true, |x| x.end_find(Finder::Ready)))
            } else if active {
                row.child(if previewing {
                    act("app.stopMelody", Some(Icon::Stop), false, true, |x| x.stop_preview())
                } else {
                    act("app.pause", Some(Icon::Stop), false, true, |x| x.stop())
                })
            } else if let (Stage::Feedback, Some((verdict, adjusted))) = (stage, result) {
                let next = match verdict {
                    _ if adjusted.is_some() => "app.matchOctave",
                    // Nothing to be helped with but another go.
                    _ if !helps => "app.again",
                    "great" | "humfound" | "glidesmooth" | "glideflip" => "app.next.great",
                    "no-signal" | "octave" => "app.next.find",
                    _ => "app.next.help",
                };
                let row = row.child(act(next, Some(Icon::ArrowRight), true, true, Session::next_step));
                let row = if next == "app.again" { row } else { row.child(act("app.again", None, false, false, Session::begin)) };
                let row = match take {
                    // While it plays, the same place stops it.
                    Some(true) => row.child(act("app.stopTake", Some(Icon::Stop), false, false, Session::hear_take)),
                    Some(false) => row.child(act("app.hearTake", Some(Icon::Headphones), false, false, Session::hear_take)),
                    None => row,
                };
                // A drill or a look back can always be left, passed or not.
                if back.is_empty() { row } else { row.child(act(back, None, false, false, |x| x.leave_drill())) }
            } else {
                let label = if stage == Stage::Paused { "app.resume" } else { "app.start" };
                let row = row.child(act(label, Some(Icon::Mic), false, true, Session::begin));
                if back.is_empty() { row } else { row.child(act(back, None, false, false, |x| x.leave_drill())) }
            }
        });
        // On a phone the actions stay in reach at the bottom of the screen.
        actions.fill_width().margin_top(22.0).variant(move || if sticky() { "vr_actions_sticky" } else { "" })
    }

    /// Hearing the tune without singing, and moving it lower or higher.
    fn melody_tools(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let bounds = move || s.lesson.with(|l| starting_bounds(&l.intervals));
        let step = |key: &'static str, by: i32| {
            let x = x.clone();
            self.button(key, "vr_secondary", move || x.nudge(by))
            .disabled(move || {
                let (min, max) = bounds();
                if by < 0 { s.base.get() <= min } else { s.base.get() >= max }
            })
        };
        let hear = {
            let x = x.clone();
            icon_button(ui, Some(Icon::Headphones), false, tr.t("app.hearMelody"), "vr_secondary", move || x.preview_melody())
                // From memory means not hearing it first.
                .disabled(move || s.recall.get())
        };
        let comfort = w::row(ui)
            .layout(|l| l.wrap = true)
            .gap(8.0)
            .child(step("app.lower", -1))
            .child(step("app.higher", 1))
            .semantics(Semantics::new(Role::Group).label(tr.t("app.comfort")));
        let tools = w::wrap(ui).variant("vr_tools").gap(8.0).align(Align::Center).fill_width().child(hear).child(comfort);
        // A hum or a slide has no tune to hear or to move.
        visible_when(tools.margin_top(14.0), move || !x.active() && !s.lesson.with(|l| l.free()))
    }

    fn panels(&self, importer: Importer) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let key = move || {
            let panel = s.panel.get();
            if x.active() && panel != Panel::Finder { Panel::None } else { panel }
        };
        region(&self.ui, key, move |panel| {
            let el = match panel {
                Panel::None => return w::column(&page.ui),
                Panel::Songbook => page.songbook(),
                Panel::Importer => importer.view(),
                Panel::Finder => page.finder(),
                Panel::Progress => page.progress(),
            };
            // Opened from the lesson's own button it can be below the fold: bring it into sight.
            let shown = el.clone();
            page.ui.after(std::time::Duration::ZERO, move || shown.scroll_into_view());
            el
        })
    }

    /// "Your voice so far": what the saved rounds say, one plain line each.
    fn progress(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let percent = move |v: f64| tr.percent(v);
        // Days are counted on the person's own calendar.
        let clock = Rc::new(crate::session::clock(ui));
        let lines: [ProgressLine; 6] = [
            |p, tr, _| Some(tr.fill("prog.rounds", &[("n", &p.rounds.to_string())])),
            |p, tr, _| (p.days > 0).then(|| tr.fill("prog.days", &[("n", &p.days.to_string())])),
            |p, tr, _| {
                p.range.map(|(low, high)| {
                    let (low, high) = (note_name(f64::from(low)), note_name(f64::from(high)));
                    tr.fill("prog.range", &[("low", &low), ("high", &high)])
                })
            },
            |p, tr, percent| {
                p.growth.map(|(early, recent)| {
                    tr.fill("prog.growth", &[("early", &percent(early)), ("recent", &percent(recent))])
                })
            },
            |p, tr, percent| {
                p.steps.zip(p.leaps).map(|(steps, leaps)| {
                    tr.fill("prog.moves", &[("steps", &percent(steps)), ("leaps", &percent(leaps))])
                })
            },
            |p, tr, _| (p.remembered > 0).then(|| tr.fill("prog.memory", &[("n", &p.remembered.to_string())])),
        ];
        let mut card = w::card(ui)
            .variant(responsive(ui, "vr_panel", "vr_panel_narrow"))
            .gap(12.0)
            .margin_top(25.0)
            .semantics(Semantics::new(Role::Group).label(tr.t("prog.title")))
            .child(self.panel_title("prog.title", "prog.close", move || x.open_panel(Panel::Progress)))
            .child(visible_when(label(ui, tr.t("prog.empty"), "vr_body"), move || {
                s.history.with(|h| coaching::progress(h).rounds == 0)
            }));
        for line in lines {
            let clock = clock.clone();
            let text = move || {
                s.history.with(|h| {
                    Some(coaching::progress_on(h, &*clock)).filter(|p| p.rounds > 0).and_then(|p| line(&p, tr, &percent))
                })
            };
            let shown = text.clone();
            card = card.child(visible_when(label(ui, move || text().unwrap_or_default(), "vr_body"), move || {
                shown().is_some()
            }));
        }
        card.child(label(ui, tr.t("prog.note"), "vr_hint_small"))
    }

    fn songbook(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let query = Signal::new(String::new());
        let field = w::text_input(ui, tr.t("songbook.find"))
            .purpose(remedy_ui::host::InputPurpose::Search)
            .placeholder(tr.t("songbook.placeholder"));
        let typed = field.clone();
        let field = field.on_change(move || query.set(typed.value()));
        let _ = field.el().variant("vr");
        let matching = move || {
            let q = query.get();
            data::CONTENT.songs.iter().enumerate().filter(|(_, s)| tr.song_matches(s, &q)).map(|(i, _)| i).collect::<Vec<_>>()
        };
        let count = move || {
            let n = matching().len();
            tr.fill(&tr.plural_key("songbook.count", n), &[("count", &n.to_string())])
        };
        let page = self.clone();
        let list = region(ui, matching, move |found| page.songs(found));
        let clear = field.clone();
        let empty = visible_when(
            w::wrap(ui)
                .gap(4.0)
                .align(Align::Center)
                .child(label(ui, tr.t("songbook.empty"), "vr_body"))
                .child(self.button("songbook.showAll", "vr_secondary", move || {
                    clear.set_value("");
                    query.set(String::new());
                }))
                .child(label(ui, ".", "vr_body")),
            move || matching().is_empty(),
        );
        let status = label(ui, count, "vr_hint_small")
            .semantics(move || Semantics::new(Role::Status).label(count()).live(Live::Polite));
        w::card(ui)
            .variant(responsive(ui, "vr_panel", "vr_panel_narrow"))
            .gap(12.0)
            .margin_top(25.0)
            .semantics(Semantics::new(Role::Group).label(tr.t("songbook.aria")))
            .child(self.panel_title("songbook.title", "songbook.close", move || x.open_panel(Panel::Songbook)))
            .child(label(ui, tr.t("songbook.lead"), "vr_body"))
            .child(w::field(ui, tr.t("songbook.find"), field.el()))
            .child(status)
            .child(list)
            .child(empty)
            .child(label(ui, tr.t("songbook.footer"), "vr_hint_small"))
    }

    fn songs(&self, found: &[usize]) -> El {
        let (ui, x, tr) = (&self.ui, &self.x, self.tr);
        let practised: Vec<String> = untrack(|| {
            x.s.history.with(|h| h.iter().filter(|r| coaching::heard_enough(r)).map(|r| r.exercise.clone()).collect())
        });
        let column = w::column(ui).gap(16.0);
        for song in found.iter().filter_map(|&i| data::CONTENT.songs.get(i)) {
            let entries: Vec<_> = data::lessons().iter().filter(|l| l.song_id.as_deref() == Some(&song.id)).collect();
            let Some(&whole) = entries.last() else { continue };
            let lines: Vec<_> = entries.iter().copied().filter(|l| !l.whole_song).collect();
            let count = lines.iter().filter(|l| practised.contains(&l.id)).count();
            let next = lines.iter().copied().find(|l| !practised.contains(&l.id)).unwrap_or(whole);
            let title = tr.song_title(song);
            let progress =
                tr.fill("songbook.progress", &[("count", &count.to_string()), ("total", &lines.len().to_string())]);
            let tried = tr.t(if practised.contains(&whole.id) { "songbook.wholeTried" } else { "songbook.wholeReady" });
            let start = if count > 0 { "songbook.continue" } else { "songbook.start" };
            let choose = x.clone();
            let buttons = w::wrap(ui).gap(10.0).align(Align::Center);
            for &lesson in &entries {
                let view = tr.lesson(lesson);
                let mut text = if lesson.whole_song {
                    tr.t(if song.melody_only { "songbook.theme" } else { "songbook.verse" })
                } else {
                    view.label.clone()
                };
                let mut name = format!("{title} · {}", view.label);
                if practised.contains(&lesson.id) {
                    text.push_str(" ✓");
                    name = format!("{name} · {}", tr.t("songbook.previously"));
                }
                let choose = x.clone();
                let button = icon_button(ui, None, false, text, "vr_secondary", move || choose.choose(lesson))
                    .semantics(Semantics::new(Role::Button).label(name).action(Action::Click));
                let _ = buttons.clone().child(button);
            }
            let entry = w::column(ui)
                .variant("vr_entry")
                .gap(6.0)
                .margin_top(6.0)
                .child(w::heading(ui, 3, title.clone()).variant("vr_song").margin_top(12.0))
                .child(label(ui, tr.song_skill(song), "vr_body"))
                .child(label(ui, format!("{progress} · {tried}"), "vr_hint_small"))
                .child(w::row(ui).fill_width().padding(Insets::symmetric(12.0, 0.0)).child(icon_button(
                    ui,
                    None,
                    false,
                    tr.fill(start, &[("title", &title)]),
                    "vr_primary",
                    move || choose.choose(next),
                )
                .style(StylePatch::new().text_size(13.0).padding(Insets::symmetric(12.0, 18.0)))))
                .child(buttons);
            let _ = column.clone().child(entry);
        }
        column
    }

    pub fn panel_title(&self, title: &str, close: &'static str, on_close: impl Fn() + 'static) -> El {
        panel_title(&self.ui, self.tr, title, close, on_close)
    }

    fn finder(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let live = move || s.finder_live.get().map_or_else(|| tr.t("finder.listening"), note_name);
        let keep = move || {
            let n = (5.0 - s.finder_seconds.get()).ceil();
            tr.fill("finder.keep", &[("n", &format!("{n}"))])
        };
        let answer = move || match s.finder_note.get() {
            Some(n) => tr.fill(
                "finder.heard",
                &[("note", &note_name(f64::from(n))), ("octave", &octave_number(f64::from(n)).to_string())],
            ),
            None => tr.t("finder.retry"),
        };
        let explain = move || tr.t(if s.finder_note.get().is_some() { "finder.explainDone" } else { "finder.need" });
        let page = self.clone();
        let actions = region(ui, move || (s.finder.get(), s.finder_note.get()), move |&(state, note)| {
            let (ui, x) = (&page.ui, page.x.clone());
            let row = w::wrap(ui).gap(25.0).align(Align::Center).margin_top(20.0);
            match (state, note) {
                (Finder::Explaining | Finder::Opening | Finder::Listening, _) => {
                    row.child(page.button("finder.cancel", "vr_finder_secondary", move || x.end_find(Finder::Ready)))
                }
                (_, Some(note)) => {
                    let name = note_name(f64::from(note));
                    let (use_it, hear, again) = (x.clone(), x.clone(), x);
                    row.child(icon_button(
                        ui,
                        Some(Icon::Check),
                        false,
                        tr.fill("finder.use", &[("note", &name)]),
                        "vr_finder_primary",
                        move || use_it.use_note(note),
                    ))
                    .child(icon_button(ui, Some(Icon::Volume), false, tr.t("finder.hear"), "vr_finder_secondary", move || {
                        let sound = crate::audio::melody(&[note], None, None, &[]);
                        if let Err(e) = hear.hear(sound) {
                            hear.s.finder_error.set(e);
                        }
                    }))
                    .child(page.button("finder.another", "vr_text", move || again.find_note()))
                }
                (state, None) => {
                    let key = if state == Finder::Done { "finder.again" } else { "finder.find" };
                    row.child(icon_button(ui, Some(Icon::Mic), false, tr.t(key), "vr_finder_primary", move || x.find_note()))
                }
            }
        });
        let seconds = Signal::new(Some(0.0f32));
        let card = w::card(ui).variant(responsive(ui, "vr_finder", "vr_finder_narrow")).gap(0.0).margin_top(25.0);
        card.clone().bind(move || seconds.set(Some((s.finder_seconds.get() / 5.0) as f32)));
        let listening = w::column(ui)
            .gap(10.0)
            .margin_top(22.0)
            .child(
                w::wrap(ui)
                    .gap(15.0)
                    .align(Align::Center)
                    .child(w::heading(ui, 3, live).variant("vr_finder_strong"))
                    .child(label(ui, keep, "vr_finder_text")),
            )
            .child(w::progress(ui, tr.t("finder.eyebrow"), seconds))
            .semantics(Semantics::new(Role::Group).live(Live::Polite));
        let close = {
            let x = x.clone();
            w::icon_button(ui, Icon::Close, tr.t("finder.close"), move || x.open_panel(Panel::Finder))
                .variant("vr_close")
                .layout(|l| {
                    l.min_width = Length::Px(44.0);
                    l.min_height = Length::Px(44.0);
                })
        };
        card.semantics(Semantics::new(Role::Group).label(tr.t("finder.title")))
            .child(
                w::row(ui)
                    .align(Align::Center)
                    .gap(12.0)
                    .child(label(ui, tr.t("finder.eyebrow"), "vr_eyebrow").grow(1.0))
                    .child(close),
            )
            .child(w::heading(ui, 2, tr.t("finder.title")).variant("vr_panel_title").padding(Insets::symmetric(13.0, 0.0)))
            .child(label(ui, tr.t("finder.lead"), "vr_finder_text"))
            .child(visible_when(
                label(ui, tr.t("finder.explain"), "vr_finder_text")
                    .margin_top(12.0)
                    .semantics(Semantics::new(Role::Status).label(tr.t("finder.explain")).live(Live::Polite)),
                move || s.finder.get() == Finder::Explaining,
            ))
            .child(visible_when(
                label(ui, move || tr.known(&s.finder_error.get()), "vr_error").margin_top(15.0).semantics(move || {
                    Semantics::new(Role::Alert).label(tr.known(&s.finder_error.get())).live(Live::Assertive)
                }),
                move || !s.finder_error.with(String::is_empty),
            ))
            .child(visible_when(listening, move || s.finder.get() == Finder::Listening))
            .child(visible_when(
                w::column(ui)
                    .variant("vr_answer")
                    .gap(7.0)
                    .margin_top(22.0)
                    .child(w::heading(ui, 3, answer).variant("vr_finder_answer"))
                    .child(label(ui, explain, "vr_finder_text")),
                move || s.finder.get() == Finder::Done,
            ))
            .child(actions)
    }

    /// Other ways in, as a plain list: only between rounds.
    fn requests(&self) -> El {
        let (ui, x) = (&self.ui, self.x.clone());
        let open = |key: &'static str, panel: Panel| {
            let x = x.clone();
            icon_button(ui, None, false, self.tr.t(key), "vr_request", move || x.open_panel(panel))
                .justify(Justify::Start)
                .fill_width()
        };
        let new = {
            let x = x.clone();
            icon_button(ui, None, false, self.tr.t("app.new"), "vr_request", move || x.choose(&data::lessons()[0]))
                .justify(Justify::Start)
                .fill_width()
        };
        let column = w::column(ui)
            .gap(0.0)
            .align(Align::Stretch)
            .fill_width()
            .margin_top(34.0)
            .child(label(ui, self.tr.t("app.choose"), "vr_list_head"))
            .child(new)
            .child(open("app.teachSong", Panel::Songbook))
            .child(open("app.upload", Panel::Importer))
            .child(open("app.findNote", Panel::Finder))
            .child(open("app.myProgress", Panel::Progress));
        visible_when(column, move || !x.active())
    }

    fn options(&self, open: Signal<bool>) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let body = w::column(ui).gap(16.0).fill_width().padding(Insets::symmetric(20.0, 0.0));
        let locked = {
            let x = x.clone();
            move |el: El| {
                let x = x.clone();
                el.layout(|l| l.min_height = Length::Px(44.0)).disabled(move || x.active())
            }
        };
        // The same, and also while the lesson is a hum or a slide, which these do not change.
        let tuned = {
            let x = x.clone();
            move |el: El| {
                let x = x.clone();
                el.layout(|l| l.min_height = Length::Px(44.0)).disabled(move || x.active() || s.lesson.with(|l| l.free()))
            }
        };
        let reset = {
            let x = x.clone();
            move || x.reset_feedback()
        };

        let language = linked(&body, move || s.locale.get(), move |i| s.locale.set(i));
        let names = LOCALES.iter().map(|l| l.1.to_owned()).collect();
        let font = linked(
            &body,
            move || s.font.with(|f| look::FONTS.iter().position(|c| c.0 == f).unwrap_or(0)),
            move |i| s.font.set(look::FONTS[i].0.to_owned()),
        );
        let faces = look::FONTS.iter().map(|f| f.2.to_owned()).collect();

        // The notes the current melody can start on.
        let base = {
            let (ui, locked, x) = (ui.clone(), tuned.clone(), x.clone());
            region(&ui.clone(), move || s.lesson.with(|l| starting_bounds(&l.intervals)), move |&(min, max)| {
                let holder = w::column(&ui);
                let x = x.clone();
                // A note chosen here is the person's wish, kept for the tunes that follow.
                let chosen = linked(
                    &holder,
                    move || (s.base.get() - min).max(0) as usize,
                    move |i| x.nudge(min + i as i32 - untrack(|| s.base.get())),
                );
                let notes = (min..=max).map(|n| note_name(f64::from(n))).collect();
                holder.child(w::field(&ui, tr.t("app.starting"), locked(w::select(&ui, tr.t("app.starting"), notes, chosen))))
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
        let living = linked(&body, move || s.living.get(), move |v| s.living.set(v));
        let keep = {
            let x = x.clone();
            linked(&body, move || s.keep.get(), move |v| {
                s.keep.set(v);
                if !v {
                    x.drop_take();
                }
            })
        };
        let style = {
            let reset = reset.clone();
            linked(
                &body,
                move || usize::from(s.mode.get() == Mode::Phrase),
                move |i| {
                    s.mode.set(if i == 1 { Mode::Phrase } else { Mode::Echo });
                    s.recall.set(false);
                    s.review.set(false);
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
                        // A drill shows the tune it was cut from.
                        let id = s.lesson.with(|l| l.drill_of.clone().unwrap_or_else(|| l.id.clone()));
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
            .child(w::field(ui, tr.t("app.font"), locked(w::select(ui, tr.t("app.font"), faces, font))))
            .child(
                w::wrap(ui)
                    .gap(20.0)
                    .align(Align::End)
                    .child(base)
                    .child(tuned(w::check(ui, tr.t("app.shorter"), gentle)))
                    .child(locked(w::check(ui, tr.t("app.hints"), hints)))
                    .child(w::field(ui, tr.t("app.style"), tuned(w::select(ui, tr.t("app.style"), styles, style))))
                    .child(work),
            )
            .child(locked(w::check(ui, tr.t("app.keepTake"), keep)))
            // The living page is drawn on desktops only.
            .child(visible_when(locked(w::check(ui, tr.t("app.living"), living)), || !cfg!(target_os = "android")))
            .child(label(ui, tr.t("app.options.take"), "vr_note"))
            .child(label(ui, tr.t("app.options.hints"), "vr_note"))
            .child(label(ui, tr.t("app.options.score"), "vr_note"));
        disclosure(ui, tr.t("app.adjust"), body, open)
    }

    fn how(&self, open: Signal<bool>) -> El {
        let ui = &self.ui;
        let mut body = w::column(ui).gap(10.0).fill_width().padding(Insets { top: 8.0, ..Insets::ZERO });
        for key in ["app.how.p1", "app.how.p2", "app.how.p6", "app.how.p5", "app.how.p3", "app.how.p4", "app.spoken"] {
            body = body.child(label(ui, self.tr.t(key), "vr_note"));
        }
        disclosure(ui, self.tr.t("app.how"), body, open)
    }

    fn about(&self, open: Signal<bool>) -> El {
        let (ui, tr) = (&self.ui, self.tr);
        let app = self.x.app.clone();
        let italic = |text: &str, variant: &'static str| {
            ui.el("label").variant(variant).text(RichText::plain("").styled(text, TextStylePatch::italic()))
        };
        let body = w::column(ui)
            .gap(8.0)
            .align(Align::Start)
            .fill_width()
            .padding(Insets { top: 16.0, bottom: 12.0, ..Insets::ZERO })
            .child(label(ui, "VoiceRemedy", "vr_about_name"))
            .child(label(ui, format!("{} {}", tr.t("app.about.version"), env!("CARGO_PKG_VERSION")), "vr_about"))
            .child(w::link(ui, tr.t("app.about.source"), move || app.open_url(SOURCE_URL, |_| {})))
            .child(italic(SIGN_OFF, "vr_sign").semantics(Semantics::new(Role::Label).label(SIGN_OFF)).margin_top(6.0))
            .child(self.updates());
        disclosure(ui, tr.t("app.about"), body, open)
    }

    /// About's update part: where an update stands, a check by hand, and Update (or Try again)
    /// when a newer version is offered. A build without the update key says so and offers neither.
    fn updates(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let state = x.updates.state;
        let line = label(ui, move || crate::update::describe(&state.get(), tr), "vr_about")
            .semantics(move || Semantics::new(Role::Status).label(crate::update::describe(&state.get(), tr)).live(Live::Polite));
        let column = w::column(ui).gap(8.0).align(Align::Start).fill_width().margin_top(10.0).child(line);
        if crate::update::PUBLIC_KEY.is_none() {
            return column;
        }
        let offer = |key: &'static str, failed: bool| {
            let (press, shown) = (x.clone(), x.clone());
            visible_when(self.button(key, "vr_primary", move || crate::update::update_now(&press)), move || {
                let now = state.get();
                matches!(now, remedy_ui::update::UpdateState::Failed(_)) == failed
                    && crate::update::can_update(&shown, &now)
            })
        };
        let check = {
            let x = x.clone();
            self.button("update.check", "vr_secondary", move || crate::update::check_now(&x))
        };
        column.child(offer("update.install", false)).child(offer("update.retry", true)).child(check)
    }
}

/// One line of the progress panel: its text for what the history says, or nothing to say.
type ProgressLine = fn(&coaching::Progress, Tr, &dyn Fn(f64) -> String) -> Option<String>;

/// One of the page's three closed sections: a line of text over a rule.
fn disclosure(ui: &Ui, title: String, body: El, open: Signal<bool>) -> El {
    w::disclosure(ui, title, body, open).variant("vr_options").align(Align::Stretch).fill_width()
}

/// A panel's heading with its close button.
pub fn panel_title(ui: &Ui, tr: Tr, title: &str, close: &'static str, on_close: impl Fn() + 'static) -> El {
    w::wrap(ui)
        .gap(15.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .fill_width()
        .child(w::heading(ui, 2, tr.t(title)).variant(responsive(ui, "vr_panel_title", "vr_panel_title_narrow")))
        .child(icon_button(ui, None, false, tr.t(close), "vr_secondary", on_close))
}

/// The stave: the tune as a line of music, and the voice written onto it as it is sung.
///
/// Each note of the tune has a place across the page and a bar at its height; the bar is as
/// thick as "close enough". Faint lines a whole step apart give the eye a scale. During a turn
/// the voice is an ink trace moving through the note's place: on the bar is on the note, above
/// it is sharp, below it flat, and the dot at its head is filled when it is on the note and
/// hollow when it is not, so nothing depends on colour. The trace stays when the round ends:
/// the page keeps a record of what was sung, and a note that needs care is ringed. A hum or a
/// slide has no bars, only the trace (a slide also shows the coach's own, faintly).
/// Decorative for a reader: the instruction, the direction word and the coach's sentence say
/// the same.
fn stave(ui: &Ui, x: Rc<Session>) -> El {
    const GUTTER: f32 = 14.0;
    const MARGIN: f32 = 3.0;
    w::canvas(ui, move |cx| {
        let s = x.s;
        let lesson = s.lesson.get();
        let base = s.base.get();
        let (stage, phase, pitch, elapsed) = (s.stage.get(), s.phase.get(), s.pitch.get(), s.elapsed.get());
        let result = s.result.get().filter(|_| stage == Stage::Feedback);
        let (width, height) = (cx.size.width, cx.size.height);
        let ink = look::color(cx.theme, "vr-ink");
        let rule = look::color(cx.theme, "vr-rule");
        let target = look::color(cx.theme, "vr-target");
        let fill = |list: &mut remedy_ui::paint::DisplayList, r: Rect, radius: f32, color| {
            list.fill_rounded(r, CornerRadii::all(radius), Brush::Solid(color));
        };

        // The stave is printed on its own patch of paper, so the living page behind does not
        // run through its lines.
        let paper = look::color(cx.theme, "vr-paper");
        fill(cx.list, Rect::new(0.0, 0.0, width, height), 4.0, paper.with_alpha(0.92));
        // How near the note counts as on it, in semitones: the bars are exactly this thick, so
        // they thin as the learner is asked for closer. A finished round keeps its own.
        let band = (result.as_ref().map_or_else(|| s.tolerance.get(), |r| r.tolerance()) / 100.0) as f32;
        let free = lesson.free();
        let hum = lesson.kind == "hum";
        // The heights the page covers, in semitones from the starting note.
        let (low, high) = if hum {
            (-5, 5)
        } else if free {
            (-5, lesson.intervals.iter().max().copied().unwrap_or(7) + 5)
        } else {
            (
                lesson.intervals.iter().min().copied().unwrap_or(0),
                lesson.intervals.iter().max().copied().unwrap_or(0),
            )
        };
        let semitone = (height - 16.0) / ((high - low) as f32 + 2.0 * MARGIN);
        let y_of = |from_start: f32| height - 8.0 - (from_start - (low as f32 - MARGIN)) * semitone;
        let (bottom, top) = (low as f32 - MARGIN, high as f32 + MARGIN);
        for step in (low - 2..=high + 2).filter(|k| k.rem_euclid(2) == 0) {
            let y = y_of(step as f32).round();
            cx.list.fill_rect(Rect::new(GUTTER, y, width, y + 1.0), Brush::Solid(rule));
        }

        let count = if free { 1 } else { lesson.intervals.len().max(1) };
        let slot = (width - GUTTER) / count as f32;
        let note_of = |step: usize| if free { 0 } else { lesson.intervals.get(step).copied().unwrap_or(0) };

        // What is on the page belongs to one round: a new round starts clean, and so does
        // anything that is not a round or its feedback.
        let mut marks = x.marks.borrow_mut();
        let singing = stage == Stage::Practice;
        // While singing, the voice is shown only as a hint: not with hints off, and not in a
        // round from memory, which also keeps the tune itself off the page (all but its first
        // note) until it has been sung. Afterwards the page shows everything.
        let from_memory = s.recall.get() && stage != Stage::Feedback;
        let shown = stage == Stage::Feedback || (s.hints.get() && !s.recall.get());
        if (singing && !marks.singing) || (!singing && stage != Stage::Feedback) || marks.traces.len() != count {
            marks.traces = vec![Vec::new(); count];
            marks.origin = None;
        }
        marks.singing = singing;
        // (After the voice has had its moment to arrive, as the measuring allows; until then
        // the microphone may still be hearing the chime.)
        let turn = phase.filter(|p| singing && p.kind == Kind::Sing && elapsed - p.start >= coaching::ONSET);
        // How thick a bar is drawn: the band, or the thinnest that can be seen.
        let half = (band * semitone).max(2.0);
        if let Some(p) = turn
            && pitch != marks.last
            && pitch.hz > 0.0
            && pitch.clarity >= 0.84
        {
            let step = if free { 0 } else { p.step.min(count - 1) };
            let through = ((elapsed - p.start) / (p.end - p.start).max(0.001)).clamp(0.0, 1.0) as f32;
            let heard = midi_number(pitch.hz);
            let origin = *marks.origin.get_or_insert(heard);
            let from_note = if hum { heard - origin } else { heard - f64::from(base + note_of(step)) };
            // Every pass over a note stays on the page: the verdict counts them all.
            marks.traces[step].push((through, from_note as f32));
        }
        marks.last = pitch;

        // The tune: a bar for each note, the one being sung (or shown) at full strength.
        let current = phase.filter(|_| singing).map(|p| p.step);
        let ringed = result.as_ref().and_then(|r| coaching::trouble_note(r).filter(|_| coaching::assessment(r) == "note"));
        if !free {
            for step in (0..count).filter(|&step| !from_memory || step == 0) {
                let (x0, y) = (GUTTER + step as f32 * slot, y_of(note_of(step) as f32));
                let strength = if current == Some(step) || !singing { 1.0 } else { 0.6 };
                let bar = Rect::new(x0 + 2.0, y - half, x0 + slot - 2.0, y + half);
                fill(cx.list, bar, 2.0, target.with_alpha(strength));
                if ringed == Some(step) {
                    // Round the note and where the voice sat on it.
                    let sat = result
                        .as_ref()
                        .and_then(|r| r.notes.get(step).and_then(|n| n.offset))
                        .map_or(y, |offset| y_of((note_of(step) as f32 + offset as f32 / 100.0).clamp(bottom, top)));
                    let around = Rect::new(
                        x0,
                        (y.min(sat) - half - 8.0).max(1.0),
                        x0 + slot,
                        (y.max(sat) + half + 8.0).min(height - 1.0),
                    );
                    cx.list.border(around, CornerRadii::all(4.0), 1.5, ink);
                }
            }
        } else if !hum {
            // The coach's slide, as the shape to follow: up to the top and back.
            let reach = lesson.intervals.iter().max().copied().unwrap_or(7) as f32;
            for i in 0..=60 {
                let through = i as f32 / 60.0;
                let at = reach * (1.0 - (through * std::f32::consts::TAU).cos()) / 2.0;
                let (px, py) = (GUTTER + 2.0 + through * (slot - 4.0), y_of(at));
                fill(cx.list, Rect::new(px - 1.5, py - 1.5, px + 1.5, py + 1.5), 1.5, target.with_alpha(0.45));
            }
        }

        // The voice: an ink trace through each note's place, and a dot at its head.
        for (step, trace) in marks.traces.iter().enumerate().filter(|_| shown) {
            let x0 = GUTTER + step as f32 * slot;
            let place = |through: f32, from_note: f32| {
                let at = (note_of(step) as f32 + from_note).clamp(bottom, top);
                (x0 + 2.0 + through * (slot - 4.0), y_of(at))
            };
            for &(through, from_note) in trace {
                let (px, py) = place(through, from_note);
                fill(cx.list, Rect::new(px - 1.25, py - 1.25, px + 1.25, py + 1.25), 1.25, ink);
            }
            if let (Some(&(through, from_note)), true) = (trace.last(), turn.is_some() && (free || current == Some(step))) {
                let (px, py) = place(through, from_note);
                let dot = Rect::new(px - 5.0, py - 5.0, px + 5.0, py + 5.0);
                // Filled when it is on the bar as the bar is drawn, so the two never disagree.
                let off = s.centre.get().map_or(from_note, |c| (c / 100.0) as f32);
                if free || off.abs() * semitone <= half {
                    fill(cx.list, dot, 5.0, ink);
                } else {
                    fill(cx.list, dot, 5.0, paper);
                    cx.list.border(dot, CornerRadii::all(5.0), 2.0, ink);
                }
            }
        }
        // A finished round that left no trace here (it was sung before this page was drawn):
        // a short stroke where the voice typically sat on each note.
        if let Some(r) = result.as_ref().filter(|_| marks.traces.iter().all(Vec::is_empty)) {
            for n in r.notes.iter().filter(|n| n.step < count) {
                let Some(offset) = n.offset else { continue };
                let x0 = GUTTER + n.step as f32 * slot;
                let at = (note_of(n.step) as f32 + offset as f32 / 100.0).clamp(bottom, top);
                let (middle, y) = (x0 + slot / 2.0, y_of(at));
                let reach = (slot / 2.0 - 3.0).clamp(2.0, 14.0);
                fill(cx.list, Rect::new(middle - reach, y - 1.5, middle + reach, y + 1.5), 1.5, ink);
            }
        }
        // The microphone: one thin measure at the left edge, as tall as the voice is loud.
        if singing {
            let tall = ((pitch.level as f32 * 9.0).min(1.0) * (height - 16.0)).max(2.0);
            fill(cx.list, Rect::new(2.0, height - 8.0 - tall, 5.0, height - 8.0), 1.5, ink.with_alpha(0.55));
        }
    })
    .fill_width()
    .semantics(Semantics::new(Role::Image).hidden(true))
}

/// The whole window's content.
pub fn root(ui: &Ui, x: Rc<Session>) -> El {
    let s = x.s;
    let phone = Signal::new(false);
    PHONE.with(|p| *p.borrow_mut() = Some(phone));
    // Which sections are open survives a change of language, and so does a loaded song.
    let open = [Signal::new(false), Signal::new(false), Signal::new(false)];
    let importer = Importer::new(x.clone(), Tr(s.locale));
    {
        let importer = importer.clone();
        x.leaving.borrow_mut().push(Rc::new(move || importer.cancel()));
    }
    let built = Cell::new(0u32);
    let ui2 = ui.clone();
    let page = region(ui, move || s.locale.get(), move |&locale| {
        built.set(built.get() + 1);
        let _ = locale;
        let page = Page { ui: ui2.clone(), x: x.clone(), tr: Tr(s.locale) };
        let tr = page.tr;
        let main = w::column(&ui2)
            .gap(0.0)
            .align(Align::Stretch)
            .fill_width()
            .layout(|l| l.max_width = Length::Px(720.0))
            .child(page.header())
            .child(page.conversation())
            .child(page.panels(importer.clone()))
            .child(page.requests())
            .child(page.options(open[0]))
            .child(page.how(open[1]))
            .child(page.about(open[2]));
        let slim = narrow(&ui2);
        let held = main.clone();
        let main = main.bind(move || {
            let pad = if slim() {
                Insets { top: 6.0, bottom: 15.0, start: 20.0, end: 20.0 }
            } else {
                Insets { top: 14.0, bottom: 20.0, start: 48.0, end: 48.0 }
            };
            let _ = held.clone().padding(pad);
        });
        let footer = ui2
            .el("label")
            .variant("vr_footer")
            .text(RichText::plain("").styled(&tr.t("app.footer"), TextStylePatch::italic()))
            .semantics(Semantics::new(Role::Label).label(tr.t("app.footer")))
            .fill_width()
            .layout(|l| l.max_width = Length::Px(720.0))
            .padding(Insets { top: 24.0, bottom: 25.0, start: 48.0, end: 48.0 });
        let banner = crate::update::banner(&ui2, &x, tr)
            .fill_width()
            .padding(Insets::symmetric(12.0, 22.0))
            .layout(|l| l.max_width = Length::Px(1060.0));
        w::column(&ui2)
            .gap(0.0)
            .align(Align::Center)
            .fill_width()
            .child(banner)
            .child(main)
            .child(footer)
    });
    let sized = ui.clone();
    w::scroll(ui).grow(1.0).align(Align::Stretch).child(page).bind(move || {
        let width = sized.window_size().width;
        phone.set_if_changed(width > 0.0 && width < NARROW);
    })
}

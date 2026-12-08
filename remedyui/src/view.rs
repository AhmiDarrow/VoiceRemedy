//! The one coaching screen. A change of language rebuilds the page; within it, text follows
//! the session and only the parts whose shape changes are rebuilt.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::hash::Hash;
use std::rc::Rc;

use remedy_ui::a11y::{Action, Current, Live, Role, Semantics};
use remedy_ui::core::{CornerRadii, Insets, Point, Rect};
use remedy_ui::layout::{Align, Justify, Length};
use remedy_ui::paint::{Brush, Stop};
use remedy_ui::reactive::{Signal, untrack};
use remedy_ui::style::{LetterSpacing, States, StylePatch};
use remedy_ui::text::TextStylePatch;
use remedy_ui::view::RichText;
use remedy_ui::widgets::{self as w, Icon};
use remedy_ui::{El, Ui};

use crate::coaching::{self, Kind, MIN_SAMPLES, Mode};
use crate::data;
use crate::i18n::{LOCALES, Tr};
use crate::importer::Importer;
use crate::look;
use crate::pitch::{midi_number, note_name, octave_number};
use crate::session::{Finder, MicStatus, Panel, Placement, Session, Stage, State};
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

/// Japanese, Korean and Chinese text is not letter-spaced (coach.css `:lang(ja)` rules).
fn unspaced(el: El, locale: Signal<usize>) -> El {
    if ["ja", "ko", "zh-CN"].contains(&LOCALES[untrack(|| locale.get())].0) {
        el.style(StylePatch::new().letter_spacing(LetterSpacing::Px(0.0)))
    } else {
        el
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

    fn header(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        // One button whose icon and name follow the setting, so focus stays on it.
        let (on, off) = (w::icon(ui, Icon::Volume, 21.0), w::icon(ui, Icon::VolumeMuted, 21.0));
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
            .on_click(move || s.voice.update(|v| *v = !*v))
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
        let narrow = narrow(ui);
        let wide = narrow.clone();
        w::row(ui)
            .semantics(Semantics::new(Role::Group).label("VoiceRemedy"))
            .variant(responsive(ui, "vr_header", "vr_header_narrow"))
            .gap(24.0)
            .align(Align::Center)
            .child(
                w::row(ui)
                    .gap(10.0)
                    .align(Align::Center)
                    .child(w::icon(ui, Icon::AudioLines, 24.0).variant("vr_brand"))
                    .child(unspaced(label(ui, "VoiceRemedy", "vr_brand"), s.locale)),
            )
            .child(w::spacer(ui))
            .child(visible_when(label(ui, tr.t("app.tagline"), "vr_tagline"), move || !wide()))
            .child(toggle)
            .layout(move |l| {
                let _ = &narrow;
                l.max_width = Length::Px(1060.0);
            })
            .fill_width()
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
        let narrow = narrow(ui);
        let intro = label(ui, tr.t("app.intro"), "vr_intro").variant(responsive(ui, "vr_intro", "vr_intro_narrow"));
        let held = intro.clone();
        let intro = intro.bind(move || {
            let slim = narrow();
            let _ = held.clone().layout(move |l| l.max_width = if slim { Length::Px(280.0) } else { Length::Auto });
        });
        w::column(ui)
            .gap(0.0)
            .align(Align::Center)
            .child(unspaced(label(ui, tr.t("app.kicker"), "vr_kicker"), s.locale))
            .child(unspaced(
                w::heading(ui, 1, title)
                    .variant(responsive(ui, "vr_title", "vr_title_narrow"))
                    .padding(Insets { top: 16.0, bottom: 12.0, ..Insets::ZERO }),
                s.locale,
            ))
            .child(intro)
            .padding(Insets { bottom: 30.0, ..Insets::ZERO })
    }

    fn caption(x: &Session, tr: Tr) -> String {
        let s = x.s;
        let lesson = s.lesson.get();
        let shown = tr.lesson(&lesson);
        if s.previewing.get() {
            return tr.t("app.caption.preview");
        }
        match s.stage.get() {
            Stage::Teaching if s.voice.get() || s.recall.get() => tr.coach(&x.intro_key()),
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
                    Kind::Listen if s.recall.get() => "app.caption.recallListen",
                    Kind::Listen => "app.caption.listen",
                    Kind::Settle => "app.caption.settle",
                    Kind::Rest => "app.caption.rest",
                    _ => "app.caption.practice",
                }),
                None => tr.t("app.caption.practice"),
            },
            // The day's look back says what it is before it starts.
            Stage::Ready if s.review.get() => tr.coach("review"),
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

    /// The coach's breathing circle: lavender, green while it listens, breathing while it
    /// speaks (still under reduced motion). Decorative: the label beside it says the same.
    fn presence_circle(&self) -> El {
        let (ui, s) = (&self.ui, self.x.s);
        let slim = narrow(ui);
        let size = {
            let slim = slim.clone();
            move || if slim() { 76.0f32 } else { 92.0 }
        };
        let hearing = move || s.phase.get().is_some_and(|p| p.kind == Kind::Sing) && !s.speaking.get();
        let talking = move || s.speaking.get();
        let halo = 16.0f32;
        let paint_size = size.clone();
        let canvas = w::canvas(ui, move |cx| {
            let d = paint_size();
            let (light, deep, ring) = if hearing() {
                ("vr-hearing-light", "vr-hearing-deep", "vr-halo")
            } else {
                ("vr-presence-light", "vr-presence-deep", "vr-halo")
            };
            // coach-breathe: 2 s, ease in and out, scale 1.04 and a wider halo at the middle.
            let p = if talking() && !cx.reduced_motion {
                cx.request_next_frame();
                let t = cx.time.as_secs_f32() / 2.0 * std::f32::consts::TAU;
                (1.0 - t.cos()) / 2.0
            } else {
                0.0
            };
            let (cxm, cym) = (cx.size.width / 2.0, cx.size.height / 2.0);
            let r = d / 2.0 * (1.0 + 0.04 * p);
            let spread = 10.0 + 6.0 * p;
            let ring = look::color(cx.theme, ring).with_alpha(0.3 + 0.03 * p);
            let outer = Rect::new(cxm - r - spread, cym - r - spread, cxm + r + spread, cym + r + spread);
            cx.list.fill_rounded(outer, CornerRadii::all(r + spread), Brush::Solid(ring));
            let disc = Rect::new(cxm - r, cym - r, cxm + r, cym + r);
            let center = Point::new(disc.min.x + 0.6 * r, disc.min.y + 0.5 * r);
            let stops = vec![
                Stop { offset: 0.0, color: look::color(cx.theme, light) },
                Stop { offset: 1.0, color: look::color(cx.theme, deep) },
            ];
            cx.list.fill_rounded(disc, CornerRadii::all(r), Brush::Radial { center, radius: 2.05 * r, stops });
        })
        .row()
        .align(Align::Center)
        .justify(Justify::Center)
        .child(w::icon(ui, Icon::AudioLines, 48.0).variant(move || if hearing() { "vr_hearing" } else { "vr_presence" }))
        .semantics(Semantics::new(Role::Image).hidden(true));
        let held = canvas.clone();
        canvas.bind(move || {
            let d = size() + 2.0 * halo;
            let _ = held.clone().width(d).height(d);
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
        let teacher = {
            let x = x.clone();
            move || Self::presence(&x, tr)
        };
        let caption = {
            let x = x.clone();
            move || Self::caption(&x, tr)
        };
        let spoken_caption = caption.clone();
        let slim = narrow(ui);
        let caption_el = label(ui, caption, "vr_caption")
            .variant(responsive(ui, "vr_caption", "vr_caption_narrow"))
            .fill_width()
            .semantics(move || {
                // Read out as it changes only while the voice is off.
                let live = if s.voice.get() { Live::Off } else { Live::Polite };
                Semantics::new(Role::Label).label(spoken_caption()).live(live)
            });
        let held = caption_el.clone();
        let caption_el = caption_el.bind(move || {
            let tall = !slim();
            let _ = held.clone().layout(move |l| l.min_height = if tall { Length::Px(100.0) } else { Length::Auto });
        });
        let status = |text: Box<dyn Fn() -> String>| {
            let text: Rc<dyn Fn() -> String> = text.into();
            let read = text.clone();
            label(ui, move || text(), "vr_state").fill_width().semantics(move || Semantics::new(Role::Status).label(read()).live(Live::Polite))
        };
        let page = self.clone();
        w::card(ui)
            .variant(responsive(ui, "vr_conversation", "vr_conversation_narrow"))
            .gap(0.0)
            .align(Align::Center)
            .semantics(Semantics::new(Role::Group).label(tr.t("app.sessionLabel")))
            .child(self.presence_circle())
            .child(
                w::row(ui)
                    .gap(12.0)
                    .align(Align::Center)
                    .padding(Insets { top: 6.0, ..Insets::ZERO })
                    .child(label(ui, tr.t("app.coach"), "vr_coach"))
                    .child(label(ui, teacher, "vr_presence")),
            )
            .child(caption_el.padding(Insets::symmetric(20.0, 0.0)))
            .child(status(Box::new(state)))
            .child(self.topic())
            .child(visible_when(status(Box::new(placement)).padding(Insets { top: 12.0, ..Insets::ZERO }), move || {
                s.placement.get().is_some()
            }))
            .child(visible_when(
                label(ui, move || tr.known(&s.error.get()), "vr_error").fill_width().semantics(move || {
                    Semantics::new(Role::Alert).label(tr.known(&s.error.get())).live(Live::Assertive)
                }),
                move || !s.error.with(String::is_empty),
            ))
            .child(region(ui, move || s.stage.get() == Stage::Practice, {
                let page = page.clone();
                move |&on| if on { page.listening() } else { w::column(&page.ui) }
            }))
            .child(visible_when(
                w::row(ui)
                    .variant("vr_heard")
                    .gap(12.0)
                    .align(Align::Start)
                    .fill_width()
                    .child(w::icon(ui, Icon::Mic, 18.0).variant("vr_heard"))
                    .child(
                        label(
                            ui,
                            move || {
                                s.history.with(|h| heard(tr, &s.result.get(), s.base.get(), &s.lesson.get().intervals, h))
                            },
                            "vr_heard",
                        )
                        .grow(1.0),
                    ),
                move || s.stage.get() == Stage::Feedback && s.result.get().is_some(),
            ))
            .child(visible_when(round_picture(ui, s.result).margin_top(12.0), move || {
                s.stage.get() == Stage::Feedback && s.result.get().is_some_and(|r| r.samples >= MIN_SAMPLES)
            }))
            .child(self.lyrics())
            .child(self.actions())
            .child(self.melody_tools())
            .child(label(ui, privacy, "vr_privacy").fill_width().padding(Insets { top: 19.0, ..Insets::ZERO }))
    }

    fn topic(&self) -> El {
        let (ui, tr, s) = (&self.ui, self.tr, self.x.s);
        let title = move || tr.lesson(&s.lesson.get()).title;
        // An imported section's label says where it starts; a drill's names its tune.
        let imported = move || s.lesson.with(|l| l.imported() || l.drill_of.is_some());
        let small = move || tr.lesson(&s.lesson.get()).label;
        let mode = move || {
            tr.t(if s.recall.get() {
                "app.mode.recall"
            } else if s.mode.get() == Mode::Echo {
                "app.mode.echo"
            } else {
                "app.mode.phrase"
            })
        };
        w::wrap(ui)
            .gap(8.0)
            .justify(Justify::Center)
            .align(Align::Center)
            .child(w::icon(ui, Icon::Music, 15.0).variant("vr_soft"))
            .child(label(ui, title, "vr_topic"))
            .child(visible_when(label(ui, small, "vr_topic_small"), imported))
            .child(label(ui, mode, "vr_pill"))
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
            if s.recall.get() {
                return tr.t("app.hint.recall");
            }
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
        let column = w::column(ui).variant("vr_listening").gap(8.0).align(Align::Stretch).fill_width();
        let progress = Signal::new(Some(0.0f32));
        column.clone().bind(move || {
            let end = total().max(0.001);
            progress.set(Some((s.elapsed.get() / end).clamp(0.0, 1.0) as f32));
        });
        column
            .padding(Insets::all(18.0))
            .child(w::row(ui).justify(Justify::Center).child(voice_bars(ui, s.pitch)))
            .child(visible_when(pitch_lane(ui, s), move || s.hints.get() && !s.recall.get()))
            .child(w::heading(ui, 3, strong).variant("vr_strong"))
            .child(label(ui, hint, "vr_hint"))
            .child(label(ui, left, "vr_time").padding(Insets { top: 9.0, ..Insets::ZERO }))
            .child(w::progress(ui, tr.t("app.progress"), progress).padding(Insets { top: 10.0, ..Insets::ZERO }))
    }

    fn lyrics(&self) -> El {
        let (ui, tr, s) = (self.ui.clone(), self.tr, self.x.s);
        region(&self.ui, move || tr.lesson(&s.lesson.get()).lyrics.unwrap_or_default(), move |words| {
            let row = w::wrap(&ui)
                .gap(5.0)
                .justify(Justify::Center)
                .align(Align::Center)
                .padding(Insets { top: 20.0, ..Insets::ZERO })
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

    fn actions(&self) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let key = move || {
            let teaching_silent = s.stage.get() == Stage::Teaching && !s.voice.get();
            let result = s.result.get().map(|r| {
                (coaching::assessment(&r), s.lesson.with(|l| coaching::octave_adjustment(&r, &l.intervals)))
            });
            let drilling = s.lesson.with(|l| l.drill_of.is_some());
            (s.stage.get(), teaching_silent, s.speaking.get(), s.previewing.get(), x.active(), result, s.has_take.get(), drilling)
        };
        let sticky = narrow(&self.ui);
        let actions = region(&self.ui, key, move |&(stage, silent, speaking, previewing, active, result, has_take, drilling)| {
            let (ui, x, tr) = (&page.ui, &page.x, page.tr);
            let row = w::wrap(ui)
                .gap(14.0)
                .justify(Justify::Center)
                .align(Align::Center)
                .fill_width();
            let act = |key: &'static str, icon: Option<Icon>, trailing: bool, primary: bool, f: fn(&Rc<Session>)| {
                let x = x.clone();
                icon_button(ui, icon, trailing, tr.t(key), if primary { "vr_primary" } else { "vr_secondary" }, move || f(&x))
            };
            if silent {
                row.child(act("app.ready", Some(Icon::Mic), false, true, Session::ready_to_sing))
                    .child(act("app.pause", None, false, false, |x| x.stop()))
            } else if speaking && stage == Stage::Feedback {
                row.child(act("app.stopVoice", Some(Icon::Stop), false, true, |x| x.stop_voice()))
            } else if active {
                row.child(if previewing {
                    act("app.stopMelody", Some(Icon::Stop), false, true, |x| x.stop_preview())
                } else {
                    act("app.pause", Some(Icon::Stop), false, true, |x| x.stop())
                })
            } else if let (Stage::Feedback, Some((verdict, adjusted))) = (stage, result) {
                let next = match verdict {
                    "great" => "app.next.great",
                    "no-signal" | "octave" => "app.next.find",
                    _ => "app.next.help",
                };
                let row = row.child(act(next, Some(Icon::ArrowRight), true, true, Session::next_step));
                if let Some(base) = adjusted {
                    let x = x.clone();
                    let _ = row.clone().child(page.button("app.matchOctave", "vr_secondary", move || x.match_octave(base)));
                }
                let row = row.child(act("app.again", None, false, false, Session::begin));
                let row = if has_take {
                    row.child(act("app.hearTake", Some(Icon::Headphones), false, false, Session::hear_take))
                } else {
                    row
                };
                // A drill can always be left for its tune, passed or not.
                if drilling { row.child(act("app.backToTune", None, false, false, |x| x.leave_drill())) } else { row }
            } else {
                let label = if stage == Stage::Paused { "app.resume" } else { "app.start" };
                let row = row.child(act(label, Some(Icon::Mic), false, true, Session::begin));
                if drilling { row.child(act("app.backToTune", None, false, false, |x| x.leave_drill())) } else { row }
            }
        });
        // On a phone the actions stay in reach at the bottom of the screen. Sticky keeps to its
        // parent's box, so it is the card's own child that sticks, as in coach.css.
        actions.fill_width().margin_top(28.0).variant(move || if sticky() { "vr_actions_sticky" } else { "" })
    }

    fn melody_tools(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let bounds = move || s.lesson.with(|l| starting_bounds(&l.intervals));
        let step = |key: &'static str, by: i32| {
            let x = x.clone();
            self.button(key, "vr_secondary", move || {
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
            icon_button(ui, Some(Icon::Headphones), false, tr.t("app.hearMelody"), "vr_secondary", move || x.preview_melody())
        };
        // Wraps when a wide face or a long language leaves no room for the pair side by side.
        let comfort = w::row(ui)
            .layout(|l| l.wrap = true)
            .justify(Justify::Center)
            .fill_width()
            .child(step("app.lower", -1))
            .child(step("app.higher", 1))
            .semantics(Semantics::new(Role::Group).label(tr.t("app.comfort")));
        // The melody button on its own line, the comfort pair under it (coach.css).
        let tools = w::column(ui)
            .variant("vr_tools")
            .align(Align::Center)
            .fill_width()
            .child(hear)
            .child(comfort);
        visible_when(tools.margin_top(18.0), move || !x.active())
    }

    fn panels(&self, importer: Importer) -> El {
        let page = self.clone();
        let x = self.x.clone();
        let s = x.s;
        let key = move || {
            let panel = s.panel.get();
            if x.active() && panel != Panel::Finder { Panel::None } else { panel }
        };
        region(&self.ui, key, move |panel| match panel {
            Panel::None => w::column(&page.ui),
            Panel::Songbook => page.songbook(),
            Panel::Importer => importer.view(),
            Panel::Finder => page.finder(),
            Panel::Progress => page.progress(),
        })
    }

    /// "Your voice so far": what the saved rounds say, one plain line each.
    fn progress(&self) -> El {
        let (ui, x, tr) = (&self.ui, self.x.clone(), self.tr);
        let s = x.s;
        let percent = move |v: f64| tr.percent(v);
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
            let text = move || {
                s.history
                    .with(|h| Some(coaching::progress(h)).filter(|p| p.rounds > 0).and_then(|p| line(&p, tr, &percent)))
            };
            let shown = text;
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
            x.s.history.with(|h| h.iter().filter(|r| r.samples >= MIN_SAMPLES).map(|r| r.exercise.clone()).collect())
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
            w::icon_button(ui, Icon::Close, tr.t("finder.close"), move || x.open_panel(Panel::Finder)).variant("vr_close")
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

    fn requests(&self) -> El {
        let (ui, x) = (&self.ui, self.x.clone());
        let open = |key: &'static str, icon: Icon, panel: Panel| {
            let x = x.clone();
            icon_button(ui, Some(icon), false, self.tr.t(key), "vr_request", move || x.open_panel(panel))
        };
        let new = {
            let x = x.clone();
            icon_button(ui, Some(Icon::Mic), false, self.tr.t("app.new"), "vr_request", move || {
                x.choose(&data::lessons()[0])
            })
        };
        let column = w::column(ui)
            .gap(13.0)
            .align(Align::Center)
            .padding(Insets::symmetric(28.0, 0.0))
            .child(label(ui, self.tr.t("app.choose"), "vr_hint_small"))
            .child(
                w::wrap(ui)
                    .gap(8.0)
                    .justify(Justify::Center)
                    .child(new)
                    .child(open("app.teachSong", Icon::Music, Panel::Songbook))
                    .child(open("app.upload", Icon::Music, Panel::Importer))
                    .child(open("app.findNote", Icon::Headphones, Panel::Finder))
                    .child(open("app.myProgress", Icon::Check, Panel::Progress)),
            );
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
                el.disabled(move || x.active())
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
                    .child(locked(w::check(ui, tr.t("app.shorter"), gentle)))
                    .child(locked(w::check(ui, tr.t("app.hints"), hints)))
                    .child(w::field(ui, tr.t("app.style"), locked(w::select(ui, tr.t("app.style"), styles, style))))
                    .child(work),
            )
            .child(locked(w::check(ui, tr.t("app.keepTake"), keep)))
            .child(label(ui, tr.t("app.options.take"), "vr_note"))
            .child(label(ui, tr.t("app.options.hints"), "vr_note"))
            .child(label(ui, tr.t("app.options.score"), "vr_note"));
        disclosure(ui, tr.t("app.adjust"), body, open)
    }

    fn how(&self, open: Signal<bool>) -> El {
        let ui = &self.ui;
        let mut body = w::column(ui).gap(10.0).fill_width().padding(Insets { top: 8.0, ..Insets::ZERO });
        for key in ["app.how.p1", "app.how.p2", "app.how.p3", "app.spoken"] {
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
            .align(Align::Center)
            .fill_width()
            .padding(Insets { top: 16.0, ..Insets::ZERO })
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
        let column = w::column(ui).gap(8.0).align(Align::Center).fill_width().margin_top(10.0).child(line);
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

/// A disclosure as coach.css draws `details.coach-options`: a rule above, the summary centered.
fn disclosure(ui: &Ui, title: String, body: El, open: Signal<bool>) -> El {
    w::disclosure(ui, title, body, open).variant("vr_options").align(Align::Center).margin_top(30.0)
}

/// A panel's heading with its close button.
pub fn panel_title(ui: &Ui, tr: Tr, title: &str, close: &'static str, on_close: impl Fn() + 'static) -> El {
    w::wrap(ui)
        .gap(15.0)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .child(w::heading(ui, 2, tr.t(title)).variant(responsive(ui, "vr_panel_title", "vr_panel_title_narrow")))
        .child(icon_button(ui, None, false, tr.t(close), "vr_secondary", on_close))
}

/// coach.css's voice bars: seventeen bars that rise with the microphone level, tallest in
/// the middle. Decorative: the hint under them says what is heard.
fn voice_bars(ui: &Ui, pitch: Signal<crate::pitch::Pitch>) -> El {
    const BARS: usize = 17;
    let (width, gap, tall) = (5.0f32, 5.0f32, 55.0f32);
    w::canvas(ui, move |cx| {
        let level = pitch.get().level as f32;
        let color = look::color(cx.theme, "vr-bars");
        for i in 0..BARS {
            let shape = 1.0 - (i as f32 - 8.0).abs() / 10.0;
            let h = 8.0 + (level * 400.0).min(42.0) * shape;
            let x = i as f32 * (width + gap);
            let y = (tall - h) / 2.0;
            cx.list.fill_rounded(Rect::new(x, y, x + width, y + h), CornerRadii::all(4.0f32.min(h / 2.0)), Brush::Solid(color));
        }
    })
    .width(BARS as f32 * width + (BARS - 1) as f32 * gap)
    .height(tall)
    .semantics(Semantics::new(Role::Image).hidden(true))
}

/// What the coach heard, in one or two sentences.
fn heard(
    tr: Tr,
    result: &Option<coaching::SingingResult>,
    base: i32,
    intervals: &[i32],
    history: &[coaching::SingingResult],
) -> String {
    let Some(r) = result else { return String::new() };
    if let Some(adjusted) = coaching::octave_adjustment(r, intervals) {
        let side = tr.t(if adjusted < base { "app.side.below" } else { "app.side.above" });
        return tr.fill("app.heard.octave", &[("side", &side)]);
    }
    if r.samples < MIN_SAMPLES {
        return tr.t("app.heard.short");
    }
    let percent = tr.percent(r.accuracy.unwrap_or(0.0));
    let verdict = coaching::assessment(r).replace('-', "");
    let note = coaching::trouble_note(r).map_or(0, |step| step + 1).to_string();
    // Growth on this very exercise, said when there is some.
    let grown = coaching::first_try(history, &r.exercise)
        .filter(|first| r.accuracy.unwrap_or(0.0) - first >= 10.0)
        .map(|first| tr.fill("app.heard.grown", &[("first", &tr.percent(first)), ("now", &percent)]))
        .unwrap_or_default();
    tr.fill("app.heard.score", &[("percent", &percent)])
        + &tr.fill(&format!("assess.{verdict}.detail"), &[("n", &note)])
        + &grown
}

/// The round as a picture: each note of the tune as a step, and a dot where the voice sat on
/// it (green on the step when close, joined to the step by a line when not). Decorative: the
/// sentence above it says what matters.
fn round_picture(ui: &Ui, result: Signal<Option<coaching::SingingResult>>) -> El {
    w::canvas(ui, move |cx| {
        let Some(r) = result.get() else { return };
        if r.notes.is_empty() {
            return;
        }
        let low = r.notes.iter().map(|n| n.midi).min().unwrap_or(60);
        let high = r.notes.iter().map(|n| n.midi).max().unwrap_or(60);
        let (width, height) = (cx.size.width, cx.size.height);
        // Two semitones of room above and below for a voice that missed.
        let semitone = (height - 12.0) / (high - low + 4) as f32;
        let y_of = |midi: f32| height - 6.0 - (midi - (low - 2) as f32) * semitone;
        let slot = (width / r.notes.len() as f32).min(46.0);
        let left = (width - slot * r.notes.len() as f32) / 2.0;
        let step = look::color(cx.theme, "vr-bars").with_alpha(0.45);
        for (i, n) in r.notes.iter().enumerate() {
            let x = left + i as f32 * slot;
            let y = y_of(n.midi as f32);
            let bar = Rect::new(x + 2.0, y - 2.0, x + slot - 2.0, y + 2.0);
            cx.list.fill_rounded(bar, CornerRadii::all(2.0), Brush::Solid(step));
            let Some(offset) = n.offset else { continue };
            let sung = y_of(n.midi as f32 + (offset as f32 / 100.0).clamp(-2.0, 2.0));
            let close = n.accuracy.is_some_and(|a| a >= 75.0);
            let color = look::color(cx.theme, if close { "vr-hearing" } else { "vr-progress" });
            let middle = x + slot / 2.0;
            if !close {
                let line = Rect::new(middle - 1.0, y.min(sung), middle + 1.0, y.max(sung));
                cx.list.fill_rounded(line, CornerRadii::all(1.0), Brush::Solid(color.with_alpha(0.5)));
            }
            let dot = Rect::new(middle - 4.5, sung - 4.5, middle + 4.5, sung + 4.5);
            cx.list.fill_rounded(dot, CornerRadii::all(4.5), Brush::Solid(color));
        }
    })
    .fill_width()
    .height(84.0)
    .semantics(Semantics::new(Role::Image).hidden(true))
}

/// Where the voice is against the note being sung, as it happens: the note is the line across
/// the middle with the "close" band around it, the voice a dot (higher is sharper) that leaves
/// a short trail. Three semitones either way; beyond that the dot rides the edge. Decorative:
/// the hint under it says the same in words.
fn pitch_lane(ui: &Ui, s: State) -> El {
    const KEPT: usize = 40;
    let trail: Rc<RefCell<(VecDeque<Option<f32>>, crate::pitch::Pitch)>> = Rc::default();
    w::canvas(ui, move |cx| {
        let pitch = s.pitch.get();
        let target = s.phase.get().filter(|p| p.kind == Kind::Sing).map(|p| p.midi);
        let (width, height) = (cx.size.width, cx.size.height);
        let middle = height / 2.0;
        let cent = (middle - 6.0) / 300.0;
        let band = Rect::new(0.0, middle - 35.0 * cent, width, middle + 35.0 * cent);
        cx.list.fill_rounded(band, CornerRadii::all(5.0), Brush::Solid(look::color(cx.theme, "vr-hearing-light")));
        let line = Rect::new(0.0, middle - 1.0, width, middle + 1.0);
        cx.list.fill_rounded(line, CornerRadii::all(1.0), Brush::Solid(look::color(cx.theme, "vr-hearing-deep")));
        let mut trail = trail.borrow_mut();
        let Some(target) = target else {
            trail.0.clear();
            return;
        };
        if trail.1 != pitch {
            trail.1 = pitch;
            let cents = (pitch.hz > 0.0 && pitch.clarity >= 0.84)
                .then(|| ((midi_number(pitch.hz) - f64::from(target)) * 100.0).clamp(-300.0, 300.0) as f32);
            trail.0.push_back(cents);
            if trail.0.len() > KEPT {
                trail.0.pop_front();
            }
        }
        let (head, gap) = (width * 0.7, width * 0.6 / KEPT as f32);
        let newest = trail.0.len().saturating_sub(1);
        for (i, cents) in trail.0.iter().enumerate() {
            let Some(cents) = cents else { continue };
            let age = (newest - i) as f32;
            let (x, y) = (head - age * gap, middle - cents * cent);
            let color = look::color(cx.theme, if cents.abs() <= 35.0 { "vr-hearing" } else { "vr-progress" });
            let radius = if i == newest { 6.0 } else { 2.5 };
            let dot = Rect::new(x - radius, y - radius, x + radius, y + radius);
            cx.list.fill_rounded(dot, CornerRadii::all(radius), Brush::Solid(color.with_alpha(1.0 - age / (KEPT as f32 + 8.0))));
        }
    })
    .fill_width()
    .height(96.0)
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
        x.app.on_leave(move |_| importer.cancel());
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
            .layout(|l| l.max_width = Length::Px(760.0))
            .child(page.intro())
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
                Insets { top: 28.0, bottom: 15.0, start: 18.0, end: 18.0 }
            } else {
                Insets { top: 45.0, bottom: 20.0, start: 25.0, end: 25.0 }
            };
            let _ = held.clone().padding(pad);
        });
        let footer = ui2
            .el("label")
            .variant("vr_footer")
            .text(RichText::plain("").styled(&tr.t("app.footer"), TextStylePatch::italic()))
            .semantics(Semantics::new(Role::Label).label(tr.t("app.footer")))
            .fill_width()
            .padding(Insets { top: 20.0, bottom: 25.0, start: 20.0, end: 20.0 });
        let banner = crate::update::banner(&ui2, &x, tr)
            .fill_width()
            .padding(Insets::symmetric(12.0, 22.0))
            .layout(|l| l.max_width = Length::Px(1060.0));
        w::column(&ui2)
            .gap(0.0)
            .align(Align::Center)
            .fill_width()
            .child(banner)
            .child(page.header())
            .child(main)
            .child(footer)
    });
    let sized = ui.clone();
    w::scroll(ui).grow(1.0).align(Align::Stretch).child(page).bind(move || {
        let width = sized.window_size().width;
        phone.set_if_changed(width > 0.0 && width < NARROW);
    })
}

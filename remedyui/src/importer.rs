//! "Teach me this song": pick a section of the person's own recording, estimate its melody,
//! let them correct it, then practise it. The recording stays in memory only.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use remedy_ui::a11y::{Live, Role, Semantics};
use remedy_ui::core::host::FileDialog;
use remedy_ui::layout::Align;
use remedy_ui::reactive::{Signal, batch, untrack};
use remedy_ui::widgets as w;
use remedy_ui::{BackgroundJob, El};

use crate::audio::{self, RATE, SONG_RATE, SongAudio};
use crate::i18n::Tr;
use crate::pitch::note_name;
use crate::session::{Panel, Session};
use crate::song::{self, MAX_NOTES, MAX_SECTION_SECONDS, SongNote, stamp};
use crate::view::{Margin, icon_button, label, linked, panel_title, region, responsive, visible_when};

/// What the panel holds. It outlives the panel being closed, as the recording does.
#[derive(Clone)]
pub struct Importer {
    x: Rc<Session>,
    tr: Tr,
    audio: Rc<RefCell<Option<Arc<SongAudio>>>>,
    job: Rc<RefCell<Option<BackgroundJob>>>,
    /// Identifies the current import or analysis, including its completion and timeout.
    ticket: Rc<std::cell::Cell<u64>>,
    /// The loaded recording's length in seconds; 0 while there is none.
    seconds: Signal<f64>,
    title: Signal<String>,
    words: Signal<String>,
    start: Signal<f64>,
    length: Signal<f64>,
    /// The length the person asked for, which a short remainder does not forget.
    span: Signal<f64>,
    notes: Signal<Vec<SongNote>>,
    estimated: Signal<bool>,
    busy: Signal<bool>,
    error: Signal<String>,
}

impl Importer {
    pub fn new(x: Rc<Session>, tr: Tr) -> Importer {
        let me = Importer::fresh(x, tr);
        // An update waits while a song is being opened or analysed, or is loaded and open.
        let (s, busy, seconds) = (me.x.s, me.busy, me.seconds);
        remedy_ui::reactive::Effect::new(move || {
            let open = s.panel.get() == Panel::Importer && seconds.get() > 0.0;
            s.importing.set(busy.get() || open);
        });
        me
    }

    fn fresh(x: Rc<Session>, tr: Tr) -> Importer {
        Importer {
            x,
            tr,
            audio: Rc::default(),
            job: Rc::default(),
            ticket: Rc::default(),
            seconds: Signal::new(0.0),
            title: Signal::new(String::new()),
            words: Signal::new(String::new()),
            start: Signal::new(0.0),
            length: Signal::new(8.0),
            span: Signal::new(8.0),
            notes: Signal::new(Vec::new()),
            estimated: Signal::new(false),
            busy: Signal::new(false),
            error: Signal::new(String::new()),
        }
    }

    pub fn cancel(&self) {
        self.advance_ticket();
        if let Some(job) = self.job.borrow_mut().take() {
            job.cancel();
        }
        self.busy.set(false);
        self.x.stop_hearing();
    }

    fn advance_ticket(&self) -> u64 {
        let ticket = self.ticket.get().wrapping_add(1);
        self.ticket.set(ticket);
        ticket
    }

    fn complete(&self, ticket: u64) -> bool {
        if self.ticket.get() != ticket {
            return false;
        }
        self.advance_ticket();
        self.job.borrow_mut().take();
        true
    }

    fn clear_estimate(&self) {
        self.x.stop_hearing();
        batch(|| {
            self.notes.set(Vec::new());
            self.words.set(String::new());
            self.estimated.set(false);
            self.error.set(String::new());
        });
    }

    fn clear_song(&self) {
        self.cancel();
        self.clear_estimate();
        *self.audio.borrow_mut() = None;
        batch(|| {
            self.seconds.set(0.0);
            self.title.set(String::new());
        });
    }

    fn choose_file(&self) {
        let mut dialog = FileDialog::default();
        dialog.title = self.tr.t("import.choose");
        dialog.filters =
            vec![("Audio".into(), ["mp3", "wav", "m4a", "ogg", "flac"].map(String::from).to_vec())];
        let me = self.clone();
        self.x.app.file_dialog(None, dialog, move |paths| {
            if let Some(path) = paths.into_iter().next() {
                me.load(path);
            }
        });
    }

    pub fn load(&self, path: std::path::PathBuf) {
        let start = batch(|| {
            self.clear_song();
            let Some(host) = self.x.host.clone() else {
                self.error.set("This audio format could not be opened. Try a WAV or MP3 file.".into());
                return None;
            };
            let ticket = self.advance_ticket();
            self.busy.set(true);
            Some((host, ticket))
        });
        let Some((host, ticket)) = start else { return };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let me = self.clone();
        let job = self.x.app.background_cancellable(
            move |cancelled| audio::load_song(&host, &path, &|| cancelled.is_cancelled()),
            move |loaded| {
                if !me.complete(ticket) {
                    return;
                }
                batch(|| {
                    me.busy.set(false);
                    match loaded {
                        Ok(audio) => {
                            let seconds = audio.seconds();
                            *me.audio.borrow_mut() = Some(Arc::new(audio));
                            batch(|| {
                                me.title.set(name);
                                me.start.set(0.0);
                                me.span.set(seconds.min(8.0));
                                me.length.set(seconds.min(8.0));
                                me.seconds.set(seconds);
                            });
                        }
                        Err(message) => me.error.set(message),
                    }
                });
            },
        );
        *self.job.borrow_mut() = Some(job);
    }

    fn move_section(&self, to: f64) {
        let total = untrack(|| self.seconds.get());
        let start = to.clamp(0.0, (total - 1.0).max(0.0));
        self.clear_estimate();
        batch(|| {
            self.start.set(start);
            self.length.set(untrack(|| self.span.get()).min(total - start));
        });
    }

    fn resize_section(&self, to: f64) {
        let room = untrack(|| self.seconds.get() - self.start.get()).min(MAX_SECTION_SECONDS);
        let length = to.min(room).max(1.0);
        self.clear_estimate();
        batch(|| {
            self.span.set(length);
            self.length.set(length);
        });
    }

    fn section(&self) -> Option<Vec<f32>> {
        let audio = self.audio.borrow().clone()?;
        Some(untrack(|| audio.section(self.start.get(), self.length.get())))
    }

    fn preview(&self) {
        if untrack(|| self.x.s.hearing.get()) {
            self.x.stop_hearing();
            return;
        }
        let Some(section) = self.section() else { return };
        self.error.set(String::new());
        let samples = remedy_ui::playback::resample(&section, 1, SONG_RATE, RATE);
        if self.x.hear(samples).is_err() {
            self.error.set("The section could not play. Try a WAV or MP3 file.".into());
        }
    }

    fn analyse(&self) {
        let Some(section) = self.section() else { return };
        let ticket = batch(|| {
            self.cancel();
            self.clear_estimate();
            self.busy.set(true);
            self.advance_ticket()
        });
        let me = self.clone();
        let job = self.x.app.background(
            move || song::estimate_melody(&section, SONG_RATE),
            move |estimate| {
                if !me.complete(ticket) {
                    return;
                }
                batch(|| {
                    me.busy.set(false);
                    match estimate {
                        Err(message) => me.error.set(message.into()),
                        Ok(e) if e.notes.len() > MAX_NOTES => {
                            me.estimated.set(true);
                            me.error.set("There are too many note changes. Choose a shorter or clearer section.".into());
                        }
                        Ok(e) => {
                            if e.notes.is_empty() || e.clarity < 0.3 {
                                me.error.set("The melody is not clear enough. Try a section with one clear singing voice, or add the notes yourself.".into());
                            }
                            batch(|| {
                                me.estimated.set(true);
                                me.notes.set(e.notes);
                            });
                        }
                    }
                });
            },
        );
        *self.job.borrow_mut() = Some(job);
        // As the shipped app's worker did, give up after 30 seconds.
        let me = self.clone();
        self.x.ui.after(std::time::Duration::from_secs(30), move || {
            if me.ticket.get() == ticket && untrack(|| me.busy.get()) {
                me.cancel();
                me.error.set("Analysis took too long. Choose a shorter section.".into());
            }
        });
    }

    /// A note after the last one. Words typed so far are kept: the count under them shows
    /// what the new note still needs.
    fn add_note(&self) {
        self.notes.update(|all| {
            if all.len() < MAX_NOTES {
                let (midi, start) = all.last().map_or((60, 0.0), |n| (n.midi, n.start + n.duration));
                all.push(SongNote { midi, start, duration: 0.7 });
            }
        });
    }

    fn teach(&self) {
        let lesson = untrack(|| {
            song::imported_lesson(
                Session::unique_id(),
                &self.title.get(),
                &self.notes.get(),
                &self.words.get(),
                self.start.get(),
            )
        });
        match lesson {
            Ok(lesson) => {
                self.x.stop_hearing();
                self.x.add_song(lesson);
            }
            Err(message) => self.error.set(message.into()),
        }
    }

    fn button(&self, key: &'static str, f: impl Fn(&Importer) + 'static) -> El {
        self.styled(key, "vr_secondary", f)
    }

    fn styled(&self, key: &'static str, variant: &'static str, f: impl Fn(&Importer) + 'static) -> El {
        let me = self.clone();
        icon_button(&self.x.ui, None, false, self.tr.t(key), variant, move || f(&me))
    }

    /// A text field that keeps its value while the panel is closed or rebuilt.
    fn field(&self, label: String, value: Signal<String>, placeholder: String, longest: usize) -> El {
        let field = w::text_input(&self.x.ui, label.clone()).placeholder(placeholder).max_length(longest);
        let _ = field.el().variant("vr");
        field.set_value(&untrack(|| value.get()));
        let typed = field.clone();
        let field = field.on_change(move || value.set(typed.value()));
        let el = field.el();
        el.clone().bind(move || {
            let now = value.get();
            if field.value() != now {
                field.set_value(&now);
            }
        });
        w::field(&self.x.ui, label, el)
    }

    pub fn view(&self) -> El {
        let (ui, tr) = (self.x.ui.clone(), self.tr);
        let me = self.clone();
        let closer = self.clone();
        let title = panel_title(&ui, tr, "import.title", "import.close", move || {
            closer.cancel();
            closer.x.open_panel(Panel::Importer);
        });
        let seconds = self.seconds;
        let busy = self.busy;
        let error = self.error;
        let working = w::row(&ui)
            .gap(10.0)
            .align(Align::Center)
            .child(label(&ui, tr.t("import.working"), "vr_body"))
            .child(self.button("import.cancel", Importer::cancel));
        let loaded = region(&ui, move || seconds.get() > 0.0 && !busy.get(), move |&on| {
            if on { me.loaded() } else { w::column(&me.x.ui) }
        });
        // Closing the panel stops analysis and sound.
        let me = self.clone();
        let file = w::column(&ui)
            .variant("vr_file")
            .gap(8.0)
            .align(Align::Start)
            .child(label(&ui, tr.t("import.choose"), "vr_hint_small"))
            .child(self.styled("import.choose", "vr_secondary", Importer::choose_file).disabled(move || busy.get()));
        let alert = label(&ui, move || tr.known(&error.get()), "vr_error").semantics(move || {
            Semantics::new(Role::Alert).label(tr.known(&error.get())).live(Live::Assertive)
        });
        w::card(&ui)
            .variant(responsive(&ui, "vr_panel", "vr_panel_narrow"))
            .gap(12.0)
            .margin_top(25.0)
            .child(title)
            .child(label(&ui, tr.t("import.lead"), "vr_body"))
            .child(file)
            .child(label(&ui, tr.t("import.formats"), "vr_hint_small"))
            .child(visible_when(working.semantics(Semantics::new(Role::Status).label(tr.t("import.working"))), move || busy.get()))
            .child(visible_when(alert, move || !error.with(String::is_empty)))
            .child(loaded)
            .on_removed(move || me.cancel())
    }

    fn loaded(&self) -> El {
        let (ui, tr) = (self.x.ui.clone(), self.tr);
        let (seconds, start, length) = (self.seconds, self.start, self.length);
        let hearing = self.x.s.hearing;
        let where_ = move || {
            tr.fill(
                "import.section",
                &[
                    ("start", &stamp(start.get())),
                    ("end", &stamp(start.get() + length.get())),
                    ("total", &stamp(seconds.get())),
                ],
            )
        };
        let steps = w::wrap(&ui)
            .gap(10.0)
            .align(Align::Center)
            .child(
                self.button("import.prev", |me| {
                    me.move_section(untrack(|| me.start.get() - me.span.get()));
                })
                .disabled(move || start.get() <= 0.0),
            )
            .child(
                self.button("import.next", |me| {
                    me.move_section(untrack(|| me.start.get() + me.span.get()));
                })
                .disabled(move || start.get() + length.get() >= seconds.get()),
            )
            .child(self.button("import.clear", Importer::clear_song));
        let card = w::column(&ui).gap(12.0);
        let from = {
            let me = self.clone();
            linked(&card, move || start.get(), move |v| me.move_section(v))
        };
        let long = {
            let me = self.clone();
            linked(&card, move || length.get(), move |v| me.resize_section(v))
        };
        let total = untrack(|| seconds.get());
        let hear = {
            let me = self.clone();
            icon_button(
                &ui,
                None,
                false,
                move || tr.t(if hearing.get() { "import.stop" } else { "import.hear" }),
                "vr_secondary",
                move || me.preview(),
            )
        };
        let me = self.clone();
        let notes = self.notes;
        let rows = region(&ui, move || notes.with(Vec::len), move |&count| me.note_rows(count));
        let estimated = self.estimated;
        let words = self.words;
        let counts = move || {
            tr.fill(
                "import.count",
                &[
                    ("notes", &notes.with(Vec::len).to_string()),
                    ("words", &words.with(|w| w.split_whitespace().count()).to_string()),
                ],
            )
        };
        let teach = w::column(&ui)
            .gap(8.0)
            .child(self.field(tr.t("import.words"), self.words, tr.t("import.placeholder"), 500))
            .child(label(&ui, counts, "vr_hint_small"))
            .child(label(&ui, tr.t("import.saved"), "vr_hint_small"))
            .child(w::row(&ui).fill_width().child(self.styled("import.teach", "vr_primary", Importer::teach)));
        card.child(self.field(tr.t("import.name"), self.title, String::new(), 100))
            .child(label(&ui, where_, "vr_hint_small"))
            .child(steps)
            .child(w::field(&ui, tr.t("import.start"), w::stepper(&ui, tr.t("import.start"), from, 0.0, (total - 1.0).max(0.0), 0.5)))
            .child(w::field(&ui, tr.t("import.length"), w::stepper(&ui, tr.t("import.length"), long, 1.0, MAX_SECTION_SECONDS.min(total).max(1.0), 0.5)))
            .child(w::wrap(&ui).gap(10.0).align(Align::Center).fill_width().child(hear).child(self.styled("import.find", "vr_primary", Importer::analyse)))
            .child(label(&ui, tr.t("import.estimate"), "vr_hint_small"))
            .child(visible_when(w::heading(&ui, 3, tr.t("import.review")).variant("vr_song").margin_top(12.0), move || {
                estimated.get() || !notes.with(Vec::is_empty)
            }))
            .child(rows)
            .child(w::row(&ui).child(
                self.button("import.add", Importer::add_note).disabled(move || notes.with(Vec::len) >= MAX_NOTES),
            ))
            .child(visible_when(teach, move || !notes.with(Vec::is_empty)))
    }

    fn note_rows(&self, count: usize) -> El {
        let (ui, tr, notes) = (self.x.ui.clone(), self.tr, self.notes);
        let grid = w::wrap(&ui).gap(10.0);
        for i in 0..count {
            let n = (i + 1).to_string();
            let holder = w::column(&ui).variant("vr_note_box").gap(8.0).layout(|l| l.min_width = remedy_ui::layout::Length::Px(85.0));
            let midi = move || notes.with(|all| all.get(i).map_or(60, |v| v.midi));
            let chosen = linked(
                &holder,
                move || (midi().clamp(36, 83) - 36) as usize,
                move |k| {
                    notes.update(|all| {
                        if let Some(note) = all.get_mut(i) {
                            note.midi = 36 + k as i32;
                        }
                    });
                },
            );
            let names = (36..=83).map(|m| note_name(f64::from(m))).collect();
            let me = self.clone();
            let remove = icon_button(&ui, None, false, tr.t("import.remove"), "vr_small", move || {
                // A word for each note: the note's own word goes with it, and the rest stay.
                let words: Vec<String> = untrack(|| me.words.with(|w| w.split_whitespace().map(str::to_owned).collect()));
                if words.len() == untrack(|| notes.with(Vec::len)) && i < words.len() {
                    let kept: Vec<&str> =
                        words.iter().enumerate().filter(|&(k, _)| k != i).map(|(_, w)| w.as_str()).collect();
                    me.words.set(kept.join(" "));
                }
                me.notes.update(|all| {
                    if i < all.len() {
                        let gone = all.remove(i);
                        // The note before takes its time, so no silence is left where it was
                        // (a silence would be taught as a breath in the middle of the phrase).
                        // Only when the two were joined: across a real silence the breath stays.
                        if let Some(before) = i.checked_sub(1).and_then(|b| all.get_mut(b))
                            && gone.start - (before.start + before.duration) <= 0.25
                        {
                            before.duration = (gone.start + gone.duration - before.start).max(before.duration);
                        }
                    }
                });
            })
            .semantics(
                remedy_ui::a11y::Semantics::new(remedy_ui::a11y::Role::Button)
                    .label(tr.fill("import.removeLabel", &[("n", &n)]))
                    .action(remedy_ui::a11y::Action::Click),
            );
            let _ = grid.clone().child(
                holder
                    .child(label(&ui, tr.fill("import.note", &[("n", &n)]), "vr_note_label"))
                    .child(w::select(&ui, tr.fill("import.pitch", &[("n", &n)]), names, chosen))
                    .child(remove),
            );
        }
        grid
    }
}

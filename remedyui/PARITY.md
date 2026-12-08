# Parity with the shipped app

**From 2.0.0 this file is history.** It records how the 1.0 port matched the earlier web app, row by row. 2.0.0 replaced the screen, the coach's lines and the lesson order on purpose, so the "match" and "fixed" rows below describe 1.0, not the current app. What still holds is the behaviour of the panels, the importer, the note finder, the updater and the settings.

The shipped React app (`../src/App.tsx` and what it imports; `StudioLibrary.tsx` and what only
it imports are test-only and not part of it) is the specification. Every row below was taken
from reading the TSX and CSS line by line and checked against the port (`src/view.rs`,
`src/session.rs`, `src/importer.rs`, `src/look.rs`).

Status: **match** (same before this pass), **fixed** (differed, changed in this pass),
**differs** (still different; the reason is given).

Counts (127 parity rows): match 51, fixed 69, differs 7 (F4, F7, F10, F13, U2, U10, D1; each
partly fixed where it could be). Plus 8 rows for the updater and the font setting, which the
shipped app did not have.
A row reading "match; fixed (…)" kept its behaviour and had its look fixed: it counts as fixed.

Pictures: `tools/capture-old.mjs` drives the shipped web build in headless Edge;
`tests/app.rs` (`parity_pictures`) drives the port headless. Both write
`vr-old-<state>-<width>.png` / `vr-new-<state>-<width>.png` at 900x880 and 390x800 into
`APP_SHOTS` (a folder of your choice).

## Page frame

| # | Element / rule | Shipped app | Status |
|---|---|---|---|
| F1 | Window background | `#f6f4f0`, light scheme only | fixed (custom theme `look::theme`) |
| F2 | Header row | brand left, tagline, voice button right; `max-width:1060`, padding 27/35, rule below `#e3dfdf` | fixed |
| F3 | Brand | AudioLines icon 24 + "VoiceRemedy" 20px, letter-spacing -0.7 | fixed |
| F4 | Brand is a skip link to `#coach-main` | `<a href="#coach-main">` | differs: a native window has no in-page anchors; Tab reaches the main controls directly after the voice button |
| F5 | Tagline `app.tagline` | 12px muted, hidden below 600px | fixed (was shown in the intro) |
| F6 | Voice button | icon only (Volume2 / VolumeX), name `app.voiceOff` / `app.voiceOn`, 44x44, disabled while active | fixed (was a text button) |
| F7 | Header at < 600px | padding 18/22, brand 18px | fixed (padding); brand stays 20px: differs (2px, not worth a second variant) |
| F8 | Main column | `max-width:760`, padding 45/25/20; 28/18/15 below 600px | fixed |
| F9 | Footer `app.footer` | italic Georgia 14, centered, muted | fixed |
| F10 | Font families | Arial body; Georgia headings, caption, lyrics, footer, about name and sign-off; CJK fallbacks | differs on purpose: the port uses the Remedy faces (Remedy Sans UI by default, for text, headings and the caption alike; see X8). Sizes, weights, colours and layout are the shipped ones |
| F11 | Focus ring | 3px `#a48bb9`, offset 4 on buttons, summaries, selects, check boxes, song-import inputs | fixed |
| F12 | Disabled controls | opacity .45 | match (engine sheet) |
| F13 | Window title | `doc.title` per language | differs: the window keeps "VoiceRemedy · Your singing studio" (the shipped desktop window title was the same; only the browser tab changed) |

## Intro

| # | Element | Shipped app | Status |
|---|---|---|---|
| I1 | Kicker `app.kicker` | 10px, letter-spacing 2.1, muted, centered | fixed |
| I2 | Heading | h1 44px Georgia (34px narrow), by stage: ready / feedback / paused / active (teaching and practice) | fixed (was heading level 2 at the engine size); texts match |
| I3 | Intro `app.intro` | 13px muted, line-height 1.7; 12px and max-width 280 narrow | fixed |
| I4 | Order | kicker, h1, intro (tagline is in the header) | fixed |

## Conversation card (all stages)

| # | Element | Shipped app | Status |
|---|---|---|---|
| C1 | Card | `#fffdfb`, border `#e5e0e6`, radius 28 (23 narrow), padding 32/44/23 (26/22/21), soft shadow, centered text, label `app.sessionLabel` | fixed |
| C2 | Presence circle | 92px (76 narrow) lavender radial gradient with a 10px halo, AudioLines 48; decorative | fixed (was missing) |
| C2b | Presence icon color | `#80708f`, green `#427265` while hearing | fixed |
| C3 | Presence while speaking | breathes: scale 1.04 and a 16px halo, 2s ease-in-out, none under reduced motion | fixed (painter on the frame clock, still frame under reduced motion) |
| C4 | Presence while hearing (sing phase) | green gradient and icon | fixed |
| C5 | Teacher label | "YOUR COACH" 9px spaced, a divider, then presence text 11px | fixed (was one line with a dot) |
| C6 | Presence text | preview → playing; speaking or (voice and settle) → speaking; sing → listening; listen → playing; else here | match |
| C7 | Caption | Georgia 23px (21 narrow), line-height 1.55, min-height 100 (none narrow) | fixed (was a level-3 heading) |
| C8 | Caption text | preview / teaching (voice: coach line; no voice: description + tip) / feedback (octave lower, octave higher, or verdict line) / paused / practice by phase (listen, sing with the lyric or syllable, settle, rest, else practice) / ready | match |
| C9 | Caption is a polite live region only while the voice is off | `aria-live={voice?'off':'polite'}` | fixed |
| C10 | Session state (`role=status`) | finding / opening / listening / mic off, 12px | fixed (status role; text matched) |
| C11 | Topic | Music icon, title, imported label in small type, mode pill (`#f2edf5`, radius 5) | fixed (was one line of text) |
| C12 | Placement status | shown when set: moved lower/higher; hummed note + exact or nearest | match (text); fixed (status role) |
| C13 | Error (`role=alert`) | `#fbefeb` box, `#94443e` text, radius 10, translated when known | fixed (box and alert role; translation matched) |
| C14 | Heard note (feedback) | Mic icon + text in a `#f3f0f6` box: octave / short / score + verdict detail | fixed (box and icon); text match |
| C15 | Score percent | `formatPercentPoints`: "75%" in English, Intl percent elsewhere (fr "75 %", de/es/ru "75 %") | fixed (`Tr::percent`) |
| C16 | Lyrics | chips (Georgia 17, `#f5f1f7`, radius 7), shown whenever the lesson has words; group label `app.lyrics` | fixed (were plain words) |
| C17 | Current lyric | filled `#796288`, white text, `aria-current=step`, only in practice | fixed (was a ▸ marker; now SELECTED state + `Current::Step`) |
| C18 | Privacy line | active / idle + device sentence, 12px muted | fixed (size); text match |

## Actions (by state)

| # | State | Shipped app | Status |
|---|---|---|---|
| A1 | Ready | primary Mic "Start my lesson" | match (label); fixed (icon, look) |
| A2 | Paused | primary Mic "Resume with my coach" | match; fixed (icon) |
| A3 | Teaching, voice on | primary Square "Pause session" | match; fixed (icon) |
| A4 | Teaching, voice off | primary Mic "I'm ready to sing" + secondary "Pause session" | match; fixed (icon) |
| A5 | Practice | primary Square "Pause session" | match |
| A6 | Previewing | primary Square "Stop melody"; stops only the melody, the session is kept | match |
| A7 | Finding (note finder busy) | primary "Pause session", which closes the finder | match |
| A8 | Feedback while the voice speaks | only primary "Stop coach voice" | match |
| A9 | Feedback | primary next (great: "What's next?", no-signal/octave: "Help me find my note", else "Help me with that") with a trailing arrow; "Match my octave" when an octave move fits; "Try that again" | match; fixed (arrow, secondary look) |
| A10 | Primary button look | `#796288`, white, radius 13, padding 16/26, 14px, min-height 52, shadow; hover `#685274` | fixed |
| A11 | Secondary look | no border, `#796288` text, padding 14, 13px | fixed |
| A12 | Narrow (< 600px) | actions stick 12px above the bottom on a `#fffdfbf2` bar, radius 16, padding 8; primary is full width | fixed (sticky insets + grow) |

## Melody tools (hidden while active)

| # | Element | Shipped app | Status |
|---|---|---|---|
| M1 | Rule above, 18px gap, then Headphones "Hear the melody" on its own line, the comfort pair under it | secondary | fixed (icon, rule, two lines) |
| M2 | "A little lower" / "A little higher" in a group named `app.comfort` | disabled at the lesson's bounds; each resets feedback | match (rules); fixed (group name) |
| M3 | Hear the melody | ignored while active; closes the panels; plays the lesson's notes from the base with its timing | match |

## Behaviour

| # | Behaviour | Shipped app | Status |
|---|---|---|---|
| B1 | Begin | ignored while teaching, practising or finding; closes panels, clears result and error; teaching, speaking when the voice is on | match |
| B2 | Voice clip fails at teaching | voice turns off, error shown, stays in teaching (silent buttons) | match |
| B3 | Teaching clip ends | practice starts | match |
| B4 | Practice | plan from lesson, base, mode, gentle and the spoken cue; samples only in sing turns after 0.25s, clarity ≥ .84, once per 75ms; reference tones; settle cue | match |
| B5 | Audio timing gap > 1s | pause with `err.timing` | match |
| B6 | Microphone declined | paused with `err.micDenied` | match |
| B7 | Microphone errors | declined / not found / busy / could not start, and lost after listening (`err.micDisconnect` in practice, `err.micDisconnectRetry` in the finder), all translated | fixed (the engine's own English text used to show) |
| B8 | Complete | result shown; saved when ≥ 20 samples (keep 200); speaks the verdict when the voice is on | match |
| B9 | Save failures | `err.savePractice`, `err.saveMelody`, `err.saveSettings` | match |
| B10 | Next step | octave/no-signal open the finder (without toggling it closed); great: echo→phrase, whole song→songbook, imported→importer, else next lesson; whole song → the line to review, gentle; coverage → echo + gentle; steady → gentle; then begin | fixed (finder no longer toggles shut when already open) |
| B11 | Match my octave | base moves, placement "moved", begin | match |
| B12 | Choose a lesson | stop, clear placement, close panels, suggested base, mode by whole song, ready | match |
| B13 | Pause | stops everything, closes the finder, stage paused | match |
| B14 | App hidden | sound and microphone stop; teaching/practice → paused; the finder returns to ready; the importer cancels analysis and section playback | fixed (importer cancel on leave) |
| B15 | Preferences | saved on every change (base, voice, gentle, mode, hints, lesson, language) | match |
| B16 | Base kept within the lesson's bounds | clamp on lesson change | match |
| B17 | Language change | everything re-renders in place; open panels, an importer's loaded file and the open disclosures stay | fixed (the importer used to lose its file) |

## Panels and requests

| # | Element | Shipped app | Status |
|---|---|---|---|
| P1 | Requests row (hidden while active) | "Choose what you'd like help with" + pill buttons with icons: Mic new, Music songbook, Music upload, Headphones finder | fixed (pills, icons) |
| P2 | Pill look | border `#ded6e1`, radius 30, padding 11/14, 11px | fixed |
| P3 | Toggles | each opens its panel and closes the others; pressing again closes it | match |
| P4 | "I'm new to singing" | chooses the first lesson | match |
| P5 | Songbook and importer hidden while active | yes | match |

## Songbook

| # | Element | Shipped app | Status |
|---|---|---|---|
| S1 | Card | `#fffdfb`, border `#ddd4e1`, radius 20, padding 25 (20 narrow), named `songbook.aria` | fixed |
| S2 | Heading row | h2 28px Georgia (24 narrow) + "Close songbook" secondary | fixed |
| S3 | Lead, search label and field | label "Find a song", search input with placeholder | fixed (search purpose, visible label) |
| S4 | Count (`role=status`) | plural by language | match; fixed (status role) |
| S5 | Entry | rule above; h3 title; skill; "n of m lines practised · whole tried/ready"; primary Start/Continue; one button per line and the whole song, ✓ when practised, named "title · label" (+ "previously practised") | match; fixed (look) |
| S6 | Progress marks | from history rows with ≥ 20 samples | match |
| S7 | Empty | "Try another name, or " + "Show all songs" + "." | fixed (the trailing "." was missing) |
| S8 | Footer hint | 12px | match |
| S9 | Query resets when closed | the panel unmounts | match |

## Importer

| # | Element | Shipped app | Status |
|---|---|---|---|
| U1 | Card, heading row, lead | as the songbook, "Teach me my song" + "Close" | fixed (look) |
| U2 | File box | `#f2edf5` box: "Choose a song" + the file input (disabled while busy) | fixed (box); differs: a button opens the system file dialog instead of a browser file input |
| U3 | Formats hint | 12px | match |
| U4 | Working (`role=status`) | "Working on your song…" + Cancel | match; fixed (status role) |
| U5 | Error (`role=alert`) | box | fixed |
| U6 | Size and length limits | > 15 MB, < 1 s or > 10 min refused; opening gives up after 30 s | match |
| U7 | Loaded: name | input, max 100 characters | fixed (max length) |
| U8 | Section line | "Section a–b of total" | match |
| U9 | Previous / next / clear | disabled at the start / end | match |
| U10 | Start and length pickers | number inputs, step .5; start 0…total-1; length 1…min(12, total-start) | differs: steppers; the length stepper's top is min(12, total) and a longer value is clamped to what is left (same outcome) |
| U11 | Hear / stop section, find the melody | secondary + primary | match; fixed (look) |
| U12 | Estimate hint | 12px | match |
| U13 | Analysis | strongest channel; > 32 notes → `err.tooMany`; empty or unclear → `err.unclear`; gives up after 30 s | fixed (30 s limit added) |
| U14 | Review heading | when estimated or notes exist | match |
| U15 | Note boxes | "Note n", pitch select C2–C6 named "Pitch for note n", Remove named "Remove note n"; removing clears the words | match; fixed (box look) |
| U16 | Add a note | disabled at 32; after the last note, 0.7 s; clears the words | match |
| U17 | Words | input, max 500, placeholder; count line; saved hint; primary teach | fixed (max length) |
| U18 | Teach | builds the lesson (errors shown), keeps 12 songs, chooses it | match |
| U19 | Closing | cancels analysis and section playback; the loaded file stays for next time | match |

## Note finder

| # | State / element | Shipped app | Status |
|---|---|---|---|
| N1 | Card | `#ede7f0`, border `#d5c6df`, radius 14, padding 25/30 (23/20) | fixed |
| N2 | Close | round icon button X named "Close note finder", top right | fixed (was a text button) |
| N3 | Eyebrow, title, lead | 9px spaced eyebrow; h2 28px Georgia; 12px lead | fixed (eyebrow was missing) |
| N4 | Ready | primary Mic "Find my note" | match; fixed (icon, look) |
| N5 | Explaining (voice on) | status "Listen first…"; Cancel | match; fixed (status role) |
| N6 | Opening | Cancel only | match |
| N7 | Listening | live note (Georgia 38) or "Listening…", "Keep it easy · n seconds", progress over 5 s, polite live | fixed (look, live region) |
| N8 | Done with a note | "I heard X · octave n." + explanation; primary Check "Use X", Volume "Hear it", text "Try another hum" | fixed (icons, looks) |
| N9 | Done without a note | "Let's try one steady hum." + need text; primary "Try the hum again" | match |
| N10 | Errors | mic declined / lost; "Hear it" failure | match |
| N11 | Use | places the base (exact or nearest), placement "hummed", closes, ready | match |

## Disclosures

| # | Element | Shipped app | Status |
|---|---|---|---|
| D1 | Three `details`, each with a rule above, summary centered 11px muted | Adjust (with a Settings icon), How to practise well, About | fixed (rule, centered); differs: the Settings icon (the engine's disclosure head has no icon slot) |
| D2 | Adjust: language first, then starting note, shorter turns, live hints, style, work on; two notes | each disabled while active; starting note, shorter and style reset feedback; work on chooses | match |
| D3 | Starting note options | the lesson's bounds, note names | match |
| D4 | Work on options | course lessons then imported songs (title · label) | match |
| D5 | How: four paragraphs | 11px | match (12px) |
| D6 | About: name (Georgia 22), "Version x", source link, italic sign-off | version from the package | match; fixed (look, italic). The version is the port's own (1.0.0) |
| D7 | Open state survives a language change | yes | match |

## Languages

| # | Rule | Shipped app | Status |
|---|---|---|---|
| L1 | 11 languages from the same catalogs, English fallback per key | yes | match |
| L2 | Detect from the system, `zh-TW`/`zh-Hant` not given Simplified | yes | match |
| L3 | Coach lines: English from the clip text, others from `coach.*` | yes | match |
| L4 | Song titles, skills, lyrics translated per song; syllables only when the count fits | yes | match |
| L5 | Plural forms (ru, pl) | yes | match |
| L6 | Numbers | `Intl.NumberFormat` integers (same digits for the app's ranges) and percents | fixed (percents) |
| L7 | CJK letter spacing 0 on the kicker, h1 and brand | yes | fixed |
| L8 | Every language fits at 360 and 390 px | wraps | match (tested) |

## Updates and the font setting (new in the port; not in the shipped app)

| # | Behaviour | Status |
|---|---|---|
| X1 | Checks 20 s after start, then every 4 h; after failures 15 min doubling to 4 h | new (tested: `failed_checks_back_off`) |
| X2 | Trusts only downloads signed with `pack/update.pub` (built in by `build.rs`) | new (tested with a throwaway key) |
| X3 | A newer release is only offered; nothing downloads or installs until Update is pressed | new (tested) |
| X4 | Never while a lesson, the microphone, a preview, a panel's sound or a song import is under way; waits for them | new (tested: `safe_to_restart`) |
| X5 | Windows: silent Setup that reopens the app; Android: the system installer, with the "allow installs" hint | new (not run here, see Unverified) |
| X6 | Banner, About line and "Check for updates" in all 11 languages | new (tested) |
| X7 | A build without the key offers nothing and says "Updates are not available in this build." | new (by construction; the key is present now) |
| X8 | "Font" beside the language in "Adjust my session": Remedy Sans UI (default), Remedy Sans, Ahmi Print, Ahmi Pixel, all bundled by the engine. Applies at once to the whole app, is saved, survives a change of language, is disabled during a session like the others. Letters a face lacks come from Remedy Sans UI (Cyrillic is in all four), then the engine's Noto faces for CJK, Arabic, Devanagari and Bengali; fixed-width text is Ahmi Print. Label in all 11 languages | new (tested: `the_font_setting`, every face at both sizes in en, de, ja, ru) |

## Teaching added after 1.0, as first drafted (2.0.0 changed parts of it: see TEACHING-EVIDENCE.md)

The shipped app stops being the specification here: these change what the coach says and does.

| # | Behaviour | Status |
|---|---|---|
| T1 | Verdicts beyond low/high/steady: `key` (the tune's shape kept in another key), `note` (one wrong note, checked before "great"), `leaps` (intervals sung too small), `settle` (notes found late), `sink` (notes left to fall) | new (tested: `the_coach_names_the_kind_of_mistake`) |
| T2 | "Help me with that" on `key` moves the starting note by the semitones sung away | new (tested) |
| T3 | On `note` and `leaps` it starts a two-note drill (`coaching::drill`) and a drill sung well leads back to the tune; the place saved is the tune's | new (tested: `drills_and_memory_rounds_lead_back_into_the_lesson`) |
| T4 | After a phrase sung well: a from-memory round (first note only, hints hidden, pill "From memory"); only that leads on | new (tested) |
| T5 | A new day opens with the tune left longest, from memory, then goes on where it was (`coaching::review_due`) | new (tested as a rule; not driven through a restart) |
| T6 | Tunes without a key of their own are placed in the middle of the notes sung well (`fit_to_range`) | new (tested as a rule) |
| T7 | Live pitch lane under the voice bars (off with "Show live pitch hints" and in from-memory rounds) and the round's picture in the feedback | new (audited in tests; look not compared with anything) |
| T8 | "Hear my singing": the round's singing turns over their notes, from memory only; "Replay my last round" setting | new (tested on the fake microphone) |
| T9 | "My progress" panel | new (tested) |
| T10 | Reference notes are a held, voice-like tone; the chime is unchanged | new (pitch tested; not judged by ear) |
| T11 | Pitch readings every 30 ms for the display; every third one scores, as before | new (scores of the earlier tests unchanged) |
| T12 | Rounds are dated (`date`, as the releases before 1.0.0 wrote it) | new (tested) |

## Remaining differences

- F4 the skip link, F13 the window title, U2 a system file dialog instead of a browser file
  input, U10 steppers instead of number inputs: platform differences, kept on purpose.
- F10 the fonts: the Remedy faces instead of Arial and Georgia, chosen with the Font setting (X8).
- F7 the brand stays 20px on phones (the shipped app drops it to 18px).
- D1 the Settings icon beside "Adjust my session" (engine gap below).
- The voice bars move in 90 ms steps; the shipped CSS eased each change over 100 ms.
- The About version is the port's own (1.0.0).

## Engine gaps

- `widgets::disclosure` has no slot for an icon in its head, so "Adjust my session" has no
  Settings icon, and its open/closed chevron is the engine's (the shipped `details` used the
  browser's marker).
- Sticky elements keep to their parent's box, as CSS does, but `widgets::for_each`-based
  regions add a box around rebuilt content; the app makes that box the sticky one.
- `El::style` closures and variant closures run while the window is being styled, so they
  cannot read `Ui::window_size` (it panics with a borrow error); the app keeps its own
  phone-layout signal, set from a binding. A documented, tracked breakpoint signal on `Ui`
  would remove the workaround.
- No per-element `font-style`: italic text (footer, sign-off) is built as rich text.

## Unverified

- The breathing animation was not watched running; the pictures are still frames, and
  reduced motion is honoured in the painter by construction (`cx.reduced_motion`).
- Real microphone input and audible playback were not used (no sound was played on the test machine);
  decoding with the platform's decoders was (WAV and MP3, `platform_audio_decodes_real_files`).
- The self-update end to end (`pack/e2e_update.py`) and Android's installer hand-off were not
  run: they install software and need the packager and minisign; the release key was never used.
- Phones: only 390 and 360 px test windows, not a real Android device.

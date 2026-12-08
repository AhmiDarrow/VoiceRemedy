# Teaching evidence and implementation decisions

Reviewed 2026-09-24. This is an evidence-informed design rationale, not validation of VoiceRemedy. Automated tests verify software behavior, not that people learn to sing.

## What the research supports, and what it does not

1. Berglin, Pfordresher & Demorest (2022), The effect of visual and auditory feedback on adult poor-pitch remediation, Psychology of Music. https://doi.org/10.1177/03057356211026730
   In a randomized, short adult training study, improvement was strongest in the visual-feedback condition, especially for short melodies. This supports offering pitch-matching practice and visual guidance. It does not establish this app's effectiveness, an ideal practice dose, or improvements in tone quality and expression.

2. Demorest, Nichols & Pfordresher (2018), The effect of focused instruction on young children's singing accuracy, Psychology of Music. Author institution summary: https://pure.psu.edu/en/publications/the-effect-of-focused-instruction-on-young-childrens-singing-accu/ ; DOI https://doi.org/10.1177/0305735617713120
   Over seven months, kindergarteners receiving specialist instruction improved more on pitch-matching tasks, but neither group improved on the familiar-song-from-memory task. Therefore, success at matching notes is not treated as proof of being able to sing a song. The app includes separate connected-phrase and whole-song practice. The school study is not evidence that an unsupervised app reproduces specialist teaching.

3. Blanco, Tassani & Ramirez (2021), Effects of Visual and Auditory Feedback in Violin and Singing Voice Pitch Matching Tasks, Frontiers in Psychology. https://doi.org/10.3389/fpsyg.2021.684693
   This experiment examined different feedback conditions and a retention block. Feedback effects depend on task and modality, and the paper describes mixed results in earlier work. A better score while using guidance is not the same as retained learning. The optional no-live-hints round is a design inference from this distinction, not a proven superior treatment. It still plays the reference and provides a final score, so it is not an unaided memory test.

4. NIDCD, Taking Care of Your Voice. https://www.nidcd.nih.gov/health/taking-care-your-voice
   Public-health guidance supports avoiding vocal extremes and resting a hoarse or tired voice. The app offers transposition, pauses, shorter turns, and explicit comfort/rest guidance. It does not prescribe treatment, infer healthy technique from pitch, or assess vocal injury.

## Resulting teaching structure

- Listen to the reference, then answer: microphone measurement excludes the reference and spoken cues.
- Start with an easy pitch, then small patterns, song lines, and connected whole verses.
- Separate note learning from lyric learning: humming first is suggested; Ode to Joy uses doo without an English lyric adaptation.
- Give practical pitch feedback after an attempt; retain live hints as an optional aid.
- Offer a round with live hints off to encourage listening. Revisit familiar material on another day. No exact daily duration is claimed to be a scientifically established dose.
- Return from a difficult verse to the weakest measured line. This is a practical curriculum choice, not a validated diagnostic method.
- Preserve musical duration ratios at a slower teaching tempo. Every new song note lasts at least 0.6 seconds, leaving time after the 200 ms attack exclusion for multiple pitch measurements. That minimum is an engineering constraint, not a claim about human motor learning.
- Include breath spaces between lines. Learners may pause earlier; there is no forced breath-holding or maximum-range exercise.

## Boundaries and remaining evaluation

The score is the percentage of accepted pitch frames within the band of the reference: 35 cents to begin with, narrowing to 25 and 18 (item 12). The band, minimum sample count, participation threshold, and advancement thresholds are product heuristics, not clinical or standardized mastery cutoffs. They do not measure rhythm accuracy, breath support, tone quality, vowels, expression, or vocal health. Noise, accompaniment, octave errors, and device microphones can mislead detection.

Needed before claiming demonstrated teaching effectiveness: supervised trials with beginners of different ages, baseline and delayed no-hint assessments, unfamiliar-song transfer, independent teacher ratings, and physical-device microphone tests. Improvements in measured pitch alone would still not establish comprehensive singing proficiency. No guaranteed progression from never singing to expert singing is claimed.

5. Paney & Tharp (2021), The effect of concurrent visual feedback on adult singing accuracy, Psychology of Music. https://doi.org/10.1177/0305735619854534
   In a ten-week randomized adult study, both groups improved, but concurrent visual feedback did not produce significantly higher scores than the control condition. This directly cautions against presenting a live pitch display as sufficient, uniquely effective instruction. Findings differ from the shorter poor-pitch remediation study; population, task, and training design matter.

## Added 2026-12-07: diagnosis, drills, memory rounds and review

The same caution applies to everything below: these are design decisions informed by research on other people and tasks, not findings about VoiceRemedy. Each threshold named here is a product heuristic. Where the 2.0 section further down says something different (how a note is measured, when a note is called wrong, which tune the look back picks), the 2.0 section is what the app does now.

6. Pfordresher & Brown (2007), Poor-pitch singing in the absence of "tone deafness", Music Perception 25(2), 95-115. https://doi.org/10.1525/mp.2007.25.2.95
   A study of inaccurate singers who could still hear pitch differences; as we read it, it describes errors such as singing a tune transposed and compressing the size of its intervals. This is why the coach now separates three cases it used to report as "low" or "high": the tune's shape kept in another key (the tune is moved to the singer, as a teacher changes key), intervals sung too small (the widest jump is drilled), and one wrong note. The detection rules (a whole-tune offset of 1.5 semitones or more with 80% of frames agreeing; 20 cents lost per semitone climbed with the upper notes flat and the lower notes sharp; one note heard long enough to count, under 50% close and typically more than 50 cents off, while the others average 75%) are ours, not the paper's, and a microphone's octave or harmonic errors can trigger them wrongly.

7. Hutchins & Peretz (2012), A frog in your throat or in your ear? Searching for the causes of poor singing, Journal of Experimental Psychology: General 141(1), 76-97. https://doi.org/10.1037/a0025064
   The paper compares matching a pitch with the voice against matching it with an instrument-like control, and matching targets of different timbres. We take from it only a design direction: a voice-like target is a reasonable thing for a voice to copy. The reference note is therefore a held, harmonic "ah"-shaped tone rather than a fading plain one. Whether this particular synthetic sound helps anyone has not been tested, and it has not been judged by ear on phone or tablet speakers.

8. Salmoni, Schmidt & Walter (1984), Knowledge of results and motor learning: a review and critical reappraisal, Psychological Bulletin 95(3), 355-386. https://doi.org/10.1037/0033-2909.95.3.355
   The review behind the "guidance" caution: feedback that is always present can help performance during practice while leaving less behind afterwards. Together with items 3 and 5 above this is the reason for the from-memory round (first note only, no live hints) that now stands between singing a tune well and moving on, and for showing the round's picture after the attempt rather than only during it. The live pitch dot is still offered, because item 1 found visual feedback useful for remediation; it can be switched off.

9. Cepeda, Pashler, Vul, Wixted & Rohrer (2006), Distributed practice in verbal recall tasks: a review and quantitative synthesis, Psychological Bulletin 132(3), 354-380. https://doi.org/10.1037/0033-2909.132.3.354 ; Roediger & Karpicke (2006), Test-enhanced learning: taking memory tests improves long-term retention, Psychological Science 17(3), 249-255. https://doi.org/10.1111/j.1467-9280.2006.01693.x
   Spacing and retrieval practice are among the sturdier findings about memory, but both papers concern verbal material, not singing. The transfer to melodies is an assumption. The app's version is small: on a new day, one earlier short tune (the one most recently sung well as a connected phrase, other than the lesson of the day; never a whole song) is sung from memory, and one good round of it leads back to where the session was. No schedule or interval is claimed to be optimal.

What the new measurements are and are not:

- (1.x wording, kept for the record; see item 13 for what 2.0 does.) "Found late" and "left to sink" compare the typical pitch in the first third of a note with the last third, and only in listen-and-repeat rounds, where each note has seconds of its own. In a connected phrase a singer slightly behind the beat would look the same as one searching for every note, so there the coach does not say it. The first 250 ms of every note is still not measured, so a quick scoop into a note is invisible; only a slow search or a drift over a held note shows. "Sinking" is described to the learner as usually a matter of breath, which is a teacher's rule of thumb, not something a microphone can confirm.
- The two-note drill is part-practice chosen by measurement, the same idea as returning from a verse to its weakest line. It is not a validated remediation method.
- "Your key" places a tune in the middle of the notes sung close to target in the latest twelve rounds. That is the range the lessons happened to ask for and the learner happened to hit, not a vocal range or voice type.
- Hearing a round back over its notes is an aid to self-listening. The take is aligned by the round's clock, not by the audio device's delay, so the notes under the voice can lead or trail it slightly.
- The progress view compares the share of close singing in the first five saved rounds with the latest five. Those rounds are of different lessons, so the comparison says "closer to target on what was asked", not "a better singer".

A human teacher still hears and sees what this app cannot: tone, strain, breath, posture, vowels, rhythm and expression. Nothing here claims otherwise.

## Added for 2.0: starting from the voice, one cue at a time, and a page that moves

How these were sourced: for 2.0 the literature was searched again and summarised. Several papers below could only be read as abstracts or through secondary summaries, and that is marked. Curriculum order, session length and the choice of exercises are teaching convention, not trial results. Nothing here has been tested on VoiceRemedy itself.

10. Wulf & Lewthwaite (2016), Optimizing performance through intrinsic motivation and attention for learning: the OPTIMAL theory of motor learning, Psychonomic Bulletin & Review. https://doi.org/10.3758/s13423-015-0999-9 (abstract read)
    Three things are reported to help motor learning: an external focus of attention, a sense of autonomy, and the expectation of doing well. The coach's lines are therefore about the sound and the note ("think higher", "let it settle down"), never about the throat. Small real choices are offered (again or on, lower or higher, hear yourself or not). Whether an external focus helps beginner singers specifically has not been shown.

11. Feedback that names what went right: Chiviacowsky & Wulf (2007), Feedback after good trials enhances learning, Research Quarterly for Exercise and Sport (known from search summary, not opened). The coach now says the part of a round that landed (the start, the top note or the ending) before the one thing to change, and says one thing only. The detailed record is the page itself, which the learner can look at or not.

12. A band of "on the note": inside it the coach says only "that's it" (three ways, in turn). This is bandwidth feedback as described in the motor-learning literature (Sherwood 1988, known, not opened). The band starts at 35 cents, which is kind to a beginner and not what a musician would call in tune, so it narrows as rounds land: to 25 cents after five of the latest six rounds at 35 were on the note with the newest among them, then to 18 the same way, and it widens a step again if five of six stop landing. The coach says when she starts asking for closer, and the bars on the page are drawn exactly as thick as the band. The three widths and the five-of-six rule are ours. Below about 18 cents a consumer microphone and a moving voice do not support a judgement. One side effect: the progress view's "first rounds against latest" compares rounds judged by different bands, so the figure can dip when the band narrows.

    The chime that marks the singer's turn used to be one fixed high note whatever the key. A tone heard between a note and its reproduction disturbs the memory of its pitch, where a sound without pitch barely does (Deutsch 1970, Tones and numbers: specificity of interference in immediate memory, Science 168; known, not opened). The chime is now the note about to be sung, octaves up, and before a hum, which has no note, it is a tick without pitch. It sounds in the quiet beat before the turn opens, so it is never measured as singing.

13. Notes found late are no longer a fault. Untrained singers take longer to settle on a pitch (reported in the Hutchins & Peretz work, item 7, read through a secondary summary). The 1.x draft of this feature told the learner so; 2.0 does not.

14. Pfordresher & Greenspon (2025), Effects of pitch range on singing accuracy training, Musicae Scientiae. https://doi.org/10.1177/10298649241289542 (abstract read)
    Training over a range of about an octave improved single-pitch matching where a narrow range did not. The first version of "your key" placed every tune in the middle of the notes already sung well, which would have fenced the learner in. Tunes now start there and are set a semitone or two off that centre, differently from one lesson to the next, so the notes practised spread over a wider range as the lessons go on.

15. Starting from the learner's own note, humming first, and slides before fixed pitches are common practice in adult remediation and in voice teaching. We found no controlled trial of them. They are here because they ask for nothing that can be wrong: the first lesson is a hum on any note, the lessons then start from that note, and the second is a slide whose only measure is how far it travels.

16. Semi-occluded sounds (a hum, a lip trill, a straw): Titze (2006), Voice training and therapy with a semi-occluded vocal tract, Journal of Speech, Language, and Hearing Research. https://doi.org/10.1044/1092-4388(2006/035) (abstract only). This is a modelling rationale; the trials that exist are small and mostly with voice patients. This is why the first sound the app asks for is a hum; it makes no claim about it to the learner.

17. What the voice is told about itself. The short explanations in "How to practise well" follow standard voice science as presented by the National Center for Voice and Speech tutorials (https://ncvs.org/tutorials/voluntary-register-changes/) and UNSW's voice acoustics pages (https://www.phys.unsw.edu.au/jw/voice.html): pitch comes mostly from how stretched the vocal folds are; a crack is the folds changing between a thicker and a thinner way of vibrating; a high note is easier lighter and quieter. "It is not damage" is our reading of the mechanism, not a quoted finding.

18. Stopping. NIDCD (item 4) for resting a hoarse or tired voice. The four-week rule for seeing a doctor about hoarseness is from the AAO-HNS hoarseness guideline as summarised by the American Academy of Family Physicians, https://www.aafp.org/pubs/afp/issues/2018/1115/p606.html. The suggested stop (after eight minutes of rounds, which is around a quarter of an hour at the app) is convention; no study sets a limit for beginners.

19. Mayer's segmenting principle (cited from summaries, not opened) for keeping what is said before the learner acts to a sentence or two. The coach's introductions were cut from eleven to fifteen seconds to five to ten (a first visit also hears a ten-second welcome, once), the per-turn "get ready" was replaced by a second of quiet to hear the note inwardly, and how a turn works is said only until two rounds with notes have been sung. The quiet beat rests on the correlation between auditory imagery and in-tune singing (Pfordresher & Halpern 2013, https://doi.org/10.3758/s13423-013-0401-8, abstract read), which is a correlation, not a training result.

What the new measurements are and are not:

- A note is measured after its turn has ended, from every reading of that turn. The way into the note is set aside (readings in the first 200 ms of the turn, and up to 450 ms more at the start of a note sung straight after another, while the voice is still nearer the note before), single stray readings are removed with a median of three, and what counts toward the score is the mean of seven readings (210 ms) around each counted moment. That is about one cycle of a vibrato, so a voice that moves evenly around the note is judged by where it is centred, and a singer who comes in late is judged on the note they sang, not on the wait. The word on the page while singing uses the same kind of centre. Judging single moments at the old rate (one every 90 ms, almost exactly twice a typical vibrato rate) scored a centred vibrato anywhere from none to all of it on the note, by luck.
- Each note is also judged on its own. A note that is plainly wrong (mostly off and typically more than 50 cents away, counted in four readings or more, about a third of a second, or more than 80 cents away however short) is named even when the round as a whole was close, because a short wrong note is a small share of the frames and would otherwise pass. At least as many notes must have been right as wrong for this to be said.
- A note counts as measured from three readings, and the first 200 ms of every note is left out. The shortest notes in the songs last 0.6 s, which leaves four.
- A round counts as heard from twenty readings, or from six when the voice was there for most of the time it was asked for, so a short phrase sung through is not answered with "I couldn't hear you".
- "The tune in another key" is said only when at least two different pitches of the tune were measured; one note sung off is one note sung off.
- The lines of a song are all set in the key of the whole song, so a line learnt on its own is the same notes when the verse comes.
- A round counts as heard from twenty readings, or from six when the voice was there for most of the time it was asked for, so a short phrase sung through is not answered with "I couldn't hear you".
- "The tune in another key" is said only when at least two different pitches of the tune were measured; one note sung off is one note sung off.
- The lines of a song are all set in the key of the whole song, so a line learnt on its own is the same notes when the verse comes.
- More than two semitones from the note, and not the tune in another key, is not "a little under": the coach says it was a long way off and offers to find where the voice sits.
- What the coach plays before a connected phrase is one sound, so its notes fall exactly on their beats, at the same tempo as "Hear the melody" and as the singing turn. "Shorter singing turns" shortens the turns of a round sung a note at a time; it never changes a tune's tempo.
- The detector hears down to 55 Hz. The lowest note a lesson can ask for is C2 (65.4 Hz), so a voice that sings it flat is heard as flat.
- A hum is judged only by whether it rested on one note (the middle half of its readings within a semitone and a half). A slide is judged only by how far it travelled (four semitones or more, ignoring the outermost twentieth at each end) and whether it jumped. A jump is reported as the voice changing gears; it may equally be the microphone mishearing an octave.
- The app still measures pitch only. Breathiness, roughness, vowel and "vocal health" measures (jitter, shimmer, cepstral peak, formants) are deliberately not used: on consumer microphones they vary with the device and the room, and a number that looks like a health reading would be worse than none.

The page:

- The stave follows the display used in the visual-feedback studies above: the note as a bar, the voice as a line against it. The bar is as thick as "on the note" (or the thinnest that can be drawn, in which case the dot is judged against the bar as drawn), and whether the voice is on it is shown by position, by a filled or hollow dot and by a word, never by colour alone. With hints switched off, and in every round from memory, the voice is not drawn while singing and the living page does not show where it is; a round from memory also keeps all but the first note of the tune off the page until it has been sung. Afterwards the page shows everything, every pass of every note.
- The living page (the lines behind everything that swing with the voice, drift while it is sharp or flat, and go even and still when the note is found) is a design idea borrowed from the strobe tuner, where stillness means in tune. It is not evidence-based, it can be turned off, and the system's reduced-motion setting stills it. It runs on Windows and Linux where there is a graphics card; without one, and on Android, there is no moving page.
- The coach's voice is the same offline voice as before, rendered a sentence at a time with set pauses and brought to one loudness. No one has yet listened to the new clips; that judgement is still owed.

Voice-placement note: the main session status explicitly reports when the separate voice check is active. The stable-hum and octave-shift thresholds are engineering heuristics, not standardized clinical measures. Octave recommendations require agreement across measured notes, sufficient participation, and a target that fits the detector range; mixed offsets and insufficient samples do not trigger automatic recommendations.

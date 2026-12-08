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
- Preserve musical duration ratios at a slower teaching tempo. Every new song note lasts at least 0.6 seconds, leaving time after the 250 ms attack exclusion for multiple pitch measurements. That minimum is an engineering constraint, not a claim about human motor learning.
- Include breath spaces between lines. Learners may pause earlier; there is no forced breath-holding or maximum-range exercise.

## Boundaries and remaining evaluation

The score is the percentage of accepted pitch frames within 35 cents of the reference. The 35-cent window, minimum sample count, participation threshold, and advancement thresholds are product heuristics, not clinical or standardized mastery cutoffs. They do not measure rhythm accuracy, breath support, tone quality, vowels, expression, or vocal health. Noise, accompaniment, octave errors, and device microphones can mislead detection.

Needed before claiming demonstrated teaching effectiveness: supervised trials with beginners of different ages, baseline and delayed no-hint assessments, unfamiliar-song transfer, independent teacher ratings, and physical-device microphone tests. Improvements in measured pitch alone would still not establish comprehensive singing proficiency. No guaranteed progression from never singing to expert singing is claimed.

5. Paney & Tharp (2021), The effect of concurrent visual feedback on adult singing accuracy, Psychology of Music. https://doi.org/10.1177/0305735619854534
   In a ten-week randomized adult study, both groups improved, but concurrent visual feedback did not produce significantly higher scores than the control condition. This directly cautions against presenting a live pitch display as sufficient, uniquely effective instruction. Findings differ from the shorter poor-pitch remediation study; population, task, and training design matter.

## Added 2026-12-07: diagnosis, drills, memory rounds and review

The same caution applies to everything below: these are design decisions informed by research on other people and tasks, not findings about VoiceRemedy. Each threshold named here is a product heuristic.

6. Pfordresher & Brown (2007), Poor-pitch singing in the absence of "tone deafness", Music Perception 25(2), 95-115. https://doi.org/10.1525/mp.2007.25.2.95
   A study of inaccurate singers who could still hear pitch differences; as we read it, it describes errors such as singing a tune transposed and compressing the size of its intervals. This is why the coach now separates three cases it used to report as "low" or "high": the tune's shape kept in another key (the tune is moved to the singer, as a teacher changes key), intervals sung too small (the widest jump is drilled), and one wrong note. The detection rules (a whole-tune offset of 1.5 semitones or more with 80% of frames agreeing; 20 cents lost per semitone climbed with the upper notes flat and the lower notes sharp; one note heard for half a second or more, under 50% close and typically more than 50 cents off, while the others average 75%) are ours, not the paper's, and a microphone's octave or harmonic errors can trigger them wrongly.

7. Hutchins & Peretz (2012), A frog in your throat or in your ear? Searching for the causes of poor singing, Journal of Experimental Psychology: General 141(1), 76-97. https://doi.org/10.1037/a0025064
   The paper compares matching a pitch with the voice against matching it with an instrument-like control, and matching targets of different timbres. We take from it only a design direction: a voice-like target is a reasonable thing for a voice to copy. The reference note is therefore a held, harmonic "ah"-shaped tone rather than a fading plain one. Whether this particular synthetic sound helps anyone has not been tested, and it has not been judged by ear on phone or tablet speakers.

8. Salmoni, Schmidt & Walter (1984), Knowledge of results and motor learning: a review and critical reappraisal, Psychological Bulletin 95(3), 355-386. https://doi.org/10.1037/0033-2909.95.3.355
   The review behind the "guidance" caution: feedback that is always present can help performance during practice while leaving less behind afterwards. Together with items 3 and 5 above this is the reason for the from-memory round (first note only, no live hints) that now stands between singing a tune well and moving on, and for showing the round's picture after the attempt rather than only during it. The live pitch dot is still offered, because item 1 found visual feedback useful for remediation; it can be switched off.

9. Cepeda, Pashler, Vul, Wixted & Rohrer (2006), Distributed practice in verbal recall tasks: a review and quantitative synthesis, Psychological Bulletin 132(3), 354-380. https://doi.org/10.1037/0033-2909.132.3.354 ; Roediger & Karpicke (2006), Test-enhanced learning: taking memory tests improves long-term retention, Psychological Science 17(3), 249-255. https://doi.org/10.1111/j.1467-9280.2006.01693.x
   Spacing and retrieval practice are among the sturdier findings about memory, but both papers concern verbal material, not singing. The transfer to melodies is an assumption. The app's version is small: on a new day, one earlier short tune (the one left longest among those already sung well as a connected phrase; never a whole song) is sung from memory, and one good round of it leads back to where the session was. No schedule or interval is claimed to be optimal.

What the new measurements are and are not:

- "Found late" and "left to sink" compare the typical pitch in the first third of a note with the last third, and only in listen-and-repeat rounds, where each note has seconds of its own. In a connected phrase a singer slightly behind the beat would look the same as one searching for every note, so there the coach does not say it. The first 250 ms of every note is still not measured, so a quick scoop into a note is invisible; only a slow search or a drift over a held note shows. "Sinking" is described to the learner as usually a matter of breath, which is a teacher's rule of thumb, not something a microphone can confirm.
- The two-note drill is part-practice chosen by measurement, the same idea as returning from a verse to its weakest line. It is not a validated remediation method.
- "Your key" places a tune in the middle of the notes sung close to target in the latest twelve rounds. That is the range the lessons happened to ask for and the learner happened to hit, not a vocal range or voice type.
- Hearing a round back over its notes is an aid to self-listening. The take is aligned by the round's clock, not by the audio device's delay, so the notes under the voice can lead or trail it slightly.
- The progress view compares the share of close singing in the first five saved rounds with the latest five. Those rounds are of different lessons, so the comparison says "closer to target on what was asked", not "a better singer".

A human teacher still hears and sees what this app cannot: tone, strain, breath, posture, vowels, rhythm and expression. Nothing here claims otherwise.

Voice-placement note: the main session status explicitly reports when the separate voice check is active. The stable-hum and octave-shift thresholds are engineering heuristics, not standardized clinical measures. Octave recommendations require agreement across measured notes, sufficient participation, and a target that fits the detector range; mixed offsets and insufficient samples do not trigger automatic recommendations.

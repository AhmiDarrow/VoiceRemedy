# VoiceRemedy

**A singing coach that listens.** She starts from your own voice, plays you a note, listens while you sing it back, and tells you one thing to try next. No account, no internet, nothing leaves your device.

**[Download the latest version](https://github.com/AhmiDarrow/VoiceRemedy/releases/latest)** for Windows, Android, Fire tablets and Linux.

<p align="center">
  <img src="docs/screens/singing.png" alt="Singing a note: the tune is a line of bars, and your voice is an ink line moving across the one being sung" width="48%">
  <img src="docs/screens/feedback.png" alt="After a round: the page keeps where your voice sat on every note, and the one that needs care is ringed" width="48%">
</p>

## Most people who think they can't sing hear perfectly well

Singing in tune is a skill: linking what your ear hears to what your voice does. It can be learned, and that is all VoiceRemedy teaches.

## How a lesson goes

1. **It starts with you.** The first lesson is a hum on any note that feels easy. The lessons then begin from that note, so nothing has to be reached for.
2. **She plays a note.** You get a quiet second to hear it in your head, then a soft chime.
3. **You sing it back.** The tune is a line of bars on the page. Your voice is an ink line moving across them: on the bar is on the note.
4. **She tells you what went right, and one thing to change.** Then you choose: again, or on.

You never need a musical term. There is nothing to set up.

## She teaches like a teacher

Most apps give you a score. VoiceRemedy works out *what kind* of mistake it was, because each kind needs a different fix.

- **Right tune, wrong key?** Then nothing is wrong with your ear. She moves the tune to where your voice went.
- **One note off?** It is ringed on the page, and you practise just that note and the one beside it before putting them back.
- **Jumps too small?** If your high notes fall short and your low notes stay high, she says so and practises the widest jump with you.
- **Do you really know it?** After you sing a tune well she asks for it again from memory, with only the first note to start you.
- **A look back.** On a new day she starts with a tune from before, to help it stick.
- **Room to grow.** Tunes start where your voice is comfortable and range a little further as you go.
- **Accurate, not flattering.** "On the note" starts generous and tightens as you improve, and the bars on the page thin to match. Even the chime before your turn is the note you are about to sing.

She also says things that are true about your voice: that a crack is your voice changing gears, not damage; that a high note is easier quieter, not louder; and when to stop for the day.

## A page that moves with your voice

<p align="center">
  <img src="docs/screens/home.png" alt="The first lesson: find your own note" width="48%">
  <img src="docs/screens/progress.png" alt="My progress: the notes sung well, first rounds against the latest, steps against leaps, tunes known from memory" width="48%">
</p>

- **The page keeps what you sang.** After a round, the ink stays: every note, and where your voice sat on it.
- **The paper is alive.** Fine lines behind everything swing with your voice, drift while you are too high or too low, and go still and even when you find the note. Stillness means you are there. (Windows and Linux; you can switch it off, and it respects your system's reduced-motion setting.)
- **Hear your voice.** **Hear my singing** plays your round back with the right notes sounding under it.
- **My progress** shows the notes you sing well, your first rounds against your latest, and the tunes you know by heart.

## Songs

- **Teach me a song** has six songs everyone knows: Mary Had a Little Lamb, Twinkle Twinkle, Ode to Joy, London Bridge, Are You Sleeping and Row Your Boat. One line at a time, then the whole verse.
- **Upload a song** learns a short part of your own recording. Hum a tune into your phone, pick the part you want, check the notes it found, and she teaches it to you. Clean singing or humming works best; a full band recording often does not.

## Private by design

- Works fully offline. No account, no ads, no tracking. The one thing it fetches is the list of new versions from GitHub, shortly after it starts and every few hours; nothing about you is sent.
- Your singing is never saved or sent anywhere. Your last round is kept in memory only so you can hear it back, and it is gone when the next round starts. You can switch that off in **Adjust my session**.
- Only your practice numbers and settings are stored, and only on your device.

## What it cannot do

VoiceRemedy hears **pitch**: whether a note is high, low or on the note. It cannot hear tone, breathing, strain, vowels, rhythm or feeling, and it cannot see you. A human teacher can. If your voice is hoarse or tired, rest it.

The teaching follows published research on how people learn to sing in tune and on how the voice works, but the app itself has not been tested in a study. [What the research says and where it stops](TEACHING-EVIDENCE.md).

## Languages

The screen is in English, Español, Français, Deutsch, Português (Brasil), Italiano, Русский, Polski, 日本語, 한국어 and 简体中文. The coach's voice is English.

## Installing

Get the files from the [latest release](https://github.com/AhmiDarrow/VoiceRemedy/releases/latest) and follow the [install guide](releases/INSTALL-2.0.0.md). On Windows, run the setup file; Windows may warn that it is not from a known publisher. On Android and Fire, open the APK and allow the install. Once installed, the app offers new versions itself and installs one only when you press **Update**.

## For developers

The app is written in Rust on [RemedyUI](https://github.com/AhmiDarrow/RemedyUI). Building, testing and releasing are described in [remedyui/README.md](remedyui/README.md). The songs and the coach's voice are credited in [SONG-AND-VOICE-CREDITS.md](SONG-AND-VOICE-CREDITS.md). The earlier web version of the app is kept in `src/` for reference.

"Hope this helps" - Ahmi

# VoiceRemedy

**A singing coach that listens.** She explains, plays you a note, listens while you sing it back, and tells you what to try next. No account, no internet, nothing leaves your device.

**[Download the latest version](https://github.com/AhmiDarrow/VoiceRemedy/releases/latest)** for Windows, Android, Fire tablets and Linux.

<p align="center">
  <img src="docs/screens/home.png" alt="The coach's home screen: one card with Start my lesson" width="48%">
  <img src="docs/screens/singing.png" alt="Singing a note: a green dot shows the voice sitting on the note" width="48%">
</p>

## How a lesson goes

1. Press **Start my lesson**. A calm voice tells you what you are about to do.
2. She plays a note. A soft chime says it is your turn.
3. You sing it back. A dot shows your voice against the note while you sing.
4. She tells you what she heard and what to do about it. Press **Help me with that** and she takes you there.

You never need to know a musical term. There is nothing to set up and no dashboard to manage.

## She teaches like a teacher

Most apps give you a score. VoiceRemedy works out *what kind* of mistake it was, because each kind needs a different fix.

- **Right tune, wrong key?** Then nothing is wrong with your ear. She moves the tune to where your voice went.
- **One note off?** She names it and gives you just the two notes around it to practise, then puts them back into the tune.
- **Jumps too small?** If your high notes fall short and your low notes stay high, she says so and practises the widest jump with you.
- **Finding notes late, or letting them sink?** She hears the difference and tells you which.
- **Do you really know it?** After you sing a tune well she asks for it again from memory, with only the first note to start you. That is the round that counts.
- **A look back.** On a new day she starts with a tune from before, to help it stick.
- **Your key.** New tunes are placed where your voice has been comfortable.

<p align="center">
  <img src="docs/screens/feedback.png" alt="Feedback after a round: the note that went wrong is named, with a picture of every note and where the voice sat" width="48%">
  <img src="docs/screens/progress.png" alt="My progress: the notes sung well, first rounds against the latest, steps against leaps, tunes known from memory" width="48%">
</p>

## See it and hear it

- **See your voice.** After each round a picture shows every note of the tune and where your voice sat on it.
- **Hear your voice.** **Hear my singing** plays your round back with the right notes sounding under it, so you can hear where you drifted.
- **My progress** shows the notes you sing well, how your first rounds compare with your latest, and the tunes you know by heart.

## Songs

- **Teach me a song** has six songs everyone knows: Mary Had a Little Lamb, Twinkle Twinkle, Ode to Joy, London Bridge, Are You Sleeping and Row Your Boat. You learn one line at a time, then the whole verse.
- **Upload a song** learns a short part of your own recording. Hum a tune into your phone, pick the part you want, check the notes it found, and she teaches it to you. Clean singing or humming works best; a full band recording often does not.
- **Find my note and octave** listens to you hum and starts the lesson where your voice sits.

## Private by design

- Works fully offline. No account, no ads, no tracking.
- Your singing is never saved or sent anywhere. Your last round is kept in memory only so you can hear it back, and it is gone when the next round starts. You can switch that off in **Adjust my session**.
- Only your practice numbers and settings are stored, and only on your device.

## What it cannot do

VoiceRemedy hears **pitch**: whether a note is high, low or on target. It cannot hear tone, breathing, strain, vowels, rhythm or feeling, and it cannot see you. A human teacher can. If your voice is hoarse or tired, rest it.

The teaching follows published research on how people learn to sing in tune, but the app itself has not been tested in a study. [What the research says and where it stops](TEACHING-EVIDENCE.md).

## Languages

The screen is in English, Español, Français, Deutsch, Português (Brasil), Italiano, Русский, Polski, 日本語, 한국어 and 简体中文. The coach's voice is English.

## Installing

Get the files from the [latest release](https://github.com/AhmiDarrow/VoiceRemedy/releases/latest) and follow the [install guide](releases/INSTALL-1.0.1.md). On Windows, run the setup file; Windows may warn that it is not from a known publisher. On Android and Fire, open the APK and allow the install. Once installed, the app offers new versions itself and installs one only when you press **Update**.

## For developers

The app is written in Rust on [RemedyUI](https://github.com/AhmiDarrow/RemedyUI). Building, testing and releasing are described in [remedyui/README.md](remedyui/README.md). The songs and the coach's voice are credited in [SONG-AND-VOICE-CREDITS.md](SONG-AND-VOICE-CREDITS.md). The earlier web version of the app is kept in `src/` for reference.

"Hope this helps" - Ahmi

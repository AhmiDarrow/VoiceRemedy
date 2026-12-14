# Install VoiceRemedy

Download the installers from the VoiceRemedy release page on GitHub (Releases → latest version). Lessons, coaching audio, and pitch analysis work offline after installation.

## Windows PC

Open `VoiceRemedy_2.0.2_x64-setup.exe` and follow the installer. It installs for your current Windows account and creates a Start menu entry. If an earlier VoiceRemedy is installed, Setup replaces it, and the new app carries over your practice history, preferences and imported songs on its first start. Windows may warn that the installer is not code-signed. To run without installing, unzip `VoiceRemedy_2.0.2_x64-portable.zip` and open the program inside.

Open VoiceRemedy, press **Start my lesson**, and follow the spoken coach. Allow microphone access when Windows or the app asks. If access is denied, check Windows Settings → Privacy & security → Microphone, including access for desktop apps.

## Android phone or tablet

Copy `VoiceRemedy_2.0.2_universal.apk` to the device and open it in its file manager. Android may ask you to permit installation from that file manager. Install, open VoiceRemedy, and allow microphone access when you begin a practice. No Google account or Play services are needed.

## Fire HD 10, 2021 or newer

1. Use the adult/parent profile to install the app.
2. Connect the tablet to your PC by USB, select file transfer if prompted, and copy `VoiceRemedy_2.0.2_universal.apk` into the tablet's Downloads folder.
3. Open the APK from the tablet's file manager. If Fire OS blocks installation, use its **Install unknown apps** setting to allow that file manager, then open the APK again. Menu names vary by Fire OS version.
4. Open VoiceRemedy and allow its microphone when starting an exercise. The first lesson is **Find your own note**.
5. You can revoke the file manager's unknown-app installation permission afterward; VoiceRemedy will continue to work.

The same APK supports Android and Fire. It does not require installing the Play Store or replacing the Fire operating system. Amazon lists the 2021 Fire HD 10 as Fire OS 7 / Android API 28; this app's minimum is Android 8.0 (API 26). Compatibility is designed for that range but needs confirmation on your physical tablet.

Amazon Kids profiles restrict access to sideloaded apps. Installing in the parent profile does not guarantee that the APK will appear in a child profile. If it cannot be shared through the tablet's normal parental controls, use the parent profile with your supervision. VoiceRemedy contains no ads, purchases, accounts, or social features. The About section links to the project source on GitHub.

## Linux

Download `VoiceRemedy_2.0.2_linux-x86_64`, make it executable (`chmod +x VoiceRemedy_2.0.2_linux-x86_64`) and run it. `VoiceRemedy-2.0.2-linux-x86_64.tar.gz` holds the same program with its icon and a desktop entry. It needs a 64-bit desktop with sound (PipeWire, PulseAudio or ALSA) and a microphone.

## A gentle first practice

Use a quiet room and tap **Start my lesson**. The first lesson asks only for an easy hum, on any note, after a soft tick; the lessons then start from that note. After that the coach plays a note, gives you a quiet second to hear it in your head, and a soft chime marks your turn. Sing it back, then hear what she heard. Tap **What's next?** or **Help me with that** to continue. **Pause session** stops the coach and microphone at any time.

Choose **Teach me a song** for song instruction or **Find my note and octave** to choose an easier starting point. **Adjust my session** contains shorter turns and other options. The speaker control enables a text-guided alternative.

If no clear voice is detected, the app asks you to try again instead of inventing a score. If anything feels uncomfortable, stop and rest.

## Build status

The APK is signed with a dedicated release key for personal sideloading, and the Windows installer is not code-signed. Neither is a Play Store or Amazon Appstore release. 2.0.2 keeps the 0.7.1 key, so it installs over 0.7.1, 0.8.x, 1.0.x and earlier 2.0 releases and keeps that history. The key that signed 0.7.0 is no longer available: uninstall 0.7.0 once before installing 2.0.2. Uninstalling clears the on-device practice history.

## Updates

VoiceRemedy checks for a newer release after it starts and every few hours. A newer version is only offered; nothing is downloaded or installed until you press **Update**. Downloads are checked against the VoiceRemedy update key, and one that does not match is refused. **About** has **Check for updates**. An existing 1.0 or 2.0 installation is offered 2.0.2 this way and updates in place.

## Teach your own song

Choose **Upload a song**, select an audio file, and choose a short section. Tap **Find the melody**, review or edit the estimated notes, then choose **Teach me this melody** and **Start my lesson**.

Your audio stays local. Solo singing works best; a full band recording can confuse the melody estimate. The coach teaches the reviewed notes, with simplified practice timing. Saved sections are available in **Adjust my session → Work on**.

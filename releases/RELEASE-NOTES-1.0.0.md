VoiceRemedy 1.0.0 is the offline singing coach rebuilt as a native app, for Windows, Android, and Fire tablets.

## What changed
- VoiceRemedy is now a native app built on RemedyUI instead of a web page inside a window. On Windows it no longer needs Microsoft WebView2.
- The lessons, the spoken coach, pitch feedback, song import and the languages work as before. The few places that still look or behave a little differently are listed in `remedyui/PARITY.md` in the source.
- New Font setting: the app draws its text in the Remedy faces (Remedy Sans UI by default).
- The app can now update itself. It checks for a newer release after it starts and every few hours. A newer version is only offered: nothing is downloaded or installed until you press **Update**. Every download is checked against the VoiceRemedy update key before it is installed, and one that does not match is refused. On Windows the update installs without a wizard and reopens the app; on Android the system installer asks you to confirm, as it always does. About has **Check for updates**.

## Upgrading
- Windows: run the new Setup. It replaces the earlier VoiceRemedy (its program, uninstaller, Start menu shortcut and settings key) and installs the new one for your Windows account. On its first start the new app carries over your practice history, preferences and imported songs from the earlier app. The earlier app's data is only read, never changed or deleted. The carry-over has been tested with copies of the earlier app's storage, not yet on a real upgraded PC, so please tell me if anything is missing. Rounds sung in 1.0.0 are not dated in the history; carried-over rounds keep their dates.
- Android / Fire: 1.0.0 keeps the 0.7.1 release key, so it installs over 0.7.1, 0.8.0 and 0.8.1. On its first start it carries over the history from the earlier app on the device, the same way as on Windows (also not yet tried on a real upgraded device).
- Android 8.0 or newer is now required (earlier versions allowed Android 7.0). Fire HD 10 (2021) runs Android 9 and is fine.
- The key that signed 0.7.0 is no longer available. If you still have 0.7.0 on Android or Fire, uninstall it once, then install 1.0.0. Uninstalling clears the on-device practice history.

## Downloads
- Windows: VoiceRemedy_1.0.0_x64-setup.exe (installer) or VoiceRemedy_1.0.0_x64-portable.zip (no install)
- Android / Fire: VoiceRemedy_1.0.0_universal.apk
- Installation instructions: INSTALL.md
- File verification: SHA256SUMS-1.0.0.txt
- latest.json and the .sig files are for the app's updater.

The Windows installer is not code-signed, so Windows may warn you the first time. The Android / Fire APK is signed with the dedicated release key for personal sideloading. It is not a Play Store or Amazon Appstore build.

Built with RemedyUI at commit 58c1741e (AhmiDarrow/RemedyUI main).

The app measures pitch, not overall vocal technique or vocal health.

"Hope this helps" - Ahmi

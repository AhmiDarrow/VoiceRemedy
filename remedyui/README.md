# VoiceRemedy on RemedyUI

Cargo fetches the pinned RemedyUI revision (v3.0.1). Use the cargo-remedy packager from the same RemedyUI version for release builds.

## Build and test

```sh
cargo test --release --config 'profile.release.panic="unwind"'
cargo clippy --release --all-targets -- -D warnings
cargo run --release
```

The tests unwind, and the release profile aborts on a panic. A plain `cargo test --release`
builds the library both ways, and since the library is also a `cdylib` its files carry no hash,
so the two builds overwrite each other and the tests or the program fail to link. The
`--config` above builds it once.

## Package

Install the packager once, from the RemedyUI checkout:
`cargo install --path crates/cargo-remedy`. Then, in this folder:

```sh
cargo remedy package                    # Windows: needs Inno Setup 6 for the installer
cargo remedy package --target android   # needs ANDROID_HOME (NDK, build-tools, platform 36), a JDK,
                                        # and the aarch64 and armv7 Android Rust targets
```

Results are in `target/remedy/dist`. Windows packages are unsigned. Without Inno Setup only
the portable zip is made.

**Windows.** Setup replaces the shipped per-user install: its program, uninstaller,
uninstall entry, `HKCU\Software\Ahmi Darrow\VoiceRemedy` and its Start menu shortcut (in a
`VoiceRemedy` folder, which is removed when empty: `start_menu_folder`).

**Android release signing.** The APK must be signed with the key the shipped APKs use, or
Android refuses the update and the only way in is an uninstall, which erases the history.
The workflow signs with that key from the repository secrets. Releases package the APK without it (remove
the `keystore` and `key_alias` lines from `remedy.toml` for that build), upload it to the draft release as
`VoiceRemedy_<version>_universal-unsigned.apk`, and run the **Sign Android APK** workflow
(`../.github/workflows/release.yml`) with the tag. It signs the APK with the release key,
checks the certificate SHA-256 against `EXPECTED_APK_CERT_SHA256` and replaces the asset with
`VoiceRemedy_<version>_universal.apk`. Then sign that final APK with the update key
(`minisign -S -H -t "version:<version>"`) before writing `latest.json`. A debug-signed APK is never shipped.

From RemedyUI 3 the updater refuses a download whose signature is not for the version on
offer, and one older than the app. `cargo remedy package` writes `version:<version>` into the
signed comment. A file signed by hand needs the same: `minisign -S -H -t "version:<version>"`.
`pack/latest_json.py` refuses a signature without it.

The version code comes from the Cargo version (`major*10000 + minor*100 + patch`; 1.0.0 is
10000, above the shipped 12). Android 8.0 (API 26) is now the minimum; the shipped app
allowed 7.0, and 0.7.0 installs (older key) still cannot update in place.

## Updates

The app updates itself (`src/update.rs`, RemedyUI's `update` feature), as the other Remedy
apps do. 20 seconds after start, then every 4 hours (15 minutes after a failed check,
doubling up to 4 hours), it reads
`https://github.com/AhmiDarrow/VoiceRemedy/releases/latest/download/latest.json`. A newer
release is only offered: the banner and About show it with an Update button, and nothing is
downloaded or installed until it is pressed. That one press downloads the release, checks it
against the update key and installs it: Windows runs Setup silently (no wizard) and Setup
reopens the new app (`[windows] relaunch_after_update`); Android hands the APK to the system
installer, which asks the person (Android always does). Pressed while a lesson, the
microphone, a melody preview, a panel's sound or a song import is under way, it says so and
installs as soon as that ends; Cancel drops it. A failed update says why, opens the download
page, and About offers Try again. About also has "Check for updates". `VOICEREMEDY_UPDATE_FEED`
(an Android launch extra of the same name) points at another feed for tests;
`VOICEREMEDY_NO_UPDATE=1` stops the automatic checks; `--install-update` checks at once and
presses Update itself (the release tests).

**The key.** `pack/update.pub` is the update key's public half; `build.rs` builds it into
the program. A build without that file offers no updates and About says so. The secret half
is `../../Keys/VoiceRemedy/voiceremedy-update.key` (no password). It never goes into this
repository, onto a build machine or into tests: the tests and `pack/e2e_update.py` use throwaway
keys they make themselves.

## Release

The packages are built without any key, then signed on the machine that holds the keys.

1. Raise `version` in `Cargo.toml`; add `../releases/RELEASE-NOTES-<version>.md` and
   `../releases/INSTALL-<version>.md`.
2. Build, with no `REMEDY_UPDATE_KEY` set and the `keystore` and `key_alias` lines left out of
   `remedy.toml` for the Android build:
   - Windows: `cargo remedy package` (setup and portable zip).
   - Android: `cargo remedy package --target android` (an APK not signed with the release key).
   - Linux: `cargo remedy package --target linux` on Linux (the program and its tar.gz).
3. Create the **draft** release `v<version>` and upload the APK to it as
   `VoiceRemedy_<version>_universal-unsigned.apk`. Run the **Sign Android APK** workflow with the
   tag; it replaces that file with `VoiceRemedy_<version>_universal.apk`, signed with the
   release key. Download that file.
4. Put the five packages in `target/remedy/dist` and sign the three that installed apps
   download (the setup, the APK, the Linux program) with the update key:
   `minisign -S -H -s ../../Keys/VoiceRemedy/voiceremedy-update.key -t "version:<version>" -m <file>`.
   The signed comment must name the version, or the app refuses the update.
5. `python pack/latest_json.py "one line saying what is new"` checks every signature against
   `pack/update.pub`, checks that the APK carries the release certificate (it needs
   `apksigner` from the Android build tools, under `ANDROID_HOME`) and writes `target/release-upload` with `latest.json` and
   `SHA256SUMS-<version>.txt`.
6. Upload everything in `target/release-upload` to the draft (`gh release upload v<version> target/release-upload/* --clobber`: the signed APK is already there), then publish it. It includes
   `INSTALL.md`, which is `../releases/INSTALL-<version>.md` under the name the release notes
   use. Installed apps find the release through `latest.json`.

`pack/e2e_update.py` (optional) installs a throwaway copy and updates it from a local server
as one press of Update would; it uses its own keys and leaves an installed VoiceRemedy alone.

## Lessons, words and the coach's voice

The lessons, songs and the coach's lines live in the earlier app's TypeScript (`../src/course.ts`,
`../src/songbook.ts`, `../src/lessons.ts`) and its catalogs (`../src/i18n/*.json`); words added
since are in `data/teach-i18n.json`.

- After changing lessons or the coach's lines: `npx vite-node remedyui/tools/export-data.ts`
  (from the repository root) rewrites `data/content.json`.
- After changing a coach line: `scripts/generate-neural-coach.py` renders its clip into
  `../public/coach` with the bundled offline voice (setup is in the script's header). Lines
  that did not change keep their clips.
- `node scripts/check-i18n.mjs` checks that every language has every line of the shipped
  catalogs (`../src/i18n`); `data/teach-i18n.json` holds one object per language with the same keys.
- The README pictures are taken by the `readme_pictures` test: run the tests with `APP_SHOTS`
  set to a folder and copy `readme-home.png`, `readme-singing.png`, `readme-feedback.png` and `readme-progress.png`
  to `../docs/screens` as `home.png`, `singing.png`, `feedback.png` and `progress.png`.

## What carries over

On the first launch, while the app has no data files of its own, it imports practice
history, preferences and imported songs from the shipped app's WebView storage
(`src/legacy.rs`):

- Windows: `%LOCALAPPDATA%\com.ahmidarrow.voiceremedy\EBWebView\Default\Local Storage\leveldb`
- Android: the package's `app_webview` folder (an in-place update keeps it)

Rows are checked like the app's own files, and bad ones are left out. The old data is only
read. The import is tried on that first launch only. To retry, delete `preferences.json`,
`sessions.json` and `songs.json` from the new data folder (`%APPDATA%\VoiceRemedy` on
Windows); this also drops anything saved since. Rounds sung in 1.0.0 are not dated (later ones are);
carried-over ones keep their dates in the file.

Test data: `tests/fixtures/make-fixture.js` describes how `tests/fixtures/leveldb` was made.

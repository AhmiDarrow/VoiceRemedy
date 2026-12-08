# VoiceRemedy on RemedyUI

Cargo fetches the pinned RemedyUI revision (v3.0.1). Use the cargo-remedy packager from the same RemedyUI version for release builds.

## Build and test

```sh
cargo test --release
cargo clippy --release --all-targets -- -D warnings
cargo run --release
```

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
That key lives only in the repository secrets. Releases package the APK without it (remove
the `keystore` line from `remedy.toml` for that build), upload it to the draft release as
`VoiceRemedy_<version>_universal-unsigned.apk`, and run the **Sign Android APK** workflow
(`../.github/workflows/release.yml`) with the tag. It signs the APK with the release key,
checks the certificate SHA-256 against `EXPECTED_APK_CERT_SHA256` and replaces the asset with
`VoiceRemedy_<version>_universal.apk`. Then sign that final APK with the update key
(`minisign -S`) before writing `latest.json`. A debug-signed APK is never shipped.

From RemedyUI 3 the updater refuses a download whose signature is not for the version on
offer, and one older than the app. `cargo remedy package` writes `version:<version>` into the
signed comment. A file signed by hand with `minisign -S` passes because minisign's default
signed comment carries the file name, which names the version: keep the version in the name.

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

On the machine that holds the keys, in this folder:

1. Raise `version` in `Cargo.toml`.
2. Set `REMEDY_UPDATE_KEY=../../Keys/VoiceRemedy/voiceremedy-update.key` and
   `REMEDY_ANDROID_KEYSTORE_PASSWORD`; have `minisign` on `PATH`.
3. `python pack/release.py`: it stops at once if `pack/update.pub` or either key is missing,
   runs the tests, packages Windows and Android (each file gets a `.sig`), checks every
   signature against `pack/update.pub`, and writes `target/release-upload` with
   `latest.json` (`pack/latest_json.py`).
4. Optional, before publishing: `python pack/e2e_update.py` installs a throwaway test copy,
   checks that it only offers an update it finds, then updates it from a local server as one
   press of Update would (`--install-update`), checks a tampered download is
   refused, and removes the copy (needs `CARGO_REMEDY` and `minisign`; it never uses the
   release key and leaves an installed VoiceRemedy alone).
5. Create the `v<version>` GitHub release and upload everything in `target/release-upload`,
   `latest.json` included (installed apps find the release through it).

## Lessons, words and the coach's voice

The lessons, songs and the coach's lines live in the earlier app's TypeScript (`../src/course.ts`,
`../src/songbook.ts`, `../src/lessons.ts`) and its catalogs (`../src/i18n/*.json`); words added
since are in `data/teach-i18n.json`.

- After changing lessons or the coach's lines: `npx vite-node remedyui/tools/export-data.ts`
  (from the repository root) rewrites `data/content.json`.
- After changing a coach line: `scripts/generate-neural-coach.py` renders its clip into
  `../public/coach` with the bundled offline voice (setup is in the script's header). Lines
  that did not change keep their clips. A line cannot hold an apostrophe.
- `node scripts/check-i18n.mjs` checks that every language has every line.
- The README pictures are taken by the `readme_pictures` test: run the tests with `APP_SHOTS`
  set to a folder and copy `readme-*.png` to `../docs/screens`.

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

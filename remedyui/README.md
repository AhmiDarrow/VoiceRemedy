# VoiceRemedy on RemedyUI

Expects the RemedyUI checkout at `../../Projects/RemedyUI` (relative to this folder).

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
uninstall entry and `HKCU\Software\Ahmi Darrow\VoiceRemedy`. Known gap: the shipped app's
Start menu shortcut sits in a `VoiceRemedy` folder, which `[windows.replaces]` does not
remove, so it is left behind, broken, until the packager handles it or it is deleted by hand.

**Android release signing.** The APK must be signed with the key the shipped APKs use, or
Android refuses the update and the only way in is an uninstall, which erases the history.
`remedy.toml` names the keystore; give its password in `REMEDY_ANDROID_KEYSTORE_PASSWORD`.
Before releasing, check two things the packager cannot: `[android] key_alias` matches the
keystore, and the key password equals the store password (the packager passes only one).
`apksigner verify --print-certs` must show the SHA-256 in
`../.github/workflows/release.yml` (`EXPECTED_APK_CERT_SHA256`). Without the keystore,
remove the `keystore` line locally to get a debug-signed test APK; never ship that one.

The version code comes from the Cargo version (`major*10000 + minor*100 + patch`; 1.0.0 is
10000, above the shipped 12). Android 8.0 (API 26) is now the minimum; the shipped app
allowed 7.0, and 0.7.0 installs (older key) still cannot update in place.

## What carries over

On the first launch, while the app has no data files of its own, it imports practice
history, preferences and imported songs from the shipped app's WebView storage
(`src/legacy.rs`):

- Windows: `%LOCALAPPDATA%\com.ahmidarrow.voiceremedy\EBWebView\Default\Local Storage\leveldb`
- Android: the package's `app_webview` folder (an in-place update keeps it)

Rows are checked like the app's own files, and bad ones are left out. The old data is only
read. The import is tried on that first launch only. To retry, delete `preferences.json`,
`sessions.json` and `songs.json` from the new data folder (`%APPDATA%\VoiceRemedy` on
Windows); this also drops anything saved since. Rounds sung in this version are not dated;
carried-over ones keep their dates in the file.

Test data: `tests/fixtures/make-fixture.js` describes how `tests/fixtures/leveldb` was made.

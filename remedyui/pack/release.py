"""Builds a release: the Windows installer and portable zip, and the Android APK, each signed
with the update key, then target/release-upload with latest.json.

  python pack/release.py            (from remedyui/)

Needs: pack/update.pub; REMEDY_UPDATE_KEY naming the update secret key file (see README.md);
REMEDY_ANDROID_KEYSTORE_PASSWORD for the APK; minisign on PATH; `cargo remedy`.
It stops at the first thing missing rather than making a release that cannot update.
"""
import os, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent


def need(ok, why):
    if not ok:
        sys.exit(f"STOP: {why}")


def main():
    public = ROOT / "pack" / "update.pub"
    need(public.exists(), "pack/update.pub is missing: a release without it could never update itself.")
    key = os.environ.get("REMEDY_UPDATE_KEY", "")
    need(key and pathlib.Path(key).is_file(), "REMEDY_UPDATE_KEY must name the update secret key file.")
    need(os.environ.get("REMEDY_ANDROID_KEYSTORE_PASSWORD"), "REMEDY_ANDROID_KEYSTORE_PASSWORD is not set.")
    subprocess.run(["cargo", "test", "--release"], cwd=ROOT, check=True)
    subprocess.run(["cargo", "remedy", "package"], cwd=ROOT, check=True)
    subprocess.run(["cargo", "remedy", "package", "--target", "android"], cwd=ROOT, check=True)
    # Checks every .sig against pack/update.pub and writes latest.json.
    subprocess.run([sys.executable, str(ROOT / "pack" / "latest_json.py")], cwd=ROOT, check=True)


if __name__ == "__main__":
    main()

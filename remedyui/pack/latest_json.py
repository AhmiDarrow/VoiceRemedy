"""Gathers the signed packages into target/release-upload and writes latest.json for them:
the list the app's updater reads (each platform's url, signature, sha256 and size).

  python pack/latest_json.py        (from remedyui/; after pack/release.py built both packages)

Every package must have its .sig (made by `cargo remedy package` with REMEDY_UPDATE_KEY), and
each signature must check against pack/update.pub; otherwise this stops.
"""
import base64, datetime, hashlib, json, pathlib, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DIST = ROOT / "target" / "remedy" / "dist"
OUT = ROOT / "target" / "release-upload"
REPO = "https://github.com/AhmiDarrow/VoiceRemedy"
PUBLIC = ROOT / "pack" / "update.pub"


def version():
    return (ROOT / "Cargo.toml").read_text(encoding="utf-8").split('version = "', 1)[1].split('"', 1)[0]


def check_signature(f):
    """Stops unless `f` has a .sig that pack/update.pub accepts (needs minisign)."""
    sig = pathlib.Path(f"{f}.sig")
    if not sig.exists():
        sys.exit(f"STOP: {sig.name} is missing. Package with REMEDY_UPDATE_KEY set (see README.md).")
    done = subprocess.run(["minisign", "-V", "-p", str(PUBLIC), "-m", str(f), "-x", str(sig)],
                          capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"STOP: {sig.name} does not match pack/update.pub:\n{done.stdout}{done.stderr}")


def main():
    v = version()
    setup = DIST / f"VoiceRemedy_{v}_x64-setup.exe"
    apk = DIST / f"VoiceRemedy_{v}_universal.apk"
    portable = DIST / f"VoiceRemedy_{v}_x64-portable.zip"
    for f in (setup, apk, portable):
        if not f.exists():
            sys.exit(f"STOP: {f.name} is missing from {DIST}")
    for f in (setup, apk):
        check_signature(f)
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.iterdir():
        old.unlink()
    for f in (setup, portable, apk):
        shutil.copy(f, OUT / f.name)
        if pathlib.Path(f"{f}.sig").exists():
            shutil.copy(f"{f}.sig", OUT / f"{f.name}.sig")

    def entry(f):
        data = f.read_bytes()
        return {"url": f"{REPO}/releases/download/v{v}/{f.name}",
                "signature": base64.b64encode(pathlib.Path(f"{f}.sig").read_bytes()).decode(),
                "sha256": hashlib.sha256(data).hexdigest(), "size": len(data)}

    android = entry(apk)
    page = f"{REPO}/releases/tag/v{v}"
    feed = {
        "version": v, "tag_name": f"v{v}", "name": f"VoiceRemedy v{v}",
        "notes": f"VoiceRemedy {v}.",
        "url": page, "html_url": page,
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64": entry(setup), "android-aarch64": android, "android-armv7": android},
    }
    (OUT / "latest.json").write_text(json.dumps(feed, indent=2) + "\n", encoding="utf-8")
    print("ok  ", *sorted(f.name for f in OUT.iterdir()), sep="\n  ")


if __name__ == "__main__":
    main()

"""Gathers the signed packages into target/release-upload and writes what goes beside them:
latest.json, the list the app's updater reads (each platform's url, signature, sha256 and
size), and SHA256SUMS-<version>.txt.

  python pack/latest_json.py ["one line saying what is new"]     (from remedyui/)

Expects in target/remedy/dist, for the Cargo version: the Windows setup and portable zip, the
Android APK signed with the release key, the Linux program and its tar.gz. The setup, the APK
and the Linux program are what installed apps download, so each must have a .sig that checks
against pack/update.pub and names the version (RemedyUI 3 refuses any other); otherwise this
stops.
"""
import base64, datetime, hashlib, json, os, pathlib, re, shutil, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DIST = ROOT / "target" / "remedy" / "dist"
OUT = ROOT / "target" / "release-upload"
REPO = "https://github.com/AhmiDarrow/VoiceRemedy"
PUBLIC = ROOT / "pack" / "update.pub"


def version():
    return (ROOT / "Cargo.toml").read_text(encoding="utf-8").split('version = "', 1)[1].split('"', 1)[0]


def check_signature(f, v):
    """Stops unless `f` has a .sig that pack/update.pub accepts and that is for version `v`."""
    sig = pathlib.Path(f"{f}.sig")
    if not sig.exists():
        sys.exit(f"STOP: {sig.name} is missing. Sign it with the update key (see README.md).")
    done = subprocess.run(["minisign", "-V", "-p", str(PUBLIC), "-m", str(f), "-x", str(sig)],
                          capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"STOP: {sig.name} does not match pack/update.pub:\n{done.stdout}{done.stderr}")
    lines = sig.read_text(encoding="utf-8").splitlines()
    # "RU…" is a prehashed signature; the app refuses the legacy kind ("RW…").
    if len(lines) < 2 or not lines[1].startswith("RU"):
        sys.exit(f"STOP: {sig.name} is a legacy signature the app refuses; sign with minisign -S -H.")
    comment = next((line for line in lines if line.startswith("trusted comment:")), "")
    fields = comment.split(":", 1)[-1].replace("\t", " ").split()
    if f"version:{v}" not in fields:
        sys.exit(f"STOP: {sig.name} is not signed for {v} (its signed comment is {comment!r}); the app would refuse it.")


def check_certificate(apk):
    """Stops unless the APK is signed with the release certificate the signing workflow checks
    for. `cargo remedy package` without the keystore writes a debug-signed APK under the very
    same name, and Android would refuse that one over an installed VoiceRemedy."""
    workflow = (ROOT.parent / ".github" / "workflows" / "release.yml").read_text(encoding="utf-8")
    wanted = re.search(r"EXPECTED_APK_CERT_SHA256:\s*\"?([0-9a-fA-F]{64})", workflow)
    if not wanted:
        sys.exit("STOP: the expected certificate is not in .github/workflows/release.yml.")
    tools = sorted(pathlib.Path(os.environ.get("ANDROID_HOME", "")).glob("build-tools/*/apksigner*"))
    if not tools:
        sys.exit("STOP: apksigner was not found under ANDROID_HOME/build-tools; the APK's certificate cannot be checked.")
    done = subprocess.run([str(tools[-1]), "verify", "--print-certs", str(apk)], capture_output=True, text=True, shell=os.name == "nt")
    found = re.findall(r"certificate SHA-256 digest:\s*([0-9a-fA-F]{64})", done.stdout)
    if done.returncode != 0 or [f.lower() for f in found] != [wanted.group(1).lower()]:
        sys.exit(f"STOP: {apk.name} is not signed with the release certificate (found {found or done.stderr.strip()}). "
                 "Use the APK the Sign Android APK workflow put on the draft release.")


def main():
    v = version()
    notes = sys.argv[1] if len(sys.argv) > 1 else f"VoiceRemedy {v}."
    setup = DIST / f"VoiceRemedy_{v}_x64-setup.exe"
    portable = DIST / f"VoiceRemedy_{v}_x64-portable.zip"
    apk = DIST / f"VoiceRemedy_{v}_universal.apk"
    linux = DIST / f"VoiceRemedy_{v}_linux-x86_64"
    archive = DIST / f"VoiceRemedy-{v}-linux-x86_64.tar.gz"
    packages = (setup, portable, apk, linux, archive)
    for f in packages:
        if not f.exists():
            sys.exit(f"STOP: {f.name} is missing from {DIST}")
    for f in (setup, apk, linux):
        check_signature(f, v)
    check_certificate(apk)
    guide = ROOT.parent / "releases" / f"INSTALL-{v}.md"
    if not guide.exists():
        sys.exit(f"STOP: {guide.name} is missing from releases/.")
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.iterdir():
        old.unlink()
    for f in packages:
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
        "version": v, "tag_name": f"v{v}", "name": f"VoiceRemedy {v}",
        "notes": notes,
        "url": page, "html_url": page,
        "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64": entry(setup), "android-aarch64": android, "android-armv7": android,
                      "linux-x86_64": entry(linux)},
    }
    (OUT / "latest.json").write_text(json.dumps(feed, indent=2) + "\n", encoding="utf-8")
    sums = "".join(f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in sorted(packages, key=lambda f: f.name))
    (OUT / f"SHA256SUMS-{v}.txt").write_text(sums, encoding="utf-8", newline="\n")
    # Under the name the release notes use.
    shutil.copy(guide, OUT / "INSTALL.md")
    print("ok  ", *sorted(f.name for f in OUT.iterdir()), sep="\n  ")


if __name__ == "__main__":
    main()

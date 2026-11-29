"""A real self-update on this PC, with a test copy that cannot touch an installed VoiceRemedy:
its own name and folder. It makes a throwaway update key (never the release key), builds the
current version and a newer one trusting only that key, installs the first, and checks that
on its own it only offers the newer one from a local server: nothing installs without a press
of Update. Then it updates as that press would (`--install-update`: check now, press Update),
and checks Setup ran with no wizard and reopened the new version. It also checks that a
download which is not signed with the key is refused. pack/update.pub is put back afterwards.
The test copy builds into target/e2e (never target/remedy/dist, where a release is) and runs
with its own APPDATA, LOCALAPPDATA and TEMP there, since the program keeps the real app's data
folder name; the real install, data and legacy data are compared before and after.

  python pack/e2e_update.py        (from remedyui/; needs CARGO_REMEDY and minisign)
"""
import base64, functools, hashlib, http.server, json, os, pathlib, shutil, subprocess, threading, time

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORK = ROOT / "target" / "e2e"
NAME = "VoiceRemedy Test"
INSTALL = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs" / NAME
LOCAL, ROAMING = pathlib.Path(os.environ["LOCALAPPDATA"]), pathlib.Path(os.environ["APPDATA"])
# The installed app (new and shipped builds), its data, and the shipped app's data it imports.
REAL = [LOCAL / "Programs" / "VoiceRemedy", LOCAL / "VoiceRemedy", ROAMING / "VoiceRemedy",
        LOCAL / "com.ahmidarrow.voiceremedy"]
HOME = WORK / "home"
# Its own target folder; VOICEREMEDY_E2E_TARGET moves it to a shorter path when a deep
# checkout runs past the Windows path limit while linking.
TARGET = pathlib.Path(os.environ.get("VOICEREMEDY_E2E_TARGET") or WORK / "target")
PORT = 18766
SILENT = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-", "/CURRENTUSER"]
PACKAGER = os.environ["CARGO_REMEDY"]
PROGRAM = "VoiceRemedy.exe"


def snapshot(folders):
    return {str(f): (f.stat().st_size, f.stat().st_mtime_ns, hashlib.sha256(f.read_bytes()).hexdigest())
            for folder in folders if folder.exists() for f in folder.rglob("*") if f.is_file()}


def sandbox(**more):
    """The environment for everything the test copy runs: its own data, cache and temp folders."""
    env = dict(os.environ, APPDATA=str(HOME / "Roaming"), LOCALAPPDATA=str(HOME / "Local"),
               TEMP=str(HOME / "Temp"), TMP=str(HOME / "Temp"), **more)
    for k in ("APPDATA", "LOCALAPPDATA", "TEMP"):
        pathlib.Path(env[k]).mkdir(parents=True, exist_ok=True)
    return env


def throwaway_key():
    """A key pair for this run only, in target/e2e."""
    secret, public = WORK / "test.key", WORK / "test.pub"
    subprocess.run(["minisign", "-G", "-W", "-s", str(secret), "-p", str(public)], check=True)
    return secret, public


def build(version, secret, public):
    """Packages the test identity at `version`, trusting `public`; then puts the sources back."""
    files = [ROOT / "Cargo.toml", ROOT / "Cargo.lock", ROOT / "remedy.toml", ROOT / "pack" / "update.pub"]
    saved = {f: f.read_bytes() for f in files if f.exists()}
    try:
        manifest = files[0]
        text = manifest.read_text(encoding="utf-8")
        current = text.split('version = "', 1)[1].split('"', 1)[0]
        manifest.write_text(text.replace(f'version = "{current}"', f'version = "{version}"', 1), encoding="utf-8")
        config = files[2].read_text(encoding="utf-8")
        # Its own name, and nothing of the shipped app's install to take over.
        config = config.replace('name = "VoiceRemedy"', f'name = "{NAME}"')
        config = config.replace('id = "com.ahmidarrow.voiceremedy"', 'id = "com.ahmidarrow.voiceremedy.e2etest"').replace('uninstall_key = "VoiceRemedy"', f'uninstall_key = "{NAME}-none"')
        files[2].write_text(config, encoding="utf-8")
        shutil.copy(public, files[3])
        env = dict(os.environ, REMEDY_UPDATE_KEY=str(secret), CARGO_TARGET_DIR=str(TARGET))
        env.pop("REMEDY_UPDATE_KEY_PASSWORD", None)
        subprocess.run([PACKAGER, "remedy", "package"], cwd=ROOT, check=True, env=env)
    finally:
        for f, data in saved.items():
            f.write_bytes(data)
    out = WORK / version
    out.mkdir(parents=True, exist_ok=True)
    for suffix in ("setup.exe", "setup.exe.sig"):
        name = f"{NAME.replace(' ', '')}_{version}_x64-{suffix}"
        found = next((TARGET / "remedy" / "dist").glob(f"*_{version}_x64-{suffix}"))
        shutil.copy(found, out / name)
    return out / f"{NAME.replace(' ', '')}_{version}_x64-setup.exe"


def running():
    script = (f"Get-Process -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{INSTALL / PROGRAM}' }}"
              " | ForEach-Object { $_.Id }")
    out = subprocess.run(["pwsh", "-NoProfile", "-Command", script], capture_output=True, text=True).stdout
    return [int(line) for line in out.split() if line.strip()]


def stop_test_copy():
    for pid in running():
        subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)


def version_of(exe):
    script = f"(Get-Item -LiteralPath '{exe}').VersionInfo.ProductVersion"
    return subprocess.run(["pwsh", "-NoProfile", "-Command", script], capture_output=True, text=True).stdout.strip()


def last_input():
    """When Windows last saw keyboard or mouse input (GetLastInputInfo ticks)."""
    import ctypes
    info = (ctypes.c_uint * 2)(8, 0)
    ctypes.windll.user32.GetLastInputInfo(info)
    return info[1]


def wait(what, check, seconds=120):
    end = time.time() + seconds
    while time.time() < end:
        got = check()
        if got:
            return got
        time.sleep(1)
    raise AssertionError(f"never happened: {what}")


def feed(setup):
    signature = pathlib.Path(f"{setup}.sig").read_bytes()
    entry = {"url": f"http://127.0.0.1:{PORT}/{setup.name}", "signature": base64.b64encode(signature).decode(),
             "sha256": hashlib.sha256(setup.read_bytes()).hexdigest(), "size": setup.stat().st_size}
    version = setup.name.split("_")[1]
    (setup.parent / "latest.json").write_text(json.dumps({"version": version, "platforms": {"windows-x86_64": entry}}))


def start(folder, *args):
    env = sandbox(VOICEREMEDY_UPDATE_FEED=f"http://127.0.0.1:{PORT}/latest.json")
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(folder))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.Popen([str(INSTALL / PROGRAM), *args], env=env)
    return server


def main():
    assert not INSTALL.exists(), f"{INSTALL} already exists: remove the old test copy first"
    real_before = snapshot(REAL)
    # Keeps target/e2e/target: a second run then builds faster.
    for old in WORK.glob("*"):
        if old.name != "target":
            shutil.rmtree(old) if old.is_dir() else old.unlink()
    WORK.mkdir(parents=True, exist_ok=True)
    secret, public = throwaway_key()
    old = build("1.0.0", secret, public)
    new = build("1.0.1", secret, public)
    server = None
    try:
        # Setup opens the app when it is done: in the sandbox too.
        subprocess.run([str(old), *SILENT], check=True, timeout=180, env=sandbox())
        wait("the first install", lambda: (INSTALL / PROGRAM).exists())
        time.sleep(3)
        stop_test_copy()
        print("ok   installed 1.0.0 silently")

        # A download that does not match its signature is refused, and nothing changes.
        bad = WORK / "bad"
        bad.mkdir()
        (bad / new.name).write_bytes(new.read_bytes() + b"changed")
        shutil.copy(f"{new}.sig", bad / f"{new.name}.sig")
        feed(bad / new.name)
        server = start(bad, "--install-update")
        time.sleep(30)
        assert version_of(INSTALL / PROGRAM) == "1.0.0", "a tampered download was installed"
        assert running(), "the app should still be running after refusing the download"
        server.shutdown()
        server.server_close()
        server = None
        stop_test_copy()
        print("ok   a tampered download is refused")

        # No press: the first check (20 s after start) finds 1.0.1 and only offers it.
        feed(new)
        typed = last_input()
        server = start(new.parent)
        wait("the app starts", running, 30)
        time.sleep(45)
        # The new window takes the foreground: keys typed meanwhile can press Update.
        assert version_of(INSTALL / PROGRAM) == "1.0.0", ("an update installed without a press" +
            (" (but there was keyboard or mouse input: run again untouched)" if last_input() != typed else ""))
        assert running(), "the app should still be running, offering the update"
        stop_test_copy()
        print("ok   an update found is only offered: nothing installs without a press")

        # One press: download, verify, silent Setup, and the new version reopens.
        server.shutdown()
        server.server_close()
        server = start(new.parent, "--install-update")
        first = wait("the app starts", running, 30)[0]
        wait("1.0.1 installs", lambda: version_of(INSTALL / PROGRAM) == "1.0.1", 180)
        wait("the new version reopens", lambda: [p for p in running() if p != first], 90)
        print("ok   one press updated 1.0.0 to 1.0.1 silently, and the new version reopened")
    finally:
        if server:
            server.shutdown()
            server.server_close()
        stop_test_copy()
        uninstaller = INSTALL / "unins000.exe"
        if uninstaller.exists():
            subprocess.run([str(uninstaller), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], timeout=180)
            time.sleep(5)
        assert snapshot(REAL) == real_before, "the installed VoiceRemedy changed"
        print("ok   the installed VoiceRemedy is untouched")


if __name__ == "__main__":
    main()

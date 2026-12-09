#!/usr/bin/env python3
import os
import plistlib
import signal
import subprocess
import tempfile
import time
from pathlib import Path

APP_NAME = "Notch.app"
LEGACY_NAME = "Roost Rust.app"
BUNDLE_ID = "dev.nguyenhuy158.roost-rust"
APPLICATIONS = Path.home() / "Applications"
BINARY = Path("Contents/MacOS/roost-notch")
PLIST = Path("Contents/Info.plist")
START_TIMEOUT = 8.0
CHECK_INTERVAL = 0.2


def running(app):
    rows = subprocess.check_output(["ps", "-axo", "pid=,comm="], text=True)
    expected = str(app / BINARY)
    processes = (row.strip().split(maxsplit=1) for row in rows.splitlines())
    return [int(fields[0]) for fields in processes if len(fields) == 2 and fields[1] == expected]


def wait_running(app, expected):
    deadline = time.monotonic() + START_TIMEOUT
    while time.monotonic() < deadline:
        if bool(running(app)) == expected:
            return
        time.sleep(CHECK_INTERVAL)
    raise RuntimeError(f"Unexpected process state for {app}")


def install():
    APPLICATIONS.mkdir(exist_ok=True)
    app = APPLICATIONS / APP_NAME
    legacy = APPLICATIONS / LEGACY_NAME
    existing = [path for path in (app, legacy) if path.exists() or path.is_symlink()]
    for path in existing:
        if path.is_symlink():
            raise RuntimeError(f"Application path is a symbolic link: {path}")
        with (path / PLIST).open("rb") as handle:
            if plistlib.load(handle).get("CFBundleIdentifier") != BUNDLE_ID:
                raise RuntimeError(f"Another application occupies {path}")
    with tempfile.TemporaryDirectory(dir=APPLICATIONS) as stage:
        staged = Path(stage) / APP_NAME
        subprocess.run([Path(__file__).resolve().with_name("bundle.sh"), staged], check=True)
        active = {path: running(path) for path in existing}
        backups = {}
        installed = False
        try:
            for path, pids in active.items():
                for pid in pids:
                    os.kill(pid, signal.SIGTERM)
                wait_running(path, False)
            for path in existing:
                backup = Path(stage) / ("previous-" + path.name)
                path.rename(backup)
                backups[path] = backup
            staged.rename(app)
            installed = True
            subprocess.run(["open", app], check=True)
            wait_running(app, True)
        except BaseException:
            if installed:
                for pid in running(app):
                    os.kill(pid, signal.SIGTERM)
                app.rename(staged)
            for path, backup in backups.items():
                backup.rename(path)
            for path, pids in active.items():
                if pids and not running(path):
                    subprocess.run(["open", path], check=True)
            raise
    print(app)


if __name__ == "__main__":
    install()

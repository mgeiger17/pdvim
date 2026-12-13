#!/usr/bin/env python3
"""Exercise real Launch Services document events with an isolated app and state."""

import argparse
import os
from pathlib import Path
import plistlib
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import unicodedata
import uuid


def run(*args):
    return subprocess.run(
        args, check=True, capture_output=True, text=True, timeout=30
    ).stdout


def wait_for(predicate, description):
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        if predicate():
            print(f"PASS: {description}", flush=True)
            return
        time.sleep(0.1)
    raise RuntimeError(f"Timed out: {description}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pdf", type=Path, help="A small valid PDF fixture")
    parser.add_argument("--app", type=Path, default=Path("dist/pdvim.app"))
    args = parser.parse_args()
    if sys.platform != "darwin":
        parser.error("This test requires macOS and an active graphical session")
    if not args.pdf.is_file() or not args.app.is_dir():
        parser.error("Build the app and provide an existing PDF fixture")

    lsregister = (
        "/System/Library/Frameworks/CoreServices.framework/Frameworks/"
        "LaunchServices.framework/Support/lsregister"
    )
    with tempfile.TemporaryDirectory(prefix="pdvim-finder-") as temporary:
        root = Path(temporary).resolve()
        app = root / "pdvim-test.app"
        shutil.copytree(args.app, app)
        plist = app / "Contents/Info.plist"
        with plist.open("rb") as stream:
            metadata = plistlib.load(stream)
        assert metadata["CFBundleDocumentTypes"][0]["LSItemContentTypes"] == [
            "com.adobe.pdf"
        ]
        metadata["CFBundleIdentifier"] += ".test." + uuid.uuid4().hex
        with plist.open("wb") as stream:
            plistlib.dump(metadata, stream)
        run("codesign", "--force", "--sign", "-", str(app))
        run(lsregister, "-f", str(app))
        config = root / "config.toml"
        config.write_text(f'[files]\nsearch_root = "{root}"\ninclude_paths = []\n')
        data = root / "state"
        files = [root / name for name in (
            "Cold launch.pdf", "Gr\u00fc\u00dfe #100%.PDF",
            "Batch first.pdf", "Batch second.pdf",
        )]
        for file in files:
            shutil.copyfile(args.pdf, file)
        executable = str(app / "Contents/MacOS/pdvim")

        def pids():
            result = subprocess.run(
                ["pgrep", "-f", "^" + re.escape(executable) + "([[:space:]]|$)"],
                capture_output=True, text=True, timeout=5,
            )
            if result.returncode not in (0, 1):
                raise RuntimeError(result.stderr)
            return set(map(int, result.stdout.split()))

        def opened(file):
            database = data / "state.db"
            if not database.exists():
                return False
            try:
                with sqlite3.connect(
                    f"{database.as_uri()}?mode=ro", uri=True
                ) as connection:
                    rows = connection.execute(
                        "SELECT path FROM documents WHERE visits > 0"
                    )
                    expected = unicodedata.normalize("NFC", str(file))
                    return any(
                        unicodedata.normalize("NFC", row[0]) == expected for row in rows
                    )
            except sqlite3.OperationalError:
                return False

        try:
            run(
                "open", "-n", "-a", str(app), str(files[0]), "--args",
                "--config", str(config), "--data-dir", str(data),
            )
            wait_for(lambda: opened(files[0]), "Finder cold launch opens the requested PDF")
            original = pids()
            assert len(original) == 1, f"Expected one test process, got {original}"
            run("open", "-a", str(app), str(files[1]))
            wait_for(
                lambda: opened(files[1]),
                "Finder warm open handles spaces, Unicode, # and %",
            )
            assert pids() == original, "Warm open must reuse the running process"
            run("open", "-a", str(app), *map(str, files[2:]))
            wait_for(
                lambda: all(opened(file) for file in files[2:]),
                "Every PDF in a Finder batch is loaded",
            )
            wait_for(lambda: len(pids()) == 2, "Additional PDFs use independent windows")
        finally:
            for pid in pids():
                try:
                    os.kill(pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            wait_for(lambda: not pids(), "Only isolated test processes are closed")
            run(lsregister, "-u", str(app))


if __name__ == "__main__":
    main()

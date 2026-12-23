"""Run with xvfb-run -a python3 scripts/smoke-linux.py PATH_TO_EXTRACTED_FOLDER.
Requires Xvfb, xauth, xwininfo and an isolated X display.
"""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def smoke(folder):
    with tempfile.TemporaryDirectory() as tmp:
        profile = Path(tmp) / "profile"
        env = dict(os.environ, FRAMEBIRD_HOME=str(profile), HOME=tmp)
        env.pop("WAYLAND_DISPLAY", None)
        output = subprocess.check_output([folder / "framebird-cli", "sources"],
                                         env=env, timeout=15)
        if b"safebooru" not in output.lower() or not (profile / "library.sqlite").is_file():
            raise RuntimeError("Source list or profile creation failed")
        if profile.stat().st_mode & 0o077:
            raise RuntimeError("Profile should be private")
        app = subprocess.Popen([folder / "AppRun"], env=env)
        try:
            for _ in range(100):
                if app.poll() is not None:
                    raise RuntimeError(f"Early exit {app.returncode}")
                tree = subprocess.check_output(["xwininfo", "-root", "-tree"], timeout=5)
                if b'"Framebird"' in tree:
                    time.sleep(2)
                    if app.poll() is None:
                        print("Profile, source list and X11 window startup passed")
                        return
                time.sleep(0.15)
            raise RuntimeError("Framebird window did not appear")
        finally:
            app.terminate()
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()


if __name__ == "__main__":
    smoke(Path(sys.argv[1]).resolve())

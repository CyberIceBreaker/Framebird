"""Build and package Framebird on Linux. Python 3.10+, stable Rust, GCC."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
RUNTIME_HASH = "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46"
DESKTOP = """[Desktop Entry]
Type=Application
Name=Framebird
Comment=Search imageboards and compare images
Exec=framebird
Icon=framebird
Terminal=false
Categories=Graphics;Viewer;Network;
"""
LAUNCH = """#!/bin/sh
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
# Avoid WSLg disconnecting on the first Wayland frame.
if [ -d /mnt/wslg ] && [ -n "${DISPLAY:-}" ] && [ "${WAYLAND_DISPLAY:-}" = wayland-0 ]; then
    unset WAYLAND_DISPLAY
fi
# Limit idle heap retention after scrolling. Respect existing glibc settings.
export MALLOC_ARENA_MAX="${MALLOC_ARENA_MAX:-2}"
export MALLOC_TRIM_THRESHOLD_="${MALLOC_TRIM_THRESHOLD_:-131072}"
exec "$here/framebird" "$@"
"""


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checksum(path):
    path.with_name(path.name + ".sha256").write_bytes(
        (digest(path) + "  " + path.name + "\n").encode())
    print(path.name, digest(path))


def notices(metadata):
    lines = []
    for pkg in sorted(metadata["packages"], key=lambda x: (x["name"], x["version"])):
        if not pkg["source"]:
            continue
        lines.append(" ".join(pkg[k] or "" for k in ("name", "version", "license", "repository")))
        for f in sorted(Path(pkg["manifest_path"]).parent.iterdir()):
            if f.is_file() and re.match(r"^(LICENSE|COPYING|NOTICE|COPYRIGHT)([-.].*)?$", f.name, re.I):
                lines.append(f.read_text(encoding="utf8", errors="replace"))
    return "\n".join(lines).encode()


def package(bindir, runtime=None):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET]))
    version = next(pkg["version"] for pkg in metadata["packages"] if pkg["id"] == metadata["resolve"]["root"])
    name = f"Framebird-{version}-Linux-x86_64"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    files = {n: (bindir / n).read_bytes() for n in ("framebird", "framebird-cli")}
    for binary in files.values():
        if binary[:6] != b"\x7fELF\x02\x01" or binary[18:20] != b"\x3e\0":
            raise ValueError("Expected x86-64 Linux executables")
    files.update({n: (ROOT / n).read_bytes() for n in ("LICENSE", "NOTICE")})
    files.update({"AppRun": LAUNCH.encode(), "framebird.desktop": DESKTOP.encode(),
                  "framebird.png": (ROOT / "assets/framebird.png").read_bytes(),
                  "README.md": (ROOT / "docs/linux.md").read_bytes(),
                  "THIRD-PARTY.txt": notices(metadata)})
    archive = dist / (name + ".tar.gz")
    with tarfile.open(archive, "w:gz") as tar:
        for filename, data in files.items():
            if re.search(rb"(?i)[a-z]:[\\/]Users[\\/]|/home/[\w.-]+/|github_pat_|gh[pousr]_[a-z0-9]{30,}|-----BEGIN [A-Z ]*PRIVATE KEY-----", data):
                raise ValueError(f"Check sensitive data in {filename}")
            info = tarfile.TarInfo(name + "/" + filename)
            info.mode = 0o755 if filename in ("framebird", "framebird-cli", "AppRun") else 0o644
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    checksum(archive)
    if runtime:
        if digest(runtime) != RUNTIME_HASH:
            raise ValueError("AppImage runtime digest mismatch")
        with tempfile.TemporaryDirectory() as tmp:
            app = Path(tmp) / "AppDir"
            app.mkdir()
            for filename, data in files.items():
                (app / filename).write_bytes(data)
                if filename in ("AppRun", "framebird", "framebird-cli"):
                    (app / filename).chmod(0o755)
            fs = Path(tmp) / "framebird.squashfs"
            subprocess.run(["mksquashfs", str(app), str(fs), "-all-root", "-comp", "gzip", "-noappend"], check=True)
            image = dist / (name + ".AppImage")
            image.write_bytes(runtime.read_bytes() + fs.read_bytes())
            if not os.access(image, os.X_OK):
                image.chmod(0o755)
            checksum(image)


if __name__ == "__main__":
    os.chdir(ROOT)
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin-dir", type=Path, help="Package previously tested Linux executables")
    parser.add_argument("--runtime", type=Path, help="Also build an AppImage with a verified type 2 runtime")
    args = parser.parse_args()
    if not args.bin_dir:
        os.environ.setdefault("CARGO_TARGET_DIR", str(ROOT / "target"))
        os.environ["RUSTFLAGS"] = os.environ.get("RUSTFLAGS", "") + f" --remap-path-prefix={Path.home()}=build --remap-path-prefix={ROOT}=project"
        # QuickJS embeds __FILE__ in native assertions independently of rustc.
        for flag in ("CFLAGS", "CXXFLAGS"):
            os.environ[flag] = os.environ.get(flag, "") + f" -ffile-prefix-map={Path.home()}=build -ffile-prefix-map={ROOT}=project"
        for command in ("test", "build"):
            subprocess.run(["cargo", command, "--release", "--locked", "--target", TARGET], check=True)
        args.bin_dir = Path(os.environ["CARGO_TARGET_DIR"]) / TARGET / "release"
    package(args.bin_dir, args.runtime)

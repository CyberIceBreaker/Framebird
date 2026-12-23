#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
project="$PWD"
name="Framebird-${1:-0.16.1}-Linux-x86_64"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd dist
sha256sum -c "$name.AppImage.sha256" "$name.tar.gz.sha256"
tar -xzf "$name.tar.gz" -C "$tmp"
cp "$name.AppImage" "$tmp/test.AppImage"
cd "$tmp"
chmod +x test.AppImage
./test.AppImage --appimage-extract > /dev/null
diff -qr "$name" squashfs-root
for folder in "$name" squashfs-root; do
  xvfb-run -a python3 "$project/scripts/smoke-linux.py" "$folder"
done
echo 'Both packages passed the offline checks.'
[ "${2:-}" = --online ] || exit 0
export FRAMEBIRD_HOME="$tmp/testprofile"
timeout 40 "./$name/framebird-cli" search -s Safebooru -t 'sky landscape no_humans rating:safe' --limit 3 > results
python3 -c 'import json; rows=[json.loads(line) for line in open("results")]; print(len(rows),"safe search results"); assert rows'

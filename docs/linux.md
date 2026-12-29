# Framebird 0.17.0 · Linux desktop preview

This build targets **x86-64 Linux with glibc 2.35 or newer**, such as Ubuntu 22.04 or newer and Debian 12 or newer. Use a graphical X11 or Wayland session with desktop keyboard libraries, system CA certificates and a file chooser portal. Alpine/musl and ARM are not targeted. The preview was tested on Ubuntu 24.04 under WSL 2 with X11 and nested Wayland. Native Linux desktop testing is pending. On WSLg, use the AppImage or AppRun launcher to select X11 when the default Wayland connection is unstable.

## Run the AppImage

Save the AppImage and matching checksum in one folder, open a terminal there and run as your normal user.

```sh
sha256sum -c Framebird-0.17.0-Linux-x86_64.AppImage.sha256
chmod +x Framebird-0.17.0-Linux-x86_64.AppImage
./Framebird-0.17.0-Linux-x86_64.AppImage
```

If FUSE is unavailable, try adding `--appimage-extract-and-run` or use the archive below.

## Run the portable archive

```sh
sha256sum -c Framebird-0.17.0-Linux-x86_64.tar.gz.sha256
tar -xzf Framebird-0.17.0-Linux-x86_64.tar.gz
cd Framebird-0.17.0-Linux-x86_64
./AppRun
```

The folder also includes a command-line client. For example, run
`./framebird-cli search -s Safebooru -t "landscape no_humans rating:safe" --limit 5`.

## First search

1. Select Safebooru and Konachan in the sidebar. Choose **Safe** and type `landscape no_humans sky`. Each board controls its own ratings.
2. Type a phrase such as `hunter x hunter` and press Tab to accept `hunter_x_hunter`. Space keeps the phrase editable. Click a bubble to toggle exclusion. Press Enter to search.
3. Right-click an image to preview it. Choose **Open viewer** and use the filmstrip. Use **F11** for fullscreen and **Back** or **Esc** to return. The window close button dismisses an open viewer or preview first.
4. Hover over a thumbnail to save it with the heart. Select multiple images and choose **to folder** to group them. Use **Like** to personalize For You. Favorites store bookmarks, so download files you want offline.
5. Pick a download directory in Settings and select **Download selected** to save your picks.

## Memory checks

The packaged launchers default to two glibc allocation arenas and a 128 KiB trim threshold. Existing MALLOC_ARENA_MAX and MALLOC_TRIM_THRESHOLD_ settings take precedence. The bare binary uses system defaults.

Run `cargo test --release --locked --bin framebird linux_thumbnail_churn -- --ignored --nocapture` for a synthetic 150-page thumbnail and software renderer test. The reported RSS is for the benchmark process, excluding the desktop window and network.

## Desktop integration

- Framebird keeps settings and history under `$XDG_DATA_HOME/framebird` (normally `~/.local/share/framebird`). Set `FRAMEBIRD_HOME` to use a different profile. Downloads default to the Framebird folder inside the desktop Downloads directory or your home directory.
- Saving accounts requires an unlocked Secret Service provider such as GNOME Keyring. If unavailable, anonymous browsing and environment credentials remain available. Framebird does not save keys in a plaintext fallback file.
- Interactive Yandex uses the default browser for public image URLs. The embedded Windows WebView2 browser is unavailable here. Other native providers remain in the app. Reverse searches send an image or link to the chosen provider.
- File selection uses the desktop portal. Clipboard support and always-on-top behavior depend on the compositor. If needed, try `env -u WAYLAND_DISPLAY ./framebird` with a working X11 or XWayland display.

## Build from the source checkout

Install current stable Rust, a C compiler, make, pkg-config and Python 3.10+. Use `cargo test --locked --release` and `cargo build --locked --release` for a native build. Run `./target/release/framebird` from a graphical session.

`python3 scripts/package-linux.py` runs the tests and produces a portable archive under `dist/`. To also build an AppImage, install squashfs-tools and pass `--runtime /path/to/runtime-x86_64` with the [AppImage type 2 runtime](https://github.com/AppImage/type2-runtime/releases/tag/continuous). Its checksum is pinned in the script. The continuous upstream build can change, so verify any replacement before updating the pin. Check the required glibc version when building on newer distributions.

The AppImage uses the [AppImage type 2 runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef). See LICENSE, NOTICE and THIRD-PARTY.txt in the package for Framebird and dependency credits.

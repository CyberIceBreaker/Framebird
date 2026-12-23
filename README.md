<div align="center">

<img src="assets/framebird.png" width="84" height="84" alt="Framebird">

# Framebird

[![Latest release](https://img.shields.io/github/v/release/CyberIceBreaker/Framebird?style=flat&color=087F79)](https://github.com/CyberIceBreaker/Framebird/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/CyberIceBreaker/Framebird/total?style=flat&color=087F79)](https://github.com/CyberIceBreaker/Framebird/releases)
[![Windows x64](https://img.shields.io/badge/Windows-x64-24628B)](#quick-start)
[![Rust](https://img.shields.io/badge/built_with-Rust-995331)](#build-on-windows)
[![Apache 2.0](https://img.shields.io/badge/license-Apache_2.0-087F79)](LICENSE)

**Search multiple imageboards and boorus at once.**

Choose your boards, type a tag once and browse one continuous grid. Each result shows where it came from. When boards share the same file hash, Framebird groups the copies and keeps links to the original posts.

[Windows releases](https://github.com/CyberIceBreaker/Framebird/releases) · [Quick start](#quick-start) · [Visual tour](#visual-tour) · [Sources](#sources) · [Performance](#performance) · [Full guide](README.txt)

</div>

![Framebird showing Safe results from Safebooru and Konachan together, with both boards selected](docs/browse.png)

**One search, two boorus, 24 results.** We searched Safebooru and Konachan for `landscape no_humans sky` with **Safe** selected. Each board loads independently, so you can browse the first results while other boards respond.

<details>
<summary>Artwork credits and original posts</summary>

The screenshots use the same set of Safe-rated results. Open a post for its tags and artist credits where available.

**Safebooru** · [4017092](https://safebooru.org/index.php?page=post&s=view&id=4017092) · [3955161](https://safebooru.org/index.php?page=post&s=view&id=3955161) · [3962603](https://safebooru.org/index.php?page=post&s=view&id=3962603) · [4014512](https://safebooru.org/index.php?page=post&s=view&id=4014512) · [4195899](https://safebooru.org/index.php?page=post&s=view&id=4195899) · [3992732](https://safebooru.org/index.php?page=post&s=view&id=3992732) · [4197536](https://safebooru.org/index.php?page=post&s=view&id=4197536) · [3998228](https://safebooru.org/index.php?page=post&s=view&id=3998228) · [4004478](https://safebooru.org/index.php?page=post&s=view&id=4004478) · [3992619](https://safebooru.org/index.php?page=post&s=view&id=3992619) · [3964690](https://safebooru.org/index.php?page=post&s=view&id=3964690) · [4008459](https://safebooru.org/index.php?page=post&s=view&id=4008459) · [3987458](https://safebooru.org/index.php?page=post&s=view&id=3987458) · [3955730](https://safebooru.org/index.php?page=post&s=view&id=3955730) · [4010322](https://safebooru.org/index.php?page=post&s=view&id=4010322)

**Konachan** · [379126](https://konachan.net/post/show/379126) · [390020](https://konachan.net/post/show/390020) · [372581](https://konachan.net/post/show/372581) · [372583](https://konachan.net/post/show/372583) · [372582](https://konachan.net/post/show/372582) · [393103](https://konachan.net/post/show/393103) · [399936](https://konachan.net/post/show/399936) · [396601](https://konachan.net/post/show/396601) · [372478](https://konachan.net/post/show/372478)

</details>

## Why use Framebird?

- **Search across boards.** Combine sources such as Safebooru, Konachan, Danbooru, Gelbooru and Yande.re. Start typing a tag for suggestions, exclude unwanted terms, or filter by rating, resolution, format and color. Availability and rating labels vary by site.
- **Catch up on favorite tags.** Group saved searches, hide posts you’ve marked as viewed and enable **Watch** to check for changes while the app is open. After the first check, Framebird compares up to 25 results per enabled source every 30 minutes.
- **Find the source of an image.** Press **Ctrl+Shift+B** to start from your clipboard. Pick a reverse search provider and open the matches in a separate tab.
- **Keep a collection organized.** Skip saved posts, compare copies and queue downloads into folders by artist, source or search. Framebird saves the file supplied by the source without re-encoding it.
- **Build references for your next drawing.** Collect images on a movable board or keep a reference window above your canvas. Wallpaper hunters can compare crops and check dimensions before downloading.

## Quick start

Find the Windows x64 ZIP on the [Releases page](https://github.com/CyberIceBreaker/Framebird/releases). Extract the complete archive and run **Framebird.exe**. The portable build is unsigned. Starting from the repository? [Build on Windows](#build-on-windows).

1. **Choose your boards.** Safebooru starts enabled. Check Konachan in the sidebar and choose **Safe** in the rating menu to try the two-board example above.
2. **Try a search.** Press **Ctrl+L**, type `landscape no_humans sky`, and press **Enter**. Leave the field blank for the latest posts on sources that support it.
3. **Compare images.** Hover to zoom, right-click to preview, then use **←** and **→** to move between results.
4. **Save your picks.** Click tiles to select them, choose **Download selected**, and monitor the queue in **Downloads**.

> [!TIP]
> Star a search to save it in **Favorites**. Open it there and use **Mark page viewed** followed by **Unviewed only** to catch up without reviewing the same page twice.

## Visual tour

### Find more of what you like

![For You ranking landscape results from two boards by interests including clouds, mountains and sunsets](docs/for-you.png)

**For You** ranks matches locally using your interests, favorite searches and likes. In this example, adding `clouds`, `mountain` and `sunset` brings those scenes to the front. Choose **Load picks** to search up to three suggested topics on enabled sites.

### Search by color across boards

![Blue color filter narrowing the same 24 Safe results to 10 on Safebooru and Konachan](docs/color-search.png)

**24 results → 10 blue matches.** Choose a color in **Filters** and adjust tolerance to include more shades. Framebird samples thumbnail palettes locally. The AI filter uses provider tags, so untagged AI artwork can still appear.

<table>
<tr>
<td width="50%" valign="top">

**Start from a palette**

[![Preview of a meadow with six color swatches, tags and a link to the source](docs/preview.png)](docs/preview.png)

Click a swatch to search for that color. Right-click to copy the hex code, or select a tag to start a new search.

</td>
<td width="50%" valign="top">

**Start from an image**

[![Reverse search provider picker opened from a Safe Safebooru landscape](docs/reverse.png)](docs/reverse.png)

Choose a provider before submitting the image. Matches open in another tab, keeping the original search in reach.

</td>
</tr>
</table>

### Inspect a result without leaving the search

![Framebird viewer showing a meadow with a filmstrip of results from both boards](docs/viewer.png)

Right-click a result and choose **Open viewer**. Scroll to zoom around the pointer, drag to pan and press **F11** for fullscreen. Use the filmstrip or arrow keys to move through nearby results.

### Compare two boards side by side

![A Konachan landscape and a Safebooru sunset shown side by side in Compare mode](docs/compare.png)

Right-click another filmstrip thumbnail to compare it with the current image. Here, [Konachan #379126](https://konachan.net/post/show/379126) is on the left and [Safebooru #4014512](https://safebooru.org/index.php?page=post&s=view&id=4014512) is on the right. Choose **Wipe** to drag a divider across two versions of the same artwork.

### Combine tags in 0.16.1

Type `landscape sky -rain` and press **Enter**. Space separates tags and **Tab** accepts a suggestion. Click a tag bubble to switch between including and excluding it, or click **×** to remove it. Press **Enter** to apply your changes.

In a preview, **Shift-click** a tag to add it to your current search. Right-click for exclusion options. Each board applies its own tag limits.

### From a broad search to a shortlist

The **search field** sends tags to enabled sources. The **Filters** panel narrows the returned posts locally. This makes it possible to apply the same size and format rules across sites with different search syntax.

| Goal | What to use |
| --- | --- |
| Find mountain landscapes | Enter `landscape mountains` in the search field. |
| Keep clear skies | Enter `sky -rain` in Filters to require the sky tag and exclude the rain tag. |
| Find larger JPEGs | Choose **jpg** and set **Width ≥ 1200**. |
| Compare the largest available copies | Sort by **Largest**. Posts with identical MD5 hashes share a tile when the source provides a hash. |
| Avoid repeat downloads | Enable **Hide saved** to check the desktop download history. |

Tag suggestions run locally. Press **Tab** to complete the current tag or **Esc** to dismiss suggestions. Missing tags, ratings, and dimensions can affect filtering.

## Reverse search

Start with **Find similar** on a thumbnail, **Search by image** in a preview, or **Ctrl+Shift+B** for an image on the clipboard.

| Looking for | Provider | What to expect |
| --- | --- | --- |
| Artwork on image boards | IQDB | Similarity scores and source links |
| An anime scene | trace.moe | Series, episode, and timestamp when available |
| A character or series | AnimeTrace | Text matches, experimental |
| A matching gallery | E-Hentai | Gallery links and previews when available |
| Visual matches across the web | Yandex Direct | Native results without a key, experimental |
| An interactive Yandex search | Yandex Images | Embedded WebView2 with support for verification prompts |
| Other web matches | Baidu Images | Experimental, availability varies by network |
| API-backed web results | Google Lens via SerpApi or Yandex Cloud | Requires your own credentials and uses your quota |

If Yandex Direct encounters a verification prompt, choose **Search again → Yandex Images**. Framebird does not automatically forward your image to a second provider.

## Sources

![Framebird source manager with Safebooru and Konachan selected](docs/sources.png)

Select boards in the sidebar or open **Manage** to test connections and review individual account settings.

| Source family | Examples | Good to know |
| --- | --- | --- |
| Tag-based boards | Safebooru, Danbooru, Gelbooru, Yande.re | Tag vocabularies and rating systems vary. Gelbooru can use public listings when account fields are empty. |
| Artist portfolios | ArtStation, Pixiv, DeviantArt | Try `user:artist` on ArtStation. Pixiv requires an authorized token. |
| Community feeds | Reddit, Mastodon | Try `subreddit:EarthPorn` on Reddit. Some feeds require sequential paging or account access. |
| Galleries | PixiBB, Xiuren, CosplayTele, NudeCosplay | Enable these individually and choose **All ratings**. Open a gallery before selecting files. |

The **60 catalog entries** include alternate hosts and individual instances. Some sites contain sensitive material or limit anonymous access. Open **Sources** to check availability and account requirements against your current connection.

<details>
<summary><strong>Troubleshoot a source</strong></summary>

- **Lock icon** — Check **More → Account** for the site’s requirements. Access restrictions can also cause this icon.
- **Exclamation mark** — Hover for the reason. Wait for a rate limit to expire before retrying.
- **Empty results** — Clear local filters, then test a simpler query. Empty results alone do not mean the site is offline.
- **Broken thumbnails** — Run **Test** to check the search response and an available preview separately.
- **Several sites failing** — Open **Health checks** and select **Check selected**. Use **Failed only** to review affected sites.

</details>

## Downloads and storage

Framebird streams the file supplied by the source without resizing or re-encoding it. A site may only offer a published or reduced copy. Check the preview label before downloading. Existing files are preserved and name conflicts receive a numeric suffix.

| Filename template | Organization |
| --- | --- |
| `%site%/%id%.%ext%` | Folder per source, named by post ID |
| `%artist%/%id%.%ext%` | Folder per artist when the source supplies one |
| `%search_1%/%tags:separator=_,maxlength=60%-%id%.%ext%` | Folder by search term, with a shortened tag list in each filename |

Use **Actions → Queue pages** for a batch. Settings lets you choose the folder and one to eight download workers. Pausing stops new transfers. Interrupted jobs restart from the beginning when the app reopens.

## Performance

Framebird loads sources independently, so a slow site doesn’t hold back results from faster ones. Four workers fetch thumbnails while a separate worker handles the image you open. The grid keeps a rolling window of results, and eligible tabs compress their results after 90 seconds of inactivity.

| Local release-build test | Result |
| --- | --- |
| Fetch and decode 12 thumbnails with four workers | **306 ms median** across three runs |
| Same workload with three workers | 407 ms median |
| Compress 120 synthetic post records for a sleeping tab | 82,211 bytes to 1,302 bytes |

<details>
<summary>How to reproduce these measurements</summary>

The [thumbnail test](src/media.rs) serves the same 256 × 192 PNG from a local test server with a 100 ms delay per request. The four-worker runs took 306, 307 and 306 ms. The test measures fetching and decoding. It excludes search latency and drawing the grid. Live results depend on the source, connection and image size.

The [sleeping tab test](src/workspace.rs) uses repetitive synthetic metadata and checks that the result vectors are released and the visible page is restored. The byte counts describe serialized records. Real tags and URLs vary, and total app memory includes textures, windows and other data.

```powershell
cargo test --release --locked --bin framebird thumbnail_batch_latency -- --ignored --nocapture
cargo test --release --locked --bin framebird sleeping_tab_releases -- --nocapture
```

</details>

## Privacy and memory

- **Browsing** — Each source advances independently. The grid retains a rolling window of posts. Hover previews and thumbnails share a 32 MiB texture cache. The app also uses memory for the interface, decoded images, and active requests.
- **Session restore** — Up to eight browse tabs and 120 posts per tab are saved locally. Reverse searches and clipboard images are excluded. Clear recent queries under **Search → Recent searches → Clear history**.
- **Accounts** — Windows Credential Manager stores saved site credentials. Removing a source keeps its credentials. Use **More → Account → Forget saved account** to remove them.
- **Network requests** — Enabled sources receive search queries. Reverse search sends a resized image or a public URL to the selected service. Interactive Yandex keeps local WebView2 site data.

<details>
<summary><strong>Keyboard and mouse shortcuts</strong></summary>

| Shortcut | Action | Shortcut | Action |
| --- | --- | --- | --- |
| **Ctrl+L** | Focus search | **Tab** | Complete a tag |
| **Ctrl+T** | New tab | **Ctrl+W** | Close tab |
| **Space** | Toggle preview | **← / →** | Previous or next image |
| **Ctrl+Shift+B** | Search clipboard image | **Ctrl+V** | Paste text |
| **Wheel over tabs** | Scroll the tab strip | **Middle-click a tab** | Close that tab |

</details>

## Linux desktop preview

Framebird now has a Linux x86-64 build for glibc-based systems. It shares the Windows interface and search engine. See the [Linux guide](docs/linux.md) for running the preview, building from source and checking desktop integration. The published Windows ZIP is for Windows only.

On Linux, test startup with `xvfb-run -a python3 scripts/smoke-linux.py PATH_TO_EXTRACTED_FOLDER` after extracting the portable archive. This requires Xvfb, xauth and xwininfo. It uses a temporary profile.

## Build on Windows

Use stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. From the repository root in PowerShell, run

```powershell
cargo test --release --locked
cargo build --release --locked
.\target\release\framebird.exe
```

To create the portable build, run `.\scripts\package.ps1`. The [packaging script](scripts/package.ps1) checks formatting, runs Clippy and tests, then writes `dist\Framebird-0.16.1-Windows-x64.zip`.

### Command line

```powershell
.\target\release\framebird-cli.exe search -s Safebooru -t "landscape" --limit 5
```

Search prints one JSON object per result. CLI downloads run separately from the desktop queue.

## Credits and license

See the [Apache 2.0 license](LICENSE) and [attribution](NOTICE).

<div align="center">

<img src="assets/framebird.png" width="84" height="84" alt="Framebird">

# Framebird

**Find the artwork you remember. Build a reference board. Keep the best copy.**

Framebird is a native Windows image browser for artists, wallpaper hunters and collectors. Search across image boards, trace a screenshot back to its source and save files into folders you choose.

Windows x64 &nbsp; · &nbsp; Rust + egui &nbsp; · &nbsp; 60 catalog entries &nbsp; · &nbsp; Apache 2.0

[Windows releases](https://github.com/CyberIceBreaker/Framebird/releases) · [Quick start](#quick-start) · [Performance](#performance) · [Visual tour](#visual-tour) · [Reverse search](#reverse-search) · [Sources](#sources) · [Build](#build-on-windows) · [Full guide](README.txt)

</div>

![Framebird browsing 15 landscape results from Safebooru with the Safe rating selected](docs/browse.png)

<details>
<summary>Artwork credits and original posts</summary>

Safebooru results for `landscape no_humans sky`, filtered to **Safe**. The links below follow the grid from left to right. Each post includes the available artist tags and source details.

Row 1 · [1](https://safebooru.org/index.php?page=post&s=view&id=4197536) · [2](https://safebooru.org/index.php?page=post&s=view&id=4195899) · [3](https://safebooru.org/index.php?page=post&s=view&id=4017092) · [4](https://safebooru.org/index.php?page=post&s=view&id=4014512) · [5](https://safebooru.org/index.php?page=post&s=view&id=4010322)

Row 2 · [6](https://safebooru.org/index.php?page=post&s=view&id=4008459) · [7](https://safebooru.org/index.php?page=post&s=view&id=4004478) · [8](https://safebooru.org/index.php?page=post&s=view&id=3998228) · [9](https://safebooru.org/index.php?page=post&s=view&id=3992732) · [10](https://safebooru.org/index.php?page=post&s=view&id=3992619)

Row 3 · [11](https://safebooru.org/index.php?page=post&s=view&id=3987458) · [12](https://safebooru.org/index.php?page=post&s=view&id=3964690) · [13](https://safebooru.org/index.php?page=post&s=view&id=3962603) · [14](https://safebooru.org/index.php?page=post&s=view&id=3955730) · [15](https://safebooru.org/index.php?page=post&s=view&id=3955161)

</details>

**Appearance** · Harbor is the default. Choose Obsidian or Light in **Settings → Appearance** or **View → Theme**.

## What can you do with Framebird?

| If you’re looking for… | Try this |
| --- | --- |
| **References for a painting** | Pick a color from a preview, find images with a similar palette and drag your favorites onto a board. Keep a reference window above your drawing app. |
| **A wallpaper that fits** | Set minimum dimensions, exclude unwanted tags and shuffle the page. Compare two crops with a draggable divider before saving. |
| **The source of a screenshot** | Copy it and press **Ctrl+Shift+B**. Choose a reverse search provider, compare matches and open the original post when available. |
| **New work from artists you follow** | Group searches in **Favorites** and turn on **Watch**. Framebird checks for changes while you work. |
| **An organized collection** | Group identical files by hash, skip saved posts and queue downloads into artist or source folders. Files are saved without re-encoding. |

## Explore Framebird 0.16.0

**Start with a color, a tag or an interest.** Search results shuffle within each page by default. Autocomplete learns from tags you see together and suggests spelling corrections. Click a palette swatch to match colors locally, or right-click to copy its hex code. The AI filter uses provider tags, so untagged AI artwork can still appear.

**Make discovery personal.** Add interests in **For You** or like images in the preview. Framebird ranks matches locally. Choose **Load picks** to search up to three recommended topics on enabled sources. You can review and clear likes in the same panel.

**Inspect the details.** Right-click a result and choose **Open viewer**. Scroll to zoom around the pointer, use the filmstrip to switch images, or right-click a thumbnail to compare it with the current image. Press **F11** for fullscreen. The viewer also supports slideshows, rotation, flipping, a pixel color picker and frame controls for supported GIF and WebP animations.

**Pick up where you left off.** In Favorites, **Watch** samples up to 25 results per enabled source every 30 minutes while the app is open. The first check sets a baseline. Open the favorite to review changes, or use **Unviewed only** to skip posts you’ve already marked.

## Quick start

Find the Windows x64 ZIP on the [Releases page](https://github.com/CyberIceBreaker/Framebird/releases). Extract the complete archive and run **Framebird.exe**. The portable build is unsigned. Starting from the repository? [Build on Windows](#build-on-windows).

1. **Choose a source.** Safebooru starts enabled. Use the sidebar to add more sites.
2. **Try a search.** Press **Ctrl+L**, type `landscape sky`, and press **Enter**. Leave the field blank for the latest posts on sources that support it.
3. **Compare images.** Hover to zoom, right-click to preview, then use **←** and **→** to move between results.
4. **Save your picks.** Click tiles to select them, choose **Download selected**, and monitor the queue in **Downloads**.

> [!TIP]
> Star a search to save it in **Favorites**. Open it there and use **Mark page viewed** followed by **Unviewed only** to catch up without reviewing the same page twice.

## Visual tour

<table>
<tr>
<td width="50%" valign="top">

**Narrow the results**

<a href="docs/filters.png"><img src="docs/filters.png" alt="Safe landscape results with rain excluded and a minimum width of 1200 pixels"></a>

Combine tags, dimensions, file type, and saved history. Compatible sites also receive your rating choice.

</td>
<td width="50%" valign="top">

**Inspect a result**

<a href="docs/preview.png"><img src="docs/preview.png" alt="A mountain city by Alayna Danner with clickable tags and download controls"></a>

Search a tag from the preview, copy the tag list, or use the image as the starting point for another search.

</td>
</tr>
<tr>
<td valign="top">

**Manage sources**

<a href="docs/sources.png"><img src="docs/sources.png" alt="Source manager with site icons, checkboxes, health checks, and per-site actions"></a>

Test a site, check a group of sources, or restore a removed entry. Account settings stay with the individual site.

</td>
<td valign="top">

**Search by image**

<a href="docs/reverse.png"><img src="docs/reverse.png" alt="Reverse search dialog with the selected image and a choice of providers"></a>

Choose a provider before submitting. Matches open in another tab so you can return to the original search.

</td>
</tr>
</table>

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

## Build on Windows

Use stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, and the Windows SDK. From the repository root in PowerShell, run

```powershell
cargo test --release --locked
cargo build --release --locked
.\target\release\framebird.exe
```

To create the portable build, run `.\scripts\package.ps1`. The [packaging script](scripts/package.ps1) checks formatting, runs Clippy and tests, then writes `dist\Framebird-0.16.0-Windows-x64.zip`.

### Command line

```powershell
.\target\release\framebird-cli.exe search -s Safebooru -t "landscape" --limit 5
```

Search prints one JSON object per result. CLI downloads run separately from the desktop queue.

## Credits and license

See the [Apache 2.0 license](LICENSE) and [attribution](NOTICE).

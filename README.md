<div align="center">

<img src="assets/framebird.png" width="84" height="84" alt="Framebird">

# Framebird

[![Latest release](https://img.shields.io/github/v/release/CyberIceBreaker/Framebird?style=flat&color=087F79)](https://github.com/CyberIceBreaker/Framebird/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/CyberIceBreaker/Framebird/total?style=flat&color=087F79&label=Downloads)](https://github.com/CyberIceBreaker/Framebird/releases)
[![Windows x64](https://img.shields.io/badge/Windows-x64-24628B)](#quick-start)
[![Rust](https://img.shields.io/badge/built_with-Rust-995331)](#build-on-windows)
[![Apache 2.0](https://img.shields.io/badge/license-Apache_2.0-087F79)](LICENSE)

**Framebird is a fast, lightweight booru and imageboard browser and downloader for Windows and Linux.**

Search multiple boards at once, browse the results in one grid, and download entire pages of images. Framebird can download up to eight files at a time and keeps memory use low as you scroll.

[Windows and Linux downloads](https://github.com/CyberIceBreaker/Framebird/releases) · [Quick start](#quick-start) · [Visual tour](#visual-tour) · [Sources](#sources) · [Performance](#performance) · [Full guide](README.txt)

</div>

![Safe-rated cat illustrations from Safebooru and Konachan in Framebird](docs/browse.png)

## Features

- **Search multiple boards at once.** Pick your sites, enter your tags once, and start browsing as soon as the first results arrive.
- **Download in bulk.** Select individual images or queue several pages at once. Choose how many files to download in parallel and sort them into folders by site, artist, or tag.
- **Browse with low RAM usage.** Framebird keeps a limited number of results in memory as you scroll and compresses inactive tabs.
- **Filter results.** Combine tags and ratings, exclude unwanted tags, or narrow your search by color, file type, and resolution.
- **Find duplicates.** When boards report the same file hash, Framebird groups the posts into one tile with links to each source.
- **Save images and searches.** Organize favorites into folders or watch a search for new posts.
- **Search by image.** Paste a screenshot with **Ctrl+Shift+B** to look for matches.

## Quick start

[Download Framebird](https://github.com/CyberIceBreaker/Framebird/releases/latest) for your system.

- **Windows x64** — Extract the ZIP and run **Framebird.exe**. The portable build is unsigned.
- **Linux x86-64** — Make the AppImage executable and launch it, or extract the portable archive and run **AppRun**. [Linux guide](docs/linux.md)

1. **Choose your boards.** Safebooru is on by default. Check Konachan in the sidebar and choose **Safe**. Each site sets its own ratings.
2. **Try a search.** Press **Ctrl+L**, type `cat` and press **Enter**. Add a second tag if you want to narrow it down.

3. **Compare images.** Hover to zoom, right-click to preview, then use **←** and **→** to move between results.
4. **Bookmark an image.** Hover and click the heart. Select several tiles and choose **to folder** to save them together. Revisit them in **Favorites → Images**.
5. **Keep offline copies.** Click tiles to select them, choose **Download selected**, and monitor the queue in **Downloads**.

> [!TIP]
> Star a search to save it in **Favorites → Saved searches**. Open it there and use **Mark page viewed** followed by **Unviewed only** to catch up without reviewing the same page twice.

## Visual tour

### Keep a collection across boards

![The Cozy cats folder in Favorites with images from two boards](docs/favorites.png)

Use the checkboxes under your favorites to group several images at once. An image can belong to more than one folder. Deleting a folder keeps the images in **All images**.

### Find more of what you like

![For You with cats, cozy sweaters and pastel illustrations](docs/for-you.png)

Add a few interests like `cat`, `sweater` and `blue_eyes`. **For You** uses them alongside your saved searches and likes to sort suggestions on your device. Choose **Load picks** when you want to search your boards for more.

### Search by color across boards

![Filtering illustrations by a soft pink color in Framebird](docs/color-search.png)

Remember the pink background but forgot the tags? Pick a shade in **Filters**. Increase the tolerance to include nearby colors. Framebird checks thumbnail palettes on your device.

<table>
<tr>
<td width="50%" valign="top">

**Start from a palette**

[![Preview of a cozy illustration with six color swatches, tags and a link to the source](docs/preview.png)](docs/preview.png)

Click a swatch to search for that color. Right-click to copy the hex code, or select a tag to start a new search.

</td>
<td width="50%" valign="top">

**Start from an image**

[![Reverse search provider picker opened from a Safe-rated illustration](docs/reverse.png)](docs/reverse.png)

Choose a provider before submitting the image. Matches open in another tab, keeping the original search in reach.

</td>
</tr>
</table>

### Inspect a result without leaving the search

![Framebird viewer showing a sunlit café scene above the filmstrip](docs/viewer.png)

Right-click a result and choose **Open viewer**. Scroll to zoom around the pointer, drag to pan and press **F11** for fullscreen. Use the filmstrip or arrow keys to move through nearby results. **Back** returns to browsing. The main window’s close button dismisses an open image first.

![Viewer controls with Back, Favorite, Folders, Like and Download](docs/viewer-controls.png)

**Favorite** saves a bookmark. **Like** helps shape your For You suggestions. Use **Folders** to organize an image without changing your recommendations.

### Compare two images side by side

![Café and desk illustrations side by side in Compare mode](docs/compare.png)

Right-click a second thumbnail in the filmstrip to put the images side by side. Comparing two versions of the same drawing? Choose **Wipe** and drag the divider to see where they differ.

### Combine tags

Type `cat sweater -snow` and press **Enter**. Spaces stay editable until you submit the search or accept a suggestion. Click a tag bubble to switch between including and excluding it, or click **×** to remove it. Press **Enter** to apply your changes.

In a preview, **Shift-click** a tag to add it to your current search. Right-click for exclusion options. Each board applies its own tag limits.

### From a broad search to a shortlist

Drag tabs to reorder them. Choose multiple ratings to see them together. Tags are color-coded by category, including characters, series and artists.

The **search field** sends tags to enabled sources. The **Filters** panel narrows the returned posts locally. This makes it possible to apply the same size and format rules across sites with different search syntax.

| Goal | What to use |
| --- | --- |
| Find mountain landscapes | Enter `landscape mountains` in the search field. |
| Keep clear skies | Enter `sky -rain` in Filters to require the sky tag and exclude the rain tag. |
| Find larger JPEGs | Choose **jpg** and set **Width ≥ 1200**. |
| Compare the largest available copies | Sort by **Largest**. Posts with identical MD5 hashes share a tile when the source provides a hash. |
| Avoid repeat downloads | Enable **Hide saved** to check the desktop download history. |

Click the empty search field on a new tab for popular tags from recent Safe or General posts on an enabled source. After a search, click beside the bubbles for related tags from that tab. Type `hunter x hunter` and press **Tab** to accept `hunter_x_hunter`. Press **Esc** to dismiss suggestions. Missing tags, ratings, and dimensions can affect filtering.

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

Results appear as each board responds. Framebird limits the images it keeps in memory and puts inactive tabs to sleep.

## Privacy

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

To create the portable build, run `.\scripts\package.ps1`. The [packaging script](scripts/package.ps1) checks formatting, runs Clippy and tests, then writes `dist\Framebird-0.17.0-Windows-x64.zip`.

### Command line

```powershell
.\target\release\framebird-cli.exe search -s Safebooru -t "landscape" --limit 5
```

Search prints one JSON object per result. CLI downloads run separately from the desktop queue.

## Credits and license

See the [Apache 2.0 license](LICENSE) and [attribution](NOTICE).

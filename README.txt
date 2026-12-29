FRAMEBIRD 0.17.0  |  Windows x64

Extract the ZIP and run Framebird.exe. No installer is required.

COMBINE SEARCH TAGS

Type hunter x hunter and press Tab to accept hunter_x_hunter. Space keeps
the phrase editable. Enter submits the search. Click a bubble to switch between
including and excluding it. Click x to remove it or press Backspace in an
empty field to remove the last tag. Press Enter or Search to apply changes.
Ctrl+L selects the entire query for replacement or editing. Use underscores
inside a tag, as in blue_sky. Each site applies its own query rules and limits.

In a preview, Shift-click a tag to combine it with your current search.
Right-click a tag for Add to search or Exclude from search. A normal click
starts a search for just that tag.

DISCOVERY AND VIEWER

New searches shuffle each returned page locally. Use Filters > Shuffle
for another order or choose Source order. Autocomplete considers common
aliases, one-edit typos and tags previously seen together in this session.
In Filters, choose AI tagged only or Hide AI tagged. These look for labels
such as ai-generated and ai-assisted and cannot identify untagged AI images.

Enable Color in Filters, select a swatch and adjust tolerance. Framebird
samples thumbnails from the loaded results and compares up to six colors.
Missing previews are skipped. In a preview, click a palette color to match
it or right-click to copy its hex value. Select matching images directly
for downloads. Bulk page jobs cannot evaluate unloaded thumbnail colors.

Use Like on a preview, save searches or add interests in For You. The app
ranks matches locally. Load picks runs up to three topic searches on
enabled sources. The active tab's filters apply. Refresh picks rotates topics.
Click a pick to open the viewer. Back returns to the same picks.

Hover over a tile and click the heart to bookmark it. Select multiple tiles
and choose to folder to group them. Favorites has separate Images and Saved
searches tabs. Download images to keep offline copies.

Open viewer from a preview. Scroll to zoom at the cursor, drag or hold
Space and move the mouse to pan, double-click to fit. Rotate and Flip only
change the view. The preview is limited to 1400 pixels on its longest side.
Pick color samples the displayed preview. Click to copy its hex code.
Left and right navigate the filmstrip (up to 48 neighbors on either side).
Right-click a thumbnail to compare with it. Wipe enables a movable divider.
F11 toggles fullscreen. Escape leaves fullscreen or closes the viewer.
Slideshow advances every five seconds. New window opens a separate viewer.
Open More and choose On top to keep a reference visible while working in another app.

Use More > + Reference to keep up to 32 images in Board across viewer sessions
until Framebird exits. Click filmstrip thumbnails in Board to add them.
Drag to arrange, scroll to zoom, right-click to remove. Layout files contain
image addresses, not offline copies. Only load trusted boards. Expiring
links may no longer work after saving because query strings are removed.
Load animation supports GIF and animated WebP up to 16 MiB transferred,
2048 pixels per dimension, 600 frames and 32 MiB of decoded frames.
Use Play, Pause or the frame slider. Larger files can still be downloaded.

UPGRADING

Close the old app before starting Framebird. The local profile, credentials,
and download folder carry over. The CLI is now framebird-cli.exe. The icon is embedded in
Framebird.exe and included as framebird.ico for custom shortcuts.

BROWSING

Drag tabs to reorder. Select several ratings to see them together.
The window close button dismisses an open image before closing Framebird.

Infinite scroll starts fetching within two rows of the bottom. Ready
sources can advance while slower sites are still working. Each source
has one outstanding search per tab. On mixed searches the displayed page
groups results by arrival, so source page numbers may differ. Sequential
sources such as Reddit and E-Hentai need the preceding search to advance.
Continuation tokens stay in memory. Restoring a tab restarts these feeds
from page one when more results are needed.

View adjusts thumbnail size, fill and hover zoom. Actions selects a page or queues several pages.
Use Filters for width, height, file format and local search rules.
Selecting or clearing a rating restarts a browse search on page one.
Compatible boards receive the rating with each request. Framebird also
checks the returned ratings locally. A sparse search can pause after ten
consecutive pages without matches or 24 automatic loads without scrolling.
Scroll down again over the grid or click Load more results to continue.

Hover over a thumbnail for an uncropped preview. Toggle Hover zoom in View
or Settings. Zoom shares the 32 MiB texture cache and requests at most one
extra sample at a time. Exact MD5 matches from multiple sources share a
tile. The source badge and preview list the sites. Framebird prefers a
downloadable copy with the largest reported pixel area.

After a normal exit, Framebird restores up to eight browse tabs, including
the active browse tab, filters and scroll positions. Each tab keeps up to
120 posts near the viewport. Thumbnails load again when visible. Refresh
a search for expired links or sources that need fresh download credentials.
Reverse searches and clipboard images are excluded. Turn off Restore browse
tabs in Settings to clear the snapshot at the next normal exit.

SEARCH BY IMAGE

Ctrl+Shift+B or Search > Search clipboard image opens the provider dialog
for a copied image. Ctrl+V still pastes text. Framebird converts the image to
a JPEG up to 1024 pixels per side in memory. Confirm before uploading.

Hover a thumbnail and click Find similar, or right-click a result and choose
Search by image in the preview. Search > Search by image from file opens a
local JPEG, PNG, WebP, BMP or GIF up to 32 MiB. Select a provider and click
Search by image to submit. No reverse lookup runs just from hovering.

IQDB searches illustration boards. Trace.moe identifies anime scenes and
reports the episode and timestamp if available. Both receive a JPEG copy
up to 1024 pixels on its longest side. Framebird uses the available source
sample, image or preview and removes the filename and original metadata.
A video or GIF is searched using a still frame or its poster.

Yandex Direct, Baidu Images, AnimeTrace and E-Hentai each send a resized
JPEG only to the provider you choose. Yandex Direct displays up to 50
web matches in Framebird without an API key or browser. If a verification
prompt is required, use Search again and select Yandex Images. The app
does not resubmit to another service automatically.
Baidu Images returns similar web pages. AnimeTrace shows text matches for
characters and their series. Both are experimental and may be unreachable
on some networks. E-Hentai looks for matching galleries. Select a match,
then Open gallery. Web matches without a trusted thumbnail show text.

Choose Yandex Images for a keyless search. Framebird sends a resized JPEG
by default. You can choose to share a public HTTPS address if available.
WebView2 loads Yandex and shows any required verification.
Use Show Yandex page if the results are slow or a prompt needs attention.
If automatic upload fails, the camera on that page accepts a manual upload.
Framebird imports up to 50 available previews into the normal results grid
and releases the browser after import or when you close the tab. The
previews link to matches. They are not verified full-resolution downloads.

Framebird keeps Yandex cookies, cache and website data in YandexWebView
inside your local Framebird profile to reduce repeated checks. To forget
this data, exit Framebird and remove only that subfolder. Verification can
still recur. This feature depends on the layout of the Yandex website.

Yandex Cloud is optional. For native grid results, enter your Cloud folder
ID and API key. They stay in memory for this session. A search sends a
resized JPEG to Yandex and uses your API quota. The results tab shows up
to 50 distinct HTTPS images from the first page without similarity scores.
For setup see https://yandex.cloud/en/docs/search-api/operations/search-images-by-pic

Google Lens via SerpApi is optional. It requires your SerpApi key and a
public HTTPS image URL without a query string. Review the URL before
submitting it. This uses your SerpApi quota. The key stays in memory for
the session. File uploads are unavailable for this provider.

Results open in a separate tab. Click any match to see its preview, and
use Source to open the provider's linked page in your browser. Supported
IQDB matches also offer Load board post for a fresh in-app lookup.
The reported similarity is an estimate. Matches may be unrelated or
sensitive. Provider thumbnails are previews and cannot be queued as
originals. Your existing tag filters can hide results with limited tags.
Search again lets you change provider. Ctrl+W closes the results tab.

INFINITE SCROLLING

Browse requests the next page near the bottom. View > Infinite scrolling
toggles this feature. New searches use your current sources. Sources that
fail or repeat a page stop loading for this search. Look in Sources and Log
for details. The gallery stays clear of per-site error messages.

The default window retains three completed pages per tab plus a page while
loading. Small page sizes allow up to 64 pages to fill the viewport. Scroll
back through the retained pages or use the page control for older results.
The page number follows the first visible row. Sort and download-page actions
operate per page. Explicit selections stay available for Download selected
even when their pages leave the window. Clear releases those selections.
If filtering hides several pages, click Load more results to keep looking.
Individual galleries still open separately.

OBSIDIAN

Harbor is the default. Choose Harbor, Obsidian or Light under Settings >
Appearance or View > Theme. Framebird remembers the selection.
The View menu also controls Fill thumbnails. Turn it off to see each whole
image in the grid. The preview and downloaded file always keep the original
framing. Size changes the column width. Existing profiles keep their size.

Use Filters for post-filter expressions, minimum height, file type and
automatic downloads. Rating, minimum width and sorting remain on the toolbar.
The bottom bar holds selection, page and download controls. Space opens or
closes a preview when you are outside a text field. Ctrl+T opens a tab,
Ctrl+W closes it and Ctrl+L focuses search. The Search menu holds recent
and saved queries. Use Tools > Retry previews to retry missing images.

TAG SUGGESTIONS

Type two or more characters in Browse. Try mecha for mecha_suit,
mecha_sword and more. Click a suggestion or press Tab for the first one.
Use the arrow keys to highlight a row and Enter to accept it. Enter without
a highlighted suggestion searches as usual. Escape dismisses the list.
Completions replace only the current tag, keeping prefixes like - and ~.

Suggestions come from a starter list, your local favorites and recent
searches at startup, and tags seen in results during this session. Typing
does not send partial searches to providers. Each provider has its own
vocabulary, so some suggested tags may return no results.

BROWSE

Safebooru starts enabled. Type landscape no_humans scenery and press Enter.
Select boards on the left. Source-specific syntax and rating filters vary.
Ctrl+L focuses the search field. Use Ctrl+V or Shift+Insert to paste at the
cursor. Paste replaces the search with normalized clipboard text. The app
keeps up to 30 searches locally. Use Search > Recent searches > Clear history.
The star saves the current text. Use + to
keep another search open. Selected sources and settings apply across tabs.
Click to select, right-click or Ctrl+click to preview. Use the arrow keys in
the preview and Escape to close. Click a tag to search it. Drag the page
number or double-click to enter a page.

Download page adds all results on the displayed page when nothing is selected.
Actions > Queue pages fetches multiple pages starting at the current page using the
last submitted search and current boards. It stops at an empty page. The
optional per-tab tag rule queues matching future results as they arrive.
Settings can require every listed tag or exclude any listed tag. Use spaces
between tags. Use underscores within board tags.

POST-FILTER, FAVORITES AND LOG

Search sends tags to the selected providers. Post-filter narrows the current
results locally. It carries over to the next page in that tab. Reset clears
the local controls. Try these combinations

  sky -rain width:>=1200 score:10..100
  ext:png height:720.. -framebird:downloaded
  rating:general date:>=2025-01-01
  site:Safebooru artist:example

All terms on one line must match. A leading minus excludes a match. Other
fields include id, website, author, character, copyright, md5 and type.
Dates require ISO dates from the provider. Missing metadata can affect
matches. Ratings are supplied by each board and vary between boards.
Settings blacklist rules exclude a post when any complete line matches.
Hide saved checks desktop download history. The post-filter also applies
to Queue pages and automatic downloads. CLI example
  .\framebird-cli.exe search -s Safebooru -t landscape --filter "width:>1200"

Favorites stores searches and tags. Enter the same group name beside several
favorites to collect them together. Choose a group above the list to filter it.
Clear a group name to ungroup a favorite.

Watch is optional. It sends that saved query to enabled sources while Framebird
is open, checks the first 25 results per site at startup and about every 30
minutes, and keeps a small local baseline per site. Use Check now for a manual
refresh. The first successful check sets the baseline. Later changes show a
session count (up to 500) until you open the favorite. Rankings can shift, and
busy feeds may move past the first page between checks. Put rating restrictions
directly in the saved query if needed. Tab-specific filters do not carry over.
Checks do not start downloads. Uncheck Watch to clear the baseline.

In a preview, open Image information for available artist, series, date,
score, format, aspect ratio and hash details. Hover a colored tag to see its
category. For matching file hashes, click the source names to visit individual
posts when links are available. Alternate links are omitted from saved sessions.

Inactive browse tabs compress their results in memory after 90 seconds.
The zz marker identifies sleeping tabs. Switch to a tab to restore it without
another search. Tabs with a preview, selection, pending work, or reverse
search stay awake.

Favorites and viewed history
Open a favorite from Favorites to hide
posts previously marked viewed for that search. Mark page viewed affects
the visible results. Reset viewed clears the history for one favorite.
Log displays up to 500 current-session events. Filter, copy or clear them.
The app accepts --favorites and --log at startup. Source icons use board
favicons, then model icons or initials.

DOWNLOADS

The app saves the source response without resizing or re-encoding it.
The preview uses a separate cache and fallback list. ArtStation may supply
a published asset and Booru.io may only expose resized versions. Check the
preview label. Open galleries to download individual files. Template tokens
%gallery.position% and %gallery.count% refer to the gallery when available.

Choose a folder in Settings. The default is Framebird under Downloads. The
queue streams source files using 1 to 8 workers. Pausing stops new file transfers.
Active transfers can finish. Cancel unfinished also stops further page fetching.
Network cancellation can wait for a blocked request to return. Reopening
restarts interrupted jobs from the beginning. Pending page searches are held
in memory. A forced exit can leave a temporary file. Existing files are never
overwritten. Conflicts get a numeric suffix. The optional history check uses
the post key, destination and template. Disable it to fetch a deleted file again.

Example templates
  %site%/%id%.%ext%
  %artist%/%copyright%/%character%/%md5%.%ext%
  <"sky"?Skies:Other>/<%artist% - >%id%.%ext%
  %search_1%/%tags:separator=_,maxlength=60%-%id%.%ext%

Other tokens include website, websitename, search, source, general, filename,
author, all, position, rating, width, height, score, url_page, url_file and
url_thumbnail. Missing fields usually become "unknown". Use relative folder
patterns and end with .%ext%. Tag categories depend on the source.

PROFILE AND ACCESS

By default the application keeps settings, saved searches, post metadata and
queue history in library.sqlite under %LOCALAPPDATA%\Framebird\data for new profiles. Existing profiles keep their original location.
Set FRAMEBIRD_HOME to a different directory before launching for an isolated
profile. Keep this data private since post URLs can contain temporary tokens.
One desktop instance can own each queue. The CLI downloads directly.

Settings > Import Grabber profile reads the directory containing settings.ini.
This merges favorites.json, viewitlater.txt and single blocked tags. It can
replace the output folder, compatible template, page size and worker count.
Check imported settings before downloading. Complex filters, credentials,
download history, custom source scripts and old queues are not imported.

SOURCES

Scroll the tab strip with the mouse wheel or drag its scrollbar. The +
button stays visible. Middle-click a tab to close it.

In the sidebar and Manage, a lock indicates account, API or access
restrictions. An exclamation mark indicates a failed request, rate limit
or broken preview. Hover for details. Use Test to refresh the status.
Manage > More > Delete removes a source after confirmation. Manage > Restore
returns it disabled. Saved accounts and downloads are kept separately.

Open Sources to filter by site, host or API. Selection > Enable visible selects the
filtered set. Normal searches update source status and response time.
Test and the Health checks menu options Check selected and Check all request two results and try one available
preview. Check all includes disabled sources. Time shown covers the search
request and parsing. Failed only and Retry failed help isolate search
errors. Rate limits and temporary errors trigger short cooldowns.
Deselect failed clears sites reporting search errors. An
empty search result does not mark a site as failed. Results and errors depend
on network, user permissions, the query and the site's current API.

The app includes 60 entries and all 31 upstream source models with search
code. The list includes alternate hosts, retired hosts and Mastodon instances.
Sources > Add custom source also accepts HTTPS origins for compatible APIs,
including self-hosted Szurubooru and Gelbooru 0.1 boards. Only bundled
adapters run. The JavaScript engine loads on demand for individual API calls.
It does not load arbitrary plugin files. Source definitions come from
Bionus/imgbrd-grabber at c0414fb533244b8d3b4c166b8ecc1691ba2e232c.

Gelbooru uses its public post listing when account fields are empty.
With account details configured, Framebird uses the authenticated API.
The public listing resolves the media link from the post on demand.

PixiBB, Xiuren, CosplayTele and NudeCosplay are optional gallery sources.
Enable them in Sources. Use keyword searches with the rating set to All ratings.
These sites do not give individual images a standardized rating.
PixiBB uses its public search and reads up to ten gallery pages or 100
images per gallery. Other WordPress galleries return up to 1000 images.
For larger collections use Source to open the original page.

Gallery thumbnails open a preview. Use Open gallery where available, or
Source to visit the post. Scripted sources request up to 100 gallery items.
Use Fetch original for supported detail pages. Other page-only and gallery-only links are skipped by direct downloads. Some
sites use fixed page sizes or cursors. Results can be incomplete or
repeat on later pages. Booru.io uses the largest available rendition.

Use Account to save a site's user ID and API key, or an existing bearer
token, in Windows Credential Manager. Entries are scoped by site for the
Windows user and shared across Framebird profiles. Forget saved account
removes the entry. Login flows requiring a browser session or interactive
challenge are not automated. Never enter your site password as an API key.

The CLI sources command lists credential identifiers. FRAMEBIRD_USER_<id>,
FRAMEBIRD_KEY_<id> and FRAMEBIRD_TOKEN_<id> override the saved fields. DAPI
uses numeric user_id and api_key. Other adapters use provider-specific
API credentials, bearer tokens or Basic authentication. Only configure a
site you trust. An account does not guarantee API access. Some boards
restrict downloads separately from their search endpoint.

POWERSHELL EXAMPLES

.\framebird-cli.exe sources
.\framebird-cli.exe search -s Safebooru -t "landscape sky" -l 10
.\framebird-cli.exe download -s Safebooru -t "landscape" --pages 2 --limit 5 -o .\Images
.\Framebird.exe "landscape no_humans scenery"

.\Framebird.exe --sources
.\framebird-cli.exe search -s ArtStation --gallery PROJECT_HASH

Search emits one JSON object per line. The CLI accepts a comma-separated list
of source names, --page, --pages, --limit, --require, --exclude and --filename.
CLI downloads run sequentially and do not update the desktop queue.

COMPATIBILITY AND TESTING

Use Sources to check current availability. Some providers require an account.
Registration in the catalog does not imply the provider accepts requests.
The app does not have full upstream parity. Some source-specific search,
detail, gallery and authentication flows remain incomplete. Other gaps
include advanced filename scripting, CSS, local booru export, unattended
download schedules, existing-file renaming, embedded video playback, Android and
the full upstream CLI. See viewer limits above.

Build from the project root with Rust stable, MSVC build tools and Windows SDK.
Run cargo test --release --locked and cargo build --release --locked.
Run scripts\package.ps1 from PowerShell to check and package the release.
The project includes the original Apache 2.0 license and attribution.


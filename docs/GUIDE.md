# User Guide

A native Rust PDF reader for macOS and Linux. Vim-style navigation, sharp HiDPI
rendering, independent document windows, and a consistent television-inspired
picker for commands, files, marks and outlines.

## A Huge Thank You to Sioyek

**pdvim would not exist without [Sioyek](https://sioyek.info/).** Its thoughtful,
keyboard-first approach to reading and navigating PDFs is the central inspiration
for this project. A huge thank you to Sioyek's creator, contributors and community
for showing how powerful and enjoyable a PDF reader can be.

Please explore and support the original project:
[Sioyek on GitHub](https://github.com/ahrm/sioyek). pdvim is an independent project,
not an official Sioyek release or an affiliated project.

## Build and Run

Requires Rust 1.88 or newer, a C compiler, `curl`, and `tar`.

```sh
git clone git@github.com:mgeiger17/pdvim.git
cd pdvim
sh scripts/fetch-pdfium.sh
cargo run --release -- /absolute/path/to/document.pdf
```

Without a file argument, pdvim opens the home-directory PDF finder. `--find`
is also accepted for this startup mode. `--help` lists all command-line
options. Documents can also be dropped onto the window.

On Debian/Ubuntu, install the native build dependencies first:

```sh
sudo apt-get install build-essential pkg-config libx11-dev libxkbcommon-dev \
  libwayland-dev libgl1-mesa-dev libegl1-mesa-dev curl ca-certificates
```

On macOS, install the Xcode Command Line Tools (`xcode-select --install`) if a
C compiler is not already available. No GTK, Qt, television, or Python runtime
is required. X11 and Wayland backends are enabled on Linux.

The download script installs PDFium build 8125, matching the pinned Rust
bindings. It supports macOS and glibc-based Linux on x86-64 and ARM64. The shared
library and its upstream licenses stay in `vendor/pdfium/`, outside Git.
For a custom installation, set `PDVIM_PDFIUM` or pass `--pdfium /path/to/library`.

### macOS Finder

Build the native bundle with `sh scripts/package.sh`, then open
`dist/pdvim.app` or move it to Applications. In Finder, choose **Open With >
pdvim** for a PDF. The bundle registers PDF support without changing your default
PDF application. Finder requests work both at startup and while pdvim is running;
the first file opens in the receiving window, and additional files in the same
selection open in independent windows. Saved reading positions are restored.

For a native integration test in an active macOS graphical session, run
`python3 scripts/test-macos-open.py /path/to/small-fixture.pdf` after packaging.
The test uses an isolated copy of the app, configuration and history to check
cold launch, warm opening, special characters and multiple documents. Python is
only needed for this development test, not for pdvim itself.

### Arch Linux

On Arch Linux x86_64, build and install the pacman package from this repository:

```sh
sudo pacman -Syu --needed base-devel rust git
git clone https://github.com/mgeiger17/pdvim.git
cd pdvim/packaging/arch
makepkg -si
```

Run `makepkg` as your normal user, not root. It installs missing dependencies,
verifies the pinned pdvim and PDFium source checksums, runs the test suite, and
builds the package. This is a repository-provided PKGBUILD, not an AUR listing.
Both Wayland and X11 are enabled. An OpenGL-capable graphics driver is required.
The matching PDFium binary is bundled privately in `/usr/lib/pdvim`, including
its licenses; no system PDFium package or environment variable is needed.

Start `pdvim /absolute/path/to/document.pdf` or choose pdvim from your desktop's
Open With menu. The package does not change your default PDF application.
Configuration remains at `~/.config/pdvim/config.toml` (or under
`$XDG_CONFIG_HOME`), with the same bindings and behavior as on macOS.
Uninstall with `sudo pacman -Rns pdvim`; personal configuration and history remain.

The Arch Linux CI workflow builds, tests and installs the package in a clean
Arch container, then verifies PDFium loading without the build source tree
and starts the installed GUI on a virtual X11 display.
Its downloadable artifact is an installable `.pkg.tar.zst` package. The
PKGBUILD pins a release; maintainers must update the version, source commit
and checksums together for a new release.

## Keyboard

| Keys | Action |
| --- | --- |
| `h j k l` | Left, down, up, right; hold for continuous scrolling |
| `Ctrl+d`, `Ctrl+u` | Next/previous PDF page, preserving relative position |
| `Ctrl+g` | Go to Page: enter a physical page number, then Enter; align its top |
| `Cmd+,` (macOS), `Ctrl+,` (Linux) | Edit Config |
| `gg`, `G` | Document start/end |
| `+`, `-` | Zoom in/out |
| `zw`, `zh` | Fit the most visible page to width/height and align its top |
| `zz` | Align the most visible page and fit its height |
| `/`, `?` | Search forward/backward; Enter starts the search |
| `n`, `N` | Next match in the search direction / opposite direction |
| `Esc` | End the active search and clear its match overlays |
| `y`, `Cmd+c` (macOS), `Ctrl+c` (Linux) | Copy mouse-selected text |
| `:` | Fuzzy command palette |
| `:` then `Edit Config`, Enter | Open the active configuration in the system editor |
| `Space u` | Show/hide the toolbar |
| `Space o` | File explorer |
| `Space r` | Fuzzy recent files, ordered by last access when unfiltered |
| `Space f` | Fuzzy PDF finder under `~` |
| `Space n` | New independent window with PDF finder |
| `Space c` | Edit Config |
| `Space Tab` | Load the previous file in the current window |
| `Space b` | Open the current PDF in the default browser |
| `Space p` | Copy the absolute path of the current PDF |
| `Space t` | PDF table of contents |
| `Space d` | Toggle double-page view |
| `Space T` | Toggle light/dark theme, including PDF margins |
| `H` | Highlight selected text |
| `Space h` | Search this document's highlights; Enter jumps to the selection |
| `dh` then a number, Enter | Delete a document highlight; IDs and text are listed |
| `m` then a character | Set/replace a global mark |
| Backtick then a character | Jump to a global mark |
| `Space m`, `M` | Searchable mark list |
| `dm` then a character | Delete a mark; assigned characters are listed |
| `r`, `R` | Rotate all pages clockwise/counterclockwise, view only |
| `Esc` | Close an input view or clear the selection |
| `q`, `Space q`, `Cmd+w` (macOS), `Ctrl+w` (Linux) | Close this window |

Space is the leader for application-wide tools and lists. Direct keys remain
for reading and Vim-style navigation. Leader sequences apply only outside text
inputs; spaces inside a search query are ordinary text. Pages that fit the
viewport stay centered; `h`/`l` pan only when the most visible page is wider than
the viewport. Narrow pages remain centered even beside wider pages.

Existing configurations keep their explicit bindings. To adopt the new leader
defaults, remove the old entries for `open_file`, `recent_files`, `find_pdf`,
`new_window`, `toggle_toolbar` and `close_window`, or copy their current values
from [the default configuration](../config/default.toml). Missing keys inherit
defaults. See [the shortcut review](KEYBINDINGS.md) for the rationale.

Marks are always global: there is no separate local-mark feature. Existing saved
marks remain available. Legacy `*_bookmark` and `list_bookmarks` config entries
are accepted as the corresponding `*_mark` and `list_marks` keys; explicit new
names take precedence. To adopt the grouped fit keys, update `fit_width`,
`fit_height` and `align_page` together; immediate `z` conflicts with `zw/zh/zz`.

## First-Time Document View

PDFs without a saved reading position open at the top of the first page,
fitted to the available document height by default. Configure the initial
view in `~/.config/pdvim/config.toml`:

```toml
[appearance]
initial_fit = "height"       # "height" or "width"
initial_fit_percent = 100.0
```

The percentage scales the fitted zoom: `80` is smaller than a full fit and
`120` is larger. Any finite positive percentage is accepted; the resulting
zoom remains within the viewer's existing 10%-800% absolute zoom limits.
The first page starts at the top at every percentage, with the page centered
horizontally even if it is wider than the viewport. In double-page view the
first portrait pair is fitted together, using its combined width or tallest
page's height. A single-page document is fitted on its own.

The initial fit follows window resizing with the chosen percentage until you
zoom manually or choose another fit mode. Manual `zw`/`zh`/`zz` still fit at 100%.
Previously opened files restore their saved zoom, position and view rotation instead;
explicit mark destinations also take precedence. Changing these settings does
not overwrite saved views, and live reload does not reapply them.

## Light and Dark Themes

`Space T` toggles light and dark themes; lowercase `Space t` still opens the
table of contents. The command palette also offers `Use Light Theme`,
`Use Dark Theme` and `Use Custom Theme`.

Light mode uses pure white (`#FFFFFF`) around the PDF, including both side
margins. Dark mode restores the matte-black background (`#181818`). Bars,
pickers and menus follow the selected theme. PDF contents remain unchanged;
switching themes reuses cached page renderings and preserves your position.

Set `theme = "light"`, `"dark"` or `"custom"` under `[appearance]` in
`~/.config/pdvim/config.toml` to choose the startup theme. Dark is the default.
Runtime switches affect only the current window and do not rewrite the config.
Custom color values are retained when using presets and become active again
with `Use Custom Theme`. Older configs with explicit colors but no `theme`
automatically use custom mode. Spacing and geometry settings apply to all themes.

## Double-Page View

`Space d` or `Toggle Double Page View` switches between one page per row and
portrait pairs: 1-2, 3-4, and so on. An unpaired last page is centered. Toggling
fits the active page or pair to the window width. `zw` fits the pair's width;
`zh` and `zz` fit its tallest page and align the pair's top. `Ctrl+d/u` move by
one pair while preserving relative vertical position. Page-number prompts and
links still address individual physical pages. The status bar shows the pair's
page range. The configured page-gap size and color also apply to the gutter.

Manual rotation resets when toggling and is disabled in double-page view,
including command-palette and mouse actions. Landscape pages are displayed with
a counterclockwise quarter-turn to keep portrait proportions; the PDF is never
changed. Leaving this mode restores the document's original orientation, not a
previous manual rotation. Text selection, highlights, search and links use each
page's displayed orientation.

The mode is local to the current window and applies when switching files there.
Set `[appearance].double_page = true` for startup in double-page view. The default
is `false`; `[keys].toggle_double_page = ["<Space> d"]` is remappable. The `d`
prefix remains reserved for deletion (`dm`, `dh`).

## Highlights

Select text with the mouse, then use `H` or `Highlight Selected Text`
from the command palette or context menu. `Space h` opens the same compact fuzzy
picker used elsewhere, scoped to the current document. It searches highlighted
text without case sensitivity, with the page number on the right. Enter or a
click jumps to the highlighted passage without changing zoom or rotation.
`dh` opens a deletion picker with stable numeric IDs on the left and page numbers
on the right. Type the exact ID and press Enter, or select a row with arrows and
Enter or a click. Unknown IDs never fall back to fuzzy text matches. Escape leaves
saved highlights untouched. `dm` uses the same list with global mark characters,
which take effect immediately; both follow `d` + group + identifier.

Highlights persist in the local `state.db`, keyed by the document's canonical
path. They are not embedded PDF annotations: the original PDF is never modified,
and moving or renaming it does not automatically transfer its highlights.
Multi-page selections are stored together. After live reload, an overlay is
shown only if the saved text still matches the stored range; outdated entries
remain searchable and deletable. Reopening the file or focusing its window
refreshes highlights saved by other windows.

In the custom theme, set `[appearance].highlight` to a `#RRGGBB` color; overlays use a fixed translucent
opacity. All three highlight commands have configurable bindings in `[keys]`.

Pickers share one compact, single-line row component: outline page numbers,
file paths, shortcuts and other details sit on the right. Outline page numbers
are plain numbers without brackets; nested titles use four-space indentation.
Long text is truncated without overlapping neighboring columns; hover reveals
the complete entry. At the default font size, rows are 20 logical pixels high.
Use Up/Down, Ctrl+k/j or Ctrl+p/n to select,
Enter to activate, and Escape to dismiss. Alt+Up navigates to the parent
directory in the explorer; its arrow button does the same. Hidden entries are
excluded from the explorer. Clicking a row activates it too. The PDF canvas
supports scrolling, text selection, middle-button panning, and a context menu.
The toolbar is hidden by default. Its actions remain available through the
command palette and context menu. Showing the toolbar adds mouse buttons with
tooltips without hiding the bottom status line.

The table of contents uses the PDF's embedded outline. A printed contents page
alone does not provide navigation entries. The picker reports when no embedded
table of contents is available and refreshes if the PDF is still loading.

Embedded links on PDF pages are clickable, including links on a printed table
of contents. A pointing-hand cursor identifies local links, and a tooltip shows
the destination page. Clicking follows the destination while preserving view
zoom and rotation; dragging selects text instead. Direct and named destinations
are supported, including intrinsically rotated pages. Plain printed text without
link annotations is not automatically made clickable. External PDF actions,
scripts and file launches are never executed; Vimium-style link hints are not
implemented.

Opening in a browser passes a local `file:` URL, without uploading the PDF or
starting a web server. On Linux, browser discovery also respects `BROWSER`.
Whether PDFs are displayed inline or downloaded depends on the browser settings.

The bottom search bar keeps the active query visible after Enter and while
navigating matches with `n`/`N`. Document shortcuts remain available. `Esc` or
the bar's close button ends the search, hides the bar and clears search matches,
including pending results. Saved highlights and search history are preserved.
When a picker is open, Escape dismisses that picker first.

Text search is literal, wraps around the document, and uses smart case: lowercase
queries ignore case; a query containing uppercase is case-sensitive. `n` follows
the direction established by `/` or `?`. Text selection and search require an
existing text layer; pdvim does not add OCR to scanned pages.

## Configuration and State

The first launch creates `~/.config/pdvim/config.toml`, respecting
`XDG_CONFIG_HOME` when set. The complete default file is
[`config/default.toml`](../config/default.toml). Partial configurations inherit
defaults. Restart the app after editing it.
The `Edit Config` command opens the actual configuration path, including a
custom `--config` path. It uses the default text editor on macOS (`open -t`) and
the desktop's TOML file association on Linux (`xdg-open`); launch failures appear
in the status line. No terminal editor is spawned inside the graphical viewer.
Its default shortcut is `Cmd+,` on macOS and `Ctrl+,` on Linux. Override it with
`[keys] edit_config = ["<Space> e"]`, or use an empty array to disable it.

```toml
[appearance]
show_toolbar = false
background = "#181818"
page_gap = 2.0
page_gap_color = "#b8b8b8"

[navigation]
step = 80.0
scroll_speed = 950.0
hold_scroll_multiplier = 2.0
hold_delay_ms = 180

[live_reload]
enabled = true
poll_interval_ms = 500
debounce_ms = 300

[keys]
toggle_toolbar = ["<Cmd-s>"]
open_in_browser = ["<Space> b"]
copy_file_path = ["<Space> p"]
fit_width = ["z w"]
table_of_contents = ["<Space> t"]
goto_page = ["<C-g>"]
edit_config = ["<Cmd-,>"]
copy_selection = ["y", "<Cmd-c>"]

[files]
search_root = "~"
include_paths = ["~/Downloads", "~/Library/CloudStorage/OneDrive*", "~/OneDrive*"]
exclude_paths = ["~/projects/private"]
include_hidden = false
skip_sensitive_dirs = true
```

All specified shortcuts are named actions in `[keys]`; picker/search input
controls are in `[picker_keys]`, and input history uses `[history_keys]`.
An empty array disables a binding. Prefix
conflicts and invalid settings produce a startup error, rather than silently
choosing one action. Printable bindings use logical characters, including on
non-US keyboard layouts. UI spacing is in logical pixels; page textures are
rendered at the display's physical pixel density.

PDF search (`/` and `?`), commands (`:`), and file queries each keep a separate
history of the last ten distinct confirmed entries, shared across windows and
restarts. In commands, the executed command's full name is saved, not the fuzzy
abbreviation. In pickers, arrows navigate results until `Up` is pressed while
the first result is already selected (or no results match). This starts history
with the newest entry; subsequent `Up`/`Down` browse history. PDF text search
starts recall immediately with `Up`. `Down` past the newest entry restores the
draft and normal result navigation. Recalled text remains
editable, and only `Enter` or selecting a result confirms it. Cancelled and blank
inputs are not saved. In pickers, `Ctrl+n`/`Ctrl+p` (or `Ctrl+j`/`Ctrl+k`) always
select results, including while browsing history. TOC and
mark lists keep their normal arrow navigation. The history is stored in the
local `state.db`, not in the configuration file.

```toml
[history_keys]
previous = ["<Up>"]
next = ["<Down>"]
```

Page textures are rendered to the exact physical width and height of their
pixel-aligned display rectangle. This avoids a second interpolation of already
antialiased text at fractional zoom levels or scroll positions. PDF text/path
antialiasing remains enabled. `rendering.lcd_text = true` enables PDFium's
display-optimized text rendering, including at small zoom sizes. Set it to
`false` for grayscale antialiasing if your display shows color fringes.
After zooming, the worker renders fresh rasters for the current display size and
skips queued work for obsolete sizes or pages no longer visible. A temporary cached preview while zooming, or a
page limited by the configured raster/GPU size, may still be scaled. Scanned
PDFs also retain the resolution limits of their embedded images.

Page pixels are prepared for display on the PDF worker, not on the UI thread.
At most one newly rendered page is uploaded per frame to avoid upload bursts
while scrolling. Automatic reading-position saves wait for a 250 ms pause in
scrolling, zooming or dragging; switching documents and closing still save
immediately.

`navigation.step` is the distance per `h/j/k/l` press in logical pixels;
`scroll_speed` is the base held-key speed in logical pixels per second.
`hold_scroll_multiplier` scales held `h/j/k/l` motion (default `2.0`, range
`0.1..10`), giving 1900 pixels/second with the defaults. Set it to `1.0` for the
previous speed. It does not affect single-key steps, the hold delay, mouse-wheel
scrolling or page jumps.
`Ctrl+d`/`Ctrl+u` bindings repeat exact page jumps while held, using the operating
system's key-repeat delay and rate and preserving the relative page position.
Other discrete actions do not repeat automatically. Existing
configuration values override new defaults, including the previous 48-pixel
step. `appearance.show_toolbar` controls startup visibility; toggling it only
affects the current window, without rewriting the configuration. `<Cmd-s>`
means Command on macOS and Control on Linux.

Recent files, reading positions, zoom, view rotation, and global marks live
in `~/.local/share/pdvim/state.db`, respecting `XDG_DATA_HOME`. SQLite WAL allows
independent windows to share state. Marks store their file, page, relative
position, zoom and rotation. Setting an existing character replaces that mark.
Position saves do not change recent-file order or visit counts; opening a file
does. The PDF finder boosts recently and frequently opened files with bounded
bonuses on top of fuzzy-match scores. Nonmatching files are still excluded.
All picker queries are fuzzy and case-insensitive, including uppercase queries
and accented names. Matching covers both the filename and the displayed path;
capitalization does not change match scores.
With an empty query, history ranks first, with alphabetical ties. The separate
recent-file picker (`Space r`) keeps strict last-access order when unfiltered.

File queries accept space-separated terms across folder names and filenames.
For example, `Downloads research report` matches
`~/Downloads/research/annual-report.pdf`. Every term must match, but their order
does not matter; `report Downloads research` works too. Matching remains fuzzy
and case-insensitive, so abbreviations such as `dwnlds rsrch rpt` also work.
Repeated whitespace is ignored. This also applies to recent files and the file
explorer; a path fragment such as `Downloads/research` can be a single term.
These are filters over discovered paths, not new scan roots or strict directory
boundaries. Configured include/exclude paths and permission handling still apply.
Commands, PDF text search, outlines and highlight queries keep their existing
matching behavior.
Existing databases are migrated automatically; old entries start at one visit.

The PDF finder scans in the background and can be cancelled by closing the
picker. Breadth-first traversal visits shallow document folders before deep
development environments. Hover the scan status to see the current directory,
or the unreadable-entry count to see up to 16 failed paths with OS errors.
Hidden entries are excluded by default. `files.skip_sensitive_dirs`
defaults to `true`, including when an older configuration is loaded. It skips
`~/Music`, `~/Movies`, `~/Pictures`, `~/Videos` and `~/Photos`. On macOS it also
skips `~/Library`, `~/Desktop`, `~/Documents` and `~/Downloads` to avoid probing
the usual privacy-protected folders, even if access was previously granted.
**Explicit includes take priority over all exclusions.** The default
`include_paths` therefore re-enables Downloads and OneDrive, including macOS
accounts under `~/Library/CloudStorage/OneDrive*` and folders named `~/OneDrive*`.
Other Library contents remain excluded. These defaults also apply to existing
configurations that do not specify `include_paths`.

- `search_root` sets the main search directory.
- `include_paths` adds directories or individual PDFs, even outside that root.
  Includes support glob patterns (`*`, `?`, `[abc]`); matching directories
  include their entire subtree, overriding hidden, sensitive and explicit
  exclusions, even exclusions of children inside that subtree.
- `exclude_paths` excludes literal directories/subtrees or individual files.
- Both lists accept absolute paths, `~/...`, or paths relative to `search_root`.
- `exclude_dirs` retains the existing directory-name and root-relative rules.
- Lists replace defaults rather than extending them. `include_paths = []`
  disables the Downloads/OneDrive exceptions. Keep includes narrow if you want
  to exclude other descendants of a directory.

For example, `exclude_paths = ["~/archive"]` together with
`include_paths = ["~/archive/papers"]` searches only the papers subtree inside
that archive, without enumerating the excluded parent. Include paths are
independent search roots; other results still come from `search_root`.
Overlapping roots do not produce duplicate paths.

Exclusions are checked before opening directories. Project directories named
`Library` are not excluded solely by name. Symbolic-link entries and roots
are not followed. Unreadable entries are skipped without privilege escalation.
Explicitly included Downloads/OneDrive folders may require macOS privacy
permission; an include cannot bypass OS permissions. Cloud-only PDFs may need
to download when opened, but discovery does not read PDF contents. Manual
opening is independent of finder exclusions. PDFs are never modified.

## Live PDF Reloading

Live reloading is enabled by default. One background monitor per document checks
only file metadata every 500 ms; it does not scan directories, hash the document,
or read PDF contents while the file is unchanged. Once a change remains stable
for at least 300 ms, the PDF worker reads and validates a new snapshot. With the
default settings, detection normally takes about 0.5-1 second after the last
write, plus the time needed to load and render the new version. Network mounts
may delay metadata visibility.

In-place saves, atomic file replacements, deletion and recreation are supported.
The last valid version stays available when a save produces an unreadable or
incomplete PDF. Transient failures receive three delayed retries, then wait for
another file change. There is no unbounded parsing loop for a broken file.

Reloading preserves zoom, view rotation and relative reading position. If pages
were removed, the position is clamped to the last remaining page. Rendered pages,
text and search results are refreshed; selection is cleared because its old
character offsets may no longer apply. An open outline picker is refreshed while
retaining its query. Reloads do not change recent-file order or global marks.

Each window owns a snapshot of the PDF bytes in addition to its bounded raster
cache. While validating a replacement, the old and new PDF snapshots temporarily
coexist in memory. This prevents lazy PDF rendering from reading a file while
another process is truncating it. Large PDFs therefore require additional memory
roughly proportional to their file size. Set `[live_reload] enabled = false` to
disable automatic reloads; snapshot-based rendering remains in use.

## Packages

```sh
sh scripts/package.sh
```

This builds `dist/pdvim.app` on macOS or `dist/pdvim/` on Linux, including the
matching PDFium library and third-party license notices. The macOS app is a
local ad-hoc-signed development build, not a notarized distribution. Linux users
should keep `libpdfium.so` next to the executable. No system files are installed.
`pdvim --version` reports the application version. PDFium is the rendering
dependency, not the application name.

## Verification

Document startup reads page dimensions without loading each page's content
streams. Only visible pages need rasterization. To investigate load delays,
set `PDVIM_TRACE_LOAD=1` when launching pdvim from a terminal. Timings distinguish
path resolution, state access, file reading, parsing, metadata preparation and
the first page submitted for display. Diagnostics are disabled by default and
do not print document paths. Cloud downloads and cold filesystem caches can
still affect opening time independently of PDF page count.

```sh
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
# Also run the real-PDF and UI workflow tests after fetching PDFium:
cargo test -- --include-ignored
cargo run -- --check /path/to/document.pdf
```

`--check` verifies the engine, page metadata, text extraction, and a rendered
bitmap without opening a window. `--screenshot /path/to/frame.png` opens the
native window, saves a rendered frame, and exits. Test-specific configuration
and state can be isolated with `--config` and `--data-dir`.

CI runs on macOS and Ubuntu. Platform support does not imply that every window
manager or GPU driver has been manually verified. Current limitations: no OCR,
password prompt, embedded PDF annotations, document editing or cryptographic signature UI.
Rendering is bounded by the configured cache and per-page pixel limit, as well
as the GPU's maximum texture dimension. Very high zoom levels can reach that
limit; this version renders whole pages rather than tiles.

The test suite covers path copying and configurable bindings, debounced file
monitoring, atomic replacements, failed-save recovery, bounded retries, document
switches during reload, page-count changes, view preservation and refreshed
search/outline data. The real-PDF tests use generated fixtures and do not open
external browsers or change the system clipboard.

See [requirements](REQUIREMENTS.md) for the agreed scope and
[UI design](UI.md) for the shared UI and module ownership rules.
Return to the [project overview](../README.md).


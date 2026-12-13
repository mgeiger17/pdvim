# Shared UI Contract

## Visual Rules

- Monospace typography, 14 logical points by default.
- Dark preset: matte-black canvas, charcoal picker surface, off-white text.
- Light preset: white canvas including PDF margins, white pickers, dark text.
- Shared theme palette, muted secondary text, thin gray separators and one
  restrained teal accent. Custom colors remain available through the custom theme.
- Square surfaces, no nested cards, no hero or onboarding screen.
- Small library-provided icons with tooltips for mouse actions.
- An optional compact top action strip, hidden by default, and a fixed-height
  bottom status line. Space u toggles the action strip.
- Controls collapse on narrow windows; commands remain accessible in the
  palette and context menu. Labels clip within their own region, with full
  text available through tooltips where appropriate.
- UI dimensions use logical pixels, following the operating system's HiDPI
  scale. PDF textures use physical pixels and are refreshed when scale changes.
- Page origins and dimensions are aligned to the physical pixel grid. Cache keys
  include both raster dimensions; uncapped final textures map one texel to one
  display pixel, including quarter-turn rotations. Scroll offsets do not change
  the requested raster size. Linear sampling remains available for temporary
  scaled previews and rasters constrained by memory or GPU limits.
- Zoom changes request fresh, native-size rasters; the worker skips obsolete
  viewport targets. LCD-optimized text is configurable independently of zoom.

## The Picker

One component owns layout, filtering, selection, scrolling, empty states and
keyboard handling for commands, files, recent files, marks, highlights and outlines.

1. View title.
2. Optional path/context line.
3. Search field, or character capture for mark assignment/navigation/deletion.
4. Result count and background discovery state.
5. Virtualized single-line results, `font_size + 6` logical pixels high, with
   no vertical inter-row gap. Plain outline page numbers use a fixed-width right column;
   other metadata is right-aligned and limited to 42% of the available width.
   Titles retain the remaining space and four-space outline indentation. Text is ellipsized
   within disjoint column clips; hover reveals complete titles and metadata.

File metadata and directory headers abbreviate the home directory as `~`.
Paths are measured against the available text width and shortened in the middle,
for example `~/Downloads/.../srt_pdf`. The first folder and direct parent folder
are retained when possible; narrower columns prioritize the parent folder and,
for unusually long names, its ending. Full paths remain available on hover and
are always used for matching and opening files.

The selected result has a flat accent-tinted background. Enter activates it;
Escape dismisses the picker. Up/Down and Ctrl+k/j move selection. These bindings
are configurable. Clicking a result also activates it. File explorers expose
the parent directory through an action and Alt+Up.

Starting without a document opens the home PDF finder. The explicit file
explorer remains available through `Space o` and omits hidden entries.

Outlines retain visible indentation. Mark results show the assigned
character, file title, page and full path. The recent-file list preserves access
order when unfiltered; fuzzy scores rank filtered results with stable ties.
The full PDF finder adds bounded recency/frequency bonuses to fuzzy scores,
with alphabetical ties. Background batches preserve a manually moved selection.
File and directory queries split on whitespace into unordered AND terms. Each
term fuzzy-matches the display name or full target path, case-insensitively.
History bonuses are applied only after every term matches. Other result types
retain their existing whole-query matching semantics.

PDF text search uses the same typography and colors but appears in a compact
bottom bar to keep the actual document and highlighted matches visible.
After confirmation, the bar displays the active query without owning keyboard
focus. Escape or its close button cancels the search and clears transient match
overlays; saved highlights remain untouched. Cancellation invalidates pending
worker results, and a cancelled search does not restart on live reload.
Embedded local PDF links show a pointing-hand cursor and destination tooltip.
Only a primary-button click navigates; dragging still selects text. Link hit
areas use the same normalized coordinates and rotation transforms as selection.
Opening a picker or search field disables document link activation.

## Ownership

- `config`: defaults, TOML merging and validation.
- `theme`: shared dark/light/custom palettes and native widget styling.
- `commands` and `input`: named actions, logical key normalization and sequences.
- `geometry`: page layout, relative navigation and rotation transforms.
- `state`: transactional SQLite history, positions, global marks and
  document-scoped highlights. Highlight ranges and original text are saved
  atomically; overlays are validated and cached when page text changes.
- `input_history`: shared draft-preserving history navigation for search, commands
  and file queries. Ten distinct confirmed entries per category persist in SQLite.
  Pickers enter history only on Up at the first result or with no results;
  otherwise arrows select results. Events are processed in order, including
  multiple presses in one frame. Once in history, Up/Down browse until the draft
  is restored. Ctrl+n/Ctrl+p still select results. PDF search recalls immediately;
  TOC and mark navigation is unchanged.
- `pdf`: a background worker owning PDFium; no PDF handles in the UI.
- `live`: cancellable metadata-only file monitoring and change debouncing.
- `picker`: the shared picker and cancellable directory discovery.
- `picker/scan`: pre-access directory exclusions and permission-tolerant PDF discovery.
- `picker/row`: compact shared row geometry, column clipping and text painting.
- `editor`: asynchronous launch of the active configuration in the system editor.
- `app`: application state, action dispatch and composition of the native view.
- `app/view`: native panels, PDF canvas, highlights and selection geometry.
- Double-page view shares the canvas and picker components. Spreads are centered
  independently, with the configured inter-page gap used for the gutter too.
  Each page's portrait rotation is applied consistently to rasters and interaction
  coordinates. The status line shows page ranges; manual rotation controls are disabled.
- `app/reload`: transactional reload coordination, bounded retries and view restoration.
- `app/tests`: input-driven application workflow regression tests.

Rendering requests and responses carry document IDs. Searches also carry their
own generation, so stale responses cannot overwrite the active document or
query. SQLite WAL and short transactions allow independent windows to share
marks and recent-file history without rewriting an entire state file.

A reload does not clear the current document until the worker has a valid
replacement. Each attempt reserves a new document ID; the worker atomically
checks the current generation before committing it. Late results cannot replace
a document opened in the meantime. PDFium reads owned byte snapshots rather than
a file that may be truncated by another process.


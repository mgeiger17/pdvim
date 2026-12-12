# pdvim

A native, keyboard-first PDF reader for macOS and Linux. The interaction model
is inspired by Vim and Sioyek, without aiming to clone Sioyek or match its full
feature set; the presentation follows the restrained, searchable
lists of television (`tv`). It is a graphical application, not a terminal PDF
renderer. Document rendering must use the display's physical pixel density.

## Agreed Scope

- Continuous PDF pages; configurable matte-black canvas and 2-point light-gray
  inter-page gaps by default.
- `h/j/k/l`: configurable discrete movement (80 logical pixels by default)
  on press, continuous movement on hold with configurable base speed and a
  `hold_scroll_multiplier` of 2.0 by default (1900 logical pixels/second).
  Pages that fit stay centered; horizontal motion is available only when the
  most visible page exceeds the viewport width, including mixed-size documents.
- `Ctrl+d/u`: next/previous PDF page at the same relative vertical position,
  including differently sized pages. Holding either repeats page jumps at the
  operating system's key-repeat rate.
- `gg`/`G`: document start/end. `zz`: align the most visible page and fit height.
- `Ctrl+g`: Go to Page. Confirm a physical page number with Enter and align its
  top with the viewport, preserving zoom and rotation. Reject invalid numbers;
  Escape cancels without jumping.
- `+`/`-`: zoom. `zw`: fit width. `zh`: fit height. Both fit commands choose the
  previously most visible page and align its top with the viewport.
- Re-render at the current physical display size after zoom changes; discard
  obsolete queued render work. Provide configurable display-optimized text.
- `/`/`?`: forward/backward text search; `n` repeats the search direction and
  `N` reverses it. Results wrap around the document.
- Mouse text selection; `y` and Command+c (macOS) or Control+c (Linux) copy
  selected text to the system clipboard. Input fields retain native text copying.
- `:`: searchable commands with readable English names.
- `H`: persist the selected text as a document-scoped highlight without
  modifying the PDF. `Space h`: fuzzy-search highlights and jump on Enter/click.
  `dh`: show stable highlight IDs and text; an exact ID plus Enter, or selecting
  a row, deletes the highlight. Unknown IDs delete nothing. Preserve highlights across restarts;
  after reload, never paint a saved range over text that no longer matches.
- Keep the last ten distinct confirmed PDF searches, commands and file queries
  in separate persistent histories. In pickers, Up begins recall only when the
  first result is already selected or the result list is empty; otherwise arrows
  navigate results. PDF search recalls immediately. Up/Down browse history and
  restore the draft. Keep result navigation on Ctrl+n/Ctrl+p and make history keys
  configurable. Cancelled input and automatic live-reload searches are not saved.
- `Edit Config`: open the active XDG/custom configuration in the system editor.
  Default shortcuts: `Space c`, Command+comma on macOS, Control+comma on Linux.
- `Space` is the common leader for global tools and lists.
- `Space T`: switch dark/light UI presets, including the full PDF canvas and side
  margins. Light uses white; dark uses matte black. PDF contents stay unchanged.
  TOML selects the startup theme; custom colors survive preset switching.
- `Space d`: toggle continuous double-page view, with portrait pairs 1-2, 3-4,
  and a centered unpaired final page. Reset manual rotation and disable rotation
  commands in this mode. Landscape pages are displayed in portrait proportions
  without modifying the PDF. Fit and relative page-jump commands operate on pairs;
  links, search, selection, marks and highlights continue to address physical pages.
  Keep the mode window-local, with an optional configuration startup preference.
- `Space o`: integrated file explorer. `Space r`: fuzzy recent files, most recent first
  when the query is empty.
- `Space f`: background PDF discovery under the home directory with fuzzy
  case-insensitive filtering of filenames and paths in the common picker.
  Boost frequently/recently opened files without
  including nonmatches. No terminal subprocess is required.
- Start with the home PDF finder when no document is supplied.
- Exclude home media folders and known macOS privacy-protected folders before
  accessing them during automatic discovery. Skip unreadable directories without
  privilege escalation. Keep these exclusions configurable.
- Include Downloads and OneDrive by default. Configure additional include and
  exclude paths; explicit includes override exclusions, including excluded
  parents. Respect XDG configuration paths on both macOS and Linux.
- `Space n`: a new independent window/process, immediately showing file search.
- `Space Tab`: load the previous file into the current window, not focus an
  existing window. Restore the previous file's reading position.
- Global, persistent character marks: `m{char}`, backtick then character,
  `M` or `Space m` for a list, `dm{char}` for deletion with a list of assigned characters.
  Marks are always global; there is no second local-mark concept.
- `Space t`: searchable hierarchical PDF outline; Enter navigates to its
  destination. No generated table of contents when a PDF has no outline.
- Compact, single-line picker rows: plain outline page numbers and other secondary
  metadata on the right, keeping the existing colors and typography.
- Click embedded local PDF links, including printed contents-page links, to
  navigate to sections. Dragging over a link still selects text. Keyboard link
  hints and automatic link generation from plain text are outside this scope.
- `Space b`: open the current local PDF in the default web browser.
- `Space p`: copy the current PDF's absolute path to the clipboard.
- Automatically reload changed PDFs in the background, preserving the reading
  position, zoom and rotation. Keep the last valid snapshot during incomplete
  saves; support atomic replacement and make automatic reload configurable.
- `r`/`R`: rotate every displayed page clockwise/counterclockwise. Never modify
  the source PDF.
- A Vim-like bottom status line: current page/total pages and file title.
- Mouse controls supplement, rather than replace, the keyboard model.
- Hide the top toolbar by default; configure startup visibility in TOML and
  toggle it with `Space u`.
- `q`, `Space q`, Command+w on macOS or Control+w on Linux close this window.
- All specified shortcuts and appearance settings are editable in TOML.
- Persist reading position, zoom, view rotation, recent files and marks.
- First-time PDFs start at page one's top, centered horizontally, fitted to height
  at 100% by default. Configure width/height and a finite positive fit percentage,
  including below 100%. Double-page mode fits the first portrait pair. Saved
  views and explicit mark destinations override these startup preferences.

## Delivery Boundaries

Core navigation and persistence have unit tests. Rendering, text geometry,
outline extraction and input workflows have integration tests using real PDFs.
Native screenshots verify actual rendering in addition to headless UI tests.
macOS and Linux builds are supported; verification must distinguish locally
tested platforms from CI configuration that has not yet run.

OCR, embedded PDF annotations, PDF editing and password entry are not part of the agreed
scope. No additional workflow features are implied by this document.


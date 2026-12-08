# Shortcut Review

The default bindings and the existing user-config merge behavior were reviewed
together. The goal is a coherent PDF reader, not exact Vim emulation. Explicit
user bindings continue to override defaults. Legacy mark command names are
normalized on load without rewriting the user's configuration.

## Principles

- Direct keys operate on the document: motions, search, zoom, rotation and marks.
- Space is the leader for application-wide tools, file management and lists.
- Native shortcuts supplement leader bindings where their meaning is standard.
- Text inputs own typing and navigation. Leader sequences never eat query spaces.
- Prefix conflicts are rejected, including after macOS/Linux modifier mapping.

## Findings and Decisions

| Area | Assessment | Decision |
| --- | --- | --- |
| `h j k l`, `gg`, `G`, `/ ? n N`, `y` | Strong Vim associations | Keep; horizontal motion only when the active page overflows |
| File tools on `o`, `O`, `Ctrl+o`, `t` | Scattered; Vim uses Ctrl+o for jump-back and t for a character motion | Group under `Space o/r/f/n` |
| Toolbar on Cmd/Ctrl+s | Widely understood as Save, especially once annotations exist | Use `Space u`; no save shortcut pretends to save PDF annotations |
| Settings | Native Cmd/Ctrl+comma is familiar | Keep it and add `Space c` |
| Closing a window | Ctrl+q suggests quitting the whole application | Use `q` as requested, `Space q`, and native Cmd/Ctrl+w for this window |
| Lists | TOC already uses a leader | `Space t/m/h` for contents, marks and highlights |
| Fit commands | One mnemonic prefix without an immediate-key conflict | `zw` width, `zh` height, `zz` align and fit height |
| Page layout | A view tool on the common leader | `Space d` toggles double-page view; `d` remains the deletion prefix |
| Theme | A view tool on the common leader | `Space T` toggles light/dark; lowercase `Space t` remains TOC |
| Highlights | Direct creation, leader-based discovery | `H` highlights selection; `Space h` searches document highlights |
| Deletion | One grammar across both groups | `dm<char>` for marks; `dh<number>` then Enter for highlights; both show identifier lists |
| Previous file | Explicitly requested, independent of window focus | Keep `Space Tab` |
| Browser and path | Existing leader bindings are clear enough | Keep `Space b/p` |
| Global marks | One concept, always global | `m<char>`, backtick + character, and `Space m` or `M` for the list |

## Deliberate Differences from Vim

- Ctrl+d/u move by exactly one PDF page, not half a screen, as requested.
- Ctrl+g opens a page-number prompt rather than showing file information.
  Numeric `42G` would be a useful future addition, but is not implemented.
- `zw`/`zh`/`zz` are PDF fit operations. Immediate `z` is unbound because it
  would conflict with the family prefix. The former `_`/`|` defaults are removed.
- `H` highlights selected text rather than moving to the top of the viewport.
- `r`/`R` rotate the view; no text is replaced or edited.
- `M` lists global marks rather than moving to the middle of the screen.
- `dm` and `dh` delete saved marks and highlights, not text motions. Highlight
  numbers require Enter because their stable IDs can contain multiple digits.

These differences are documented, not silently changed. PDF reading conventions
and the agreed workflow take precedence over literal Vim behavior.

## Picker Navigation

Up/Down select results; Up begins query history only when the first result is
already selected, or there are no results. Once in history, Up/Down browse until
the original draft is restored. Ctrl+n/p or Ctrl+j/k always select results.
Enter activates, Escape cancels, and Alt+Up moves to the parent directory.
TOC, mark and highlight lists do not share file-query history.

See the [full key table](GUIDE.md#keyboard) and [editable defaults](../config/default.toml).

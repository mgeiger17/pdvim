# Shortcut Review

The default bindings and the existing user-config merge behavior were reviewed
together. The goal is a coherent PDF reader, not exact Vim emulation. Explicit
user settings continue to override defaults; no personal configuration is migrated
automatically.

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
| Lists | TOC already uses a leader | `Space t/m/h` for contents, bookmarks and highlights |
| Highlights | Keep creation, discovery and deletion distinct | `Space a` (annotate), `Space h` (highlights), `Space d h` (delete highlight) |
| Previous file | Explicitly requested, independent of window focus | Keep `Space Tab` |
| Browser and path | Existing leader bindings are clear enough | Keep `Space b/p` |
| Global marks | Familiar two-key mark/goto flow | Keep `m<char>`, backtick + character, `M`, and `db<char>` |

## Deliberate Differences from Vim

- Ctrl+d/u move by exactly one PDF page, not half a screen, as requested.
- Ctrl+g opens a page-number prompt rather than showing file information.
  Numeric `42G` would be a useful future addition, but is not implemented.
- `_` and `|` mean fit width and height. These are requested PDF-specific keys.
- `z` aligns and fits height. A `zw`/`zh`/`zz` family could be more mnemonic,
  but it cannot coexist with immediate `z` because that creates a prefix conflict.
- `r`/`R` rotate the view; no text is replaced or edited.
- `M` lists global bookmarks rather than moving to the middle of the screen.
- `db` deletes a bookmark after a character, not a backward word. Changing it
  to `dm` would be more consistent with `m`, but the requested binding is retained.

These differences are documented, not silently changed. PDF reading conventions
and the agreed workflow take precedence over literal Vim behavior.

## Picker Navigation

Up/Down select results; Up begins query history only when the first result is
already selected, or there are no results. Once in history, Up/Down browse until
the original draft is restored. Ctrl+n/p or Ctrl+j/k always select results.
Enter activates, Escape cancels, and Alt+Up moves to the parent directory.
TOC, bookmark and highlight lists do not share file-query history.

See the [full key table](GUIDE.md#keyboard) and [editable defaults](../config/default.toml).

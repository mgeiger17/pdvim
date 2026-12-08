# pdvim

A focused, keyboard-first PDF reader in Rust for macOS and Linux.

pdvim is **not a Sioyek clone** and does not aim for feature parity. It started
as a deliberately small MVP for a particular reading workflow, with some
choices made differently: an integrated fuzzy PDF finder starting at your home
directory, a shortcut back to the previous file, centered pages, and a consistent
Space-leader pattern for application-wide tools.

Pages stay centered while they fit the window. Zoom beyond the available width
to pan with `h`/`l`. The interface is quiet and terminal-inspired, with an optional
toolbar, sharp HiDPI rendering and automatic reload when a PDF changes.

## Quick Start

Requires Rust 1.88+, a C compiler, `curl`, and `tar`.

```sh
git clone https://github.com/mgeiger17/pdvim.git
cd pdvim
sh scripts/fetch-pdfium.sh
cargo run --release -- /path/to/document.pdf
```

With no file argument, the PDF finder opens immediately. For native dependencies,
macOS app packaging and Arch Linux installation with `makepkg -si`, see the
[installation guide](docs/GUIDE.md#build-and-run).

## Essential Keys

Space is the leader for global tools; reading motions remain direct.

| Keys | Action |
| --- | --- |
| `j` / `k`, `h` / `l` | Scroll vertically; pan when the page is too wide |
| `gg` / `G`, `Ctrl+g` | Start / end; go to a page |
| `/` / `?`, `n` / `N` | Search and move between matches |
| `+` / `-`, `zw` / `zh` / `zz` | Zoom; fit width / height / align page |
| `Space f` / `Space r` | Find PDFs under home / recent files |
| `Space Tab` | Switch to the previous file in this window |
| `Space o` / `Space n` | File explorer / new independent window |
| `Space t` / `Space m` | Table of contents / global marks |
| `Space d` | Toggle double-page view (portrait, rotation locked) |
| `Space T` | Toggle light/dark theme, including PDF margins |
| `H` / `Space h` | Highlight selected text / search document highlights |
| `dm` / `dh` | Delete a mark / highlight using the displayed identifiers |
| `Space c` / `Space u` | Edit configuration / toggle toolbar |
| `:` | Search all commands by name |
| `q` | Close this window |

Search roots, exclusions, colors and bindings live in
`~/.config/pdvim/config.toml` (`$XDG_CONFIG_HOME` is respected).
Existing explicit bindings are preserved; the guide explains how to adopt the
new leader defaults. Highlights are saved locally per document, not written into
the PDF. Mouse navigation and text selection are supported too.

Full details: [user guide](docs/GUIDE.md),
[shortcut rationale](docs/KEYBINDINGS.md), [default config](config/default.toml).

## A Huge Thank You to Sioyek

**This project would not exist without [Sioyek](https://sioyek.info/).**
Its keyboard-first reading experience is the central inspiration. A huge thank
you to its creator, contributors and community. Please explore and support
[Sioyek](https://github.com/ahrm/sioyek); pdvim is an independent project, not an
affiliated release or a replacement for its broader feature set.

## Development

```sh
cargo test --locked -- --include-ignored
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --all --check
```

Tests require the PDFium library downloaded above. See [requirements](docs/REQUIREMENTS.md)
and [UI design](docs/UI.md) for scope and architecture. Licensed under [MIT](LICENSE).

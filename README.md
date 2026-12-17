<p align="center"><img src="assets/logo.svg" alt="michi-editor" width="112"></p>

<h1 align="center">michi-editor</h1>

<p align="center">A light plain-text editor for configuration files and Markdown.</p>

<p align="center">
  <a href="https://github.com/michilinux/michi-editor/releases"><img alt="Release" src="https://img.shields.io/github/v/release/michilinux/michi-editor?include_prereleases&style=flat-square&labelColor=282828&color=FF9F43"></a>
  <a href="https://github.com/michilinux/michi-editor/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/michilinux/michi-editor/ci.yml?style=flat-square&labelColor=282828&label=CI"></a>
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3A3A3A?style=flat-square&labelColor=282828">
  <img alt="Rust 1.88 or newer" src="https://img.shields.io/badge/rust-1.88%2B-3A3A3A?style=flat-square&labelColor=282828&logo=rust&logoColor=white">
</p>

michi-editor edits configuration files (INI/CONF, TOML, JSON, YAML) and Markdown. It is made for Michi Linux, has a
flat look and is themed with Michi Carbonfox, dark and light. It draws on the CPU, so it needs no GPU drivers, and it
uses little memory (see below).

<p align="center">
  <img src="assets/screenshots/dark.png" width="48%" alt="michi-editor, dark theme">
  <img src="assets/screenshots/light.png" width="48%" alt="michi-editor, light theme">
</p>

<p align="center">
  <img src="assets/screenshots/palette.png" width="70%" alt="michi-editor, command palette open">
</p>

## Resource use

Measured with the release build on Fedora, with the window open and idle, six seconds after the start:

| File | Memory | CPU while idle |
|---|---|---|
| A small file | about 23 MB | none (0 in 5 seconds) |
| 50,000 lines | about 27 MB | none (0 in 5 seconds) |

The binary is 8.8 MB. The text area draws only the rows in view, so a large file costs about as much as a small one.
The section on large files explains how.

## Features

- Interface in English (default) or Spanish: the system's language, or chosen in the palette
- Tabs, with a dialog before closing unsaved work
- Right-click menu over the text: undo, redo, cut, copy, paste, delete and select all
- Syntax highlighting for INI/CONF, TOML, JSON, YAML and Markdown, picked from the file name
- Find and replace (one match or all), with undo
- Line numbers and word wrap, each toggled on its own
- Command palette to reach every command and to pick the syntax, the encoding and the theme
- Encoding detection (UTF-8, UTF-16, legacy code pages) with re-open and save as another encoding; line
  endings (LF/CRLF) and byte order marks survive a round trip
- Atomic saves: a failed write never leaves a half-written file
- Input methods (IME), wide characters (CJK) and tabs are measured in screen columns
- Binary files open read-only and cannot be written back

## Keys

| Key | Action |
|---|---|
| `Ctrl+Shift+P`, `F1` | Command palette |
| `Ctrl+O` / `Ctrl+N` | Open / new tab |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / save as |
| `Ctrl+W` | Close tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+F` / `Ctrl+H` | Find / find and replace |
| `Ctrl+Z` / `Ctrl+Y`, `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+A`, `Ctrl+C`, `Ctrl+X`, `Ctrl+V` | Select all, copy, cut, paste |
| `Ctrl+K` | Change syntax |
| `Ctrl+L` | Show or hide line numbers |
| `Alt+Z` | Toggle word wrap |
| `Alt+T` | Change theme |
| `Tab` | Insert four spaces |

## Large files

The text area is a custom widget (`src/ui/code_view`) that lays out and draws only the rows near the viewport,
so memory follows the window and not the file. Opening a 50,000-line file takes about 26 MB and 0.1 s, against
757 MB and 2.6 s with iced's stock `text_editor`. Highlighting, wrapping and the undo history are incremental
too. One limit: a single line of a megabyte is heavy without word wrap (about 300 MB); turn wrap on (`Alt+Z`).

## Build

    cargo build --release
    just install    # to ~/.local

Other recipes: `just run`, `just dev`, `just test`, `just fmt`, `just lint`, `just check` (lint and tests).

## Install

From the [releases](https://github.com/michilinux/michi-editor/releases) page, as an RPM, a deb, an AppImage or a
tarball. Or with the installer, which checks the download against `SHA256SUMS` before it copies anything:

    curl -fsSL https://github.com/michilinux/michi-editor/releases/latest/download/install.sh | sh

It installs under `~/.local`. For the whole system: `... | sudo sh -s -- --prefix /usr/local`. To remove what it
installed, run the same command with `-s -- --uninstall` (and the same `--prefix`).

## Settings

Kept in `$XDG_CONFIG_HOME/michi-editor/config.toml` (or `~/.config/michi-editor/config.toml`) as plain
`key = "value"` lines:

    theme = "dark"          # or "light"
    font = "Fira Code"      # the text; any installed monospace family
    language = "en"         # or "es"; without it, the system's language

The Michi Linux identity defines the fonts: Ubuntu for the interface and Fira Code for the text. Both are looked up by
name through fontconfig and nothing is bundled. Install Fira Code first; on Fedora it is `fira-code-fonts`. Without
it, the text uses the system's monospace font.

## Translating

The interface's text is in `src/i18n.rs`. How to add a language, step by step, is in [TRANSLATING.md](TRANSLATING.md).

## Behaviour worth knowing

- The cursor cannot go to an empty line after a file's final newline; the newline is kept when you save.
- Replace all that removes the final newline gets it back on save.
- One window per user: a launch while the editor runs hands its files to that window as new tabs and exits.
  `michi-editor --new-window FILE` opens a separate window instead.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md): how to build and check a change, and where things are.

## License

MIT. The full text is in [LICENSE](LICENSE).

# Changelog

## Unreleased

## 0.2.0 - 2026-12-17

- Packaging: the application id is now `com.michilinux.MichiEditor`, after the michilinux.com domain. The desktop entry, the metainfo file and the icons take the new name.
- The text uses Fira Code instead of Hack. Fira Code must be installed; without it the text uses the system's monospace font.
- The interface follows the Michi UI Guidelines: floating pill tabs, a rounded command palette with an orange selection bar and keycap shortcuts, rounded About and unsaved-changes dialogs, and a compact status bar without separators. Tabs, the find bar, the context menu and the command palette use line icons.

## 0.1.0 - 2026-12-11

- Closing a tab with unsaved changes asks in a dialog over the editor: save, discard or cancel.
- A right press over the text opens a menu with undo, redo, cut, copy, paste, delete and select all. The items that cannot act now are greyed out.
- A second launch opens its files as tabs in the running window; `--new-window` opens a separate one.
- The text area is a new widget that draws only the visible rows: 50,000 lines take 26 MB and 0.1 s to open instead of 757 MB and 2.6 s.
- Word wrap and line numbers are drawn by the widget; wrapping measures wide characters and tabs in columns; the cursor stays on the row you mean at a wrap break.
- Input method (IME) composition is shown at the cursor and undone one composition at a time.
- The status line counts characters, not bytes.
- The interface is in English by default, or in Spanish: it follows the system's language, or the choice made with "Change language…" in the palette.
- The interface uses Ubuntu and the text uses Hack, the fonts the Michi Linux identity defines. Hack must be installed; without it the text uses the system's monospace font.
- Text is one step larger: 15 px in the editor, and one pixel more in the interface.
- With Num Lock on, a numpad key types its digit instead of moving the cursor.
- The command palette opens with F1 or Ctrl+Shift+P. Its lists are in alphabetical order, and its shortcuts are dimmer than its entries.
- In the dark theme, secondary text is dimmer: it is #A8A8AA, not #DFDFE0.
- Releases come as an RPM, a deb, an AppImage and a tarball for x86_64, with `SHA256SUMS`. `install.sh` installs the tarball without a package manager, after checking it against `SHA256SUMS`.
- Tabs, highlighting for INI/TOML/JSON/YAML/Markdown, find and replace, command palette, Michi Carbonfox themes.

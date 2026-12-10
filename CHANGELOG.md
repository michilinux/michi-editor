# Changelog

## Unreleased

- The text area is a new widget that draws only the visible rows: 50,000 lines take 26 MB and 0.1 s to open instead of 757 MB and 2.6 s.
- Word wrap and line numbers are drawn by the widget; wrapping measures wide characters and tabs in columns; the cursor stays on the row you mean at a wrap break.
- Input method (IME) composition is shown at the cursor and undone one composition at a time.
- The status line counts characters, not bytes.
- First release: tabs, highlighting for INI/TOML/JSON/YAML/Markdown, find and replace, command palette, Michi Carbonfox themes.

# Contributing to michi-editor

Thank you for helping. michi-editor is meant to stay small and light, so a change is welcome when it keeps it that way.

Report bugs and ask questions in the [issues](https://github.com/michilinux/michi-editor/issues).

## Build and check

You need Rust (edition 2024) and [`just`](https://github.com/casey/just).

    just build     # release build
    just run       # run the editor from this checkout
    just check     # formatting, clippy with warnings as errors, and the tests

Run `just check` before you send a change.

## Where things are

- `src/app.rs`: the application state, its messages and the view
- `src/ui/`: the pieces of the interface (tab bar, palette, dialogs, status bar, theme)
- `src/ui/code_view/`: the text area: the widget, the document, undo and redo, wrapping and highlighting
- `src/i18n.rs`: every fixed text, in English and Spanish
- `dist/`: packaging for the tarball, deb, RPM, AppImage and the installer

## Making a change

- Keep one change per commit, with a [conventional commit](https://www.conventionalcommits.org) subject, such as `feat:`, `fix:` or `docs:`.
- Add a test for a change in behaviour.
- Add a line under `## Unreleased` in `CHANGELOG.md` for anything the user sees.
- Put new text in both English and Spanish in `src/i18n.rs`. [TRANSLATING.md](TRANSLATING.md) explains how.
- Do not add a dependency for something the standard library or the existing code already does.

## License

michi-editor is released under the MIT license ([LICENSE](LICENSE)). By contributing, you agree that your change is released under the same license.

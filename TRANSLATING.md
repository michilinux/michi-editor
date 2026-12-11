# Translating michi-editor

The interface is in English and in Spanish. English is the default. Adding a language touches one file,
`src/i18n.rs`, and the compiler lists every place you still have to fill in.

## How the language is chosen

1. `language = "es"` in `config.toml`, if the file sets one.
2. Otherwise the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is set decides, if the editor has its language.
3. Otherwise English.

The command palette has `Change language…`. The choice it saves wins over the system's.

## Where the text lives

Everything the interface shows lives in `src/i18n.rs`:

- `enum Key`: one variant per fixed text, such as `Save` or `TypeCommand`.
- `fn text(lang, key)`: each arm holds the English and the Spanish texts side by side, so a key without
  one of them does not compile.
- Texts with values have a function of their own: `replaced`, `cannot_open`, `cannot_save`,
  `cannot_reopen`, `settings_not_saved`, `cannot_encode`, `unsaved_changes` and `version`. Keep their arguments in the same
  order, and put the value where the target language reads naturally.

Do not translate keyboard shortcuts, file format names (TOML, JSON, ...), syntax names or encoding names.

Keep palette entries short. They have to fit the palette's width.

## Adding a language

Example: French (`fr`).

1. In `src/i18n.rs`, add `Fr` to `enum Lang`.
2. `Lang::ALL` lists the languages in the order the palette shows them. Add `Lang::Fr`, and in `name()`
   return its name in its own words: `Français`.
3. `from_locale`: `"fr" => Some(Lang::Fr)`. `from_code`: `"fr" => Some(Lang::Fr)`. `code()`: `Lang::Fr => "fr"`.
4. `text()` and each function with a `match`: add the French arm. The compiler reports each one missing.
5. Add a test next to `the_interface_has_both_languages`, with a few French strings and one value function.
6. Run `cargo test` and `cargo clippy --all-targets -- -D warnings`.
7. Check it in the app: `LANG=fr_FR.UTF-8 target/release/michi-editor`, then `Ctrl+Shift+P`.

Until a language is in the list, a system set to it gets English.

## Not in the table

The status line's `Ln` and `Col` are the same abbreviations in both languages, so they stay in
`src/ui/statusbar.rs`. If a language needs other words, move them into `Key` the same way.

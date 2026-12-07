# michi-editor

A light, fast plain-text editor for configuration files (INI/CONF, TOML, JSON, YAML) and Markdown, for Michi Linux.
Flat look, themed with Michi Carbonfox (dark and light). It draws on the CPU, so it needs no GPU drivers.

- Tabs, syntax highlighting, find and replace, line wrap, line numbers
- Command palette (`Ctrl+P`), encoding detection, atomic saves

## Build

    cargo build --release
    just install    # to ~/.local

## License

MIT

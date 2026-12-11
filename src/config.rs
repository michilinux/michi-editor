use std::io;
use std::path::{Path, PathBuf};

use crate::i18n::Lang;
use crate::ui::theme::Variant;

/// The few settings kept between runs, in `~/.config/michi-editor/config.toml` as plain
/// `key = "value"` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub theme: Variant,
    /// A font family name; `None` is the system's monospace font.
    pub font: Option<String>,
    /// The interface's language; `None` follows the system's.
    pub language: Option<Lang>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            theme: Variant::Dark,
            font: None,
            language: None,
        }
    }
}

pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("michi-editor").join("config.toml"))
}

/// Unknown or invalid lines are ignored, so a hand-edited file can never stop the editor opening.
pub fn parse(text: &str) -> Config {
    let mut config = Config::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "theme" if value == "light" => config.theme = Variant::Light,
            "theme" if value == "dark" => config.theme = Variant::Dark,
            "font" => config.font = Some(value.to_string()).filter(|f| !f.is_empty()),
            "language" => config.language = Lang::from_code(value),
            _ => {}
        }
    }
    config
}

pub fn render(config: &Config) -> String {
    let theme = if config.theme == Variant::Light {
        "light"
    } else {
        "dark"
    };
    let mut text = format!("theme = \"{theme}\"\n");
    if let Some(font) = &config.font {
        text.push_str(&format!("font = \"{font}\"\n"));
    }
    if let Some(lang) = config.language {
        text.push_str(&format!("language = \"{}\"\n", lang.code()));
    }
    text
}

pub fn load() -> Config {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map_or_else(Config::default, |t| parse(&t))
}

pub fn save(path: &Path, config: &Config) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::files::write_atomic(path, render(config).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_is_kept_when_it_is_set() {
        let config = parse("language = \"es\"\n");
        assert_eq!(config.language, Some(Lang::Es));
        assert!(render(&config).contains("language = \"es\""));
    }

    #[test]
    fn without_a_language_the_system_decides() {
        assert_eq!(parse("theme = \"light\"\n").language, None);
        assert!(!render(&Config::default()).contains("language"));
    }

    #[test]
    fn an_unknown_language_is_ignored() {
        assert_eq!(parse("language = \"fr\"\n").language, None);
    }

    #[test]
    fn garbage_gives_defaults() {
        assert_eq!(parse("\u{0}\u{1}not a config\n= = =\ntheme\n[x]"), Config::default());
    }

    #[test]
    fn empty_text_gives_defaults() {
        assert_eq!(parse(""), Config::default());
    }

    #[test]
    fn roundtrip_theme_and_font() {
        let config = Config {
            language: None,
            theme: Variant::Light,
            font: Some("JetBrains Mono".into()),
        };
        assert_eq!(parse(&render(&config)), config);
    }

    #[test]
    fn unknown_keys_comments_and_bad_values_are_ignored() {
        let text = "# my settings\nsize = 14\ntheme = \"purple\"\nfont = \"Fira Code\"\n";
        assert_eq!(
            parse(text),
            Config {
                language: None,
                theme: Variant::Dark,
                font: Some("Fira Code".into())
            }
        );
    }

    #[test]
    fn quotes_are_optional_and_spaces_around_equals_do_not_matter() {
        assert_eq!(parse("theme=light").theme, Variant::Light);
        assert_eq!(parse("  theme   =   \"light\"  ").theme, Variant::Light);
    }

    #[test]
    fn saving_creates_the_directory_and_loads_back() {
        let dir = std::env::temp_dir().join(format!("michi-editor-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("nested").join("config.toml");
        let config = Config {
            theme: Variant::Light,
            font: None,
            language: None,
        };
        save(&file, &config).unwrap();
        assert_eq!(parse(&std::fs::read_to_string(&file).unwrap()), config);
    }

    #[test]
    fn an_empty_font_means_the_default() {
        assert_eq!(parse("font = \"\"").font, None);
    }
}

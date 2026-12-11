//! The interface's language: English, or Spanish. The system's locale picks one when the config does
//! not, and anything that is not Spanish is English.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    /// Every language the editor has, in the order the palette lists them.
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Es];

    /// The language's own name for itself, so it can be found whatever language is current.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Es => "Español",
        }
    }

    /// The language a locale name such as `es_ES.UTF-8` or `en_US` is in, if the editor has one.
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let language = locale.split(['_', '.', '@']).next().unwrap_or("");
        match language {
            "es" => Some(Lang::Es),
            "en" => Some(Lang::En),
            _ => None,
        }
    }

    /// The language the environment asks for: `LC_ALL`, then `LC_MESSAGES`, then `LANG`, the first one
    /// that is set. English when none of them names a language the editor has.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Lang {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| var(name).filter(|v| !v.is_empty()))
            .and_then(|locale| Lang::from_locale(&locale))
            .unwrap_or(Lang::En)
    }

    /// The language of this session, from the environment.
    pub fn system() -> Lang {
        Lang::from_env(|name| std::env::var(name).ok())
    }

    /// The code the config file keeps: `en` or `es`.
    pub fn from_code(code: &str) -> Option<Lang> {
        match code {
            "en" => Some(Lang::En),
            "es" => Some(Lang::Es),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }
}

/// Every text the interface shows on its own. A key without a translation is a compile error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Untitled,
    BinaryReadOnly,
    Save,
    Discard,
    Cancel,
    Find,
    Replace,
    All,
    Palette,
    ReadOnly,
    TypeCommand,
    NoResults,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
    Dark,
    Light,
    OpenFile,
    SaveAsCommand,
    FindCommand,
    ReplaceCommand,
    ChangeTheme,
    ToggleWrap,
    ChangeSyntax,
    ReopenEncoding,
    SaveEncoding,
    ChangeLanguage,
    AboutCommand,
    SaveBeforeReopen,
    Close,
    Tagline,
    Formats,
    License,
}

pub fn text(lang: Lang, key: Key) -> &'static str {
    use Key::*;
    let (en, es) = match key {
        Untitled => ("Untitled", "sin título"),
        BinaryReadOnly => (
            "Binary file: read only, cannot save",
            "Archivo binario en solo lectura: no se puede guardar",
        ),
        Save => ("Save", "Guardar"),
        Discard => ("Discard", "Descartar"),
        Cancel => ("Cancel", "Cancelar"),
        Find => ("Find", "Buscar"),
        Replace => ("Replace", "Reemplazar"),
        All => ("All", "Todo"),
        Palette => ("Palette (Ctrl+Shift+P)", "Paleta (Ctrl+Shift+P)"),
        ReadOnly => ("read only", "solo lectura"),
        TypeCommand => ("Type a command…", "Escribe una acción…"),
        NoResults => ("No results", "Sin resultados"),
        Undo => ("Undo", "Deshacer"),
        Redo => ("Redo", "Rehacer"),
        Cut => ("Cut", "Cortar"),
        Copy => ("Copy", "Copiar"),
        Paste => ("Paste", "Pegar"),
        Delete => ("Delete", "Eliminar"),
        SelectAll => ("Select All", "Seleccionar todo"),
        Dark => ("Dark", "Oscuro"),
        Light => ("Light", "Claro"),
        OpenFile => ("Open file…", "Abrir archivo…"),
        SaveAsCommand => ("Save as…", "Guardar como…"),
        FindCommand => ("Find…", "Buscar…"),
        ReplaceCommand => ("Find and replace…", "Buscar y reemplazar…"),
        ChangeTheme => ("Change theme", "Cambiar tema"),
        ToggleWrap => ("Toggle word wrap", "Activar o desactivar el ajuste de línea"),
        ChangeSyntax => ("Change syntax", "Cambiar sintaxis"),
        ReopenEncoding => ("Reopen with another encoding…", "Reabrir con otra codificación…"),
        SaveEncoding => ("Save with another encoding…", "Guardar con otra codificación…"),
        ChangeLanguage => ("Change language…", "Cambiar idioma…"),
        AboutCommand => ("About michi-editor…", "Acerca de michi-editor…"),
        SaveBeforeReopen => (
            "Save or discard your changes before reopening",
            "Guarda o descarta los cambios antes de reabrir",
        ),
        Close => ("Close", "Cerrar"),
        Tagline => (
            "A light, quiet plain-text editor for Michi Linux.",
            "Editor de texto plano, ligero y sin ruido, para Michi Linux.",
        ),
        Formats => (
            "Configuration files (INI/CONF, TOML, JSON, YAML) and Markdown.",
            "Archivos de configuración (INI/CONF, TOML, JSON, YAML) y Markdown.",
        ),
        License => ("MIT license", "Licencia MIT"),
    };
    match lang {
        Lang::En => en,
        Lang::Es => es,
    }
}

/// `count` replacements, in the number that agrees with it.
pub fn replaced(lang: Lang, count: usize) -> String {
    match (lang, count) {
        (Lang::En, 1) => "1 replacement".into(),
        (Lang::En, n) => format!("{n} replacements"),
        (Lang::Es, 1) => "1 reemplazo".into(),
        (Lang::Es, n) => format!("{n} reemplazos"),
    }
}

pub fn cannot_open(lang: Lang, path: &str, cause: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("Could not open {path}: {cause}"),
        Lang::Es => format!("No se pudo abrir {path}: {cause}"),
    }
}

/// The question asked before a tab with unsaved changes is closed.
pub fn unsaved_changes(lang: Lang, name: &str) -> String {
    match lang {
        Lang::En => format!("Save the changes to {name} before closing?"),
        Lang::Es => format!("¿Guardar los cambios de {name} antes de cerrar?"),
    }
}

pub fn cannot_save(lang: Lang, path: &str, cause: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("Could not save {path}: {cause}"),
        Lang::Es => format!("No se pudo guardar {path}: {cause}"),
    }
}

pub fn cannot_reopen(lang: Lang, cause: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("Could not reopen: {cause}"),
        Lang::Es => format!("No se pudo reabrir: {cause}"),
    }
}

pub fn settings_not_saved(lang: Lang, cause: impl std::fmt::Display) -> String {
    match lang {
        Lang::En => format!("Could not save the settings: {cause}"),
        Lang::Es => format!("No se pudo guardar la configuración: {cause}"),
    }
}

/// An encoding that cannot hold some characters of the text, and which of them.
pub fn cannot_encode(lang: Lang, encoding: &str, chars: &str) -> String {
    match lang {
        Lang::En => format!("{encoding} cannot encode: {chars}"),
        Lang::Es => format!("{encoding} no admite: {chars}"),
    }
}

pub fn version(lang: Lang, number: &str) -> String {
    match lang {
        Lang::En => format!("Version {number}"),
        Lang::Es => format!("Versión {number}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name| owned.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    #[test]
    fn a_spanish_locale_is_spanish_whatever_its_region_or_encoding() {
        assert_eq!(Lang::from_locale("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(Lang::from_locale("es_MX"), Some(Lang::Es));
        assert_eq!(Lang::from_locale("es"), Some(Lang::Es));
        assert_eq!(Lang::from_locale("es_ES@euro"), Some(Lang::Es));
    }

    #[test]
    fn an_english_locale_is_english_and_other_languages_have_no_match() {
        assert_eq!(Lang::from_locale("en_US.UTF-8"), Some(Lang::En));
        assert_eq!(Lang::from_locale("C"), None);
        assert_eq!(Lang::from_locale("fr_FR.UTF-8"), None);
        assert_eq!(
            Lang::from_locale("estonian"),
            None,
            "a prefix of a longer word is not Spanish"
        );
    }

    #[test]
    fn the_system_language_comes_from_the_first_locale_variable_that_is_set() {
        assert_eq!(Lang::from_env(env(&[("LANG", "es_ES.UTF-8")])), Lang::Es);
        assert_eq!(
            Lang::from_env(env(&[("LANG", "es_ES.UTF-8"), ("LC_MESSAGES", "en_US")])),
            Lang::En
        );
        assert_eq!(
            Lang::from_env(env(&[("LANG", "en_US"), ("LC_MESSAGES", "es_ES"), ("LC_ALL", "es_ES")])),
            Lang::Es
        );
    }

    #[test]
    fn an_empty_variable_is_not_set() {
        assert_eq!(Lang::from_env(env(&[("LC_ALL", ""), ("LANG", "es_ES")])), Lang::Es);
    }

    #[test]
    fn english_is_the_default_when_nothing_names_a_known_language() {
        assert_eq!(Lang::from_env(env(&[])), Lang::En);
        assert_eq!(Lang::from_env(env(&[("LANG", "fr_FR.UTF-8")])), Lang::En);
        assert_eq!(Lang::from_env(env(&[("LANG", "C")])), Lang::En);
    }

    #[test]
    fn the_config_codes_round_trip() {
        assert_eq!(Lang::from_code("es"), Some(Lang::Es));
        assert_eq!(Lang::from_code("en"), Some(Lang::En));
        assert_eq!(Lang::from_code("fr"), None);
        assert_eq!(Lang::Es.code(), "es");
        assert_eq!(Lang::from_code(Lang::En.code()), Some(Lang::En));
    }

    #[test]
    fn the_interface_has_both_languages() {
        assert_eq!(text(Lang::En, Key::Save), "Save");
        assert_eq!(text(Lang::Es, Key::Save), "Guardar");
        assert_eq!(text(Lang::En, Key::TypeCommand), "Type a command…");
        assert_eq!(text(Lang::Es, Key::TypeCommand), "Escribe una acción…");
        assert_eq!(text(Lang::En, Key::Untitled), "Untitled");
        assert_eq!(text(Lang::Es, Key::Untitled), "sin título");
    }

    #[test]
    fn a_count_agrees_with_its_number() {
        assert_eq!(replaced(Lang::En, 1), "1 replacement");
        assert_eq!(replaced(Lang::En, 3), "3 replacements");
        assert_eq!(replaced(Lang::Es, 1), "1 reemplazo");
        assert_eq!(replaced(Lang::Es, 0), "0 reemplazos");
    }

    #[test]
    fn a_failure_names_the_file_and_the_cause() {
        assert_eq!(
            cannot_save(Lang::En, "a.toml", "denied"),
            "Could not save a.toml: denied"
        );
        assert_eq!(
            cannot_save(Lang::Es, "a.toml", "denied"),
            "No se pudo guardar a.toml: denied"
        );
        assert_eq!(cannot_open(Lang::En, "a.toml", "gone"), "Could not open a.toml: gone");
        assert_eq!(cannot_open(Lang::Es, "a.toml", "gone"), "No se pudo abrir a.toml: gone");
        assert_eq!(cannot_reopen(Lang::En, "gone"), "Could not reopen: gone");
        assert_eq!(cannot_reopen(Lang::Es, "gone"), "No se pudo reabrir: gone");
        assert_eq!(
            settings_not_saved(Lang::En, "full"),
            "Could not save the settings: full"
        );
        assert_eq!(
            settings_not_saved(Lang::Es, "full"),
            "No se pudo guardar la configuración: full"
        );
    }

    #[test]
    fn an_encoding_that_cannot_hold_the_text_says_which_characters() {
        assert_eq!(
            cannot_encode(Lang::En, "ISO-8859-2", "€"),
            "ISO-8859-2 cannot encode: €"
        );
        assert_eq!(cannot_encode(Lang::Es, "ISO-8859-2", "€"), "ISO-8859-2 no admite: €");
    }

    #[test]
    fn the_version_line_keeps_the_number() {
        assert_eq!(version(Lang::En, "0.1.0"), "Version 0.1.0");
        assert_eq!(version(Lang::Es, "0.1.0"), "Versión 0.1.0");
    }

    #[test]
    fn every_language_is_named_in_its_own_words_and_listed_once() {
        assert_eq!(Lang::En.name(), "English");
        assert_eq!(Lang::Es.name(), "Español");
        assert_eq!(Lang::ALL, [Lang::En, Lang::Es]);
    }
}

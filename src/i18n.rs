//! The interface's language: English, or Spanish. The system's locale picks one when the config does
//! not, and anything that is not Spanish is English.

// the rest of the editor reads it in the next commit
#![allow(dead_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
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
        assert_eq!(Lang::from_locale("estonian"), None, "a prefix of a longer word is not Spanish");
    }

    #[test]
    fn the_system_language_comes_from_the_first_locale_variable_that_is_set() {
        assert_eq!(Lang::from_env(env(&[("LANG", "es_ES.UTF-8")])), Lang::Es);
        assert_eq!(Lang::from_env(env(&[("LANG", "es_ES.UTF-8"), ("LC_MESSAGES", "en_US")])), Lang::En);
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
}

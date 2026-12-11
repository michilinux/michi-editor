use crate::i18n::{Key, Lang, text};
use encoding_rs::{
    BIG5, EUC_JP, EUC_KR, Encoding, GBK, ISO_8859_2, ISO_8859_15, KOI8_R, SHIFT_JIS, UTF_8, UTF_16BE, UTF_16LE,
    WINDOWS_1250, WINDOWS_1251, WINDOWS_1252,
};

/// What a palette entry stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    SaveAs,
    Find,
    Replace,
    ChangeTheme,
    ToggleWrap,
    ChangeSyntax,
    ReopenWithEncoding,
    SaveWithEncoding,
    ChangeLanguage,
    About,
}

impl Command {
    pub const ALL: [Command; 11] = [
        Command::Open,
        Command::SaveAs,
        Command::Find,
        Command::Replace,
        Command::ChangeTheme,
        Command::ToggleWrap,
        Command::ChangeSyntax,
        Command::ReopenWithEncoding,
        Command::SaveWithEncoding,
        Command::ChangeLanguage,
        Command::About,
    ];

    /// The key combination that runs the command, if it has one.
    pub fn shortcut(&self) -> Option<&'static str> {
        match self {
            Command::Open => Some("Ctrl+O"),
            Command::SaveAs => Some("Ctrl+Shift+S"),
            Command::Find => Some("Ctrl+F"),
            Command::Replace => Some("Ctrl+H"),
            Command::ChangeTheme => Some("Alt+T"),
            Command::ToggleWrap => Some("Alt+Z"),
            Command::ChangeSyntax => Some("Ctrl+K"),
            Command::ReopenWithEncoding | Command::SaveWithEncoding | Command::ChangeLanguage | Command::About => None,
        }
    }

    pub fn label(&self, lang: Lang) -> &'static str {
        let key = match self {
            Command::Open => Key::OpenFile,
            Command::SaveAs => Key::SaveAsCommand,
            Command::Find => Key::FindCommand,
            Command::Replace => Key::ReplaceCommand,
            Command::ChangeTheme => Key::ChangeTheme,
            Command::ToggleWrap => Key::ToggleWrap,
            Command::ChangeSyntax => Key::ChangeSyntax,
            Command::ReopenWithEncoding => Key::ReopenEncoding,
            Command::SaveWithEncoding => Key::SaveEncoding,
            Command::ChangeLanguage => Key::ChangeLanguage,
            Command::About => Key::AboutCommand,
        };
        text(lang, key)
    }
}

/// The list the palette is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Commands,
    Theme,
    /// English or Español.
    Language,
    Syntax,
    SaveEncoding,
    ReopenEncoding,
    /// What the status bar's encoding label offers: reopen or convert.
    EncodingChoice,
}

pub const ENCODINGS: [&Encoding; 14] = [
    UTF_8,
    UTF_16LE,
    UTF_16BE,
    WINDOWS_1252,
    ISO_8859_15,
    ISO_8859_2,
    WINDOWS_1250,
    WINDOWS_1251,
    KOI8_R,
    SHIFT_JIS,
    EUC_JP,
    EUC_KR,
    GBK,
    BIG5,
];

/// The palette while it is open.
#[derive(Debug, Clone)]
pub struct Open {
    pub query: String,
    pub step: Step,
    /// The language the labels are shown in.
    pub lang: Lang,
    /// Position within the filtered list.
    pub selected: usize,
}

impl Open {
    pub fn new(step: Step, lang: Lang) -> Open {
        Open {
            query: String::new(),
            step,
            lang,
            selected: 0,
        }
    }

    /// Every entry of the current step, before filtering.
    pub fn labels(&self) -> Vec<String> {
        match self.step {
            Step::Commands => Command::ALL.iter().map(|c| c.label(self.lang).to_string()).collect(),
            Step::Theme => vec![
                text(self.lang, Key::Dark).to_string(),
                text(self.lang, Key::Light).to_string(),
            ],
            Step::Language => Lang::ALL.iter().map(|l| l.name().to_string()).collect(),
            Step::Syntax => crate::syntax::Syntax::ALL
                .iter()
                .map(|s| s.name().to_string())
                .collect(),
            Step::EncodingChoice => [Command::ReopenWithEncoding, Command::SaveWithEncoding]
                .iter()
                .map(|c| c.label(self.lang).to_string())
                .collect(),
            Step::SaveEncoding | Step::ReopenEncoding => ENCODINGS.iter().map(|e| e.name().to_string()).collect(),
        }
    }

    /// The entries that match the query, as indices into `labels()`, in alphabetical order of their labels.
    pub fn visible(&self) -> Vec<usize> {
        let labels = self.labels();
        let mut shown = filter(&self.query, &labels);
        shown.sort_by_key(|&i| labels[i].to_lowercase());
        shown
    }
}

/// Indices of the labels that contain `query`, ignoring case, in their original order.
pub fn filter(query: &str, labels: &[String]) -> Vec<usize> {
    let query = query.to_lowercase();
    (0..labels.len())
        .filter(|&i| labels[i].to_lowercase().contains(&query))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_two_commands_share_a_shortcut() {
        let keys: Vec<_> = Command::ALL.iter().filter_map(Command::shortcut).collect();
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(keys.len(), unique.len());
        assert!(keys.len() >= 7);
    }

    use super::*;

    fn labels() -> Vec<String> {
        ["Cambiar tema", "Cambiar sintaxis", "Guardar con otra codificación…"]
            .map(String::from)
            .to_vec()
    }

    #[test]
    fn filter_is_case_insensitive() {
        assert_eq!(filter("SINTAXIS", &labels()), vec![1]);
    }

    #[test]
    fn filter_empty_query_returns_all_in_order() {
        assert_eq!(filter("", &labels()), vec![0, 1, 2]);
    }

    #[test]
    fn filter_no_match_returns_empty() {
        assert!(filter("zzz", &labels()).is_empty());
    }

    #[test]
    fn the_palette_lists_every_command_once() {
        // The match fails to compile when a Command is added without being counted here.
        let counted = |c: Command| match c {
            Command::Open
            | Command::SaveAs
            | Command::Find
            | Command::Replace
            | Command::ChangeTheme
            | Command::ToggleWrap
            | Command::ChangeSyntax
            | Command::ReopenWithEncoding
            | Command::SaveWithEncoding
            | Command::ChangeLanguage
            | Command::About => 1,
        };
        assert_eq!(Command::ALL.iter().map(|&c| counted(c)).sum::<usize>(), 11);
        let mut labels: Vec<_> = Command::ALL.iter().map(|c| c.label(Lang::En)).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), 11);
    }

    #[test]
    fn every_step_lists_its_entries() {
        assert_eq!(Open::new(Step::Commands, Lang::En).labels().len(), Command::ALL.len());
        assert_eq!(Open::new(Step::Syntax, Lang::En).labels().len(), 6);
        assert_eq!(Open::new(Step::SaveEncoding, Lang::En).labels()[0], "UTF-8");
    }

    #[test]
    fn every_list_shows_its_entries_in_alphabetical_order() {
        let steps = [
            Step::Commands,
            Step::Theme,
            Step::Language,
            Step::Syntax,
            Step::EncodingChoice,
            Step::SaveEncoding,
            Step::ReopenEncoding,
        ];
        for lang in [Lang::En, Lang::Es] {
            for step in steps {
                let open = Open::new(step, lang);
                let labels = open.labels();
                let shown = open.visible();
                let names: Vec<String> = shown.iter().map(|&i| labels[i].to_lowercase()).collect();
                let mut sorted = names.clone();
                sorted.sort();
                assert_eq!(names, sorted, "{step:?} in {lang:?}");
                // Each entry once, under its own index, so choosing it still runs the right action.
                let mut indices = shown.clone();
                indices.sort();
                assert_eq!(indices, (0..labels.len()).collect::<Vec<_>>(), "{step:?} in {lang:?}");
            }
        }
    }

    #[test]
    fn visible_applies_the_query() {
        let mut open = Open::new(Step::Syntax, Lang::En);
        open.query = "toml".into();
        assert_eq!(open.visible(), vec![2]);
    }

    #[test]
    fn filter_keeps_the_original_order() {
        assert_eq!(filter("cambiar", &labels()), vec![0, 1]);
    }
}

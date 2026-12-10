use std::ops::Range;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Plain,
    Markdown,
    Toml,
    Json,
    Yaml,
    Ini,
}

impl Syntax {
    pub const ALL: [Syntax; 6] = [
        Syntax::Plain,
        Syntax::Markdown,
        Syntax::Toml,
        Syntax::Json,
        Syntax::Yaml,
        Syntax::Ini,
    ];

    pub fn from_path(path: &Path) -> Syntax {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "md" | "markdown" => Syntax::Markdown,
            "toml" => Syntax::Toml,
            "json" => Syntax::Json,
            "yml" | "yaml" => Syntax::Yaml,
            "ini" | "conf" | "cfg" | "desktop" => Syntax::Ini,
            _ => Syntax::Plain,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Syntax::Plain => "Plain",
            Syntax::Markdown => "Markdown",
            Syntax::Toml => "TOML",
            Syntax::Json => "JSON",
            Syntax::Yaml => "YAML",
            Syntax::Ini => "INI",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Comment,
    String,
    Number,
    Key,
    Heading,
    Punct,
}

/// What a tokenizer carries from one line to the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    mode: Mode,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Normal,
    /// Inside a TOML `"""` or `'''` string; the delimiter that closes it.
    MultilineString(&'static str),
    /// Inside a Markdown fenced code block.
    Fence,
    /// Inside a YAML block scalar whose key was indented this much.
    BlockScalar(usize),
}

/// The coloured spans of one line, in order and without overlap; the rest is plain text.
pub fn tokens(syntax: Syntax, state: &mut State, line: &str) -> Vec<(Range<usize>, Kind)> {
    let mut out = Vec::new();
    match syntax {
        Syntax::Plain => {}
        Syntax::Toml => toml(line, state, false, &mut out),
        Syntax::Ini => toml(line, state, true, &mut out),
        Syntax::Json => json(line, &mut out),
        Syntax::Yaml => yaml(line, state, &mut out),
        Syntax::Markdown => markdown(line, state, &mut out),
    }
    out
}

type Out = Vec<(Range<usize>, Kind)>;

/// End of the quoted string whose opening quote is at `start`; the line's end if it never closes.
fn quoted(line: &str, start: usize, escapes: bool) -> usize {
    let bytes = line.as_bytes();
    let quote = bytes[start];
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if escapes => i += 2,
            b if b == quote => return i + 1,
            _ => i += 1,
        }
    }
    line.len()
}

/// The length in bytes of the character at `i`.
fn char_len(line: &str, i: usize) -> usize {
    line[i..].chars().next().map_or(1, char::len_utf8)
}

fn number_end(line: &str, start: usize) -> usize {
    let rest = &line[start..];
    start
        + rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || "._+-:".contains(c)))
            .unwrap_or(rest.len())
}

fn starts_number(line: &str, i: usize) -> bool {
    let b = line.as_bytes();
    b[i].is_ascii_digit() || (matches!(b[i], b'+' | b'-') && b.get(i + 1).is_some_and(u8::is_ascii_digit))
}

fn toml(line: &str, state: &mut State, ini: bool, out: &mut Out) {
    let mut pos;
    if let Mode::MultilineString(delim) = state.mode {
        match line.find(delim) {
            Some(i) => {
                out.push((0..i + 3, Kind::String));
                state.mode = Mode::Normal;
                pos = i + 3;
            }
            None => {
                if !line.is_empty() {
                    out.push((0..line.len(), Kind::String));
                }
                return;
            }
        }
    } else {
        let t = line.trim_start();
        let indent = line.len() - t.len();
        if t.starts_with('#') || (ini && t.starts_with(';')) {
            out.push((indent..line.len(), Kind::Comment));
            return;
        }
        if t.starts_with('[') {
            out.push((indent..indent + t.trim_end().len(), Kind::Heading));
            return;
        }
        pos = indent;
        if let Some(eq) = t.find('=').filter(|&eq| !t[..eq].contains(['#', '"', '\''])) {
            let key = t[..eq].trim_end();
            if !key.is_empty() {
                out.push((indent..indent + key.len(), Kind::Key));
            }
            out.push((indent + eq..indent + eq + 1, Kind::Punct));
            pos = indent + eq + 1;
        }
    }
    while pos < line.len() {
        let c = line.as_bytes()[pos];
        match c {
            b' ' | b'\t' => pos += 1,
            b'#' => {
                out.push((pos..line.len(), Kind::Comment));
                return;
            }
            b';' if ini => {
                out.push((pos..line.len(), Kind::Comment));
                return;
            }
            b'"' | b'\'' => {
                let delim = if c == b'"' { "\"\"\"" } else { "\'\'\'" };
                if !ini && line[pos..].starts_with(delim) {
                    match line[pos + 3..].find(delim) {
                        Some(j) => {
                            pos += 3 + j + 3;
                            out.push((pos - 3 - j - 3..pos, Kind::String));
                        }
                        None => {
                            out.push((pos..line.len(), Kind::String));
                            state.mode = Mode::MultilineString(delim);
                            return;
                        }
                    }
                } else {
                    let end = quoted(line, pos, c == b'"');
                    out.push((pos..end, Kind::String));
                    pos = end;
                }
            }
            _ if starts_number(line, pos) => {
                let end = number_end(line, pos);
                out.push((pos..end, Kind::Number));
                pos = end;
            }
            _ => pos += char_len(line, pos),
        }
    }
}

fn json(line: &str, out: &mut Out) {
    let mut pos = 0;
    while pos < line.len() {
        let c = line.as_bytes()[pos];
        match c {
            b'"' => {
                let end = quoted(line, pos, true);
                let key = line[end..].trim_start().starts_with(':');
                out.push((pos..end, if key { Kind::Key } else { Kind::String }));
                pos = end;
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                out.push((pos..pos + 1, Kind::Punct));
                pos += 1;
            }
            _ if starts_number(line, pos) => {
                let end = number_end(line, pos);
                out.push((pos..end, Kind::Number));
                pos = end;
            }
            _ => {
                let word = ["true", "false", "null"]
                    .into_iter()
                    .find(|w| line[pos..].starts_with(w));
                match word {
                    Some(w) => {
                        out.push((pos..pos + w.len(), Kind::Number));
                        pos += w.len();
                    }
                    None => pos += char_len(line, pos),
                }
            }
        }
    }
}

fn yaml(line: &str, state: &mut State, out: &mut Out) {
    let t = line.trim_start();
    let indent = line.len() - t.len();
    if let Mode::BlockScalar(key_indent) = state.mode {
        if t.is_empty() {
            return;
        }
        if indent > key_indent {
            out.push((0..line.len(), Kind::String));
            return;
        }
        state.mode = Mode::Normal;
    }
    if t.starts_with('#') {
        out.push((indent..line.len(), Kind::Comment));
        return;
    }
    if t == "---" || t == "..." {
        out.push((indent..line.len(), Kind::Punct));
        return;
    }
    let mut pos = indent;
    while line[pos..].starts_with("- ") {
        out.push((pos..pos + 1, Kind::Punct));
        pos += 2;
    }
    // A key is the text before the first `: ` or trailing `:` outside quotes.
    let mut i = pos;
    let mut key_end = None;
    while i < line.len() {
        match line.as_bytes()[i] {
            b'"' | b'\'' => i = quoted(line, i, false),
            b':' if line[i + 1..].is_empty() || line[i + 1..].starts_with(' ') => {
                key_end = Some(i);
                break;
            }
            b'#' if i > pos && line.as_bytes()[i - 1] == b' ' => break,
            _ => i += char_len(line, i),
        }
    }
    if let Some(colon) = key_end {
        let key = line[pos..colon].trim_end();
        if !key.is_empty() {
            out.push((pos..pos + key.len(), Kind::Key));
        }
        out.push((colon..colon + 1, Kind::Punct));
        pos = colon + 1;
    }
    while pos < line.len() {
        let c = line.as_bytes()[pos];
        match c {
            b' ' | b'\t' => pos += 1,
            b'#' if pos == 0 || line.as_bytes()[pos - 1] == b' ' => {
                out.push((pos..line.len(), Kind::Comment));
                return;
            }
            b'"' | b'\'' => {
                let end = quoted(line, pos, c == b'"');
                out.push((pos..end, Kind::String));
                pos = end;
            }
            b'|' | b'>'
                if key_end.is_some()
                    && line[pos + 1..]
                        .trim_matches(|c: char| c == '+' || c == '-' || c == ' ' || c.is_ascii_digit())
                        .is_empty() =>
            {
                out.push((pos..line.len().min(pos + 1), Kind::Punct));
                state.mode = Mode::BlockScalar(indent);
                return;
            }
            _ if starts_number(line, pos) => {
                let end = number_end(line, pos);
                out.push((pos..end, Kind::Number));
                pos = end;
            }
            _ => pos += char_len(line, pos),
        }
    }
}

fn markdown(line: &str, state: &mut State, out: &mut Out) {
    let t = line.trim_start();
    let indent = line.len() - t.len();
    let fence = t.starts_with("```") || t.starts_with("~~~");
    if state.mode == Mode::Fence {
        if fence {
            out.push((indent..line.len(), Kind::Punct));
            state.mode = Mode::Normal;
        } else if !line.is_empty() {
            out.push((0..line.len(), Kind::String));
        }
        return;
    }
    if fence {
        out.push((indent..line.len(), Kind::Punct));
        state.mode = Mode::Fence;
        return;
    }
    let hashes = t.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') && indent == 0 {
        out.push((0..line.trim_end().len(), Kind::Heading));
        return;
    }
    if t.starts_with('>') {
        out.push((indent..line.len(), Kind::Comment));
        return;
    }
    let mut pos = indent;
    if ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m)) {
        out.push((pos..pos + 1, Kind::Punct));
        pos += 2;
    }
    // Inline code spans.
    while let Some(open) = line[pos..].find('`').map(|i| pos + i) {
        match line[open + 1..].find('`') {
            Some(close) => {
                out.push((open..open + 1 + close + 1, Kind::String));
                pos = open + close + 2;
            }
            None => break,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Kind::*;

    fn lex(syntax: Syntax, lines: &[&str]) -> Vec<Vec<(Range<usize>, Kind)>> {
        let mut state = State::default();
        lines.iter().map(|l| tokens(syntax, &mut state, l)).collect()
    }

    #[test]
    fn extensions_pick_the_syntax() {
        let of = |p: &str| Syntax::from_path(Path::new(p));
        assert_eq!(of("a.toml"), Syntax::Toml);
        assert_eq!(of("a.MD"), Syntax::Markdown);
        assert_eq!(of("a.yml"), Syntax::Yaml);
        assert_eq!(of("a.json"), Syntax::Json);
        assert_eq!(of("a.conf"), Syntax::Ini);
        assert_eq!(of("a.txt"), Syntax::Plain);
        assert_eq!(of("Makefile"), Syntax::Plain);
    }

    #[test]
    fn toml_key_string_and_comment() {
        let out = lex(Syntax::Toml, &[r#"key = "v" # c"#]);
        assert_eq!(
            out[0],
            vec![(0..3, Key), (4..5, Punct), (6..9, String), (10..13, Comment)]
        );
    }

    #[test]
    fn toml_multiline_string_spans_lines() {
        let out = lex(Syntax::Toml, &["a = \"\"\"x", "y\"\"\"", "b = 1"]);
        assert_eq!(out[0].last(), Some(&(4..8, String)));
        assert_eq!(out[1], vec![(0..4, String)]);
        assert_eq!(out[2], vec![(0..1, Key), (2..3, Punct), (4..5, Number)]);
    }

    #[test]
    fn markdown_heading_and_fence_state() {
        let out = lex(
            Syntax::Markdown,
            &["# Title", "```", "# not a heading", "```", "## Back"],
        );
        assert_eq!(out[0], vec![(0..7, Heading)]);
        assert_eq!(out[2], vec![(0..15, String)]);
        assert_eq!(out[4], vec![(0..7, Heading)]);
    }

    #[test]
    fn yaml_block_scalar_state() {
        let out = lex(Syntax::Yaml, &["key: |", "  text: not a key", "other: 1"]);
        assert_eq!(out[0][0], (0..3, Key));
        assert_eq!(out[1], vec![(0..17, String)]);
        assert_eq!(out[2][0], (0..5, Key));
    }

    #[test]
    fn json_string_with_an_escaped_quote() {
        let out = lex(Syntax::Json, &[r#"{"a": "x\"y"}"#]);
        let colored: Vec<_> = out[0].iter().filter(|(_, k)| *k != Punct).cloned().collect();
        assert_eq!(colored, vec![(1..4, Key), (6..12, String)]);
    }

    #[test]
    fn ini_section_and_both_comment_styles() {
        let out = lex(Syntax::Ini, &["[core]", "; note", "# note"]);
        assert_eq!(out[0], vec![(0..6, Heading)]);
        assert_eq!(out[1], vec![(0..6, Comment)]);
        assert_eq!(out[2], vec![(0..6, Comment)]);
    }

    #[test]
    fn spans_stay_valid_on_hostile_lines() {
        let long = "é\"'#[]{}:=|>`- ".repeat(1000);
        for syntax in Syntax::ALL {
            for line in [long.as_str(), "�� = \"�", "\"unterminated", "", "   "] {
                let mut state = State::default();
                let mut end = 0;
                for (r, _) in tokens(syntax, &mut state, line) {
                    assert!(r.start >= end && r.start < r.end && r.end <= line.len());
                    assert!(line.is_char_boundary(r.start) && line.is_char_boundary(r.end));
                    end = r.end;
                }
            }
        }
    }
}

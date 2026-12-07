//! The text of a file as logical lines. Knows nothing about iced, and nothing about how a line is drawn:
//! a logical line is one entry here, however many visual rows it takes on screen.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
        }
    }
}

/// Lines without their terminators, plus what is needed to write the file back as it was read.
///
/// An empty file is one empty line, as in any editor. A terminator ends a line instead of starting
/// another: `"a\n"` is the single line `a` with `final_newline` set, not `a` plus an empty line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    lines: Vec<String>,
    eol: Eol,
    final_newline: bool,
    bom: bool,
    /// Characters in the longest line, for the width of the horizontal scroll area.
    longest: usize,
}

const BOM: &str = "\u{feff}";

impl Default for Document {
    fn default() -> Self {
        Document::new()
    }
}

impl Document {
    pub fn new() -> Document {
        Document {
            lines: vec![String::new()],
            eol: Eol::Lf,
            final_newline: false,
            bom: false,
            longest: 0,
        }
    }

    /// Splits `text` into lines. The line ending of the file is the one of its first terminator; a file
    /// that mixes `\n` and `\r\n` is written back with that one (see the prototype's limitations).
    pub fn from_text(text: &str) -> Document {
        let (bom, text) = match text.strip_prefix(BOM) {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let eol = match text.find('\n') {
            Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => Eol::CrLf,
            _ => Eol::Lf,
        };
        let final_newline = text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        let mut lines: Vec<String> = if text.is_empty() {
            vec![String::new()]
        } else {
            body.split('\n')
                .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
                .collect()
        };
        if lines.is_empty() {
            lines.push(String::new());
        }
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        Document {
            lines,
            eol,
            final_newline,
            bom,
            longest,
        }
    }

    /// Reads a UTF-8 file. Other encodings are an `InvalidData` error: the prototype has no encoding
    /// detection (the editor's `encoding` module does, and would sit in front of this).
    pub fn load(path: &Path) -> io::Result<Document> {
        let mut bytes = Vec::new();
        File::open(path)?.read_to_end(&mut bytes)?;
        let text = String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(Document::from_text(&text))
    }

    /// Writes the file straight from the lines, without building the whole text first.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = BufWriter::new(File::create(path)?);
        self.write_to(&mut out)?;
        out.flush()
    }

    pub fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        if self.bom {
            out.write_all(BOM.as_bytes())?;
        }
        let eol = self.eol.as_str();
        for (i, line) in self.lines.iter().enumerate() {
            out.write_all(line.as_bytes())?;
            if i + 1 < self.lines.len() || self.final_newline {
                out.write_all(eol.as_bytes())?;
            }
        }
        Ok(())
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(String::as_str)
    }

    /// The whole text as it would be written.
    pub fn text(&self) -> String {
        let mut out = Vec::new();
        self.write_to(&mut out).expect("writing to a Vec cannot fail");
        String::from_utf8(out).expect("lines are UTF-8")
    }

    pub fn eol(&self) -> Eol {
        self.eol
    }

    pub fn longest_line_chars(&self) -> usize {
        self.longest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(d: &Document) -> Vec<&str> {
        (0..d.line_count()).map(|i| d.line(i).unwrap()).collect()
    }

    #[test]
    fn an_empty_file_is_one_empty_line() {
        let d = Document::from_text("");
        assert_eq!(lines(&d), [""]);
        assert_eq!(d.text(), "");
        assert_eq!(Document::new(), d);
    }

    #[test]
    fn a_final_newline_ends_the_last_line_instead_of_adding_one() {
        let d = Document::from_text("a\nb\n");
        assert_eq!(lines(&d), ["a", "b"]);
        assert_eq!(d.text(), "a\nb\n");
    }

    #[test]
    fn a_missing_final_newline_stays_missing() {
        let d = Document::from_text("a\nb");
        assert_eq!(lines(&d), ["a", "b"]);
        assert_eq!(d.text(), "a\nb");
    }

    #[test]
    fn blank_lines_are_kept() {
        let d = Document::from_text("\n\nx\n\n");
        assert_eq!(lines(&d), ["", "", "x", ""]);
        assert_eq!(d.text(), "\n\nx\n\n");
        assert_eq!(Document::from_text("\n").text(), "\n");
        assert_eq!(lines(&Document::from_text("\n")), [""]);
    }

    #[test]
    fn unicode_survives_and_the_longest_line_counts_characters() {
        let text = "año — ñandú\n日本語のテキスト\n🦀\n";
        let d = Document::from_text(text);
        assert_eq!(lines(&d), ["año — ñandú", "日本語のテキスト", "🦀"]);
        assert_eq!(d.text(), text);
        assert_eq!(d.longest_line_chars(), 11);
    }

    #[test]
    fn crlf_files_are_written_back_with_crlf() {
        let text = "a\r\nb\r\nc";
        let d = Document::from_text(text);
        assert_eq!(d.eol(), Eol::CrLf);
        assert_eq!(lines(&d), ["a", "b", "c"]);
        assert_eq!(d.text(), text);
    }

    #[test]
    fn a_byte_order_mark_is_not_part_of_the_first_line_and_is_written_back() {
        let text = "\u{feff}key = 1\n";
        let d = Document::from_text(text);
        assert_eq!(d.line(0), Some("key = 1"));
        assert_eq!(d.text(), text);
    }

    #[test]
    fn asking_for_a_line_past_the_end_is_none() {
        assert_eq!(Document::from_text("a").line(1), None);
    }

    #[test]
    fn save_then_load_gives_the_same_document() {
        let dir = std::env::temp_dir().join(format!("michi-code-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("doc.toml");
        for text in ["", "a", "a\n", "x = 1\r\ny = \"ñ\"\r\n", "\u{feff}z\n\n"] {
            let d = Document::from_text(text);
            d.save(&path).unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
            assert_eq!(Document::load(&path).unwrap(), d);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_that_is_not_utf8_is_an_invalid_data_error() {
        let dir = std::env::temp_dir().join(format!("michi-code-view-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("latin1.txt");
        std::fs::write(&path, b"caf\xe9").unwrap();
        assert_eq!(Document::load(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

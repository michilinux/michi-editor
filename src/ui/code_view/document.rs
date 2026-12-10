//! The text of a file as logical lines. Knows nothing about iced, and nothing about how a line is drawn:
//! a logical line is one entry here, however many visual rows it takes on screen.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

use super::width;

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
    /// Columns in the longest line (wide characters count two), for the horizontal scroll area.
    longest: usize,
    dirty: Dirty,
}

/// The first line edited since someone last asked, so whoever derives something from the lines (the
/// syntax highlighter) knows from where its work is stale. Two documents are equal whatever this says.
#[derive(Debug, Clone)]
struct Dirty(Cell<usize>);

impl Dirty {
    const NONE: usize = usize::MAX;
}

impl PartialEq for Dirty {
    fn eq(&self, _: &Dirty) -> bool {
        true
    }
}

impl Eq for Dirty {}

/// A place in the text: the logical line, and the byte offset inside it (always on a character boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Position {
    pub line: usize,
    pub col: usize,
}

impl Position {
    pub const fn new(line: usize, col: usize) -> Position {
        Position { line, col }
    }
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
            dirty: Dirty(Cell::new(0)),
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
        let longest = lines.iter().map(|l| width::columns(l)).max().unwrap_or(0);
        Document {
            lines,
            eol,
            final_newline,
            bom,
            longest,
            dirty: Dirty(Cell::new(0)),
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

    /// The position after the last character.
    pub fn end(&self) -> Position {
        let line = self.lines.len() - 1;
        Position::new(line, self.lines[line].len())
    }

    /// `at` moved to the nearest place that exists: an existing line, a column inside it, on a
    /// character boundary.
    pub fn clamp(&self, at: Position) -> Position {
        let line = at.line.min(self.lines.len() - 1);
        let text = &self.lines[line];
        let mut col = at.col.min(text.len());
        while !text.is_char_boundary(col) {
            col -= 1;
        }
        Position::new(line, col)
    }

    /// Inserts `text`, which may span lines (`\r` is dropped), and returns the position after it.
    pub fn insert_str(&mut self, at: Position, text: &str) -> Position {
        let at = self.clamp(at);
        self.touch(at.line);
        let mut pieces = text.split('\n').map(|p| p.replace('\r', ""));
        let first = pieces.next().unwrap_or_default();
        let rest: Vec<String> = pieces.collect();
        let line = &mut self.lines[at.line];
        if rest.is_empty() {
            line.insert_str(at.col, &first);
            let end = Position::new(at.line, at.col + first.len());
            self.grow(at.line);
            return end;
        }
        let tail = line.split_off(at.col);
        line.push_str(&first);
        // `split_off` leaves the head with the capacity of the whole line: a megabyte for each Enter
        if line.capacity() > 2 * line.len() + 64 {
            line.shrink_to_fit();
        }
        let last = rest.len() - 1;
        let end = Position::new(at.line + rest.len(), rest[last].len());
        let mut new_lines = rest;
        new_lines[last].push_str(&tail);
        self.lines.splice(at.line + 1..at.line + 1, new_lines);
        for i in at.line..=end.line {
            self.grow(i);
        }
        end
    }

    fn touch(&self, line: usize) {
        self.dirty.0.set(self.dirty.0.get().min(line));
    }

    /// The first line edited since the last call (a new document counts as edited from line 0), or
    /// `None` if nothing was. Whatever was computed from the lines before that one is still good.
    pub fn take_dirty_from(&self) -> Option<usize> {
        let line = self.dirty.0.replace(Dirty::NONE);
        (line != Dirty::NONE).then_some(line)
    }

    /// `longest` only ever grows: after deleting the longest line the horizontal scroll area stays as
    /// wide as it was until the file is loaded again.
    // ponytail: an exact value would be an O(lines) scan per edit of the longest line; recompute on load.
    fn grow(&mut self, line: usize) {
        self.longest = self.longest.max(width::columns(&self.lines[line]));
    }

    /// Removes everything between the two positions, given in either order.
    pub fn delete_range(&mut self, a: Position, b: Position) {
        let (a, b) = (self.clamp(a.min(b)), self.clamp(a.max(b)));
        self.touch(a.line);
        if a.line == b.line {
            self.lines[a.line].replace_range(a.col..b.col, "");
            return;
        }
        let tail = self.lines[b.line].split_off(b.col);
        self.lines[a.line].truncate(a.col);
        self.lines[a.line].push_str(&tail);
        self.lines.drain(a.line + 1..=b.line);
        self.grow(a.line);
    }

    /// The text between the two positions, given in either order, with `\n` between lines.
    pub fn slice(&self, a: Position, b: Position) -> String {
        let (a, b) = (self.clamp(a.min(b)), self.clamp(a.max(b)));
        if a.line == b.line {
            return self.lines[a.line][a.col..b.col].to_owned();
        }
        let mut out = String::from(&self.lines[a.line][a.col..]);
        for line in &self.lines[a.line + 1..b.line] {
            out.push('\n');
            out.push_str(line);
        }
        out.push('\n');
        out.push_str(&self.lines[b.line][..b.col]);
        out
    }

    pub fn eol(&self) -> Eol {
        self.eol
    }

    pub fn longest_line_columns(&self) -> usize {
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
    fn unicode_survives_and_the_longest_line_counts_columns() {
        let text = "año — ñandú\n日本語のテキスト\n🦀\n";
        let d = Document::from_text(text);
        assert_eq!(lines(&d), ["año — ñandú", "日本語のテキスト", "🦀"]);
        assert_eq!(d.text(), text);
        assert_eq!(
            d.longest_line_columns(),
            16,
            "the eight wide characters of the second line"
        );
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

    fn doc(text: &str) -> Document {
        Document::from_text(text)
    }

    #[test]
    fn end_is_after_the_last_character() {
        assert_eq!(doc("").end(), Position::new(0, 0));
        assert_eq!(doc("ab\ncde").end(), Position::new(1, 3));
        assert_eq!(doc("ab\n").end(), Position::new(0, 2));
    }

    #[test]
    fn clamp_keeps_positions_inside_the_text_and_on_character_boundaries() {
        let d = doc("añb\nx");
        assert_eq!(d.clamp(Position::new(0, 99)), Position::new(0, 4));
        assert_eq!(d.clamp(Position::new(9, 0)), Position::new(1, 0));
        // byte 2 is the middle of the two bytes of ñ
        assert_eq!(d.clamp(Position::new(0, 2)), Position::new(0, 1));
    }

    #[test]
    fn inserting_inside_a_line() {
        let mut d = doc("ac\n");
        assert_eq!(d.insert_str(Position::new(0, 1), "b"), Position::new(0, 2));
        assert_eq!(d.text(), "abc\n");
    }

    #[test]
    fn inserting_text_with_newlines_splits_the_line() {
        let mut d = doc("start end");
        let end = d.insert_str(Position::new(0, 6), "one\ntwo\nthree ");
        assert_eq!(end, Position::new(2, 6));
        assert_eq!(d.text(), "start one\ntwo\nthree end");
        assert_eq!(d.line_count(), 3);
    }

    #[test]
    fn inserting_a_lone_newline_breaks_the_line_in_two() {
        let mut d = doc("ab");
        assert_eq!(d.insert_str(Position::new(0, 1), "\n"), Position::new(1, 0));
        assert_eq!(d.text(), "a\nb");
    }

    #[test]
    fn carriage_returns_in_inserted_text_are_dropped() {
        let mut d = doc("");
        d.insert_str(Position::new(0, 0), "a\r\nb");
        assert_eq!(d.text(), "a\nb");
    }

    #[test]
    fn inserting_grows_the_longest_line() {
        let mut d = doc("ab");
        d.insert_str(Position::new(0, 2), "cdef");
        assert_eq!(d.longest_line_columns(), 6);
    }

    #[test]
    fn deleting_inside_a_line() {
        let mut d = doc("abcdef");
        d.delete_range(Position::new(0, 4), Position::new(0, 1));
        assert_eq!(d.text(), "aef");
    }

    #[test]
    fn deleting_across_lines_joins_the_ends() {
        let mut d = doc("one\ntwo\nthree\nfour");
        d.delete_range(Position::new(0, 2), Position::new(2, 3));
        assert_eq!(d.text(), "onee\nfour");
        assert_eq!(d.line_count(), 2);
    }

    #[test]
    fn deleting_a_newline_joins_two_lines() {
        let mut d = doc("a\nb");
        d.delete_range(Position::new(0, 1), Position::new(1, 0));
        assert_eq!(d.text(), "ab");
    }

    #[test]
    fn deleting_everything_leaves_one_empty_line() {
        let mut d = doc("a\nb\nc");
        d.delete_range(Position::new(0, 0), d.end());
        assert_eq!(d.line_count(), 1);
        assert_eq!(d.line(0), Some(""));
    }

    #[test]
    fn slice_returns_the_text_between_two_positions() {
        let d = doc("one\ntwo\nthree");
        assert_eq!(d.slice(Position::new(0, 1), Position::new(2, 2)), "ne\ntwo\nth");
        assert_eq!(d.slice(Position::new(1, 1), Position::new(1, 1)), "");
        assert_eq!(d.slice(Position::new(1, 3), Position::new(0, 0)), "one\ntwo");
    }

    #[test]
    fn edits_keep_multibyte_characters_intact() {
        let mut d = doc("año");
        d.insert_str(Position::new(0, 3), "ñ");
        assert_eq!(d.text(), "añño");
        d.delete_range(Position::new(0, 1), Position::new(0, 3));
        assert_eq!(d.text(), "año");
    }

    #[test]
    fn a_new_document_is_dirty_from_the_top() {
        assert_eq!(doc("a\nb").take_dirty_from(), Some(0));
    }

    #[test]
    fn taking_the_dirty_line_clears_it() {
        let d = doc("a\nb");
        d.take_dirty_from();
        assert_eq!(d.take_dirty_from(), None);
    }

    #[test]
    fn edits_mark_the_first_line_they_touch_and_the_smallest_wins() {
        let mut d = doc("a\nb\nc\nd\ne");
        d.take_dirty_from();
        d.insert_str(Position::new(3, 1), "x");
        assert_eq!(d.take_dirty_from(), Some(3));
        d.delete_range(Position::new(2, 0), Position::new(3, 0));
        d.insert_str(Position::new(4, 0), "y");
        assert_eq!(d.take_dirty_from(), Some(2));
    }

    #[test]
    fn two_documents_with_the_same_text_are_equal_whatever_was_edited() {
        let (a, b) = (doc("a\nb"), doc("a\nb"));
        a.take_dirty_from();
        assert_eq!(a, b);
    }

    #[test]
    fn pressing_enter_in_a_long_line_does_not_multiply_its_memory() {
        let mut d = doc(&"x".repeat(1_000_000));
        let mut at = d.insert_str(Position::new(0, 0), &"y".repeat(2_000));
        for _ in 0..1_000 {
            at = d.insert_str(at, "\n");
        }
        let held: usize = d.lines.iter().map(String::capacity).sum();
        assert!(held < 4_000_000, "{held} bytes of capacity for 1 MB of text");
    }

    #[test]
    fn the_longest_line_is_measured_in_columns_so_wide_characters_count_twice() {
        let d = doc("abc\n日本語日本\nxy");
        assert_eq!(d.longest_line_columns(), 10);
        let mut d = doc("ab");
        d.insert_str(Position::new(0, 2), "日本");
        assert_eq!(d.longest_line_columns(), 6);
    }
}

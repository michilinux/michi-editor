//! Word wrap without laying out text: the font is monospace, so where a line breaks is a function of
//! how many characters (grapheme clusters) fit in a row. The widget draws one paragraph per visual
//! row, so these breaks are exactly what appears on screen.
//!
//! `VisualRows` maps between logical lines and visual rows keeping only how many rows each block of
//! `STRIDE` lines starts at, so what it stores does not grow with the line count but with its 1/256th.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::document::{Document, Position};
use super::width;

/// Lines per block.
pub const STRIDE: usize = 256;

fn is_space(grapheme: &str) -> bool {
    grapheme == " " || grapheme == "\t"
}

/// Byte offsets where each visual row after the first begins; empty when the line fits in `cols`.
///
/// A row holds at most `cols` characters. It breaks after the last space that fits, so a word moves
/// whole to the next row; a word longer than a row is cut at `cols`. Spaces at a break stay on the row
/// they end instead of starting the next one, so they may overhang the width.
pub fn breaks(line: &str, cols: usize) -> Vec<usize> {
    let cols = cols.max(1);
    // graphemes <= chars <= bytes: a line no longer than `cols` bytes fits without being scanned
    if line.len() <= cols {
        return Vec::new();
    }
    if line.is_ascii() {
        breaks_ascii(line.as_bytes(), cols)
    } else {
        breaks_graphemes(line, cols)
    }
}

/// The same cuts as `breaks_graphemes` for ASCII text, where a character is a byte: no clusters to
/// find and nothing to allocate beyond the answer, so a line of a million bytes costs a scan.
fn breaks_ascii(line: &[u8], cols: usize) -> Vec<usize> {
    let space = |i: usize| line[i] == b' ' || line[i] == b'\t';
    let mut out = Vec::new();
    let mut start = 0;
    while line.len() - start > cols {
        let mut cut = start + cols;
        if space(cut) {
            while cut < line.len() && space(cut) {
                cut += 1;
            }
        } else if let Some(i) = (start + 1..=start + cols).rev().find(|&i| space(i - 1)) {
            cut = i;
        }
        if cut >= line.len() {
            break;
        }
        out.push(cut);
        start = cut;
    }
    out
}

/// The same cuts as `breaks_ascii` for any text: by grapheme clusters, each as many columns wide as
/// `width::grapheme` says. A cluster that does not fit in what is left of a row moves to the next.
fn breaks_graphemes(line: &str, cols: usize) -> Vec<usize> {
    let cols = cols.max(1);
    let g: Vec<(usize, &str)> = line.grapheme_indices(true).collect();
    let mut out = Vec::new();
    let mut start = 0;
    loop {
        // how far the row can reach: always at least one cluster, so a wide one in a narrow view
        // still moves forward
        let mut end = start;
        let mut used = 0;
        while end < g.len() && (end == start || used + width::grapheme(g[end].1) <= cols) {
            used += width::grapheme(g[end].1);
            end += 1;
        }
        if end >= g.len() {
            break;
        }
        let mut cut = end;
        if is_space(g[cut].1) {
            while cut < g.len() && is_space(g[cut].1) {
                cut += 1;
            }
        } else if let Some(i) = (start + 1..=end).rev().find(|&i| is_space(g[i - 1].1)) {
            cut = i;
        }
        if cut >= g.len() {
            break;
        }
        out.push(g[cut].0);
        start = cut;
    }
    out
}

/// The visual rows of the block of lines that starts at `first`.
fn block_rows(doc: &Document, cols: usize, first: usize) -> usize {
    (first..(first + STRIDE).min(doc.line_count()))
        .map(|line| breaks(doc.line(line).unwrap_or(""), cols).len() + 1)
        .sum()
}

/// Where the cursor goes for End, or for a click past the end of a visual row: the end of the line on
/// its last row; on one that wraps on, just before its last character (the space that hangs there),
/// because the row's own end is the start of the next one.
pub fn row_end(line: &str, row: Range<usize>, is_last: bool) -> usize {
    if is_last {
        return row.end;
    }
    let last = line[row.clone()].graphemes(true).next_back();
    last.map_or(row.start, |g| (row.end - g.len()).max(row.start))
}

/// Where visual rows begin, for a document wrapped at `cols` (or not wrapped at all).
#[derive(Debug, Clone, Default)]
pub struct VisualRows {
    cols: Option<usize>,
    lines: usize,
    /// `starts[k]` is the first visual row of line `k * STRIDE`. Empty when not wrapping.
    starts: Vec<usize>,
    total: usize,
}

impl VisualRows {
    pub fn new() -> VisualRows {
        VisualRows::default()
    }

    /// How many blocks it keeps a number for.
    pub fn blocks(&self) -> usize {
        self.starts.len()
    }

    /// Brings the rows up to date with `doc` wrapped at `cols`. `dirty` is the first and the last line
    /// edited since the last call, if any, in the document as it is now: the rows above the first are
    /// as they were, and if the number of lines did not change neither are those below the last.
    pub fn sync(&mut self, doc: &Document, cols: Option<usize>, dirty: Option<(usize, usize)>) {
        let lines = doc.line_count();
        let same_shape = cols == self.cols && lines == self.lines;
        self.cols = cols;
        self.lines = lines;
        let Some(cols) = cols else {
            self.starts.clear();
            self.total = lines;
            return;
        };
        match dirty {
            None if same_shape => {}
            Some((lo, hi)) if same_shape && !self.starts.is_empty() => self.update_blocks(doc, cols, lo, hi),
            _ => self.rebuild(doc, cols, if same_shape { 0 } else { dirty.map_or(0, |d| d.0) }),
        }
    }

    /// Recounts everything from the block of line `from` to the end.
    fn rebuild(&mut self, doc: &Document, cols: usize, from: usize) {
        let lines = doc.line_count();
        // a block's first row depends only on the blocks before it, so those before the edit stay
        let block = (from / STRIDE).min(self.starts.len());
        self.starts.truncate(block);
        let mut row = if block == 0 {
            0
        } else {
            self.starts_end(doc, cols, block)
        };
        for first in (block * STRIDE..lines).step_by(STRIDE) {
            self.starts.push(row);
            row += block_rows(doc, cols, first);
        }
        self.total = row;
    }

    /// The lines `lo..=hi` changed and there are as many lines as before, so only the blocks they are
    /// in have other rows, and the blocks after them start earlier or later by the difference.
    fn update_blocks(&mut self, doc: &Document, cols: usize, lo: usize, hi: usize) {
        let last_block = self.starts.len() - 1;
        let (first, last) = (
            (lo / STRIDE).min(last_block),
            (hi.min(self.lines - 1) / STRIDE).min(last_block),
        );
        let mut shift = 0isize;
        for block in first..=last {
            let old = self.starts.get(block + 1).copied().unwrap_or(self.total) - self.starts[block];
            let new = block_rows(doc, cols, block * STRIDE);
            shift += new as isize - old as isize;
            if block < last {
                // the start of the block after this one moves by what this block gained or lost
                self.starts[block + 1] = (self.starts[block + 1] as isize + shift) as usize;
            }
        }
        for start in &mut self.starts[last + 1..] {
            *start = (*start as isize + shift) as usize;
        }
        self.total = (self.total as isize + shift) as usize;
    }

    /// The first row of block `k`, from the one before it.
    fn starts_end(&self, doc: &Document, cols: usize, k: usize) -> usize {
        self.starts[k - 1] + block_rows(doc, cols, (k - 1) * STRIDE)
    }

    pub fn total(&self) -> usize {
        self.total
    }

    /// How many visual rows line `line` takes.
    pub fn rows_in(&self, doc: &Document, line: usize) -> usize {
        match self.cols {
            Some(cols) => breaks(doc.line(line).unwrap_or(""), cols).len() + 1,
            None => 1,
        }
    }

    /// The first visual row of `line`.
    pub fn first_row(&self, doc: &Document, line: usize) -> usize {
        if self.cols.is_none() {
            return line;
        }
        let block = (line / STRIDE).min(self.starts.len().saturating_sub(1));
        self.starts.get(block).copied().unwrap_or(0)
            + (block * STRIDE..line).map(|l| self.rows_in(doc, l)).sum::<usize>()
    }

    /// The line and the row inside it of visual row `row` (the last row if it is past the end).
    pub fn locate(&self, doc: &Document, row: usize) -> (usize, usize) {
        let last = doc.line_count() - 1;
        if self.cols.is_none() {
            return (row.min(last), 0);
        }
        let block = self.starts.partition_point(|&s| s <= row).saturating_sub(1);
        let mut first = self.starts.get(block).copied().unwrap_or(0);
        for line in block * STRIDE..=last {
            let rows = self.rows_in(doc, line);
            if row < first + rows || line == last {
                return (line, (row - first).min(rows - 1));
            }
            first += rows;
        }
        (last, 0)
    }

    /// The bytes of `line` that visual row `sub` of it shows.
    pub fn range(&self, doc: &Document, line: usize, sub: usize) -> Range<usize> {
        let text = doc.line(line).unwrap_or("");
        let Some(cols) = self.cols else {
            return 0..text.len();
        };
        let cuts = breaks(text, cols);
        let start = if sub == 0 {
            0
        } else {
            cuts.get(sub - 1).copied().unwrap_or(text.len())
        };
        let end = cuts.get(sub).copied().unwrap_or(text.len());
        start..end
    }

    /// The visual row a position is in. A position at a break belongs to the row that starts there.
    pub fn row_of(&self, doc: &Document, at: Position) -> usize {
        let Some(cols) = self.cols else { return at.line };
        let sub = breaks(doc.line(at.line).unwrap_or(""), cols)
            .iter()
            .filter(|&&b| b <= at.col)
            .count();
        self.first_row(doc, at.line) + sub
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows the breaks cut the line into.
    fn rows(line: &str, cols: usize) -> Vec<&str> {
        let mut cuts = vec![0];
        cuts.extend(breaks(line, cols));
        cuts.push(line.len());
        cuts.windows(2).map(|w| &line[w[0]..w[1]]).collect()
    }

    #[test]
    fn a_line_that_fits_is_one_row() {
        assert_eq!(breaks("", 10), vec![]);
        assert_eq!(breaks("short", 10), vec![]);
        assert_eq!(breaks("exactly 10", 10), vec![]);
    }

    #[test]
    fn a_word_moves_whole_to_the_next_row() {
        assert_eq!(rows("aa bbbbb", 6), ["aa ", "bbbbb"]);
    }

    #[test]
    fn a_space_at_the_edge_hangs_on_the_row_it_ends() {
        assert_eq!(rows("aaa bbb ccc", 7), ["aaa bbb ", "ccc"]);
        assert_eq!(rows("aaa bbb    ccc", 7), ["aaa bbb    ", "ccc"], "all the spaces stay");
    }

    #[test]
    fn a_word_longer_than_a_row_is_cut_at_the_width() {
        assert_eq!(rows("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(rows("ab cdefghij", 4), ["ab ", "cdef", "ghij"]);
    }

    #[test]
    fn a_trailing_space_does_not_make_an_empty_row() {
        assert_eq!(rows("abcd ", 4), ["abcd "]);
        assert_eq!(rows("abcd      ", 4), ["abcd      "]);
    }

    #[test]
    fn a_width_of_zero_is_treated_as_one() {
        assert_eq!(rows("abc", 0), ["a", "b", "c"]);
    }

    #[test]
    fn a_letter_with_an_accent_counts_as_one_character() {
        let line = "e\u{301}e\u{301}e\u{301} ab";
        assert_eq!(rows(line, 4), ["e\u{301}e\u{301}e\u{301} ", "ab"]);
    }

    #[test]
    fn multibyte_text_is_cut_on_character_boundaries() {
        let line = "ñandú ñandú año 日本語のテキスト";
        for cols in 1..14 {
            let mut at = 0;
            for b in breaks(line, cols) {
                assert!(b > at && line.is_char_boundary(b), "cols {cols}, break {b}");
                at = b;
            }
            assert_eq!(rows(line, cols).concat(), line);
        }
    }

    #[test]
    fn no_row_is_longer_than_the_width_except_for_hanging_spaces() {
        let line = "the quick brown fox jumps over the lazy dog and keeps running far away";
        for cols in 3..30 {
            for row in rows(line, cols) {
                assert!(row.trim_end().chars().count() <= cols, "cols {cols}: {row:?}");
            }
        }
    }

    fn doc_of(lines: usize, text: impl Fn(usize) -> String) -> Document {
        let all: Vec<String> = (0..lines).map(text).collect();
        Document::from_text(&all.join("\n"))
    }

    /// Lines of every length from empty to several rows, so blocks hold a mix.
    fn varied(i: usize) -> String {
        "word ".repeat(i * 7 % 23)
    }

    /// Everything may have changed: the caller that cannot say more.
    fn edited(_: &Document) -> Option<(usize, usize)> {
        Some((0, usize::MAX))
    }

    fn fresh(doc: &Document, cols: Option<usize>) -> VisualRows {
        let mut v = VisualRows::new();
        v.sync(doc, cols, Some((0, usize::MAX)));
        v
    }

    #[test]
    fn without_wrapping_a_row_is_a_line() {
        let d = doc_of(1_000, varied);
        let v = fresh(&d, None);
        assert_eq!(v.total(), 1_000);
        assert_eq!(v.locate(&d, 700), (700, 0));
        assert_eq!(v.first_row(&d, 700), 700);
        assert_eq!(v.rows_in(&d, 700), 1);
        assert_eq!(v.blocks(), 0, "nothing is stored when not wrapping");
    }

    #[test]
    fn the_total_is_the_sum_of_the_rows_of_every_line() {
        let d = doc_of(1_000, varied);
        let v = fresh(&d, Some(12));
        let sum: usize = (0..1_000).map(|i| breaks(d.line(i).unwrap(), 12).len() + 1).sum();
        assert_eq!(v.total(), sum);
        assert!(sum > 1_000, "the sample does wrap");
    }

    #[test]
    fn every_row_locates_to_the_line_and_sub_row_it_came_from() {
        let d = doc_of(700, varied);
        let v = fresh(&d, Some(12));
        let mut row = 0;
        for line in 0..700 {
            assert_eq!(v.first_row(&d, line), row, "first row of {line}");
            for sub in 0..v.rows_in(&d, line) {
                assert_eq!(v.locate(&d, row), (line, sub), "row {row}");
                row += 1;
            }
        }
        assert_eq!(row, v.total());
    }

    #[test]
    fn the_rows_of_a_line_tile_it_exactly() {
        let d = doc_of(50, varied);
        let v = fresh(&d, Some(9));
        for line in 0..50 {
            let text = d.line(line).unwrap();
            let pieces: String = (0..v.rows_in(&d, line)).map(|s| &text[v.range(&d, line, s)]).collect();
            assert_eq!(pieces, text);
        }
    }

    #[test]
    fn a_position_at_a_break_is_in_the_row_that_starts_there() {
        let d = Document::from_text("aaa bbb ccc ddd");
        let v = fresh(&d, Some(7));
        // "aaa bbb " | "ccc ddd"
        assert_eq!(v.row_of(&d, Position::new(0, 7)), 0);
        assert_eq!(v.row_of(&d, Position::new(0, 8)), 1);
        assert_eq!(
            v.row_of(&d, Position::new(0, 15)),
            1,
            "the end of the line is in its last row"
        );
    }

    #[test]
    fn locating_past_the_end_gives_the_last_row() {
        let d = doc_of(10, varied);
        let v = fresh(&d, Some(12));
        let last = v.locate(&d, v.total() - 1);
        assert_eq!(v.locate(&d, v.total() + 50), last);
    }

    #[test]
    fn an_edit_in_one_line_is_the_same_as_starting_over() {
        let mut d = doc_of(2_000, varied);
        let mut v = fresh(&d, Some(12));
        d.take_dirty_from();
        let at = Position::new(800, 0);
        let end = d.insert_str(at, &"long ".repeat(40));
        v.sync(&d, Some(12), Some((at.line, end.line)));
        let again = fresh(&d, Some(12));
        assert_eq!((v.total(), &v.starts), (again.total(), &again.starts));
    }

    #[test]
    fn adding_and_removing_lines_is_the_same_as_starting_over() {
        let mut d = doc_of(2_000, varied);
        let mut v = fresh(&d, Some(12));
        d.take_dirty_from();
        d.insert_str(Position::new(300, 2), "\nnew line here\nand another one\n");
        v.sync(&d, Some(12), edited(&d));
        assert_eq!(
            (v.total(), &v.starts),
            (fresh(&d, Some(12)).total(), &fresh(&d, Some(12)).starts)
        );
        d.delete_range(Position::new(100, 0), Position::new(1_500, 0));
        v.sync(&d, Some(12), edited(&d));
        assert_eq!(
            (v.total(), &v.starts),
            (fresh(&d, Some(12)).total(), &fresh(&d, Some(12)).starts)
        );
    }

    #[test]
    fn a_new_width_recomputes_everything_and_none_turns_wrapping_off() {
        let d = doc_of(500, varied);
        let mut v = fresh(&d, Some(12));
        let narrow = v.total();
        v.sync(&d, Some(30), None);
        assert!(v.total() < narrow);
        assert_eq!(v.total(), fresh(&d, Some(30)).total());
        v.sync(&d, None, None);
        assert_eq!(v.total(), 500);
    }

    #[test]
    fn what_is_kept_is_one_number_per_block_of_lines() {
        let d = doc_of(50_000, varied);
        let v = fresh(&d, Some(80));
        assert_eq!(v.blocks(), 50_000_usize.div_ceil(STRIDE));
    }

    #[test]
    fn an_empty_document_is_one_row() {
        let d = Document::new();
        let v = fresh(&d, Some(10));
        assert_eq!(v.total(), 1);
        assert_eq!(v.locate(&d, 0), (0, 0));
        assert_eq!(v.range(&d, 0, 0), 0..0);
    }

    #[test]
    fn the_end_of_a_row_that_wraps_on_is_before_its_last_character() {
        assert_eq!(row_end("aaa bbb ccc", 0..8, false), 7);
        assert_eq!(row_end("aaa bbb ccc", 8..11, true), 11);
        assert_eq!(row_end("abcdefgh", 0..4, false), 3, "a hard cut loses one place too");
        assert_eq!(row_end("añb", 0..3, false), 1, "by whole characters");
        assert_eq!(row_end("ab", 2..2, false), 2, "an empty row has nowhere else");
    }

    #[test]
    fn an_edit_that_keeps_the_line_count_only_touches_the_blocks_it_changed() {
        let mut d = doc_of(5_000, varied);
        let mut v = fresh(&d, Some(12));
        // lines 600..=700 are replaced by as many lines of other lengths: same count, other rows
        let (a, b) = (Position::new(600, 0), Position::new(700, 0));
        d.delete_range(a, b);
        let end = d.insert_str(
            a,
            &(0..100)
                .map(|i| format!("{}\n", "w ".repeat(i % 30)))
                .collect::<String>(),
        );
        assert_eq!(d.line_count(), 5_000);
        v.sync(&d, Some(12), Some((600, end.line)));
        let again = fresh(&d, Some(12));
        assert_eq!((v.total(), &v.starts), (again.total(), &again.starts));
    }

    #[test]
    fn many_edits_in_a_row_stay_equal_to_starting_over() {
        let mut d = doc_of(3_000, varied);
        let mut v = fresh(&d, Some(15));
        for i in 0..200 {
            let at = Position::new((i * 37) % 3_000, 0);
            let (lo, hi) = match i % 3 {
                0 => {
                    let end = d.insert_str(at, &"abc def ".repeat(i % 20));
                    (at.line, end.line)
                }
                1 => {
                    let b = Position::new((at.line + 1).min(d.line_count() - 1), 3);
                    d.delete_range(at, b);
                    (at.line, b.line)
                }
                _ => {
                    let end = d.insert_str(at, "\nx\ny");
                    (at.line, end.line)
                }
            };
            v.sync(&d, Some(15), Some((lo, hi)));
            let again = fresh(&d, Some(15));
            assert_eq!((v.total(), &v.starts), (again.total(), &again.starts), "after edit {i}");
        }
    }

    #[test]
    fn the_ascii_path_cuts_exactly_where_the_general_one_does() {
        let samples = [
            "the quick brown fox jumps over the lazy dog and keeps running far away",
            "    indented    with     runs of   spaces    ",
            "{\"id\":1,\"name\":\"item number 1\",\"ok\":true},{\"id\":2}",
            "supercalifragilisticexpialidocious_and_more_without_any_space_at_all",
            "a b c d e f g h i j k l m n o p q r s t u v w x y z",
            "tab\tseparated\tvalues\tthat\tgo\ton\tand\ton",
            "trailing spaces      ",
            "x",
        ];
        for line in samples {
            for cols in 1..45 {
                assert_eq!(breaks(line, cols), breaks_graphemes(line, cols), "{line:?} at {cols}");
            }
        }
    }

    #[test]
    fn a_line_of_a_million_bytes_is_cut_without_looking_at_each_one_as_a_cluster() {
        let line = "abcdefghij ".repeat(100_000);
        let started = std::time::Instant::now();
        let cuts = breaks(&line, 80);
        assert!(cuts.len() > 10_000);
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn wide_characters_count_two_columns_when_filling_a_row() {
        // 8 columns hold four wide characters
        assert_eq!(rows("日本語日本語", 8), ["日本語日", "本語"]);
        assert_eq!(rows("日本語", 8), ["日本語"], "six columns fit");
    }

    #[test]
    fn a_wide_character_that_does_not_fit_moves_whole_to_the_next_row() {
        // "ab" leaves one column of three: the wide 日 goes down instead of being cut
        assert_eq!(rows("ab日本", 3), ["ab", "日", "本"]);
    }

    #[test]
    fn a_wide_character_alone_wider_than_the_row_still_gets_a_row_of_its_own() {
        assert_eq!(rows("日日", 1), ["日", "日"]);
    }

    #[test]
    fn mixed_text_breaks_at_spaces_by_columns() {
        assert_eq!(rows("日本 語語 ab", 6), ["日本 ", "語語 ", "ab"]);
        assert_eq!(rows("日本 語語語 ab", 6), ["日本 ", "語語語 ", "ab"]);
    }

    #[test]
    fn no_row_is_wider_than_the_width_except_for_hanging_spaces_in_any_script() {
        let line = "ñandú 日本語のテキスト and \u{1F980} crab 한국어 e\u{301}e\u{301} más texto aquí";
        for cols in 2..30 {
            for row in rows(line, cols) {
                assert!(width::columns(row.trim_end()) <= cols, "cols {cols}: {row:?}");
            }
        }
    }
}

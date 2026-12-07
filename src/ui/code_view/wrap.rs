//! Word wrap without laying out text: the font is monospace, so where a line breaks is a function of
//! how many characters (grapheme clusters) fit in a row. The widget draws one paragraph per visual
//! row, so these breaks are exactly what appears on screen.

use unicode_segmentation::UnicodeSegmentation;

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
    let g: Vec<(usize, &str)> = line.grapheme_indices(true).collect();
    let mut out = Vec::new();
    let mut start = 0;
    while g.len() - start > cols {
        let mut cut = start + cols;
        if is_space(g[cut].1) {
            while cut < g.len() && is_space(g[cut].1) {
                cut += 1;
            }
        } else if let Some(i) = (start + 1..=start + cols).rev().find(|&i| is_space(g[i - 1].1)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows the breaks cut the line into.
    fn rows<'a>(line: &'a str, cols: usize) -> Vec<&'a str> {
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
}

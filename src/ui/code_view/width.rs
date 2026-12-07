//! How many terminal-style columns text takes: the one model of width the wrap, the document and the
//! editor share, so that where a row breaks, how wide the longest line is and which column a vertical
//! move wants all agree. Positions on screen (the cursor, a click, the selection) come from the laid
//! out paragraph, which measures the real glyphs; this model only has to never be narrower than them.

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Columns of one grapheme cluster: 2 for wide characters (CJK, emoji), 1 for the rest. Never 0: a
/// cluster the font draws as nothing still takes a place the cursor can stand on.
pub fn grapheme(cluster: &str) -> usize {
    cluster.width().clamp(1, 2)
}

/// Where a cluster that starts at column `col` ends: a tab runs to the next multiple of 8, as the
/// text layout draws it, and anything else is `grapheme` columns wide.
pub fn advance(col: usize, cluster: &str) -> usize {
    if cluster == "\t" {
        col + 8 - col % 8
    } else {
        col + grapheme(cluster)
    }
}

/// Columns of a piece of text that starts at the left edge of a row.
pub fn columns(text: &str) -> usize {
    if text.is_ascii() && !text.contains('\t') {
        return text.len();
    }
    text.graphemes(true).fold(0, advance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_text_is_a_column_per_character() {
        assert_eq!(columns("hello"), 5);
        assert_eq!(columns("ñandú año"), 9);
        assert_eq!(columns(""), 0);
    }

    #[test]
    fn east_asian_characters_take_two_columns() {
        assert_eq!(columns("日本語"), 6);
        assert_eq!(columns("한국어"), 6);
        assert_eq!(columns("ab日本"), 6);
        assert_eq!(grapheme("語"), 2);
    }

    #[test]
    fn a_letter_with_a_combining_accent_is_one_column() {
        assert_eq!(columns("e\u{301}"), 1);
        assert_eq!(columns("cafe\u{301}"), 4);
    }

    #[test]
    fn an_emoji_sequence_is_one_wide_character() {
        assert_eq!(columns("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"), 2);
        assert_eq!(columns("\u{1F980}"), 2);
    }

    #[test]
    fn a_cluster_that_draws_nothing_still_takes_a_place() {
        assert_eq!(grapheme("\u{200B}"), 1, "zero width space");
        assert_eq!(grapheme("\t"), 1);
    }

    #[test]
    fn the_columns_of_text_are_the_sum_of_its_clusters() {
        let text = "a日e\u{301}\u{1F980}z";
        let sum: usize = text.graphemes(true).map(grapheme).sum(); // no tabs in this text
        assert_eq!(columns(text), sum);
        assert_eq!(sum, 1 + 2 + 1 + 2 + 1);
    }

    #[test]
    fn a_tab_runs_to_the_next_multiple_of_eight() {
        assert_eq!(columns("\t"), 8);
        assert_eq!(columns("a\tb"), 9);
        assert_eq!(columns("\t\tfoo"), 19);
        assert_eq!(columns("日\t"), 8);
        assert_eq!(advance(3, "\t"), 8);
        assert_eq!(advance(8, "\t"), 16);
        assert_eq!(advance(3, "日"), 5);
    }
}

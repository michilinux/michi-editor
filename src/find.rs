use std::ops::Range;

/// Byte ranges of the non-overlapping matches of `needle` in `text`, ignoring case. An empty
/// needle matches nothing.
pub fn matches(text: &str, needle: &str) -> Vec<Range<usize>> {
    let needle: Vec<char> = needle.chars().collect();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut k = 0;
    while !needle.is_empty() && k + needle.len() <= chars.len() {
        let hit = needle
            .iter()
            .zip(&chars[k..])
            .all(|(n, (_, c))| n.to_lowercase().eq(c.to_lowercase()));
        if hit {
            let end = chars.get(k + needle.len()).map_or(text.len(), |(i, _)| *i);
            found.push(chars[k].0..end);
            k += needle.len();
        } else {
            k += 1;
        }
    }
    found
}

/// `text` with every match of `needle` replaced by `with`, and how many were replaced. The result
/// is not searched again, so a replacement that contains the needle cannot loop.
pub fn replace_all(text: &str, needle: &str, with: &str) -> (String, usize) {
    let found = matches(text, needle);
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for range in &found {
        out.push_str(&text[last..range.start]);
        out.push_str(with);
        last = range.end;
    }
    out.push_str(&text[last..]);
    (out, found.len())
}

/// The first match that starts at or after `from`, wrapping to the top; `backwards` takes the last
/// match that starts before `from` instead, wrapping to the bottom.
pub fn next(text: &str, needle: &str, from: usize, backwards: bool) -> Option<Range<usize>> {
    let found = matches(text, needle);
    if backwards {
        found.iter().rev().find(|r| r.start < from).or(found.last()).cloned()
    } else {
        found.iter().find(|r| r.start >= from).or(found.first()).cloned()
    }
}

/// The `(line, column)` of byte `offset` in `text`, as the editor counts them: lines split at
/// `\n`, columns in bytes.
pub fn position(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset];
    let line = before.matches('\n').count();
    (line, offset - before.rfind('\n').map_or(0, |i| i + 1))
}

/// The byte offset of `(line, column)`; the inverse of [`position`].
pub fn offset(text: &str, line: usize, column: usize) -> usize {
    let start: usize = text.split('\n').take(line).map(|l| l.len() + 1).sum();
    (start + column).min(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_and_offset_are_inverses() {
        let text = "ab\nécd\n\nx";
        for off in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            let (line, col) = position(text, off);
            assert_eq!(offset(text, line, col), off);
        }
        assert_eq!(position(text, 5), (1, 2));
        assert_eq!(position(text, text.len()), (3, 1));
    }

    #[test]
    fn empty_needle_matches_nothing() {
        assert!(matches("abc", "").is_empty());
    }

    #[test]
    fn replace_all_empty_needle_is_noop() {
        assert_eq!(replace_all("abc", "", "x"), ("abc".to_string(), 0));
    }

    #[test]
    fn replace_all_when_replacement_contains_needle_terminates() {
        assert_eq!(replace_all("aaa", "a", "aa"), ("aaaaaa".to_string(), 3));
    }

    #[test]
    fn matches_are_non_overlapping() {
        assert_eq!(matches("aaaa", "aa"), vec![0..2, 2..4]);
    }

    #[test]
    fn matching_ignores_case() {
        assert_eq!(matches("Foo foo FOO", "foo"), vec![0..3, 4..7, 8..11]);
    }

    #[test]
    fn ranges_are_byte_offsets_on_multibyte_text() {
        assert_eq!(matches("éa éA", "a"), vec![2..3, 6..7]);
        assert_eq!(replace_all("éa éA", "a", "ñ"), ("éñ éñ".to_string(), 2));
    }

    #[test]
    fn next_wraps_around_both_ways() {
        let text = "x ab ab x";
        assert_eq!(next(text, "ab", 0, false), Some(2..4));
        assert_eq!(next(text, "ab", 4, false), Some(5..7));
        assert_eq!(next(text, "ab", 7, false), Some(2..4));
        assert_eq!(next(text, "ab", 5, true), Some(2..4));
        assert_eq!(next(text, "ab", 2, true), Some(5..7));
        assert_eq!(next(text, "zz", 0, false), None);
    }
}

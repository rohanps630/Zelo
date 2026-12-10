//! Grapheme-cluster boundary helpers so editing never splits a character.

use unicode_segmentation::UnicodeSegmentation;

/// Snaps a byte index to the nearest preceding grapheme boundary.
#[must_use]
pub fn snap_grapheme(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    if index == 0 || text.is_ascii() {
        // ASCII: every byte is its own grapheme cluster — except CRLF,
        // which is one cluster (T27c).
        let bytes = text.as_bytes();
        if index >= 1 && bytes[index - 1] == b'\r' && bytes.get(index) == Some(&b'\n') {
            return index - 1;
        }
        return index;
    }
    let mut last = 0;
    for (offset, _) in text.grapheme_indices(true) {
        if offset >= index {
            return if offset == index { offset } else { last };
        }
        last = offset;
    }
    if index == text.len() {
        text.len()
    } else {
        last
    }
}

/// Byte index of the grapheme boundary before `index`.
#[must_use]
pub fn previous_grapheme(text: &str, index: usize) -> usize {
    let index = snap_grapheme(text, index);
    if text.is_ascii() {
        let bytes = text.as_bytes();
        if index >= 2 && bytes[index - 2] == b'\r' && bytes[index - 1] == b'\n' {
            return index - 2;
        }
        return index.saturating_sub(1);
    }
    let mut previous = 0;
    for (offset, _) in text.grapheme_indices(true) {
        if offset >= index {
            break;
        }
        previous = offset;
    }
    previous
}

/// Byte index of the grapheme boundary after `index`.
#[must_use]
pub fn next_grapheme(text: &str, index: usize) -> usize {
    let index = snap_grapheme(text, index);
    if index >= text.len() {
        return text.len();
    }
    if text.is_ascii() {
        let bytes = text.as_bytes();
        if bytes.get(index) == Some(&b'\r') && bytes.get(index + 1) == Some(&b'\n') {
            return index + 2;
        }
        return index + 1;
    }
    text[index..]
        .graphemes(true)
        .next()
        .map_or(text.len(), |grapheme| index + grapheme.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_fast_paths_match_the_general_walks() {
        let text = "plain ascii text";
        for index in 0..=text.len() {
            assert_eq!(snap_grapheme(text, index), index);
            assert_eq!(next_grapheme(text, index), (index + 1).min(text.len()));
            assert_eq!(previous_grapheme(text, index), index.saturating_sub(1));
        }
        // Non-ASCII still clusters correctly (emoji ZWJ sequence = 1 grapheme).
        let family = "a👨‍👩‍👧‍👦b";
        assert_eq!(snap_grapheme(family, family.len()), family.len());
        assert_eq!(previous_grapheme(family, family.len()), family.len() - 1);
        assert_eq!(next_grapheme("héllo", 1), 3, "é is one grapheme (2 bytes)");
    }
}

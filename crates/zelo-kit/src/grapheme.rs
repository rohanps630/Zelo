//! Grapheme-cluster boundary helpers so editing never splits a character.

use unicode_segmentation::UnicodeSegmentation;

/// Snaps a byte index to the nearest preceding grapheme boundary.
#[must_use]
pub fn snap_grapheme(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    if index == 0 {
        return 0;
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
    text[index..]
        .graphemes(true)
        .next()
        .map_or(text.len(), |grapheme| index + grapheme.len())
}

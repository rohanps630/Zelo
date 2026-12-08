//! Deterministic property/fuzz stress over [`TextEdit`], with no extra crates.
//!
//! A seeded xorshift64\* PRNG drives 1,500 random edits mixing ASCII, CJK,
//! combining marks, ZWJ emoji, and CRLF, at arbitrary byte offsets — including
//! the middle of a multi-byte code point. Every step asserts the invariants a
//! text model must never break, so an off-by-one in a grapheme helper fails here
//! instead of shipping.

use zelo_kit::TextEdit;

/// Pieces an edit can insert: plain ASCII, CJK, combining marks, ZWJ emoji, CRLF.
const POOL: [&str; 14] = [
    "a",
    "Z",
    "0",
    " ",
    "\n",
    "\r\n",
    "é",
    "e\u{0301}",
    "日",
    "本語",
    "🎉",
    "👨‍👩‍👧‍👦",
    "🏳️‍🌈",
    "ß",
];

/// Tiny deterministic PRNG so a failure replays exactly from the seed.
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }
}

fn piece(rng: &mut Rng) -> &'static str {
    POOL[rng.below(POOL.len())]
}

/// Asserts the four invariants a text model must hold after every operation.
fn assert_legal(edit: &TextEdit, step: usize) {
    let text = edit.text();
    assert!(
        text.is_char_boundary(edit.cursor()),
        "step {step}: cursor {} splits a code point in {text:?}",
        edit.cursor()
    );
    assert!(
        text.is_char_boundary(edit.anchor()),
        "step {step}: anchor {} splits a code point in {text:?}",
        edit.anchor()
    );
    assert!(
        edit.cursor() <= text.len(),
        "step {step}: cursor past the end"
    );
    assert!(
        edit.anchor() <= text.len(),
        "step {step}: anchor past the end"
    );
    if !edit.is_multiline() {
        assert!(
            !text.contains('\n') && !text.contains('\r'),
            "step {step}: a single-line buffer kept a newline: {text:?}"
        );
    }
    if let Some((start, end)) = edit.selection() {
        assert!(start <= end, "step {step}: selection is inverted");
        assert!(text.is_char_boundary(start) && text.is_char_boundary(end));
    }
}

fn step(edit: &mut TextEdit, rng: &mut Rng) {
    let len = edit.text().len();
    let offset = rng.below(len + 1);
    match rng.below(22) {
        0 => edit.insert(piece(rng)),
        1 => edit.backspace(),
        2 => edit.delete_forward(),
        3 => edit.delete_word_backward(),
        4 => edit.move_left(rng.below(2) == 0),
        5 => edit.move_right(rng.below(2) == 0),
        6 => edit.move_word_left(rng.below(2) == 0),
        7 => edit.move_word_right(rng.below(2) == 0),
        8 => edit.move_line_start(rng.below(2) == 0),
        9 => edit.move_line_end(rng.below(2) == 0),
        10 => edit.move_line_up(rng.below(2) == 0),
        11 => edit.move_line_down(rng.below(2) == 0),
        12 => edit.select_all(),
        13 => edit.set_cursor(offset),
        14 => edit.set_anchor(offset),
        15 => {
            let clicks = 1 + rng.below(3) as u32;
            edit.pointer_down(offset, clicks);
        }
        16 => {
            edit.pointer_drag(offset);
        }
        17 => edit.pointer_up(),
        18 => {
            let text = piece(rng);
            let cursor = (rng.below(2) == 0).then_some((0, text.len()));
            edit.set_preedit(Some(text), cursor);
        }
        19 => edit.commit_preedit(),
        20 => {
            if let Some(copied) = edit.cut_text() {
                edit.paste(&copied);
            }
        }
        _ => {
            if rng.below(2) == 0 {
                edit.undo();
            } else {
                edit.redo();
            }
        }
    }
}

#[test]
fn random_single_line_edits_never_break_the_invariants() {
    for seed in [
        0x9E37_79B9_7F4A_7C15_u64,
        0x0DDB_1A5E_D312_9A0B,
        0x1234_5678_9ABC_DEF1,
    ] {
        let mut rng = Rng::new(seed);
        let mut edit = TextEdit::single_line();
        for step_index in 0..500 {
            step(&mut edit, &mut rng);
            assert_legal(&edit, step_index);
        }
        assert!(!edit.is_multiline());
    }
}

#[test]
fn random_multiline_edits_keep_newlines_and_the_invariants() {
    for seed in [0x2545_F491_4F6C_DD1D_u64, 0xACE1_9E37_79B9_7F4A] {
        let mut rng = Rng::new(seed);
        let mut edit = TextEdit::multiline();
        for step_index in 0..500 {
            step(&mut edit, &mut rng);
            assert_legal(&edit, step_index);
        }

        // A multi-line buffer keeps exactly what it is given, CRLF included.
        let mut fresh = TextEdit::multiline();
        fresh.insert("one\r\ntwo\n三");
        assert_eq!(fresh.text(), "one\r\ntwo\n三");
    }
}

#[test]
fn a_replayed_seed_reproduces_the_same_buffer() {
    let mut first = TextEdit::single_line();
    let mut left = Rng::new(0xDEAD_BEEF_CAFE_1234);
    let mut second = TextEdit::single_line();
    let mut right = Rng::new(0xDEAD_BEEF_CAFE_1234);
    for _ in 0..200 {
        step(&mut first, &mut left);
        step(&mut second, &mut right);
    }
    assert_eq!(first.text(), second.text());
    assert_eq!(first.cursor(), second.cursor());
}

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

// ---------- Shadow-model oracle (T31i) ----------

/// Plain-String model of the covered operations, computed with the
/// simplest possible rules on grapheme boundaries. The edit model must
/// match it after every step — divergence means the state machine, not
/// the segmentation, is wrong.
struct Shadow {
    text: String,
    cursor: usize,
    anchor: usize,
    multiline: bool,
}

impl Shadow {
    fn new(multiline: bool) -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            anchor: 0,
            multiline,
        }
    }
    fn selection(&self) -> Option<(usize, usize)> {
        (self.anchor != self.cursor)
            .then(|| (self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
    }
    fn filtered(&self, input: &str) -> String {
        if self.multiline {
            return input.to_owned();
        }
        let mut out = String::new();
        let mut chars = input.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\r' {
                if chars.peek() == Some(&'\n') {
                    let _ = chars.next();
                }
                out.push(' ');
            } else if c == '\n' {
                out.push(' ');
            } else {
                out.push(c);
            }
        }
        out
    }
    fn insert(&mut self, input: &str) {
        let filtered = self.filtered(input);
        if filtered.is_empty() {
            return;
        }
        if let Some((start, end)) = self.selection() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.anchor = start;
        }
        let at = self.cursor.min(self.text.len());
        self.text.insert_str(at, &filtered);
        self.cursor = at + filtered.len();
        self.anchor = self.cursor;
    }
    fn backspace(&mut self) {
        if let Some((start, end)) = self.selection() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.anchor = start;
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let start = zelo_kit::previous_grapheme(&self.text, self.cursor);
        self.text.replace_range(start..self.cursor, "");
        self.cursor = start;
        self.anchor = start;
    }
    fn delete_forward(&mut self) {
        if let Some((start, end)) = self.selection() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.anchor = start;
            return;
        }
        if self.cursor >= self.text.len() {
            return;
        }
        let end = zelo_kit::next_grapheme(&self.text, self.cursor);
        self.text.replace_range(self.cursor..end, "");
        self.anchor = self.cursor;
    }
    fn move_caret(&mut self, target: usize, extend: bool) {
        self.cursor = target;
        if !extend {
            self.anchor = target;
        }
    }
    fn move_left(&mut self, extend: bool) {
        if !extend && let Some((start, _)) = self.selection() {
            self.move_caret(start, false);
            return;
        }
        let target = zelo_kit::previous_grapheme(&self.text, self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }
    fn move_right(&mut self, extend: bool) {
        if !extend && let Some((_, end)) = self.selection() {
            self.move_caret(end, false);
            return;
        }
        let target = zelo_kit::next_grapheme(&self.text, self.cursor.min(self.text.len()));
        self.move_caret(target, extend);
    }
    fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }
    fn set_cursor(&mut self, index: usize) {
        self.cursor = zelo_kit::snap_grapheme(&self.text, index);
        self.anchor = self.cursor;
    }
}

fn shadow_step(edit: &mut TextEdit, shadow: &mut Shadow, rng: &mut Rng) {
    let offset = rng.below(shadow.text.len() + 1);
    match rng.below(8) {
        0 => {
            let piece = piece(rng);
            edit.insert(piece);
            shadow.insert(piece);
        }
        1 => {
            edit.backspace();
            shadow.backspace();
        }
        2 => {
            edit.delete_forward();
            shadow.delete_forward();
        }
        3 => {
            let extend = rng.below(2) == 0;
            edit.move_left(extend);
            shadow.move_left(extend);
        }
        4 => {
            let extend = rng.below(2) == 0;
            edit.move_right(extend);
            shadow.move_right(extend);
        }
        5 => {
            edit.select_all();
            shadow.select_all();
        }
        6 => {
            edit.set_cursor(offset);
            shadow.set_cursor(offset);
        }
        _ => {
            let piece = piece(rng);
            edit.paste(piece);
            shadow.insert(piece);
        }
    }
}

#[test]
fn shadow_model_matches_text_edit_step_for_step() {
    for multiline in [false, true] {
        for seed in [0x1111_2222_3333_u64, 0x4444_5555_6666_u64] {
            let mut rng = Rng::new(seed);
            let mut edit = if multiline {
                TextEdit::multiline()
            } else {
                TextEdit::single_line()
            };
            let mut shadow = Shadow::new(multiline);
            for step_index in 0..400 {
                shadow_step(&mut edit, &mut shadow, &mut rng);
                assert_eq!(edit.text(), shadow.text, "step {step_index} text diverged");
                assert_eq!(
                    edit.cursor(),
                    shadow.cursor,
                    "step {step_index} cursor diverged"
                );
                assert_eq!(
                    edit.anchor(),
                    shadow.anchor,
                    "step {step_index} anchor diverged"
                );
            }
        }
    }
}

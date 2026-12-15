//! Text-edit budgets and char-boundary truncation, split out of
//! `text_edit.rs` for the per-file LOC ratchet.

/// Largest buffer the edit model will hold (1 MiB), enforced on every entry
/// path (`set_text`, `insert`/paste) at a char boundary. Without a cap, a
/// huge paste — times up to 128 full-buffer undo snapshots — is an
/// unbounded-memory footgun.
pub const MAX_TEXT_BYTES: usize = 1024 * 1024;

/// Undo steps retained per edit before the oldest drops.
pub(super) const MAX_HISTORY: usize = 128;

/// Total bytes retained across undo snapshots (16 MiB budget): oldest
/// steps drop first once the budget is exceeded.
pub(super) const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;

/// Truncates `value` to at most `max` bytes, floored to a char boundary.
pub(super) fn floored_len(value: &str, max: usize) -> usize {
    if value.len() <= max {
        return value.len();
    }
    let mut end = max;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    end
}

//! Who a message mentions, the way the backend decides it (`@name` with
//! spaces allowed, case-insensitive, ending at a word boundary; plus
//! `@everyone` / `@here`). Shared by the chat (highlight) and delivery
//! (notification levels).

/// Byte length of `name` at the start of `after` when it matches there
/// (case-insensitive) and ends at a word boundary.
pub fn match_name(after: &str, name: &str) -> Option<usize> {
    let mut it = after.char_indices();
    for n in name.chars() {
        let (_, c) = it.next()?;
        if !c.to_lowercase().eq(n.to_lowercase()) {
            return None;
        }
    }
    let end = it.next().map_or(after.len(), |(i, _)| i);
    let boundary = after[end..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    boundary.then_some(end)
}

/// True when `text` mentions the user (any of `names`, spaces allowed),
/// @everyone or @here.
pub fn mentions_me(text: &str, names: &[&str]) -> bool {
    mentions(text, names, true)
}

/// [`mentions_me`], with @everyone and @here only if `everyone`.
pub fn mentions(text: &str, names: &[&str], everyone: bool) -> bool {
    text.match_indices('@').any(|(i, _)| {
        let at_word_start = text[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = &text[i + 1..];
        at_word_start
            && ((everyone && ["everyone", "here"].iter().any(|w| match_name(after, w).is_some()))
                || names.iter().any(|n| !n.trim().is_empty() && match_name(after, n).is_some()))
    })
}

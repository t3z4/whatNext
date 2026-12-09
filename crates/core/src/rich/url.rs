//! First-link extraction for message text.

/// The first `http(s)` URL in a text, if any (used for link
/// previews and the gallery's link section, so both agree).
/// The scheme match is case-insensitive, as URL schemes are,
/// and the earliest candidate in the text wins whichever
/// scheme it uses. A candidate needs a host character after
/// the scheme, so a bare `https://` in prose is not a link.
/// Trailing sentence punctuation is trimmed, while a closing
/// bracket that balances an opening one inside the URL (the
/// Wikipedia disambiguation shape) is kept.
#[must_use]
pub fn first_url(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut from = 0;
    while from < bytes.len() {
        // Earliest case-insensitive scheme start at or after `from`
        // that is not glued to a preceding alphanumeric (so
        // "xhttps://..." stays a word, not a link).
        let mut start = None;
        for i in from..bytes.len() {
            let rest = &bytes[i..];
            let scheme_len = if rest.len() >= 8 && rest[..8].eq_ignore_ascii_case(b"https://") {
                8
            } else if rest.len() >= 7 && rest[..7].eq_ignore_ascii_case(b"http://") {
                7
            } else {
                continue;
            };
            if i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
                continue;
            }
            start = Some((i, scheme_len));
            break;
        }
        let (start, scheme_len) = start?;
        let rest = &text[start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(rest.len());
        let mut url = &rest[..end];
        // Trim trailing sentence punctuation and unbalanced
        // closing brackets, one character at a time so a
        // balanced pair survives.
        while let Some(last) = url.chars().last() {
            let unbalanced = match last {
                ')' => url.matches(')').count() > url.matches('(').count(),
                ']' => url.matches(']').count() > url.matches('[').count(),
                '}' => url.matches('}').count() > url.matches('{').count(),
                _ => false,
            };
            if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'') || unbalanced {
                url = &url[..url.len() - last.len_utf8()];
            } else {
                break;
            }
        }
        // The host part must carry at least one alphanumeric.
        if url[scheme_len..].bytes().any(|b| b.is_ascii_alphanumeric()) {
            return Some(url.to_owned());
        }
        from = start + scheme_len;
    }
    None
}

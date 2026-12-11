//! The humanized backend-error table both shells share: a
//! scrubbed backend error string maps to the locale key of
//! a fixed human sentence, or to nothing when no known
//! pattern stands and the caller shows the scrubbed words
//! themselves, trimmed, because a specific honest message
//! beats a generic one. The table lives here, keyed rather
//! than worded, so the egui and GPUI shells translate the
//! same key through their own catalogs and can never drift
//! into two tables.

/// The locale key of the human sentence for a scrubbed
/// backend error, when a known pattern stands in it. The
/// caller has already scrubbed the text for display; this
/// only names the fixed sentence that replaces it in a
/// notice. The phase or status line keeps the scrubbed
/// server words, the egui rule.
#[must_use]
pub fn human_error_key(message: &str) -> Option<&'static str> {
    let m = message.to_lowercase();
    if m.contains("invalid chat address") || m.contains("invalid jid") {
        Some("error.chat_address_refused")
    } else if m.contains("no incoming call") {
        Some("error.no_call_waiting")
    } else if m.contains("already in progress") {
        Some("call.already_in_progress")
    } else if m.contains("secret") && m.contains("poll") {
        Some("error.poll_unavailable")
    } else if m.contains("timed out") || m.contains("timeout") || m.contains("network") {
        Some("error.connection_problem")
    } else if m.contains("connection closed")
        || m.contains("connection reset")
        || m.contains("broken pipe")
        || m.contains("stream closed")
    {
        Some("error.connection_dropped")
    } else if m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("401")
        || m.contains("403")
    {
        Some("error.action_refused")
    } else if m.contains("rate") && m.contains("limit") {
        Some("error.rate_limited")
    } else if m.contains("no call is in progress") || m.contains("no incoming call") {
        Some("error.no_call_in_progress")
    } else if m.contains("not a group admin") || m.contains("admin") && m.contains("required") {
        Some("error.group_admin_needed")
    } else if m.contains("item-not-found") || m.contains("not found") && m.contains("group") {
        Some("error.group_not_found")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_patterns_name_their_fixed_sentence() {
        assert_eq!(
            human_error_key("request failed: 401 unauthorized"),
            Some("error.action_refused")
        );
        assert_eq!(human_error_key("403 Forbidden"), Some("error.action_refused"));
        assert_eq!(human_error_key("dial timed out after 30s"), Some("error.connection_problem"));
        assert_eq!(human_error_key("rate limit exceeded"), Some("error.rate_limited"));
        assert_eq!(human_error_key("connection reset by peer"), Some("error.connection_dropped"));
        // No known pattern: the caller shows the scrubbed
        // words themselves.
        assert_eq!(human_error_key("pairing refused by the server"), None);
    }
}

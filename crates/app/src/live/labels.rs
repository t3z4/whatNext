//! Person and privacy labels: reaction counts, masked identifiers, person label resolution and privacy audience wording. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// Counts reactions per emoji from the actor → emoji map.
pub(crate) fn count_reactions(
    actors: &std::collections::HashMap<String, String>,
) -> Vec<(String, u32)> {
    let mut counts: std::collections::HashMap<&str, u32> = std::collections::HashMap::new();
    for emoji in actors.values() {
        *counts.entry(emoji.as_str()).or_insert(0) += 1;
    }
    let mut out: Vec<(String, u32)> = counts.into_iter().map(|(e, n)| (e.to_owned(), n)).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

// Flag changes go through `Store::set_message_flags`; nothing
// may rebuild a stored message from a UI `Message`, because
// rebuilding a store row from the UI model corrupts archived
// rows.

/// The user part of a JID (before the `@`).
pub(crate) fn jid_user_part(jid: &str) -> &str {
    // A device suffix (user:device@server) is addressing,
    // not identity: displays and masks use the bare user
    // part.
    let user = jid.split('@').next().unwrap_or(jid);
    user.split(':').next().unwrap_or(user)
}

/// A masked stand-in label for a person whose name is unknown:
/// enough of the identifier to tell rows apart, never the full
/// number or LID and never a full JID (`6281234567890@…` becomes
/// `+628 ••• 7890`; a LID is masked the same way without the
/// `+`). A user part that is not a long digit string is not a
/// phone-like identifier and is returned unchanged.
#[must_use]
pub(crate) fn masked_identifier(jid: &str) -> String {
    let user = jid_user_part(jid);
    if user.len() < 7 || !user.bytes().all(|b| b.is_ascii_digit()) {
        return user.to_owned();
    }
    let masked = format!("{} ••• {}", &user[..3], &user[user.len() - 4..]);
    if jid.ends_with("@s.whatsapp.net") {
        format!("+{masked}")
    } else {
        masked
    }
}

/// The rendered label for one member or join-request row, and
/// whether that label is a real name. The name the backend
/// carried wins (for members, the name the server rendered),
/// unless it is only the server-masked phone form, which is a
/// placeholder and not a name; next, a name this session
/// already knows for the JID (see `known_person_names`); last,
/// for a phone-number JID with a plausible subscriber number
/// the full formatted number (the label the official client
/// gives an unsaved contact), and for a LID the masked
/// identifier, since no number for it is known anywhere. A
/// phone-server user part too short to be a number (a system
/// address) takes the masked path too, never a fake `+0`.
#[must_use]
pub(crate) fn resolve_person_label(
    backend_name: &str,
    jid: &str,
    known: &HashMap<String, String>,
) -> (String, bool) {
    let backend_name = backend_name.trim();
    if !backend_name.is_empty() && !is_server_masked_phone(backend_name) {
        return (backend_name.to_owned(), true);
    }
    if let Some(name) = known.get(jid).filter(|n| !is_server_masked_phone(n)) {
        return (name.clone(), true);
    }
    if jid.ends_with("@s.whatsapp.net") && is_plausible_phone_user(jid_user_part(jid)) {
        return (format!("+{}", jid_user_part(jid)), false);
    }
    (masked_identifier(jid), false)
}

/// The fallback label for a person nothing can name: the full
/// formatted number for a phone-number JID (the label the
/// official client gives an unsaved contact), the masked
/// identifier for a LID, whose number is not known anywhere.
/// A phone-server user part too short to be a subscriber
/// number (a system address) is never formatted as a number:
/// it takes the masked path like any other non-number
/// identifier.
#[must_use]
pub(crate) fn fallback_person_label(jid: &str) -> String {
    if jid.ends_with("@s.whatsapp.net") && is_plausible_phone_user(jid_user_part(jid)) {
        format!("+{}", jid_user_part(jid))
    } else {
        masked_identifier(jid)
    }
}

/// The secondary line under a member row's label: the phone
/// number, only under a resolved name and only for a
/// number-addressed participant. A masked label never gets the
/// full number beneath it (that would undo the masking), and a
/// LID-addressed row shows no number at all, matching how
/// WhatsApp hides numbers in LID-mode groups.
#[must_use]
pub(crate) fn member_detail(jid: &str, named: bool) -> Option<String> {
    if named && jid.ends_with("@s.whatsapp.net") && is_plausible_phone_user(jid_user_part(jid)) {
        Some(format!("+{}", jid_user_part(jid)))
    } else {
        None
    }
}

/// What a fetched `readreceipts` value means for the local
/// read-receipts toggle: `all` is ON and `none` is OFF, the two
/// spellings the toggle itself writes. Any other value (or a
/// state that does not carry the category) is not the toggle's
/// to adopt and returns `None`.
#[must_use]
pub(crate) fn server_read_receipts(fetched: Option<&String>) -> Option<bool> {
    match fetched.map(String::as_str) {
        Some("all") => Some(true),
        Some("none") => Some(false),
        _ => None,
    }
}

/// The audiences one account-privacy category accepts, in cycle
/// order (protocol spellings), matching the library's validity
/// table for the categories the Privacy page shows. `online`
/// accepts only `all` and `match_last_seen`; the other four rows
/// share `all`, `contacts`, `none`. `contact_blacklist` is
/// deliberately not a stop on any cycle: it names a per-contact
/// exception list that a bare value change cannot express, and
/// sending it without the list would discard the list the phone
/// configured. The list itself is edited through
/// `BackendCommand::SetPrivacyExceptions`, never through the
/// cycle (see [`privacy_value_label`]).
#[must_use]
pub(crate) fn privacy_audiences(category: &str) -> &'static [&'static str] {
    match category {
        "online" => &["all", "match_last_seen"],
        "last" | "profile" | "status" | "groupadd" => &["all", "contacts", "none"],
        // The remaining categories the backend maps, with the
        // value sets the library validates for them: call adds
        // add `known` (people the user has messaged) between
        // everyone and contacts; messages is the two-way
        // anti-brigading choice; defense mode is a switch
        // between off and its standard level.
        "calladd" => &["all", "known", "contacts"],
        "messages" => &["all", "contacts"],
        "defense" => &["off", "on_standard"],
        _ => &[],
    }
}

/// The next audience for a privacy row, cycling within
/// [`privacy_audiences`]. A current value outside the cycle is
/// never "corrected" in place; cycling from it lands somewhere
/// valid and predictable: `contact_blacklist` (contacts with an
/// exception list this page cannot edit) advances to the stop
/// after "contacts", and any other unrecognized value restarts
/// the cycle at its first audience.
#[must_use]
pub(crate) fn next_privacy_audience(category: &str, current: &str) -> Option<&'static str> {
    let cycle = privacy_audiences(category);
    if cycle.is_empty() {
        return None;
    }
    let pos = cycle.iter().position(|v| *v == current).or_else(|| {
        // `contact_blacklist` refines the "contacts" audience, so
        // its cycle position is that of "contacts".
        if current == "contact_blacklist" {
            cycle.iter().position(|v| *v == "contacts")
        } else {
            None
        }
    });
    Some(match pos {
        Some(i) => cycle[(i + 1) % cycle.len()],
        None => cycle[0],
    })
}

/// The button label for a fetched privacy value: the audience's
/// plain name, in the wording WhatsApp itself uses. A value this
/// page does not know is shown verbatim, never silently presented
/// as a neighboring audience.
#[must_use]
pub(crate) fn privacy_value_label(value: &str) -> String {
    match value {
        "all" => "Everyone".to_owned(),
        "contacts" => "My contacts".to_owned(),
        "none" => "Nobody".to_owned(),
        "contact_blacklist" => "My contacts except…".to_owned(),
        "match_last_seen" => "Same as last seen".to_owned(),
        "known" => "Known contacts".to_owned(),
        "off" => "Off".to_owned(),
        "on_standard" => "Standard".to_owned(),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A system address on the phone-number server is never
    /// labelled as a phone number: the label paths fall
    /// through to the masked identifier instead of minting
    /// `+0`, and a named system contact carries no number
    /// detail line.
    #[test]
    fn system_address_never_labels_as_plus_zero() {
        let known: HashMap<String, String> = HashMap::new();
        let (label, named) = resolve_person_label("", "0@s.whatsapp.net", &known);
        assert_ne!(label, "+0");
        assert!(!named);
        assert_eq!(fallback_person_label("0@s.whatsapp.net"), "0");
        assert_eq!(member_detail("0@s.whatsapp.net", true), None);
    }

    /// The gate keeps the ordinary case: an unsaved contact
    /// on a real number still labels as its full number.
    #[test]
    fn real_number_still_labels_as_its_number() {
        assert_eq!(fallback_person_label("6281234567890@s.whatsapp.net"), "+6281234567890");
        assert_eq!(
            member_detail("6281234567890@s.whatsapp.net", true),
            Some("+6281234567890".to_owned())
        );
    }
}

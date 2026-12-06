//! JID and identifier helpers: numeric IDs, raw and masked identifier detection, phone formatting checks and human readable errors. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// The assistant's legacy phone-number address: a Meta AI
/// conversation created before the bot JID migration lives
/// under it, and native clients treat the number and the bot
/// address as the same contact.
pub(crate) const META_AI_CLASSIC_JID: &str = "13135550002@s.whatsapp.net";

/// Whether a chat address is a bot-server address (the `@bot`
/// server) or the assistant's classic address above. The
/// app's Meta AI chats are flagged from the address alone:
/// the backend only ever surfaces bots the server's directory
/// offers this account, so a `@bot` chat in the roster is the
/// assistant, never a lookalike contact, and the classic
/// address is the one service number native clients map to
/// the same assistant.
pub(crate) fn is_bot_chat(jid: &str) -> bool {
    jid.ends_with("@bot") || jid == META_AI_CLASSIC_JID
}

/// Stable numeric ID for a JID (FNV-1a). The UI's model uses `u64`
/// IDs; JIDs stay strings at the backend boundary.
pub(crate) fn jid_id(jid: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in jid.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub(crate) fn message_id(chat_jid: &str, proto_id: &str) -> u64 {
    jid_id(&format!("{chat_jid}/{proto_id}"))
}

/// The broadcast address statuses are delivered under. Events
/// addressed to it (a status revoke, a reaction to a status)
/// belong to the Updates feed, never to a chat: no chat row may
/// ever be built from this address.
pub(crate) const STATUS_BROADCAST_JID: &str = "status@broadcast";

/// Whether a display string is a raw identifier rather than a
/// name: nine or more characters, all digits. The same predicate
/// guards renames in the backend and the archive; identity
/// healing may only replace one of these, never a real name.
pub(crate) fn is_raw_identifier(text: &str) -> bool {
    text.len() >= 9 && text.bytes().all(|b| b.is_ascii_digit())
}

/// Whether a display string is the masked form of an identifier
/// (see [`masked_identifier`]): an optional `+`, three digits,
/// the bullet separator and the last four digits. Since the
/// backend started masking its unresolved fallbacks, a
/// masked string is a placeholder exactly like the raw form:
/// [`is_unresolved_identifier`] is the predicate the healing
/// guards actually mean, and it accepts both.
pub(crate) fn is_masked_identifier(text: &str) -> bool {
    let digits = text.strip_prefix('+').unwrap_or(text);
    if let Some((head, tail)) = digits.split_once(" ••• ") {
        if head.len() == 3
            && head.bytes().all(|b| b.is_ascii_digit())
            && tail.len() == 4
            && tail.bytes().all(|b| b.is_ascii_digit())
        {
            return true;
        }
    }
    is_server_masked_phone(text)
}

/// Whether a display string is a server-masked phone number:
/// a `+`, then only digits and mask glyphs, with at least four
/// digits and at least three mask glyphs. This is the shape
/// the WhatsApp server itself gives an unsaved contact in
/// history and participant payloads (country code and the
/// last two digits visible, every middle digit replaced by
/// one mask glyph whose codepoint varies by payload). It is a
/// placeholder exactly like the local masked form: healing
/// may replace it, and no surface may settle on it as a name.
/// A string with a letter or a space is never this shape, so
/// real names are not eaten.
pub(crate) fn is_server_masked_phone(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('+') else {
        return false;
    };
    let mut digits = 0usize;
    let mut masks = 0usize;
    for c in rest.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if matches!(c, '•' | '∙' | '․' | '·' | '●' | '∗' | '█') {
            masks += 1;
        } else {
            return false;
        }
    }
    digits >= 4 && masks >= 3
}

/// Whether a display string is an unresolved identifier in
/// either form, raw or masked: not a name, and a state identity
/// healing may replace.
pub(crate) fn is_unresolved_identifier(text: &str) -> bool {
    is_raw_identifier(text) || is_masked_identifier(text)
}

/// Whether a display string is a formatted phone number (a plus
/// sign and at least nine digits, nothing else): the state a
/// direct chat's title sits in after the LID-to-phone heal,
/// before any name is known. It is a healable state like a raw
/// identifier, not a resolved name: when the contact's name
/// arrives later, it must still be able to replace the number.
pub(crate) fn is_formatted_phone(text: &str) -> bool {
    text.len() >= 10 && text.starts_with('+') && text[1..].bytes().all(|b| b.is_ascii_digit())
}

/// Maps a backend error string to a human sentence for the
/// notice banner. The caller (the BackendEvent::Error arm) has
/// already scrubbed the text for display; this function only
/// rewrites the known patterns to fixed sentences and passes the
/// rest through, trimmed, because a specific honest message beats
/// a generic one.
pub(crate) fn human_error(message: &str) -> String {
    let m = message.to_lowercase();
    if m.contains("invalid chat address") || m.contains("invalid jid") {
        "That chat address was not accepted. The message was not sent.".to_owned()
    } else if m.contains("no incoming call") {
        "There is no call waiting to answer.".to_owned()
    } else if m.contains("already in progress") {
        "A call is already in progress.".to_owned()
    } else if m.contains("secret") && m.contains("poll") {
        "This poll cannot be voted on from whatNext right now.".to_owned()
    } else if m.contains("timed out") || m.contains("timeout") || m.contains("network") {
        "The connection had a problem. Check your internet and try again.".to_owned()
    } else if m.contains("connection closed")
        || m.contains("connection reset")
        || m.contains("broken pipe")
        || m.contains("stream closed")
    {
        "The connection dropped. Check your internet and try again.".to_owned()
    } else if m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("401")
        || m.contains("403")
    {
        "WhatsApp refused that action for this account.".to_owned()
    } else if m.contains("rate") && m.contains("limit") {
        "WhatsApp is rate limiting this account. Wait a while and try again.".to_owned()
    } else if m.contains("no call is in progress") || m.contains("no incoming call") {
        "There is no call in progress.".to_owned()
    } else if m.contains("not a group admin") || m.contains("admin") && m.contains("required") {
        "That action needs a group admin.".to_owned()
    } else if m.contains("item-not-found") || m.contains("not found") && m.contains("group") {
        "That group could not be found. It may have been deleted or the link revoked.".to_owned()
    } else {
        message.trim().to_owned()
    }
}

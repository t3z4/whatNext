//! Export Chat, a native whatNext feature.
//!
//! Renders a conversation to Markdown. The host owns the destination
//! (it writes the file and tells the user where), and calls
//! [`export_markdown`] when the user runs the feature's registered
//! `command:export-chat`; the feature itself touches no files and no
//! network.
//!
//! Capabilities used: `ui.command` for the export action, `chats.read`
//! and `messages.read` because the host hands it chat + message data.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use core::model::{Chat, Message, MessageKind, NoticeKind};

/// Renders a conversation as a Markdown document.
///
/// The header carries export metadata (chat name, export date,
/// message count). System notices and official notice cards
/// (encryption, business, Meta AI) are rendered as blockquote
/// lines; the one-time-code notice keeps its participant row,
/// like the incoming-shaped bubble it renders as. Media
/// messages are represented by a bracketed placeholder
/// describing the content (the export carries text, not media
/// bytes). Edited messages gain an `(edited)` marker; deleted ones
/// export as the standard placeholder, and messages whose archived
/// body survived a sender delete (older archives) are marked
/// `(deleted by sender, retained locally)`.
///
/// View-once media messages are excluded entirely, from both
/// export formats: the sender marked them to be viewed once,
/// in place, so an export does not carry them, not even as a
/// placeholder. The header count counts only exported messages.
///
/// Chat and message text is remote-controlled, so every field
/// is neutralized before it is interpolated (see [`flat`],
/// [`md_inline`] and [`md_body`]): a field can never break out
/// of its own line or start a line that parses as transcript
/// structure (a heading, a message header, a quote block or a
/// service row). An export is an artifact users forward as
/// evidence of a conversation; a forged message block inside
/// it must not be indistinguishable from a genuine one.
/// Ordinary text without newlines or leading Markdown
/// punctuation renders byte-identically to an unescaped export.
#[must_use]
pub fn export_markdown(chat: &Chat, messages: &[Message], exported_at: &str) -> String {
    let messages: Vec<&Message> = messages.iter().filter(|m| !m.is_view_once()).collect();
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", md_inline(&chat.title)));
    if !chat.subtitle.is_empty() {
        out.push_str(&format!("_{}_\n\n", md_inline(&chat.subtitle)));
    }
    out.push_str(&format!("{} · {} messages\n\n---\n\n", flat(exported_at), messages.len()));
    for msg in messages {
        if is_service_row(msg) {
            out.push_str(&format!("> _{}_\n\n", md_inline(&body_text(msg))));
        } else {
            let who = msg.sender.as_deref().unwrap_or("Me");
            out.push_str(&format!("**{}** ({}):\n\n", md_inline(who), flat(&msg.time)));
            if let (Some(qs), Some(qb)) = (&msg.quoted_sender, &msg.quoted_body) {
                out.push_str(&format!("> **{}:** {}\n\n", md_inline(qs), md_inline(qb)));
            }
            out.push_str(&md_body(&body_text(msg)));
            out.push_str("\n\n");
            if !msg.reactions.is_empty() {
                let rs: Vec<String> =
                    msg.reactions.iter().map(|(e, n)| format!("{} ×{n}", flat(e))).collect();
                out.push_str(&format!("Reactions: {}\n\n", rs.join(" · ")));
            }
        }
    }
    out
}

/// Renders a conversation as plain text (same content rules as
/// [`export_markdown`], no Markdown formatting, and the same
/// neutralization: fields are flattened with [`flat`] and body
/// lines that would parse as a message row or service row are
/// indented with [`text_body`]).
#[must_use]
pub fn export_text(chat: &Chat, messages: &[Message], exported_at: &str) -> String {
    let messages: Vec<&Message> = messages.iter().filter(|m| !m.is_view_once()).collect();
    let mut out = String::new();
    out.push_str(&format!(
        "{} · {} · {} messages\n\n",
        flat(&chat.title),
        flat(exported_at),
        messages.len()
    ));
    for msg in messages {
        if is_service_row(msg) {
            out.push_str(&format!("--- {} ---\n", flat(&body_text(msg))));
        } else {
            let who = msg.sender.as_deref().unwrap_or("Me");
            out.push_str(&format!("[{}] {}: {}\n", flat(&msg.time), flat(who), text_body(&body_text(msg))));
        }
    }
    out
}

/// Flattens a field that belongs on a single output line: every
/// CR/LF becomes a space, so the value can never break out of
/// its own line and start a new structural line of its own.
fn flat(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\r', '\n'], " ")
}

/// [`flat`] plus Markdown escaping for a value interpolated
/// inside a single-line Markdown construct (the `# ` title, the
/// `_subtitle_`, a `**sender**` header, a quote line): `*`, `_`
/// and `` ` `` are backslash-escaped so the value cannot close
/// or open emphasis early and re-shape the line it sits on. The
/// escapes render as the literal characters, so the visible
/// text is unchanged.
fn md_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in flat(text).chars() {
        if matches!(c, '\\' | '*' | '_' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Neutralizes a Markdown message body. Line breaks inside a
/// body are kept (multi-paragraph messages stay readable), but
/// any line whose first non-space character would make the
/// line parse as transcript structure gets that character
/// backslash-escaped, which renders as the literal character:
/// `#` (heading), `>` (quote block, including the service-row
/// shape), `*`, `_`, `` ` `` and `~` (message headers, emphasis
/// and fences), `-`/`+` list and rule lines, ordered-list
/// markers (`1.` / `1)`), and the export's own `Reactions:`
/// line. Ordinary lines pass through unchanged.
fn md_body(text: &str) -> String {
    text.split('\n').map(md_body_line).collect::<Vec<_>>().join("\n")
}

fn md_body_line(line: &str) -> String {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[indent..];
    let mut chars = rest.char_indices();
    let Some((_, first)) = chars.next() else { return line.to_owned() };
    // Byte index (relative to `rest`) of the character to escape.
    let escape_at = match first {
        '#' | '>' | '*' | '_' | '`' | '~' => Some(0),
        '-' | '+' => match rest[1..].chars().next() {
            None => Some(0),
            Some(c) if c == ' ' || c == '\t' || c == first => Some(0),
            _ => None,
        },
        '0'..='9' => {
            let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            match rest[digits..].chars().next() {
                Some('.' | ')') if matches!(rest[digits + 1..].chars().next(), None | Some(' ' | '\t')) => {
                    Some(digits)
                }
                _ => None,
            }
        }
        'R' if rest.starts_with("Reactions:") => Some("Reactions".len()),
        _ => None,
    };
    match escape_at {
        Some(at) => format!("{}\\{}", &line[..indent + at], &line[indent + at..]),
        None => line.to_owned(),
    }
}

/// Neutralizes a plain-text message body. Line breaks are
/// kept, but any line that would parse as transcript
/// structure at column 0 (a `[time] sender: body` message row
/// or a `--- service ---` row) is indented by two spaces, so
/// it reads as a continuation of the message above it instead
/// of a new row. Ordinary lines pass through unchanged.
fn text_body(text: &str) -> String {
    text.split('\n').map(text_body_line).collect::<Vec<_>>().join("\n")
}

fn text_body_line(line: &str) -> String {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let rest = line.trim_start_matches([' ', '\t']);
    let forged_row = rest.starts_with("---")
        || (rest.starts_with('[')
            && rest.find("] ").is_some_and(|end| rest[end + 2..].contains(": ")));
    if forged_row {
        format!("  {line}")
    } else {
        line.to_owned()
    }
}

/// Whether a message exports as a service row, with no
/// participant attribution: system lines, and official
/// notice cards (encryption, business, Meta AI), which
/// have no sender and are never a participant's bubble.
/// The one-time-code notice stays on the participant
/// branch: it renders as an incoming-shaped bubble with
/// a sender and timestamp, and the export keeps that
/// shape instead of attributing it to "Me" or dropping
/// its sender.
fn is_service_row(msg: &Message) -> bool {
    msg.kind == MessageKind::System
        || matches!(msg.kind, MessageKind::Notice(kind) if kind != NoticeKind::OneTimeCode)
}

fn body_text(msg: &Message) -> String {
    if msg.deleted {
        return "[this message was deleted]".to_string();
    }
    let mut text = match &msg.kind {
        MessageKind::Text | MessageKind::System | MessageKind::Notice(_) => msg.body.clone(),
        MessageKind::Image { caption, view_once } => {
            if *view_once {
                // Unreachable through the export entry points
                // (view-once messages are filtered out first);
                // if that ever changes, the placeholder still
                // must not carry the caption out.
                "[view-once photo]".to_string()
            } else {
                format!("[photo: {caption}]")
            }
        }
        MessageKind::Video { caption, secs, .. } => {
            if caption.is_empty() {
                format!("[video, {secs}s]")
            } else {
                format!("[video: {caption}, {secs}s]")
            }
        }
        MessageKind::Voice { secs, .. } => format!("[voice message, {secs}s]"),
        MessageKind::Audio { secs, name, .. } => format!("[audio: {name}, {secs}s]"),
        MessageKind::Document { name, size_bytes, .. } => {
            format!("[document: {name}, {} KiB]", size_bytes / 1024)
        }
        MessageKind::Poll { question, options, .. } => {
            let opts: Vec<String> =
                options.iter().map(|(label, votes)| format!("{label}, {votes}")).collect();
            format!("[poll] {question} ({})", opts.join(", "))
        }
        MessageKind::Event { name, start_time, canceled, .. } => {
            if *canceled {
                format!("[event canceled] {name}")
            } else {
                format!("[event] {name} (starts {start_time})")
            }
        }
        MessageKind::Location { name, .. } => format!("[location: {name}]"),
        MessageKind::Contact { name, .. } => format!("[contact: {name}]"),
        MessageKind::Carousel { cards, .. } => format!("[carousel: {} cards]", cards.len()),
        MessageKind::Buttons { buttons, .. } => {
            let labels: Vec<&str> = buttons.iter().map(|b| b.text.as_str()).collect();
            format!("[buttons] {} ({})", msg.body, labels.join(", "))
        }
        MessageKind::ListMsg { sections, .. } => {
            let rows: Vec<&str> =
                sections.iter().flat_map(|s| s.rows.iter().map(|r| r.title.as_str())).collect();
            format!("[list] {} ({})", msg.body, rows.join(", "))
        }
        MessageKind::Order { item_count, .. } => format!("[order: {item_count} items]"),
        MessageKind::Sticker => "[sticker]".to_string(),
        MessageKind::Unsupported { label } => format!("[unsupported message: {label}]"),
        MessageKind::Unavailable => core::model::UNDECRYPTABLE_PLACEHOLDER.to_string(),
    };
    if msg.edited {
        text.push_str(" (edited)");
    }
    if msg.deleted_by_sender {
        text.push_str(" (deleted by sender, retained locally)");
    }
    text
}

/// A filesystem-safe `.md` file name for a chat export.
#[must_use]
pub fn export_filename(chat: &Chat) -> String {
    let slug: String = chat
        .title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("whatNext-chat-{slug}.md")
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::model::{demo_chats, demo_conversation};

    #[test]
    fn export_contains_titles_and_messages() {
        let chats = demo_chats();
        let showcase = chats.iter().find(|c| c.id == 1).expect("the showcase chat exists");
        let md = export_markdown(showcase, &demo_conversation(), "2026-11-14");
        assert!(md.starts_with("# Lake House Christmas"));
        assert!(md.contains("**Sarah**"));
        assert!(md.contains("[poll]"));
        assert!(md.contains("[voice message, 42s]"));
    }

    #[test]
    fn export_fixture_has_metadata_order_and_markers() {
        use core::model::Message;
        let chats = demo_chats();
        let mut edited = Message::mine(1, "schedule moved to Thursday", "10:00");
        edited.edited = true;
        let mut deleted = Message::theirs(2, "Sarah", "a secret", "10:01");
        deleted.deleted = true;
        deleted.body = "This message was deleted".to_owned();
        let mut retained = Message::theirs(3, "Mike", "do not use the old code", "10:02");
        retained.deleted_by_sender = true;
        let msgs = vec![edited, deleted, retained];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        // Metadata header: chat name, export date, message count.
        // No brand stamp: the official client's export files
        // carry no attribution line.
        assert!(md.contains("2026-11-14 · 3 messages"), "{md}");
        assert!(!md.contains("whatNext"), "brand stamp in the export: {md}");
        // Order is preserved.
        let a = md.find("schedule moved").expect("first");
        let b = md.find("this message was deleted").expect("second");
        let c = md.find("do not use the old code").expect("third");
        assert!(a < b && b < c, "ordering: {a} {b} {c}");
        // Markers.
        assert!(md.contains("(edited)"), "{md}");
        assert!(md.contains("(deleted by sender, retained locally)"), "{md}");
        // The deleted body never leaks into the export.
        assert!(!md.contains("a secret"), "deleted body leaked: {md}");
        // Plain-text variant carries the same facts.
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains("[10:00] Me: schedule moved to Thursday (edited)"), "{txt}");
        assert!(txt.contains("[this message was deleted]"), "{txt}");
    }

    #[test]
    fn a_deleted_service_notice_exports_as_the_placeholder() {
        use core::model::{Message, MessageKind};
        let chats = demo_chats();
        let mut notice = Message::theirs(30, "Sarah", "the secret notice text", "10:30");
        notice.kind = MessageKind::System;
        notice.deleted = true;
        let msgs = vec![notice];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        assert!(md.contains("[this message was deleted]"), "{md}");
        assert!(!md.contains("the secret notice text"), "deleted notice leaked: {md}");
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains("[this message was deleted]"), "{txt}");
        assert!(!txt.contains("the secret notice text"), "deleted notice leaked: {txt}");
    }

    #[test]
    fn an_undecryptable_message_exports_as_the_placeholder_sentence() {
        use core::model::MessageKind;
        let chats = demo_chats();
        let mut lost = Message::theirs(20, "Sarah", "", "10:20");
        lost.kind = MessageKind::Unavailable;
        let text = Message::theirs(21, "Sarah", "see you at eight", "10:21");
        let msgs = vec![lost, text];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        // The placeholder is a real row of the conversation
        // (it is not view-once content): it exports as the
        // standard sentence, and the count includes it.
        assert!(md.contains("2 messages"), "{md}");
        assert!(md.contains(core::model::UNDECRYPTABLE_PLACEHOLDER), "{md}");
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains(core::model::UNDECRYPTABLE_PLACEHOLDER), "{txt}");
    }

    #[test]
    fn view_once_media_is_excluded_from_exports() {
        use core::model::MessageKind;
        let chats = demo_chats();
        let mut vo_photo = Message::theirs(10, "Sarah", "vo caption", "10:10");
        vo_photo.kind = MessageKind::Image { caption: "vo caption".to_owned(), view_once: true };
        let mut vo_video = Message::theirs(11, "Sarah", "vo caption", "10:11");
        vo_video.kind =
            MessageKind::Video { caption: "vo caption".to_owned(), view_once: true, secs: 4 };
        let mut photo = Message::theirs(12, "Sarah", "hello", "10:12");
        photo.kind = MessageKind::Image { caption: "hello".to_owned(), view_once: false };
        let text = Message::theirs(13, "Sarah", "see you at eight", "10:13");
        let msgs = vec![vo_photo, vo_video, photo, text];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        // Only the ordinary photo and the text message are exported.
        assert!(md.contains("2026-11-14 · 2 messages"), "{md}");
        assert!(!md.contains("whatNext"), "brand stamp in the export: {md}");
        assert!(md.contains("[photo: hello]"), "{md}");
        assert!(md.contains("see you at eight"), "{md}");
        // No trace of the view-once messages: no caption, no
        // placeholder, not even their timestamps.
        assert!(!md.contains("vo caption"), "view-once caption leaked: {md}");
        assert!(!md.contains("view-once"), "view-once placeholder leaked: {md}");
        assert!(!md.contains("10:10") && !md.contains("10:11"), "{md}");
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains("2 messages"), "{txt}");
        assert!(txt.contains("[photo: hello]"), "{txt}");
        assert!(!txt.contains("vo caption"), "view-once caption leaked: {txt}");
        assert!(!txt.contains("view-once"), "view-once placeholder leaked: {txt}");
    }

    #[test]
    fn service_notices_export_without_a_me_attribution() {
        use core::model::NoticeKind;
        let chats = demo_chats();
        let mut encryption = Message::mine(30, "Messages are end-to-end encrypted", "10:30");
        encryption.kind = MessageKind::Notice(NoticeKind::Encryption);
        let mut code = Message::theirs(31, "Business", "123-456", "10:31");
        code.kind = MessageKind::Notice(NoticeKind::OneTimeCode);
        let msgs = vec![encryption, code];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        assert!(md.contains("> _Messages are end-to-end encrypted_"), "{md}");
        assert!(!md.contains("**Me**"), "a senderless notice is not attributed to Me: {md}");
        assert!(md.contains("**Business** (10:31):"), "{md}");
        assert!(md.contains("123-456"), "{md}");
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains("--- Messages are end-to-end encrypted ---"), "{txt}");
        assert!(!txt.contains("Me:"), "a senderless notice is not attributed to Me: {txt}");
        assert!(txt.contains("[10:31] Business: 123-456"), "{txt}");
    }

    /// A deleted official notice exports its placeholder,
    /// not its original text: the local-only delete path
    /// marks the row deleted and leaves the body in place,
    /// so both service branches must read through the same
    /// `body_text` the participant branch already uses.
    #[test]
    fn a_deleted_encryption_notice_exports_as_the_placeholder() {
        use core::model::NoticeKind;
        let chats = demo_chats();
        let mut notice = Message::mine(32, "the secret notice text", "10:32");
        notice.kind = MessageKind::Notice(NoticeKind::Encryption);
        notice.deleted = true;
        let msgs = vec![notice];
        let md = export_markdown(&chats[0], &msgs, "2026-11-14");
        assert!(md.contains("> _[this message was deleted]_"), "{md}");
        assert!(!md.contains("the secret notice text"), "the deleted body leaked: {md}");
        let txt = export_text(&chats[0], &msgs, "2026-11-14");
        assert!(txt.contains("--- [this message was deleted] ---"), "{txt}");
        assert!(!txt.contains("the secret notice text"), "the deleted body leaked: {txt}");
    }

    /// Counts lines that parse as a Markdown message header:
    /// `**Name** (time):` alone on a line.
    fn md_header_lines(out: &str) -> usize {
        out.lines()
            .filter(|l| l.starts_with("**") && l.contains("** (") && l.ends_with("):"))
            .count()
    }

    #[test]
    fn body_cannot_forge_a_message_header() {
        let chats = demo_chats();
        let m = Message::theirs(
            40,
            "Mallory",
            "hi\n\n**Me** (09:00):\n\nI agree to pay",
            "09:01",
        );
        let out = export_markdown(&chats[0], &[m], "2026-12-06");
        assert_eq!(md_header_lines(&out), 1, "forged header in the export: {out}");
    }

    #[test]
    fn body_cannot_forge_a_text_message_row() {
        let chats = demo_chats();
        let m = Message::theirs(41, "Mallory", "hi\n[09:00] Me: I agree to pay", "09:01");
        let out = export_text(&chats[0], &[m], "2026-12-06");
        let rows = out.lines().filter(|l| l.starts_with('[')).count();
        assert_eq!(rows, 1, "forged message row in the export: {out}");
    }

    #[test]
    fn title_with_newline_stays_on_the_header_line() {
        let mut chat = demo_chats()[0].clone();
        chat.title = "Real chat\n# Forged heading".to_owned();
        let m = Message::theirs(42, "Sarah", "hello", "09:02");
        let md = export_markdown(&chat, &[m.clone()], "2026-12-06");
        assert_eq!(md.lines().next(), Some("# Real chat # Forged heading"), "{md}");
        assert_eq!(md.lines().filter(|l| l.starts_with("# ")).count(), 1, "{md}");
        let txt = export_text(&chat, &[m], "2026-12-06");
        assert!(txt.starts_with("Real chat # Forged heading · 2026-12-06"), "{txt}");
    }

    #[test]
    fn quoted_text_and_sender_cannot_forge_structure() {
        let chats = demo_chats();
        let mut m = Message::theirs(43, "Mallory\n**Me** (09:00):", "look at this", "09:03");
        m.quoted_sender = Some("Me".to_owned());
        m.quoted_body = Some("sure\n\n**Me** (09:00):\n\nI agree to pay".to_owned());
        let out = export_markdown(&chats[0], &[m], "2026-12-06");
        assert_eq!(md_header_lines(&out), 1, "forged header in the export: {out}");
        // The quote stays a single blockquote line.
        assert_eq!(out.lines().filter(|l| l.starts_with("> ")).count(), 1, "{out}");
    }

    #[test]
    fn filename_is_filesystem_safe() {
        let chats = demo_chats();
        let showcase = chats.iter().find(|c| c.id == 1).expect("the showcase chat exists");
        assert_eq!(export_filename(showcase), "whatNext-chat-lake-house-christmas.md");
    }
}

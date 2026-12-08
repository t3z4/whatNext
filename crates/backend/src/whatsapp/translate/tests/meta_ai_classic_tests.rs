//! The classic Meta AI chat: the assistant under its legacy
//! phone-number address (`13135550002@s.whatsapp.net`), the
//! form a conversation created before the bot JID migration
//! keeps. Native clients know the number and the bot address
//! (`867051314767696@bot`) are the same contact (whatsmeow
//! keeps both JIDs as constants; Android converts the phone
//! JID to the bot JID on the outgoing path). These tests pin
//! what that means here: the address resolves to the name
//! "Meta AI", and the assistant's answer payloads file as
//! ordinary text messages in this chat too, not only in
//! `@bot` chats.

use super::{history_message, structured_text, IdentityBook};
use crate::LiveMessageKind;
use whatsapp_rust::prelude::wa;
use whatsapp_rust::prelude::MessageField;

const CLASSIC: &str = "13135550002@s.whatsapp.net";
const BOT: &str = "867051314767696@bot";

/// Builds one stored bot-reply chunk payload: a MESSAGE_EDIT
/// protocol message whose edited message is an AI rich
/// response with the given text parts, the shape a streamed
/// Meta AI answer is stored and synced in.
fn rich_chunk_message(parts: &[&str]) -> wa::Message {
    let mut rich = wa::AIRichResponseMessage::default();
    rich.submessages = parts
        .iter()
        .map(|text| {
            let mut sub = wa::AIRichResponseSubMessage::default();
            sub.message_text = Some((*text).to_owned());
            sub
        })
        .collect();
    let mut edited = wa::Message::default();
    edited.rich_response_message = MessageField::some(rich);
    let mut key = wa::MessageKey::default();
    key.id = Some("PROMPT1".to_owned());
    key.remote_jid = Some(CLASSIC.to_owned());
    let mut protocol = wa::message::ProtocolMessage::default();
    protocol.r#type = Some(wa::message::protocol_message::Type::MESSAGE_EDIT);
    protocol.key = MessageField::some(key);
    protocol.edited_message = MessageField::some(edited);
    let mut msg = wa::Message::default();
    msg.protocol_message = MessageField::some(protocol);
    msg
}

fn history_info(id: &str, message: wa::Message) -> wa::WebMessageInfo {
    let mut key = wa::MessageKey::default();
    key.id = Some(id.to_owned());
    key.from_me = Some(false);
    key.remote_jid = Some(CLASSIC.to_owned());
    let mut info = wa::WebMessageInfo::default();
    info.key = MessageField::some(key);
    info.message = MessageField::some(message);
    info.message_timestamp = Some(1_796_008_100);
    info
}

/// The well-known name resolves for both of the assistant's
/// addresses, and a direct chat with the classic address
/// titles from it: the number is never the settled title when
/// the address itself names the contact.
#[test]
fn the_classic_meta_ai_address_resolves_to_meta_ai() {
    let book = IdentityBook::default();
    assert_eq!(book.name_for(CLASSIC).as_deref(), Some("Meta AI"));
    assert_eq!(book.name_for(BOT).as_deref(), Some("Meta AI"));
    assert_eq!(book.dm_title(CLASSIC, None), "Meta AI");
    assert_eq!(book.sender_label(CLASSIC, ""), "Meta AI");
}

/// The well-known name is a floor, not an override: a name
/// the owner saved for the number still wins, the same
/// precedence the book gives every saved contact name.
#[test]
fn a_saved_name_still_wins_over_the_well_known_name() {
    let mut book = IdentityBook::default();
    book.note_saved(CLASSIC, "My Assistant");
    assert_eq!(book.name_for(CLASSIC).as_deref(), Some("My Assistant"));
}

/// An ordinary person's number resolves to no well-known
/// name: the special case is the one service address, never
/// a pattern over numbers.
#[test]
fn an_ordinary_number_has_no_well_known_name() {
    let book = IdentityBook::default();
    assert_eq!(book.name_for("13135550003@s.whatsapp.net"), None);
    assert_eq!(book.name_for("6281234567890@s.whatsapp.net"), None);
}

/// A Meta AI answer stored as a streamed-reply chunk payload
/// files in history as a text message carrying the answer's
/// words, under the entry's own ID and the assistant's name:
/// never as an unsupported placeholder (the owner's report:
/// his synced Meta AI answers rendered "This message is not
/// supported").
#[test]
fn a_stored_bot_chunk_in_history_files_as_text() {
    let book = IdentityBook::default();
    let info = history_info(
        "REPLY1",
        rich_chunk_message(&["Photosynthesis is", "how plants make food."]),
    );
    let mut resolved: Vec<(String, String)> = Vec::new();
    let msg = history_message(CLASSIC, &info, &book, &mut resolved)
        .expect("the stored chunk files as a message");
    assert!(matches!(msg.kind, LiveMessageKind::Text), "got {:?}", msg.kind);
    assert_eq!(msg.body, "Photosynthesis is\nhow plants make food.");
    assert_eq!(msg.sender.as_deref(), Some("Meta AI"));
    assert!(!msg.from_me);
}

/// A textless stored chunk (the stream's first chunk can
/// carry no text parts yet) files nothing in history: no
/// empty bubble and no unsupported placeholder takes its
/// place.
#[test]
fn a_textless_stored_chunk_files_nothing() {
    let book = IdentityBook::default();
    let info = history_info("REPLY1", rich_chunk_message(&[]));
    let mut resolved: Vec<(String, String)> = Vec::new();
    let msg = history_message(CLASSIC, &info, &book, &mut resolved);
    if let Some(msg) = msg {
        assert!(
            !matches!(msg.kind, LiveMessageKind::Unsupported(_)),
            "a textless chunk must not become an unsupported placeholder, got {:?}",
            msg.kind
        );
        assert!(msg.body.trim().is_empty(), "a textless chunk files no words");
    }
}

/// A bot-invoke-wrapped rich response recovers its text in
/// history too: the library's base-message walk already
/// peels the bot invoke envelope, so the rich response's
/// words are the message's body. Pinned as a regression
/// guard for the classic chat: this shape was never the
/// broken one (the stored chunk payload above was), and it
/// must not become one.
#[test]
fn a_bot_invoke_wrapped_rich_response_recovers_its_text() {
    let mut rich = wa::AIRichResponseMessage::default();
    let mut sub = wa::AIRichResponseSubMessage::default();
    sub.message_text = Some("Wrapped answer.".to_owned());
    rich.submessages = vec![sub];
    let mut inner = wa::Message::default();
    inner.rich_response_message = MessageField::some(rich);
    let mut invoke = wa::message::FutureProofMessage::default();
    invoke.message = MessageField::some(inner);
    let mut msg = wa::Message::default();
    msg.bot_invoke_message = MessageField::some(invoke);
    assert_eq!(structured_text(&msg).as_deref(), Some("Wrapped answer."));

    let book = IdentityBook::default();
    let info = history_info("REPLY9", msg);
    let mut resolved: Vec<(String, String)> = Vec::new();
    let filed = history_message(CLASSIC, &info, &book, &mut resolved)
        .expect("the wrapped answer files as a message");
    assert!(matches!(filed.kind, LiveMessageKind::Text), "got {:?}", filed.kind);
    assert_eq!(filed.body, "Wrapped answer.");
}

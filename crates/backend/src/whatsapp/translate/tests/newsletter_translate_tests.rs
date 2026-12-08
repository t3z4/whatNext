use super::translate_newsletter_message;
use whatsapp_rust::prelude::wa;

const CHANNEL_JID: &str = "120363012345678901@newsletter";
const CHANNEL_NAME: &str = "Arxhi Wanna Be Modder";

/// A channel history entry shaped like the server's: a text post
/// with no admin profile unless one is named, from a follower's
/// point of view unless it is the viewer's own post.
fn text_entry(is_sender: bool, admin_name: Option<&str>) -> whatsapp_rust::NewsletterMessage {
    let mut proto = wa::Message::default();
    proto.conversation = Some("A channel post".to_owned());
    whatsapp_rust::NewsletterMessage::builder()
        .message_id(whatsapp_rust::MessageId::new("3EB0TEST").expect("fixture message id"))
        .server_id(7)
        .timestamp(1_700_000_000)
        .message_type(whatsapp_rust::NewsletterMessageType::Text)
        .edit(whatsapp_rust::wacore::types::message::EditAttribute::Empty)
        .is_sender(is_sender)
        .message(proto)
        .maybe_admin_profile(admin_name.map(|name| {
            whatsapp_rust::NewsletterAdminProfile::builder().name(name.to_owned()).build()
        }))
        .is_wamo_sub(false)
        .build()
}

/// RIF-243: a post without an admin profile must carry the
/// channel's name as its sender, never none. A sender of none
/// reads as the viewer's own message, so every such post
/// rendered as a green outgoing bubble.
#[test]
fn a_post_without_an_admin_profile_carries_the_channel_name() {
    let live = translate_newsletter_message(CHANNEL_JID, CHANNEL_NAME, &text_entry(false, None));
    assert_eq!(live.sender.as_deref(), Some(CHANNEL_NAME));
    assert!(!live.from_me);
}

#[test]
fn an_own_post_keeps_no_sender() {
    let live = translate_newsletter_message(CHANNEL_JID, CHANNEL_NAME, &text_entry(true, None));
    assert_eq!(live.sender, None);
    assert!(live.from_me);
}

#[test]
fn an_admin_profile_name_wins_over_the_channel_name() {
    let live = translate_newsletter_message(
        CHANNEL_JID,
        CHANNEL_NAME,
        &text_entry(false, Some("City Desk")),
    );
    assert_eq!(live.sender.as_deref(), Some("City Desk"));
    assert!(!live.from_me);
}

#[test]
fn no_name_at_all_falls_back_to_a_masked_identifier() {
    let live = translate_newsletter_message(CHANNEL_JID, "", &text_entry(false, None));
    assert_eq!(live.sender.as_deref(), Some("120 ••• 8901"));
    assert!(!live.from_me);
}

/// RIF-216: the history entry's view counter reaches the
/// app when the server reported it (admins only), and an
/// absent counter stays absent instead of reading as zero.
#[test]
fn the_view_counter_rides_the_history_entry() {
    let mut entry = text_entry(true, None);
    entry.views_count = Some(1_240);
    let live = translate_newsletter_message(CHANNEL_JID, CHANNEL_NAME, &entry);
    assert_eq!(live.views_count, Some(1_240));

    let live = translate_newsletter_message(CHANNEL_JID, CHANNEL_NAME, &text_entry(false, None));
    assert_eq!(live.views_count, None);
}

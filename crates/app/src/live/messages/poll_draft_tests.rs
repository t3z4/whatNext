//! Poll drafts sent from the live composer: the CreatePoll
//! command a regular draft produces (the native builder has
//! no quiz mode, so no correct answer is ever carried), and
//! the refusal to send an incomplete draft. The harness is
//! the reaction tests' live app.

use super::reaction_tests::live_app;
use super::*;
use crate::live::jid_id;

const DM_JID: &str = "6281234567890@s.whatsapp.net";

/// A regular draft sends CreatePoll with the multiple
/// toggle as set, blank draft rows dropped, and no correct
/// answer: the builder cannot produce a quiz.
#[test]
fn a_poll_draft_sends_create_poll_without_a_correct_answer() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    let chat_id = jid_id(DM_JID);
    app.chatlist.selected_chat = chat_id;
    app.session.live.as_mut().unwrap().jids.insert(chat_id, DM_JID.to_owned());
    app.conversation.composer.poll_draft = Some(crate::state::PollDraft {
        question: "Capital of France?".to_owned(),
        options: vec![String::new(), "London".to_owned(), "Paris".to_owned()],
        multiple: true,
        channel: None,
    });
    app.send_poll_draft();
    assert!(app.conversation.composer.poll_draft.is_none(), "the draft is consumed");
    let sent = std::iter::from_fn(|| cmd_rx.try_recv().ok())
        .find_map(|cmd| match cmd {
            backend::BackendCommand::CreatePoll { options, multiple, correct, .. } => {
                Some((options, multiple, correct))
            }
            _ => None,
        })
        .expect("a CreatePoll command was sent");
    assert_eq!(sent.0, vec!["London".to_owned(), "Paris".to_owned()]);
    assert!(sent.1, "the multiple toggle is sent as set");
    assert_eq!(sent.2, None, "a builder poll carries no correct answer");
}

/// An incomplete draft is not sent: the draft comes back
/// with the instruction notice.
#[test]
fn an_incomplete_poll_draft_is_not_sent() {
    let (mut app, _tx, _ctx, cmd_rx) = live_app();
    let chat_id = jid_id(DM_JID);
    app.chatlist.selected_chat = chat_id;
    app.session.live.as_mut().unwrap().jids.insert(chat_id, DM_JID.to_owned());
    app.conversation.composer.poll_draft = Some(crate::state::PollDraft {
        question: "Capital of France?".to_owned(),
        options: vec!["London".to_owned()],
        multiple: false,
        channel: None,
    });
    app.send_poll_draft();
    assert!(app.conversation.composer.poll_draft.is_some(), "the draft is restored");
    assert!(cmd_rx.try_recv().is_err(), "no command was sent");
}

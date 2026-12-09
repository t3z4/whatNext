//! Backend to UI model conversion: chats, messages, kinds, RSVPs, call entries and delivery states. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

fn kind_of(kind: LiveChatKind) -> ChatKind {
    match kind {
        LiveChatKind::Dm => ChatKind::Dm,
        LiveChatKind::Group => ChatKind::Group,
        LiveChatKind::Channel => ChatKind::Channel,
        // Broadcast lists render with the direct-chat row
        // shape; the core model has no broadcast kind.
        LiveChatKind::Broadcast => ChatKind::Dm,
    }
}

pub(crate) fn to_chat(live: &LiveChat) -> Chat {
    Chat {
        id: jid_id(&live.jid),
        kind: kind_of(live.kind),
        title: live.title.clone(),
        // No subtitle: a chat row carries nothing truthful for
        // the header's second line. That line is derived at
        // render time from live state instead (the watched
        // contact's presence for a DM, the fetched member list
        // for a group; see `App::header_subtitle`), and this
        // field stays empty for live chats so no surface can
        // present a placeholder as data.
        subtitle: String::new(),
        preview: live.preview.clone(),
        preview_sender: live.preview_sender.clone(),
        // The backend chat summary carries no last-message
        // anatomy; the arrival path fills it in for chats with
        // activity this session.
        preview_mine: false,
        preview_delivery: None,
        preview_media: None,
        time: fmt_time(live.timestamp),
        unread: live.unread,
        mentions: 0,
        pinned: live.pinned,
        archived: live.archived,
        locked: live.locked,
        ephemeral_secs: live.ephemeral_secs,
        muted: live.muted,
        mute_until: u64::try_from(live.mute_until).unwrap_or(0),
        favorite: false,
        avatar_seed: (jid_id(&live.jid) % 251) as u8,
        // A bot-server chat is Meta's assistant surface: the
        // bot carries the verified badge in the reference
        // client, so the chat is flagged verified with it.
        verified: is_bot_chat(&live.jid),
        // Bot chats live on WhatsApp's bot server; the address
        // is the flag (the backend only ever surfaces the bots
        // the server's directory offers this account).
        meta_ai: is_bot_chat(&live.jid),
        community: None,
        messages: Vec::new(),
    }
}

/// Builds the command that hands one archived poll's creation
/// secret back to the backend, or `None` when the message is not
/// a poll whose secret and creator were both kept. A poll from an
/// earlier session needs this before it can be voted on or have
/// its incoming votes decrypted in the new one.
pub(crate) fn poll_secret_registration(msg: &LiveMessage) -> Option<BackendCommand> {
    let secret = msg.poll_secret.as_ref()?;
    let creator = msg.poll_creator.as_ref()?;
    let backend::LiveMessageKind::Poll { options, .. } = &msg.kind else {
        return None;
    };
    Some(BackendCommand::RegisterPollSecret {
        chat_jid: msg.chat_jid.clone(),
        message_id: msg.id.clone(),
        creator_jid: creator.clone(),
        secret: secret.clone(),
        options: options.iter().map(|(label, _)| label.clone()).collect(),
    })
}

/// Builds the command that hands one archived event's creation
/// secret back to the backend, or `None` when the message is not
/// an event whose secret and creator were both kept. The event
/// counterpart of [`poll_secret_registration`], with the same
/// contract: an event from an earlier session needs this before
/// it can be answered or have its incoming responses decrypted
/// in the new one.
pub(crate) fn event_secret_registration(msg: &LiveMessage) -> Option<BackendCommand> {
    let secret = msg.event_secret.as_ref()?;
    let creator = msg.event_creator.as_ref()?;
    if !matches!(msg.kind, backend::LiveMessageKind::Event { .. }) {
        return None;
    }
    Some(BackendCommand::RegisterEventSecret {
        chat_jid: msg.chat_jid.clone(),
        message_id: msg.id.clone(),
        creator_jid: creator.clone(),
        secret: secret.clone(),
    })
}

/// Converts a backend event response into the core model's.
pub(crate) fn to_rsvp(rsvp: backend::EventRsvp) -> core::model::EventRsvp {
    match rsvp {
        backend::EventRsvp::Going => core::model::EventRsvp::Going,
        backend::EventRsvp::Maybe => core::model::EventRsvp::Maybe,
        backend::EventRsvp::NotGoing => core::model::EventRsvp::NotGoing,
    }
}

/// Converts a core model event response into the backend's.
pub(crate) fn rsvp_to_backend(rsvp: core::model::EventRsvp) -> backend::EventRsvp {
    match rsvp {
        core::model::EventRsvp::Going => backend::EventRsvp::Going,
        core::model::EventRsvp::Maybe => backend::EventRsvp::Maybe,
        core::model::EventRsvp::NotGoing => backend::EventRsvp::NotGoing,
    }
}

/// Converts a backend rich kind into the core model kind.
pub(crate) fn to_kind(kind: &backend::LiveMessageKind) -> MessageKind {
    match kind {
        backend::LiveMessageKind::Text => MessageKind::Text,
        backend::LiveMessageKind::Poll { question, options, multiple, my_votes, correct } => {
            MessageKind::Poll {
                question: question.clone(),
                options: options.clone(),
                multiple: *multiple,
                my_votes: my_votes.clone(),
                correct: *correct,
            }
        }
        backend::LiveMessageKind::Event {
            name,
            description,
            start_time,
            end_time,
            location,
            join_link,
            scheduled_call,
            extra_guests,
            canceled,
            my_rsvp,
            going,
            maybe,
            not_going,
        } => MessageKind::Event {
            name: name.clone(),
            description: description.clone(),
            start_time: *start_time,
            end_time: *end_time,
            location: location.clone(),
            join_link: join_link.clone(),
            scheduled_call: *scheduled_call,
            extra_guests: *extra_guests,
            canceled: *canceled,
            my_rsvp: my_rsvp.map(to_rsvp),
            going: *going,
            maybe: *maybe,
            not_going: *not_going,
        },
        backend::LiveMessageKind::Location { name, latitude, longitude } => {
            MessageKind::Location { name: name.clone(), latitude: *latitude, longitude: *longitude }
        }
        backend::LiveMessageKind::Contact { name, phone } => {
            MessageKind::Contact { name: name.clone(), phone: phone.clone() }
        }
        backend::LiveMessageKind::Order {
            order_id,
            token,
            item_count,
            total_amount_1000,
            currency,
            status,
        } => MessageKind::Order {
            order_id: order_id.clone(),
            token: token.clone(),
            item_count: *item_count,
            total_amount_1000: *total_amount_1000,
            currency: currency.clone(),
            status: status.clone(),
        },
        backend::LiveMessageKind::Carousel { body, cards } => MessageKind::Carousel {
            body: body.clone(),
            cards: cards
                .iter()
                .map(|c| core::model::CarouselCard {
                    title: c.title.clone(),
                    body: c.body.clone(),
                    image: c.image.clone(),
                    buttons: c.buttons.clone(),
                })
                .collect(),
        },
        backend::LiveMessageKind::Buttons { footer, buttons, flavor } => MessageKind::Buttons {
            footer: footer.clone(),
            flavor: match flavor {
                backend::LiveButtonsFlavor::Buttons => core::model::ButtonsFlavor::Buttons,
                backend::LiveButtonsFlavor::Template => core::model::ButtonsFlavor::Template,
                backend::LiveButtonsFlavor::Interactive => core::model::ButtonsFlavor::Interactive,
            },
            buttons: buttons
                .iter()
                .map(|b| core::model::MsgButton {
                    id: b.id.clone(),
                    text: b.text.clone(),
                    index: b.index,
                    action: b.action.as_ref().map(|action| match action {
                        backend::LiveButtonAction::Url(url) => {
                            core::model::ButtonAction::Url(url.clone())
                        }
                        backend::LiveButtonAction::Call(number) => {
                            core::model::ButtonAction::Call(number.clone())
                        }
                        backend::LiveButtonAction::CopyCode(code) => {
                            core::model::ButtonAction::CopyCode(code.clone())
                        }
                    }),
                })
                .collect(),
        },
        backend::LiveMessageKind::ListMsg { description, button_label, footer, sections } => {
            MessageKind::ListMsg {
                description: description.clone(),
                button_label: button_label.clone(),
                footer: footer.clone(),
                sections: sections
                    .iter()
                    .map(|s| core::model::MsgListSection {
                        title: s.title.clone(),
                        rows: s
                            .rows
                            .iter()
                            .map(|r| core::model::MsgListRow {
                                id: r.id.clone(),
                                title: r.title.clone(),
                                description: r.description.clone(),
                            })
                            .collect(),
                    })
                    .collect(),
            }
        }
        backend::LiveMessageKind::Media { media, caption, seconds, size_bytes } => {
            use backend::MediaKind;
            match media {
                MediaKind::Photo => {
                    MessageKind::Image { caption: caption.clone(), view_once: false }
                }
                MediaKind::Video => MessageKind::Video {
                    caption: caption.clone(),
                    view_once: false,
                    secs: *seconds,
                },
                MediaKind::Voice => MessageKind::Voice {
                    secs: *seconds,
                    // The neutral form until the message-level
                    // conversion replaces it with the wire
                    // waveform's bars (see voice_waveform_bars):
                    // a received voice note's shape comes from
                    // its payload or not at all.
                    waveform: voice_waveform_bars(None),
                },
                MediaKind::Audio => MessageKind::Audio {
                    secs: *seconds,
                    // The caption slot of an audio file carries
                    // its format label (the payload has no file
                    // name). An empty name stays empty in the
                    // model; the card renders the localized
                    // audio-file label for it.
                    name: caption.clone(),
                    size_bytes: *size_bytes,
                },
                MediaKind::Document => MessageKind::Document {
                    // The name comes from the message's own
                    // document field at the message-level
                    // conversion; with none, the name stays
                    // empty in the model and the card renders
                    // the localized document label.
                    name: String::new(),
                    size_bytes: *size_bytes,
                    page_count: None,
                },
                MediaKind::Sticker => MessageKind::Sticker,
            }
        }
        // An untranslated kind is a typed summary (its label
        // is the message body), never a text message: it
        // renders as the neutral system line, so it cannot
        // impersonate something the sender typed.
        backend::LiveMessageKind::Other(_) => MessageKind::System,
        // A payload the translation named but cannot render:
        // a real message bubble with an explicit not-supported
        // line, because it is a message someone sent, not a
        // system event.
        backend::LiveMessageKind::Unsupported(label) => {
            MessageKind::Unsupported { label: label.clone() }
        }
        backend::LiveMessageKind::Unavailable => MessageKind::Unavailable,
        // An official notice keeps its kind across the
        // conversion: it renders as the notice family's
        // centred card, never as a bubble or a plain system
        // line.
        backend::LiveMessageKind::Notice(kind) => MessageKind::Notice(notice_kind_of(*kind)),
    }
}

/// The core notice kind a backend notice kind carries
/// across the conversion (see the `Notice` arm of
/// [`to_kind`]).
fn notice_kind_of(kind: backend::LiveNoticeKind) -> core::model::NoticeKind {
    match kind {
        backend::LiveNoticeKind::Encryption => core::model::NoticeKind::Encryption,
        backend::LiveNoticeKind::Business => core::model::NoticeKind::Business,
        backend::LiveNoticeKind::MetaAi => core::model::NoticeKind::MetaAi,
        backend::LiveNoticeKind::OneTimeCode => core::model::NoticeKind::OneTimeCode,
    }
}

/// Converts one persisted call-history record into the Calls
/// panel's entry shape (the peer resolved to its numeric chat ID
/// the same way chats and messages resolve theirs).
pub(crate) fn to_call_entry(record: &backend::CallRecord) -> CallEntry {
    CallEntry {
        id: record.id,
        chat_id: jid_id(&record.chat_jid),
        kind: if record.video { CallKind::Video } else { CallKind::Voice },
        direction: if record.outgoing { CallDirection::Outgoing } else { CallDirection::Incoming },
        missed: record.missed,
        duration_secs: record.duration_secs,
        timestamp: record.started_at,
    }
}

/// Converts a backend message (+ archive flags) into a core message.
/// The bars a voice note renders: the wire waveform's bytes
/// scaled into bar heights, or the neutral flat form when the
/// payload carried none. A received waveform is never invented
/// locally; an earlier conversion derived bar heights from the
/// caption's length, a shape with no relation to the audio.
pub(crate) fn voice_waveform_bars(wire: Option<&[u8]>) -> Vec<f32> {
    match wire {
        Some(bytes) if !bytes.is_empty() => {
            bytes.iter().map(|b| 0.12 + f32::from(*b) / 255.0 * 0.88).collect()
        }
        _ => vec![0.3; 28],
    }
}

/// The backend delivery state for a core delivery value (the
/// receipt handler's conversions run the other way).
pub(crate) fn backend_delivery(d: Delivery) -> backend::DeliveryState {
    match d {
        // The local outbox states have their own rungs now, so a
        // pending or failed echo the batch flush writes keeps its
        // state instead of being promoted to Sent on paper.
        Delivery::Sending => backend::DeliveryState::Sending,
        Delivery::Failed => backend::DeliveryState::Failed,
        Delivery::Sent => backend::DeliveryState::Sent,
        Delivery::Delivered => backend::DeliveryState::Delivered,
        Delivery::Read => backend::DeliveryState::Read,
    }
}

pub(crate) fn to_message_with_flags(live: &LiveMessage, flags: i64) -> Message {
    let mut kind = to_kind(&live.kind);
    if let MessageKind::Voice { waveform, .. } = &mut kind {
        *waveform = voice_waveform_bars(live.voice_waveform.as_deref());
    }
    if let MessageKind::Document { name, page_count, .. } = &mut kind {
        // The document's name and page count live in the
        // message's own document fields, not the kind's caption
        // slot (that slot holds only the sender's caption).
        if let Some(doc_name) = live.document_name.as_ref().filter(|n| !n.is_empty()) {
            *name = doc_name.clone();
        }
        *page_count = live.document_page_count;
    }
    if live.view_once {
        match &mut kind {
            MessageKind::Image { view_once, .. } | MessageKind::Video { view_once, .. } => {
                *view_once = true;
            }
            _ => {}
        }
    }
    let forwarded = live.forwarded;
    Message {
        id: message_id(&live.chat_jid, &live.id),
        sender: live.sender.clone(),
        body: live.body.clone(),
        kind,
        time: fmt_time(live.timestamp),
        // Stored labels are canonical (see fmt_day_canonical):
        // the sort and parse code matches the English tokens.
        day: fmt_day_canonical(live.timestamp),
        delivery: if live.from_me {
            // Delivery is synced state, never a display floor:
            // the carried state wins, and a state the wire did
            // not state reads as Sent (the message exists, so
            // the server accepted it), never as Delivered.
            Some(match live.delivery {
                Some(backend::DeliveryState::Read) => Delivery::Read,
                Some(backend::DeliveryState::Delivered) => Delivery::Delivered,
                Some(backend::DeliveryState::Sent) | None => Delivery::Sent,
                // The local outbox rungs: only archive rows
                // carry them (a pending echo persisted at send
                // time), and they restore as exactly what they
                // were, never promoted to Sent.
                Some(backend::DeliveryState::Sending) => Delivery::Sending,
                Some(backend::DeliveryState::Failed) => Delivery::Failed,
            })
        } else {
            None
        },
        quoted_sender: live.quoted_sender.clone(),
        quoted_body: live.quoted_body.clone(),
        quoted_id: live.quoted_id.as_deref().map(|quoted| message_id(&live.chat_jid, quoted)),
        reactions: live.reactions.clone(),
        edited: live.edited,
        deleted: flags & store::FLAG_DELETED != 0,
        deleted_by_sender: flags & store::FLAG_DELETED_BY_SENDER != 0,
        link_preview: live.link_preview.as_ref().map(core_link_preview),
        starred: flags & store::FLAG_STARRED != 0 || live.starred,
        kept: flags & store::FLAG_KEPT != 0,
        pinned: flags & store::FLAG_PINNED_MESSAGE != 0 || live.pinned,
        forwarded,
        forwarding_score: live.forwarding_score,
        expires_at: u64::try_from(live.expires_at).unwrap_or(0),
        comment_parent: live
            .comment_parent_id
            .as_deref()
            .map(|parent| message_id(&live.chat_jid, parent)),
        views_count: live.views_count,
    }
}

/// The core preview shape for a live one: the single
/// conversion every path in (upserts, sent confirmations)
/// renders through.
pub(crate) fn core_link_preview(p: &backend::LivePreview) -> core::model::LinkPreview {
    core::model::LinkPreview {
        title: p.title.clone(),
        description: p.description.clone(),
        url: p.url.clone(),
        // The preview's own picture, when the sender's
        // client embedded one: the card paints the real
        // bytes (the stream decodes them from the session's
        // preview map); the treatment is the small thumb.
        image: if p.thumbnail.is_some() {
            core::model::PreviewImage::Thumb
        } else {
            core::model::PreviewImage::None
        },
    }
}

/// The text a live message may contribute to glanceable
/// surfaces: the chat-list preview and the notification body.
/// A view-once message's caption is part of its sealed payload
/// (shown only with the media itself, in the viewer), so it
/// contributes only the placeholder its bubble shows, never
/// the caption the backend carried on the body. Mirrors
/// [`Message::preview_text`] for the converted mirror messages.
pub(crate) fn glanceable_text(live: &LiveMessage) -> String {
    if matches!(live.kind, backend::LiveMessageKind::Unavailable) {
        core::model::UNDECRYPTABLE_PLACEHOLDER.to_owned()
    } else if live.view_once {
        core::model::VIEW_ONCE_PREVIEW.to_owned()
    } else {
        // A preview is one line: a multi-line body is flattened
        // here, at the one point every glanceable surface reads
        // (the stored body keeps its line breaks).
        core::model::flatten_preview(&live.body)
    }
}

impl crate::state::App {
    /// Builds the archive row for a core chat, carrying the
    /// community parentage the session knows for it:
    /// the plain conversion has no session
    /// access and hardcoded no parentage, so every
    /// mirror-driven write-through stripped the parent and
    /// is-parent facts the backend had reported, and the
    /// community avatar fetch that keys on them lost its
    /// target. The `chat_parents` map is the authoritative
    /// record; the parent's JID resolves through the session's
    /// JID book.
    pub(crate) fn chat_row_to_live(&self, chat: &Chat, jid: &str, timestamp: i64) -> LiveChat {
        let mut row = chat_to_live(chat, jid, timestamp);
        if let Some(parent_id) = self.session.chat_parents.get(&chat.id).copied() {
            row.is_parent = parent_id == chat.id;
            row.parent_jid =
                self.session.live.as_ref().and_then(|s| s.jids.get(&parent_id).cloned());
        }
        row
    }

    /// Surfaces a failed archive write: without this,
    /// a message could be on screen, look saved, and be
    /// gone after a restart with no word about it. The
    /// failure goes through the same notice the archive load
    /// uses for its problems, and only when no notice is
    /// already up: a failing store fails in bursts, and the
    /// user hears about the loss once, not once per row.
    /// The next sync or edit writes the row again on its own.
    pub(crate) fn surface_archive_write_failure(&mut self, error: &store::StoreError) {
        if self.shell.notice.is_none() {
            self.shell.notice = Some(Notice::error(format!(
                "A change could not be saved to the local archive ({error}). It is on screen, but it may not survive a restart."
            )));
        }
    }
}

/// Builds the archive row for a core chat (inverse of `to_chat`).
pub(crate) fn chat_to_live(chat: &Chat, jid: &str, timestamp: i64) -> LiveChat {
    LiveChat {
        jid: jid.to_owned(),
        title: chat.title.clone(),
        kind: match chat.kind {
            core::model::ChatKind::Group => LiveChatKind::Group,
            core::model::ChatKind::Channel => LiveChatKind::Channel,
            _ => LiveChatKind::Dm,
        },
        preview: chat.preview.clone(),
        preview_sender: chat.preview_sender.clone(),
        timestamp,
        unread: chat.unread,
        unread_reported: false,
        archived: chat.archived,
        locked: chat.locked,
        pinned: chat.pinned,
        ephemeral_secs: chat.ephemeral_secs,
        muted: chat.muted,
        mute_until: i64::try_from(chat.mute_until).unwrap_or(0),
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unnamed_audio_and_document_keep_an_empty_model_name() {
        // The localized label is a render concern: conversion
        // must not bake the conversion-time language into the
        // model, so an unnamed file's name stays empty and the
        // card substitutes the label in the active locale.
        let audio = to_kind(&backend::LiveMessageKind::Media {
            media: backend::MediaKind::Audio,
            caption: String::new(),
            seconds: 3,
            size_bytes: 10,
        });
        match audio {
            MessageKind::Audio { name, .. } => assert_eq!(name, ""),
            other => panic!("expected the audio kind, got {other:?}"),
        }
        let document = to_kind(&backend::LiveMessageKind::Media {
            media: backend::MediaKind::Document,
            caption: String::new(),
            seconds: 0,
            size_bytes: 10,
        });
        match document {
            MessageKind::Document { name, .. } => assert_eq!(name, ""),
            other => panic!("expected the document kind, got {other:?}"),
        }
    }
}

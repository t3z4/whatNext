//! Fake channel fixtures and command handlers.

use crate::{BackendCommand, BackendEvent, LiveChannel, LiveChat, LiveChatKind, LiveMessage};

use super::*;

/// JID of the scripted guest channel: not followed, the
/// channel a guest conversation's Follow action joins.
pub const FAKE_GUEST_CHANNEL_JID: &str = "10000000007@newsletter";

/// JID of the scripted channel this account owns.
pub const FAKE_OWN_CHANNEL_JID: &str = "10000000008@newsletter";

/// Invite code of the scripted followed channel.
pub const FAKE_CHANNEL_INVITE: &str = "CityNewsDemo";

/// Invite code of the scripted guest channel.
pub const FAKE_GUEST_INVITE: &str = "HarborWeatherDemo";

/// Invite code of the scripted owned channel.
pub const FAKE_OWN_INVITE: &str = "WeekendBuildsDemo";

/// The scripted subscribed list: the channels the fake
/// account follows or owns, as FetchChannels reports them.
/// The guest channel is deliberately absent: the account
/// does not follow it.
#[must_use]
pub fn scripted_channels() -> Vec<LiveChannel> {
    vec![
        LiveChannel {
            jid: FAKE_CHANNEL_JID.to_owned(),
            name: "City News (live demo)".to_owned(),
            description: "City news, roadworks and events, posted by the city desk.".to_owned(),
            followers: 12_483,
            verified: true,
            role: crate::LiveChannelRole::Follower,
            muted: false,
            follower_muted: false,
            invite_code: Some(FAKE_CHANNEL_INVITE.to_owned()),
            created_at: 1_680_000_000,
        },
        LiveChannel {
            jid: FAKE_OWN_CHANNEL_JID.to_owned(),
            name: "Weekend Builds (live demo)".to_owned(),
            description: "Build logs from the workshop.".to_owned(),
            followers: 312,
            verified: false,
            role: crate::LiveChannelRole::Owner,
            muted: false,
            follower_muted: false,
            invite_code: Some(FAKE_OWN_INVITE.to_owned()),
            created_at: 1_690_000_000,
        },
    ]
}

/// The scripted guest channel: real metadata, Guest role
/// (not followed).
#[must_use]
pub fn scripted_guest_channel() -> LiveChannel {
    LiveChannel {
        jid: FAKE_GUEST_CHANNEL_JID.to_owned(),
        name: "Harbor Weather (live demo)".to_owned(),
        description: "Harbor forecasts and tide tables, twice a day.".to_owned(),
        followers: 3_208,
        verified: false,
        role: crate::LiveChannelRole::Guest,
        muted: false,
        follower_muted: false,
        invite_code: Some(FAKE_GUEST_INVITE.to_owned()),
        created_at: 1_685_000_000,
    }
}

/// One followed-channel text post, built the way the server
/// builds it: a newsletter history entry run through the
/// production translate, not a hand-built `LiveMessage`. The
/// hand-built scripted history used to carry the channel name
/// as the sender by construction, which masked RIF-243: the
/// real translate dropped the sender for posts without an
/// admin profile, so every channel post rendered as the owner's
/// own bubble. Building the fixture through the translate keeps
/// the fake honest about what the server actually sends. The
/// photo, poll and own-channel posts stay hand-built: their
/// protos (image, poll creation) are fiddly to construct and
/// they are not the shape the defect takes.
#[cfg(feature = "whatsapp")]
fn channel_text_post(
    id: &str,
    server_id: u64,
    timestamp: i64,
    body: &str,
    reactions: &[(&str, u32)],
) -> LiveMessage {
    let mut proto = whatsapp_rust::prelude::wa::Message::default();
    proto.conversation = Some(body.to_owned());
    let entry = whatsapp_rust::NewsletterMessage::builder()
        .message_id(whatsapp_rust::MessageId::new(id).expect("fixture message id"))
        .server_id(server_id)
        .timestamp(u64::try_from(timestamp).unwrap_or(0))
        .message_type(whatsapp_rust::NewsletterMessageType::Text)
        .edit(whatsapp_rust::wacore::types::message::EditAttribute::Empty)
        .is_sender(false)
        .message(proto)
        .reactions(
            reactions
                .iter()
                .map(|(code, count)| {
                    whatsapp_rust::NewsletterReactionCount::builder()
                        .code((*code).to_owned())
                        .count(u64::from(*count))
                        .build()
                })
                .collect(),
        )
        .is_wamo_sub(false)
        .build();
    crate::whatsapp::translate::messages::translate_newsletter_message(
        FAKE_CHANNEL_JID,
        "City News",
        &entry,
    )
}

/// The same post without the whatsapp feature: the fake-only
/// build has no translate to run, so the post is hand-built
/// with the channel name as its sender, as before.
#[cfg(not(feature = "whatsapp"))]
fn channel_text_post(
    id: &str,
    server_id: u64,
    timestamp: i64,
    body: &str,
    reactions: &[(&str, u32)],
) -> LiveMessage {
    let mut msg = LiveMessage::text(
        id,
        FAKE_CHANNEL_JID,
        Some("City News".to_owned()),
        body,
        timestamp,
        false,
    );
    msg.server_id = Some(server_id);
    msg.reactions = reactions.iter().map(|(code, count)| ((*code).to_owned(), *count)).collect();
    msg
}

/// The scripted channel history: the updates a history fetch
/// serves, carrying the server IDs channel reactions and
/// votes key on. City News gets a text/photo/poll run plus
/// the announcement the roster preview quotes; the owned
/// channel gets two own posts, the edit and revoke targets.
/// The text posts are built through the production newsletter
/// translate (see `channel_text_post`), so the fake serves what
/// the server actually sends instead of hand-built data that
/// masked the dropped sender in RIF-243.
#[must_use]
pub fn scripted_channel_history() -> Vec<LiveMessage> {
    let mut photo = LiveMessage::text(
        "fake-ch-2",
        FAKE_CHANNEL_JID,
        Some("City News".to_owned()),
        "The new riverfront park, opened this morning",
        1_699_950_000,
        false,
    );
    photo.server_id = Some(102);
    photo.kind = crate::LiveMessageKind::Media {
        media: crate::MediaKind::Photo,
        caption: "The new riverfront park, opened this morning".to_owned(),
        seconds: 0,
        size_bytes: 204_000,
    };
    photo.reactions = vec![("❤️".to_owned(), 32)];
    let mut poll = LiveMessage::text(
        "fake-ch-4",
        FAKE_CHANNEL_JID,
        Some("City News".to_owned()),
        "",
        1_699_995_000,
        false,
    );
    poll.server_id = Some(104);
    poll.kind = crate::LiveMessageKind::Poll {
        question: "Should the night market run every weekend?".to_owned(),
        options: vec![("Every weekend".to_owned(), 412), ("Once a month".to_owned(), 187)],
        multiple: false,
        my_votes: Vec::new(),
        correct: None,
    };
    let first = channel_text_post(
        "fake-ch-1",
        101,
        1_699_900_000,
        "Morning briefing: roadworks on Harbor Avenue start Monday",
        &[("👍", 14)],
    );
    let third = channel_text_post(
        "fake-ch-3",
        103,
        1_699_990_000,
        "City council approves the night market permit",
        &[],
    );
    let fifth = channel_text_post(
        "fake-ch-5",
        105,
        1_700_000_100,
        "Announcement: the holiday events schedule is out",
        &[("👍", 58), ("🎉", 9)],
    );
    let mut own_first = LiveMessage::text(
        "fake-own-1",
        FAKE_OWN_CHANNEL_JID,
        None,
        "Build log: the new release pipeline is green",
        1_699_980_000,
        true,
    );
    own_first.server_id = Some(201);
    // The owner is entitled to the view counter, so the
    // scripted history carries it on the own-channel posts
    // the way the server's history fetch does; the followed
    // channel's posts above carry none.
    own_first.views_count = Some(128);
    let mut own_second = LiveMessage::text(
        "fake-own-2",
        FAKE_OWN_CHANNEL_JID,
        None,
        "Weekend build: a screenshot tour of the new channels screen",
        1_699_999_000,
        true,
    );
    own_second.server_id = Some(202);
    own_second.views_count = Some(1_240);
    own_second.reactions = vec![("👍".to_owned(), 3)];
    vec![first, photo, third, poll, fifth, own_first, own_second]
}

/// The channel admin and metadata operations live in
/// their own module (fake/channel_admin.rs); it answers
/// true when the command was one of its kinds.
fn try_handle_channel_admin(ctx: &mut FakeCtx<'_>, cmd: &BackendCommand) -> bool {
    super::channel_admin::handle_channel_admin_commands(
        cmd,
        &mut ctx.channel_state,
        &ctx.events,
        &mut |kind| take_failure(&mut ctx.fail_next, kind),
    )
}

/// The subscribed-list answer, split out of
/// `try_handle_channels` so that handler stays within its
/// function fence; answers true when the command was it.
fn try_handle_channel_lists(ctx: &mut FakeCtx<'_>, cmd: &BackendCommand) -> bool {
    match cmd {
        BackendCommand::FetchChannels => {
            if take_failure(&mut ctx.fail_next, "FetchChannels") {
                ctx.events.emit(BackendEvent::ChannelsListFailed {
                    message: "Loading the channel list failed: connection lost".to_owned(),
                });
            } else {
                let channels = ctx
                    .channel_state
                    .iter()
                    .filter(|c| c.role != crate::LiveChannelRole::Guest)
                    .cloned()
                    .collect();
                ctx.events.emit(BackendEvent::ChannelsListed { channels });
            }
        }
        _ => return false,
    }
    true
}

#[allow(clippy::result_large_err)]
pub(super) fn try_handle_channels(
    ctx: &mut FakeCtx<'_>,
    cmd: BackendCommand,
) -> Result<ArmFlow, BackendCommand> {
    if try_handle_channel_admin(ctx, &cmd) {
        return Ok(ArmFlow::Done);
    }
    if try_handle_channel_lists(ctx, &cmd) {
        return Ok(ArmFlow::Done);
    }
    match cmd {
        BackendCommand::FollowChannel { jid } => {
            if let Some(log) = &ctx.command_log {
                log.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(format!("follow_channel:{jid}"));
            }
            if take_failure(&mut ctx.fail_next, "FollowChannel") {
                ctx.events.emit(BackendEvent::ChannelFollowFailed {
                    jid: jid.clone(),
                    message: "Following the channel failed: connection lost".to_owned(),
                });
            } else if let Some(mut channel) =
                [scripted_guest_channel()].into_iter().find(|c| c.jid == jid)
            {
                channel.role = crate::LiveChannelRole::Follower;
                channel.followers += 1;
                ctx.channel_state.retain(|c| c.jid != jid);
                ctx.channel_state.push(channel.clone());
                let chat = LiveChat {
                    jid: jid.clone(),
                    title: channel.name.clone(),
                    kind: LiveChatKind::Channel,
                    from_history: false,
                    preview: String::new(),
                    preview_sender: None,
                    timestamp: 1_700_000_400,
                    unread: 0,
                    unread_reported: false,
                    archived: false,
                    locked: false,
                    pinned: false,
                    ephemeral_secs: 0,
                    muted: false,
                    mute_until: 0,
                    parent_jid: None,
                    is_parent: false,
                };
                ctx.chat_state.insert(jid.clone(), chat.clone());
                ctx.events.emit(BackendEvent::ChatUpsert(chat));
                ctx.events.emit(BackendEvent::ChannelFollowed { channel });
            } else if let Some(channel) = ctx.channel_state.iter().find(|c| c.jid == jid).cloned() {
                ctx.events.emit(BackendEvent::ChannelFollowed { channel });
            } else {
                ctx.events.emit(BackendEvent::ChannelFollowFailed {
                    jid: jid.clone(),
                    message: "That channel is not part of the test-mode script.".to_owned(),
                });
            }
        }
        BackendCommand::UnfollowChannel { jid } => {
            if take_failure(&mut ctx.fail_next, "UnfollowChannel") {
                ctx.events.emit(BackendEvent::ChannelUnfollowFailed {
                    jid: jid.clone(),
                    message: "Unfollowing the channel failed: connection lost".to_owned(),
                });
            } else if let Some(channel) = ctx
                .channel_state
                .iter_mut()
                .find(|c| c.jid == jid && c.role == crate::LiveChannelRole::Follower)
            {
                channel.role = crate::LiveChannelRole::Guest;
                channel.followers = channel.followers.saturating_sub(1);
                ctx.events.emit(BackendEvent::ChannelUnfollowed { jid: jid.clone() });
            } else {
                ctx.events.emit(BackendEvent::ChannelUnfollowFailed {
                    jid: jid.clone(),
                    message: "That channel is not followed in the test-mode script.".to_owned(),
                });
            }
        }
        BackendCommand::CreateChannel { name, description } => {
            if name.trim().is_empty() {
                ctx.events.emit(BackendEvent::ChannelCreateFailed {
                    message: "A channel needs a name.".to_owned(),
                });
            } else if take_failure(&mut ctx.fail_next, "CreateChannel") {
                ctx.events.emit(BackendEvent::ChannelCreateFailed {
                    message: "Creating the channel failed: connection lost".to_owned(),
                });
            } else {
                ctx.created_channel_counter += 1;
                let jid = format!("{}@newsletter", 1_000_000_010 + ctx.created_channel_counter);
                let channel = LiveChannel {
                    jid: jid.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    followers: 0,
                    verified: false,
                    role: crate::LiveChannelRole::Owner,
                    muted: false,
                    follower_muted: false,
                    invite_code: None,
                    created_at: 1_700_000_400,
                };
                ctx.channel_state.push(channel.clone());
                let chat = LiveChat {
                    jid: jid.clone(),
                    title: name.clone(),
                    kind: LiveChatKind::Channel,
                    from_history: false,
                    preview: String::new(),
                    preview_sender: None,
                    timestamp: 1_700_000_400,
                    unread: 0,
                    unread_reported: false,
                    archived: false,
                    locked: false,
                    pinned: false,
                    ephemeral_secs: 0,
                    muted: false,
                    mute_until: 0,
                    parent_jid: None,
                    is_parent: false,
                };
                ctx.chat_state.insert(jid.clone(), chat.clone());
                ctx.events.emit(BackendEvent::ChatUpsert(chat));
                ctx.events.emit(BackendEvent::ChannelCreated { channel });
            }
        }
        // The scripted history is pre-built, so the channel name
        // the command carries is not needed here.
        BackendCommand::FetchChannelHistory { jid, count, before, channel_name: _ } => {
            if take_failure(&mut ctx.fail_next, "FetchChannelHistory") {
                ctx.events.emit(BackendEvent::ChannelHistoryFailed {
                    jid: jid.clone(),
                    message: "Loading the channel's updates failed: connection lost".to_owned(),
                });
            } else {
                let mut page: Vec<LiveMessage> = ctx
                    .message_state
                    .values()
                    .filter(|m| {
                        m.chat_jid == jid
                            && m.server_id.is_some_and(|s| before.is_none_or(|b| s < b))
                    })
                    .cloned()
                    .collect();
                page.sort_by_key(|m| std::cmp::Reverse(m.server_id.unwrap_or(0)));
                let total = page.len();
                page.truncate(usize::try_from(count).unwrap_or(usize::MAX));
                let added = u32::try_from(page.len()).unwrap_or(u32::MAX);
                let end_of_history = page.len() >= total;
                for msg in page {
                    ctx.events.emit(BackendEvent::MessageUpsert(msg));
                }
                ctx.events.emit(BackendEvent::ChannelHistoryFetched {
                    jid: jid.clone(),
                    added,
                    end_of_history,
                });
            }
        }
        BackendCommand::WatchChannel { .. } => {
            // Counters in test mode arrive through the history fetch; the watch arms nothing and
            // answers nothing, exactly the live contract's fire-and-forget shape.
        }
        BackendCommand::ReactToChannelUpdate { jid, server_id, emoji } => {
            let key = ctx
                .message_state
                .iter()
                .find(|(_, m)| m.chat_jid == jid && m.server_id == Some(server_id))
                .map(|(k, _)| k.clone());
            if take_failure(&mut ctx.fail_next, "ReactToChannelUpdate") {
                ctx.events.emit(BackendEvent::ChannelReactionFailed {
                    jid: jid.clone(),
                    server_id,
                    message: "That reaction could not be sent: connection lost".to_owned(),
                });
            } else if let Some(key) = key {
                if let Some(msg) = ctx.message_state.get_mut(&key) {
                    msg.my_reaction = if emoji.is_empty() { None } else { Some(emoji.clone()) };
                    let updated = msg.clone();
                    ctx.events.emit(BackendEvent::MessageUpsert(updated));
                }
                ctx.events.emit(BackendEvent::ChannelReactionSet {
                    jid: jid.clone(),
                    server_id,
                    emoji: emoji.clone(),
                });
            } else {
                ctx.events.emit(BackendEvent::ChannelReactionFailed {
                    jid: jid.clone(),
                    server_id,
                    message: "That update is not part of the test-mode script.".to_owned(),
                });
            }
        }
        BackendCommand::CreateChannelPoll { jid, question, options, multiple } => {
            let can_post =
                ctx.channel_state.iter().find(|c| c.jid == jid).is_some_and(|c| c.role.can_post());
            if take_failure(&mut ctx.fail_next, "CreateChannelPoll") {
                ctx.events.emit(BackendEvent::ChannelPollFailed {
                    jid: jid.clone(),
                    message: "Posting the poll failed: connection lost".to_owned(),
                });
            } else if !can_post {
                ctx.events.emit(BackendEvent::ChannelPollFailed {
                    jid: jid.clone(),
                    message: "Only admins can post to that channel.".to_owned(),
                });
            } else {
                let server_id = ctx
                    .message_state
                    .values()
                    .filter(|m| m.chat_jid == jid)
                    .filter_map(|m| m.server_id)
                    .max()
                    .unwrap_or(200)
                    + 1;
                ctx.sent_counter += 1;
                let id = format!("fake-ch-poll-{server_id}");
                let mut poll = LiveMessage::text(
                    id.clone(),
                    jid.clone(),
                    None,
                    "",
                    1_700_000_400 + i64::try_from(ctx.sent_counter).unwrap_or(0),
                    true,
                );
                poll.server_id = Some(server_id);
                poll.kind = crate::LiveMessageKind::Poll {
                    question: question.clone(),
                    options: options.iter().map(|o| (o.clone(), 0)).collect(),
                    multiple,
                    my_votes: Vec::new(),
                    correct: None,
                };
                ctx.message_state.insert((jid.clone(), id), poll.clone());
                ctx.events.emit(BackendEvent::MessageUpsert(poll));
                ctx.events.emit(BackendEvent::ChannelPollCreated { jid: jid.clone() });
            }
        }
        BackendCommand::VoteChannelPoll { jid, server_id, options } => {
            let key = ctx
                .message_state
                .iter()
                .find(|(_, m)| m.chat_jid == jid && m.server_id == Some(server_id))
                .map(|(k, _)| k.clone());
            if take_failure(&mut ctx.fail_next, "VoteChannelPoll") {
                ctx.events.emit(BackendEvent::ChannelPollVoteFailed {
                    jid: jid.clone(),
                    server_id,
                    message: "That vote could not be sent: connection lost".to_owned(),
                });
            } else if let Some(key) = key {
                let mut voted = false;
                if let Some(msg) = ctx.message_state.get_mut(&key) {
                    if let crate::LiveMessageKind::Poll {
                        options: poll_options, my_votes, ..
                    } = &mut msg.kind
                    {
                        // The server record moves with my ballot: tallies gain
                        // and lose my vote as the selection changes, like the
                        // real backend's next history fetch reports.
                        let new_votes: Vec<usize> = poll_options
                            .iter()
                            .enumerate()
                            .filter(|(_, (name, _))| options.contains(name))
                            .map(|(index, _)| index)
                            .collect();
                        for (index, (_, count)) in poll_options.iter_mut().enumerate() {
                            let was = my_votes.contains(&index);
                            let now = new_votes.contains(&index);
                            if now && !was {
                                *count += 1;
                            } else if was && !now {
                                *count = count.saturating_sub(1);
                            }
                        }
                        *my_votes = new_votes;
                        voted = true;
                    }
                    let updated = msg.clone();
                    ctx.events.emit(BackendEvent::MessageUpsert(updated));
                }
                if voted {
                    ctx.events.emit(BackendEvent::ChannelPollVoted { jid: jid.clone(), server_id });
                } else {
                    ctx.events.emit(BackendEvent::ChannelPollVoteFailed {
                        jid: jid.clone(),
                        server_id,
                        message: "That update is not a poll.".to_owned(),
                    });
                }
            } else {
                ctx.events.emit(BackendEvent::ChannelPollVoteFailed {
                    jid: jid.clone(),
                    server_id,
                    message: "That update is not part of the test-mode script.".to_owned(),
                });
            }
        }
        BackendCommand::EditChannelUpdate { jid, message_id, text } => {
            let key = (jid.clone(), message_id.clone());
            if take_failure(&mut ctx.fail_next, "EditChannelUpdate") {
                ctx.events.emit(BackendEvent::ChannelUpdateEditFailed {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                    message: "Editing the update failed: connection lost".to_owned(),
                });
            } else if ctx.message_state.get(&key).is_some_and(|m| m.from_me) {
                if let Some(msg) = ctx.message_state.get_mut(&key) {
                    msg.body = text.clone();
                    if let crate::LiveMessageKind::Media { caption, .. } = &mut msg.kind {
                        *caption = text.clone();
                    }
                    msg.edited = true;
                    let updated = msg.clone();
                    ctx.events.emit(BackendEvent::MessageUpsert(updated));
                }
                ctx.events.emit(BackendEvent::ChannelUpdateEdited {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                });
            } else {
                ctx.events.emit(BackendEvent::ChannelUpdateEditFailed {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                    message: "That update cannot be edited in test mode.".to_owned(),
                });
            }
        }
        BackendCommand::RevokeChannelUpdate { jid, message_id } => {
            let key = (jid.clone(), message_id.clone());
            if take_failure(&mut ctx.fail_next, "RevokeChannelUpdate") {
                ctx.events.emit(BackendEvent::ChannelUpdateRevokeFailed {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                    message: "Deleting the update failed: connection lost".to_owned(),
                });
            } else if ctx.message_state.get(&key).is_some_and(|m| m.from_me) {
                ctx.message_state.remove(&key);
                ctx.events.emit(BackendEvent::MessageRevoked {
                    chat_jid: jid.clone(),
                    message_id: message_id.clone(),
                });
                ctx.events.emit(BackendEvent::ChannelUpdateRevoked {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                });
            } else {
                ctx.events.emit(BackendEvent::ChannelUpdateRevokeFailed {
                    jid: jid.clone(),
                    message_id: message_id.clone(),
                    message: "That update cannot be deleted in test mode.".to_owned(),
                });
            }
        }
        BackendCommand::FetchChannelInfo { jid } => {
            let known = ctx
                .channel_state
                .iter()
                .find(|c| c.jid == jid)
                .cloned()
                .or_else(|| [scripted_guest_channel()].into_iter().find(|c| c.jid == jid));
            if take_failure(&mut ctx.fail_next, "FetchChannelInfo") {
                ctx.events.emit(BackendEvent::ChannelInfoFailed {
                    jid: jid.clone(),
                    message: "Loading the channel info failed: connection lost".to_owned(),
                });
            } else if let Some(channel) = known {
                let (admin_count, follower_names) = if channel.role.can_post() {
                    (
                        Some(2),
                        vec![
                            "Emma Wilson".to_owned(),
                            "Liam Chen".to_owned(),
                            "Sofia Rossi".to_owned(),
                        ],
                    )
                } else {
                    (None, Vec::new())
                };
                ctx.events.emit(BackendEvent::ChannelInfoFetched {
                    info: crate::LiveChannelInfo { channel, admin_count, follower_names },
                });
            } else {
                ctx.events.emit(BackendEvent::ChannelInfoFailed {
                    jid: jid.clone(),
                    message: "That channel is not part of the test-mode script.".to_owned(),
                });
            }
        }
        BackendCommand::SetChannelMuted { jid, muted } => {
            if take_failure(&mut ctx.fail_next, "SetChannelMuted") {
                ctx.events.emit(BackendEvent::ChannelMuteFailed {
                    jid: jid.clone(),
                    message: "Changing the mute setting failed: connection lost".to_owned(),
                });
            } else if let Some(channel) = ctx.channel_state.iter_mut().find(|c| c.jid == jid) {
                channel.muted = muted;
                ctx.events.emit(BackendEvent::ChannelMuteSet { jid: jid.clone(), muted });
            } else {
                ctx.events.emit(BackendEvent::ChannelMuteFailed {
                    jid: jid.clone(),
                    message: "That channel is not part of the test-mode script.".to_owned(),
                });
            }
        }
        _ => return Err(cmd),
    }
    Ok(ArmFlow::Done)
}

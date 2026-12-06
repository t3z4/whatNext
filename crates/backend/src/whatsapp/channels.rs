//! Channel (newsletter) commands for the live session: the
//! directory and follow graph, history catch-up, reactions,
//! polls, admin edits, and the info payload. Every command
//! answers with its typed success/failure event pair; the
//! raw library error is classified
//! at this boundary by `error_words`, like every other
//! backend surface.

use whatsapp_rust::prelude::*;

use crate::{
    BackendEvent, EventSink, LiveChannel, LiveChannelInfo, LiveChannelRole, LiveChat, LiveChatKind,
};

use super::translate::translate_newsletter_message;
use super::util::error_words;

/// Converts the library's channel metadata into the backend's
/// channel type. A metadata with no role is one the account
/// does not follow (a lookup result), which is the Guest role.
pub(super) fn channel_from_metadata(meta: &whatsapp_rust::NewsletterMetadata) -> LiveChannel {
    let role = match meta.role {
        Some(whatsapp_rust::NewsletterRole::Owner) => LiveChannelRole::Owner,
        Some(whatsapp_rust::NewsletterRole::Admin) => LiveChannelRole::Admin,
        Some(whatsapp_rust::NewsletterRole::Subscriber) => LiveChannelRole::Follower,
        Some(whatsapp_rust::NewsletterRole::Guest) | None => LiveChannelRole::Guest,
        // The library's role enum is non-exhaustive; a role
        // this client does not model is not a follow it can
        // act on, so it reads as Guest.
        Some(_) => LiveChannelRole::Guest,
    };
    LiveChannel {
        jid: meta.jid.to_string(),
        name: meta.name.clone(),
        description: meta.description.clone().unwrap_or_default(),
        followers: meta.subscriber_count,
        verified: matches!(meta.verification, whatsapp_rust::NewsletterVerification::Verified),
        role,
        muted: meta.muted.unwrap_or(false),
        follower_muted: meta.follower_activity_muted.unwrap_or(false),
        invite_code: meta.invite_code.clone(),
        created_at: meta.creation_time.and_then(|t| i64::try_from(t).ok()).unwrap_or(0),
    }
}

/// A count the server sends either as a JSON number or as
/// a decimal string, read both ways. The generated MEX
/// types type `subscribers_count` and `creation_time` as
/// numbers, but the library's own metadata parser reads
/// them string-only, so a schema-conformant numeric answer
/// parses to zero there; every channel read in this module
/// goes through these helpers instead.
fn json_count(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        .unwrap_or(0)
}

/// The signed twin of [`json_count`], for creation times.
fn json_time(value: &serde_json::Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        .unwrap_or(0)
}

/// Converts one raw MEX channel node into the backend's
/// channel type. The node is the shape both the
/// `fetch_newsletter` answer (`xwa2_newsletter`) and the
/// directory answers carry: an `id`, a `thread_metadata`
/// block, and, for a fetched channel, a `viewer_metadata`
/// block with the account's role and mute settings.
/// Directory nodes carry no viewer block, so they read as
/// Guest, which is what a discovery row is. A node with no
/// id, no thread metadata, or a NON_EXISTING state is not
/// a channel and returns None.
pub(super) fn channel_from_node(value: &serde_json::Value) -> Option<LiveChannel> {
    let jid = value["id"].as_str()?;
    let thread = &value["thread_metadata"];
    if thread.is_null() {
        return None;
    }
    if value["state"]["type"].as_str().is_some_and(|state| state.eq_ignore_ascii_case("NON_EXISTING")) {
        return None;
    }
    let viewer = &value["viewer_metadata"];
    let role = match viewer["role"].as_str() {
        Some(raw) if raw.eq_ignore_ascii_case("owner") => LiveChannelRole::Owner,
        Some(raw) if raw.eq_ignore_ascii_case("admin") => LiveChannelRole::Admin,
        Some(raw) if raw.eq_ignore_ascii_case("subscriber") => LiveChannelRole::Follower,
        _ => LiveChannelRole::Guest,
    };
    let setting_on = |kind: &str| {
        viewer["settings"].as_array().is_some_and(|settings| {
            settings.iter().any(|setting| {
                setting["type"].as_str() == Some(kind) && setting["value"].as_str() == Some("ON")
            })
        })
    };
    Some(LiveChannel {
        jid: jid.to_owned(),
        name: thread["name"]["text"].as_str().unwrap_or_default().to_owned(),
        description: thread["description"]["text"].as_str().unwrap_or_default().to_owned(),
        followers: json_count(&thread["subscribers_count"]),
        verified: thread["verification"]
            .as_str()
            .is_some_and(|state| state.eq_ignore_ascii_case("verified")),
        role,
        muted: setting_on("MUTE_ADMIN_ACTIVITY"),
        follower_muted: setting_on("MUTE_FOLLOWER_ACTIVITY"),
        invite_code: thread["invite"].as_str().map(str::to_owned),
        created_at: json_time(&thread["creation_time"]),
    })
}

/// Fetches one channel's raw metadata node through the
/// library's MEX executor, asking for exactly what the
/// library's own `newsletter_variables` asks for (viewer
/// metadata, full image, creation time). The metadata
/// reads in this module go through here rather than the
/// library's typed facade because the facade's parser
/// drops numeric follower counts (see [`json_count`]);
/// the node is then read by [`channel_from_node`].
/// `key_type` is "JID" for a channel address and "INVITE"
/// for an invite code.
async fn fetch_channel_node(
    client: &whatsapp_rust::Client,
    key: &str,
    key_type: &str,
) -> Result<serde_json::Value, String> {
    use whatsapp_rust::wacore::iq::mex_operations::fetch_newsletter;
    let mut input = fetch_newsletter::Input::default();
    input.key = Some(key.to_owned());
    input.r#type = Some(key_type.to_owned());
    input.view_role = Some("GUEST".to_owned());
    let mut variables = fetch_newsletter::Variables::default();
    variables.input = Some(input);
    variables.fetch_viewer_metadata = Some(true);
    variables.fetch_full_image = Some(true);
    variables.fetch_creation_time = Some(true);
    variables.fetch_pinned_messages = Some(false);
    variables.fetch_status_metadata = Some(false);
    variables.fetch_wamo_sub = Some(false);
    let response = client
        .mex()
        .execute(whatsapp_rust::mex_operation!(fetch_newsletter).request(variables))
        .await
        .map_err(|e| error_words(&e).to_owned())?;
    match response.data {
        Some(data) => Ok(data["xwa2_newsletter"].clone()),
        None => Err(match response.fatal_error() {
            Some(fatal) => error_words(&fatal.message).to_owned(),
            None => "the server sent no answer".to_owned(),
        }),
    }
}

/// The channels one directory page carries, in the
/// server's order. Nodes that are not channels (no id, no
/// thread metadata) are skipped, never shown as blank rows.
pub(super) fn channels_from_directory(data: &serde_json::Value) -> Vec<LiveChannel> {
    data["xwa2_newsletters_recommended"]["result"]
        .as_array()
        .map(|nodes| nodes.iter().filter_map(channel_from_node).collect())
        .unwrap_or_default()
}

/// Answers [`BackendCommand::FetchChannelDirectory`]: the
/// recommended feed the native client's discovery surfaces
/// show. The library's typed newsletter facade has no
/// directory call, so the persisted operation runs through
/// the MEX executor and its answer is read by
/// [`channels_from_directory`].
pub(super) async fn fetch_channel_directory(client: &whatsapp_rust::Client, events: &EventSink) {
    use whatsapp_rust::wacore::iq::mex_operations::fetch_recommended_newsletters;
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelDirectoryFailed { message });
    };
    let mut input = fetch_recommended_newsletters::Input::default();
    input.limit = Some(30);
    let mut variables = fetch_recommended_newsletters::Variables::default();
    variables.fetch_status_metadata = Some(false);
    variables.input = Some(input);
    let response = match client
        .mex()
        .execute(whatsapp_rust::mex_operation!(fetch_recommended_newsletters).request(variables))
        .await
    {
        Ok(response) => response,
        Err(e) => {
            fail(format!("Loading the channel directory failed: {}", error_words(&e)));
            return;
        }
    };
    match response.data {
        Some(data) => {
            events.emit(BackendEvent::ChannelDirectoryListed { channels: channels_from_directory(&data) });
        }
        None => fail(format!(
            "Loading the channel directory failed: {}",
            match response.fatal_error() {
                Some(fatal) => error_words(&fatal.message),
                None => "the server sent no answer",
            }
        )),
    }
}

/// Extracts the invite code from what the user pasted: a full
/// `whatsapp.com/channel/<code>` link, the bare code, or a
/// link with tracking parameters. Returns None when nothing
/// code-shaped remains.
pub(super) fn invite_code_of(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let tail = trimmed.rsplit("channel/").next().unwrap_or(trimmed);
    let code: String =
        tail.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if code.len() >= 8 {
        Some(code)
    } else {
        None
    }
}

/// Answers [`BackendCommand::FetchChannels`].
pub(super) async fn fetch_channels(client: &whatsapp_rust::Client, events: &EventSink) {
    match client.newsletter().list_subscribed().await {
        Ok(list) => {
            let channels = list.iter().map(channel_from_metadata).collect();
            events.emit(BackendEvent::ChannelsListed { channels });
        }
        Err(e) => events.emit(BackendEvent::ChannelsListFailed {
            message: format!("Loading the channel list failed: {}", error_words(&e)),
        }),
    }
}

/// Answers [`BackendCommand::LookupChannel`].
pub(super) async fn lookup_channel(client: &whatsapp_rust::Client, events: &EventSink, code: &str) {
    // The events echo the submitted text verbatim, not the
    // parsed invite code: the app matches an answer to the
    // query it submitted, and the two differ whenever the
    // user pasted a full link.
    let submitted = code.to_owned();
    let Some(code) = invite_code_of(code) else {
        events.emit(BackendEvent::ChannelLookupFailed {
            message: "That does not look like a channel invite link.".to_owned(),
            code: submitted,
        });
        return;
    };
    match fetch_channel_node(client, &code, "INVITE").await {
        Ok(node) => match channel_from_node(&node) {
            Some(channel) => {
                events.emit(BackendEvent::ChannelFound { channel, code: submitted });
            }
            None => events.emit(BackendEvent::ChannelLookupFailed {
                message: "No channel was found for that link: the channel does not exist.".to_owned(),
                code: submitted,
            }),
        },
        Err(words) => events.emit(BackendEvent::ChannelLookupFailed {
            message: format!("No channel was found for that link: {words}"),
            code: submitted,
        }),
    }
}

/// The roster row for a channel this session just brought
/// into the account (a follow or a creation): the channel's
/// updates need a chat to land in, and a fresh follow has no
/// history yet, so the row starts empty at the current time.
pub(super) fn fresh_channel_chat(channel: &LiveChannel) -> LiveChat {
    LiveChat {
        jid: channel.jid.clone(),
        title: channel.name.clone(),
        kind: LiveChatKind::Channel,
        preview: String::new(),
        preview_sender: None,
        timestamp: super::util::unix_now(),
        unread: 0,
        unread_reported: false,
        archived: false,
        locked: false,
        pinned: false,
        ephemeral_secs: 0,
        muted: channel.muted,
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: false,
    }
}

/// Answers [`BackendCommand::FollowChannel`].
pub(super) async fn follow_channel(client: &whatsapp_rust::Client, events: &EventSink, jid: &str) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelFollowFailed { jid: jid.to_owned(), message });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => match client.newsletter().join(&parsed).await {
            Ok(meta) => {
                let channel = channel_from_metadata(&meta);
                events.emit(BackendEvent::ChatUpsert(fresh_channel_chat(&channel)));
                events.emit(BackendEvent::ChannelFollowed { channel });
            }
            Err(e) => fail(format!("Following the channel failed: {}", error_words(&e))),
        },
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::UnfollowChannel`].
pub(super) async fn unfollow_channel(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelUnfollowFailed { jid: jid.to_owned(), message });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => match client.newsletter().leave(&parsed).await {
            Ok(()) => events.emit(BackendEvent::ChannelUnfollowed { jid: jid.to_owned() }),
            Err(e) => fail(format!("Unfollowing the channel failed: {}", error_words(&e))),
        },
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::CreateChannel`].
pub(super) async fn create_channel(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    name: &str,
    description: &str,
) {
    let description = if description.trim().is_empty() { None } else { Some(description) };
    match client.newsletter().create(name, description).await {
        Ok(meta) => {
            let channel = channel_from_metadata(&meta);
            events.emit(BackendEvent::ChatUpsert(fresh_channel_chat(&channel)));
            events.emit(BackendEvent::ChannelCreated { channel });
        }
        Err(e) => events.emit(BackendEvent::ChannelCreateFailed {
            message: format!("Creating the channel failed: {}", error_words(&e)),
        }),
    }
}

/// Answers [`BackendCommand::FetchChannelHistory`]: the
/// page's messages go out as ordinary upserts first, then the
/// completion event, the FetchOlderMessages pattern. The
/// account's own reactions and poll votes (the library's
/// add-ons read) are folded into the page's messages before
/// they are emitted; an add-ons failure never fails the page.
pub(super) async fn fetch_channel_history(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    count: u32,
    before: Option<u64>,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelHistoryFailed { jid: jid.to_owned(), message });
    };
    let parsed = match jid.parse::<Jid>() {
        Ok(parsed) => parsed,
        Err(e) => {
            fail(format!("That channel address is not usable: {}", error_words(&e)));
            return;
        }
    };
    let entries = match client.newsletter().get_messages(parsed.clone(), count, before).await {
        Ok(entries) => entries,
        Err(e) => {
            fail(format!("Loading the channel's updates failed: {}", error_words(&e)));
            return;
        }
    };
    let addons = client.newsletter().get_my_addons(&parsed, count).await.unwrap_or_default();
    let added = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    let end_of_history = entries.len() < usize::try_from(count).unwrap_or(usize::MAX);
    for entry in &entries {
        let mut msg = translate_newsletter_message(jid, entry);
        if let Some(addon) = addons.iter().find(|a| a.server_id == entry.server_id) {
            if let Some(reaction) = &addon.reaction {
                msg.my_reaction = Some(reaction.code.clone());
            }
            if let Some(vote) = &addon.poll_vote {
                if let crate::LiveMessageKind::Poll { options, my_votes, .. } = &mut msg.kind {
                    *my_votes = options
                        .iter()
                        .enumerate()
                        .filter(|(_, (name, _))| {
                            vote.option_hashes
                                .contains(&whatsapp_rust::wacore::poll::compute_option_hash(name))
                        })
                        .map(|(index, _)| index)
                        .collect();
                }
            }
        }
        events.emit(BackendEvent::MessageUpsert(msg));
    }
    events.emit(BackendEvent::ChannelHistoryFetched { jid: jid.to_owned(), added, end_of_history });
}

/// Answers [`BackendCommand::ReactToChannelUpdate`].
pub(super) async fn react_to_channel_update(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    server_id: u64,
    emoji: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelReactionFailed {
            jid: jid.to_owned(),
            server_id,
            message,
        });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => {
            match client.newsletter().send_reaction_raw(&parsed, server_id, emoji).await {
                Ok(_) => events.emit(BackendEvent::ChannelReactionSet {
                    jid: jid.to_owned(),
                    server_id,
                    emoji: emoji.to_owned(),
                }),
                Err(e) => fail(format!("That reaction could not be sent: {}", error_words(&e))),
            }
        }
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::CreateChannelPoll`].
pub(super) async fn create_channel_poll(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    question: &str,
    options: &[String],
    multiple: bool,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelPollFailed { jid: jid.to_owned(), message });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => {
            let selectable = if multiple { 0 } else { 1 };
            match client.newsletter().send_poll(&parsed, question, options, selectable).await {
                Ok(_) => events.emit(BackendEvent::ChannelPollCreated { jid: jid.to_owned() }),
                Err(e) => fail(format!("Posting the poll failed: {}", error_words(&e))),
            }
        }
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::VoteChannelPoll`].
pub(super) async fn vote_channel_poll(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    server_id: u64,
    options: &[String],
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelPollVoteFailed {
            jid: jid.to_owned(),
            server_id,
            message,
        });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => {
            let hashes: Vec<[u8; 32]> = options
                .iter()
                .map(|name| whatsapp_rust::wacore::poll::compute_option_hash(name))
                .collect();
            match client.newsletter().send_poll_vote_raw(&parsed, server_id, &hashes).await {
                Ok(_) => {
                    events.emit(BackendEvent::ChannelPollVoted { jid: jid.to_owned(), server_id });
                }
                Err(e) => fail(format!("That vote could not be sent: {}", error_words(&e))),
            }
        }
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::EditChannelUpdate`].
pub(super) async fn edit_channel_update(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    message_id: &str,
    text: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelUpdateEditFailed {
            jid: jid.to_owned(),
            message_id: message_id.to_owned(),
            message,
        });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => {
            let mut content = wa::Message::default();
            content.conversation = Some(text.to_owned());
            match client.newsletter().edit_message_raw(&parsed, message_id, content).await {
                Ok(()) => events.emit(BackendEvent::ChannelUpdateEdited {
                    jid: jid.to_owned(),
                    message_id: message_id.to_owned(),
                }),
                Err(e) => fail(format!("Editing the update failed: {}", error_words(&e))),
            }
        }
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::RevokeChannelUpdate`].
pub(super) async fn revoke_channel_update(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    message_id: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelUpdateRevokeFailed {
            jid: jid.to_owned(),
            message_id: message_id.to_owned(),
            message,
        });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => match client.newsletter().revoke_message_raw(&parsed, message_id).await {
            Ok(()) => events.emit(BackendEvent::ChannelUpdateRevoked {
                jid: jid.to_owned(),
                message_id: message_id.to_owned(),
            }),
            Err(e) => fail(format!("Deleting the update failed: {}", error_words(&e))),
        },
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::FetchChannelInfo`]. The admin
/// facts ride along only when the server answers them: a
/// follower's info fetch is metadata-only and says so by
/// leaving the admin fields empty, never by failing.
pub(super) async fn fetch_channel_info(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelInfoFailed { jid: jid.to_owned(), message });
    };
    let parsed = match jid.parse::<Jid>() {
        Ok(parsed) => parsed,
        Err(e) => {
            fail(format!("That channel address is not usable: {}", error_words(&e)));
            return;
        }
    };
    let channel = match fetch_channel_node(client, jid, "JID").await {
        Ok(node) => match channel_from_node(&node) {
            Some(channel) => channel,
            None => {
                fail("Loading the channel info failed: the channel does not exist.".to_owned());
                return;
            }
        },
        Err(words) => {
            fail(format!("Loading the channel info failed: {words}"));
            return;
        }
    };
    let (admin_count, follower_names) = if channel.role.can_post() {
        let admin_count = client
            .newsletter()
            .get_admin_info(&parsed)
            .await
            .ok()
            .and_then(|info| info.admin_count);
        let follower_names = client
            .newsletter()
            .get_followers(&parsed, 50)
            .await
            .map(|followers| {
                followers
                    .iter()
                    .filter_map(|f| f.display_name.clone().or_else(|| f.username.clone()))
                    .collect()
            })
            .unwrap_or_default();
        (admin_count, follower_names)
    } else {
        (None, Vec::new())
    };
    events.emit(BackendEvent::ChannelInfoFetched {
        info: LiveChannelInfo { channel, admin_count, follower_names },
    });
}

/// Answers [`BackendCommand::SetChannelMuted`]. The
/// library's follower mute is the admin-activity setting
/// (the channel's own updates), which is the mute a
/// follower toggles.
pub(super) async fn set_channel_muted(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    muted: bool,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelMuteFailed { jid: jid.to_owned(), message });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => match client.newsletter().set_admin_mute(&parsed, muted).await {
            Ok(()) => events.emit(BackendEvent::ChannelMuteSet { jid: jid.to_owned(), muted }),
            Err(e) => fail(format!("Changing the mute setting failed: {}", error_words(&e))),
        },
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::UpdateChannelInfo`].
pub(super) async fn update_channel_info(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    name: Option<&str>,
    description: Option<&str>,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelInfoUpdateFailed { jid: jid.to_owned(), message });
    };
    let parsed = match jid.parse::<Jid>() {
        Ok(parsed) => parsed,
        Err(e) => {
            fail(format!("That channel address is not usable: {}", error_words(&e)));
            return;
        }
    };
    if let Err(e) = client.newsletter().update(&parsed, name, description).await {
        fail(format!("Editing the channel failed: {}", error_words(&e)));
        return;
    }
    // The update call's own response carries no viewer role
    // or mute state, so the confirmed record the app caches
    // comes from a fresh metadata read, never from the
    // update response itself.
    match fetch_channel_node(client, jid, "JID").await {
        Ok(node) => match channel_from_node(&node) {
            Some(channel) => {
                events.emit(BackendEvent::ChannelInfoUpdated { channel });
            }
            None => fail("Editing the channel failed: the channel does not exist.".to_owned()),
        },
        Err(words) => fail(format!("Editing the channel failed: {words}")),
    }
}

/// Answers [`BackendCommand::SetChannelPicture`]: `Some`
/// bytes set the picture, `None` removes it, mirroring the
/// group picture command's shape.
pub(super) async fn set_channel_picture(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    image: Option<&[u8]>,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelPictureFailed { jid: jid.to_owned(), message });
    };
    let parsed = match jid.parse::<Jid>() {
        Ok(parsed) => parsed,
        Err(e) => {
            fail(format!("That channel address is not usable: {}", error_words(&e)));
            return;
        }
    };
    let result = match image {
        Some(bytes) => client.newsletter().set_picture(&parsed, bytes).await,
        None => client.newsletter().remove_picture(&parsed).await,
    };
    match result {
        Ok(_) => events.emit(BackendEvent::ChannelPictureChanged { jid: jid.to_owned() }),
        Err(e) => fail(format!("Changing the channel picture failed: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::TransferChannelOwnership`].
pub(super) async fn transfer_channel_ownership(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    user_jid: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelOwnershipTransferFailed { jid: jid.to_owned(), message });
    };
    let (Ok(parsed), Ok(user)) = (jid.parse::<Jid>(), user_jid.parse::<Jid>()) else {
        fail("That address is not usable.".to_owned());
        return;
    };
    match client.newsletter().change_owner(&parsed, &user).await {
        Ok(()) => events.emit(BackendEvent::ChannelOwnershipTransferred {
            jid: jid.to_owned(),
            user_jid: user_jid.to_owned(),
        }),
        Err(e) => fail(format!("Transferring the channel failed: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::DemoteChannelAdmin`].
pub(super) async fn demote_channel_admin(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    user_jid: &str,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelAdminDemoteFailed { jid: jid.to_owned(), message });
    };
    let (Ok(parsed), Ok(user)) = (jid.parse::<Jid>(), user_jid.parse::<Jid>()) else {
        fail("That address is not usable.".to_owned());
        return;
    };
    match client.newsletter().demote_admin(&parsed, &user).await {
        Ok(()) => events.emit(BackendEvent::ChannelAdminDemoted {
            jid: jid.to_owned(),
            user_jid: user_jid.to_owned(),
        }),
        Err(e) => fail(format!("Demoting the admin failed: {}", error_words(&e))),
    }
}

/// Answers [`BackendCommand::SetChannelFollowerMuted`]:
/// the follower-activity setting, the notifications only
/// admins and owners receive.
pub(super) async fn set_channel_follower_muted(
    client: &whatsapp_rust::Client,
    events: &EventSink,
    jid: &str,
    muted: bool,
) {
    let fail = |message: String| {
        events.emit(BackendEvent::ChannelFollowerMuteFailed { jid: jid.to_owned(), message });
    };
    match jid.parse::<Jid>() {
        Ok(parsed) => match client.newsletter().set_follower_mute(&parsed, muted).await {
            Ok(()) => {
                events.emit(BackendEvent::ChannelFollowerMuteSet { jid: jid.to_owned(), muted });
            }
            Err(e) => fail(format!("Changing the mute setting failed: {}", error_words(&e))),
        },
        Err(e) => fail(format!("That channel address is not usable: {}", error_words(&e))),
    }
}

/// Arms live updates for one channel and keeps the
/// subscription renewed for the rest of the session: the
/// server grants a duration (about 90 seconds in practice)
/// and the renewal lands ahead of it. A refused renewal
/// ends the loop quietly: history fetch stays the
/// guaranteed path, per the WatchChannel contract.
pub(super) async fn watch_channel(client: std::sync::Arc<whatsapp_rust::Client>, jid: &str) {
    let Ok(parsed) = jid.parse::<Jid>() else {
        return;
    };
    tokio::spawn(async move {
        loop {
            match client.newsletter().subscribe_live_updates(parsed.clone()).await {
                Ok(duration) => {
                    let renew_after = duration.saturating_mul(3) / 4;
                    tokio::time::sleep(std::time::Duration::from_secs(renew_after.max(15))).await;
                }
                Err(_) => return,
            }
        }
    });
}

#[allow(clippy::result_large_err)]
pub(super) async fn try_handle_channels(
    ctx: &mut super::session::SessionCtx<'_>,
    cmd: BackendCommand,
) -> Result<(), BackendCommand> {
    match cmd {
        BackendCommand::FetchChannels => {
            super::channels::fetch_channels(&ctx.client, &ctx.events).await;
        }
        BackendCommand::FetchChannelDirectory => {
            super::channels::fetch_channel_directory(&ctx.client, &ctx.events).await;
        }
        BackendCommand::LookupChannel { code } => {
            super::channels::lookup_channel(&ctx.client, &ctx.events, &code).await;
        }
        BackendCommand::FollowChannel { jid } => {
            super::channels::follow_channel(&ctx.client, &ctx.events, &jid).await;
        }
        BackendCommand::UnfollowChannel { jid } => {
            super::channels::unfollow_channel(&ctx.client, &ctx.events, &jid).await;
        }
        BackendCommand::CreateChannel { name, description } => {
            super::channels::create_channel(&ctx.client, &ctx.events, &name, &description).await;
        }
        BackendCommand::FetchChannelHistory { jid, count, before } => {
            super::channels::fetch_channel_history(&ctx.client, &ctx.events, &jid, count, before)
                .await;
        }
        BackendCommand::WatchChannel { jid } => {
            if ctx.watched_channels.insert(jid.clone()) {
                super::channels::watch_channel(ctx.client.clone(), &jid).await;
            }
        }
        BackendCommand::ReactToChannelUpdate { jid, server_id, emoji } => {
            super::channels::react_to_channel_update(
                &ctx.client,
                &ctx.events,
                &jid,
                server_id,
                &emoji,
            )
            .await;
        }
        BackendCommand::CreateChannelPoll { jid, question, options, multiple } => {
            super::channels::create_channel_poll(
                &ctx.client,
                &ctx.events,
                &jid,
                &question,
                &options,
                multiple,
            )
            .await;
        }
        BackendCommand::VoteChannelPoll { jid, server_id, options } => {
            super::channels::vote_channel_poll(&ctx.client, &ctx.events, &jid, server_id, &options)
                .await;
        }
        BackendCommand::EditChannelUpdate { jid, message_id, text } => {
            super::channels::edit_channel_update(
                &ctx.client,
                &ctx.events,
                &jid,
                &message_id,
                &text,
            )
            .await;
        }
        BackendCommand::RevokeChannelUpdate { jid, message_id } => {
            super::channels::revoke_channel_update(&ctx.client, &ctx.events, &jid, &message_id)
                .await;
        }
        BackendCommand::FetchChannelInfo { jid } => {
            super::channels::fetch_channel_info(&ctx.client, &ctx.events, &jid).await;
        }
        BackendCommand::SetChannelMuted { jid, muted } => {
            super::channels::set_channel_muted(&ctx.client, &ctx.events, &jid, muted).await;
        }
        _ => return try_handle_channel_admin(ctx, cmd).await,
    }
    Ok(())
}

/// The channel admin and metadata operations (edit info,
/// picture, ownership transfer, admin demotion, follower
/// mute), split out of `try_handle_channels` so each
/// handler stays within the function fence.
#[allow(clippy::result_large_err)]
pub(super) async fn try_handle_channel_admin(
    ctx: &mut super::session::SessionCtx<'_>,
    cmd: BackendCommand,
) -> Result<(), BackendCommand> {
    match cmd {
        BackendCommand::UpdateChannelInfo { jid, name, description } => {
            super::channels::update_channel_info(
                &ctx.client,
                &ctx.events,
                &jid,
                name.as_deref(),
                description.as_deref(),
            )
            .await;
        }
        BackendCommand::SetChannelPicture { jid, image } => {
            super::channels::set_channel_picture(&ctx.client, &ctx.events, &jid, image.as_deref())
                .await;
        }
        BackendCommand::TransferChannelOwnership { jid, user_jid } => {
            super::channels::transfer_channel_ownership(&ctx.client, &ctx.events, &jid, &user_jid)
                .await;
        }
        BackendCommand::DemoteChannelAdmin { jid, user_jid } => {
            super::channels::demote_channel_admin(&ctx.client, &ctx.events, &jid, &user_jid).await;
        }
        BackendCommand::SetChannelFollowerMuted { jid, muted } => {
            super::channels::set_channel_follower_muted(&ctx.client, &ctx.events, &jid, muted)
                .await;
        }
        _ => return Err(cmd),
    }
    Ok(())
}

use crate::BackendCommand;

#[cfg(test)]
mod tests {
    use super::{channel_from_node, channels_from_directory, invite_code_of};
    use crate::LiveChannelRole;

    #[test]
    fn invite_code_comes_out_of_links_and_bare_codes() {
        assert_eq!(
            invite_code_of("https://whatsapp.com/channel/AbCdEfGh1234").as_deref(),
            Some("AbCdEfGh1234")
        );
        assert_eq!(invite_code_of("AbCdEfGh1234").as_deref(), Some("AbCdEfGh1234"));
        assert_eq!(
            invite_code_of("  whatsapp.com/channel/AbCdEfGh1234?x=1 ").as_deref(),
            Some("AbCdEfGh1234")
        );
        assert_eq!(invite_code_of("hello"), None);
        assert_eq!(invite_code_of(""), None);
    }

    /// A fetched channel node in the shape the generated
    /// MEX types declare: the follower count and the
    /// creation time are JSON numbers. The library's own
    /// parser reads both string-only and would report 0
    /// followers and no creation time for this node; the
    /// backend parser must read the real values.
    fn fetched_node() -> serde_json::Value {
        serde_json::json!({
            "id": "120363123456789012@newsletter",
            "state": { "type": "ACTIVE" },
            "thread_metadata": {
                "name": { "text": "City News" },
                "description": { "text": "News for the city" },
                "subscribers_count": 12483,
                "creation_time": 1696118400,
                "invite": "AbCdEfGh1234",
                "verification": "VERIFIED"
            },
            "viewer_metadata": {
                "role": "SUBSCRIBER",
                "settings": [
                    { "type": "MUTE_ADMIN_ACTIVITY", "value": "ON" },
                    { "type": "MUTE_FOLLOWER_ACTIVITY", "value": "OFF" }
                ]
            }
        })
    }

    #[test]
    fn a_numeric_follower_count_is_read_not_zeroed() {
        let channel = channel_from_node(&fetched_node()).expect("a channel node parses");
        assert_eq!(channel.name, "City News");
        assert_eq!(channel.followers, 12_483);
        assert_eq!(channel.created_at, 1_696_118_400);
        assert!(channel.verified);
        assert_eq!(channel.role, LiveChannelRole::Follower);
        assert!(channel.muted);
        assert!(!channel.follower_muted);
        assert_eq!(channel.invite_code.as_deref(), Some("AbCdEfGh1234"));
    }

    #[test]
    fn a_string_follower_count_is_read_too() {
        let mut node = fetched_node();
        node["thread_metadata"]["subscribers_count"] = serde_json::json!("6789");
        node["thread_metadata"]["creation_time"] = serde_json::json!("1696118400");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.followers, 6_789);
        assert_eq!(channel.created_at, 1_696_118_400);
    }

    #[test]
    fn a_missing_count_reads_as_zero_not_as_a_parse_failure() {
        let mut node = fetched_node();
        node["thread_metadata"].as_object_mut().unwrap().remove("subscribers_count");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.followers, 0);
    }

    #[test]
    fn a_node_without_a_viewer_block_is_a_guest() {
        let mut node = fetched_node();
        node.as_object_mut().unwrap().remove("viewer_metadata");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.role, LiveChannelRole::Guest);
        assert!(!channel.muted);
    }

    #[test]
    fn a_nonexisting_or_shapeless_node_is_not_a_channel() {
        let mut node = fetched_node();
        node["state"]["type"] = serde_json::json!("NON_EXISTING");
        assert!(channel_from_node(&node).is_none());
        assert!(channel_from_node(&serde_json::json!({ "id": null })).is_none());
        assert!(channel_from_node(&serde_json::json!({})).is_none());
    }

    #[test]
    fn a_directory_page_keeps_its_channels_in_order_and_skips_non_channels() {
        let data = serde_json::json!({
            "xwa2_newsletters_recommended": {
                "result": [
                    {
                        "id": "120363111111111111@newsletter",
                        "thread_metadata": {
                            "name": { "text": "Harbor Weather" },
                            "subscribers_count": 3208,
                            "verification": "UNVERIFIED"
                        }
                    },
                    { "id": null },
                    {
                        "id": "120363222222222222@newsletter",
                        "thread_metadata": {
                            "name": { "text": "Night Trains" },
                            "subscribers_count": "27410"
                        }
                    }
                ]
            }
        });
        let channels = channels_from_directory(&data);
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].name, "Harbor Weather");
        assert_eq!(channels[0].followers, 3_208);
        assert!(!channels[0].verified);
        assert_eq!(channels[0].role, LiveChannelRole::Guest);
        assert_eq!(channels[1].name, "Night Trains");
        assert_eq!(channels[1].followers, 27_410);
        assert!(channels_from_directory(&serde_json::json!({})).is_empty());
    }
}

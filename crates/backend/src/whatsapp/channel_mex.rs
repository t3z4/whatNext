//! Channel metadata and discovery through the library's
//! MEX executor: the tolerant node parser, the per-channel
//! metadata fetch, and the recommended directory feed. The
//! typed newsletter facade in the library has no directory
//! call, and its metadata parser reads the follower count
//! string-only where the generated operation types declare
//! a number, so every channel read that feeds a displayed
//! name or count goes through here instead (see
//! `json_count`).

use crate::{BackendEvent, EventSink, LiveChannel, LiveChannelRole};

use super::util::error_words;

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
pub(super) async fn fetch_channel_node(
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

#[cfg(test)]
mod tests {
    use super::{channel_from_node, channels_from_directory};
    use crate::LiveChannelRole;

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


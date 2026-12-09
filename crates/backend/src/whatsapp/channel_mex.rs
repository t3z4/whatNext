//! Channel metadata through the library's MEX executor:
//! the tolerant node parser and the per-channel metadata
//! fetch. The typed newsletter facade's metadata parser
//! reads the follower count
//! string-only where the generated operation types declare
//! a number, so every channel read that feeds a displayed
//! name or count goes through here instead (see
//! `json_count`).

use crate::{LiveChannel, LiveChannelRole};

use super::util::error_words;

/// A count the server sends either as a JSON number or as
/// a decimal string, read both ways. The generated MEX
/// types type `subscribers_count` and `creation_time` as
/// numbers, but the library's own metadata parser reads
/// them string-only, so a schema-conformant numeric answer
/// parses to zero there; every channel read in this module
/// goes through these helpers instead.
fn json_count(value: &serde_json::Value) -> u64 {
    value.as_u64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
}

/// The signed twin of [`json_count`], for creation times.
fn json_time(value: &serde_json::Value) -> i64 {
    value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
}

/// Converts one raw MEX channel node into the backend's
/// channel type. The node is the `fetch_newsletter`
/// answer's shape (`xwa2_newsletter`): an `id`, a
/// `thread_metadata` block, and a `viewer_metadata`
/// block with the account's role and mute settings. A
/// node with no viewer block reads as Guest. A node with no
/// id, no thread metadata, or a NON_EXISTING state is not
/// a channel and returns None.
pub(super) fn channel_from_node(value: &serde_json::Value) -> Option<LiveChannel> {
    let jid = value["id"].as_str().filter(|id| !id.trim().is_empty())?;
    let thread = &value["thread_metadata"];
    if thread.is_null() {
        return None;
    }
    if value["state"]["type"]
        .as_str()
        .is_some_and(|state| state.eq_ignore_ascii_case("NON_EXISTING"))
    {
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

/// One channel picture as the metadata node carries it:
/// the server-side picture ID (for change detection) and
/// the signed CDN path the bytes are downloaded from. The
/// path is not an encrypted-media reference: it carries no
/// media key or hash, and the picture bytes behind it are
/// a plain image (the same shape the library's typed
/// metadata exposes as `picture_url`/`preview_url`).
pub(super) struct ChannelPicture {
    /// Server-side picture ID, when the node reports one.
    pub id: Option<String>,
    /// Signed CDN path (`/v/t61...?ccb=...&oh=...`), to be
    /// resolved against a WhatsApp media host verbatim: the
    /// query is the CDN auth token, so it is never stripped
    /// or rewritten.
    pub direct_path: String,
}

/// Reads the channel picture out of one raw MEX channel
/// node: `thread_metadata.picture` (the full image the
/// fetch asks for with `fetch_full_image`) first, then
/// `thread_metadata.preview` (the small rendition) when
/// the full image is absent. Each block is
/// `{ id, direct_path, type }`; a block with no usable
/// path is skipped, and a node with neither block has no
/// picture and returns None. The ID is read as a string
/// or a number, like the counts above.
pub(super) fn channel_picture_from_node(value: &serde_json::Value) -> Option<ChannelPicture> {
    let thread = &value["thread_metadata"];
    for key in ["picture", "preview"] {
        let block = &thread[key];
        let Some(direct_path) = block["direct_path"].as_str().filter(|path| !path.is_empty())
        else {
            continue;
        };
        let id = block["id"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| block["id"].as_u64().map(|id| id.to_string()))
            .filter(|id| !id.is_empty());
        return Some(ChannelPicture { id, direct_path: direct_path.to_owned() });
    }
    None
}

/// Fetches one channel's raw metadata node through the
/// library's MEX executor, asking for exactly what the
/// library's own `newsletter_variables` asks for (viewer
/// metadata, full image, creation time). The metadata
/// reads in this module go through here rather than the
/// library's typed facade because the facade's parser
/// drops numeric follower counts (see [`json_count`]);
/// the node is then read by [`channel_from_node`].
/// `key_type` is "JID" for a channel address.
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

#[cfg(test)]
mod tests {
    use super::{channel_from_node, channel_picture_from_node};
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
    fn the_full_picture_is_read_with_its_id_and_signed_path() {
        let mut node = fetched_node();
        node["thread_metadata"]["picture"] = serde_json::json!({
            "id": "1700000000",
            "direct_path": "/v/t61.24694-24/pic.enc?ccb=11-4&oh=abc&oe=def",
            "type": "image"
        });
        node["thread_metadata"]["preview"] = serde_json::json!({
            "id": "1700000001",
            "direct_path": "/v/t61.24694-24/small.enc?ccb=11-4&oh=ghi"
        });
        let picture = channel_picture_from_node(&node).expect("a picture parses");
        assert_eq!(picture.id.as_deref(), Some("1700000000"));
        assert_eq!(picture.direct_path, "/v/t61.24694-24/pic.enc?ccb=11-4&oh=abc&oe=def");
    }

    #[test]
    fn the_preview_answers_when_the_full_picture_is_absent_or_empty() {
        let mut node = fetched_node();
        node["thread_metadata"]["picture"] = serde_json::json!({ "id": "1", "direct_path": "" });
        node["thread_metadata"]["preview"] = serde_json::json!({
            "id": 1700000001u64,
            "direct_path": "/v/t61.24694-24/small.enc?ccb=11-4&oh=ghi"
        });
        let picture = channel_picture_from_node(&node).expect("the preview parses");
        assert_eq!(picture.id.as_deref(), Some("1700000001"));
        assert_eq!(picture.direct_path, "/v/t61.24694-24/small.enc?ccb=11-4&oh=ghi");
    }

    #[test]
    fn a_node_without_a_picture_block_has_no_picture() {
        assert!(channel_picture_from_node(&fetched_node()).is_none());
        assert!(channel_picture_from_node(&serde_json::json!({})).is_none());
    }

    #[test]
    fn channel_node_tolerates_count_and_role_spellings() {
        // Counts arrive as numbers, padded strings, or junk;
        // only a real count reads, junk degrades to zero
        // instead of failing the channel.
        let mut node = fetched_node();
        node["thread_metadata"]["subscribers_count"] = serde_json::json!(" 42 ");
        node["viewer_metadata"]["role"] = serde_json::json!("Owner");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.followers, 42);
        assert_eq!(channel.role, LiveChannelRole::Owner);

        node["thread_metadata"]["subscribers_count"] = serde_json::json!(-5);
        node["thread_metadata"]["creation_time"] = serde_json::json!("not a time");
        node["viewer_metadata"]["role"] = serde_json::json!("ADMIN");
        node["thread_metadata"]["verification"] = serde_json::json!("verified");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.followers, 0, "a negative count is not a count");
        assert_eq!(channel.created_at, 0);
        assert_eq!(channel.role, LiveChannelRole::Admin);
        assert!(channel.verified, "verification spelling is case-insensitive");

        node["viewer_metadata"]["role"] = serde_json::json!("superuser");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.role, LiveChannelRole::Guest, "an unknown role is a guest");
    }

    #[test]
    fn a_channel_node_without_a_usable_id_is_not_a_channel() {
        for id in ["", "   "] {
            let mut node = fetched_node();
            node["id"] = serde_json::json!(id);
            assert!(channel_from_node(&node).is_none(), "id {id:?}");
        }
        // A missing name or description degrades to empty
        // text; the channel itself still parses.
        let mut node = fetched_node();
        node["thread_metadata"].as_object_mut().unwrap().remove("name");
        node["thread_metadata"].as_object_mut().unwrap().remove("description");
        let channel = channel_from_node(&node).expect("a channel node parses");
        assert_eq!(channel.name, "");
        assert_eq!(channel.description, "");
        assert_eq!(channel.invite_code.as_deref(), Some("AbCdEfGh1234"));
    }
}

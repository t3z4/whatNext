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
    value.as_u64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
}

/// The signed twin of [`json_count`], for creation times.
fn json_time(value: &serde_json::Value) -> i64 {
    value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok())).unwrap_or(0)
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

/// The reason a directory fetch failed, in user words, and
/// the technical detail the log carries. The
/// library's `MexError` is matched by variant, not by words:
/// the `Display` of the `Request` variant is only `IQ request
/// failed`, so the shared word classifier would flatten a
/// timeout, a 429, and a server 500 into the same `it failed;
/// try again` (the 0.4.6 banner). The typed match keeps them
/// apart the way [`super::util::send_failure`] does for send
/// errors.
fn directory_failure(error: &whatsapp_rust::MexError) -> (String, String) {
    use whatsapp_rust::MexError;
    tracing::warn!("backend error at the boundary: {error}");
    match error {
        MexError::GraphQl { code, message, .. } => graphql_failure(*code, message),
        MexError::Request(iq) => iq_failure(iq),
        MexError::PayloadParsing(message) => (
            "WhatsApp sent a reply that could not be read".to_owned(),
            format!("MEX payload parsing error: {message}"),
        ),
        MexError::Json(inner) => {
            ("the request could not be completed".to_owned(), format!("JSON error: {inner}"))
        }
        MexError::InvalidJid(_) => ("the address was not accepted".to_owned(), error.to_string()),
        _ => ("the request could not be completed".to_owned(), error.to_string()),
    }
}

/// A fatal GraphQL answer for the directory query: the code
/// decides the reason, the message stays in the detail. A
/// stale persisted-query id is the request itself no longer
/// recognised, matching the library's own stale-query
/// heuristic, and it wins over the code: the server answers
/// that failure with a 404 too, and reading it as "nothing
/// here" would hide a broken request behind an empty
/// directory. A 429 is rate limiting by code alone, whatever
/// words ride with it. A bare 404 is the server saying there
/// is nothing here (the username read treats it the same
/// way); anything else the server refused is said as a
/// refusal, never as the generic fallback, with the code and
/// message kept for the log.
fn graphql_failure(code: i32, message: &str) -> (String, String) {
    let detail = format!("MEX GraphQL error: code={code}, message='{message}'");
    let m = message.to_lowercase();
    if m.contains("doc_id")
        || m.contains("persistedquery")
        || m.contains("persisted query")
        || m.contains("document not found")
        || m.contains("unknown query")
    {
        ("WhatsApp no longer recognises this directory request".to_owned(), detail)
    } else if code == 429
        || (m.contains("rate") && m.contains("limit"))
        || m.contains("too many requests")
        || m.contains("429")
    {
        ("WhatsApp is rate limiting this account; wait a while and try again".to_owned(), detail)
    } else if code == 404 {
        ("WhatsApp has no recommended channels for this account".to_owned(), detail)
    } else if m.contains("timed out") || m.contains("timeout") || m.contains("deadline") {
        ("it took too long; check the connection and try again".to_owned(), detail)
    } else if m.contains("connection")
        || m.contains("network")
        || m.contains("socket")
        || m.contains("dns")
        || m.contains("broken pipe")
        || m.contains("stream closed")
    {
        ("the connection had a problem; check the internet and try again".to_owned(), detail)
    } else if m.contains("not authorized")
        || m.contains("forbidden")
        || m.contains("401")
        || m.contains("403")
    {
        ("WhatsApp refused it for this account".to_owned(), detail)
    } else {
        ("WhatsApp refused the directory request".to_owned(), detail)
    }
}

/// An IQ-level failure of the directory query, matched by
/// variant like `send_failure`: a timeout is a timeout, a
/// dropped connection is a connection problem, and a server
/// error is a refusal whose code the log keeps. Anything
/// unclassified says only that the request could not be
/// completed, never a cause the error does not prove.
fn iq_failure(iq: &whatsapp_rust::request::IqError) -> (String, String) {
    use whatsapp_rust::request::IqError;
    let detail = iq.to_string();
    match iq {
        IqError::Timeout => {
            ("it took too long; check the connection and try again".to_owned(), detail)
        }
        IqError::NotConnected | IqError::Socket(_) | IqError::Disconnected(_) => {
            ("the connection had a problem; check the internet and try again".to_owned(), detail)
        }
        IqError::ServerError { code, .. } => (server_error_reason(*code).to_owned(), detail),
        _ => ("the request could not be completed".to_owned(), detail),
    }
}

/// The reason for a server IQ error, by code only: 429 is
/// rate limiting, 401/403 are a refusal for this account,
/// anything else is a refusal of this request.
fn server_error_reason(code: u16) -> &'static str {
    match code {
        429 => "WhatsApp is rate limiting this account; wait a while and try again",
        401 | 403 => "WhatsApp refused it for this account",
        _ => "WhatsApp refused the directory request",
    }
}

/// Dial code to ISO country, longest code first, for the
/// directory request below. Shared dial codes resolve to
/// their largest country (1 to US, 44 to GB); Kazakhstan
/// numbers under 7 are split out in [`country_iso`].
const DIAL_COUNTRIES: &[(&str, &str)] = &[
    ("211", "SS"),
    ("212", "MA"),
    ("213", "DZ"),
    ("216", "TN"),
    ("218", "LY"),
    ("220", "GM"),
    ("221", "SN"),
    ("222", "MR"),
    ("223", "ML"),
    ("224", "GN"),
    ("225", "CI"),
    ("226", "BF"),
    ("227", "NE"),
    ("228", "TG"),
    ("229", "BJ"),
    ("230", "MU"),
    ("231", "LR"),
    ("232", "SL"),
    ("233", "GH"),
    ("234", "NG"),
    ("235", "TD"),
    ("236", "CF"),
    ("237", "CM"),
    ("238", "CV"),
    ("239", "ST"),
    ("240", "GQ"),
    ("241", "GA"),
    ("242", "CG"),
    ("243", "CD"),
    ("244", "AO"),
    ("245", "GW"),
    ("248", "SC"),
    ("249", "SD"),
    ("250", "RW"),
    ("251", "ET"),
    ("252", "SO"),
    ("253", "DJ"),
    ("254", "KE"),
    ("255", "TZ"),
    ("256", "UG"),
    ("257", "BI"),
    ("258", "MZ"),
    ("260", "ZM"),
    ("261", "MG"),
    ("262", "RE"),
    ("263", "ZW"),
    ("264", "NA"),
    ("265", "MW"),
    ("266", "LS"),
    ("267", "BW"),
    ("268", "SZ"),
    ("269", "KM"),
    ("290", "SH"),
    ("291", "ER"),
    ("297", "AW"),
    ("298", "FO"),
    ("299", "GL"),
    ("350", "GI"),
    ("351", "PT"),
    ("352", "LU"),
    ("353", "IE"),
    ("354", "IS"),
    ("355", "AL"),
    ("356", "MT"),
    ("357", "CY"),
    ("358", "FI"),
    ("359", "BG"),
    ("370", "LT"),
    ("371", "LV"),
    ("372", "EE"),
    ("373", "MD"),
    ("374", "AM"),
    ("375", "BY"),
    ("376", "AD"),
    ("377", "MC"),
    ("378", "SM"),
    ("380", "UA"),
    ("381", "RS"),
    ("382", "ME"),
    ("383", "XK"),
    ("385", "HR"),
    ("386", "SI"),
    ("387", "BA"),
    ("389", "MK"),
    ("420", "CZ"),
    ("421", "SK"),
    ("423", "LI"),
    ("500", "FK"),
    ("501", "BZ"),
    ("502", "GT"),
    ("503", "SV"),
    ("504", "HN"),
    ("505", "NI"),
    ("506", "CR"),
    ("507", "PA"),
    ("508", "PM"),
    ("509", "HT"),
    ("590", "GP"),
    ("591", "BO"),
    ("592", "GY"),
    ("593", "EC"),
    ("594", "GF"),
    ("595", "PY"),
    ("596", "MQ"),
    ("597", "SR"),
    ("598", "UY"),
    ("599", "CW"),
    ("670", "TL"),
    ("672", "AQ"),
    ("673", "BN"),
    ("674", "NR"),
    ("675", "PG"),
    ("676", "TO"),
    ("677", "SB"),
    ("678", "VU"),
    ("679", "FJ"),
    ("680", "PW"),
    ("681", "WF"),
    ("682", "CK"),
    ("685", "WS"),
    ("686", "KI"),
    ("687", "NC"),
    ("688", "TV"),
    ("689", "PF"),
    ("691", "FM"),
    ("692", "MH"),
    ("850", "KP"),
    ("852", "HK"),
    ("853", "MO"),
    ("855", "KH"),
    ("856", "LA"),
    ("880", "BD"),
    ("886", "TW"),
    ("960", "MV"),
    ("961", "LB"),
    ("962", "JO"),
    ("963", "SY"),
    ("964", "IQ"),
    ("965", "KW"),
    ("966", "SA"),
    ("967", "YE"),
    ("968", "OM"),
    ("970", "PS"),
    ("971", "AE"),
    ("972", "IL"),
    ("973", "BH"),
    ("974", "QA"),
    ("975", "BT"),
    ("976", "MN"),
    ("977", "NP"),
    ("992", "TJ"),
    ("993", "TM"),
    ("994", "AZ"),
    ("995", "GE"),
    ("996", "KG"),
    ("998", "UZ"),
    ("20", "EG"),
    ("27", "ZA"),
    ("30", "GR"),
    ("31", "NL"),
    ("32", "BE"),
    ("33", "FR"),
    ("34", "ES"),
    ("36", "HU"),
    ("39", "IT"),
    ("40", "RO"),
    ("41", "CH"),
    ("43", "AT"),
    ("44", "GB"),
    ("45", "DK"),
    ("46", "SE"),
    ("47", "NO"),
    ("48", "PL"),
    ("49", "DE"),
    ("51", "PE"),
    ("52", "MX"),
    ("53", "CU"),
    ("54", "AR"),
    ("55", "BR"),
    ("56", "CL"),
    ("57", "CO"),
    ("58", "VE"),
    ("60", "MY"),
    ("61", "AU"),
    ("62", "ID"),
    ("63", "PH"),
    ("64", "NZ"),
    ("65", "SG"),
    ("66", "TH"),
    ("81", "JP"),
    ("82", "KR"),
    ("84", "VN"),
    ("86", "CN"),
    ("90", "TR"),
    ("91", "IN"),
    ("92", "PK"),
    ("93", "AF"),
    ("94", "LK"),
    ("95", "MM"),
    ("98", "IR"),
    ("1", "US"),
    ("7", "RU"),
];

/// The ISO country of an international phone number, by
/// longest dial-code prefix. None when no code matches, so
/// the caller omits the field instead of guessing.
fn country_iso(phone: &str) -> Option<&'static str> {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if digits.starts_with("76") || digits.starts_with("77") {
        return Some("KZ");
    }
    DIAL_COUNTRIES.iter().find(|(dial, _)| digits.starts_with(dial)).map(|(_, iso)| *iso)
}

/// The directory variables in the shape the native client
/// sends: a page of 20 recommendations for the account's
/// country. The country is not decoration: without
/// `country_codes` the server refuses the request (the
/// owner banner of 9 Dec 2026), and the generated
/// `Input` types the field as a single string where the
/// wire carries an array, so the request goes through
/// `raw_request` with these variables instead of the typed
/// mirror. An unknown country omits the field rather than
/// inventing one.
fn directory_variables(country: Option<&str>) -> serde_json::Value {
    let mut input = serde_json::json!({ "limit": 20 });
    if let Some(country) = country {
        input["country_codes"] = serde_json::json!([country]);
    }
    serde_json::json!({ "fetch_status_metadata": false, "input": input })
}

/// Answers [`BackendCommand::FetchChannelDirectory`]: the
/// recommended feed the native client's discovery surfaces
/// show. The library's typed newsletter facade has no
/// directory call, so the persisted operation runs through
/// the MEX executor and its answer is read by
/// [`channels_from_directory`].
pub(super) async fn fetch_channel_directory(client: &whatsapp_rust::Client, events: &EventSink) {
    use whatsapp_rust::wacore::iq::mex_operations::fetch_recommended_newsletters;
    let fail = |reason: String, detail: String| {
        events.emit(BackendEvent::ChannelDirectoryFailed {
            message: format!("Loading the channel directory failed: {reason}"),
            detail,
        });
    };
    let country = client.pn().and_then(|jid| country_iso(jid.user.as_ref()));
    let variables = directory_variables(country);
    let response = match client
        .mex()
        .execute(
            whatsapp_rust::mex_operation!(fetch_recommended_newsletters).raw_request(variables),
        )
        .await
    {
        Ok(response) => response,
        Err(e) => {
            let (reason, detail) = directory_failure(&e);
            fail(reason, detail);
            return;
        }
    };
    match response.data {
        Some(data) => {
            events.emit(BackendEvent::ChannelDirectoryListed {
                channels: channels_from_directory(&data),
            });
        }
        None => {
            let (reason, detail) = match response.fatal_error() {
                Some(fatal) => graphql_failure(fatal.error_code().unwrap_or(500), &fatal.message),
                None => {
                    ("the server sent no answer".to_owned(), "the server sent no answer".to_owned())
                }
            };
            fail(reason, detail);
        }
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

    /// A directory fetch failure names its cause instead of
    /// the generic fallback (RIF-249): the 0.4.6 banner read
    /// `Loading the channel directory failed: it failed; try
    /// again` for every MEX failure, because `error_words`
    /// matches the error's `Display` and the `Request`
    /// variant displays only as `IQ request failed`.
    #[test]
    fn a_timed_out_directory_request_says_it_took_too_long() {
        use whatsapp_rust::request::IqError;
        use whatsapp_rust::MexError;
        let (reason, detail) = super::directory_failure(&MexError::Request(IqError::Timeout));
        assert_eq!(reason, "it took too long; check the connection and try again");
        assert!(detail.contains("timed out"), "{detail}");
        assert!(!reason.contains("it failed"), "{reason}");
    }

    #[test]
    fn a_dropped_connection_says_the_connection_had_a_problem() {
        use whatsapp_rust::request::IqError;
        use whatsapp_rust::MexError;
        let (reason, detail) = super::directory_failure(&MexError::Request(IqError::NotConnected));
        assert_eq!(reason, "the connection had a problem; check the internet and try again");
        assert!(detail.contains("not connected"), "{detail}");
    }

    #[test]
    fn a_server_429_says_rate_limiting_not_a_generic_failure() {
        assert_eq!(
            super::server_error_reason(429),
            "WhatsApp is rate limiting this account; wait a while and try again"
        );
        assert_eq!(super::server_error_reason(401), "WhatsApp refused it for this account");
        assert_eq!(super::server_error_reason(500), "WhatsApp refused the directory request");
    }

    /// The owner's exact 0.4.6 shape: a fatal GraphQL error
    /// the word classifier cannot read (code 500, a message
    /// with no keyword) used to render as `it failed; try
    /// again`. It now reads as a refusal, and the detail keeps
    /// the code and message that settle what the server did.
    #[test]
    fn an_unreadable_graphql_refusal_is_a_refusal_not_a_generic_failure() {
        use whatsapp_rust::MexError;
        let error = MexError::GraphQl {
            code: 500,
            message: "Fatal server error".to_owned(),
            source: Box::new(std::io::Error::other("boom")),
        };
        let (reason, detail) = super::directory_failure(&error);
        assert_eq!(reason, "WhatsApp refused the directory request");
        assert!(detail.contains("code=500"), "{detail}");
        assert!(detail.contains("Fatal server error"), "{detail}");
    }

    #[test]
    fn a_graphql_404_says_there_are_no_recommended_channels() {
        use whatsapp_rust::MexError;
        let error = MexError::GraphQl {
            code: 404,
            message: "no username".to_owned(),
            source: Box::new(std::io::Error::other("boom")),
        };
        let (reason, detail) = super::directory_failure(&error);
        assert_eq!(reason, "WhatsApp has no recommended channels for this account");
        assert!(detail.contains("code=404"), "{detail}");
    }

    #[test]
    fn a_stale_persisted_query_id_says_the_request_is_no_longer_recognised() {
        let (reason, detail) =
            super::graphql_failure(400, "PersistedQueryNotFound for doc_id 25806748772361516");
        assert_eq!(reason, "WhatsApp no longer recognises this directory request");
        assert!(detail.contains("code=400"), "{detail}");
    }

    #[test]
    fn a_graphql_rate_limit_message_says_rate_limiting() {
        let (reason, _) = super::graphql_failure(500, "too many requests from this account");
        assert_eq!(reason, "WhatsApp is rate limiting this account; wait a while and try again");
    }

    /// The stale-query wording wins over its 404 code: the
    /// server answers a dead persisted query with 404, and
    /// reading that as an empty directory would hide the
    /// broken request.
    #[test]
    fn a_404_persisted_query_not_found_is_not_an_empty_directory() {
        let (reason, detail) =
            super::graphql_failure(404, "PersistedQueryNotFound for doc_id 25806748772361516");
        assert_eq!(reason, "WhatsApp no longer recognises this directory request");
        assert!(detail.contains("code=404"), "{detail}");
    }

    /// A 429 code is rate limiting by itself, even when the
    /// message carries no rate-limit words.
    #[test]
    fn a_graphql_429_code_says_rate_limiting() {
        let (reason, detail) = super::graphql_failure(429, "Fatal server error");
        assert_eq!(reason, "WhatsApp is rate limiting this account; wait a while and try again");
        assert!(detail.contains("code=429"), "{detail}");
    }

    #[test]
    fn an_unreadable_reply_says_so_and_a_bad_request_says_it_could_not_complete() {
        use whatsapp_rust::MexError;
        let (reason, detail) =
            super::directory_failure(&MexError::PayloadParsing("missing data".to_owned()));
        assert_eq!(reason, "WhatsApp sent a reply that could not be read");
        assert!(detail.contains("missing data"), "{detail}");
        let json = serde_json::from_str::<serde_json::Value>("not json").unwrap_err();
        let (reason, _) = super::directory_failure(&MexError::Json(json));
        assert_eq!(reason, "the request could not be completed");
    }

    #[test]
    fn an_invalid_jid_says_the_address_was_not_accepted() {
        use whatsapp_rust::MexError;
        let bad_jid = "not-a-valid-jid".parse::<whatsapp_rust::Jid>().unwrap_err();
        let (reason, _) = super::directory_failure(&MexError::InvalidJid(bad_jid));
        assert_eq!(reason, "the address was not accepted");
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

    /// The directory request carries the account country as
    /// an array and the native page size: the old shape
    /// (limit 30, no country) is the one WhatsApp refused.
    #[test]
    fn the_directory_request_carries_the_country() {
        let variables = super::directory_variables(Some("ID"));
        assert_eq!(variables["fetch_status_metadata"], false);
        assert_eq!(variables["input"]["limit"], 20);
        assert_eq!(variables["input"]["country_codes"], serde_json::json!(["ID"]));
        let unknown = super::directory_variables(None);
        assert!(unknown["input"].get("country_codes").is_none());
    }

    #[test]
    fn a_phone_number_reads_its_country_by_dial_code() {
        assert_eq!(super::country_iso("6281234567890"), Some("ID"));
        assert_eq!(super::country_iso("14155550123"), Some("US"));
        assert_eq!(super::country_iso("442071234567"), Some("GB"));
        assert_eq!(super::country_iso("77011234567"), Some("KZ"));
        assert_eq!(super::country_iso("79161234567"), Some("RU"));
        assert_eq!(super::country_iso("999123"), None);
        assert_eq!(super::country_iso(""), None);
    }
}

//! Load a synthgen dataset into a real store and measure it.
//!
//! The dataset comes from `tools/perf/synthgen.py` (RIF-81); this
//! harness is the store-level half of the stress catalog
//! (`tools/perf/stress-catalog.md` scenarios S1, S3 and S4). It
//! upserts the generated chats and messages into a real SQLCipher
//! store, then measures reopen, search over the loaded archive,
//! and heaviest-chat load and paging. Every number it prints is
//! measured on this run; a search hit count that disagrees with
//! the manifest's planted count fails the run instead of being
//! reported as a slow run.
//!
//! Ignored by default, like the drain and read benches: the
//! normal test suite never pays for it. Run one dataset per
//! process invocation:
//!
//! `PERF_SYNTHGEN_DIR=/tmp/synth-10k PERF_SYNTHGEN_LABEL=10k cargo test -p store --release --test perf_synthgen -- --ignored --nocapture --exact bench_synthgen_load`
//!
//! Env knobs:
//! - `PERF_SYNTHGEN_DIR`: dataset directory holding
//!   `chats.jsonl`, `messages.jsonl` and `manifest.json`
//!   (required).
//! - `PERF_SYNTHGEN_DB`: store file to build (default a temp
//!   file named after the process id; removed after the run).
//! - `PERF_SYNTHGEN_LABEL`: label printed with the result lines.
//! - `PERF_SYNTHGEN_BOX`: box class recorded in the JSON line
//!   (default `unknown`; the stress driver passes
//!   `upstash-large-aarch64`).
//! - `PERF_SYNTHGEN_KEEP_DB`: when set to `1`, keep the built
//!   store file instead of removing it.

use std::time::Instant;

fn value_str(value: &serde_json::Value, key: &str) -> String {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("").to_owned()
}

fn value_bool(value: &serde_json::Value, key: &str) -> bool {
    value.get(key).and_then(serde_json::Value::as_bool).unwrap_or(false)
}

fn value_i64(value: &serde_json::Value, key: &str) -> i64 {
    value.get(key).and_then(serde_json::Value::as_i64).unwrap_or(0)
}

fn value_u64(value: &serde_json::Value, key: &str) -> u64 {
    value.get(key).and_then(serde_json::Value::as_u64).unwrap_or(0)
}

fn chat_kind(kind: &str) -> backend::LiveChatKind {
    match kind {
        "group" => backend::LiveChatKind::Group,
        "channel" => backend::LiveChatKind::Channel,
        "broadcast" => backend::LiveChatKind::Broadcast,
        _ => backend::LiveChatKind::Dm,
    }
}

fn parse_chat(value: &serde_json::Value) -> backend::LiveChat {
    backend::LiveChat {
        jid: value_str(value, "jid"),
        title: value_str(value, "title"),
        kind: chat_kind(&value_str(value, "kind")),
        preview: value_str(value, "preview"),
        preview_sender: None,
        timestamp: value_i64(value, "timestamp"),
        unread: value.get("unread").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32,
        unread_reported: false,
        archived: value_bool(value, "archived"),
        locked: false,
        pinned: value_bool(value, "pinned"),
        ephemeral_secs: 0,
        muted: value_bool(value, "muted"),
        mute_until: 0,
        parent_jid: None,
        is_parent: false,
        from_history: true,
    }
}

/// The media stand-in thumbnail: the drain bench uses the same
/// 512-byte filler for photo and video rows, so the payload path
/// is exercised without pretending a real thumbnail exists.
fn thumb() -> Vec<u8> {
    vec![0x5Au8; 512]
}

fn parse_message(value: &serde_json::Value) -> (backend::LiveMessage, i64) {
    let mut msg = backend::LiveMessage::text(
        value_str(value, "id"),
        value_str(value, "chat_jid"),
        value.get("sender").and_then(|v| v.as_str()).map(str::to_owned),
        value_str(value, "body"),
        value_i64(value, "timestamp"),
        value_bool(value, "from_me"),
    );
    msg.sender_jid = value
        .get("sender_jid")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    msg.quoted_sender = value
        .get("quoted_sender")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    msg.quoted_body = value
        .get("quoted_body")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    msg.edited = value_bool(value, "edited");
    msg.forwarded = value_bool(value, "forwarded");
    msg.forwarding_score =
        value.get("forwarding_score").and_then(serde_json::Value::as_u64).unwrap_or(0) as u32;
    msg.starred = value_bool(value, "starred");
    msg.reactions = value
        .get("reactions")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let emoji = value_str(item, "emoji");
                    let count = value_u64(item, "count") as u32;
                    if emoji.is_empty() { None } else { Some((emoji, count)) }
                })
                .collect()
        })
        .unwrap_or_default();
    let kind = value_str(value, "kind");
    match kind.as_str() {
        "photo" => {
            msg.kind = backend::LiveMessageKind::Media {
                media: backend::MediaKind::Photo,
                caption: value_str(value, "caption"),
                seconds: 0,
                size_bytes: value_u64(value, "size_bytes"),
            };
            msg.photo_thumbnail = Some(thumb());
        }
        "video" => {
            msg.kind = backend::LiveMessageKind::Media {
                media: backend::MediaKind::Video,
                caption: value_str(value, "caption"),
                seconds: value_u64(value, "seconds") as u32,
                size_bytes: value_u64(value, "size_bytes"),
            };
            msg.video_thumbnail = Some(thumb());
        }
        "voice" => {
            msg.kind = backend::LiveMessageKind::Media {
                media: backend::MediaKind::Voice,
                caption: String::new(),
                seconds: value_u64(value, "seconds") as u32,
                size_bytes: value_u64(value, "size_bytes"),
            };
        }
        "document" => {
            msg.kind = backend::LiveMessageKind::Media {
                media: backend::MediaKind::Document,
                caption: value_str(value, "caption"),
                seconds: 0,
                size_bytes: value_u64(value, "size_bytes"),
            };
            msg.document_name = Some(value_str(value, "caption"));
        }
        "sticker" => {
            msg.kind = backend::LiveMessageKind::Media {
                media: backend::MediaKind::Sticker,
                caption: String::new(),
                seconds: 0,
                size_bytes: value_u64(value, "size_bytes"),
            };
        }
        "poll" => {
            let poll = value.get("poll").cloned().unwrap_or(serde_json::Value::Null);
            msg.kind = backend::LiveMessageKind::Poll {
                question: value_str(&poll, "question"),
                options: poll
                    .get("options")
                    .and_then(|v| v.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                let label = item.get(0)?.as_str()?.to_owned();
                                let votes = item.get(1)?.as_u64().unwrap_or(0) as u32;
                                Some((label, votes))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                multiple: value_bool(&poll, "multiple"),
                my_votes: Vec::new(),
                correct: None,
            };
        }
        "event" => {
            let event = value.get("event").cloned().unwrap_or(serde_json::Value::Null);
            msg.kind = backend::LiveMessageKind::Event {
                name: value_str(&event, "name"),
                description: value_str(&event, "description"),
                start_time: value_i64(&event, "start_time"),
                end_time: value_i64(&event, "end_time"),
                location: value_str(&event, "location"),
                join_link: String::new(),
                scheduled_call: false,
                extra_guests: true,
                canceled: false,
                my_rsvp: None,
                going: 0,
                maybe: 0,
                not_going: 0,
            };
        }
        "location" => {
            let place = value.get("location").cloned().unwrap_or(serde_json::Value::Null);
            msg.kind = backend::LiveMessageKind::Location {
                name: value_str(&place, "name"),
                latitude: place.get("latitude").and_then(serde_json::Value::as_f64).unwrap_or(0.0),
                longitude: place
                    .get("longitude")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0),
            };
        }
        "contact" => {
            msg.kind = backend::LiveMessageKind::Contact {
                name: value_str(value, "body"),
                phone: String::new(),
            };
        }
        _ => {}
    }
    msg.from_history = true;
    (msg, 0)
}

fn read_jsonl(path: &std::path::Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(path).expect("jsonl file reads");
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("jsonl line parses"))
        .collect()
}

fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    samples[samples.len() / 2]
}

fn search_timed(store: &store::Store, query: &str, limit: usize) -> (f64, usize) {
    let mut samples = Vec::with_capacity(3);
    let mut hits = 0;
    for _ in 0..3 {
        let start = Instant::now();
        let found = store.search_messages(query, limit).expect("search runs");
        samples.push(start.elapsed().as_secs_f64() * 1000.0);
        hits = found.len();
    }
    (median_ms(samples), hits)
}

#[test]
#[ignore = "benchmark harness; run explicitly with --ignored --nocapture"]
fn bench_synthgen_load() {
    let dir = std::env::var("PERF_SYNTHGEN_DIR")
        .map(std::path::PathBuf::from)
        .expect("PERF_SYNTHGEN_DIR must point at a synthgen dataset directory");
    let label = std::env::var("PERF_SYNTHGEN_LABEL").unwrap_or_else(|_| "synthgen".to_owned());
    let box_class =
        std::env::var("PERF_SYNTHGEN_BOX").unwrap_or_else(|_| "unknown".to_owned());
    let keep_db = std::env::var("PERF_SYNTHGEN_KEEP_DB").map_or(false, |v| v == "1");
    let db_path = std::env::var("PERF_SYNTHGEN_DB").map_or_else(
        |_| std::env::temp_dir().join(format!("perf-synthgen-{}.db", std::process::id())),
        std::path::PathBuf::from,
    );
    let manifest_text =
        std::fs::read_to_string(dir.join("manifest.json")).expect("manifest.json reads");
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest_text).expect("manifest.json parses");
    let tier = value_str(&manifest, "tier");
    let seed = value_i64(&manifest, "seed");
    let heaviest_jid = value_str(&manifest, "heaviest_chat_jid");
    let common_term = value_str(&manifest, "common_term");
    let rare_term = value_str(&manifest, "rare_term");
    let common_expected =
        value_u64(&manifest, "common_planted") + value_u64(&manifest, "rare_planted");
    let rare_expected = value_u64(&manifest, "rare_planted");

    let chats: Vec<backend::LiveChat> =
        read_jsonl(&dir.join("chats.jsonl")).iter().map(parse_chat).collect();
    let messages: Vec<(backend::LiveMessage, i64)> = read_jsonl(&dir.join("messages.jsonl"))
        .iter()
        .map(parse_message)
        .collect();
    assert_eq!(
        chats.len() as u64,
        value_u64(&manifest, "chats"),
        "chat count disagrees with the manifest"
    );
    assert_eq!(
        messages.len() as u64,
        value_u64(&manifest, "messages"),
        "message count disagrees with the manifest"
    );

    let key = [7u8; 32];
    let open_start = Instant::now();
    let store = store::Store::open(&db_path, &key).expect("store opens");
    let open_ms = open_start.elapsed().as_secs_f64() * 1000.0;

    let chats_start = Instant::now();
    store.upsert_chats(&chats).expect("chats upsert");
    let chats_ms = chats_start.elapsed().as_secs_f64() * 1000.0;

    let upsert_start = Instant::now();
    for batch in messages.chunks(10_000) {
        store.upsert_messages(batch).expect("messages upsert");
    }
    let upsert_ms = upsert_start.elapsed().as_secs_f64() * 1000.0;
    let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    drop(store);

    let reopen_start = Instant::now();
    let store = store::Store::open(&db_path, &key).expect("store reopens");
    let reopen_ms = reopen_start.elapsed().as_secs_f64() * 1000.0;

    let search_limit = messages.len() + 10;
    let (common_ms, common_hits) = search_timed(&store, &common_term, search_limit);
    let (rare_ms, rare_hits) = search_timed(&store, &rare_term, search_limit);
    assert_eq!(
        common_hits as u64, common_expected,
        "common search hit count disagrees with the planted count"
    );
    assert_eq!(
        rare_hits as u64, rare_expected,
        "rare search hit count disagrees with the planted count"
    );

    let load_start = Instant::now();
    let heaviest = store.messages(&heaviest_jid).expect("heaviest chat loads");
    let heaviest_ms = load_start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(
        heaviest.len() as u64,
        value_u64(&manifest, "heaviest_chat_messages"),
        "heaviest chat message count disagrees with the manifest"
    );
    let mut page_samples = Vec::with_capacity(5);
    let mut cursor_ts = i64::MAX;
    let mut cursor_id = String::new();
    for _ in 0..5 {
        let page_start = Instant::now();
        let page = store
            .messages_before(&heaviest_jid, cursor_ts, &cursor_id, 50)
            .expect("heaviest chat pages");
        page_samples.push(page_start.elapsed().as_secs_f64() * 1000.0);
        if page.is_empty() {
            break;
        }
        // messages_before returns the page oldest-first, so the
        // next page back starts from the page's first row.
        let (first, _) = page.first().expect("page is non-empty");
        cursor_ts = first.timestamp;
        cursor_id = first.id.clone();
    }
    let page_ms = median_ms(page_samples);

    println!(
        "synthgen[{label}] tier={tier} seed={seed} chats={} messages={} open_ms={open_ms:.1} \
         chats_upsert_ms={chats_ms:.1} messages_upsert_ms={upsert_ms:.1} \
         rows_per_sec={:.0} db_bytes={db_bytes} reopen_ms={reopen_ms:.1} \
         search_common_ms={common_ms:.1} search_common_hits={common_hits} \
         search_rare_ms={rare_ms:.1} search_rare_hits={rare_hits} \
         heaviest_full_load_ms={heaviest_ms:.1} heaviest_messages={} \
         heaviest_page_ms={page_ms:.1}",
        chats.len(),
        messages.len(),
        messages.len() as f64 / (upsert_ms / 1000.0),
        heaviest.len(),
    );
    println!(
        "synthgen_json {{\"label\": \"{label}\", \"box_class\": \"{box_class}\", \
         \"tier\": \"{tier}\", \"seed\": {seed}, \"chats\": {}, \"messages\": {}, \
         \"open_ms\": {open_ms:.1}, \"chats_upsert_ms\": {chats_ms:.1}, \
         \"messages_upsert_ms\": {upsert_ms:.1}, \"db_bytes\": {db_bytes}, \
         \"reopen_ms\": {reopen_ms:.1}, \"search_common_ms\": {common_ms:.1}, \
         \"search_common_hits\": {common_hits}, \"search_common_planted\": {common_expected}, \
         \"search_rare_ms\": {rare_ms:.1}, \"search_rare_hits\": {rare_hits}, \
         \"search_rare_planted\": {rare_expected}, \
         \"heaviest_full_load_ms\": {heaviest_ms:.1}, \
         \"heaviest_messages\": {}, \"heaviest_page_ms\": {page_ms:.1}}}",
        chats.len(),
        messages.len(),
        heaviest.len(),
    );
    drop(store);
    if !keep_db {
        let _ = std::fs::remove_file(&db_path);
        let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
        let _ = std::fs::remove_file(db_path.with_extension("db-shm"));
    }
}

#[test]
fn synthgen_kind_mapping_stays_stable() {
    let row = serde_json::json!({
        "id": "synth-7-0000001",
        "chat_jid": "15550000001@s.whatsapp.net",
        "sender": "Emma Smith",
        "sender_jid": null,
        "body": "Photo",
        "timestamp": 1_700_000_100,
        "from_me": false,
        "kind": "photo",
        "caption": "Photo from the weekend",
        "seconds": 0,
        "size_bytes": 120_000,
        "quoted_sender": null,
        "quoted_body": null,
        "reactions": [],
        "edited": false,
        "forwarded": false,
        "forwarding_score": 0,
        "starred": false,
        "media_ref": null,
        "poll": null,
        "event": null,
        "location": null
    });
    let (msg, _) = parse_message(&row);
    assert!(matches!(
        msg.kind,
        backend::LiveMessageKind::Media { media: backend::MediaKind::Photo, .. }
    ));
    assert!(msg.photo_thumbnail.is_some());
    assert!(msg.from_history);
}

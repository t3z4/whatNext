//! Tests for the debug redaction and bundle code (split from debug.rs).
use super::*;

#[test]
fn redact_masks_base64_bearer_suffixes_and_newer_token_shapes() {
    let out = redact("Authorization: Bearer abc/def== end");
    assert!(!out.contains("abc/def"), "{out}");
    assert!(!out.contains("def=="), "{out}");
    let gh = redact("key github_pat_11ABCDEFG0xyz here");
    assert!(!gh.contains("11ABCDEFG0xyz"), "{gh}");
    let aws = redact("temp ASIAIOSFODNN7EXAMPLE end");
    assert!(!aws.contains("ASIAIOSFODNN7EXAMPLE"), "{aws}");
}

#[test]
fn redact_masks_bearer_and_provider_tokens_fully() {
    let line =
        "Authorization: Bearer abcDEF123456789 tail ghp_ABCDEFGHIJ1234567890 AKIAIOSFODNN7EXAMPLE";
    let out = redact(line);
    assert!(!out.contains("abcDEF123456789"), "{out}");
    assert!(!out.contains("ghp_ABCDEFGHIJ"), "{out}");
    assert!(!out.contains("AKIAIOSFODNN7EXAMPLE"), "{out}");
    assert!(out.contains("Bearer ***"), "{out}");
}

#[test]
fn redact_removes_api_keys_pair_codes_and_phones() {
    let line = "auth sk-AbC123_xYz-987654 done pair_code=ABCD2345 token=zzz \
                from +1 555-013-4472 ok";
    let out = redact(line);
    assert!(!out.contains("sk-AbC123"), "key leaked: {out}");
    assert!(!out.contains("ABCD2345"), "pair code leaked: {out}");
    assert!(!out.contains("555-013"), "phone leaked: {out}");
    assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
}

#[test]
fn redact_masks_json_and_header_secret_assignments() {
    let out = redact(r#"{"token": "abc123secret", "secret": "shh-value", "note": "kept"}"#);
    assert!(!out.contains("abc123secret"), "{out}");
    assert!(!out.contains("shh-value"), "{out}");
    assert!(out.contains("kept"), "{out}");
    let out = redact("Cookie: sessionid=xyz789; theme=dark");
    assert!(!out.contains("xyz789"), "{out}");
    let out = redact("Authorization: Basic dXNlcjpwYXNzd29yZA== end");
    assert!(!out.contains("dXNlcjpwYXNzd29yZA"), "{out}");
    assert!(out.contains("Basic ***"), "{out}");
    let out = redact("passwd=hunter2value end");
    assert!(!out.contains("hunter2value"), "{out}");
}

#[test]
fn redact_masks_json_web_tokens() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturepart";
    let out = redact(&format!("auth {jwt} done"));
    assert!(!out.contains("eyJzdWIi"), "{out}");
    assert!(!out.contains("signaturepart"), "{out}");
    assert!(out.contains("done"), "{out}");
}

#[test]
fn short_digit_runs_are_not_phones() {
    assert_eq!(mask_phones("code 1234 and 42"), "code 1234 and 42");
}

#[test]
fn ring_is_ordered_and_bounded() {
    let mut ring = TraceRing::new(3);
    for i in 0..5u64 {
        ring.push(i * 10, "backend", &format!("event {i}"), None, None);
    }
    let entries = ring.entries();
    assert_eq!(entries.len(), 3);
    assert!(entries.windows(2).all(|w| w[0].seq < w[1].seq));
    assert!(entries.windows(2).all(|w| w[0].at_ms <= w[1].at_ms));
    assert_eq!(entries[0].summary, "event 2");
}

#[test]
fn ring_summaries_are_redacted_at_push() {
    let mut ring = TraceRing::new(10);
    ring.push(0, "backend", "key sk-SuperSecretKey123 used", None, None);
    assert!(!ring.entries()[0].summary.contains("SuperSecret"));
}

#[test]
fn export_excludes_bodies_by_default() {
    let mut ring = TraceRing::new(10);
    ring.push(0, "message", "incoming text", None, Some("hello world body".to_owned()));
    let without = ring.export_json(false);
    assert!(!without.contains("hello world body"));
    let with = ring.export_json(true);
    assert!(with.contains("hello world body"));
}

#[test]
fn bundle_contains_redacted_members() {
    let inputs = BundleInputs {
        timeline_json: "[{\"summary\":\"pair_code=ABCD2345\"}]".to_owned(),
        logs: vec![(
            "whatNext.log".to_owned(),
            "login sk-MySecretKey999 from 15550134472".to_owned(),
        )],
        build_info: "whatNext 0.20.0".to_owned(),
        crash_report: Some("panic at src/lib.rs".to_owned()),
        state_summary_json: "{\"screen\":\"chats\"}".to_owned(),
    };
    let bytes = build_bundle(&inputs).expect("bundle builds");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> =
        zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
    assert!(names.iter().any(|n| n == "timeline.json"));
    assert!(names.iter().any(|n| n == "build-info.txt"));
    assert!(names.iter().any(|n| n == "logs/whatNext.log"));
    assert!(names.iter().any(|n| n == "crash-report.txt"));
    assert!(names.iter().any(|n| n == "README.txt"));
    for name in &names {
        let mut f = zip.by_name(name).unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut f, &mut text).unwrap();
        assert!(!text.contains("MySecretKey999"), "{name} leaked a key");
        assert!(!text.contains("ABCD2345"), "{name} leaked a pair code");
        assert!(!text.contains("15550134472"), "{name} leaked a phone");
    }
}

/// A zip sink that fails every write, standing in for a
/// failing archive finish or member write. `Seek` reports
/// success so the failure under test is the write itself.
#[derive(Debug)]
struct FailingSink;

impl std::io::Write for FailingSink {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("injected bundle write failure"))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl std::io::Seek for FailingSink {
    fn seek(&mut self, _pos: std::io::SeekFrom) -> std::io::Result<u64> {
        Ok(0)
    }
}

#[test]
fn bundle_write_failure_is_returned_not_swallowed() {
    let inputs = BundleInputs {
        timeline_json: "[]".to_owned(),
        logs: Vec::new(),
        build_info: "whatNext test".to_owned(),
        crash_report: None,
        state_summary_json: "{}".to_owned(),
    };
    let err = write_bundle(&inputs, FailingSink)
        .expect_err("a failing zip sink must surface as an error");
    // The zip error's own Display is terse ("i/o error"), so
    // walk the source chain for the injected failure.
    let mut text = err.to_string();
    let mut source: Option<&(dyn std::error::Error + 'static)> = std::error::Error::source(&err);
    while let Some(e) = source {
        text.push_str(&e.to_string());
        source = e.source();
    }
    assert!(text.contains("injected bundle write failure"), "{text}");
}

#[test]
fn bundle_happy_path_round_trips_as_a_readable_zip() {
    let inputs = BundleInputs {
        timeline_json: "[]".to_owned(),
        logs: vec![("app.log".to_owned(), "hello".to_owned())],
        build_info: "whatNext test build".to_owned(),
        crash_report: None,
        state_summary_json: "{}".to_owned(),
    };
    let bytes = build_bundle(&inputs).expect("bundle builds");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .expect("the built bundle is a readable zip");
    let names: Vec<String> =
        zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
    assert_eq!(
        names,
        vec!["timeline.json", "state-summary.json", "build-info.txt", "logs/app.log", "README.txt"]
    );
    let mut info = zip.by_name("build-info.txt").unwrap();
    let mut text = String::new();
    std::io::Read::read_to_string(&mut info, &mut text).unwrap();
    assert_eq!(text, "whatNext test build");
}

/// In-memory sink whose contents a test can inspect after
/// writing through a [`ScrubWriter`] clone.
#[derive(Clone, Default)]
struct SharedBuf(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for SharedBuf {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl SharedBuf {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

#[test]
fn scrub_writer_scrubs_secrets_phones_and_auth_headers() {
    let sink = SharedBuf::default();
    let mut w = ScrubWriter::new(sink.clone());
    w.write_all(b"login from +1 555-013-4472 with sk-AbC123_xYz-987654\n").unwrap();
    w.write_all(b"Authorization: Bearer abcDEF123456789 token=zzz999888\n").unwrap();
    w.write_all(b"Authorization: Basic dXNlcjpwYXNzd29yZA==\n").unwrap();
    w.write_all(b"{\"api_key\": \"hunter2secretvalue\"}\n").unwrap();
    w.flush().unwrap();
    let out = sink.text();
    assert!(!out.contains("555-013"), "phone leaked: {out}");
    assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
    assert!(!out.contains("sk-AbC123"), "API key leaked: {out}");
    assert!(!out.contains("abcDEF123456789"), "bearer token leaked: {out}");
    assert!(!out.contains("zzz999888"), "labelled token leaked: {out}");
    assert!(!out.contains("dXNlcjpwYXNzd29yZA"), "basic token leaked: {out}");
    assert!(!out.contains("hunter2secretvalue"), "JSON secret leaked: {out}");
}

#[test]
fn scrub_writer_holds_a_partial_line_until_its_newline() {
    let sink = SharedBuf::default();
    let mut w = ScrubWriter::new(sink.clone());
    w.write_all(b"secret sk-AbC123_xYz-987654 no newline yet").unwrap();
    w.flush().unwrap();
    assert_eq!(sink.text(), "", "a partial line must never be flushed raw");
    w.write_all(b"\n").unwrap();
    let out = sink.text();
    assert!(!out.contains("sk-AbC123"), "completed line leaked: {out}");
    assert!(out.ends_with('\n'), "{out}");
}

#[test]
fn scrub_writer_survives_split_and_invalid_input() {
    let sink = SharedBuf::default();
    let mut w = ScrubWriter::new(sink.clone());
    // Chunks of 3 bytes split multi-byte characters and the
    // secret itself; the adapter buffers raw bytes, so the
    // assembled line is still scrubbed as a whole.
    let line = "user İrem sk-AbC123_xYz-987654 ok\n";
    for chunk in line.as_bytes().chunks(3) {
        w.write_all(chunk).unwrap();
    }
    // Invalid UTF-8 must not panic either; the token is still
    // masked after lossy decoding.
    w.write_all(b"bad \xff\xfe bytes token=zzz999888\n").unwrap();
    w.flush().unwrap();
    let out = sink.text();
    assert!(!out.contains("AbC123"), "split secret leaked: {out}");
    assert!(!out.contains("zzz999888"), "invalid-UTF8 line leaked: {out}");
}

#[test]
fn scrub_writer_clones_share_one_line_buffer() {
    let sink = SharedBuf::default();
    let mut w1 = ScrubWriter::new(sink.clone());
    let mut w2 = w1.clone();
    w1.write_all(b"tok").unwrap();
    w2.write_all(b"en=zzz999888\n").unwrap();
    let out = sink.text();
    assert!(!out.contains("zzz999888"), "line split across clones leaked: {out}");
}

#[test]
fn scrub_writer_redacts_the_home_prefix() {
    let sink = SharedBuf::default();
    let mut w = ScrubWriter::with_home(sink.clone(), PathBuf::from("/home/rifan"));
    w.write_all(b"open /home/rifan/whatNext/archive.db failed\n").unwrap();
    let out = sink.text();
    assert!(!out.contains("/home/rifan"), "home path leaked: {out}");
    assert!(out.contains("~/whatNext/archive.db"), "{out}");
}

#[test]
fn bundle_and_rings_scrub_json_shaped_secrets() {
    let inputs = BundleInputs {
        timeline_json: "[{\"api_key\": \"hunter2secretvalue\"}]".to_owned(),
        logs: vec![(
            "../../escape.log".to_owned(),
            "secret=zzz999888 Authorization: Basic dXNlcjpwYXNzd29yZA==".to_owned(),
        )],
        build_info: "whatNext test".to_owned(),
        crash_report: None,
        state_summary_json: "{}".to_owned(),
    };
    let bytes = build_bundle(&inputs).expect("bundle builds");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> =
        zip.file_names().map(|n| n.expect("member name").into_owned()).collect();
    assert!(names.iter().any(|n| n == "logs/escape.log"), "{names:?}");
    assert!(names.iter().all(|n| !n.contains("..")), "{names:?}");
    for name in &names {
        let mut f = zip.by_name(name).unwrap();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut f, &mut text).unwrap();
        assert!(!text.contains("hunter2secretvalue"), "{name} leaked: {text}");
        assert!(!text.contains("zzz999888"), "{name} leaked: {text}");
        assert!(!text.contains("dXNlcjpwYXNzd29yZA"), "{name} leaked: {text}");
    }
    let mut ring = LogRing::new(10);
    ring.push("info", "app", "{\"token\": \"hunter2secretvalue\"}");
    assert!(!ring.filtered(None, "", 10)[0].message.contains("hunter2secretvalue"));
}

#[test]
fn redact_removes_jids_dotted_phones_and_url_passwords() {
    let out = redact(
        "chat 6281234567890@s.whatsapp.net group 120207123456789@g.us \
         channel 120363123456789@newsletter call +62.812.3456.7890 \
         via https://user:hunter2secret@example.com/path end",
    );
    assert!(!out.contains("6281234567890"), "{out}");
    assert!(!out.contains("whatsapp"), "JID domain leaked: {out}");
    assert!(!out.contains("@g.us"), "group JID leaked: {out}");
    assert!(!out.contains("newsletter"), "channel JID leaked: {out}");
    assert!(!out.contains("812.3456"), "dotted phone leaked: {out}");
    assert!(!out.contains("hunter2secret"), "URL password leaked: {out}");
    assert!(out.contains("example.com/path"), "host kept: {out}");
}

#[test]
fn redact_assignment_mask_survives_length_changing_lowercase() {
    // The dotted capital I lowercases to a longer byte
    // sequence; offsets taken from a lowercased copy would
    // land past the value and leak or panic.
    let out = redact("user \u{130}rem token=zzz999888 done");
    assert!(!out.contains("zzz999888"), "{out}");
    assert!(out.contains("token=***"), "{out}");
}

#[test]
fn redact_masks_provider_tokens_pem_blocks_and_emails() {
    let out = redact(
        "slack xoxb-1234567890-abcdefghij gitlab glpat-abcdefghij123456 \
         stripe sk_live_abcdefghij123456 mail rifan.example+tag@mail.example.com \
         key -----BEGIN RSA PRIVATE KEY----- MIIsecretbody -----END RSA PRIVATE KEY----- end",
    );
    for leaked in [
        "1234567890-abcdefghij",
        "glpat-abcdefghij",
        "sk_live_abcdefghij",
        "rifan.example",
        "MIIsecretbody",
    ] {
        assert!(!out.contains(leaked), "{leaked} leaked: {out}");
    }
    assert!(out.contains("***@mail.example.com"), "{out}");
    assert!(out.contains("PRIVATE KEY-----***"), "{out}");
}

#[test]
fn log_ring_filters_by_level_and_text_and_redacts() {
    let mut ring = LogRing::new(3);
    ring.push("info", "app::live", "connected for 6281234567890");
    ring.push("error", "backend::sync", "store locked");
    ring.push("debug", "app::live", "frame painted");
    ring.push("warn", "backend::sync", "retrying");
    // Cap holds: the oldest entry fell out.
    assert_eq!(ring.filtered(None, "", 100).len(), 3);
    // Warn+ keeps error and warn only.
    let warn_up = ring.filtered(Some(1), "", 100);
    assert_eq!(warn_up.len(), 2);
    assert!(warn_up.iter().all(|e| level_rank(&e.level) <= 1));
    // Substring matches target case-insensitively.
    assert_eq!(ring.filtered(None, "SYNC", 100).len(), 2);
    // Redaction at push: no full phone number in the ring.
    let mut ring = LogRing::new(10);
    ring.push("info", "app", "call 6281234567890 now");
    let entries = ring.filtered(None, "", 10);
    assert!(!entries[0].message.contains("6281234567890"), "{}", entries[0].message);
}

#[test]
fn redact_handles_labelled_secret_spellings() {
    // The same secret in the spellings logs and JSON
    // actually use, not only the literal `key=` form.
    for line in [
        "token=abc123secret end",
        "token: abc123secret end",
        "token = abc123secret end",
        "{\"token\": \"abc123secret\"}",
        "{\"api_key\":\"abc123secret\"}",
        "PASSWORD: abc123secret end",
        "pair_code: ABCD2345 end",
    ] {
        let out = redact(line);
        assert!(!out.contains("abc123secret"), "{line} leaked: {out}");
        assert!(!out.contains("ABCD2345"), "{line} leaked: {out}");
        assert!(out.contains("***"), "{line} was not masked: {out}");
    }
    // A key name that is only a prefix of a longer word is
    // not a labelled secret and stays readable.
    assert_eq!(redact("tokens: 5 chats"), "tokens: 5 chats");
    assert_eq!(redact("token_count=5"), "token_count=5");
}

#[test]
fn redact_survives_characters_whose_lowercase_is_longer() {
    // The lowercase form of this character is longer in
    // bytes than the character itself. Searching a
    // lowercased copy used to shift the value offset, which
    // leaked part of the secret and could slice mid
    // character. The secret after it must still be masked
    // whole, and the text before it kept intact.
    let out = redact("user \u{130}rem token=abc123secret end");
    assert!(out.contains("\u{130}rem"), "{out}");
    assert!(!out.contains("abc123secret"), "secret leaked: {out}");
    assert!(out.contains("token=***"), "{out}");
}

#[test]
fn redact_masks_bearer_tokens_after_any_header_spacing() {
    for line in [
        "Authorization: Bearer abc123secret end",
        "Authorization: Bearer  abc123secret end",
        "Authorization: Bearer\tabc123secret end",
        "authorization: bearer abc123secret end",
    ] {
        let out = redact(line);
        assert!(!out.contains("abc123secret"), "{line:?} leaked: {out}");
    }
    // The word alone, glued to other text, is not a header
    // and must not swallow the following word.
    assert_eq!(redact("bearers of news"), "bearers of news");
}

#[test]
fn mask_phones_covers_parenthesized_numbers() {
    // The area code in parentheses is part of the number;
    // masking only the tail would still publish it.
    let out = mask_phones("call (555) 013-4472 today");
    assert!(!out.contains("555"), "area code leaked: {out}");
    assert!(!out.contains("013"), "exchange leaked: {out}");
    assert!(out.contains("***72"), "mask keeps last 2 digits: {out}");
    // A short parenthesized number is not a phone number.
    assert_eq!(mask_phones("in (2026) we shipped"), "in (2026) we shipped");
}

#[test]
fn redact_masks_assignments_after_unicode_and_inside_quotes() {
    // U+0130 lowercases to a longer byte sequence, so a
    // lowercase-then-search offset lands inside the value
    // and leaves part of the secret unmasked.
    let out = redact("\u{130}\u{130} token=SuperSecretValue end");
    assert!(!out.contains("SuperSecret"), "{out}");
    assert!(out.contains("token=***"), "{out}");
    let quoted = redact("config token=\"QuotedSecretValue\" api-key='AnotherSecret'");
    assert!(!quoted.contains("QuotedSecret"), "{quoted}");
    assert!(!quoted.contains("AnotherSecret"), "{quoted}");
    let upper = redact("ACCESS_TOKEN=UpperSecretValue");
    assert!(!upper.contains("UpperSecret"), "{upper}");
}

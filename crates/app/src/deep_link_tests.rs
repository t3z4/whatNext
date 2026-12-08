//! Tests for deep-link parsing, split out of `deep_link.rs`.

use super::*;

fn chat(raw: &str) -> Option<LinkAction> {
    parse_link(raw)
}

/// Writes `count` link files with `content` into `dir`'s
/// inbox, named oldest-first, so the budget tests share
/// one setup instead of repeating it.
fn seed_inbox(dir: &std::path::Path, count: usize, content: &[u8]) {
    let inbox = inbox_dir(dir);
    std::fs::create_dir_all(&inbox).expect("inbox dir");
    for i in 0..count {
        std::fs::write(inbox.join(format!("link-{i:02}.link")), content)
            .expect("write a link file");
    }
}

const CHAT_LINK: &str = "whatNext://chat/6281234567890@s.whatsapp.net";

#[test]
fn accepts_user_and_group_chat_links() {
    assert_eq!(
        chat("whatNext://chat/6281234567890@s.whatsapp.net"),
        Some(LinkAction::OpenChat { jid: "6281234567890@s.whatsapp.net".to_owned() })
    );
    assert_eq!(
        chat("whatNext://chat/120207123456789012@g.us"),
        Some(LinkAction::OpenChat { jid: "120207123456789012@g.us".to_owned() })
    );
    assert_eq!(
        chat("whatNext://chat/628123456-1577888888@g.us"),
        Some(LinkAction::OpenChat { jid: "628123456-1577888888@g.us".to_owned() })
    );
}

#[test]
fn accepts_scheme_case_variants() {
    assert!(parse_link("whatNext://chat/6281234567890@s.whatsapp.net").is_some());
    assert!(parse_link("whatNext://chat/6281234567890@s.whatsapp.net").is_some());
    assert!(parse_link("whatNext://CHAT/6281234567890@s.whatsapp.net").is_some());
}

#[test]
fn accepts_percent_encoded_jids_once() {
    assert_eq!(
        parse_link("whatNext://chat/6281234567890%40s.whatsapp.net"),
        Some(LinkAction::OpenChat { jid: "6281234567890@s.whatsapp.net".to_owned() })
    );
}

#[test]
fn accepts_join_codes_and_invite_links() {
    let code = "AbC123xYz9876543210qWe";
    assert_eq!(
        parse_link(&format!("whatNext://join/{code}")),
        Some(LinkAction::JoinGroup { code: code.to_owned() })
    );
    assert_eq!(
        parse_link(&format!("whatNext://join/https://chat.whatsapp.com/{code}")),
        Some(LinkAction::JoinGroup { code: code.to_owned() })
    );
    assert_eq!(
        parse_link(&format!("https://chat.whatsapp.com/{code}")),
        Some(LinkAction::JoinGroup { code: code.to_owned() })
    );
}

#[test]
fn rejects_unknown_schemes_hosts_and_shapes() {
    for raw in [
        "https://example.com/chat/6281234567890@s.whatsapp.net",
        "whatNext://channel/6281234567890@s.whatsapp.net",
        "whatNext://chat",
        "whatNext://chat/",
        "whatNext://chat/6281234567890@s.whatsapp.net/extra",
        "whatNext:chat/6281234567890@s.whatsapp.net",
        "whatNext://join/",
        "whatNext://join/short",
        "whatNext://join/has-dashes-and-dots.x",
        "",
        "whatNext://",
    ] {
        assert_eq!(parse_link(raw), None, "must reject {raw:?}");
    }
}

#[test]
fn rejects_queries_fragments_credentials_and_secrets() {
    for raw in [
        "whatNext://chat/6281234567890@s.whatsapp.net?text=hi",
        "whatNext://chat/6281234567890@s.whatsapp.net#frag",
        "whatNext://user:pass@chat/6281234567890@s.whatsapp.net",
        "whatNext://chat:443/6281234567890@s.whatsapp.net",
        "whatNext://join/AbC123xYz9876543210qWe?token=secret",
    ] {
        assert_eq!(parse_link(raw), None, "must reject {raw:?}");
    }
}

#[test]
fn rejects_bad_jids_and_control_characters() {
    for raw in [
        "whatNext://chat/alice@s.whatsapp.net",
        "whatNext://chat/6281234567890@example.com",
        "whatNext://chat/@s.whatsapp.net",
        "whatNext://chat/6281234567890@s.whatsapp.net ",
        "whatNext://chat/6281234\t567890@s.whatsapp.net",
        "whatNext://chat/%zz@s.whatsapp.net",
        "whatNext://chat/%2fetc@s.whatsapp.net",
    ] {
        assert_eq!(parse_link(raw), None, "must reject {raw:?}");
    }
}

#[test]
fn rejects_oversize_links() {
    let raw = format!("whatNext://join/{}", "A".repeat(MAX_LINK_LEN));
    assert_eq!(parse_link(&raw), None);
}

#[test]
fn capture_takes_only_scheme_prefixed_tokens_once() {
    let mut slot = None;
    capture_arg(&mut slot, "--demo");
    assert_eq!(slot, None);
    capture_arg(&mut slot, "whatNext://join/AbC123xYz9876543210qWe");
    assert_eq!(slot.as_deref(), Some("whatNext://join/AbC123xYz9876543210qWe"));
    capture_arg(&mut slot, "whatNext://chat/6281234567890@s.whatsapp.net");
    assert_eq!(
        slot.as_deref(),
        Some("whatNext://join/AbC123xYz9876543210qWe"),
        "the first link wins"
    );
}

#[test]
fn chat_links_land_locked_chats_on_the_locked_screen() {
    assert_eq!(chat_link_screen(true), Screen::Locked);
    assert_eq!(chat_link_screen(false), Screen::Chats);
}

#[test]
fn windows_open_command_quotes_path_and_url() {
    assert_eq!(
        windows_open_command(std::path::Path::new(r"C:\Apps\whatNext.exe")),
        "\"C:\\Apps\\whatNext.exe\" \"%1\""
    );
}

/// The installer removes a scheme key on uninstall only
/// while it still points at the installed copy: the portable
/// executable registers the same keys for its own path, and
/// an unconditional delete would take the portable copy's
/// registration with the installed one.
#[test]
fn installer_only_removes_scheme_keys_pointing_at_the_install() {
    let iss = include_str!("../../../packaging/windows/whatNext.iss");
    // The word survives in a comment explaining why the flag is
    // gone; only a live flag on a registry line would delete.
    assert!(
        !iss.lines()
            .any(|line| line.contains("uninsdeletekey") && !line.trim_start().starts_with(';')),
        "no unconditional scheme-key delete survives in the installer"
    );
    assert!(
        iss.contains("CurUninstallStepChanged"),
        "uninstall cleans the scheme keys from the [Code] section"
    );
    assert!(
        iss.contains("RegDeleteKeyIncluding"),
        "the cleanup deletes the whole key tree when it owns it"
    );
    for scheme in SCHEMES {
        assert!(
            iss.contains(&format!("DeleteSchemeKeyIfInstalled('{scheme}')")),
            "uninstall checks the {scheme} key before deleting it"
        );
    }
}

/// The end-to-end inbox path against a temp data dir: a
/// second process writes, the running app drains, and each
/// link is delivered exactly once. An invalid link writes
/// nothing at all.
#[test]
fn inbox_write_and_drain_delivers_each_link_once() {
    let dir =
        std::env::temp_dir().join(format!("whatNext-inbox-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(forward_link(&dir, "whatNext://chat/6281234567890@s.whatsapp.net"));
    assert!(forward_link(&dir, "whatNext://join/AbC123xYz9876543210qWe"));
    assert!(!forward_link(&dir, "whatNext://chat/not-a-jid"));
    assert!(!forward_link(&dir, "https://example.com/whatever"));
    let drained = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(drained.len(), 2, "exactly the two valid links arrive: {drained:?}");
    assert!(drained.iter().any(|l| l.contains("chat/6281234567890")));
    assert!(drained.iter().any(|l| l.contains("join/AbC123")));
    assert!(drain_inbox(&dir, &mut InboxBudget::full()).is_empty(), "delivery is at-most-once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The per-frame drain is budgeted: eight files at most, and
/// files past the budget wait for the next frame instead of
/// being read, sorted, and processed in one frame.
#[test]
fn drain_inbox_caps_files_per_frame() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-budget-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 12, CHAT_LINK.as_bytes());
    let first = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(first.len(), 8, "one frame drains at most eight files: {}", first.len());
    let second = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(second.len(), 4, "the rest wait for the next frame");
    assert!(drain_inbox(&dir, &mut InboxBudget::full()).is_empty(), "delivery is at-most-once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The byte budget binds before the count cap: files of
/// 3 KiB each stop the drain after five (15 KiB of 16 KiB),
/// and the sixth waits for the next frame.
#[test]
fn drain_inbox_caps_bytes_per_frame() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-bytes-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 6, "x".repeat(3000).as_bytes());
    let first = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(first.len(), 5, "the 16 KiB budget stops after five 3 KiB files");
    let second = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(second.len(), 1, "the rest waits for the next frame");
    assert!(drain_inbox(&dir, &mut InboxBudget::full()).is_empty(), "delivery is at-most-once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file larger than any valid link is dropped without
/// being read: it can never parse, so reading it would only
/// spend the frame's byte budget on junk.
#[test]
fn drain_inbox_drops_oversize_files_unread() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-oversize-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let inbox = inbox_dir(&dir);
    std::fs::create_dir_all(&inbox).expect("inbox dir");
    std::fs::write(inbox.join("link-00.link"), "x".repeat(MAX_LINK_LEN + 1))
        .expect("write an oversize file");
    std::fs::write(
        inbox.join("link-01.link"),
        "whatNext://chat/6281234567890@s.whatsapp.net",
    )
    .expect("write a link file");
    let drained = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(drained.len(), 1, "only the valid link is returned");
    assert!(drained[0].contains("chat/6281234567890"));
    assert!(!inbox.join("link-00.link").exists(), "the oversize file is dropped");
    assert!(drain_inbox(&dir, &mut InboxBudget::full()).is_empty(), "delivery is at-most-once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A forwarded link wakes the app: the wake fires exactly
/// when an inbox file is waiting, so a link that arrives
/// while the window is hidden requests the repaint that
/// runs the hidden-window pass, and an empty inbox
/// requests nothing.
#[test]
fn inbox_file_wakes_the_app() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-wake-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = egui::Context::default();
    // A fresh context carries egui's own initial repaint
    // requests: run empty frames until they settle before
    // the flag is read.
    for _ in 0..10 {
        if !ctx.has_requested_repaint() {
            break;
        }
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
    }
    assert!(!ctx.has_requested_repaint(), "the settled context starts quiet");
    assert!(!wake_for_inbox(&ctx, &dir), "an empty inbox requests no wake");
    assert!(!ctx.has_requested_repaint(), "no wake without a file");
    assert!(forward_link(&dir, "whatNext://chat/6281234567890@s.whatsapp.net"));
    assert!(wake_for_inbox(&ctx, &dir), "a waiting file requests the wake");
    assert!(ctx.has_requested_repaint(), "the wake reaches the context");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Attempted files spend a file slot even when they never
/// become a link: twelve oversize files are deleted eight
/// in one drain, not all twelve, and the rest wait for the
/// next frame.
#[test]
fn drain_inbox_counts_oversize_files_against_the_budget() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-oversize-budget-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 12, "x".repeat(MAX_LINK_LEN + 1).as_bytes());
    let inbox = inbox_dir(&dir);
    let mut budget = InboxBudget::full();
    let drained = drain_inbox(&dir, &mut budget);
    assert!(drained.is_empty(), "oversize files never become links");
    let left = std::fs::read_dir(&inbox).map(|entries| entries.count()).unwrap_or(0);
    assert_eq!(left, 4, "one drain deletes at most eight attempted files");
    let drained = drain_inbox(&dir, &mut InboxBudget::full());
    assert!(drained.is_empty(), "oversize files never become links");
    assert!(
        std::fs::read_dir(&inbox).map(|mut e| e.next().is_none()).unwrap_or(true),
        "a fresh frame's budget takes the rest"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file that cannot be read as text still spends its
/// attempt: eight unreadable files leave a ninth valid link
/// waiting for the next frame instead of letting the
/// unreadable files be retried past the budget.
#[test]
fn drain_inbox_counts_unreadable_files_against_the_budget() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-unreadable-budget-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 8, &[0xff, 0xfe, 0xfd]);
    let inbox = inbox_dir(&dir);
    std::fs::write(inbox.join("link-08.link"), CHAT_LINK).expect("write a link file");
    let mut budget = InboxBudget::full();
    let drained = drain_inbox(&dir, &mut budget);
    assert!(drained.is_empty(), "no link is returned while the budget is spent");
    assert!(inbox.join("link-08.link").exists(), "the valid link waits");
    assert!(
        !inbox.join("link-00.link").exists(),
        "an unreadable file is dropped, it can never parse"
    );
    let drained = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(drained.len(), 1, "the next frame's budget takes the valid link");
    assert!(drained[0].contains("chat/6281234567890"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The budget is spent once per frame, not once per poll:
/// a second drain on the same budget takes nothing, while
/// a fresh budget takes the rest.
#[test]
fn drain_inbox_shares_one_budget_across_polls() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-shared-budget-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 12, CHAT_LINK.as_bytes());
    let mut budget = InboxBudget::full();
    let first = drain_inbox(&dir, &mut budget);
    assert_eq!(first.len(), 8, "one frame drains at most eight files");
    let second = drain_inbox(&dir, &mut budget);
    assert!(second.is_empty(), "the same frame's budget is already spent");
    let third = drain_inbox(&dir, &mut InboxBudget::full());
    assert_eq!(third.len(), 4, "a fresh frame's budget takes the rest");
    assert!(drain_inbox(&dir, &mut InboxBudget::full()).is_empty(), "delivery is at-most-once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// One poll lists at most thirty-two inbox entries,
/// however large the backlog: the sort stays bounded and
/// the rest wait for later polls.
#[test]
fn inbox_listing_is_capped_per_poll() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-list-cap-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 300, CHAT_LINK.as_bytes());
    let listed = collect_inbox_entries(&inbox_dir(&dir));
    assert_eq!(listed.len(), 32, "one poll lists at most thirty-two entries");
    assert!(
        listed.windows(2).all(|pair| pair[0] <= pair[1]),
        "the listed entries are oldest first"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Logout's discard drops every inbox file unread: valid
/// links, oversize junk, and files past the poll cap alike.
#[test]
fn discard_link_inbox_drops_everything_unread() {
    let dir = std::env::temp_dir()
        .join(format!("whatNext-inbox-discard-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    seed_inbox(&dir, 40, CHAT_LINK.as_bytes());
    let inbox = inbox_dir(&dir);
    std::fs::write(inbox.join("other.txt"), "not a link").expect("write a bystander");
    discard_link_inbox(&dir);
    assert!(
        !inbox_has_files(&dir),
        "no link file survives the discard, past the poll cap or not"
    );
    assert!(inbox.join("other.txt").exists(), "a non-link file is left alone");
    let _ = std::fs::remove_dir_all(&dir);
}

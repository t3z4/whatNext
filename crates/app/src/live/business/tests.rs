use super::*;

/// A bare app for the state-machine tests: no live
/// session, so sends no-op and the store write-through is
/// skipped; the optimistic bookkeeping is what is under
/// test.
fn bare_app() -> crate::state::App {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::state::App::new(crate::state::Args::from_env(), &ctx)
}

fn a_label(id: &str, name: &str) -> backend::LiveLabel {
    backend::LiveLabel {
        id: id.into(),
        name: name.into(),
        color: 3,
        predefined_id: None,
        list_type: None,
    }
}

/// The synced sticker sets follow the sync events: a
/// favorite add and remove move the set, and a repeated
/// removal is one set member, not a growing log.
#[test]
fn sticker_sync_changes_update_the_synced_sets() {
    let mut app = bare_app();
    app.apply_sticker_favorite_changed("hash-a".to_owned(), true);
    app.apply_sticker_favorite_changed("hash-b".to_owned(), true);
    app.apply_sticker_favorite_changed("hash-a".to_owned(), false);
    assert_eq!(
        app.session.synced_sticker_favorites,
        std::collections::HashSet::from(["hash-b".to_owned()])
    );
    app.apply_recent_sticker_removed("hash-c".to_owned());
    app.apply_recent_sticker_removed("hash-c".to_owned());
    assert_eq!(app.session.synced_recent_sticker_removals.len(), 1);
    assert!(app.session.synced_recent_sticker_removals.contains_key("hash-c"));
}

/// A removal suppresses the
/// occurrences at or before its own point, not the
/// sticker forever: used again after the removal, the
/// sticker is recent again; never used again, it stays
/// hidden. The bare app holds no archive, so the
/// removal's cutoff is its arrival time.
#[test]
fn a_removed_sticker_returns_to_recents_when_used_again() {
    let mut app = bare_app();
    app.apply_recent_sticker_removed("hash-c".to_owned());
    let cutoff = app.session.synced_recent_sticker_removals["hash-c"];
    assert!(
        recent_sticker_suppressed(
            &app.session.synced_recent_sticker_removals,
            "hash-c",
            cutoff
        ),
        "the occurrence the removal covered stays hidden"
    );
    assert!(
        recent_sticker_suppressed(
            &app.session.synced_recent_sticker_removals,
            "hash-c",
            cutoff - 60
        ),
        "an earlier occurrence stays hidden"
    );
    assert!(
        !recent_sticker_suppressed(
            &app.session.synced_recent_sticker_removals,
            "hash-c",
            cutoff + 60
        ),
        "a use after the removal is recent again"
    );
    assert!(
        !recent_sticker_suppressed(
            &app.session.synced_recent_sticker_removals,
            "hash-other",
            cutoff
        ),
        "a sticker nobody removed is never suppressed"
    );
}

/// The cutoff a removal is recorded
/// with is the newest archived occurrence when the
/// archive scan holds the sticker (the removal covers
/// what the archive knows, whenever those rows
/// arrived), and the arrival time when it holds none.
#[test]
fn a_removal_cutoff_comes_from_the_archive_scan_when_it_can() {
    let reference = backend::StickerRef {
        direct_path: "/sticker".to_owned(),
        media_key: vec![1; 32],
        file_sha256: vec![2; 32],
        file_enc_sha256: vec![3; 32],
        file_length: 100,
    };
    let scan = vec![("hash-a".to_owned(), reference, 1_700_000_000)];
    assert_eq!(recent_removal_cutoff(&scan, "hash-a", 1_800_000_000), 1_700_000_000);
    assert_eq!(recent_removal_cutoff(&scan, "hash-absent", 1_800_000_000), 1_800_000_000);
}

/// A label deletion prunes its associations, and an
/// association report that was already in flight when
/// the deletion landed must not put them back: the
/// store has no foreign key to refuse it, and no
/// surface can remove an association for a label that
/// is not there. A definition returning for the same
/// id clears the way again.
#[test]
fn a_deleted_label_does_not_take_late_associations() {
    let mut app = bare_app();
    app.apply_label_edited("l1".into(), Some("One".into()), Some(3), None, None, false);
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    assert!(app.panels.business.chat_labels["123@s.whatsapp.net"].contains("l1"));
    app.apply_label_edited("l1".into(), None, None, None, None, true);
    assert!(!app.panels.business.chat_labels["123@s.whatsapp.net"].contains("l1"));
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    app.apply_message_label_changed(
        "l1".into(),
        "123@s.whatsapp.net".into(),
        "m1".into(),
        true,
    );
    assert!(
        !app.panels.business.chat_labels["123@s.whatsapp.net"].contains("l1"),
        "the late chat association stays out"
    );
    assert!(
        app.panels.business.message_labels.values().all(|s| !s.contains("l1")),
        "the late message association stays out"
    );
    app.apply_label_edited("l1".into(), Some("One again".into()), Some(3), None, None, false);
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    assert!(
        app.panels.business.chat_labels["123@s.whatsapp.net"].contains("l1"),
        "a redefined label takes associations again"
    );
}

/// The delete ack is the other deletion entry point:
/// the backend answers a successful own delete with
/// LabelDeleted alone, no sync deletion report, so the
/// tombstone has to cover this path too (it lives in
/// the shared removal), and a late association after
/// an own delete stays out.
#[test]
fn a_deleted_label_ack_does_not_take_late_associations() {
    let mut app = bare_app();
    app.apply_label_edited("l1".into(), Some("One".into()), Some(3), None, None, false);
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    app.apply_label_deleted("l1".into());
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    app.apply_message_label_changed(
        "l1".into(),
        "123@s.whatsapp.net".into(),
        "m1".into(),
        true,
    );
    assert!(
        !app.panels.business.chat_labels["123@s.whatsapp.net"].contains("l1"),
        "the late chat association stays out after the ack"
    );
    assert!(
        app.panels.business.message_labels.values().all(|s| !s.contains("l1")),
        "the late message association stays out after the ack"
    );
}

/// A label action failing after the label was
/// deleted rolls nothing back: the deletion purged
/// the pending snapshots, and the rollback refuses a
/// tombstoned id, so neither the definition nor an
/// association returns for the rest of the run.
#[test]
fn a_failed_action_does_not_resurrect_a_deleted_label() {
    let mut app = bare_app();
    app.apply_label_edited("l1".into(), Some("One".into()), Some(3), None, None, false);
    app.apply_chat_label_changed("l1".into(), "123@s.whatsapp.net".into(), true);
    // A rename and a toggle are in flight when the
    // delete ack lands.
    app.panels.business.pending_label_saves.insert("l1".into(), Some(a_label("l1", "One")));
    app.panels
        .business
        .pending_chat_labels
        .insert(("l1".into(), "123@s.whatsapp.net".into()), true);
    app.apply_label_deleted("l1".into());
    assert!(
        app.panels.business.pending_label_saves.is_empty(),
        "the save snapshot goes with it"
    );
    assert!(
        app.panels.business.pending_chat_labels.is_empty(),
        "the toggle snapshot goes with it"
    );
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l1".into(), name: "One".into(), color: 3 },
        "nope".into(),
    );
    app.apply_label_action_failed(
        backend::LabelAction::SetChat {
            label_id: "l1".into(),
            chat_jid: "123@s.whatsapp.net".into(),
            labeled: false,
        },
        "nope".into(),
    );
    assert!(
        app.panels.business.labels.iter().all(|l| l.id != "l1"),
        "the definition stays deleted"
    );
    assert!(
        app.panels.business.chat_labels.values().all(|s| !s.contains("l1")),
        "the association stays deleted"
    );
    // A snapshot that somehow outlives the deletion
    // meets the rollback's own tombstone guard.
    app.panels.business.pending_label_saves.insert("l1".into(), Some(a_label("l1", "One")));
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l1".into(), name: "One".into(), color: 3 },
        "nope".into(),
    );
    assert!(
        app.panels.business.labels.iter().all(|l| l.id != "l1"),
        "the guard refuses the restore"
    );
}

/// A deletion closes the editor for the deleted
/// label on both entry points (the sync report clears
/// it in apply_label_edited; the delete ack must too):
/// a save submitted from a stale editor would send a
/// save the backend maps to a create, recreating the
/// label. An editor open on another label is untouched.
#[test]
fn a_deletion_closes_the_editor_for_the_deleted_label() {
    let mut app = bare_app();
    app.apply_label_edited("l1".into(), Some("One".into()), Some(3), None, None, false);
    app.apply_label_edited("l2".into(), Some("Two".into()), Some(3), None, None, false);
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l1".into()), name: "One".into(), color: 3 });
    app.panels.business.label_editor_error = Some("stale".into());
    app.apply_label_deleted("l1".into());
    assert!(
        app.panels.business.label_editor.is_none(),
        "the ack closes the deleted label's editor"
    );
    assert!(
        app.panels.business.label_editor_error.is_none(),
        "and its inline error goes with it"
    );
    // The sync-report path behaves the same.
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l2".into()), name: "Two".into(), color: 3 });
    app.apply_label_edited("l2".into(), None, None, None, None, true);
    assert!(app.panels.business.label_editor.is_none(), "the sync deletion closes it too");
    // An editor open on a surviving label survives an
    // unrelated deletion.
    app.apply_label_edited("l3".into(), Some("Three".into()), Some(3), None, None, false);
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l3".into()), name: "Three".into(), color: 3 });
    app.apply_label_deleted("l1".into());
    assert!(app.panels.business.label_editor.is_some(), "another label's editor stays open");
}

/// A save failing for a label that has since been
/// deleted must not write its error into an editor
/// that is still open (for another label): the failed
/// save's label is tombstoned, so there is no editor
/// it can belong to. The failure is still spoken as a
/// notice, and a save failing for a live label still
/// lands its error in that label's editor.
#[test]
fn a_save_failure_for_a_deleted_label_leaves_the_editor_error_alone() {
    let mut app = bare_app();
    app.apply_label_edited("l1".into(), Some("One".into()), Some(3), None, None, false);
    app.apply_label_edited("l2".into(), Some("Two".into()), Some(3), None, None, false);
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l2".into()), name: "Two".into(), color: 3 });
    app.apply_label_deleted("l1".into());
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l1".into(), name: "One".into(), color: 3 },
        "nope".into(),
    );
    assert!(
        app.panels.business.label_editor_error.is_none(),
        "no error lands for a tombstoned label"
    );
    assert!(app.shell.notice.is_some(), "the failure is still spoken");
    app.panels.business.pending_label_saves.insert("l2".into(), Some(a_label("l2", "Two")));
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l2".into(), name: "Two".into(), color: 3 },
        "nope".into(),
    );
    assert_eq!(
        app.panels.business.label_editor_error.as_deref(),
        Some("nope"),
        "a live label's error lands"
    );
}

/// The load drops associations whose label is not in
/// the archive: an archive written before the
/// deletion guard can hold them, and when the
/// definitions load succeeded an undefined id is an
/// orphan. Defined labels keep theirs, in the mirror
/// and the store alike.
#[test]
fn the_load_drops_associations_for_labels_that_do_not_exist() {
    let store = store::Store::open_in_memory().unwrap();
    store.set_label(&a_label("kept", "Kept")).unwrap();
    store.set_chat_label("kept", "123@s.whatsapp.net", true).unwrap();
    store.set_chat_label("gone", "123@s.whatsapp.net", true).unwrap();
    store.set_message_label("gone", "123@s.whatsapp.net", "m1", true).unwrap();
    let mut app = bare_app();
    app.load_business_archive(&store);
    assert!(app.panels.business.chat_labels["123@s.whatsapp.net"].contains("kept"));
    assert!(!app.panels.business.chat_labels["123@s.whatsapp.net"].contains("gone"));
    assert!(app.panels.business.message_labels.values().all(|s| !s.contains("gone")));
    assert!(store.chat_labels().unwrap().iter().all(|(l, _)| l != "gone"));
    assert!(store.chat_labels().unwrap().iter().any(|(l, _)| l == "kept"));
    assert!(store.message_labels().unwrap().is_empty());
}

#[test]
fn label_save_failure_restores_the_previous_label() {
    let mut app = bare_app();
    app.panels.business.labels.push(a_label("l1", "Old name"));
    // An edit in flight: the optimistic value is in the
    // list, the previous one is the pending snapshot.
    app.panels.business.labels[0].name = "New name".into();
    app.panels
        .business
        .pending_label_saves
        .insert("l1".into(), Some(a_label("l1", "Old name")));
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l1".into(), name: "New name".into(), color: 3 },
        "nope".into(),
    );
    assert_eq!(app.panels.business.labels[0].name, "Old name");
    assert!(app.panels.business.pending_label_saves.is_empty());
    assert!(app.shell.notice.is_some());
}

#[test]
fn label_create_failure_removes_the_optimistic_label() {
    let mut app = bare_app();
    app.panels.business.labels.push(a_label("l2", "Fresh"));
    app.panels.business.pending_label_saves.insert("l2".into(), None);
    app.apply_label_action_failed(
        backend::LabelAction::Save { label_id: "l2".into(), name: "Fresh".into(), color: 3 },
        "nope".into(),
    );
    assert!(app.panels.business.labels.is_empty());
}

#[test]
fn chat_label_failure_restores_membership() {
    let mut app = bare_app();
    app.panels
        .business
        .chat_labels
        .entry("123@s.whatsapp.net".into())
        .or_default()
        .insert("l1".into());
    app.panels
        .business
        .pending_chat_labels
        .insert(("l1".into(), "123@s.whatsapp.net".into()), false);
    app.apply_label_action_failed(
        backend::LabelAction::SetChat {
            label_id: "l1".into(),
            chat_jid: "123@s.whatsapp.net".into(),
            labeled: true,
        },
        "nope".into(),
    );
    assert!(!app
        .panels
        .business
        .chat_labels
        .get("123@s.whatsapp.net")
        .is_some_and(|set| set.contains("l1")));
}

/// a first-page catalog or collections failure
/// lands on a fresh entry: the openers insert no state,
/// so a failure arm that only acts on an existing entry
/// drops the failure and the panel loads forever.
#[test]
fn a_first_page_catalog_failure_is_recorded_on_a_fresh_entry() {
    let mut app = bare_app();
    app.apply_catalog_fetch_failed("123@s.whatsapp.net".into(), "boom".into());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.failed.as_deref(), Some("boom"));
    assert!(!state.loading);
    app.apply_collections_fetch_failed("456@s.whatsapp.net".into(), "bang".into());
    let state = &app.panels.business.catalogs["456@s.whatsapp.net"];
    assert!(state.collections.is_none(), "the failed collections fetch landed no answer");
    assert!(!state.collections_loading, "the failed collections fetch is no longer in flight");
    assert!(state.fetch_plan().1, "the unlanded collections are asked for again on reopen");
}

/// C-7: a collections failure is recorded on the
/// catalog state, so the panel can tell "the fetch
/// failed" from "the merchant has no collections"
/// (a landed empty answer). A later landed answer
/// clears the recorded failure.
#[test]
fn a_collections_failure_is_recorded_and_cleared_by_a_landed_answer() {
    let mut app = bare_app();
    app.apply_collections_fetch_failed("123@s.whatsapp.net".into(), "bang".into());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.collections_failed.as_deref(), Some("bang"));
    assert!(state.collections.is_none(), "a failure is not an answer");
    assert!(!state.collections_loading);
    app.apply_collections_fetched("123@s.whatsapp.net".into(), Vec::new());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.collections_failed, None, "a landed answer clears the failure");
    assert!(
        state.collections.as_ref().is_some_and(|c| c.is_empty()),
        "a landed empty answer is an answer"
    );
}

/// two saves submitted from the still-open
/// label editor, both failing, restore the value from
/// before the first save: the second submit must not
/// overwrite the rollback snapshot with its own
/// optimistic value.
#[test]
fn a_double_label_save_failure_restores_the_original() {
    let mut app = bare_app();
    app.panels.business.labels.push(a_label("l1", "One"));
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l1".into()), name: "Two".into(), color: 3 });
    app.submit_label_editor();
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: Some("l1".into()), name: "Three".into(), color: 3 });
    app.submit_label_editor();
    let fail = backend::LabelAction::Save { label_id: "l1".into(), name: "x".into(), color: 3 };
    app.apply_label_action_failed(fail.clone(), "nope".into());
    app.apply_label_action_failed(fail, "nope".into());
    assert_eq!(app.panels.business.labels[0].name, "One");
}

/// the same double-save rule for a new label:
/// both failures remove it entirely instead of leaving
/// the second submit's optimistic copy behind as a
/// phantom.
#[test]
fn a_double_new_label_save_failure_leaves_no_phantom() {
    let mut app = bare_app();
    app.panels.business.label_editor =
        Some(crate::state::LabelForm { id: None, name: "Fresh".into(), color: 3 });
    app.submit_label_editor();
    let id = app.panels.business.labels[0].id.clone();
    app.panels.business.label_editor = Some(crate::state::LabelForm {
        id: Some(id.clone()),
        name: "Fresher".into(),
        color: 3,
    });
    app.submit_label_editor();
    let fail = backend::LabelAction::Save { label_id: id, name: "x".into(), color: 3 };
    app.apply_label_action_failed(fail.clone(), "nope".into());
    app.apply_label_action_failed(fail, "nope".into());
    assert!(app.panels.business.labels.is_empty(), "no phantom label survives");
}

/// a failed first catalog page is retried
/// when the catalog is reopened. The failure creates
/// the state entry, and the openers follow the state's
/// fetch plan, so one transient failure does not trap
/// the catalog for the session.
#[test]
fn a_failed_catalog_fetch_is_retried_when_the_catalog_is_reopened() {
    let mut app = bare_app();
    app.apply_catalog_fetch_failed("123@s.whatsapp.net".into(), "boom".into());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.failed.as_deref(), Some("boom"));
    assert_eq!(
        state.fetch_plan(),
        (true, true),
        "the failed first page is refetched, and collections that never landed are asked for"
    );
    app.apply_catalog_fetched("123@s.whatsapp.net".into(), Vec::new(), None);
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(
        state.fetch_plan(),
        (false, true),
        "a landed page ends the catalog retry; collections still never landed"
    );
    app.apply_collections_fetched("123@s.whatsapp.net".into(), Vec::new());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.fetch_plan(), (false, false), "landed collections end that retry too");
}

/// the collections leg of the plan: a
/// collections failure that never landed is retried
/// on reopen too. The catalog page is landed first,
/// so the plan's catalog leg is settled and only the
/// collections leg speaks.
#[test]
fn a_failed_collections_fetch_is_retried_when_the_catalog_is_reopened() {
    let mut app = bare_app();
    app.apply_catalog_fetched("123@s.whatsapp.net".into(), Vec::new(), None);
    app.apply_collections_fetch_failed("123@s.whatsapp.net".into(), "boom".into());
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.fetch_plan(), (false, true), "the unlanded collections refetch");
}

/// a first page whose fetch died with its session
/// is asked for again on reopen: the boundary
/// released its loading flag and recorded no
/// failure, so an entry whose first page never
/// landed reads exactly like a landed empty
/// catalog, and no opener ever refetches it. On
/// the tree without the landed mark this state's
/// plan is (false, false) after the release and
/// the catalog is stranded empty.
#[test]
fn a_first_page_that_never_landed_is_refetched_when_the_catalog_is_reopened() {
    let mut app = bare_app();
    // The collections answer lands first (it
    // creates the entry), then the first page's
    // fetch is in flight in the same entry.
    app.apply_collections_fetched("123@s.whatsapp.net".into(), Vec::new());
    app.panels
        .business
        .catalogs
        .get_mut("123@s.whatsapp.net")
        .expect("the collections answer created the entry")
        .loading = true;
    // While the fetch is in flight a reopen asks
    // for nothing (preserved behavior).
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.fetch_plan(), (false, false), "an in-flight first page is not re-asked");
    // The session ends: the boundary releases the
    // loading flag, and no answer ever lands.
    app.release_in_flight_state();
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert!(!state.loading, "control: the boundary released the loading flag");
    assert_eq!(
        state.fetch_plan(),
        (true, false),
        "the never-landed first page is asked for again; the landed collections are not"
    );
    // And a landed empty catalog is not re-asked:
    // the landed mark is what tells the two apart.
    app.apply_catalog_fetched("123@s.whatsapp.net".into(), Vec::new(), None);
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert_eq!(state.fetch_plan(), (false, false), "a landed empty catalog rests");
}

/// a first page of only hidden products
/// lands empty with a surviving cursor; the state must
/// still offer the next page, whose only route is the
/// load-more row the catalog body paints from this
/// predicate.
#[test]
fn a_first_catalog_page_of_only_hidden_products_still_offers_the_next_page() {
    let mut app = bare_app();
    app.apply_collections_fetched("123@s.whatsapp.net".into(), Vec::new());
    let hidden = backend::LiveProduct {
        id: "p1".into(),
        name: Some("Secret".into()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: true,
        image_url: None,
    };
    app.apply_catalog_fetched("123@s.whatsapp.net".into(), vec![hidden], Some("page-2".into()));
    let state = &app.panels.business.catalogs["123@s.whatsapp.net"];
    assert!(state.products.is_empty(), "hidden products are dropped");
    assert_eq!(state.after.as_deref(), Some("page-2"), "the cursor survives");
    assert!(state.offers_next_page(), "the next page stays reachable");
    assert_eq!(state.fetch_plan(), (false, false), "and a reopen refetches nothing");
}

/// the quick-reply editor follows the same
/// double-save rule.
#[test]
fn label_echo_settles_the_pending_save() {
    let mut app = bare_app();
    app.panels.business.pending_label_saves.insert("l1".into(), None);
    app.apply_label_edited("l1".into(), Some("Urgent".into()), Some(5), None, None, false);
    assert_eq!(app.panels.business.labels.len(), 1);
    assert_eq!(app.panels.business.labels[0].color, 5);
    assert!(app.panels.business.pending_label_saves.is_empty());
}

#[test]
fn money_formats_grouped_with_optional_fraction() {
    assert_eq!(format_money(205_000_000, "IDR"), "IDR 205,000");
    assert_eq!(format_money(1_990, "USD"), "USD 1.99");
    assert_eq!(format_money(1_995, "USD"), "USD 1.995");
    assert_eq!(format_money(0, ""), "0");
}

#[test]
fn quick_reply_matches_by_shortcut_prefix_and_keyword() {
    let replies = vec![
        backend::LiveQuickReply {
            id: "1".into(),
            shortcut: "hours".into(),
            message: "We open 8 to 21.".into(),
            keywords: vec!["open".into()],
            count: 4,
        },
        backend::LiveQuickReply {
            id: "2".into(),
            shortcut: "ship".into(),
            message: "Ships today.".into(),
            keywords: vec!["shipping".into(), "delivery".into()],
            count: 9,
        },
    ];
    assert_eq!(quick_reply_matches(&replies, "hours").len(), 0);
    assert_eq!(quick_reply_matches(&replies, "/h").len(), 1);
    assert_eq!(quick_reply_matches(&replies, "/deliv").len(), 1);
    assert_eq!(quick_reply_matches(&replies, "/").len(), 2);
    // Most-used first on the empty token.
    assert_eq!(quick_reply_matches(&replies, "/")[0].shortcut, "ship");
    // A space ends the token: the popup steps aside.
    assert!(quick_reply_matches(&replies, "/h there").is_empty());
}

#[test]
fn quick_reply_fragment_rules() {
    // At the start of the draft.
    assert_eq!(quick_reply_fragment("/h"), Some((0, "h")));
    assert_eq!(quick_reply_fragment("/"), Some((0, "")));
    // After whitespace, mid-draft: the fragment is the
    // token after that slash, not the whole draft.
    assert_eq!(quick_reply_fragment("see you /h"), Some((8, "h")));
    assert_eq!(quick_reply_fragment("one\n/two"), Some((4, "two")));
    // A slash inside a word is plain text.
    assert_eq!(quick_reply_fragment("and/or"), None);
    assert_eq!(quick_reply_fragment("a/b c/d"), None);
    // Whitespace after the slash ends the fragment.
    assert_eq!(quick_reply_fragment("/h there"), None);
    assert_eq!(quick_reply_fragment("ok /h "), None);
    // No slash at all.
    assert_eq!(quick_reply_fragment("hours"), None);
    assert_eq!(quick_reply_fragment(""), None);
}

#[test]
fn quick_reply_matches_mid_draft_fragments() {
    let replies = vec![
        backend::LiveQuickReply {
            id: "1".into(),
            shortcut: "hours".into(),
            message: "We open 8 to 21.".into(),
            keywords: vec!["open".into()],
            count: 4,
        },
        backend::LiveQuickReply {
            id: "2".into(),
            shortcut: "ship".into(),
            message: "Ships today.".into(),
            keywords: vec!["shipping".into(), "delivery".into()],
            count: 9,
        },
    ];
    // The fragment after whitespace filters exactly like
    // the same fragment at the start of the draft.
    assert_eq!(quick_reply_matches(&replies, "hi /h").len(), 1);
    assert_eq!(quick_reply_matches(&replies, "hi /deliv")[0].shortcut, "ship");
    assert_eq!(quick_reply_matches(&replies, "hi /").len(), 2);
    // Keyword matching applies to the fragment, and a
    // fragment that matches nothing yields no chooser.
    assert_eq!(quick_reply_matches(&replies, "hi /open")[0].shortcut, "hours");
    assert!(quick_reply_matches(&replies, "hi /zzz").is_empty());
    assert!(quick_reply_matches(&replies, "and/or").is_empty());
}

#[test]
fn palette_wraps_out_of_range_indices() {
    assert_eq!(label_color(0), label_color(20));
    assert_eq!(label_color(-1), label_color(19));
    assert_ne!(label_color(1), label_color(2));
}

/// One fetched own business profile for the editor
/// tests: every editable field carries a value.
fn an_own_profile() -> backend::LiveBusinessProfile {
    backend::LiveBusinessProfile {
        description: "The account's own shop.".to_owned(),
        email: Some("shop@example.com".to_owned()),
        websites: vec!["https://shop.example".to_owned()],
        categories: vec![
            backend::LiveBusinessCategory { id: "cat-cafe".into(), name: "Cafe".into() },
            backend::LiveBusinessCategory { id: "cat-bakery".into(), name: "Bakery".into() },
        ],
        address: Some("Jl. Kopi No. 8".to_owned()),
        hours_timezone: Some("Asia/Makassar".to_owned()),
        hours: vec![backend::LiveBusinessDayHours {
            day: "mon".to_owned(),
            mode: "specific_hours".to_owned(),
            open_minutes: Some(480),
            close_minutes: Some(1020),
        }],
    }
}

/// Paints the own business section once and returns the
/// texts it painted, for the rendering tests.
fn own_business_texts(app: &mut crate::state::App) -> Vec<String> {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = core::theme::Tokens::dark();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(440.0, 900.0));
    let mut out = ctx.run_pass(
        egui::RawInput { screen_rect: Some(screen), ..Default::default() },
        |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("own_business_test_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            crate::profile::own_business::draw_own_business_section(
                &mut root,
                t,
                &mut app.panels.business,
                "Shop Owner",
                Some("+62 858-2242-1144"),
            );
        },
    );
    out.textures_delta.clear();
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

/// The editor opens with the fetched profile's values:
/// opening it after the fetch landed seeds every draft
/// field from that profile, hours included, and the
/// business name from the account name.
#[test]
fn own_business_editor_opens_with_fetched_values() {
    let mut app = bare_app();
    // The account name the editor seeds from: set the
    // personal form's buffer directly (an OwnProfile
    // apply here would persist to the real settings,
    // the harness has no throwaway home).
    app.panels.my_profile.name = "Shop Owner".to_owned();
    app.apply_own_business_fetched(Some(an_own_profile()));
    app.begin_own_business_field();
    let form = app.panels.business.own_editor.as_ref().expect("the editor is open");
    assert_eq!(form.name, "Shop Owner", "the name seeds from the account name");
    assert_eq!(form.description, "The account's own shop.");
    assert_eq!(form.email, "shop@example.com");
    assert_eq!(form.address, "Jl. Kopi No. 8");
    assert_eq!(form.websites, vec!["https://shop.example".to_owned()]);
    assert_eq!(form.timezone, "Asia/Makassar");
    assert_eq!(form.categories.len(), 2);
    assert!(form.categories.iter().all(|c| c.keep), "every category starts kept");
    assert_eq!(form.days.len(), 1);
    assert_eq!(form.days[0].open, "08:00");
    assert_eq!(form.days[0].close, "17:00");
}

/// The save delta carries only the fields the draft
/// changed: an edited description, a cleared email, a
/// removed category and a moved closing time land;
/// the untouched address and websites stay out.
#[test]
fn own_business_form_builds_a_delta_with_only_changed_fields() {
    let profile = an_own_profile();
    let mut form = crate::state::OwnBusinessForm::seed(&profile, "Shop Owner");
    assert_eq!(form.build_update(&profile), Ok(None), "a fresh draft changes nothing");
    form.description = "A new description.".to_owned();
    form.email = String::new();
    form.categories[1].keep = false;
    form.days[0].close = "18:30".to_owned();
    let update = form.build_update(&profile).expect("valid hours").expect("a delta");
    assert_eq!(update.description, Some(Some("A new description.".to_owned())));
    assert_eq!(update.email, Some(None), "clearing the email is Some(None)");
    assert_eq!(update.address, None, "the untouched address stays out");
    assert_eq!(update.websites, None, "the untouched websites stay out");
    assert_eq!(update.categories, Some(vec!["cat-cafe".to_owned()]));
    let hours = update.hours.expect("the hours changed");
    assert_eq!(hours.days[0].close_minutes, Some(18 * 60 + 30));
    // A specific-hours day with a non HH:MM time is
    // refused before anything is sent.
    form.days[0].close = "soon".to_owned();
    assert_eq!(form.build_update(&profile), Err(crate::state::OwnBusinessInvalid::Hours));
}

/// A per-field commit sends only that field: editing
/// the description and committing it leaves the email,
/// the websites, the categories and the hours out of
/// the delta, and an unchanged field sends nothing.
#[test]
fn own_business_field_update_carries_only_that_field() {
    let profile = an_own_profile();
    let mut form = crate::state::OwnBusinessForm::seed(&profile, "Shop Owner");
    form.description = "A new description.".to_owned();
    form.email = "other@example.com".to_owned();
    let update = form
        .build_field_update(crate::state::OwnBusinessField::Description, &profile)
        .expect("valid hours")
        .expect("a delta");
    assert_eq!(update.description, Some(Some("A new description.".to_owned())));
    assert_eq!(update.email, None, "the edited-but-uncommitted email stays out");
    assert_eq!(update.websites, None);
    assert_eq!(update.categories, None);
    assert_eq!(update.hours, None);
    let unchanged = form
        .build_field_update(crate::state::OwnBusinessField::Address, &profile)
        .expect("valid hours");
    assert_eq!(unchanged, None, "an unchanged field sends nothing");
}

/// A category added from the directory joins the
/// delta: the picked id lands in the kept set beside
/// the profile's own categories.
#[test]
fn own_business_added_category_joins_the_delta() {
    let profile = an_own_profile();
    let mut form = crate::state::OwnBusinessForm::seed(&profile, "Shop Owner");
    form.categories.push(crate::state::OwnBusinessCategoryForm {
        id: "cat-roastery".to_owned(),
        name: "Coffee roastery".to_owned(),
        keep: true,
    });
    let update = form
        .build_field_update(crate::state::OwnBusinessField::Categories, &profile)
        .expect("valid hours")
        .expect("a delta");
    assert_eq!(
        update.categories,
        Some(vec!["cat-cafe".to_owned(), "cat-bakery".to_owned(), "cat-roastery".to_owned()]),
        "the added id joins the kept set in profile order"
    );
    assert_eq!(update.description, None, "no other field rides along");
}

/// A specific-hours day with a non HH:MM time is
/// refused before anything is sent.
#[test]
fn own_business_field_update_refuses_invalid_hours() {
    let profile = an_own_profile();
    let mut form = crate::state::OwnBusinessForm::seed(&profile, "Shop Owner");
    form.days[0].close = "soon".to_owned();
    assert_eq!(
        form.build_field_update(crate::state::OwnBusinessField::Hours, &profile),
        Err(crate::state::OwnBusinessInvalid::Hours)
    );
}

/// The section paints the native field order: the name
/// first, then description, address, hours and
/// categories, then the links and contact sections
/// last.
#[test]
fn own_business_section_paints_the_native_field_order() {
    let mut app = bare_app();
    app.apply_own_business_fetched(Some(an_own_profile()));
    let texts = own_business_texts(&mut app);
    let at = |needle: &str| {
        texts
            .iter()
            .position(|text| text.contains(needle))
            .unwrap_or_else(|| panic!("{needle:?} paints in the section: {texts:?}"))
    };
    let name = at("Business name");
    let description = at("The account's own shop.");
    let address = at("Jl. Kopi No. 8");
    let hours = at("Opening hours");
    let categories = at("Categories");
    let links = at("Links");
    let websites = at("https://shop.example");
    let contact = at("Contact information");
    let email = at("shop@example.com");
    assert!(
        name < description
            && description < address
            && address < hours
            && hours < categories
            && categories < links
            && links < websites
            && websites < contact
            && contact < email,
        "native order (name first, links and contact last): {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("Shop Owner")),
        "the account name paints as the name value: {texts:?}"
    );
    // No invented surfaces: the timezone never paints,
    // the add-another line has no plus prefix, and the
    // phone readout follows the email.
    assert!(!texts.iter().any(|t| t.contains("Asia/Makassar") || t.contains("+ Add")));
    assert!(
        texts.iter().any(|t| t == "Add another website") && email < at("+62 858-2242-1144")
    );
}

/// A save failure lands in the editor and keeps it
/// open with the draft, and the section paints the
/// failure for the user.
#[test]
fn own_business_save_failure_renders_in_the_editor() {
    let mut app = bare_app();
    app.apply_own_business_fetched(Some(an_own_profile()));
    app.begin_own_business_field();
    app.panels.business.own_saving = true;
    app.apply_own_business_save_failed("boom".to_owned());
    assert!(!app.panels.business.own_saving, "the saving flag clears");
    assert_eq!(app.panels.business.own_save_failed.as_deref(), Some("boom"));
    assert!(app.panels.business.own_editor.is_some(), "the editor stays open for a retry");
    let texts = own_business_texts(&mut app);
    assert!(
        texts.iter().any(|text| text.contains("boom")),
        "the failure paints in the editor: {texts:?}"
    );
}

/// A non-business account gets the honest note, not a
/// dead form: the section paints the not-a-business
/// line and no editor opens.
#[test]
fn own_business_non_business_state_renders() {
    let mut app = bare_app();
    app.apply_own_business_fetched(None);
    let texts = own_business_texts(&mut app);
    assert!(
        texts.iter().any(|text| text.contains("This account has no business profile.")),
        "the not-a-business note paints: {texts:?}"
    );
    assert!(app.panels.business.own_editor.is_none(), "no editor opens");
}

/// A failed own profile fetch paints the failure line
/// and its message instead of a form or a spinner.
#[test]
fn own_business_fetch_failure_renders() {
    let mut app = bare_app();
    app.apply_own_business_fetch_failed("connection lost".to_owned());
    let texts = own_business_texts(&mut app);
    assert!(
        texts.iter().any(|text| text.contains("could not be loaded")),
        "the fetch failure paints: {texts:?}"
    );
    assert!(
        texts.iter().any(|text| text.contains("connection lost")),
        "the failure message paints: {texts:?}"
    );
}

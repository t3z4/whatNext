//! Business fixture tests: the category directory and the own
//! business profile, split out of `tests.rs` under the module
//! fences (see MODULES.md). The shared `start` and
//! `collect_until` helpers live in `tests` and are `pub(super)`
//! for this module.

use super::tests::{collect_until, start};
use super::*;

/// The lock serializing the tests that flip the process-wide
/// business fixture gate. business_fixture_enabled reads the
/// WHATNEXT_FAKE_BUSINESS environment variable on every
/// call, so two such tests running in parallel can clear the
/// gate under the other test backend thread: a remove_var that
/// lands while the other test is saving its profile skips the
/// directory lookup and stores the category id as its name.
/// Hold the guard for the whole test body. A poisoned lock is
/// recovered because each test sets the variable itself first.
static BUSINESS_FIXTURE_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The category directory command answers through the
/// fake like the real backend: with the business fixture
/// on, the scripted directory lands (a query narrows it
/// by name), and an injected failure answers the failed
/// event instead. The fixture gate is process-wide, so
/// this test holds the shared gate lock and sets it for its
/// own run only.
#[test]
fn business_categories_come_from_the_fixture_and_fail_on_injection() {
    business_categories_scenario();
}

/// The category directory scenario, shared with the
/// concurrent-gate regression test below. Holds the shared
/// fixture-gate lock for its whole run: the gate is
/// process-wide, so this scenario sets it, runs, and clears
/// it before returning.
fn business_categories_scenario() {
    let _gate = BUSINESS_FIXTURE_GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    std::env::set_var("WHATNEXT_FAKE_BUSINESS", "1");
    let ch = start(FakeBackend::auto());
    ch.commands.send(BackendCommand::FetchBusinessCategories { query: None }).unwrap();
    let events =
        collect_until(&ch, &|e| matches!(e, BackendEvent::BusinessCategoriesFetched { .. }));
    let categories = events
        .iter()
        .find_map(|e| match e {
            BackendEvent::BusinessCategoriesFetched { categories } => Some(categories.clone()),
            _ => None,
        })
        .expect("the directory is reported");
    assert!(categories.iter().any(|c| c.id == "cat-cafe" && c.name == "Cafe"));
    assert!(categories.len() > 1, "the directory is a list, not one entry");
    ch.commands
        .send(BackendCommand::FetchBusinessCategories { query: Some("coffee".to_owned()) })
        .unwrap();
    let events =
        collect_until(&ch, &|e| matches!(e, BackendEvent::BusinessCategoriesFetched { .. }));
    let narrowed = events
        .iter()
        .find_map(|e| match e {
            BackendEvent::BusinessCategoriesFetched { categories } => Some(categories.clone()),
            _ => None,
        })
        .expect("the narrowed directory is reported");
    assert_eq!(narrowed.len(), 1);
    assert_eq!(narrowed[0].id, "cat-roastery");
    ch.commands.send(BackendCommand::Shutdown).unwrap();
    std::env::remove_var("WHATNEXT_FAKE_BUSINESS");

    let fake = FakeBackend { fail_next: vec!["FetchBusinessCategories"], ..FakeBackend::auto() };
    let ch = start(fake);
    ch.commands.send(BackendCommand::FetchBusinessCategories { query: None }).unwrap();
    let events =
        collect_until(&ch, &|e| matches!(e, BackendEvent::BusinessCategoriesFetchFailed { .. }));
    assert!(
        events.iter().any(|e| matches!(e, BackendEvent::BusinessCategoriesFetchFailed { .. })),
        "the injected failure is reported"
    );
    ch.commands.send(BackendCommand::Shutdown).unwrap();
}

/// A category picked from the directory keeps its display
/// name on the own profile: the stored profile starts with
/// only cat-cafe, so selecting cat-bakery from the directory
/// used to store the id itself as the name until the next
/// fetch. The fixture gate is process-wide, so this test
/// holds the shared gate lock and sets it for its own run
/// only.
#[test]
fn own_business_profile_resolves_new_category_names_from_the_directory() {
    own_business_profile_scenario();
}

/// The own-profile scenario, shared with the
/// concurrent-gate regression test below. Holds the shared
/// fixture-gate lock for its whole run, like the category
/// scenario above.
fn own_business_profile_scenario() {
    let _gate = BUSINESS_FIXTURE_GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    std::env::set_var("WHATNEXT_FAKE_BUSINESS", "1");
    let ch = start(FakeBackend::auto());
    ch.commands
        .send(BackendCommand::UpdateOwnBusinessProfile {
            update: crate::LiveBusinessProfileUpdate {
                categories: Some(vec!["cat-cafe".to_owned(), "cat-bakery".to_owned()]),
                ..Default::default()
            },
        })
        .unwrap();
    let saved = collect_until(&ch, &|e| matches!(e, BackendEvent::OwnBusinessProfileSaved));
    assert!(
        saved.iter().any(|e| matches!(e, BackendEvent::OwnBusinessProfileSaved)),
        "the update is saved"
    );
    ch.commands.send(BackendCommand::FetchOwnBusinessProfile).unwrap();
    let events =
        collect_until(&ch, &|e| matches!(e, BackendEvent::OwnBusinessProfileFetched { .. }));
    let profile = events
        .iter()
        .find_map(|e| match e {
            BackendEvent::OwnBusinessProfileFetched { profile } => profile.clone(),
            _ => None,
        })
        .expect("the own profile is reported");
    assert_eq!(
        profile.categories,
        vec![
            crate::LiveBusinessCategory { id: "cat-cafe".to_owned(), name: "Cafe".to_owned() },
            crate::LiveBusinessCategory { id: "cat-bakery".to_owned(), name: "Bakery".to_owned() },
        ],
        "a newly picked directory id resolves to its name, not the id"
    );
    ch.commands.send(BackendCommand::Shutdown).unwrap();
    std::env::remove_var("WHATNEXT_FAKE_BUSINESS");
}

/// The two gate scenarios run under one lock, so they must
/// stay green when they overlap: run both on two threads at
/// once, several rounds, and let a round fail if either
/// scenario trips an assertion. Without the shared lock the
/// remove_var of one clears the gate under the other test
/// backend thread and a round fails about half the time.
#[test]
fn business_fixture_gate_survives_concurrent_profile_and_category_runs() {
    for _ in 0..5 {
        let categories = std::thread::spawn(business_categories_scenario);
        let profile = std::thread::spawn(own_business_profile_scenario);
        categories.join().expect("the category scenario runs to its assertions");
        profile.join().expect("the profile scenario runs to its assertions");
    }
}

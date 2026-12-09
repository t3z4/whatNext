use super::*;

fn pool_of(values: &[&str]) -> KeyPool {
    KeyPool::new(values.iter().map(ToString::to_string).collect())
}

#[test]
fn acquire_rotates_round_robin() {
    let mut pool = pool_of(&["k1", "k2", "k3"]);
    assert_eq!(pool.acquire(0), Some("k1"));
    assert_eq!(pool.acquire(0), Some("k2"));
    assert_eq!(pool.acquire(0), Some("k3"));
    assert_eq!(pool.acquire(0), Some("k1"));
}

#[test]
fn rate_limited_key_cools_down_and_is_skipped() {
    let mut pool = pool_of(&["k1", "k2"]);
    pool.report_http_status("k1", 429, 1_000);
    assert_eq!(pool.acquire(1_000), Some("k2"));
    assert_eq!(pool.acquire(1_000), Some("k2"), "k1 still cooling");
    // After the cooldown the key rejoins the rotation.
    assert_eq!(pool.acquire(1_000 + RATE_LIMIT_COOLDOWN_SECS), Some("k1"));
}

#[test]
fn unauthorized_key_is_marked_bad_and_never_served() {
    let mut pool = pool_of(&["k1", "k2"]);
    pool.report_http_status("k1", 401, 0);
    assert!(pool.is_bad("k1"));
    for _ in 0..4 {
        assert_eq!(pool.acquire(9_999), Some("k2"));
    }
    pool.report_http_status("k2", 403, 0);
    assert_eq!(pool.acquire(9_999), None, "all keys bad → None");
}

#[test]
fn success_clears_a_cooldown() {
    let mut pool = pool_of(&["k1"]);
    pool.report_http_status("k1", 429, 0);
    assert_eq!(pool.acquire(1), None);
    pool.report_http_status("k1", 200, 1);
    assert_eq!(pool.acquire(1), Some("k1"));
}

#[test]
fn empty_pool_acquires_nothing() {
    let mut pool = KeyPool::default();
    assert_eq!(pool.acquire(0), None);
    assert_eq!(pool.usable_count(0), 0);
}

#[test]
fn mask_never_reveals_the_middle() {
    assert_eq!(mask("sk-1234567890"), "sk-••••90");
    assert_eq!(mask("short"), "••••••");
    assert!(!mask("sk-1234567890").contains("12345"));
}

#[test]
fn env_var_name_is_stable() {
    assert_eq!(env_var_name("example_api_key"), "WHATNEXT_CRED_EXAMPLE_API_KEY");
    assert_eq!(env_var_name("weather_api_key"), "WHATNEXT_CRED_WEATHER_API_KEY");
}

#[test]
fn credential_kind_spelling_round_trips() {
    assert_eq!(CredentialKind::parse("api_key"), Some(CredentialKind::ApiKey));
    let kind = CredentialKind::ApiKey;
    assert_eq!(CredentialKind::parse(kind.as_str()), Some(kind));
    assert_eq!(CredentialKind::ApiKey.label(), "API key");
    assert_eq!(CredentialKind::parse("API_KEY"), None);
    assert_eq!(CredentialKind::parse(""), None);
}

#[test]
fn dotenv_local_parses_assignments_and_skips_the_rest() {
    let dir = std::env::temp_dir().join(format!("whatNext-dotenv-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join(".env.local");
    let text = "# note\n\nPLAIN=one\nQUOTED=\"two words\"\nEQ=a=b=c\n \
                SPACED = three \nNO_EQUALS\nPLAIN=last\n";
    std::fs::write(&path, text).expect("write");
    let map = load_dotenv_local(&path);
    assert_eq!(map.get("PLAIN").map(String::as_str), Some("last"), "later wins");
    assert_eq!(map.get("QUOTED").map(String::as_str), Some("two words"));
    assert_eq!(map.get("EQ").map(String::as_str), Some("a=b=c"));
    assert_eq!(map.get("SPACED").map(String::as_str), Some("three"));
    assert_eq!(map.len(), 4);
    assert!(load_dotenv_local(&dir.join("missing")).is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn file_backend_round_trips_and_stays_private() {
    let dir = std::env::temp_dir().join(format!("whatNext-cred-{}", std::process::id()));
    let path = dir.join("secrets.json");
    let backend = FileBackend::new(path.clone());
    let mut store = CredentialStore::open(Box::new(backend)).expect("open");
    store.declare(
        "community.example",
        &[CredentialSlot {
            id: "example_api_key".into(),
            label: "Example key".into(),
            kind: CredentialKind::ApiKey,
        }],
    );
    store.add_key("example_api_key", "secret-one".into()).expect("add");
    store.add_key("example_api_key", "secret-two".into()).expect("add");
    assert_eq!(store.pool_for("example_api_key").len(), 2);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "secrets file must be 0600");
    }
    // Reload from disk: values survive.
    let backend = FileBackend::new(path.clone());
    let reopened = CredentialStore::open(Box::new(backend)).expect("reopen");
    assert_eq!(reopened.keys_for("example_api_key").len(), 2);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn add_and_remove_never_persist_env_overrides() {
    // With an override active, add/remove must start from
    // the stored pool, never the env-provided list: writing
    // that list back would bake the throwaway env key into
    // the stored file. The `.env.local`
    // override map stands in for the real
    // `WHATNEXT_CRED_EXAMPLE_API_KEY` variable here (same seam
    // `keys_for` reads).
    let dir = std::env::temp_dir().join(format!("whatNext-cred-env-test-{}", std::process::id()));
    let path = dir.join("secrets.json");
    let backend = FileBackend::new(path.clone());
    let mut store = CredentialStore::open(Box::new(backend)).expect("open");
    store.declare(
        "community.example",
        &[CredentialSlot {
            id: "example_api_key".into(),
            label: "Example key".into(),
            kind: CredentialKind::ApiKey,
        }],
    );
    let override_map =
        BTreeMap::from([("WHATNEXT_CRED_EXAMPLE_API_KEY".to_string(), "env-only-key".to_string())]);
    store.set_overrides(override_map.clone());
    assert_eq!(store.keys_for("example_api_key"), vec!["env-only-key".to_string()]);

    store.add_key("example_api_key", "stored-key".into()).expect("add");
    let text = std::fs::read_to_string(&path).expect("read secrets");
    assert!(text.contains("stored-key"), "{text}");
    assert!(!text.contains("env-only-key"), "env override must not persist: {text}");
    // Reads still serve the override while it is set, and the
    // stored pool once it is gone.
    assert_eq!(store.keys_for("example_api_key"), vec!["env-only-key".to_string()]);
    store.set_overrides(BTreeMap::new());
    assert_eq!(store.keys_for("example_api_key"), vec!["stored-key".to_string()]);

    // Removal under an override edits the stored pool only.
    store.set_overrides(override_map);
    store.remove_key("example_api_key", "stored-key").expect("remove");
    let text = std::fs::read_to_string(&path).expect("read secrets");
    assert!(!text.contains("stored-key"), "{text}");
    assert!(!text.contains("env-only-key"), "env override must not persist: {text}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn debug_impls_redact_secret_values() {
    // Formatting a pool or the memory backend must show
    // names/counts only, never a key value.
    let pool = pool_of(&["sk-super-secret-value", "another-secret-value"]);
    let pool_dbg = format!("{pool:?}");
    assert!(!pool_dbg.contains("super-secret"), "{pool_dbg}");
    assert!(!pool_dbg.contains("another-secret"), "{pool_dbg}");
    assert!(pool_dbg.contains('2'), "debug shows the key count: {pool_dbg}");

    let backend = MemoryBackend::default();
    backend
        .save_all(&BTreeMap::from([(
            "example_api_key".to_string(),
            vec!["sk-hidden-value".to_string()],
        )]))
        .expect("save");
    let backend_dbg = format!("{backend:?}");
    assert!(!backend_dbg.contains("sk-hidden-value"), "{backend_dbg}");
    assert!(backend_dbg.contains("example_api_key"), "debug shows slot names: {backend_dbg}");
}

#[test]
fn file_backend_rewrite_is_atomic_and_leaves_no_temp() {
    // A second save replaces the file (rename, not
    // truncate-in-place) and leaves no temp file behind.
    let dir = std::env::temp_dir().join(format!("whatNext-cred-atomic-{}", std::process::id()));
    let path = dir.join("secrets.json");
    let backend = FileBackend::new(path.clone());
    backend
        .save_all(&BTreeMap::from([("s".to_string(), vec!["one".to_string()])]))
        .expect("first save");
    backend
        .save_all(&BTreeMap::from([("s".to_string(), vec!["two".to_string()])]))
        .expect("second save");
    let loaded = backend.load_all().expect("load");
    assert_eq!(loaded["s"], vec!["two".to_string()]);
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "temp files left behind: {leftovers:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).expect("meta").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "replaced secrets file must stay 0600");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn store_removes_keys() {
    let mut store = CredentialStore::open(Box::new(MemoryBackend::default())).expect("open");
    store.add_key("s", "a".into()).expect("add");
    store.add_key("s", "b".into()).expect("add");
    store.remove_key("s", "a").expect("remove");
    assert_eq!(store.keys_for("s"), vec!["b".to_string()]);
}

#[test]
fn open_fails_when_the_backend_cannot_be_read() {
    // An unreadable backend (e.g. a locked keyring) must fail
    // the open, never read as an empty store: a store opened
    // empty would persist its next save over the real contents.
    struct UnreadableBackend;

    impl CredentialBackend for UnreadableBackend {
        fn load_all(&self) -> Result<BTreeMap<String, Vec<String>>, CredentialError> {
            Err(CredentialError::Io("keyring is locked".into()))
        }

        fn save_all(&self, _slots: &BTreeMap<String, Vec<String>>) -> Result<(), CredentialError> {
            Ok(())
        }

        fn name(&self) -> &'static str {
            "Unreadable (test)"
        }
    }

    assert!(CredentialStore::open(Box::new(UnreadableBackend)).is_err());
}

/// In-memory [`SlotStore`] whose reads can be switched to fail,
/// standing in for a keyring that locks between runs.
#[cfg(feature = "keyring-store")]
#[derive(Default)]
struct FakeSlotStore {
    entries: std::sync::Mutex<BTreeMap<String, Vec<String>>>,
    fail_reads: std::sync::atomic::AtomicBool,
}

#[cfg(feature = "keyring-store")]
impl FakeSlotStore {
    fn seed(&self, slot: &str, keys: &[&str]) {
        self.entries
            .lock()
            .expect("fake slot store mutex")
            .insert(slot.to_string(), keys.iter().map(ToString::to_string).collect());
    }

    fn stored(&self, slot: &str) -> Option<Vec<String>> {
        self.entries.lock().expect("fake slot store mutex").get(slot).cloned()
    }

    fn set_fail_reads(&self, fail: bool) {
        self.fail_reads.store(fail, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(feature = "keyring-store")]
impl SlotStore for FakeSlotStore {
    fn read_slot(&self, slot: &str) -> Result<Option<Vec<String>>, CredentialError> {
        if self.fail_reads.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(CredentialError::Io("keyring is locked".into()));
        }
        Ok(self.stored(slot))
    }

    fn write_slot(&self, slot: &str, keys: &[String]) -> Result<(), CredentialError> {
        self.entries.lock().expect("fake slot store mutex").insert(slot.to_string(), keys.to_vec());
        Ok(())
    }

    fn delete_slot(&self, slot: &str) -> Result<(), CredentialError> {
        self.entries.lock().expect("fake slot store mutex").remove(slot);
        Ok(())
    }
}

#[cfg(feature = "keyring-store")]
#[test]
fn keyring_read_error_is_not_an_empty_store() {
    let current = FakeSlotStore::default();
    current.seed("__slots__", &["example_api_key"]);
    current.seed("example_api_key", &["secret-one"]);
    current.set_fail_reads(true);
    assert!(
        load_all_slots(&current).is_err(),
        "a keyring that cannot be read must error, not load as empty"
    );
}

#[cfg(feature = "keyring-store")]
#[test]
fn keyring_save_refuses_when_the_index_cannot_be_read() {
    let current = FakeSlotStore::default();
    current.seed("__slots__", &["example_api_key"]);
    current.seed("example_api_key", &["secret-one"]);
    current.set_fail_reads(true);
    let attempt =
        save_all_slots(&current, &BTreeMap::from([("other".to_string(), vec!["x".to_string()])]));
    assert!(attempt.is_err(), "a save over an unreadable index must refuse");
    // Nothing was written: the stored index and slot survive
    // byte-identical, and the attempted slot never landed.
    assert_eq!(current.stored("__slots__"), Some(vec!["example_api_key".to_string()]));
    assert_eq!(current.stored("example_api_key"), Some(vec!["secret-one".to_string()]));
    assert_eq!(current.stored("other"), None);
}

#[cfg(feature = "keyring-store")]
#[test]
fn keyring_slots_round_trip_add_and_remove() {
    let current = FakeSlotStore::default();
    // First run: affirmatively empty, which is not an error.
    assert!(load_all_slots(&current).expect("load").is_empty());
    save_all_slots(
        &current,
        &BTreeMap::from([("s".to_string(), vec!["a".to_string(), "b".to_string()])]),
    )
    .expect("save");
    assert_eq!(
        load_all_slots(&current).expect("load")["s"],
        vec!["a".to_string(), "b".to_string()]
    );
    save_all_slots(&current, &BTreeMap::from([("s".to_string(), vec!["b".to_string()])]))
        .expect("save");
    assert_eq!(load_all_slots(&current).expect("load")["s"], vec!["b".to_string()]);
    // Removing the last key deletes the entry and
    // empties the index.
    save_all_slots(&current, &BTreeMap::new()).expect("save");
    assert!(load_all_slots(&current).expect("load").is_empty());
    assert_eq!(current.stored("s"), None);
    assert_eq!(current.stored("__slots__"), Some(Vec::new()));
}

#[test]
fn pool_status_edges() {
    let mut pool = pool_of(&["k1", "k2"]);
    // Unknown keys and unhandled statuses change nothing.
    pool.report_http_status("nope", 401, 0);
    pool.report_http_status("k1", 500, 0);
    pool.report_http_status("k1", 404, 0);
    assert_eq!(pool.usable_count(0), 2);
    assert!(!pool.is_bad("nope"));
    // A cooldown at the end of time saturates instead of
    // overflowing into the past, where the key would
    // immediately look usable again.
    pool.report_http_status("k1", 429, u64::MAX);
    assert_eq!(pool.acquire(u64::MAX - 1), Some("k2"), "k1 is still cooling");
    assert_eq!(pool.usable_count(u64::MAX), 2, "the saturated cooldown ends at u64::MAX");
    // A success report revives even a bad key: the pool
    // trusts the latest outcome it is told about.
    pool.report_http_status("k2", 403, 0);
    assert!(pool.is_bad("k2"));
    pool.report_http_status("k2", 204, 0);
    assert!(!pool.is_bad("k2"));
}

#[test]
fn mask_counts_characters_not_bytes() {
    // Multi-byte secrets mask by character: the head and
    // tail are whole characters, never split bytes.
    assert_eq!(
        mask("\u{00e9}\u{00e9}\u{00e9}secret\u{00e9}\u{00e9}"),
        "\u{00e9}\u{00e9}\u{00e9}\u{2022}\u{2022}\u{2022}\u{2022}\u{00e9}\u{00e9}"
    );
    assert_eq!(mask(""), "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}");
    assert_eq!(mask("123456"), "\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}");
    assert_eq!(mask("1234567"), "123\u{2022}\u{2022}\u{2022}\u{2022}67");
}

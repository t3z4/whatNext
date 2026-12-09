//! Tests for the self-update logic (split from update.rs so
//! the module stays under the file-size fence).
use super::*;

/// A trimmed but shape-faithful capture of the GitHub
/// `releases/latest` payload, including the Linux packages and
/// the checksum file as distractors for asset selection.
const RELEASE_FIXTURE: &str = r###"{
    "tag_name": "v0.2.0",
    "name": "whatNext v0.2.0",
    "body": "## feat:\n- One-click updates from inside the app.\n",
    "assets": [
        { "name": "whatNext-linux-x86_64", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-linux-x86_64", "size": 45952768 },
        { "name": "whatNext-linux-arm64", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-linux-arm64", "size": 44201088 },
        { "name": "whatNext-Setup.exe", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-Setup.exe", "size": 39752704 },
        { "name": "whatNext-macos-arm64", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-macos-arm64", "size": 36900272 },
        { "name": "whatnext_0.2.0_amd64.deb", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatnext_0.2.0_amd64.deb", "size": 21000000 },
        { "name": "whatNext-linux-x86_64.rpm", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-linux-x86_64.rpm", "size": 21000001 },
        { "name": "whatNext-linux-x86_64.AppImage", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/whatNext-linux-x86_64.AppImage", "size": 51000000 },
        { "name": "SHA256SUMS", "browser_download_url": "https://github.com/t3z4/whatNext/releases/download/v0.2.0/SHA256SUMS", "size": 700 }
    ]
}"###;

#[test]
fn version_parse_and_compare() {
    let v021 = Version::parse("0.1.0").unwrap();
    let v022 = Version::parse("v0.2.0").unwrap();
    assert!(v022.is_newer_than(&v021));
    assert!(!v021.is_newer_than(&v022));
    assert!(!v022.is_newer_than(&v022));
    assert_eq!(Version::parse("0.3.0+build5"), Version::parse("0.3.0"));
    // Prereleases rank below the release itself, above older ones.
    let alpha = Version::parse("0.3.0-alpha").unwrap();
    let rel = Version::parse("0.3.0").unwrap();
    assert!(rel.is_newer_than(&alpha));
    assert!(alpha.is_newer_than(&v022));
    assert_eq!(
        Version::parse("0.3.0-alpha.1").unwrap().cmp(&Version::parse("0.3.0-alpha").unwrap()),
        Ordering::Greater
    );
    assert_eq!(
        Version::parse("0.3.0-alpha.beta").unwrap().cmp(&Version::parse("0.3.0-alpha.1").unwrap()),
        Ordering::Greater
    );
    // Junk is rejected, never guessed.
    assert!(Version::parse("").is_none());
    assert!(Version::parse("1.0").is_none());
    assert!(Version::parse("v1.0.x").is_none());
    assert!(Version::parse("0.3.0.1").is_none());
    assert_eq!(v022.to_string(), "0.2.0");
}

#[test]
fn prerelease_numeric_ids_compare_at_any_length() {
    // Both identifiers overflow u64, so a parse-based numeric
    // test used to demote them to lexicographic comparison,
    // where the string of 9s beats the power of ten. Numerically
    // 10^23 is the larger one.
    let nines = Version::parse("0.3.0-99999999999999999999999").unwrap();
    let ten23 = Version::parse("0.3.0-100000000000000000000000").unwrap();
    assert_eq!(nines.cmp(&ten23), Ordering::Less);
    assert!(ten23.is_newer_than(&nines));
    // A huge numeric identifier still ranks below an
    // alphanumeric one, as SemVer requires of numeric ids.
    let alpha = Version::parse("0.3.0-alpha").unwrap();
    assert_eq!(nines.cmp(&alpha), Ordering::Less);
    // Leading zeros in a numeric identifier are not valid
    // SemVer, so that spelling is rejected at parse (see
    // `version_eq_agrees_with_cmp`) instead of comparing
    // equal to the canonical spelling without being equal.
}

#[test]
fn version_parse_rejects_empty_prerelease_and_build() {
    // A trailing separator with nothing after it must not
    // parse as the plain release: `v0.3.0-` must not compare
    // equal to `0.3.0`. Malformed tags are rejected outright.
    assert!(Version::parse("0.3.0-").is_none());
    assert!(Version::parse("v0.3.0-").is_none());
    assert!(Version::parse("0.3.0+").is_none());
    assert!(Version::parse("0.3.0+a..b").is_none());
    assert!(Version::parse("0.3.0-alpha..1").is_none());
    // The forms the project actually ships still parse: plain
    // and `v` releases, and the nightly workflow's
    // `<base>-nightly.<date>+<short sha>` tags.
    assert!(Version::parse("v0.3.0").is_some());
    assert_eq!(
        Version::parse("0.3.0-nightly.20261205+abc1234"),
        Version::parse("0.3.0-nightly.20261205")
    );
}

#[test]
fn version_eq_agrees_with_cmp() {
    // SemVer forbids leading zeros in numeric prerelease
    // identifiers, so the spelling that used to break the
    // Ord contract is rejected at parse instead of parsing
    // to a value that compares equal but is not equal.
    assert!(Version::parse("1.0.0-01").is_none());
    assert!(Version::parse("1.0.0-007").is_none());
    assert!(Version::parse("1.0.0-00").is_none());
    // A single zero and alphanumeric identifiers that merely
    // start with a zero are valid SemVer and still parse.
    assert!(Version::parse("1.0.0-0").is_some());
    assert!(Version::parse("1.0.0-01a").is_some());
    // For every version that does parse, Eq and Ord agree.
    let versions = [
        "1.0.0-1",
        "1.0.0-2",
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0",
        "1.0.1",
        "0.3.0-nightly.20261205",
    ];
    for raw_a in versions {
        for raw_b in versions {
            let a = Version::parse(raw_a).unwrap();
            let b = Version::parse(raw_b).unwrap();
            assert_eq!(a == b, a.cmp(&b) == Ordering::Equal, "{raw_a} vs {raw_b}");
        }
    }
}

#[cfg(unix)]
#[test]
fn swap_binary_keeps_a_0600_staged_file_from_becoming_world_readable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!(
        "whatNext-update-mode-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let current = dir.join("whatNext");
    let staged = dir.join("download").join("whatNext-linux-x86_64");
    std::fs::create_dir_all(staged.parent().unwrap()).unwrap();
    std::fs::write(&current, b"old binary").unwrap();
    std::fs::write(&staged, b"new binary").unwrap();
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600)).unwrap();

    swap_binary(&current, &staged).unwrap();

    let mode = std::fs::metadata(&current).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600 | 0o111, "staged 0600 file must gain only execute bits");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn sums_parser_skips_lines_that_would_split_mid_character() {
    // 63 ASCII bytes followed by a 2-byte character: byte 64
    // falls inside the character, where `split_at` panicked.
    // The line is malformed and skipped, never a crash.
    let mid_char = format!("{}é rest of the line, padding", "a".repeat(63));
    assert!(mid_char.len() >= 66);
    assert!(parse_sha256sums(&mid_char).is_empty());
    // Short and garbage lines are skipped; a valid line parses.
    let good = format!("{}  whatNext-linux-x86_64", "b".repeat(64));
    let parsed = parse_sha256sums(&format!("short\n{mid_char}\n{good}\n"));
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].0, "b".repeat(64));
    assert_eq!(parsed[0].1, "whatNext-linux-x86_64");
}

#[test]
fn release_fixture_parses_and_selects_assets() {
    let rel = ReleaseInfo::parse(RELEASE_FIXTURE).unwrap();
    assert_eq!(rel.tag, "v0.2.0");
    assert_eq!(rel.version, Version::parse("0.2.0").unwrap());
    assert!(rel.notes.contains("One-click updates"));
    // Exact names per platform, the Windows installer, and
    // never a package file where a raw binary is wanted.
    assert_eq!(
        rel.asset_for("linux", "x86_64").map(|a| a.name.as_str()),
        Some("whatNext-linux-x86_64")
    );
    assert_eq!(
        rel.asset_for("linux", "aarch64").map(|a| a.name.as_str()),
        Some("whatNext-linux-arm64")
    );
    assert_eq!(
        rel.asset_for("windows", "x86_64").map(|a| a.name.as_str()),
        Some("whatNext-Setup.exe")
    );
    // No Windows ARM build is published, so there is no asset
    // to offer there, and the x86_64 asset is the installer.
    assert!(rel.asset_for("windows", "aarch64").is_none());
    assert!(is_installer_asset("whatNext-Setup.exe"));
    assert!(!is_installer_asset("whatNext-linux-x86_64"));
    assert_eq!(
        rel.asset_for("macos", "aarch64").map(|a| a.name.as_str()),
        Some("whatNext-macos-arm64")
    );
    assert!(rel.asset_for("macos", "x86_64").is_none());
    assert!(rel.asset(SHA256SUMS_ASSET).is_some());
    // Malformed payloads are errors, not panics.
    assert!(ReleaseInfo::parse("not json").is_err());
    assert!(ReleaseInfo::parse("{}").is_err());
}

#[test]
fn asset_url_trust_rules() {
    // The hosts GitHub actually serves releases and assets from.
    assert!(is_trusted_download_url("https://github.com/t3z4/whatNext/releases"));
    assert!(is_trusted_download_url("https://api.github.com/repos/t3z4/whatNext"));
    assert!(is_trusted_download_url("https://objects.githubusercontent.com/x"));
    assert!(is_trusted_download_url("https://release-assets.githubusercontent.com/x"));
    assert!(is_trusted_download_url("https://github.com:443/t3z4/whatNext"));
    // Plain HTTP, foreign hosts, and lookalikes are all refused.
    assert!(!is_trusted_download_url("http://github.com/t3z4/whatNext"));
    assert!(!is_trusted_download_url("https://example.com/whatNext"));
    assert!(!is_trusted_download_url("https://github.com.evil.example/whatNext"));
    assert!(!is_trusted_download_url("https://evilgithubusercontent.com/x"));
    assert!(!is_trusted_download_url("https://githubusercontent.com.evil.example/x"));
    assert!(!is_trusted_download_url("https://user@evil.example/x"));
    assert!(!is_trusted_download_url("https://[127.0.0.1]/x"));
    assert!(!is_trusted_download_url("github.com/no-scheme"));
    assert!(!is_trusted_download_url(""));
    // Backslashes before the fragment: a WHATWG parser ends
    // the authority at the '\' and would connect to the host
    // before it, while this validator reads the name after
    // the last '@'. The first URL below would otherwise pass
    // as objects.githubusercontent.com. Same rule as the
    // fetch validator in `crate::net`, shared helper included.
    assert!(!is_trusted_download_url("https://evil.example\\@objects.githubusercontent.com/x"));
    assert!(!is_trusted_download_url("https://github.com\\@evil.example/x"));
    assert!(!is_trusted_download_url("https://github.com/t3z4\\whatNext"));
    // A backslash inside the fragment is never sent to a
    // server and cannot move the authority; the shared rule
    // exempts it, exactly as in `crate::net`.
    assert!(is_trusted_download_url("https://github.com/x#frag\\ment"));
}

#[test]
fn release_with_untrusted_asset_url_is_rejected() {
    let poisoned = RELEASE_FIXTURE.replace(
        "https://github.com/t3z4/whatNext/releases/download/v0.2.0/SHA256SUMS",
        "http://attacker.example/SHA256SUMS",
    );
    assert!(matches!(ReleaseInfo::parse(&poisoned), Err(UpdateError::UntrustedAssetUrl)));
}

#[test]
fn sums_signature_verifies_against_a_real_key() {
    // A test-only Ed25519 keypair generated for this
    // fixture; the signature below is real and verifies
    // over these exact bytes through the same ring code
    // the release path uses, with the test key standing in
    // for the embedded release key.
    const TEST_PUBKEY: [u8; 32] = [
        44, 87, 136, 251, 215, 53, 177, 232, 169, 55, 172, 0, 244, 5, 150, 1, 69, 173, 19, 30, 95,
        191, 216, 86, 107, 129, 194, 136, 216, 98, 53, 68,
    ];
    const SUMS: &[u8] =
        b"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  whatNext-linux-x86_64\n";
    const SIG: &str =
        "MZrRMhdpwNW6i3tPzwH2Kw0HpcoZTQk1Twj1UygS2gCNqDyv+/SeHYgLtwSDwtl2v02vvEpu5Dig++vLK1BtBw==";
    assert!(verify_sums_signature_with_key(SUMS, SIG, &TEST_PUBKEY));
    // Any change to the signed bytes, or a malformed signature,
    // fails closed.
    assert!(!verify_sums_signature_with_key(b"e3b0  whatNext-linux-x86_64\n", SIG, &TEST_PUBKEY));
    assert!(!verify_sums_signature_with_key(SUMS, "not base64", &TEST_PUBKEY));
    assert!(!verify_sums_signature_with_key(SUMS, "", &TEST_PUBKEY));
    // The embedded release key is a different key: the test
    // fixture does not verify on the production path.
    assert!(!verify_sums_signature(SUMS, SIG));
}

#[test]
fn sha256sums_parse_and_verify() {
    // The well-known SHA-256 of "abc".
    const ABC_HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    assert_eq!(sha256_hex(b"abc"), ABC_HASH);
    assert!(verify_sha256(b"abc", ABC_HASH));
    assert!(verify_sha256(b"abc", &ABC_HASH.to_uppercase()));
    assert!(!verify_sha256(b"abd", ABC_HASH));
    let sums = format!(
        "{ABC_HASH}  whatNext-linux-x86_64\n\
         e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *whatNext-Setup.exe\n\
         garbage line\n"
    );
    let parsed = parse_sha256sums(&sums);
    assert_eq!(parsed.len(), 2);
    assert_eq!(expected_hash(&parsed, "whatNext-linux-x86_64"), Some(ABC_HASH));
    assert_eq!(
        expected_hash(&parsed, "whatNext-Setup.exe"),
        Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
    assert!(expected_hash(&parsed, "whatNext-macos-arm64").is_none());
}

#[test]
fn classify_install_paths() {
    // System package locations: the app must not swap these.
    assert_eq!(classify_install_path(Path::new("/usr/bin/whatNext")), InstallKind::SystemPackage);
    assert_eq!(
        classify_install_path(Path::new("/usr/local/bin/whatNext")),
        InstallKind::SystemPackage
    );
    assert_eq!(
        classify_install_path(Path::new("/opt/whatNext/whatNext")),
        InstallKind::SystemPackage
    );
    assert_eq!(
        classify_install_path(Path::new("/Applications/whatNext.app/Contents/MacOS/whatNext")),
        InstallKind::SystemPackage
    );
    assert_eq!(
        classify_install_path(Path::new(r"C:\Program Files\whatNext\whatNext.exe")),
        InstallKind::SystemPackage
    );
    // User space: portable copies and AppImages keep one-click.
    assert_eq!(classify_install_path(Path::new("/home/user/whatNext")), InstallKind::Portable);
    assert_eq!(
        classify_install_path(Path::new("/home/user/.local/bin/whatNext")),
        InstallKind::Portable
    );
    assert_eq!(
        classify_install_path(Path::new("/home/user/Apps/whatNext.AppImage")),
        InstallKind::Portable
    );
    assert_eq!(
        classify_install_path(Path::new(r"C:\Users\user\Downloads\whatNext.exe")),
        InstallKind::Portable
    );
}

#[test]
fn swap_binary_in_temp_dir() {
    let dir = std::env::temp_dir().join(format!(
        "whatNext-update-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let current = dir.join("whatNext");
    let staged = dir.join("download").join("whatNext-linux-x86_64");
    std::fs::create_dir_all(staged.parent().unwrap()).unwrap();
    std::fs::write(&current, b"old binary").unwrap();
    std::fs::write(&staged, b"new binary").unwrap();

    let backup = swap_binary(&current, &staged).unwrap();
    assert_eq!(std::fs::read(&current).unwrap(), b"new binary");
    assert_eq!(std::fs::read(&backup).unwrap(), b"old binary");
    assert!(!staged.exists(), "the staged file was moved, not copied");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&current).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "the new binary is executable");
    }
    // sha256_file agrees with the in-memory helper.
    assert_eq!(sha256_file(&current).unwrap(), sha256_hex(b"new binary"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn version_parse_rejects_non_semver_spellings() {
    // Leading zeros in the core, a signed component, and
    // characters outside the SemVer identifier alphabet are
    // malformed tags, not alternate spellings of a release.
    for raw in [
        "01.0.0",
        "1.02.0",
        "1.0.03",
        "+1.0.0",
        "1.+0.0",
        "1.0.0-alpha_beta",
        "1.0.0-alpha beta",
        "1.0.0-alpha/beta",
        "v 1.0.0",
        "1.0.0-\u{00e9}",
    ] {
        assert!(Version::parse(raw).is_none(), "{raw:?} must not parse");
    }
    // Zero components and hyphenated alphanumeric identifiers
    // remain valid, and surrounding whitespace is trimmed.
    assert_eq!(Version::parse(" 0.0.0 ").unwrap().to_string(), "0.0.0");
    assert_eq!(Version::parse("v1.0.0-x-y-z.-").unwrap().to_string(), "1.0.0-x-y-z.-");
}

#[test]
fn classify_install_paths_covers_system_roots() {
    // The system roots themselves, with or without a trailing
    // separator, are system locations even though no binary
    // name follows them.
    for raw in ["/usr", "/usr/", "/bin", "/sbin/", "/opt", "/Applications/"] {
        assert_eq!(classify_install_path(Path::new(raw)), InstallKind::SystemPackage, "{raw}");
    }
    assert_eq!(classify_install_path(Path::new(r"C:\Program Files")), InstallKind::SystemPackage);
    assert_eq!(
        classify_install_path(Path::new(r"C:\Program Files (x86)")),
        InstallKind::SystemPackage
    );
    // A user folder that merely contains a system-sounding
    // component deeper in the path stays portable.
    assert_eq!(
        classify_install_path(Path::new("/home/user/usr/bin/whatNext")),
        InstallKind::Portable
    );
    assert_eq!(classify_install_path(Path::new("/home/user/opt/whatNext")), InstallKind::Portable);
}

#[test]
fn sha256sums_handles_crlf_spaces_and_duplicates() {
    let first = "a".repeat(64);
    let second = "B".repeat(64);
    let text = format!(
        "{first}  whatNext linux x86_64\r\n{second}\t*whatNext-Setup.exe\r\n{first}  whatNext linux x86_64\n"
    );
    let parsed = parse_sha256sums(&text);
    assert_eq!(parsed.len(), 3);
    // File names may contain spaces, hashes normalize to
    // lowercase, and a duplicate entry does not shadow the
    // first match a caller looks up.
    assert_eq!(expected_hash(&parsed, "whatNext linux x86_64"), Some(first.as_str()));
    assert_eq!(expected_hash(&parsed, "whatNext-Setup.exe"), Some("b".repeat(64).as_str()));
    // A hash with no file name, and a name with no hash, are
    // skipped rather than producing an empty lookup key.
    assert!(parse_sha256sums(&format!("{first}  \nwhatNext-linux-x86_64\n")).is_empty());
}

#[test]
fn release_parse_tolerates_missing_optional_fields() {
    // A release with no title or notes and no assets yet (the
    // window between creating a release and uploading to it)
    // parses with empty strings, and asset lookups miss cleanly
    // instead of failing the whole update check.
    let rel =
        ReleaseInfo::parse(r#"{"tag_name":"v0.2.0","name":null,"body":null,"assets":[]}"#).unwrap();
    assert_eq!(rel.name, "");
    assert_eq!(rel.notes, "");
    assert!(rel.assets.is_empty());
    assert!(rel.asset(SHA256SUMS_ASSET).is_none());
    assert!(rel.asset_for("linux", "x86_64").is_none());
}

#[test]
fn release_parse_rejects_unusable_tags_and_assets() {
    // A tag that is not a version, a missing asset list, and a
    // negative asset size are all bad release data, never a
    // panic or a guessed version.
    assert!(matches!(
        ReleaseInfo::parse(r#"{"tag_name":"latest","assets":[]}"#),
        Err(UpdateError::BadReleaseData)
    ));
    assert!(matches!(
        ReleaseInfo::parse(r#"{"tag_name":"v0.2.0"}"#),
        Err(UpdateError::BadReleaseData)
    ));
    assert!(matches!(
        ReleaseInfo::parse(
            r#"{"tag_name":"v0.2.0","assets":[{"name":"x","browser_download_url":"https://github.com/x","size":-1}]}"#
        ),
        Err(UpdateError::BadReleaseData)
    ));
}

#[test]
fn backup_path_appends_old_to_the_file_name() {
    assert_eq!(
        backup_path_for(Path::new("/home/user/whatNext")),
        PathBuf::from("/home/user/whatNext.old")
    );
    assert_eq!(
        backup_path_for(Path::new("/home/user/whatNext.exe")),
        PathBuf::from("/home/user/whatNext.exe.old")
    );
}

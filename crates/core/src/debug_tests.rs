//! Redaction edge-case tests, kept apart so the debug
//! module stays under its fence.

use super::*;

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

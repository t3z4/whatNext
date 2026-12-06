//! Regression tests for the contact identity defects the
//! owner filed on 6 Dec 2026: a chat titled `+0`, numbers
//! stuck in their masked form, and identifiers printed as
//! phone numbers. The identity book is where chat titles and
//! sender labels are minted, so the guarantees live here:
//! a system address is never formatted as a number, the
//! official account carries its real name, a learned
//! LID-to-phone pairing resolves to the number, and the
//! poisoned `+0` state counts as unresolved so healing can
//! replace it.

use super::IdentityBook;

/// The official announcements account (`0@s.whatsapp.net`)
/// is a system address, not a subscriber: no label path may
/// render it as the phone number `+0`, and its title is the
/// name the reference client gives the chat.
#[test]
fn system_account_labels_as_whatsapp_never_plus_zero() {
    let book = IdentityBook::default();
    assert_eq!(book.dm_title("0@s.whatsapp.net", None), "WhatsApp");
    assert_eq!(book.sender_label("0@s.whatsapp.net", ""), "WhatsApp");
    assert_eq!(book.author_label("0@s.whatsapp.net"), "WhatsApp");
    assert_eq!(book.phone_for("0@s.whatsapp.net"), None);
}

/// The poisoned state the unguarded formatting produced is
/// an unresolved placeholder like the raw and masked forms,
/// so every heal path may replace it; a real formatted
/// number and a real name are not unresolved.
#[test]
fn bogus_formatted_label_counts_as_unresolved() {
    assert!(super::title_is_unresolved("+0", "0@s.whatsapp.net"));
    assert!(super::title_is_unresolved("+12345", "12345@s.whatsapp.net"));
    assert!(!super::title_is_unresolved("+6281234567890", "6281234567890@s.whatsapp.net"));
    assert!(!super::title_is_unresolved("WhatsApp", "0@s.whatsapp.net"));
}

/// The plausibility gate must not swallow the ordinary
/// case: an unsaved contact on a real number still titles
/// as its full formatted number.
#[test]
fn plain_number_chat_still_titles_as_its_number() {
    let book = IdentityBook::default();
    assert_eq!(book.dm_title("6281234567890@s.whatsapp.net", None), "+6281234567890");
    assert_eq!(
        book.phone_for("6281234567890@s.whatsapp.net"),
        Some("+6281234567890".to_owned())
    );
    assert_eq!(book.sender_label("6281234567890@s.whatsapp.net", ""), "+6281234567890");
}

/// A LID chat whose pairing the book has learned resolves
/// to the person's real number, not the masked stand-in:
/// the book's own mapping is a first-class label source.
#[test]
fn lid_with_learned_pairing_titles_as_the_number() {
    let mut book = IdentityBook::default();
    book.note_mapping("272310987654321@lid", "6281234567890@s.whatsapp.net");
    assert_eq!(book.dm_title("272310987654321@lid", None), "+6281234567890");
    assert_eq!(
        book.phone_for("272310987654321@lid"),
        Some("+6281234567890".to_owned())
    );
}

/// A LID with no learned pairing keeps the masked stand-in:
/// its digits are an opaque identifier, never a number.
#[test]
fn lid_without_pairing_never_titles_as_its_digits() {
    let book = IdentityBook::default();
    let title = book.dm_title("27170734866654@lid", None);
    assert_ne!(title, "+27170734866654");
    assert_eq!(book.phone_for("27170734866654@lid"), None);
}

//! New-chat picker tests, split out of actions.rs so that
//! file stays under its size fence; the harness helpers are
//! shared from the sibling channel_tests module.

use super::*;
use crate::state::{App, Args, NewChatContact};

fn contact(name: &str, phone: &str, chat_id: Option<u64>) -> NewChatContact {
    NewChatContact {
        name: name.to_owned(),
        phone: phone.to_owned(),
        username: String::new(),
        chat_id,
        jid: String::new(),
        about: String::new(),
    }
}

/// The picker About flow end to end on the harness:
/// ensure_picker_abouts dispatches one single-contact
/// fetch for the shown contact not yet asked about, a
/// second pass asks nothing while the first is in
/// flight, and the ContactAbout answer lands in the
/// session cache the picker rows read.
#[test]
fn picker_abouts_fetch_once_and_fill_the_rows() {
    let (mut app, evt_tx, ctx, cmd_rx) = super::channel_tests::live_app();
    let jid = "15550101@s.whatsapp.net";
    let chat_id = crate::live::jid_id(jid);
    let mut chat = core::model::demo_chats()
        .into_iter()
        .find(|c| c.kind == core::model::ChatKind::Dm)
        .expect("the demo seed carries a DM");
    chat.id = chat_id;
    chat.title = "Picker Person".to_owned();
    app.chatlist.chats = vec![chat];
    app.session.live.as_mut().unwrap().jids.insert(chat_id, jid.to_owned());
    // The seeded DM is a saved contact: a live session's
    // picker lists saved people only .
    app.session
        .live
        .as_mut()
        .unwrap()
        .saved_contacts
        .insert(jid.to_owned(), "Picker Person".to_owned());
    let contacts = app.new_chat_contacts();
    app.ensure_picker_abouts(&contacts);
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchContactAbout { chat_jid } if chat_jid == jid
        )),
        "one single-contact fetch for the shown contact: {commands:?}"
    );
    assert!(
        app.session.contact_about_requested.contains(jid),
        "the ask rides the shared fetch-once set"
    );
    let contacts = app.new_chat_contacts();
    app.ensure_picker_abouts(&contacts);
    assert!(cmd_rx.try_recv().is_err(), "the in-flight ask is not repeated");
    evt_tx
        .send(BackendEvent::ContactAbout {
            chat_jid: jid.to_owned(),
            about: "At the gym".to_owned(),
        })
        .unwrap();
    app.poll_backend(&ctx);
    let contacts = app.new_chat_contacts();
    let person = contacts
        .iter()
        .find(|c| c.name == "Picker Person")
        .expect("the seeded DM is a picker contact");
    assert_eq!(person.about, "At the gym");
}

/// A picker About dispatch that never left releases
/// its fetch-once mark, so a later pass on a live
/// channel asks again. The picker rides the same
/// single-contact fetch and the same requested set as
/// the profile dock: one ask per contact per session,
/// whichever surface shows the contact first, and the
/// one answer fills the cache both surfaces read.
#[test]
fn picker_about_dispatch_failure_releases_the_fetch_once_mark() {
    let (mut app, _evt_tx, _ctx, cmd_rx) = super::channel_tests::live_app();
    let jid = "15550101@s.whatsapp.net";
    let chat_id = crate::live::jid_id(jid);
    let mut chat = core::model::demo_chats()
        .into_iter()
        .find(|c| c.kind == core::model::ChatKind::Dm)
        .expect("the demo seed carries a DM");
    chat.id = chat_id;
    chat.title = "Picker Person".to_owned();
    app.chatlist.chats = vec![chat];
    app.session.live.as_mut().unwrap().jids.insert(chat_id, jid.to_owned());
    // The seeded DM is a saved contact: a live session's
    // picker lists saved people only .
    app.session
        .live
        .as_mut()
        .unwrap()
        .saved_contacts
        .insert(jid.to_owned(), "Picker Person".to_owned());
    drop(cmd_rx);
    let contacts = app.new_chat_contacts();
    app.ensure_picker_abouts(&contacts);
    assert!(
        !app.session.contact_about_requested.contains(jid),
        "an About fetch that never left releases its requested mark"
    );
    let (cmd_tx, cmd_rx2) = std::sync::mpsc::channel::<BackendCommand>();
    app.session.live.as_mut().unwrap().channels.commands = cmd_tx;
    let contacts = app.new_chat_contacts();
    app.ensure_picker_abouts(&contacts);
    let mut commands = Vec::new();
    while let Ok(cmd) = cmd_rx2.try_recv() {
        commands.push(cmd);
    }
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchContactAbout { chat_jid } if chat_jid == jid
        )),
        "a later pass dispatches the About fetch again: {commands:?}"
    );
}

/// A multiline About reaches the picker row as one
/// line (CodeRabbit Minor on PR #235): the row's
/// snippet slot is single-line, so interior line
/// breaks become spaces and the rest of the text is
/// preserved.
#[test]
fn picker_about_is_single_line() {
    let (mut app, _evt_tx, _ctx, _cmd_rx) = super::channel_tests::live_app();
    let jid = "15550101@s.whatsapp.net";
    let chat_id = crate::live::jid_id(jid);
    let mut chat = core::model::demo_chats()
        .into_iter()
        .find(|c| c.kind == core::model::ChatKind::Dm)
        .expect("the demo seed carries a DM");
    chat.id = chat_id;
    chat.title = "Picker Person".to_owned();
    app.chatlist.chats = vec![chat];
    app.session.live.as_mut().unwrap().jids.insert(chat_id, jid.to_owned());
    // The seeded DM is a saved contact: a live session's
    // picker lists saved people only .
    app.session
        .live
        .as_mut()
        .unwrap()
        .saved_contacts
        .insert(jid.to_owned(), "Picker Person".to_owned());
    app.session
        .contact_about
        .insert(jid.to_owned(), "First line\nsecond line\r\nthird line".to_owned());
    let contacts = app.new_chat_contacts();
    let person = contacts
        .iter()
        .find(|c| c.name == "Picker Person")
        .expect("the seeded DM is a picker contact");
    assert_eq!(person.about, "First line second line third line");
}

/// The picker search matches names case-insensitively
/// and numbers by any digit fragment, and an empty query
/// keeps the whole list in order.
#[test]
fn picker_filter_matches_names_and_number_fragments() {
    let list = vec![
        contact("Emma Wilson", "10000000007", None),
        contact("Mike Johnson", "10000000004", Some(4)),
        contact("Sarah Miller", "10000000001", Some(1)),
    ];
    assert_eq!(filter_new_chat_contacts(&list, "").len(), 3, "empty keeps all");
    assert_eq!(filter_new_chat_contacts(&list, "  ").len(), 3, "blank keeps all");
    let by_name = filter_new_chat_contacts(&list, "WILSON");
    assert_eq!(by_name.len(), 1);
    assert_eq!(by_name[0].name, "Emma Wilson");
    let by_number = filter_new_chat_contacts(&list, "0004");
    assert_eq!(by_number.len(), 1);
    assert_eq!(by_number[0].name, "Mike Johnson");
    let formatted = filter_new_chat_contacts(&list, "+1 (000) 000-0007");
    assert_eq!(formatted.len(), 1, "formatting strips to the digit fragment");
    assert_eq!(formatted[0].name, "Emma Wilson");
    assert!(filter_new_chat_contacts(&list, "nobody").is_empty());
}

/// The demo roster feeds the picker: direct chats only,
/// each carrying its chat id for a direct select, sorted
/// by name, with no person listed twice.
#[test]
fn picker_list_comes_from_the_demo_roster_dms() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.live = None;
    app.session.live_mode = false;
    let contacts = app.new_chat_contacts();
    assert!(!contacts.is_empty(), "the demo roster has people");
    let mut seen = std::collections::HashSet::new();
    for row in &contacts {
        let id = row.chat_id.expect("a demo row is a roster chat");
        assert!(seen.insert(id), "no chat listed twice");
        let chat = app.chatlist.chats.iter().find(|c| c.id == id).expect("the row's chat exists");
        assert_eq!(chat.kind, core::model::ChatKind::Dm, "direct chats only");
        assert!(!chat.locked, "locked chats stay behind their gate");
    }
    let names: Vec<String> = contacts.iter().map(|c| c.name.to_lowercase()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "the list is sorted by name");
}

/// A live session's picker lists saved people only: a
/// direct chat with someone the address book does not
/// know never reaches the list, however many messages
/// the roster holds for them (the owner report
/// of unsaved numbers flooding New chat, a +55 number
/// and +62 numbers with photos and About lines). Group
/// chats and channels never list either, and a saved
/// contact addressed by a LID still lists through its
/// phone form, as does a saved contact with no chat yet.
#[test]
fn picker_lists_saved_people_only_in_a_live_session() {
    let (mut app, _evt_tx, _ctx, _cmd_rx) = super::channel_tests::live_app();
    let demo = core::model::demo_chats();
    let dm = demo
        .iter()
        .find(|c| c.kind == core::model::ChatKind::Dm)
        .expect("the demo seed carries a DM")
        .clone();
    let group = demo
        .iter()
        .find(|c| c.kind == core::model::ChatKind::Group)
        .expect("the demo seed carries a group")
        .clone();
    let channel = demo
        .iter()
        .find(|c| c.kind == core::model::ChatKind::Channel)
        .expect("the demo seed carries a channel")
        .clone();
    let mut chats = Vec::new();
    let seed_dm = |chats: &mut Vec<core::model::Chat>, jid: &str, title: &str| {
        let mut chat = dm.clone();
        chat.id = crate::live::jid_id(jid);
        chat.title = title.to_owned();
        chats.push(chat);
    };
    seed_dm(&mut chats, "6281111111111@s.whatsapp.net", "Saved Andi");
    seed_dm(&mut chats, "5521998833643@s.whatsapp.net", "+5521998833643");
    seed_dm(&mut chats, "6281348217768@s.whatsapp.net", "+6281348217768");
    seed_dm(&mut chats, "10000000099@lid", "+6282222222222");
    let mut group = group;
    group.id = crate::live::jid_id("120363000000000001@g.us");
    chats.push(group);
    let mut channel = channel;
    channel.id = crate::live::jid_id("120363000000000002@newsletter");
    chats.push(channel);
    app.chatlist.chats = chats;
    let live = app.session.live.as_mut().unwrap();
    for jid in [
        "6281111111111@s.whatsapp.net",
        "5521998833643@s.whatsapp.net",
        "6281348217768@s.whatsapp.net",
        "10000000099@lid",
        "120363000000000001@g.us",
        "120363000000000002@newsletter",
    ] {
        live.jids.insert(crate::live::jid_id(jid), jid.to_owned());
    }
    live.saved_contacts.insert("6281111111111@s.whatsapp.net".to_owned(), "Saved Andi".to_owned());
    live.saved_contacts.insert("6282222222222@s.whatsapp.net".to_owned(), "Lid Person".to_owned());
    live.saved_contact_forms
        .insert("10000000099@lid".to_owned(), "6282222222222@s.whatsapp.net".to_owned());
    live.saved_contacts.insert("6283333333333@s.whatsapp.net".to_owned(), "No Chat Yet".to_owned());
    let contacts = app.new_chat_contacts();
    let names: Vec<&str> = contacts.iter().map(|c| c.name.as_str()).collect();
    assert!(names.contains(&"Saved Andi"), "a saved DM lists: {names:?}");
    assert!(names.contains(&"Lid Person"), "a LID chat whose phone form is saved lists: {names:?}");
    assert!(names.contains(&"No Chat Yet"), "a saved contact with no chat yet lists: {names:?}");
    assert!(
        !names.iter().any(|n| n.starts_with('+')),
        "no raw-number row reaches the list: {names:?}"
    );
    assert!(!names.contains(&"Lake House Christmas"), "a group chat never lists: {names:?}");
    assert!(!names.contains(&"City News Daily"), "a channel never lists: {names:?}");
    assert_eq!(names.len(), 3, "only the three saved people list: {names:?}");
    let saved = contacts.iter().find(|c| c.name == "Saved Andi").unwrap();
    assert!(saved.chat_id.is_some(), "a saved DM row selects its chat directly");
    assert_eq!(saved.phone, "6281111111111", "the row dials the saved number");
    let no_chat = contacts.iter().find(|c| c.name == "No Chat Yet").unwrap();
    assert!(no_chat.chat_id.is_none(), "a chat-less contact resolves through lookup");
}

/// Dialpad digit entry: keys append in press order, the
/// same string the panel's input shows and Enter submits.
#[test]
fn dialpad_digits_append_in_order() {
    let mut phone = String::new();
    for key in ["6", "2", "8", "1", "2", "3", "4"] {
        dialpad_press(&mut phone, key);
    }
    assert_eq!(phone, "6281234");
}

/// Dialpad backspace removes the last character and is a
/// no-op on an empty number.
#[test]
fn dialpad_backspace_pops_and_stops_at_empty() {
    let mut phone = "62".to_owned();
    dialpad_press(&mut phone, "<");
    assert_eq!(phone, "6");
    dialpad_press(&mut phone, "<");
    assert_eq!(phone, "");
    dialpad_press(&mut phone, "<");
    assert_eq!(phone, "", "backspace on empty changes nothing");
}

/// Dialpad plus handling: a leading plus is kept, a plus
/// after any character (or a second plus) is ignored, so
/// the typed number carries at most the one head plus.
#[test]
fn dialpad_plus_only_leads() {
    let mut phone = String::new();
    dialpad_press(&mut phone, "+");
    assert_eq!(phone, "+");
    dialpad_press(&mut phone, "+");
    assert_eq!(phone, "+", "a second plus changes nothing");
    dialpad_press(&mut phone, "6");
    dialpad_press(&mut phone, "+");
    assert_eq!(phone, "+6", "a plus after digits changes nothing");
}

/// The submit threshold: seven digits submit, six do not,
/// and the leading plus or formatting never counts.
#[test]
fn dialpad_submit_needs_seven_digits() {
    assert!(!dialpad_can_submit(""));
    assert!(!dialpad_can_submit("123456"));
    assert!(!dialpad_can_submit("+12345"));
    assert!(dialpad_can_submit("1234567"));
    assert!(dialpad_can_submit("+62 812-3456"), "formatting does not count, digits do");
    assert!(dialpad_can_submit("+123456789012345"), "fifteen digits is the E.164 maximum");
    assert!(!dialpad_can_submit("+1234567890123456"), "sixteen digits names nobody");
    // The keypad itself stops at fifteen digits and ignores
    // anything that is not a single digit key.
    let mut phone = String::new();
    for _ in 0..20 {
        dialpad_press(&mut phone, "1");
    }
    assert_eq!(phone.len(), 15);
    dialpad_press(&mut phone, "12");
    dialpad_press(&mut phone, "x");
    assert_eq!(phone.len(), 15);
}

/// The form's split: the longest dial code that prefixes
/// the number names the country, and the rest is the
/// national part the form's phone field carries.
#[test]
fn split_international_names_the_country_and_the_national_part() {
    let (country, national) = split_international("+62 812-3456-7890");
    assert_eq!(country.iso, "ID");
    assert_eq!(national, "81234567890");
    let (country, national) = split_international("+44 20 7946 0958");
    assert_eq!(country.iso, "GB");
    assert_eq!(national, "2079460958");
    // A shared zone code (+1) still splits; the country is
    // one of the zone's, and the national part is exact.
    let (country, national) = split_international("+1 202 555 0123");
    assert_eq!(country.dial, "1");
    assert_eq!(national, "2025550123");
}

/// A number no dial code prefixes splits as the locale
/// country with every digit national, and an empty number
/// splits empty: the form opens on the default country
/// with a blank field, never on a guessed one.
#[test]
fn split_international_falls_back_to_the_locale_country() {
    let (country, national) = split_international("999999");
    assert_eq!(country.iso, crate::countries::default_country().iso);
    assert_eq!(national, "999999");
    let (_, national) = split_international("");
    assert_eq!(national, "");
}

/// The form's Save gate: a first name and a composed
/// number over the seven-digit threshold, nothing less.
#[test]
fn new_contact_can_save_needs_a_name_and_a_plausible_number() {
    assert!(new_contact_can_save("Nadia", "62", "812345678"));
    assert!(!new_contact_can_save("", "62", "812345678"), "no name, no save");
    assert!(!new_contact_can_save("  ", "62", "812345678"), "a blank name is no name");
    assert!(!new_contact_can_save("Nadia", "62", "8123"), "five digits total is too few");
    assert!(!new_contact_can_save("Nadia", "62", ""), "no number, no save");
}

/// A saved person's known @username reaches their picker
/// row from the contact-info cache, and the picker search
/// matches the handle (with or without the `@`), so
/// searching someone already in the list finds their row
/// instead of only offering a fresh lookup.
#[test]
fn picker_search_matches_a_known_username() {
    let (mut app, _evt_tx, _ctx, _cmd_rx) = super::channel_tests::live_app();
    let jid = "15550101@s.whatsapp.net";
    app.chatlist.chats.clear();
    app.session
        .live
        .as_mut()
        .unwrap()
        .saved_contacts
        .insert(jid.to_owned(), "Emma Wilson".to_owned());
    app.session.contact_info.insert(
        jid.to_owned(),
        backend::ContactUserInfo {
            jid: jid.to_owned(),
            pn_jid: Some(jid.to_owned()),
            lid: None,
            about: None,
            picture_id: None,
            is_business: false,
            verified_name: None,
            username: Some("emma.wilson".to_owned()),
        },
    );
    let contacts = app.new_chat_contacts();
    let emma = contacts.iter().find(|c| c.name == "Emma Wilson").expect("the saved contact lists");
    assert_eq!(emma.username, "emma.wilson", "the known handle reaches the row");
    for query in ["@emma.wilson", "emma.wilson", "@EMMA"] {
        let found = filter_new_chat_contacts(&contacts, query);
        assert_eq!(found.len(), 1, "the handle search finds the row: {query}");
        assert_eq!(found[0].name, "Emma Wilson");
    }
}

/// The E.164 ceiling: the dialpad stops taking digits at
/// fifteen, and a pasted number past the ceiling cannot
/// submit or save, instead of sending a lookup the server
/// can only refuse.
#[test]
fn phone_numbers_stop_at_the_e164_ceiling() {
    let mut phone = String::from("+");
    for _ in 0..20 {
        dialpad_press(&mut phone, "6");
    }
    assert_eq!(phone, "+666666666666666", "the keypad stops at fifteen digits");
    assert!(dialpad_can_submit(&phone));
    assert!(!dialpad_can_submit("+6666666666666666"), "sixteen digits cannot submit");
    assert!(new_contact_can_save("Nadia", "62", "8123456789012"));
    assert!(
        !new_contact_can_save("Nadia", "62", "81234567890123"),
        "a composed number past fifteen digits cannot save"
    );
}

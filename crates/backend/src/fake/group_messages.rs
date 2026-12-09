//! Scripted group message fixtures, split from messages.rs:
//! one constructor per scripted card so each stays small.

use crate::LiveMessage;

use super::*;

/// The scripted messages for the group chat: a location share, a
/// received carousel sample, a contact card, a group event, and
/// received buttons and list samples.
#[must_use]
pub(crate) fn scripted_group_messages() -> Vec<LiveMessage> {
    vec![
        group_location(),
        group_carousel(),
        group_contact(),
        group_event(),
        group_buttons_msg(),
        group_list_msg(),
        group_template_msg(),
        group_interactive_msg(),
        group_promo_list_msg(),
    ]
}

fn group_location() -> LiveMessage {
    let mut location = LiveMessage::text(
        "fake-loc-1",
        FAKE_GROUP_JID,
        Some("Mike Johnson".to_owned()),
        "",
        1_700_000_150,
        false,
    );
    location.kind = crate::LiveMessageKind::Location {
        name: "Central Park, New York".to_owned(),
        latitude: 40.7812,
        longitude: -73.9665,
    };
    location
}

fn group_carousel() -> LiveMessage {
    let mut carousel = LiveMessage::text(
        "fake-carousel-1",
        FAKE_GROUP_JID,
        Some("Mike Johnson".to_owned()),
        "",
        1_700_000_180,
        false,
    );
    carousel.kind = crate::LiveMessageKind::Carousel {
        body: "This week's data plan picks:".to_owned(),
        cards: vec![
            crate::LiveCard {
                title: "10 GB plan".to_owned(),
                body: "Valid 30 days, all networks.".to_owned(),
                image: None,
                buttons: vec!["Detail".to_owned()],
            },
            crate::LiveCard {
                title: "25 GB plan".to_owned(),
                body: "Valid 30 days + bonus night quota.".to_owned(),
                image: None,
                buttons: vec!["Detail".to_owned(), "Buy".to_owned()],
            },
        ],
    };
    carousel
}

fn group_contact() -> LiveMessage {
    let mut contact = LiveMessage::text(
        "fake-contact-1",
        FAKE_GROUP_JID,
        Some("Mike Johnson".to_owned()),
        "",
        1_700_000_210,
        false,
    );
    contact.kind = crate::LiveMessageKind::Contact {
        name: "Emma Wilson".to_owned(),
        phone: "Contact card shared by Mike".to_owned(),
    };
    // Mike's group event: three scripted ballots (Mike and
    // Emma going, Sarah maybe) with tallies that agree with
    // them, so the group card shows a real aggregation.
    contact
}

fn group_event() -> LiveMessage {
    let mut event = LiveMessage::text(
        "fake-event-group-1",
        FAKE_GROUP_JID,
        Some("Mike Johnson".to_owned()),
        "",
        1_700_000_220,
        false,
    );
    event.kind = crate::LiveMessageKind::Event {
        name: "New Year's Eve BBQ".to_owned(),
        description: "Mike's backyard; bring a jacket, it is freezing out there.".to_owned(),
        start_time: 1_700_259_200,
        end_time: 1_700_280_000,
        location: "Mike's backyard".to_owned(),
        join_link: String::new(),
        scheduled_call: false,
        extra_guests: false,
        canceled: false,
        my_rsvp: None,
        going: 2,
        maybe: 1,
        not_going: 0,
    };
    event.event_secret = Some(vec![5u8; 32]);
    event.event_creator = Some("10000000004@s.whatsapp.net".to_owned());
    event.event_ballots = vec![
        ("10000000004@s.whatsapp.net".to_owned(), crate::EventRsvp::Going),
        ("10000000007@s.whatsapp.net".to_owned(), crate::EventRsvp::Going),
        (FAKE_DM_JID.to_owned(), crate::EventRsvp::Maybe),
    ];
    // Received interactive samples: a buttons
    // message from Sarah and a list message from Mike, so the
    // answer surfaces are exercisable in demo mode.
    event
}

fn group_buttons_msg() -> LiveMessage {
    let mut buttons_msg = LiveMessage::text(
        "fake-buttons-1",
        FAKE_GROUP_JID,
        Some("Sarah Miller".to_owned()),
        "Lunch on Friday?",
        1_700_000_240,
        false,
    );
    buttons_msg.kind = crate::LiveMessageKind::Buttons {
        footer: "Tap to answer".to_owned(),
        flavor: crate::LiveButtonsFlavor::Buttons,
        buttons: vec![
            crate::LiveButton {
                id: "1".to_owned(),
                text: "Yes".to_owned(),
                action: None,
                index: 0,
            },
            crate::LiveButton { id: "2".to_owned(), text: "No".to_owned(), action: None, index: 1 },
            crate::LiveButton {
                id: "3".to_owned(),
                text: "Maybe".to_owned(),
                action: None,
                index: 2,
            },
        ],
    };
    // A business template message in the shape carriers send:
    // a markdown body (its title line is a bold span) and one
    // quick-reply button, so the formatted body and the native
    // button row are exercisable in demo mode.
    buttons_msg
}

fn group_template_msg() -> LiveMessage {
    let mut template_msg = LiveMessage::text(
        "fake-template-1",
        FAKE_GROUP_JID,
        Some("IM3".to_owned()),
        "*ℹ️ Informasi Penggunaan Paket Kamu*\n\nDetail mengenai paket yang aktif \
            pada nomor kamu dapat dicek melalui IM3 Official WhatsApp.\n\nInformasi \
            mencakup nama paket, sisa kuota, masa aktif paket, benefit, dan status \
            paket Lainnya.",
        1_700_000_280,
        false,
    );
    template_msg.kind = crate::LiveMessageKind::Buttons {
        footer: String::new(),
        flavor: crate::LiveButtonsFlavor::Template,
        buttons: vec![crate::LiveButton {
            id: "0".to_owned(),
            text: "Lihat Status Paket".to_owned(),
            action: None,
            index: 0,
        }],
    };
    // A native-flow interactive message: a quick reply and a
    // link button over a markdown body.
    template_msg
}

fn group_interactive_msg() -> LiveMessage {
    let mut interactive_msg = LiveMessage::text(
        "fake-interactive-1",
        FAKE_GROUP_JID,
        Some("IM3".to_owned()),
        "Ada *promo baru* untuk nomor kamu, cek sebelum masa berlakunya habis.",
        1_700_000_300,
        false,
    );
    interactive_msg.kind = crate::LiveMessageKind::Buttons {
        footer: String::new(),
        flavor: crate::LiveButtonsFlavor::Interactive,
        buttons: vec![
            crate::LiveButton {
                id: "promo-1".to_owned(),
                text: "Kirim promonya".to_owned(),
                action: None,
                index: 0,
            },
            crate::LiveButton {
                id: String::new(),
                text: "Lihat di situs IM3".to_owned(),
                action: Some(crate::LiveButtonAction::Url("https://www.im3.id".to_owned())),
                index: 1,
            },
        ],
    };
    // A business list message: one opener button over priced
    // rows, so the selection sheet is exercisable in demo mode.
    interactive_msg
}

fn group_promo_list_msg() -> LiveMessage {
    let mut promo_list_msg = LiveMessage::text(
        "fake-list-2",
        FAKE_GROUP_JID,
        Some("IM3".to_owned()),
        "Cek berbagai paket HOT PROMO yang pas untuk mu 💛",
        1_700_000_320,
        false,
    );
    promo_list_msg.kind = crate::LiveMessageKind::ListMsg {
        description: String::new(),
        button_label: "Pilih Paket".to_owned(),
        footer: String::new(),
        sections: vec![crate::LiveListSection {
            title: "Paket HOT PROMO".to_owned(),
            rows: vec![
                crate::LiveListRow {
                    id: "fi-50".to_owned(),
                    title: "Freedom Internet 50GB".to_owned(),
                    description: "Rp75.000, masa aktif 30 hari".to_owned(),
                },
                crate::LiveListRow {
                    id: "fi-100".to_owned(),
                    title: "Freedom Internet 100GB".to_owned(),
                    description: "Rp125.000, masa aktif 30 hari".to_owned(),
                },
            ],
        }],
    };
    promo_list_msg
}

fn group_list_msg() -> LiveMessage {
    let mut list_msg = LiveMessage::text(
        "fake-list-1",
        FAKE_GROUP_JID,
        Some("Mike Johnson".to_owned()),
        "Pick a meeting slot",
        1_700_000_260,
        false,
    );
    list_msg.kind = crate::LiveMessageKind::ListMsg {
        description: "All times are local.".to_owned(),
        button_label: "See slots".to_owned(),
        footer: String::new(),
        sections: vec![crate::LiveListSection {
            title: "Friday".to_owned(),
            rows: vec![
                crate::LiveListRow {
                    id: "1".to_owned(),
                    title: "09:00".to_owned(),
                    description: "Right after standup".to_owned(),
                },
                crate::LiveListRow {
                    id: "2".to_owned(),
                    title: "13:00".to_owned(),
                    description: "After lunch".to_owned(),
                },
            ],
        }],
    };
    list_msg
}

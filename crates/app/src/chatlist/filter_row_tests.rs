//! Tests for chat-list filter rows (split from filters.rs).
use super::{label_chat_counts, ChatFilter};
use crate::state::App;
use eframe::egui;

/// The demo dataset in the state a `--demo` launch
/// builds (the starred panel tests' construction), with
/// two labels synced in and tagged chats counted for
/// both: "ITK" on one chat, "developer suko" on three.
fn demo_app(ctx: &egui::Context) -> App {
    crate::theme::install_fonts(ctx);
    let mut app = App::new(crate::state::Args::from_env(), ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.shell.notice = None;
    let mut chats = core::model::demo_chats();
    for chat in &mut chats {
        chat.messages = core::model::demo_messages_for(chat.id);
        chat.sync_preview_from_last();
    }
    app.chatlist.chats = chats;
    app.panels.business.labels = vec![
        backend::LiveLabel {
            id: "l1".into(),
            name: "ITK".into(),
            color: 3,
            predefined_id: None,
            list_type: Some(5),
        },
        backend::LiveLabel {
            id: "l2".into(),
            name: "developer suko".into(),
            color: 5,
            predefined_id: None,
            list_type: Some(5),
        },
    ];
    let tag = |app: &mut App, jid: &str, label: &str| {
        app.panels.business.chat_labels.entry(jid.to_owned()).or_default().insert(label.to_owned());
    };
    tag(&mut app, "62001@s.whatsapp.net", "l1");
    tag(&mut app, "62002@s.whatsapp.net", "l2");
    tag(&mut app, "62003@s.whatsapp.net", "l2");
    tag(&mut app, "62004@s.whatsapp.net", "l2");
    app
}

fn run(
    app: &mut App,
    ctx: &egui::Context,
    frame: &mut u32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    *frame += 1;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1180.0, 760.0));
    let input = egui::RawInput {
        screen_rect: Some(screen),
        time: Some(f64::from(*frame) * 0.05),
        events,
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("filter_row_test_root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_chat_list(&mut root);
    });
    out.textures_delta.clear();
    out
}

/// Runs `n` frames and returns the last output: the
/// settle pass for surfaces that need a layout frame
/// or two before their real content paints.
fn settle(app: &mut App, ctx: &egui::Context, frame: &mut u32, n: usize) -> egui::FullOutput {
    let mut out = run(app, ctx, frame, Vec::new());
    for _ in 1..n {
        out = run(app, ctx, frame, Vec::new());
    }
    out
}

fn texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(galley) => Some(galley.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

fn text_rect(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(galley) if galley.galley.job.text.contains(needle) => {
            Some(clipped.shape.visual_bounding_rect())
        }
        _ => None,
    })
}

fn click(app: &mut App, ctx: &egui::Context, frame: &mut u32, pos: egui::Pos2) {
    run(app, ctx, frame, vec![egui::Event::PointerMoved(pos)]);
    let button = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    run(app, ctx, frame, vec![button(true)]);
    run(app, ctx, frame, vec![button(false)]);
}

#[test]
fn label_chat_counts_fold_the_tag_map() {
    let mut map: std::collections::HashMap<String, std::collections::HashSet<String>> =
        std::collections::HashMap::new();
    map.entry("a@x".into()).or_default().insert("l1".into());
    map.entry("b@x".into()).or_default().insert("l1".into());
    map.entry("b@x".into()).or_default().insert("l2".into());
    let counts = label_chat_counts(&map);
    assert_eq!(counts.get("l1"), Some(&2));
    assert_eq!(counts.get("l2"), Some(&1));
    assert_eq!(counts.get("l3"), None);
}

#[test]
fn filter_empty_name_names_the_active_filter() {
    use core::filter::ChatFilter;
    assert_eq!(super::filter_empty_name(ChatFilter::Favorites, None).as_deref(), Some("Favorites"));
    assert_eq!(super::filter_empty_name(ChatFilter::Unread, None).as_deref(), Some("Unread"));
    assert_eq!(super::filter_empty_name(ChatFilter::Groups, None).as_deref(), Some("Groups"));
    assert_eq!(super::filter_empty_name(ChatFilter::Archived, None).as_deref(), Some("Archived"));
    assert_eq!(super::filter_empty_name(ChatFilter::Locked, None).as_deref(), Some("Locked chats"));
    // A label filter prints the label's own name, not the
    // All base it narrows: the owner's "Orderan baru" case.
    assert_eq!(
        super::filter_empty_name(ChatFilter::All, Some("Orderan baru")).as_deref(),
        Some("Orderan baru")
    );
    // The plain All list names no filter, so the caller
    // keeps the legacy label instead of a sentence.
    assert_eq!(super::filter_empty_name(ChatFilter::All, None), None);
}

/// The dropdown's icon choice follows the list kind
/// the sync carried, never the (renamable, localized)
/// name: the built-in lists wear their own glyphs and
/// everything else the tag.
#[test]
fn label_icon_follows_the_list_kind() {
    let icon = |list_type: Option<i32>| {
        super::label_icon(&backend::LiveLabel {
            id: "x".into(),
            name: "x".into(),
            color: 0,
            predefined_id: None,
            list_type,
        })
    };
    use crate::icons::Icon;
    assert_eq!(icon(Some(1)), Icon::Mail, "unread wears the mail");
    assert_eq!(icon(Some(2)), Icon::Group, "groups wear the people");
    assert_eq!(icon(Some(3)), Icon::Star, "favorites wear the star");
    assert_eq!(icon(Some(6)), Icon::Communities, "community wears its glyph");
    assert_eq!(icon(Some(10)), Icon::Channel, "channels wear the channel glyph");
    assert_eq!(icon(Some(12)), Icon::Archive, "archived wears the box");
    assert_eq!(icon(Some(13)), Icon::Lock, "locked wears the lock");
    assert_eq!(icon(Some(5)), Icon::Label, "custom lists wear the tag");
    assert_eq!(icon(Some(4)), Icon::Label, "predefined labels wear the tag");
    assert_eq!(icon(Some(7)), Icon::Label, "unnamed server kinds wear the tag");
    assert_eq!(icon(None), Icon::Label, "a kind that never arrived wears the tag");
}

/// The dropdown is the Lists door: custom lists only.
/// Built-in kinds (their chips already sit in the row)
/// and predefined business labels (the Labels panel's
/// own surface) never mix into this menu.
#[test]
fn dropdown_lists_custom_lists_only() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    for (id, name, list_type, predefined_id) in [
        ("b1", "BuiltinUnread", Some(1), None),
        ("b2", "BuiltinGroups", Some(2), None),
        ("b3", "PredefinedLead", Some(4), Some(11)),
        ("b4", "LegacyList", None, None),
    ] {
        app.panels.business.labels.push(backend::LiveLabel {
            id: id.into(),
            name: name.into(),
            color: 0,
            predefined_id,
            list_type,
        });
    }
    let mut frame = 0;
    let closed = settle(&mut app, &ctx, &mut frame, 4);
    let chevron = text_rect(&closed, "\u{e5cf}").expect("the chevron glyph paints");
    click(&mut app, &ctx, &mut frame, chevron.center());
    let open = settle(&mut app, &ctx, &mut frame, 2);
    let painted = texts(&open);
    let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
    assert!(has("ITK"), "custom lists list: {painted:?}");
    assert!(has("LegacyList"), "legacy kindless lists list: {painted:?}");
    assert!(!has("BuiltinUnread"), "built-in kinds stay out: {painted:?}");
    assert!(!has("BuiltinGroups"), "built-in kinds stay out: {painted:?}");
    assert!(!has("PredefinedLead"), "predefined labels stay out: {painted:?}");
}

/// The custom-list classification is the protocol's:
/// kind 5 and the legacy kindless shape are lists,
/// every other kind is not.
#[test]
fn custom_list_classification_follows_the_protocol() {
    let label = |list_type: Option<i32>, predefined_id: Option<i32>| backend::LiveLabel {
        id: "x".into(),
        name: "x".into(),
        color: 0,
        predefined_id,
        list_type,
    };
    assert!(super::is_custom_list(&label(Some(5), None)));
    assert!(super::is_custom_list(&label(None, None)));
    assert!(super::is_custom_list(&label(Some(0), None)));
    assert!(!super::is_custom_list(&label(None, Some(11))));
    assert!(!super::is_custom_list(&label(Some(4), Some(11))));
    assert!(!super::is_custom_list(&label(Some(1), None)));
    assert!(!super::is_custom_list(&label(Some(13), None)));
}

/// Every counted chip paints its live count, Favorites
/// included: the regression test for the row the owner
/// flagged, where Favorites painted bare while the
/// native row counts it.
#[test]
fn chips_paint_their_live_counts_including_favorites() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    let counts = super::roster_counts(&app.chatlist.chats);
    assert!(counts.unread > 0 && counts.favorites > 0 && counts.groups > 0);
    let mut frame = 0;
    let out = settle(&mut app, &ctx, &mut frame, 4);
    let painted = texts(&out);
    let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
    for (key, count) in [
        ("chats.filter_unread", counts.unread),
        ("chats.filter_favorites", counts.favorites),
        ("chats.filter_groups", counts.groups),
    ] {
        let expected =
            format!("{} {}", crate::i18n::t(key), core::filter::format_count(count as u64));
        assert!(has(&expected), "the chip paints {expected:?}: {painted:?}");
    }
    assert!(has("All"), "the All chip paints: {painted:?}");
}

/// The chevron is pressable and its dropdown is real:
/// it opens with the synced labels and their counts, a
/// label pick lands in the label filter, and the
/// new-list door opens the lists create page (lists
/// already exist here, so no intro dialog).
#[test]
fn chevron_opens_the_labels_dropdown_and_the_picks_land() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    let mut frame = 0;
    let out = settle(&mut app, &ctx, &mut frame, 4);
    let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
    click(&mut app, &ctx, &mut frame, chevron.center());
    let out = settle(&mut app, &ctx, &mut frame, 2);
    let painted = texts(&out);
    let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
    assert!(has("ITK"), "the dropdown lists ITK: {painted:?}");
    assert!(has("developer suko"), "the dropdown lists developer suko: {painted:?}");
    assert!(has("New list"), "the dropdown carries the new-list door: {painted:?}");

    let itk = text_rect(&out, "ITK").expect("the ITK row paints");
    click(&mut app, &ctx, &mut frame, itk.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(app.panels.business.label_filter.as_deref(), Some("l1"));
    assert_eq!(app.chatlist.filter, ChatFilter::All);

    let out = settle(&mut app, &ctx, &mut frame, 2);
    let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron still paints");
    click(&mut app, &ctx, &mut frame, chevron.center());
    let out = settle(&mut app, &ctx, &mut frame, 2);
    let new_list = text_rect(&out, "New list").expect("the new-list row paints");
    click(&mut app, &ctx, &mut frame, new_list.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert!(app.panels.business.lists_create.is_some(), "the create page opens over the list");
    assert!(!app.panels.business.lists_intro_open, "no intro while lists exist");
    assert!(app.panels.business.label_editor.is_none(), "the editor stays shut");
}

/// With no lists at all, the new-list door opens the
/// intro dialog first; Continue lands on the create
/// page.
#[test]
fn new_list_door_opens_the_intro_until_a_list_exists() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    app.panels.business.labels.clear();
    app.panels.business.chat_labels.clear();
    let mut frame = 0;
    let out = settle(&mut app, &ctx, &mut frame, 4);
    let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
    click(&mut app, &ctx, &mut frame, chevron.center());
    let out = settle(&mut app, &ctx, &mut frame, 2);
    let new_list = text_rect(&out, "New list").expect("the new-list row paints");
    click(&mut app, &ctx, &mut frame, new_list.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert!(app.panels.business.lists_intro_open, "the intro dialog opens");
    assert!(app.panels.business.lists_create.is_none(), "no draft behind the intro");

    let out = settle(&mut app, &ctx, &mut frame, 2);
    let painted = texts(&out);
    let has = |needle: &str| painted.iter().any(|text| text.contains(needle));
    assert!(has("Organize your chats with Lists"), "the intro heading paints: {painted:?}");
    let cont = text_rect(&out, "Continue").expect("the Continue pill paints");
    click(&mut app, &ctx, &mut frame, cont.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert!(!app.panels.business.lists_intro_open, "the intro closes");
    assert!(app.panels.business.lists_create.is_some(), "the create page opens");
}

/// Creating a list lands it in the real label store
/// through the editor's own save path, closes the
/// flow, and the new list then paints in the filter
/// dropdown. The create pill is inert while the name
/// is empty.
#[test]
fn creating_a_list_lands_it_in_the_store_and_the_dropdown() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    app.open_lists_create();
    assert!(app.panels.business.lists_create.is_some());
    let mut frame = 0;
    // Inert without a name: clicking the pill's text
    // creates nothing and keeps the page open.
    let out = settle(&mut app, &ctx, &mut frame, 3);
    let pill = text_rect(&out, "Create list").expect("the create pill paints");
    click(&mut app, &ctx, &mut frame, pill.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(app.panels.business.labels.len(), 2, "no list is created nameless");
    assert!(app.panels.business.lists_create.is_some(), "the page stays open");

    if let Some(draft) = &mut app.panels.business.lists_create {
        draft.name = "Keluarga".to_owned();
        let first = app.chatlist.chats.first().map(|c| c.id);
        draft.picked = first.into_iter().collect();
    }
    let out = settle(&mut app, &ctx, &mut frame, 2);
    let pill = text_rect(&out, "Create list").expect("the create pill still paints");
    click(&mut app, &ctx, &mut frame, pill.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert!(app.panels.business.lists_create.is_none(), "the flow closes");
    assert!(app.panels.business.label_editor.is_none(), "the borrowed editor is put away");
    let created = app
        .panels
        .business
        .labels
        .iter()
        .find(|l| l.name == "Keluarga")
        .expect("the list is in the store");
    assert!(!created.id.is_empty(), "the save path minted a real id");

    // And the dropdown now lists it.
    let out = settle(&mut app, &ctx, &mut frame, 3);
    let chevron = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
    click(&mut app, &ctx, &mut frame, chevron.center());
    let out = settle(&mut app, &ctx, &mut frame, 2);
    let painted = texts(&out);
    assert!(
        painted.iter().any(|text| text.contains("Keluarga")),
        "the dropdown lists the new list: {painted:?}"
    );
}

/// A locked chat never reaches the lists-create
/// roster: the picker paints titles with no
/// folder-code check, so locking must hide the row
/// even when the chat is not archived.
#[test]
fn lists_create_roster_excludes_locked_chats() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    for chat in &mut app.chatlist.chats {
        match chat.id {
            // A locked DM and a locked group: both stay
            // out even though neither is archived.
            2 | 6 => chat.locked = true,
            // An archived group stays out as before.
            3 => chat.archived = true,
            _ => {}
        }
    }
    let roster = super::lists_create_roster(&app.chatlist.chats);
    let ids: Vec<u64> = roster.iter().map(|(id, _, _)| *id).collect();
    assert!(!ids.contains(&2), "a locked DM stays out of the picker: {ids:?}");
    assert!(!ids.contains(&6), "a locked group stays out of the picker: {ids:?}");
    assert!(!ids.contains(&3), "an archived group stays out of the picker: {ids:?}");
    assert!(!ids.contains(&5), "a channel is never a list member: {ids:?}");
    assert!(ids.contains(&13), "an unlocked DM still offers itself: {ids:?}");
    assert!(ids.contains(&1), "an unlocked group still offers itself: {ids:?}");
    assert!(
        roster.iter().find(|(id, _, _)| *id == 1).is_some_and(|(_, _, group)| *group),
        "the group flag rides the roster row: {roster:?}"
    );
}

/// The whole filter row paints on ONE axis: every
/// chip shares its top and bottom with the labels
/// disc at the row's right end, so the chevron rides
/// the chips' center line (the owner's report: the
/// arrow sat above the labels). The regression shape:
/// the inner chip row once sized itself to the 20 pt
/// interact height and centered that shorter row
/// inside the 28 pt strip, which dropped the chips
/// 4 pt under the disc (chips y 112..140 against the
/// disc's 108..136 in this harness).
#[test]
fn chip_row_paints_on_the_disc_axis() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    let mut frame = 0;
    let out = settle(&mut app, &ctx, &mut frame, 4);
    let all = text_rect(&out, "All").expect("the All chip paints");
    let cy = all.center().y;
    let mut chips: Vec<egui::Rect> = Vec::new();
    let mut disc: Option<egui::Rect> = None;
    for clipped in &out.shapes {
        let r = clipped.shape.visual_bounding_rect();
        if (r.center().y - cy).abs() >= 20.0 || r.left() >= 460.0 {
            continue;
        }
        match &clipped.shape {
            // One chip paints two rects on the same bounds:
            // its fill and its inset outline ring.
            egui::Shape::Rect(_)
                if (r.height() - 28.0).abs() < 0.51 && r.width() > 30.0 && !chips.contains(&r) =>
            {
                chips.push(r)
            }
            egui::Shape::Circle(_) => disc = Some(r),
            _ => {}
        }
    }
    let disc = disc.expect("the labels disc paints");
    assert_eq!(chips.len(), 4, "four filter chips paint: {chips:?}");
    for chip in &chips {
        assert!(
            (chip.top() - disc.top()).abs() < 0.51,
            "chip {chip:?} shares the disc's top edge {disc:?}"
        );
        assert!(
            (chip.bottom() - disc.bottom()).abs() < 0.51,
            "chip {chip:?} shares the disc's bottom edge {disc:?}"
        );
    }
    let glyph = text_rect(&out, "\u{e5cf}").expect("the chevron glyph paints");
    assert!(
        (glyph.center().x - disc.center().x).abs() < 0.51,
        "the chevron centers horizontally in the disc: {glyph:?} vs {disc:?}"
    );
    assert!(
        (glyph.center().y - disc.center().y).abs() <= 1.0,
        "the chevron ink rides the disc axis: {glyph:?} vs {disc:?}"
    );
}

/// The chips are one mutually exclusive row: while a
/// custom list narrows the list, the Archived entry row
/// steps aside like it does under a built-in filter, and
/// picking a built-in chip leaves the list instead of
/// narrowing by both at once.
#[test]
fn builtin_chip_pick_leaves_the_custom_list() {
    let ctx = egui::Context::default();
    let mut app = demo_app(&ctx);
    app.chatlist.chats[0].archived = true;
    app.panels.business.label_filter = Some("l1".to_owned());
    let mut frame = 0;
    let out = settle(&mut app, &ctx, &mut frame, 4);
    let painted = texts(&out);
    assert!(
        !painted.iter().any(|text| text == "Archived"),
        "the Archived row steps aside under a custom list: {painted:?}"
    );
    let unread = text_rect(&out, "Unread").expect("the Unread chip paints");
    click(&mut app, &ctx, &mut frame, unread.center());
    run(&mut app, &ctx, &mut frame, Vec::new());
    assert_eq!(app.chatlist.filter, ChatFilter::Unread);
    assert!(app.panels.business.label_filter.is_none(), "the list filter is left behind");
}

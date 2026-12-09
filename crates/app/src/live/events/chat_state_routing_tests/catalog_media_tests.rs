// Chat-state routing tests: catalog and business media.

/// Label toggles whose dispatches fail apply
/// no association, on a chat or on a message.
#[test]
pub(super) fn label_toggles_wait_for_the_dispatch() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    seed_chat(&mut app, &tx, &ctx);
    let chat_id = jid_id(CHAT_JID);
    let mid = seed_open_message(&mut app, false);
    drop(cmd_rx);
    app.set_chat_label("lbl-1", chat_id, true);
    assert!(
        !app.panels.business.chat_labels.get(CHAT_JID).is_some_and(|set| set.contains("lbl-1")),
        "the chat label association waits for the dispatch"
    );
    app.set_message_label("lbl-1", chat_id, mid, true);
    assert!(
        app.panels.business.message_labels.values().all(|set| !set.contains("lbl-1")),
        "the message label association waits for the dispatch"
    );
}

/// A failed business-profile fetch is not
/// re-dispatched by the next ensure call, for a contact
/// profile or the account's own profile: the ensure
/// callers run every frame while their surfaces paint.
#[test]
pub(super) fn a_failed_business_profile_fetch_is_not_redispatched() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    app.ensure_business_profile(CHAT_JID);
    assert!(cmd_rx.try_recv().is_ok(), "control: the first ensure dispatches");
    app.apply_business_profile_fetch_failed(CHAT_JID.to_owned(), "boom".to_owned());
    app.ensure_business_profile(CHAT_JID);
    assert!(cmd_rx.try_recv().is_err(), "a failed fetch is not re-dispatched per frame");
    app.ensure_own_business_profile();
    assert!(cmd_rx.try_recv().is_ok(), "control: the own ensure dispatches");
    app.apply_own_business_fetch_failed("boom".to_owned());
    app.ensure_own_business_profile();
    assert!(cmd_rx.try_recv().is_err(), "a failed own fetch is not re-dispatched per frame");
}

/// The own business editor's per-field save, end to end
/// on a live session: the fetched profile seeds the
/// editor, each committed field dispatches
/// `UpdateOwnBusinessProfile` with exactly that field,
/// and the Saved answer closes the editor and re-reads
/// the profile.
#[test]
pub(super) fn own_business_editor_save_dispatches_update_with_the_edited_payload() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    let profile = backend::LiveBusinessProfile {
        description: "The account's own shop.".to_owned(),
        email: None,
        websites: Vec::new(),
        categories: vec![backend::LiveBusinessCategory {
            id: "cat-cafe".into(),
            name: "Cafe".into(),
        }],
        address: None,
        hours_timezone: None,
        hours: Vec::new(),
    };
    tx.send(BackendEvent::OwnBusinessProfileFetched { profile: Some(profile) }).unwrap();
    drain_all(&mut app, &ctx);
    let mut updates = Vec::new();
    let mut drain_updates = |cmd_rx: &std::sync::mpsc::Receiver<BackendCommand>| {
        while let Ok(command) = cmd_rx.try_recv() {
            if let BackendCommand::UpdateOwnBusinessProfile { update } = command {
                updates.push(update);
            }
        }
    };
    app.begin_own_business_field();
    {
        let form = app.panels.business.own_editor.as_mut().expect("the editor is open");
        form.description = "A new description.".to_owned();
    }
    app.commit_own_business_field(crate::state::OwnBusinessField::Description);
    assert!(app.panels.business.own_saving, "the save is in flight");
    drain_updates(&cmd_rx);
    assert_eq!(updates.len(), 1, "one field commit dispatches once");
    assert_eq!(updates[0].description, Some(Some("A new description.".to_owned())));
    assert_eq!(updates[0].email, None, "the uncommitted email stays out of the delta");
    assert_eq!(updates[0].websites, None, "the uncommitted websites stay out of the delta");
    assert_eq!(updates[0].address, None, "the untouched address stays out of the delta");
    assert_eq!(updates[0].categories, None, "the untouched categories stay out of the delta");
    assert_eq!(updates[0].hours, None, "the untouched hours stay out of the delta");
    tx.send(BackendEvent::OwnBusinessProfileSaved).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.panels.business.own_saving, "the saving flag clears on the answer");
    assert!(app.panels.business.own_editor.is_none(), "the editor closes on the answer");
    let mut saw_refetch = false;
    while let Ok(command) = cmd_rx.try_recv() {
        if matches!(command, BackendCommand::FetchOwnBusinessProfile) {
            saw_refetch = true;
        }
    }
    assert!(saw_refetch, "the saved answer re-reads the own profile");
}

/// The own business editor's name field, end to end on a
/// live session: committing the name dispatches
/// `UpdateOwnProfile` with only the name (never the
/// business delta), and the account read-back closes the
/// editor; an unchanged name sends nothing and an empty
/// name is refused in the editor without dispatching.
#[test]
pub(super) fn own_business_name_commit_sends_push_name_only() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    tx.send(own_profile("Shop Owner", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    let profile = backend::LiveBusinessProfile {
        description: "The account's own shop.".to_owned(),
        email: None,
        websites: Vec::new(),
        categories: Vec::new(),
        address: None,
        hours_timezone: None,
        hours: Vec::new(),
    };
    tx.send(BackendEvent::OwnBusinessProfileFetched { profile: Some(profile) }).unwrap();
    drain_all(&mut app, &ctx);
    // Drain any commands the fetches dispatched, so the
    // commit below is the only dispatch the test counts.
    while cmd_rx.try_recv().is_ok() {}
    app.begin_own_business_field();
    {
        let form = app.panels.business.own_editor.as_ref().expect("the editor is open");
        assert_eq!(form.name, "Shop Owner", "the name seeds from the account name");
    }
    // Unchanged: closes without sending anything.
    app.commit_own_business_field(crate::state::OwnBusinessField::Name);
    assert!(app.panels.business.own_editor.is_none(), "an unchanged name closes the editor");
    assert!(cmd_rx.try_recv().is_err(), "an unchanged name sends nothing");
    // Empty: refused in the editor, still nothing sent.
    app.begin_own_business_field();
    {
        let form = app.panels.business.own_editor.as_mut().expect("the editor is open");
        form.name = "   ".to_owned();
    }
    app.commit_own_business_field(crate::state::OwnBusinessField::Name);
    assert!(app.panels.business.own_editor.is_some(), "an empty name keeps the editor open");
    assert!(app.panels.business.own_save_failed.is_some(), "the refusal is shown in the editor");
    assert!(cmd_rx.try_recv().is_err(), "an empty name sends nothing");
    // Changed: one name-only push-name update.
    {
        let form = app.panels.business.own_editor.as_mut().expect("the editor is open");
        form.name = "Roast House".to_owned();
    }
    app.commit_own_business_field(crate::state::OwnBusinessField::Name);
    assert!(app.panels.business.own_saving, "the save is in flight");
    assert!(app.panels.business.own_name_saving, "the in-flight save is the name save");
    assert_eq!(
        cmd_rx.try_recv().unwrap(),
        BackendCommand::UpdateOwnProfile {
            name: Some("Roast House".to_owned()),
            about: None,
            about_emoji: None,
            about_expiry_secs: None,
            photo: None,
        },
        "the name commit sends only the push name"
    );
    assert!(cmd_rx.try_recv().is_err(), "one field commit dispatches once");
    // The account read-back closes the editor and clears
    // the flags; the personal form adopts the new name.
    tx.send(own_profile("Roast House", "Account about")).unwrap();
    drain_all(&mut app, &ctx);
    assert!(!app.panels.business.own_saving, "the saving flag clears on the answer");
    assert!(!app.panels.business.own_name_saving, "the name-save flag clears on the answer");
    assert!(app.panels.business.own_editor.is_none(), "the editor closes on the answer");
    assert_eq!(
        app.panels.my_profile.name, "Roast House",
        "the personal form adopts the new name"
    );
}

/// A first catalog page answered twice does
/// not duplicate its products.
#[test]
pub(super) fn a_duplicate_first_catalog_page_does_not_duplicate_products() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    let product = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![product.clone()], None);
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![product], None);
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert_eq!(state.products.len(), 1, "one first page lands once");
}

/// One catalog product for the detail tests: a name, a
/// description, a price with a sale price running, and no
/// image, so the detail paints from the wire fields only.
fn a_detail_product() -> backend::LiveProduct {
    backend::LiveProduct {
        id: "cold-brew".to_owned(),
        name: Some("Cold Brew Bottle 250ml".to_owned()),
        description: Some("Slow-steeped for 18 hours.".to_owned()),
        price_amount_1000: Some(35_000_000),
        sale_amount_1000: Some(28_000_000),
        price_currency: Some("IDR".to_owned()),
        availability: Some("IN_STOCK".to_owned()),
        hidden: false,
        image_url: None,
    }
}

/// The texts one catalog paint leaves behind, for the
/// detail assertions.
fn catalog_texts(app: &mut crate::state::App, ctx: &egui::Context) -> Vec<String> {
    let tokens = app.tokens();
    // Tall enough for the whole detail page: its 320px
    // image tile alone is most of a short screen, and
    // egui skips painting labels below the visible rect,
    // so a short screen would cull the retailer line.
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 900.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("catalog-detail-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        let mut commands: Vec<BackendCommand> = Vec::new();
        crate::profile::business::catalog_body(
            &mut root,
            tokens,
            &mut app.panels.business,
            CHAT_JID,
            BUSINESS_NAME,
            &mut commands,
        );
    });
    out.textures_delta.clear();
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

/// The product detail page paints the wire fields: the
/// name, the sale and regular prices, the description,
/// and the retailer line naming the business.
#[test]
pub(super) fn product_detail_paints_the_wire_fields() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.panels.business.product_detail = Some(crate::state::ProductDetail {
        jid: CHAT_JID.to_owned(),
        product: a_detail_product(),
    });
    let texts = catalog_texts(&mut app, &ctx);
    for want in [
        "Cold Brew Bottle 250ml",
        "IDR 28,000",
        "IDR 35,000",
        "Slow-steeped for 18 hours.",
        "Sold by Bumi Roast",
    ] {
        assert!(texts.iter().any(|t| t.contains(want)), "the detail paints {want}: {texts:?}");
    }
}

/// Clicking a catalog row opens that product's detail
/// page: the list gives way to the detail's retailer
/// line, which the list never paints.
#[test]
pub(super) fn clicking_a_catalog_row_opens_its_product_detail() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![a_detail_product()], None);
    let tokens = app.tokens();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 900.0));
    let mut frame = 0;
    let mut draw = |app: &mut crate::state::App, events: Vec<egui::Event>| {
        frame += 1;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("catalog-click-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            let mut commands: Vec<BackendCommand> = Vec::new();
            crate::profile::business::catalog_body(
                &mut root,
                tokens,
                &mut app.panels.business,
                CHAT_JID,
                BUSINESS_NAME,
                &mut commands,
            );
        });
        out.textures_delta.clear();
        out
    };
    draw(&mut app, Vec::new());
    let settled = draw(&mut app, Vec::new());
    // Click the product row's true centre: the centre of
    // its painted name text, found in the settle pass.
    let name_rect = settled
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g)
                if g.galley.job.text.contains("Cold Brew Bottle 250ml") =>
            {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the product name paints");
    let pos = name_rect.center();
    let btn = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut app, vec![egui::Event::PointerMoved(pos)]);
    draw(&mut app, vec![btn(true)]);
    draw(&mut app, vec![btn(false)]);
    let out = draw(&mut app, Vec::new());
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("Sold by Bumi Roast")),
        "the click opened the product detail: {texts:?}"
    );
    assert!(
        app.panels.business.product_detail.as_ref().is_some_and(|d| d.product.id == "cold-brew"),
        "the detail holds the clicked product"
    );
}

/// The detail page's back row returns to the catalog
/// list: the retailer line leaves with the detail.
#[test]
pub(super) fn product_detail_back_row_returns_to_the_catalog() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![a_detail_product()], None);
    app.panels.business.product_detail = Some(crate::state::ProductDetail {
        jid: CHAT_JID.to_owned(),
        product: a_detail_product(),
    });
    let texts = catalog_texts(&mut app, &ctx);
    assert!(
        texts.iter().any(|t| t.contains("Sold by Bumi Roast")),
        "control: the detail paints first: {texts:?}"
    );
    // The back row is the painted "Catalog" label; click
    // its centre the way the row test clicks a row.
    let tokens = app.tokens();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 900.0));
    let mut frame = 0;
    let mut draw = |app: &mut crate::state::App, events: Vec<egui::Event>| {
        frame += 1;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("catalog-back-root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            let mut commands: Vec<BackendCommand> = Vec::new();
            crate::profile::business::catalog_body(
                &mut root,
                tokens,
                &mut app.panels.business,
                CHAT_JID,
                BUSINESS_NAME,
                &mut commands,
            );
        });
        out.textures_delta.clear();
        out
    };
    draw(&mut app, Vec::new());
    let settled = draw(&mut app, Vec::new());
    let back_rect = settled
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) if g.galley.job.text == "Catalog" => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the detail's back row paints");
    let pos = back_rect.center();
    let btn = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut app, vec![egui::Event::PointerMoved(pos)]);
    draw(&mut app, vec![btn(true)]);
    draw(&mut app, vec![btn(false)]);
    let out = draw(&mut app, Vec::new());
    let texts: Vec<String> = out
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    assert!(
        texts.iter().all(|t| !t.contains("Sold by")),
        "the back row left the detail: {texts:?}"
    );
    assert!(
        app.panels.business.product_detail.is_none(),
        "the back row cleared the open detail"
    );
}

/// A later page's failure on a visibly empty
/// catalog (a hidden-only first page) keeps a retry
/// painted for the stranded cursor: the failed view's
/// retry re-asks that page in place.
#[test]
pub(super) fn a_failed_second_page_on_an_empty_catalog_keeps_its_load_more() {
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let hidden = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Hidden".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: true,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![hidden], Some("page-2".to_owned()));
    app.apply_catalog_fetch_failed(CHAT_JID.to_owned(), "boom".to_owned());
    assert!(
        app.panels.business.catalogs.get(CHAT_JID).is_some_and(|s| s.offers_next_page()),
        "control: the cursor survives"
    );
    let tokens = app.tokens();
    let mut commands: Vec<BackendCommand> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("catalog-158-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        crate::profile::business::catalog_body(
            &mut root,
            tokens,
            &mut app.panels.business,
            CHAT_JID,
            BUSINESS_NAME,
            &mut commands,
        );
    });
    out.textures_delta.clear();
    let retry = out.shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Text(t) => t.galley.job.text.contains("Retry"),
        _ => false,
    });
    assert!(retry, "the retry paints for the stranded cursor");
}

/// A catalog fetch whose dispatch fails
/// releases the loading flag the click armed, and the
/// failure lands as the catalog's failure text.
#[test]
pub(super) fn a_catalog_dispatch_failure_releases_the_loading_flag() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], Some("page-2".to_owned()));
    if let Some(state) = app.panels.business.catalogs.get_mut(CHAT_JID) {
        state.loading = true;
    }
    drop(cmd_rx);
    app.dispatch_dock_commands(vec![BackendCommand::FetchCatalog {
        chat_jid: CHAT_JID.to_owned(),
        after: Some("page-2".to_owned()),
    }]);
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert!(!state.loading, "the loading flag releases on dispatch failure");
    assert!(state.failed.is_some(), "the failure lands as the catalog's failure text");
}

/// Photo, sticker,
/// voice, video and poster fetches are armed Loading only
/// on dispatch and settled only by the session's outcome
/// events, so a fetch in flight when the session ends can
/// never settle, and every ensure_*_fetch early-returns on
/// the stranded entry. The Loading entries must go with
/// the session; a Failed entry is the retry gestures'
/// latch and stays.
#[test]
pub(super) fn media_fetches_in_flight_at_session_end_are_released_and_refetchable() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-2", BASE_TS + 1, false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(sticker_message("stk-1", false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-1", BASE_TS + 2))).unwrap();
    tx.send(BackendEvent::MessageUpsert(video_message("vid-1", BASE_TS + 3, false, false)))
        .unwrap();
    let mut poster = video_message("vid-p", BASE_TS + 4, false, false);
    poster.poster_ref = Some(backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    });
    tx.send(BackendEvent::MessageUpsert(poster)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let photo_mid = message_id(CHAT_JID, "ph-1");
    let failed_mid = message_id(CHAT_JID, "ph-2");
    let sticker_mid = message_id(CHAT_JID, "stk-1");
    let voice_mid = message_id(CHAT_JID, "vn-1");
    let video_mid = message_id(CHAT_JID, "vid-1");
    let poster_mid = message_id(CHAT_JID, "vid-p");
    // Session 1: one fetch of each kind leaves and stays
    // in flight; a second photo's fetch settles Failed.
    app.ensure_photo_fetch(photo_mid);
    app.ensure_sticker_fetch(sticker_mid);
    app.toggle_voice(voice_mid);
    app.ensure_video_fetch(video_mid, false);
    app.ensure_poster_fetch(poster_mid);
    app.ensure_photo_fetch(failed_mid);
    tx.send(BackendEvent::PhotoFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-2".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.media.photo_fetch.get(&photo_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the photo fetch is in flight"
    );
    assert_eq!(
        app.media.sticker_fetch.get(&sticker_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the sticker fetch is in flight"
    );
    assert_eq!(
        app.media.voice_fetch.get(&voice_mid),
        Some(&crate::state::VoiceFetchState::Loading),
        "control: the voice fetch is in flight"
    );
    assert_eq!(
        app.media.video_fetch.get(&video_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the video fetch is in flight"
    );
    assert_eq!(
        app.media.poster_fetch.get(&poster_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the poster fetch is in flight"
    );
    assert_eq!(
        app.media.photo_fetch.get(&failed_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "control: the second photo's fetch failed"
    );
    // The session ends with the five fetches unsettled:
    // their outcome events can never arrive now.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating asserts: no Loading entry survives
    // in any of the five maps, and the Failed latch is
    // untouched.
    assert!(
        !app.media.photo_fetch.contains_key(&photo_mid),
        "the ended session's photo Loading entry is released"
    );
    assert!(
        !app.media.sticker_fetch.contains_key(&sticker_mid),
        "the ended session's sticker Loading entry is released"
    );
    assert!(
        !app.media.voice_fetch.contains_key(&voice_mid),
        "the ended session's voice Loading entry is released"
    );
    assert!(
        !app.media.video_fetch.contains_key(&video_mid),
        "the ended session's video Loading entry is released"
    );
    assert!(
        !app.media.poster_fetch.contains_key(&poster_mid),
        "the ended session's poster Loading entry is released"
    );
    assert_eq!(
        app.media.photo_fetch.get(&failed_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a Failed entry is a retry latch and survives the boundary"
    );
    // Session 2 in the same app run: a fresh harness
    // session on the same app, the photo re-seeded under
    // its deterministic message id, and the fetch asks
    // again instead of early-returning on the stranded
    // entry.
    let (mut app2, tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    make_real(&mut app);
    tx2.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    app.ensure_photo_fetch(photo_mid);
    assert_eq!(
        app.media.photo_fetch.get(&photo_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "the next session's fetch arms Loading again"
    );
    let refetched = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchPhoto { ref message_id, .. } if message_id.as_str() == "ph-1")
    });
    assert!(refetched, "the next session re-dispatches the photo fetch");
}

/// Crash twin of the
/// session-end test above. A crash restart never
/// traverses end_live_session, so the five Loading
/// entries must be released at the crash boundary too;
/// a Failed entry stays.
#[test]
pub(super) fn media_fetches_in_flight_at_a_crash_are_released_and_refetchable() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-1", BASE_TS, false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(photo_message("ph-2", BASE_TS + 1, false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(sticker_message("stk-1", false))).unwrap();
    tx.send(BackendEvent::MessageUpsert(voice_message("vn-1", BASE_TS + 2))).unwrap();
    tx.send(BackendEvent::MessageUpsert(video_message("vid-1", BASE_TS + 3, false, false)))
        .unwrap();
    let mut poster = video_message("vid-p", BASE_TS + 4, false, false);
    poster.poster_ref = Some(backend::PosterRef {
        direct_path: "/v/t62.7118-24/poster.enc".to_owned(),
        media_key: vec![7u8; 32],
        file_sha256: vec![11u8; 32],
        file_enc_sha256: vec![12u8; 32],
    });
    tx.send(BackendEvent::MessageUpsert(poster)).unwrap();
    drain_all(&mut app, &ctx);
    app.chatlist.selected_chat = jid_id(CHAT_JID);
    let photo_mid = message_id(CHAT_JID, "ph-1");
    let failed_mid = message_id(CHAT_JID, "ph-2");
    let sticker_mid = message_id(CHAT_JID, "stk-1");
    let voice_mid = message_id(CHAT_JID, "vn-1");
    let video_mid = message_id(CHAT_JID, "vid-1");
    let poster_mid = message_id(CHAT_JID, "vid-p");
    app.ensure_photo_fetch(photo_mid);
    app.ensure_sticker_fetch(sticker_mid);
    app.toggle_voice(voice_mid);
    app.ensure_video_fetch(video_mid, false);
    app.ensure_poster_fetch(poster_mid);
    app.ensure_photo_fetch(failed_mid);
    tx.send(BackendEvent::PhotoFetchFailed {
        chat_jid: CHAT_JID.to_owned(),
        message_id: "ph-2".to_owned(),
        message: "Download failed.".to_owned(),
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.media.photo_fetch.get(&photo_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the photo fetch is in flight"
    );
    assert_eq!(
        app.media.sticker_fetch.get(&sticker_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the sticker fetch is in flight"
    );
    assert_eq!(
        app.media.voice_fetch.get(&voice_mid),
        Some(&crate::state::VoiceFetchState::Loading),
        "control: the voice fetch is in flight"
    );
    assert_eq!(
        app.media.video_fetch.get(&video_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the video fetch is in flight"
    );
    assert_eq!(
        app.media.poster_fetch.get(&poster_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "control: the poster fetch is in flight"
    );
    assert_eq!(
        app.media.photo_fetch.get(&failed_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "control: the second photo's fetch failed"
    );
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    assert!(
        !app.media.photo_fetch.contains_key(&photo_mid),
        "the crashed run's photo Loading entry is released"
    );
    assert!(
        !app.media.sticker_fetch.contains_key(&sticker_mid),
        "the crashed run's sticker Loading entry is released"
    );
    assert!(
        !app.media.voice_fetch.contains_key(&voice_mid),
        "the crashed run's voice Loading entry is released"
    );
    assert!(
        !app.media.video_fetch.contains_key(&video_mid),
        "the crashed run's video Loading entry is released"
    );
    assert!(
        !app.media.poster_fetch.contains_key(&poster_mid),
        "the crashed run's poster Loading entry is released"
    );
    assert_eq!(
        app.media.photo_fetch.get(&failed_mid),
        Some(&crate::state::PhotoFetchState::Failed),
        "a Failed entry is a retry latch and survives the boundary"
    );
    while cmd_rx.try_recv().is_ok() {}
    app.ensure_photo_fetch(photo_mid);
    assert_eq!(
        app.media.photo_fetch.get(&photo_mid),
        Some(&crate::state::PhotoFetchState::Loading),
        "the restarted run's fetch arms Loading again"
    );
    let refetched = std::iter::from_fn(|| cmd_rx.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchPhoto { ref message_id, .. } if message_id.as_str() == "ph-1")
    });
    assert!(refetched, "the restarted run re-dispatches the photo fetch");
}

/// A synced sticker's
/// by-reference fetch is armed in the picker's in-flight
/// set on dispatch and removed only by the ended
/// session's StickerRefBytes / StickerRefFetchFailed
/// arms, and the picker's row queues a fetch only for a
/// hash outside that set. Unlike the five media fetch
/// maps released, end_live_session never clears
/// this set, so a hash in flight at logout is never
/// re-asked in the next session.
#[test]
pub(super) fn a_synced_sticker_fetch_in_flight_at_session_end_is_reasked_in_the_next_session() {
    let (mut app, _tx, _ctx, _cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    // Session 1: the fetch leaves and stays in flight,
    // staged exactly as the picker stages it after a
    // successful FetchStickerByRef dispatch: the hash
    // sits in the in-flight set with no texture, no
    // bytes and no failure entry.
    app.conversation.picker.synced_sticker_fetching.insert("a22-sticker-hash".to_owned());
    assert!(
        app.conversation.picker.synced_sticker_fetching.contains("a22-sticker-hash"),
        "control: the set contains the hash"
    );
    // The session ends with the fetch unsettled: its
    // outcome events can never arrive now.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating assert: the in-flight set goes with
    // the session, as the five media fetch maps do.
    assert!(
        app.conversation.picker.synced_sticker_fetching.is_empty(),
        "the ended session's synced sticker fetch mark is released"
    );
    // Session 2 in the same app run: a fresh harness
    // session on the same app, and the picker's fetch
    // guard passes for the hash again (no texture, no
    // bytes, not in flight, not failed), so its tile
    // re-asks instead of resting on the stranded mark.
    let (mut app2, _tx2, _ctx2, _cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    assert!(
        app.conversation.picker.synced_sticker_textures.get("a22-sticker-hash").is_none()
            && !app.conversation.picker.synced_sticker_bytes.contains_key("a22-sticker-hash")
            && !app.conversation.picker.synced_sticker_fetching.contains("a22-sticker-hash")
            && !app.conversation.picker.synced_sticker_failed.contains("a22-sticker-hash"),
        "the next session's picker guard re-asks for the hash"
    );
}

/// Crash twin of the
/// session-end test above.
#[test]
pub(super) fn a_synced_sticker_fetch_in_flight_at_a_crash_is_reasked_in_the_restarted_run() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    make_real(&mut app);
    app.conversation.picker.synced_sticker_fetching.insert("a22-sticker-hash".to_owned());
    assert!(
        app.conversation.picker.synced_sticker_fetching.contains("a22-sticker-hash"),
        "control: the set contains the hash"
    );
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    assert!(
        app.conversation.picker.synced_sticker_fetching.is_empty(),
        "the crashed run's synced sticker fetch mark is released"
    );
    assert!(
        app.conversation.picker.synced_sticker_textures.get("a22-sticker-hash").is_none()
            && !app.conversation.picker.synced_sticker_bytes.contains_key("a22-sticker-hash")
            && !app.conversation.picker.synced_sticker_fetching.contains("a22-sticker-hash")
            && !app.conversation.picker.synced_sticker_failed.contains("a22-sticker-hash"),
        "the restarted run's picker guard re-asks for the hash"
    );
}

/// The
/// profile fetching marks are armed only on a dispatched
/// FetchBusinessProfile / FetchOwnBusinessProfile and
/// removed only in the fetched and failed arms, and both
/// ensure fns gate on them every frame. A mark stranded
/// by a session that ends mid-fetch must release at the
/// boundary; the failure latches are not touched here.
#[test]
pub(super) fn business_profile_fetches_in_flight_at_session_end_are_released_and_refetchable() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    // Session 1: both profile fetches leave and stay in
    // flight; another chat's recorded failure latched
    // earlier and is staged as the preservation control.
    app.ensure_business_profile(CHAT_JID);
    app.ensure_own_business_profile();
    app.panels
        .business
        .profiles_failed
        .insert("other@s.whatsapp.net".to_owned(), "boom".to_owned());
    let mut saw_profile = false;
    let mut saw_own = false;
    while let Ok(command) = cmd_rx.try_recv() {
        match command {
            BackendCommand::FetchBusinessProfile { .. } => saw_profile = true,
            BackendCommand::FetchOwnBusinessProfile => saw_own = true,
            _ => {}
        }
    }
    assert!(saw_profile, "control: the profile fetch left");
    assert!(saw_own, "control: the own profile fetch left");
    assert!(
        app.panels.business.profile_fetching.contains(CHAT_JID),
        "control: the dispatched fetch arms the fetching mark"
    );
    assert!(app.panels.business.own_profile_fetching, "control: the own fetching flag is armed");
    // The session ends with both fetches unsettled.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating asserts: both marks are released,
    // and the unrelated failure latch is untouched.
    assert!(
        app.panels.business.profile_fetching.is_empty(),
        "the ended session's fetching marks are released"
    );
    assert!(
        !app.panels.business.own_profile_fetching,
        "the ended session's own fetching flag clears"
    );
    assert_eq!(
        app.panels.business.profiles_failed.get("other@s.whatsapp.net").map(String::as_str),
        Some("boom"),
        "a recorded failure latch survives the boundary"
    );
    // Session 2 in the same app run: both ensures ask
    // again instead of gating on the stranded marks.
    let (mut app2, _tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    app.ensure_business_profile(CHAT_JID);
    app.ensure_own_business_profile();
    let mut saw_profile = false;
    let mut saw_own = false;
    while let Ok(command) = cmd_rx2.try_recv() {
        match command {
            BackendCommand::FetchBusinessProfile { .. } => saw_profile = true,
            BackendCommand::FetchOwnBusinessProfile => saw_own = true,
            _ => {}
        }
    }
    assert!(saw_profile, "the next session re-dispatches the profile fetch");
    assert!(saw_own, "the next session re-dispatches the own profile fetch");
}

/// Crash twin of the
/// session-end test above.
#[test]
pub(super) fn business_profile_fetches_in_flight_at_a_crash_are_released_and_refetchable() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.ensure_business_profile(CHAT_JID);
    app.ensure_own_business_profile();
    app.panels
        .business
        .profiles_failed
        .insert("other@s.whatsapp.net".to_owned(), "boom".to_owned());
    let mut saw_profile = false;
    let mut saw_own = false;
    while let Ok(command) = cmd_rx.try_recv() {
        match command {
            BackendCommand::FetchBusinessProfile { .. } => saw_profile = true,
            BackendCommand::FetchOwnBusinessProfile => saw_own = true,
            _ => {}
        }
    }
    assert!(saw_profile, "control: the profile fetch left");
    assert!(saw_own, "control: the own profile fetch left");
    assert!(
        app.panels.business.profile_fetching.contains(CHAT_JID),
        "control: the dispatched fetch arms the fetching mark"
    );
    assert!(app.panels.business.own_profile_fetching, "control: the own fetching flag is armed");
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    assert!(
        app.panels.business.profile_fetching.is_empty(),
        "the crashed run's fetching marks are released"
    );
    assert!(
        !app.panels.business.own_profile_fetching,
        "the crashed run's own fetching flag clears"
    );
    assert_eq!(
        app.panels.business.profiles_failed.get("other@s.whatsapp.net").map(String::as_str),
        Some("boom"),
        "a recorded failure latch survives the boundary"
    );
    app.ensure_business_profile(CHAT_JID);
    app.ensure_own_business_profile();
    let mut saw_profile = false;
    let mut saw_own = false;
    while let Ok(command) = cmd_rx.try_recv() {
        match command {
            BackendCommand::FetchBusinessProfile { .. } => saw_profile = true,
            BackendCommand::FetchOwnBusinessProfile => saw_own = true,
            _ => {}
        }
    }
    assert!(saw_profile, "the restarted run re-dispatches the profile fetch");
    assert!(saw_own, "the restarted run re-dispatches the own profile fetch");
}

/// A catalog page
/// fetch in flight when the session ends can never land
/// its fetched or failed arm, so the loading flag must
/// release at the boundary, leaving the loaded pages, the
/// cursor and any recorded failure as they were: a
/// surviving cursor then offers its page again through
/// the load-more row, which gates on the flag. A product
/// image in flight gets the media rule: its Loading entry
/// goes so the catalog paint can ask again, and a Failed
/// entry stays.
#[test]
pub(super) fn catalog_and_product_image_loads_in_flight_at_session_end_are_released() {
    const OTHER_JID: &str = "555@s.whatsapp.net";
    const IMAGE_URL: &str = "https://example.test/p1.jpg";
    const FAILED_URL: &str = "https://example.test/p2.jpg";
    let (mut app, _tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: Some(IMAGE_URL.to_owned()),
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], Some("page-2".to_owned()));
    // The catalog paint arms the product image's Loading
    // state and queues its fetch, which never leaves in
    // this test: the fetch is in flight at the boundary.
    let tokens = app.tokens();
    let mut commands: Vec<BackendCommand> = Vec::new();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("catalog-session-end-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        crate::profile::business::catalog_body(
            &mut root,
            tokens,
            &mut app.panels.business,
            CHAT_JID,
            BUSINESS_NAME,
            &mut commands,
        );
    });
    out.textures_delta.clear();
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchProductImage { url } if url == IMAGE_URL
        )),
        "control: the paint queues the product image fetch"
    );
    assert!(
        matches!(
            app.panels.business.product_images.get(IMAGE_URL),
            Some(crate::state::ProductImageState::Loading)
        ),
        "control: the paint arms the image's Loading state"
    );
    // A second image's fetch settles Failed through its
    // real outcome arm: the preservation control.
    app.apply_product_image_fetch_failed(FAILED_URL.to_owned());
    // The next page's fetch leaves and stays in flight
    // (the load-more row's own staging, as in the
    // dispatch-failure test above), and another business's
    // first page is in flight in the opener's entry shape.
    if let Some(state) = app.panels.business.catalogs.get_mut(CHAT_JID) {
        state.loading = true;
    }
    app.panels.business.catalogs.insert(
        OTHER_JID.to_owned(),
        crate::state::CatalogState {
            products: Vec::new(),
            after: None,
            loading: true,
            failed: None,
            collections: None,
            collections_failed: None,
            collections_loading: false,
            landed: false,
        },
    );
    // The session ends with both page fetches and the
    // product image fetch unsettled.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Discriminating asserts: both loading flags release,
    // the landed page and its cursor survive, and the
    // image's Loading entry is gone while Failed stays.
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert!(!state.loading, "the ended session's catalog loading flag is released");
    assert_eq!(state.products.len(), 1, "the loaded page survives the boundary");
    assert_eq!(state.after.as_deref(), Some("page-2"), "the cursor survives the boundary");
    assert!(state.offers_next_page(), "the surviving cursor offers its page again");
    let other = app.panels.business.catalogs.get(OTHER_JID).expect("the other catalog exists");
    assert!(!other.loading, "the other catalog's loading flag is released too");
    assert!(
        other.fetch_plan().0,
        "the other catalog's first page never landed, so a reopen asks for it again \
             instead of reading the entry as a landed empty catalog"
    );
    assert!(
        !app.panels.business.product_images.contains_key(IMAGE_URL),
        "the ended session's product image Loading entry is released"
    );
    assert!(
        matches!(
            app.panels.business.product_images.get(FAILED_URL),
            Some(crate::state::ProductImageState::Failed)
        ),
        "a Failed product image entry survives the boundary"
    );
    // Session 2 in the same app run: the catalog paint
    // asks for the released image again instead of
    // early-returning on the stranded entry.
    let (mut app2, _tx2, _ctx2, _cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    let tokens = app.tokens();
    let mut commands: Vec<BackendCommand> = Vec::new();
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("catalog-session-end-root-2"),
            egui::UiBuilder::new().max_rect(screen),
        );
        crate::profile::business::catalog_body(
            &mut root,
            tokens,
            &mut app.panels.business,
            CHAT_JID,
            BUSINESS_NAME,
            &mut commands,
        );
    });
    out.textures_delta.clear();
    assert!(
        commands.iter().any(|cmd| matches!(
            cmd,
            BackendCommand::FetchProductImage { url } if url == IMAGE_URL
        )),
        "the next session's paint re-queues the product image fetch"
    );
    assert!(
        matches!(
            app.panels.business.product_images.get(IMAGE_URL),
            Some(crate::state::ProductImageState::Loading)
        ),
        "the re-queued fetch arms Loading again"
    );
}

/// A collections fetch in flight
/// at session end strands collections forever when the
/// catalog page itself landed. fetch_plan gates the
/// collections leg on a recorded failure and there is no
/// in-flight flag for collections, so a state whose page
/// landed while its collections answer was still in
/// flight (collections None while collections_loading is set)
/// is left by end_live_session planning (false, false)
/// on reopen, and the leg is never re-asked.
#[test]
pub(super) fn a_collections_fetch_in_flight_at_session_end_is_reasked_on_reopen() {
    let (mut app, _tx, _ctx, cmd_rx, _data_dir_guard) = live_app();
    // Session 1: opening the catalog for a chat with no
    // entry dispatches the page and collections fetches
    // together (the opener's missing-entry plan, in its
    // own order), through the dock dispatch machinery.
    app.dispatch_dock_commands(vec![
        BackendCommand::FetchCollections { chat_jid: CHAT_JID.to_owned() },
        BackendCommand::FetchCatalog { chat_jid: CHAT_JID.to_owned(), after: None },
    ]);
    let saw_collections = std::iter::from_fn(|| cmd_rx.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchCollections { ref chat_jid } if chat_jid == CHAT_JID)
    });
    assert!(saw_collections, "control: the collections fetch left");
    // Only the catalog page lands, with one visible
    // product; no collections answer is ever delivered,
    // so the dispatched collections fetch is still in
    // flight when the session ends.
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], None);
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert_eq!(state.products.len(), 1, "control: the catalog page landed");
    assert!(state.collections.is_none(), "control: no collections answer landed");
    assert!(state.collections_loading, "control: the collections fetch is still in flight");
    // The session ends with the collections fetch
    // unsettled: its answer can never arrive now.
    app.end_live_session();
    assert!(app.session.live.is_none(), "control: the session is gone");
    // Session 2 in the same app run: a fresh harness
    // session on the same app, exactly as the shipped
    // session-end tests install it.
    let (mut app2, _tx2, _ctx2, cmd_rx2, _data_dir_guard) = live_app();
    app.session.live = app2.session.live.take();
    // Reopen leg: the opener follows the state's fetch
    // plan, queueing a collections command only when the
    // plan's collections leg is set.
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    let plan = state.fetch_plan();
    let (fetch_catalog, fetch_collections) = plan;
    let mut commands: Vec<BackendCommand> = Vec::new();
    if fetch_collections {
        commands.push(BackendCommand::FetchCollections { chat_jid: CHAT_JID.to_owned() });
    }
    if fetch_catalog {
        commands.push(BackendCommand::FetchCatalog { chat_jid: CHAT_JID.to_owned(), after: None });
    }
    app.dispatch_dock_commands(commands);
    let reasked = std::iter::from_fn(|| cmd_rx2.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchCollections { ref chat_jid } if chat_jid == CHAT_JID)
    });
    assert!(
        plan == (false, true) || reasked,
        "a collections fetch in flight at session end is re-asked on reopen: fetch_plan is {:?} and no FetchCollections command was queued",
        plan
    );
}

/// Crash twin of the
/// session-end test above.
#[test]
pub(super) fn a_collections_fetch_in_flight_at_a_crash_is_reasked_in_the_restarted_run() {
    let (mut app, tx, ctx, cmd_rx, _data_dir_guard) = live_app();
    app.dispatch_dock_commands(vec![
        BackendCommand::FetchCollections { chat_jid: CHAT_JID.to_owned() },
        BackendCommand::FetchCatalog { chat_jid: CHAT_JID.to_owned(), after: None },
    ]);
    let saw_collections = std::iter::from_fn(|| cmd_rx.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchCollections { ref chat_jid } if chat_jid == CHAT_JID)
    });
    assert!(saw_collections, "control: the collections fetch left");
    let visible = backend::LiveProduct {
        id: "p1".to_owned(),
        name: Some("Thing".to_owned()),
        description: None,
        price_amount_1000: None,
        sale_amount_1000: None,
        price_currency: None,
        availability: None,
        hidden: false,
        image_url: None,
    };
    app.apply_catalog_fetched(CHAT_JID.to_owned(), vec![visible], None);
    // A page fetch is also in flight at the crash, staged
    // as the load-more row stages it in the shipped
    // catalog test.
    if let Some(state) = app.panels.business.catalogs.get_mut(CHAT_JID) {
        state.loading = true;
    }
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert_eq!(state.products.len(), 1, "control: the catalog page landed");
    assert!(state.collections.is_none(), "control: no collections answer landed");
    assert!(state.collections_loading, "control: the collections fetch is in flight");
    assert!(state.loading, "control: the catalog page fetch is in flight");
    tx.send(BackendEvent::Crashed { summary: "boom".to_owned(), restarted: true }).unwrap();
    drain_all(&mut app, &ctx);
    assert!(app.session.live.is_some(), "control: the session survives the crash restart");
    let state = app.panels.business.catalogs.get(CHAT_JID).expect("the catalog state exists");
    assert!(!state.loading, "the crashed run's catalog loading flag is released");
    assert!(!state.collections_loading, "the crashed run's collections loading flag is released");
    let plan = state.fetch_plan();
    assert_eq!(plan, (false, true), "the restarted run's plan re-asks the collections fetch");
    let (fetch_catalog, fetch_collections) = plan;
    let mut commands: Vec<BackendCommand> = Vec::new();
    if fetch_collections {
        commands.push(BackendCommand::FetchCollections { chat_jid: CHAT_JID.to_owned() });
    }
    if fetch_catalog {
        commands.push(BackendCommand::FetchCatalog { chat_jid: CHAT_JID.to_owned(), after: None });
    }
    app.dispatch_dock_commands(commands);
    let reasked = std::iter::from_fn(|| cmd_rx.try_recv().ok()).any(|command| {
        matches!(command, BackendCommand::FetchCollections { ref chat_jid } if chat_jid == CHAT_JID)
    });
    assert!(reasked, "the restarted run re-dispatches the collections fetch");
}


/// The business category directory's answers are
/// claimed by the dispatch: a fetched directory and a
/// fetch failure both go through `apply_event` (via the
/// harness drain) instead of falling through every
/// dispatch leg into the unhandled tripwire.
#[test]
pub(super) fn business_categories_answers_are_handled_by_the_dispatch() {
    let (mut app, tx, ctx, _cmd_rx, _data_dir_guard) = live_app();
    tx.send(BackendEvent::BusinessCategoriesFetched {
        categories: vec![
            backend::LiveBusinessCategory { id: "cat-cafe".into(), name: "Cafe".into() },
            backend::LiveBusinessCategory { id: "cat-bakery".into(), name: "Bakery".into() },
        ],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.business.business_categories,
        Some(vec![
            backend::LiveBusinessCategory { id: "cat-cafe".into(), name: "Cafe".into() },
            backend::LiveBusinessCategory { id: "cat-bakery".into(), name: "Bakery".into() },
        ]),
        "the fetched directory is stored in the business panel state"
    );
    assert_eq!(
        app.panels.business.business_categories_failed, None,
        "a landed fetch records no failure"
    );
    tx.send(BackendEvent::BusinessCategoriesFetchFailed { message: "boom".to_owned() }).unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.business.business_categories_failed.as_deref(),
        Some("boom"),
        "the failure is recorded in the business panel state"
    );
    assert_eq!(
        app.panels.business.business_categories.as_ref().map(Vec::len),
        Some(2),
        "a failed refresh keeps the directory fetched earlier"
    );
    // A later landed fetch replaces the directory whole
    // and clears the recorded failure.
    tx.send(BackendEvent::BusinessCategoriesFetched {
        categories: vec![backend::LiveBusinessCategory {
            id: "cat-cafe".into(),
            name: "Cafe".into(),
        }],
    })
    .unwrap();
    drain_all(&mut app, &ctx);
    assert_eq!(
        app.panels.business.business_categories.as_ref().map(Vec::len),
        Some(1),
        "the next landed directory replaces the stored one"
    );
    assert_eq!(
        app.panels.business.business_categories_failed, None,
        "a landed fetch clears the recorded failure"
    );
}

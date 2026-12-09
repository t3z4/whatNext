use super::*;

type ProfileDraw<'a> =
    dyn FnMut(&mut MyProfileState, Vec<egui::Event>) -> (egui::FullOutput, MyProfileIntents) + 'a;

fn account() -> AccountProfile {
    AccountProfile {
        name: "Account Name".to_owned(),
        jid: String::new(),
        lid: String::new(),
        about: "Account about".to_owned(),
        photo: None,
        username: None,
    }
}

fn state_with_account() -> MyProfileState {
    let mut state = MyProfileState::default();
    state.adopt_account(account());
    state
}

/// A tiny valid PNG, produced by the image crate itself.
fn tiny_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(8, 4, image::Rgba([10, 20, 30, 255]));
    let mut out = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut out),
        img.as_raw(),
        8,
        4,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
    out
}

#[test]
fn adopt_account_seeds_the_buffers_and_clears_pending_photo_changes() {
    let mut state = MyProfileState {
        picked_photo: Some(vec![1, 2, 3]),
        photo_removed: true,
        ..Default::default()
    };
    state.adopt_account(account());
    assert_eq!(state.name, "Account Name");
    assert_eq!(state.about, "Account about");
    assert!(state.picked_photo.is_none());
    assert!(!state.photo_removed);
    assert!(!state.live_dirty(), "a fresh read-back is clean by definition");
}

#[test]
fn pending_update_carries_only_the_changed_fields() {
    let mut state = state_with_account();
    assert_eq!(state.pending_update().unwrap(), None, "no edits, no update");

    state.about = "  New about  ".to_owned();
    let update = state.pending_update().unwrap().expect("an update");
    assert_eq!(update.name, None);
    assert_eq!(update.about.as_deref(), Some("New about"), "values are trimmed");
    assert_eq!(update.photo, None);

    state.name = "Renamed".to_owned();
    state.about = "Account about".to_owned();
    let update = state.pending_update().unwrap().expect("an update");
    assert_eq!(update.name.as_deref(), Some("Renamed"));
    assert_eq!(update.about, None, "reverting a field drops it from the update");
}

#[test]
fn pending_update_clears_the_about_with_an_empty_string() {
    let mut state = state_with_account();
    state.about = String::new();
    let update = state.pending_update().unwrap().expect("an update");
    assert_eq!(update.about.as_deref(), Some(""));
}

#[test]
fn pending_update_removes_and_sets_the_photo() {
    let mut state = state_with_account();
    state.account.as_mut().unwrap().photo = Some(vec![9, 9, 9]);
    state.photo_removed = true;
    let update = state.pending_update().unwrap().expect("an update");
    assert_eq!(update.photo, Some(None), "removal is Some(None)");

    let mut state = state_with_account();
    state.picked_photo = Some(tiny_png());
    let update = state.pending_update().unwrap().expect("an update");
    let jpeg = update.photo.expect("a photo change").expect("a set, not a removal");
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8], "the pick is converted to JPEG");
}

#[test]
fn prepare_profile_jpeg_crops_to_a_square_and_caps_the_size() {
    let big = image::RgbaImage::from_pixel(900, 300, image::Rgba([1, 2, 3, 255]));
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        big.as_raw(),
        900,
        300,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
    let jpeg = prepare_profile_jpeg(&png).unwrap();
    let decoded = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (300, 300), "center square crop");

    let huge = image::RgbaImage::from_pixel(900, 900, image::Rgba([1, 2, 3, 255]));
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        huge.as_raw(),
        900,
        900,
        image::ExtendedColorType::Rgba8,
    )
    .unwrap();
    let jpeg = prepare_profile_jpeg(&png).unwrap();
    let decoded = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (640, 640), "capped at 640");
}

#[test]
fn prepare_profile_jpeg_rejects_undecodable_bytes() {
    assert!(prepare_profile_jpeg(b"not an image").is_err());
    assert!(prepare_profile_jpeg(&[]).is_err());
}

/// At the 320x480 minimum window the About dialog must
/// end inside the hosting surface, not past it. Harness:
/// fonts installed, a 320x480 screen, the state seeded
/// with an account and the dialog seed; the counter is
/// located in the painted output.
#[test]
fn about_dialog_fits_the_minimum_window_panel() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = Tokens::dark();
    let mut state = state_with_account();
    state.about_dialog_seed = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(320.0, 480.0));
    let mut frame = 0u32;
    let mut out = None;
    for _ in 0..4 {
        frame += 1;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            ..Default::default()
        };
        let mut frame_out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                draw_my_profile_body(
                    ui,
                    t,
                    &mut state,
                    MyProfileMode::Demo,
                    MyProfileRows::default(),
                    None,
                );
            });
        });
        frame_out.textures_delta.clear();
        out = Some(frame_out);
    }
    let out = out.unwrap();
    let counter = out
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) if g.galley.job.text.ends_with("/50") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the open About dialog paints its counter");
    assert!(
        counter.right() <= 320.5,
        "the dialog counter {counter:?} ends past the 320-wide surface's right edge"
    );
    assert!(counter.left() >= -0.5, "the dialog counter {counter:?} starts offscreen");
}

/// A click on the About row opens the About dialog:
/// after the click pass, the next pass paints the
/// dialog's preset list and counter. Raw pointer events
/// through the real body draw on a root Ui.
#[test]
fn row_click_opens_the_about_dialog() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = Tokens::dark();
    let mut state = state_with_account();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(532.0, 800.0));
    let mut frame = 0u32;
    let mut draw = |state: &mut MyProfileState, events: Vec<egui::Event>| {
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
                egui::Id::unique("my_profile_click_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            draw_my_profile_body(
                &mut root,
                t,
                state,
                MyProfileMode::Demo,
                MyProfileRows::default(),
                None,
            );
        });
        out.textures_delta.clear();
        out
    };
    draw(&mut state, Vec::new());
    let settled = draw(&mut state, Vec::new());
    // Click the About row's true centre: the centre of
    // its painted value text, found in the settle pass.
    let value_rect = settled
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) if g.galley.job.text.contains("Account about") => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .expect("the About value paints");
    let pos = value_rect.center();
    let btn = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut state, vec![egui::Event::PointerMoved(pos)]);
    draw(&mut state, vec![btn(true)]);
    draw(&mut state, vec![btn(false)]);
    let out = draw(&mut state, Vec::new());
    let texts: Vec<&str> = out
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"Available to chat"), "the dialog presets paint: {texts:?}");
    assert!(texts.iter().any(|t| t.ends_with("/50")), "the counter paints: {texts:?}");
}

/// The reserved username row follows the Phone row's
/// rule: it paints, with its label, only when the draw
/// was given a username, and paints nothing at all (no
/// empty or placeholder row) when it was not.
#[test]
fn username_row_paints_only_when_a_username_is_supplied() {
    let t = Tokens::dark();
    let draw_texts = |username: Option<&str>| -> Vec<String> {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut state = state_with_account();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(532.0, 800.0));
        let mut out = None;
        for frame in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(frame) * 0.05),
                ..Default::default()
            };
            let mut frame_out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    draw_my_profile_body(
                        ui,
                        t,
                        &mut state,
                        MyProfileMode::Demo,
                        MyProfileRows { username, ..Default::default() },
                        None,
                    );
                });
            });
            frame_out.textures_delta.clear();
            out = Some(frame_out);
        }
        out.unwrap()
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    };
    let with = draw_texts(Some("t3z4"));
    assert!(with.iter().any(|text| text.contains("t3z4")), "the username paints: {with:?}");
    assert!(
        with.iter().any(|text| text.contains("Reserved username")),
        "the row label paints: {with:?}"
    );
    let without = draw_texts(None);
    assert!(!without.iter().any(|text| text.contains("t3z4")), "no username, no row: {without:?}");
    assert!(
        !without.iter().any(|text| text.contains("Reserved username")),
        "no username, no label: {without:?}"
    );
}

/// The page's native anatomy paints and the homegrown
/// global save button does not: with the About unset the
/// smiley row shows the "Share a thought" prompt over the
/// duration line, the username row paints its @ glyph and
/// chevron, the Phone section paints under its own label,
/// and no "Save profile" text appears anywhere (saving is
/// per-field now).
#[test]
fn profile_page_paints_the_native_anatomy_without_a_save_button() {
    let t = Tokens::dark();
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut state =
        MyProfileState { name: "Some Name".to_owned(), about: String::new(), ..Default::default() };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(532.0, 800.0));
    let mut out = None;
    for frame in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            ..Default::default()
        };
        let mut frame_out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                draw_my_profile_body(
                    ui,
                    t,
                    &mut state,
                    MyProfileMode::Demo,
                    MyProfileRows {
                        username: Some("t3z4"),
                        phone: Some("+10000000000"),
                        about_visibility: None,
                    },
                    None,
                );
            });
        });
        frame_out.textures_delta.clear();
        out = Some(frame_out);
    }
    let texts: Vec<String> = out
        .unwrap()
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => Some(g.galley.job.text.clone()),
            _ => None,
        })
        .collect();
    let has = |needle: &str| texts.iter().any(|text| text.contains(needle));
    assert!(has("Share a thought"), "the About prompt paints: {texts:?}");
    assert!(has("Until I change it"), "the About duration line paints: {texts:?}");
    assert!(has("Reserved username"), "the username label paints: {texts:?}");
    assert!(has("\u{e0e6}"), "the @ glyph (alternate_email) paints: {texts:?}");
    assert!(has("\u{e5cc}"), "the chevron glyph paints: {texts:?}");
    assert!(has("\u{e813}"), "the smiley glyph paints: {texts:?}");
    assert!(has("Phone"), "the Phone label paints: {texts:?}");
    assert!(!has("Save profile"), "no global save button remains: {texts:?}");
}

/// The About dialog rhythm end to end: a click opens the
/// dialog, Escape closes it without saving (buffer
/// untouched), and a reopened dialog whose preset is
/// picked and confirmed with the check FAB raises the
/// save intent and writes the buffers.
#[test]
fn about_dialog_escape_cancels_and_confirm_commits() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let t = Tokens::dark();
    let mut state = state_with_account();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(532.0, 800.0));
    let mut frame = 0u32;
    let mut draw = |state: &mut MyProfileState, events: Vec<egui::Event>| {
        frame += 1;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) * 0.05),
            events,
            ..Default::default()
        };
        let mut intents = MyProfileIntents::default();
        let mut out = ctx.run_pass(input, |ctx| {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique("my_profile_commit_root"),
                egui::UiBuilder::new().max_rect(screen),
            );
            intents = draw_my_profile_body(
                &mut root,
                t,
                state,
                MyProfileMode::Demo,
                MyProfileRows::default(),
                None,
            );
        });
        out.textures_delta.clear();
        (out, intents)
    };
    let dialog_open = |out: &egui::FullOutput| {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(g) => g.galley.job.text == "Available to chat",
            _ => false,
        })
    };
    let click_text =
        |state: &mut MyProfileState, draw: &mut ProfileDraw<'_>, needle: &str, last: bool| {
            let (settled, _) = draw(state, Vec::new());
            let rects: Vec<egui::Rect> = settled
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(g) if g.galley.job.text.contains(needle) => {
                        Some(clipped.shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .collect();
            let rect = if last { rects.last() } else { rects.first() }
                .unwrap_or_else(|| panic!("{needle} paints"));
            let pos = rect.center();
            let btn = |pressed: bool| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            draw(state, vec![egui::Event::PointerMoved(pos)]);
            draw(state, vec![btn(true)]);
            draw(state, vec![btn(false)])
        };
    let key = |key: egui::Key| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };

    draw(&mut state, Vec::new());
    click_text(&mut state, &mut draw, "Account about", false);
    let (out, _) = draw(&mut state, Vec::new());
    assert!(dialog_open(&out), "the dialog opened");
    let (_, intents) = draw(&mut state, vec![key(egui::Key::Escape)]);
    assert!(!intents.save, "Escape never saves");
    assert_eq!(state.about, "Account about", "Escape left the buffer untouched");
    let (out, _) = draw(&mut state, Vec::new());
    assert!(!dialog_open(&out), "Escape closed the dialog");

    click_text(&mut state, &mut draw, "Account about", false);
    let (out, _) = draw(&mut state, Vec::new());
    assert!(dialog_open(&out), "the dialog reopened");
    click_text(&mut state, &mut draw, "Exciting!", false);
    // The confirm FAB is the accent disc; its check glyph
    // is the last text shape the dialog paints.
    let (settled, _) = draw(&mut state, Vec::new());
    let check_rect = settled
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(g) if g.galley.job.text == "\u{e668}" => {
                Some(clipped.shape.visual_bounding_rect())
            }
            _ => None,
        })
        .next_back()
        .expect("the confirm check paints");
    let pos = check_rect.center();
    let btn = |pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut state, vec![egui::Event::PointerMoved(pos)]);
    draw(&mut state, vec![btn(true)]);
    let (_, intents) = draw(&mut state, vec![btn(false)]);
    assert!(intents.save, "confirm commits through the save intent");
    assert_eq!(state.about, "Exciting!", "the preset wrote the buffer");
    assert!(!state.about_emoji.is_empty(), "the preset emoji rode along");
    let (out, _) = draw(&mut state, Vec::new());
    assert!(!dialog_open(&out), "confirm closed the dialog");
}

#[test]
fn live_dirty_tracks_each_field() {
    let mut state = state_with_account();
    assert!(!state.live_dirty());
    state.name = "Other".to_owned();
    assert!(state.live_dirty());
    state.name = "Account Name".to_owned();
    assert!(!state.live_dirty());
    state.photo_removed = true;
    assert!(state.live_dirty());
}

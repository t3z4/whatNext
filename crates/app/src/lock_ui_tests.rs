//! Lock surface tests: the code prompt and app lock gate.

use super::*;
use crate::state::Args;

/// A test app for the code prompt; the asserted frame
/// comes from settled_prompt past the modal span, so
/// it paints at its final geometry.
fn prompt_app(ctx: &egui::Context, prompt: CodePrompt) -> App {
    crate::theme::install_fonts(ctx);
    let mut app = App::new(Args::for_test(), ctx);
    app.session.live = None;
    app.session.live_mode = false;
    app.session.code_prompt = Some(prompt);
    app
}

fn run_prompt(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1440.0, 900.0),
        )),
        time: Some(time),
        ..Default::default()
    };
    let mut out = ctx.run_pass(input, |ctx| app.draw_code_prompt(ctx));
    // No renderer will ever apply this frame's texture
    // deltas; clear them so dropping the output is quiet.
    out.textures_delta.clear();
    out
}

fn text_bounds(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(t) if t.galley.job.text == text => {
            // A centre-aligned galley paints centred on
            // its pos, not rightward from it.
            let size = t.galley.size();
            let min = if t.galley.job.halign == egui::Align::Center {
                egui::Pos2::new(t.pos.x - size.x / 2.0, t.pos.y)
            } else {
                t.pos
            };
            Some(egui::Rect::from_min_size(min, size))
        }
        _ => None,
    })
}

/// The painted bounds of the leaf shapes a card can
/// be: the glass frame groups its fill, stroke and
/// shadow in a vec shape, plain fills are rects and
/// rounded fills are paths.
fn collect_card_bounds(shape: &egui::Shape, out: &mut Vec<egui::Rect>) {
    match shape {
        egui::Shape::Rect(r) => out.push(r.rect),
        egui::Shape::Path(p) => {
            let mut bounds: Option<egui::Rect> = None;
            for point in &p.points {
                let pt = egui::Rect::from_min_size(*point, egui::Vec2::ZERO);
                bounds = Some(bounds.map_or(pt, |b| b.union(pt)));
            }
            if let Some(bounds) = bounds {
                out.push(bounds);
            }
        }
        egui::Shape::Vec(v) => {
            for inner in v {
                collect_card_bounds(inner, out);
            }
        }
        _ => {}
    }
}

/// The whole prompt inside one card: every expected
/// text painted, and one card-sized shape containing
/// all of them. The first implementation's header
/// layout painted the title alone, with no card
/// around it and nothing after it; that header-only
/// render is the failure this guards against.
fn assert_full_card(
    out: &egui::FullOutput,
    keys: &[&str],
    height: std::ops::RangeInclusive<f32>,
) {
    let bounds: Vec<egui::Rect> = keys
        .iter()
        .map(|key| {
            let text = crate::i18n::t(key);
            text_bounds(out, &text)
                .unwrap_or_else(|| panic!("the prompt paints the '{key}' text"))
        })
        .collect();
    let mut candidates = Vec::new();
    for clipped in &out.shapes {
        collect_card_bounds(&clipped.shape, &mut candidates);
    }
    let card = candidates.iter().find(|rect| {
        // The 400 pt dialog class:
        // 352 of content inside the frame's 24 pt padding.
        (380.0..=420.0).contains(&rect.width())
            && height.contains(&rect.height())
            && bounds.iter().all(|b| rect.contains_rect(*b))
    });
    assert!(
        card.is_some(),
        "one card shape contains the whole prompt; bounds {bounds:?}, candidates {:?}",
        candidates.iter().filter(|r| r.width() > 300.0).collect::<Vec<_>>()
    );
}

fn settled_prompt(prompt: CodePrompt) -> egui::FullOutput {
    let ctx = egui::Context::default();
    let mut app = prompt_app(&ctx, prompt);
    let mut out = run_prompt(&mut app, &ctx, 0.0);
    for step in 1..=4 {
        out = run_prompt(&mut app, &ctx, f64::from(step) * 0.1);
    }
    out
}

#[test]
fn the_unlock_prompt_paints_its_whole_card() {
    let out = settled_prompt(CodePrompt::OpenFolder);
    assert_full_card(
        &out,
        &[
            "nav.locked",
            "locked.prompt_body",
            "app_lock.use_password",
            "common.cancel",
            "locked.unlock",
        ],
        480.0..=780.0,
    );
}

/// the app lock screen paints its whole
/// gate column: title, PIN prompt, honest body, the
/// Unlock button and the password fallback.
#[test]
fn the_app_lock_screen_paints_its_whole_card() {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.app_locked = true;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    };
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("app-lock-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_app_lock_screen(&mut root);
    });
    out.textures_delta.clear();
    for key in [
        "app_lock.title",
        "app_lock.body",
        "app_lock.enter_pin",
        "locked.unlock",
        "app_lock.use_password",
    ] {
        let text = crate::i18n::t(key);
        assert!(text_bounds(&out, &text).is_some(), "the lock screen paints '{key}'");
    }
}

#[test]
fn the_app_lock_screen_opens_at_the_minimum_window() {
    // 320x480 is the window floor: the gate must paint
    // its title and PIN prompt inside it (the rest of
    // the column scrolls) instead of centring a column
    // taller than the window.
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    let mut app = App::new(Args::for_test(), &ctx);
    app.session.app_locked = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 480.0));
    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
    let mut out = ctx.run_pass(input, |ctx| {
        let mut root = egui::Ui::new(
            ctx.clone(),
            egui::Id::unique("app-lock-min-root"),
            egui::UiBuilder::new().max_rect(screen),
        );
        app.draw_app_lock_screen(&mut root);
    });
    out.textures_delta.clear();
    for key in ["app_lock.title", "app_lock.enter_pin"] {
        let text = crate::i18n::t(key);
        let bounds = text_bounds(&out, &text)
            .unwrap_or_else(|| panic!("the lock screen paints '{key}' at the minimum window"));
        assert!(screen.contains_rect(bounds), "'{key}' at {bounds:?} inside {screen:?}");
    }
}

#[test]
fn the_create_prompt_paints_its_whole_card() {
    let out = settled_prompt(CodePrompt::CreateThenFolder);
    assert_full_card(
        &out,
        &[
            "locked.create_title",
            "app_lock.create_pin",
            "app_lock.continue",
            "common.cancel",
            "app_lock.use_password",
        ],
        480.0..=780.0,
    );
}

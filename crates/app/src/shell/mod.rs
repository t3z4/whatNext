//! App shell: the root frame dispatch, the navigation rail, and the
//! collapsed-sidebar strip.

use crate::state::{layout_mode_for_content, App, LayoutMode, Screen};
use crate::theme::{apply_visuals, rgb};
use eframe::egui::{self};

mod layout;
mod rail;
mod router;
mod viewer;
mod viewer_helpers;

pub(crate) use layout::panel_key_str;
pub(crate) use viewer_helpers::{video_size, VIEWER_TEXT, VIEWER_TEXT_SECONDARY};

/// How long the session-restore gate may hold the first paint
/// before it yields to the connect flow. A
/// healthy restore links in seconds; the bound exists only so
/// a wedged restore (no outcome event at all) can never trap
/// the user behind the spinner.
const RESTORE_GATE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// How many contained UI panics a session tolerates before the
/// boundary stops catching and lets the crash surface honestly.
const UI_PANIC_BUDGET: u32 = 3;

fn ui_panic_budget_exhausted(count: u32) -> bool {
    count >= UI_PANIC_BUDGET
}

impl eframe::App for App {
    /// The hidden-window entry point: while the window is
    /// hidden (residing in the tray), eframe runs no egui
    /// pass, so ui is never called; logic is called
    /// instead whenever a repaint is requested, which is
    /// exactly what the tray backends' event handlers do
    /// when the user picks Open or Quit. Draining the tray
    /// actions here is what makes a hidden window answer
    /// its tray at all. Logic also runs before every ui
    /// call; the drain is idempotent (the frame step finds
    /// the channel already empty), so running it on both
    /// paths changes nothing while the window is shown.
    /// Deep links drain here for the same reason: a link
    /// queued by the macOS handler, a file the second
    /// process left in the inbox, and a parked cold-start
    /// link all wait for a frame that never comes while
    /// the window is hidden. The wakes that reach this pass
    /// are the macOS handler's repaint callback and the
    /// inbox watcher's repaint request; without one of
    /// them the pass never runs while hidden. This is the
    /// frame's only link drain: logic runs before every ui
    /// call, so a visible window takes its links here too,
    /// and the per-frame inbox budget is spent exactly once
    /// instead of once per pass.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_tray_actions(ctx);
        crate::deep_link::poll_link_inbox(self, ctx);
        // Dev-agent one-shots and the opt-in protocol channel
        // run here too, so they answer while hidden in tray.
        self.consume_pending_dev_actions();
        self.poll_dev_protocol(ctx);
    }

    /// The renderer boundary: one frame's draw runs behind
    /// `catch_unwind`, so a panic in a panel, a bubble, or
    /// any other draw path degrades to a notice and a fresh
    /// frame instead of killing the app. Containment is
    /// not transactional (state mutated before the panic
    /// stays mutated, and the partial frame's shapes are
    /// discarded by egui), which is why the boundary also
    /// counts consecutive panicking frames: at the budget
    /// the full frame stops being retried and the fallback
    /// surface offers a manual retry, so a deterministic
    /// draw panic cannot spin the CPU panic-looping.
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if ui_panic_budget_exhausted(self.shell.ui_panic_count) {
            self.draw_frame_fallback(ui);
            return;
        }
        let app = &mut *self;
        let ui_ref = &mut *ui;
        match core::crash::guard_subsystem("ui", move || app.ui_frame(ui_ref, frame)) {
            Ok(()) => {
                self.shell.ui_panic_count = 0;
            }
            Err(_summary) => {
                self.shell.ui_panic_count += 1;
                tracing::error!(
                    count = self.shell.ui_panic_count,
                    "ui frame panicked and was contained"
                );
                self.shell.notice =
                    Some(crate::state::Notice::error(crate::i18n::t("shell.frame_failed")));
                ui.ctx().request_repaint();
            }
        }
    }
}

impl App {
    fn draw_frame_fallback(&mut self, ui: &mut egui::Ui) {
        apply_visuals(ui.ctx(), self.shell.tokens);
        // The platform frame stays up even here, so the
        // window can still be dragged and closed while the
        // fallback shows.
        ui.vertical_centered(|ui| {
            ui.add_space(120.0);
            ui.label(
                egui::RichText::new(crate::i18n::t("shell.frame_failed_title"))
                    .size(20.0)
                    .color(rgb(self.shell.tokens.text_primary)),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(crate::i18n::t("shell.frame_failed_body"))
                    .size(14.0)
                    .color(rgb(self.shell.tokens.text_secondary)),
            );
            ui.add_space(16.0);
            if ui.button(crate::i18n::t("shell.frame_retry")).clicked() {
                self.shell.ui_panic_count = 0;
                ui.ctx().request_repaint();
            }
        });
    }

    /// Refreshes the layout mode and render scale from
    /// the window size, split from `ui_frame`.
    fn refresh_layout_mode(&mut self, ctx: &egui::Context) {
        // The shared wash helpers read the Motion setting from
        // the frame (they are free functions without App access).
        // The layout mode follows the window size in the
        // points the width budget spends: below the breakpoint
        // the panes take turns (single-pane), above it they
        // share the width (two-pane), and a portrait
        // single-pane window takes the native phone
        // arrangement (portrait). The content rect is in
        // points rendered under the mode in effect, whose
        // density factor the helper scales by to recover the
        // budget-space size: the density applied below can
        // then never move the breakpoint, and a window on a
        // scaled display whose points fall below the
        // breakpoint goes single-pane instead of crushing both
        // panes. Refreshed every frame so a resize switches
        // behavior immediately. `single_pane` stays true in
        // portrait mode: every "not two-pane" behavior (pane
        // swapping, the back chevron, the full-width profile
        // dock) applies there too.
        let density_now = if self.shell.portrait {
            LayoutMode::Portrait.density_factor()
        } else if self.shell.single_pane {
            LayoutMode::SinglePane.density_factor()
        } else {
            LayoutMode::TwoPane.density_factor()
        };
        let mode = layout_mode_for_content(ctx.content_rect().size(), density_now);
        self.shell.single_pane = mode != LayoutMode::TwoPane;
        self.shell.portrait = mode == LayoutMode::Portrait;
        // The render scale: the mode's density factor (the
        // small modes step down, type included; see
        // state/layout.rs), applied as egui's zoom factor so it
        // composes OVER the platform's native pixels-per-point
        // instead of replacing it (setting the absolute
        // pixels-per-point discarded the display's own scaling,
        // so a fractionally scaled desktop rendered at 1.0 and
        // everything read too small). The Advanced render
        // scale composes over the density factor: 100
        // percent is exactly the native scale.
        ctx.set_zoom_factor(
            mode.density_factor() * self.settings.advanced_render_scale as f32 / 100.0,
        );
    }

    /// Draws the current screen's panes, split from
    /// `ui_frame`.
    fn draw_screen(&mut self, ui: &mut egui::Ui) {
        if self.shell.screen.is_list_screen() {
            // The secondary screens swap the chat list for their
            // own left panel (Starred, Calls, the Communities
            // overview); the conversation on the right stays in
            // place either way (the owner's left-panel rule).
            // In single-pane mode only one of the two is drawn:
            // the panel, or the open conversation over it, never
            // both squeezed side by side. An open community home
            // wins the panel slot even over an open conversation
            // (it is a panel page, so the phone shows it full
            // width), while the content area keeps the
            // conversation in two-pane mode.
            let home_open = self.panels.open_community.is_some();
            let show_list = !self.shell.single_pane || !self.content_visible() || home_open;
            let show_content = !self.shell.single_pane || (self.content_visible() && !home_open);
            if show_list {
                self.draw_left_panel(ui, home_open);
            }
            if show_content {
                self.draw_content(ui);
            }
            if self.portrait_fab_visible() {
                self.draw_new_chat_fab(ui);
            }
            if self.portrait_calls_fab_visible() {
                self.draw_calls_fab(ui);
            }
        } else if self.shell.screen == Screen::Updates {
            self.draw_updates(ui);
            if self.portrait_updates_fab_visible() {
                self.draw_updates_fab(ui);
            }
        } else if self.shell.screen == Screen::Settings {
            // Settings lives in the left panel in both layouts:
            // the menu list, with a picked row's page drilled
            // into the same panel; single-pane shows the same
            // two steps full-width, one at a time (see
            // draw_settings).
            self.draw_settings(ui);
        } else if self.shell.screen == Screen::Debug {
            self.draw_simple_list_panel(ui, "Debug");
            self.draw_debug_screen(ui);
        }
    }

    fn ui_frame(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.throttle_frame_cap();
        let _frame_guard = crate::profiling::FrameGuard::new();
        #[cfg(feature = "profiling")]
        puffin::profile_scope!("frame_ui");
        let ctx = ui.ctx().clone();
        // Publish the Advanced Animations switch for the
        // motion helpers, which have no App access: off lands
        // every surface in its end state the same frame.
        crate::motion::set_enabled(&ctx, self.settings.advanced_animations);
        self.step_restore_gate();
        apply_visuals(&ctx, self.shell.tokens);
        self.refresh_layout_mode(&ctx);
        if self.session.app_locked {
            // The app lock screen is the whole frame:
            // no panes, no notifications draining, no
            // shortcuts behind it. Backend events queue
            // until the code opens the window.
            self.draw_app_lock_screen(ui);
            return;
        }
        self.frame_polls(ui, frame, &ctx);
        if self.session.restore_gate.is_some() {
            // The restore gate holds the paint: the restoring
            // skeleton is the whole frame until the gate yields
            // (see step_restore_gate).
            self.draw_restoring(ui);
            return;
        }
        if self.shell.screen == Screen::Connect {
            self.draw_connect(ui);
            let mut banners = self.banners_ui(ui);
            self.draw_banners_on_connect(&mut banners);
            // The house confirmation modal must be reachable
            // here too: the connect screen's start-fresh action
            // parks its confirmation in it.
            self.draw_ui_confirm(&ctx);
            return;
        }
        if self.session.demo_active {
            self.draw_demo_banner(ui);
        }
        if self.shell.portrait {
            // No rail in the phone arrangement: the bottom
            // navigation bar takes its place. The bar is drawn
            // as an overlay after the screens, so portrait has
            // no rail here and the screens render full-width.
            // Every other mode keeps the rail, single-pane
            // included: below the phone shape the rail stays
            // the navigation, beside the one pane on screen.
        } else {
            self.draw_rail(ui);
        }
        self.draw_screen(ui);
        // The bottom navigation bar overlays the finished screens.
        if self.bottom_nav_visible() {
            self.draw_bottom_nav(ui);
        }
        self.draw_shell_overlays(ui, &ctx);
    }

    /// The Advanced frame rate cap: hold this frame
    /// until the cap interval since the last frame
    /// start has passed. Uncapped (0) pays nothing.
    fn throttle_frame_cap(&mut self) {
        let cap = self.settings.advanced_frame_cap;
        if cap > 0 {
            let interval = std::time::Duration::from_secs_f64(1.0 / f64::from(cap));
            if let Some(last) = self.settings.advanced_last_frame {
                let elapsed = last.elapsed();
                if elapsed < interval {
                    std::thread::sleep(interval - elapsed);
                }
            }
            self.settings.advanced_last_frame = Some(std::time::Instant::now());
        }
    }

    /// The per-frame polls and gates that run before
    /// any screen paints, in frame order.
    fn frame_polls(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, ctx: &egui::Context) {
        self.poll_backend(ctx);
        self.poll_workers(ctx);
        // Deep links are drained by logic, which ran before
        // this pass: polling here too would spend the frame's
        // inbox budget a second time.
        // The device color-emoji font loads lazily behind the
        // first frames: this starts its read on
        // a worker and registers the face when the bytes land.
        crate::emoji_font::poll_lazy_install(ctx);
        self.poll_update(ctx);
        self.drain_os_notifications(ctx);
        // Window visibility, checked once per frame:
        // a hidden window skips the expiry sweep (nothing it
        // removes is visible, and the sweep's own cadence
        // catches up on the first visible frame), records the
        // answer for the backend wake hook, and coalesces its
        // repaints into a slow cadence instead of letting
        // every timed wake paint a frame nobody sees. An
        // unknown answer counts as visible, so platforms that
        // do not report occlusion behave exactly as before.
        let window_visible = crate::chat_list::window_visible(ctx);
        crate::live::note_window_visibility(window_visible);
        if window_visible {
            self.tick_expiry();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }

        // The locked folder's session unlock lasts only while
        // the Locked screen is on screen: any frame spent
        // elsewhere re-locks the gate. A locked chat left open
        // in the conversation pane closes with the gate: its
        // content is what the code protects, so it must not
        // outlive the unlock that revealed it. (Archived chats
        // deliberately do not do this; a locked chat is a
        // privacy boundary, not a filing state.)
        if self.shell.screen != Screen::Locked && self.session.folder_unlocked {
            self.session.folder_unlocked = false;
            if self.chatlist.chats.iter().any(|c| c.id == self.chatlist.selected_chat && c.locked) {
                self.shell.conversation_open = false;
            }
        }
        self.handle_shortcuts(ctx);
        self.tray_frame(ctx);

        if self.shell.debug.mode {
            self.record_debug_frame(ctx, frame.info().cpu_usage);
            self.draw_debug_banner(ui);
            if self.shell.debug.overlay {
                self.draw_debug_overlay(ui);
            }
        }
    }
}

impl App {
    /// The overlays that ride above the finished screens, in
    /// paint order. The house confirmation modal is last:
    /// confirmations park from surfaces with no conversation
    /// open (the chat-list row menu, the rail), so no
    /// conversation popup pass can be its only door.
    fn draw_shell_overlays(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // The account surfaces paint the signed-in user's photo
        // from the same state the profile editor maintains; keep
        // its texture current even while the editor is closed.
        let profile_mode = self.my_profile_mode();
        crate::profile::my_profile_sync_photo(ctx, &mut self.panels.my_profile, profile_mode);
        self.draw_account_menu(ui);
        self.draw_label_picker(ctx);
        self.draw_settings_dialogs(ctx);
        self.draw_order_dialog(ctx);
        self.draw_status_composer(ctx);
        self.draw_status_viewer(ctx);
        self.draw_photo_viewer(ui);
        self.draw_photo_editor(ctx);
        self.draw_call_overlay(ctx);
        self.draw_invite_picker(ctx);
        self.draw_link_dialogs(ctx);
        let mut banners = self.banners_ui(ui);
        self.draw_banners(&mut banners);
        crate::bug_center::draw_bug_center_popup(self, ctx);
        // The lock code prompt rides above every screen: the
        // folder gate is raised from the chat list, where no
        // conversation popup pass runs.
        self.draw_code_prompt(ctx);
        // The update dialog rides with it: the rail raises it
        // from any screen.
        self.draw_update_dialog(ctx);
        self.draw_ui_confirm(ctx);
    }

    /// The settings-family modal dialogs (the keyboard
    /// shortcuts dialog and the theme chooser), drawn over
    /// the finished screens like every other modal.
    fn draw_settings_dialogs(&mut self, ctx: &egui::Context) {
        self.draw_shortcuts_dialog(ctx);
        self.draw_theme_dialog(ctx);
    }

    /// The Ui the banner pass draws into: the notice strip
    /// positions itself from the Ui's top edge, which is
    /// the shell's top edge under the platform frame.
    fn banners_ui(&self, ui: &mut egui::Ui) -> egui::Ui {
        ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()))
    }
}

impl App {
    /// Advances the session-restore gate: the
    /// gate yields the moment the restore's outcome is known,
    /// and the bounded timeout yields it anyway, so the spinner
    /// can never trap the user. The outcomes are the session's
    /// own: linked (the Connected event also moves the screen
    /// to Chats), logged out, banned, failed or crashed (the
    /// connect flow presents each), a pairing outcome (a QR or
    /// pairing code on screen means the stored session is dead
    /// and the user must be able to scan before the code
    /// expires), a lost connection (the connect screen owns the
    /// reconnect status), a start failure recorded before a
    /// session existed (the connect screen owns it), the
    /// session ending, or anything else having moved the
    /// screen off Connect already.
    fn step_restore_gate(&mut self) {
        let Some(started) = self.session.restore_gate else {
            return;
        };
        let yielded = self.session.live_start_error.is_some()
            || self.shell.screen != Screen::Connect
            || self.session.live.is_none()
            || self.session.live.as_ref().is_some_and(|session| {
                session.status.is_linked()
                    || matches!(
                        session.status,
                        crate::live::LinkStatus::LoggedOut
                            | crate::live::LinkStatus::Banned(_)
                            | crate::live::LinkStatus::Failed(_)
                            | crate::live::LinkStatus::Crashed(_)
                            | crate::live::LinkStatus::WaitingQr
                            | crate::live::LinkStatus::CodeReady
                            | crate::live::LinkStatus::Lost(_)
                    )
            })
            || started.elapsed() > RESTORE_GATE_TIMEOUT;
        if yielded {
            self.session.restore_gate = None;
            crate::profiling::mark("session_restored");
        }
    }
}

/// The demo banner exit button's rect: right edge held
/// 12 px inside the banner at every width, width clamped
/// so the button never crosses the left inset either.
fn demo_banner_button_rect(banner: egui::Rect, want_w: f32) -> egui::Rect {
    let width = want_w.min((banner.width() - 24.0).max(0.0));
    egui::Rect::from_min_size(
        egui::Pos2::new(banner.right() - 12.0 - width, banner.center().y - 13.0),
        egui::Vec2::new(width, 26.0),
    )
}

impl App {
    /// The demo session's mark: a slim strip over the
    /// shell naming the demo for what it is, with the exit
    /// back to the connection screen. Present on every
    /// screen of the demo, so demo data is never mistaken
    /// for a linked account.
    fn draw_demo_banner(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let mut exit = false;
        egui::Panel::top("demo_banner").exact_size(34.0).show(root, |ui| {
            // Hand-laid inside the panel rect: the exit
            // button is clamped to the right inset first,
            // then the title and body share what remains
            // (the body ellipsizes). A right-to-left
            // sub-layout after two labels let the button
            // run past the window edge (owner, 9 Dec 2026).
            let rect = ui.max_rect();
            let exit_label = crate::i18n::t("account.exit_demo");
            let exit_font = crate::theme::medium(13.0);
            let exit_text_w = ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(exit_label.clone(), exit_font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            let button = demo_banner_button_rect(rect, exit_text_w + 28.0);
            let response =
                ui.interact(button, ui.scope_id().with("demo_exit"), egui::Sense::click());
            let hov = crate::anim::hover_factor(ui, "demo_exit", response.hovered());
            let fill = core::theme::mix(t.bg_search, t.chip_active, hov);
            ui.painter().rect_filled(
                button,
                egui::CornerRadius::same((button.height() / 2.0).round() as u8),
                rgb(fill),
            );
            ui.painter().text(
                button.center(),
                egui::Align2::CENTER_CENTER,
                &exit_label,
                exit_font,
                rgb(t.text_primary),
            );
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                exit = true;
            }
            let title = crate::i18n::t("account.demo_session");
            let title_font = crate::theme::semibold(13.0);
            let title_w = ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(title.clone(), title_font.clone(), egui::Color32::WHITE).size().x
            });
            let cy = rect.center().y;
            ui.painter().circle_filled(egui::Pos2::new(rect.left() + 16.0, cy), 3.0, rgb(t.accent));
            ui.painter().text(
                egui::Pos2::new(rect.left() + 26.0, cy),
                egui::Align2::LEFT_CENTER,
                &title,
                title_font,
                rgb(t.accent),
            );
            let body_x = rect.left() + 26.0 + title_w + 10.0;
            let body_budget = (button.left() - 12.0 - body_x).max(0.0);
            if body_budget > 40.0 {
                let body = crate::widgets::ellipsize(
                    ui,
                    &crate::i18n::t("account.demo_banner_body"),
                    egui::FontId::proportional(13.0),
                    body_budget,
                );
                ui.painter().text(
                    egui::Pos2::new(body_x, cy),
                    egui::Align2::LEFT_CENTER,
                    body,
                    egui::FontId::proportional(13.0),
                    rgb(t.text_secondary),
                );
            }
        });
        if exit {
            let ctx = root.ctx().clone();
            self.exit_demo_session(&ctx);
        }
    }

    /// The session-restore view: while a stored session
    /// restores, the first paint is the lazy-load skeleton of
    /// the shell it is restoring into (chat-list rows beside
    /// conversation bubbles), never a spinner or placeholder
    /// art. No pairing composition and no QR: this device
    /// linked before, and the screen says nothing until the
    /// backend's outcome is known.
    fn draw_restoring(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_app))).show(
            root,
            |ui| {
                let rect = ui.max_rect();
                let panel_w = (rect.width() * 0.38).clamp(280.0, 440.0);
                let mut panel =
                    ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        rect.min + egui::vec2(16.0, 16.0),
                        egui::vec2(panel_w - 32.0, rect.height() - 32.0),
                    )));
                crate::widgets::skeleton_rows(&mut panel, t, 8, 72.0, 26.0);
                if rect.width() > panel_w + 240.0 {
                    let mut convo =
                        ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                            rect.min + egui::vec2(panel_w + 24.0, 24.0),
                            egui::vec2(rect.width() - panel_w - 48.0, rect.height() - 48.0),
                        )));
                    crate::widgets::skeleton_bubbles(&mut convo, t, 6);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    /// A demo-mode app with popup motion off, at the default
    /// window size the real binary opens with (1180x760, so the
    /// shell is in its two-pane arrangement with the rail).
    #[test]
    fn ui_panic_budget_contains_three_frames_then_surfaces() {
        assert!(!ui_panic_budget_exhausted(0));
        assert!(!ui_panic_budget_exhausted(2));
        assert!(ui_panic_budget_exhausted(3));
        assert!(ui_panic_budget_exhausted(10));
    }

    fn shell_app(ctx: &egui::Context) -> (App, backend::DataDirGuard) {
        crate::theme::install_fonts(ctx);
        // The fixture builds against a throwaway data home,
        // never the machine's real profile: the demo
        // constructor keeps App::new from starting a live
        // session at all, and the backend's data-dir
        // override points every data-dir read or write the
        // constructor still makes (settings, crash state)
        // at a temp directory instead of the user's own, on
        // every platform and without mutating the process
        // environment. The fixture holds the data-dir lock
        // for the whole test (the returned guard keeps it
        // until the test ends), so no other fixture can
        // pin the override mid-test and retarget this
        // app's reads.
        let mut guard = backend::acquire_data_dir_lock();
        let temp_home = std::env::temp_dir().join("whatNext-shell-test-home");
        let _ = std::fs::create_dir_all(&temp_home);
        guard.set_home(temp_home.clone());
        backend::set_data_dir_override(Some(temp_home));
        let mut app = App::new(Args::for_test(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.shell.screen = crate::state::Screen::Chats;
        app.shell.account_menu_open = false;
        (app, guard)
    }

    /// One real frame through the shell's root draw entry
    /// (`eframe::App::ui`), with synthetic input.
    fn run_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, time: f64) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1180.0, 760.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let mut frame = eframe::Frame::_new_kittest();
            <App as eframe::App>::ui(app, ui, &mut frame);
        });
        out.textures_delta.clear();
    }

    fn run_empty(app: &mut App, ctx: &egui::Context, frames: usize, time: &mut f64) {
        for _ in 0..frames {
            *time += 0.05;
            run_frame(app, ctx, Vec::new(), *time);
        }
    }

    /// A full click (move, press in one frame, release in the
    /// next) at `at`, the same split the context-menu tests use:
    /// egui reports `clicked()` on the release frame.
    fn click_at(app: &mut App, ctx: &egui::Context, at: egui::Pos2, time: &mut f64) {
        *time += 0.05;
        run_frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            *time,
        );
        *time += 0.05;
        run_frame(
            app,
            ctx,
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            *time,
        );
    }

    /// Clicks the rail avatar for real and returns the avatar
    /// position the rail recorded.
    fn click_avatar(app: &mut App, ctx: &egui::Context, time: &mut f64) -> egui::Pos2 {
        run_empty(app, ctx, 3, time);
        let avatar = app.shell.profile_anchor.expect("the rail records the avatar centre");
        click_at(app, ctx, avatar, time);
        avatar
    }

    /// Opens the account menu in the state its remaining door
    /// leaves it in: the Settings home's profile header sets
    /// the open flag (with the opening frame recorded; here the
    /// marker is cleared so the dismissal checks below read
    /// the test's clicks, not an opening one).
    fn open_account_menu(app: &mut App, ctx: &egui::Context, time: &mut f64) {
        app.shell.account_menu_open = true;
        app.shell.account_menu_open_frame = None;
        run_empty(app, ctx, 2, time);
        assert!(app.shell.account_menu_open, "precondition: the menu is open");
    }

    /// The rail avatar is the account popup's door (owner's
    /// ruling, 6 Dec 2026): the click opens the popup anchored
    /// at the rail, and the screen does not change. The
    /// profile surface no longer rides through Settings.
    #[test]
    fn avatar_click_opens_the_account_popup_not_settings() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let mut time = 0.0;
        click_avatar(&mut app, &ctx, &mut time);
        assert!(app.shell.account_menu_open, "the avatar click opens the account popup");
        assert_ne!(app.shell.screen, Screen::Settings, "the avatar click never opens Settings");
        run_empty(&mut app, &ctx, 3, &mut time);
        assert!(app.shell.account_menu_open, "the account popup stays open on later frames");
        assert_ne!(app.shell.screen, Screen::Settings, "Settings never appears");
    }

    /// A genuine outside click (well away from the anchored
    /// popup) still dismisses the account menu.
    #[test]
    fn outside_click_closes_the_account_menu() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let mut time = 0.0;
        open_account_menu(&mut app, &ctx, &mut time);
        click_at(&mut app, &ctx, egui::pos2(1000.0, 650.0), &mut time);
        assert!(!app.shell.account_menu_open, "an outside click closes the account menu");
    }

    /// Escape still dismisses the menu.
    #[test]
    fn escape_closes_the_account_menu() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let mut time = 0.0;
        open_account_menu(&mut app, &ctx, &mut time);
        time += 0.05;
        run_frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            time,
        );
        assert!(!app.shell.account_menu_open, "Escape closes the account menu");
    }

    /// On a filtered destination the conversation pane shows
    /// the placeholder while the selection is outside the
    /// filter: frames run, the selection is never moved, and a
    /// member selection takes the conversation back.
    #[test]
    fn filtered_screen_keeps_a_foreign_selection_untouched() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        // The membership assertions below are about the demo
        // dataset (chat 1 a group, chat 5 a channel); the shell
        // fixture's own chat list depends on the machine's data
        // dir, so load the dataset explicitly.
        app.chatlist.chats = core::model::demo_chats();
        app.shell.screen = Screen::Channels;
        app.chatlist.filter = core::filter::ChatFilter::Channels;
        // The shell app starts on chat 1, a group: foreign here.
        assert_eq!(app.chatlist.selected_chat, 1);
        assert!(!app.selection_in_current_filter());
        let mut time = 0.0;
        run_empty(&mut app, &ctx, 3, &mut time);
        assert_eq!(app.chatlist.selected_chat, 1, "the placeholder never moves the selection");
        app.chatlist.selected_chat = 5;
        assert!(app.selection_in_current_filter(), "chat 5 is a channel");
        run_empty(&mut app, &ctx, 3, &mut time);
        assert_eq!(app.chatlist.selected_chat, 5);
    }

    /// A second avatar click toggles the popup closed: the
    /// avatar is a toggle, not a one-way door.
    #[test]
    fn avatar_click_again_toggles_the_account_popup_closed() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let mut time = 0.0;
        let avatar = click_avatar(&mut app, &ctx, &mut time);
        assert!(app.shell.account_menu_open, "precondition: the popup is open");
        click_at(&mut app, &ctx, avatar, &mut time);
        assert!(!app.shell.account_menu_open, "a second avatar click closes the popup");
    }

    /// A link the second process left in the inbox drains from
    /// the hidden-window pass (`logic`), not only from a visible
    /// frame: the file is gone after one logic call. The file
    /// assertion is the load-bearing one: a parallel shell
    /// test's frame could consume the file first, which still
    /// leaves it gone.
    #[test]
    fn logic_drains_a_forwarded_link_while_hidden() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let home = std::env::temp_dir().join("whatNext-shell-test-home");
        let _ = std::fs::remove_dir_all(crate::deep_link::inbox_dir(&home));
        assert!(crate::deep_link::forward_link(
            &home,
            "whatNext://chat/6281234567890@s.whatsapp.net"
        ));
        let mut frame = eframe::Frame::_new_kittest();
        <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
        assert!(
            crate::deep_link::inbox_dir(&home)
                .read_dir()
                .map(|mut entries| entries.next().is_none())
                .unwrap_or(true),
            "the logic pass consumed the inbox file"
        );
    }

    /// A parked link retries from the hidden-window pass too:
    /// the slot is empty after one logic call, and the demo
    /// notice answers the link instead of dropping it.
    #[test]
    fn logic_retries_the_parked_link() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        app.services.pending_link = Some("whatNext://chat/6281234567890@s.whatsapp.net".to_owned());
        let mut frame = eframe::Frame::_new_kittest();
        <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
        assert!(app.services.pending_link.is_none(), "the logic pass took the parked link");
        assert!(app.shell.notice.is_some(), "the link is answered, not dropped");
    }

    /// The inbox watcher wakes the app for a forwarded link:
    /// with the watcher registered on a settled context, a
    /// link written into the data dir's inbox requests a
    /// repaint without any frame running, which is what lets
    /// the hidden-window pass take it. The context is settled
    /// first (egui's own initial repaint requests run out), so
    /// the flag afterwards can only come from the watcher. The
    /// registration is re-pinned each round: another test's
    /// `App::new` may have refreshed the watcher to its own
    /// context.
    #[test]
    fn inbox_watcher_wakes_the_app_for_a_forwarded_link() {
        let ctx = egui::Context::default();
        for _ in 0..10 {
            if !ctx.has_requested_repaint() {
                break;
            }
            let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
            out.textures_delta.clear();
        }
        assert!(!ctx.has_requested_repaint(), "the settled context starts quiet");
        let mut woken = false;
        for _ in 0..20 {
            crate::deep_link::start_inbox_watcher(&ctx);
            let home = backend::data_dir();
            if !crate::deep_link::inbox_has_files(&home) {
                let _ = crate::deep_link::forward_link(
                    &home,
                    "whatNext://chat/6281234567890@s.whatsapp.net",
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            if ctx.has_requested_repaint() {
                woken = true;
                break;
            }
        }
        crate::deep_link::discard_link_inbox(&backend::data_dir());
        assert!(woken, "the watcher wakes the app for a forwarded link");
    }

    /// The hidden-window pass and the visible pass share one
    /// frame's inbox budget: logic drains eight files, the
    /// visible pass in the same frame takes nothing more, and
    /// the next frame's logic pass takes the rest, so a
    /// visible window never processes sixteen files per frame.
    /// The data-dir override is process-wide and last-wins, so
    /// a try redirected by a parallel fixture is retried with
    /// the override re-pinned, never trusted.
    #[test]
    fn logic_and_ui_share_one_inbox_budget_per_frame() {
        let ctx = egui::Context::default();
        let (mut app, _data_dir_guard) = shell_app(&ctx);
        let home = std::env::temp_dir().join("whatNext-shell-budget-test-home");
        let _ = std::fs::create_dir_all(&home);
        let count = |home: &std::path::Path| {
            std::fs::read_dir(crate::deep_link::inbox_dir(home))
                .map(|entries| entries.count())
                .unwrap_or(0)
        };
        let mut time = 0.0;
        let mut held = false;
        for _ in 0..10 {
            backend::set_data_dir_override(Some(home.clone()));
            let inbox = crate::deep_link::inbox_dir(&home);
            let _ = std::fs::remove_dir_all(&inbox);
            std::fs::create_dir_all(&inbox).expect("inbox dir");
            for i in 0..12 {
                std::fs::write(
                    inbox.join(format!("link-{i:02}.link")),
                    "whatNext://chat/6281234567890@s.whatsapp.net",
                )
                .expect("write a link file");
            }
            let mut frame = eframe::Frame::_new_kittest();
            <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
            if count(&home) != 4 {
                continue;
            }
            run_frame(&mut app, &ctx, Vec::new(), time);
            time += 0.05;
            if count(&home) != 4 {
                continue;
            }
            <App as eframe::App>::logic(&mut app, &ctx, &mut frame);
            if count(&home) != 0 {
                continue;
            }
            held = true;
            break;
        }
        assert!(held, "the frame budget is shared between logic and ui within ten tries");
        let _ = std::fs::remove_dir_all(crate::deep_link::inbox_dir(&home));
    }

    /// One real frame through the shell's root draw entry,
    /// keeping the painted shapes instead of discarding
    /// them, so a test can prove a modal actually painted.
    fn run_frame_shapes(
        app: &mut App,
        ctx: &egui::Context,
        time: f64,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1180.0, 760.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let mut frame = eframe::Frame::_new_kittest();
            <App as eframe::App>::ui(app, ui, &mut frame);
        });
        out.textures_delta.clear();
        out.shapes
    }

    /// The row-menu Clear chat parks its confirm with no
    /// conversation open, so the house modal must paint from
    /// the shell's own draw, not from a conversation popup
    /// pass: with no chat open the parked confirm still dims
    /// the frame and paints its 400 pt card. On the old code
    /// the modal lived in draw_conversation_popups, which the
    /// placeholder never runs, so no foreground shape
    /// appeared at all and the row looked dead.
    #[test]
    fn parked_clear_chat_confirm_paints_with_no_conversation_open() {
        let ctx = egui::Context::default();
        let (mut app, _guard) = shell_app(&ctx);
        let mut time = 0.0;
        assert!(!app.shell.conversation_open, "precondition: no chat is open");
        app.shell.ui_confirm = Some(crate::state::UiConfirm::ClearChat {
            chat_id: 2,
            name: "Sarah Miller".to_string(),
        });
        let mut shapes = Vec::new();
        for _ in 0..5 {
            time += 0.05;
            shapes = run_frame_shapes(&mut app, &ctx, time);
        }
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 760.0));
        // egui 0.37 flattens layers out of the painted shapes,
        // so a shape carries no layer id: the dim is found by
        // its geometry (the whole frame) plus its wash (the
        // modal backdrop is translucent, unlike any opaque
        // panel fill), and the card by its 400 pt width. A
        // frame with a shadow paints as a Shape::Vec holding
        // the shadow plus the fill rect, so the scan recurses
        // into Vec shapes instead of matching top-level Rects
        // only; the shadow rect itself is wider than the card,
        // so it cannot false-match the 400 pt width.
        let mut rects: Vec<(egui::Rect, egui::Color32)> = Vec::new();
        let mut stack: Vec<&egui::Shape> = shapes.iter().map(|s| &s.shape).collect();
        while let Some(shape) = stack.pop() {
            match shape {
                egui::Shape::Rect(r) => rects.push((r.rect, r.fill)),
                egui::Shape::Vec(inner) => stack.extend(inner.iter()),
                _ => {}
            }
        }
        assert!(
            rects.iter().any(|(r, fill)| *r == screen && (100..255).contains(&fill.a())),
            "the parked Clear chat confirm must dim the whole frame with no conversation open"
        );
        assert!(
            rects.iter().any(|(r, _)| {
                (398.0..=402.0).contains(&r.width())
                    && (588.0..=592.0).contains(&r.center().x)
            }),
            "the parked Clear chat confirm must paint its centred 400 pt card with no conversation open"
        );
    }
    #[test]
    fn demo_banner_button_stays_inside_the_right_edge() {
        for width in [1440.0, 800.0, 420.0, 320.0] {
            let banner = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(width, 34.0));
            let button = super::demo_banner_button_rect(banner, 110.0);
            assert_eq!(button.right(), width - 12.0, "right inset at {width}");
            assert!(button.left() >= 12.0, "left inset at {width}: {button:?}");
            assert_eq!(button.height(), 26.0);
        }
    }
}

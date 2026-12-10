//! App shell: the root frame dispatch, the navigation rail, and the
//! collapsed-sidebar strip.

use crate::state::{layout_mode_for_content, App, LayoutMode, Screen};
use crate::theme::{apply_visuals, rgb};
use crate::tokens;
use eframe::egui::{self};

mod layout;
mod rail;
mod router;
mod viewer;
mod viewer_helpers;

pub(crate) use layout::panel_key_str;
pub(crate) use rail::nav_a11y_label;
pub(crate) use viewer_helpers::{
    arrow_step, seek_slider_focused, video_size, VIEWER_TEXT, VIEWER_TEXT_SECONDARY,
};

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
                    .size(tokens::shell::TITLE_SIZE)
                    .color(rgb(self.shell.tokens.text_primary)),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(crate::i18n::t("shell.frame_failed_body"))
                    .size(tokens::TEXT_BODY2)
                    .color(rgb(self.shell.tokens.text_secondary)),
            );
            ui.add_space(16.0);
            // The shared primary pill, the same button
            // every dialog in the app wears; the stock egui
            // button read as a foreign toolkit control on
            // the one surface that must stay calm.
            if crate::widgets::button(
                ui,
                self.shell.tokens,
                &crate::i18n::t("shell.frame_retry"),
                crate::widgets::Btn::Primary,
            )
            .clicked()
            {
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
            // loading is the whole frame until the gate yields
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

/// Names the demo banner's exit button and rings it on
/// keyboard focus.
fn demo_exit_accessibility(
    ui: &egui::Ui,
    t: core::theme::Tokens,
    button: egui::Rect,
    response: &egui::Response,
    exit_label: &str,
) {
    let label = exit_label.to_owned();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    if response.has_focus() {
        ui.painter().rect_stroke(
            button,
            egui::CornerRadius::same((button.height() / 2.0).round() as u8),
            egui::Stroke::new(1.5_f32, rgb(t.accent)),
            egui::StrokeKind::Inside,
        );
    }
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
            let exit_font = crate::theme::medium(tokens::shell::META_SIZE);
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
            // The exit label ellipsizes inside its clamped
            // button: on a very narrow window the button
            // yields first, and the text ends with the mark
            // instead of painting past the button's edge.
            let exit_shown = crate::widgets::ellipsize(
                ui,
                &exit_label,
                exit_font.clone(),
                (button.width() - 16.0).max(0.0),
            );
            ui.painter().text(
                button.center(),
                egui::Align2::CENTER_CENTER,
                exit_shown,
                exit_font,
                rgb(t.text_primary),
            );
            demo_exit_accessibility(ui, t, button, &response, &exit_label);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                exit = true;
            }
            let title = crate::i18n::t("account.demo_session");
            let title_font = crate::theme::semibold(tokens::shell::META_SIZE);
            // The title ellipsizes in the space the exit
            // button leaves it, so it can never paint under
            // the button on a narrow window; the body then
            // starts after the title as actually shown.
            let title_budget = (button.left() - 12.0 - (rect.left() + 26.0)).max(0.0);
            let title_shown =
                crate::widgets::ellipsize(ui, &title, title_font.clone(), title_budget);
            let title_w = ui.ctx().fonts_mut(|f| {
                f.layout_no_wrap(title_shown.clone(), title_font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            let cy = rect.center().y;
            ui.painter().circle_filled(egui::Pos2::new(rect.left() + 16.0, cy), 3.0, rgb(t.accent));
            ui.painter().text(
                egui::Pos2::new(rect.left() + 26.0, cy),
                egui::Align2::LEFT_CENTER,
                title_shown,
                title_font,
                rgb(t.accent),
            );
            let body_x = rect.left() + 26.0 + title_w + 10.0;
            let body_budget = (button.left() - 12.0 - body_x).max(0.0);
            if body_budget > 40.0 {
                let body = crate::widgets::ellipsize(
                    ui,
                    &crate::i18n::t("account.demo_banner_body"),
                    egui::FontId::proportional(tokens::shell::META_SIZE),
                    body_budget,
                );
                ui.painter().text(
                    egui::Pos2::new(body_x, cy),
                    egui::Align2::LEFT_CENTER,
                    body,
                    egui::FontId::proportional(tokens::shell::META_SIZE),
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
    /// restores, the first paint is the lazy-load loading of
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
                let panel_w =
                    (rect.width() * 0.38).clamp(280.0, 440.0).min((rect.width() - 32.0).max(0.0));
                let mut panel =
                    ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        rect.min + egui::vec2(16.0, 16.0),
                        egui::vec2(panel_w - 32.0, rect.height() - 32.0),
                    )));
                crate::widgets::loading_rows(&mut panel, t, 8, 72.0, 26.0);
                if rect.width() > panel_w + 240.0 {
                    let mut convo =
                        ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                            rect.min + egui::vec2(panel_w + 24.0, 24.0),
                            egui::vec2(rect.width() - panel_w - 48.0, rect.height() - 48.0),
                        )));
                    crate::widgets::loading_history(&mut convo, t, 4);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests;

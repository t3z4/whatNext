//! Pickers and media sending: the emoji/sticker picker, the forward picker, and the media send paths behind them.

use super::picker_cells::{emoji_button, section_label};
use super::picker_panel::picker_panel;
use super::*;

mod forward;
mod helpers;

#[cfg(test)]
use helpers::SYNCED_STICKER_FETCH_BUDGET;
use helpers::{
    live_kind_for_media_echo, sticker_webp, synced_sticker_fetch_plan, SYNCED_RECENTS_CAP,
};

use forward::{
    forward_picked_chips, forward_send_button, forward_target_list, forward_target_list_height,
    forward_target_matches, forward_target_row, toggle_forward_target,
};

impl App {
    /// Re-reads the local sticker packs from disk into
    /// the picker's cache. Called when the picker opens,
    /// when the stickers tab is switched to, and after a
    /// itself never lists the packs, so an open picker
    /// costs no filesystem work per frame.
    pub(crate) fn refresh_sticker_packs(&mut self) {
        let root = crate::extras::feature_state_dir().join("stickers");
        let _ = stickers::ensure_default_pack(&root);
        if let Ok(packs) = stickers::list_packs(&root) {
            self.conversation.picker.sticker_packs = packs;
        }
    }

    /// Arms the picker phase for this frame: open and close
    /// edges retarget the running spring, a fresh opening and
    /// a stickers-tab switch re-read the pack list, and the
    /// edge flags advance. Returns whether the picker was
    /// open last frame (the click-away rule reads it).
    fn arm_picker_phase(&mut self, ctx: &egui::Context) -> bool {
        let now = ctx.input(|i| i.time);
        // The click-away rule only fires on a click that lands
        // while the picker was already open (see below).
        let was_open = self.shell.anim.picker_was_open;
        if self.conversation.picker.open && !self.shell.anim.picker_was_open {
            // Retarget, never restart: reopening mid-exit keeps
            // the current opacity and velocity instead of
            // jumping back to transparent. A settled slot is
            // empty, so a fresh opening starts from 0.
            self.shell.anim.started += 1;
            self.shell.anim.picker = Some(match self.shell.anim.picker {
                Some(run) => run.retarget(now, 1.0, crate::motion::Spring::SNAPPY),
                None => crate::motion::Anim::spring_to(
                    now,
                    0.0,
                    0.0,
                    1.0,
                    crate::motion::Spring::SNAPPY,
                ),
            });
            self.shell.anim.picker_closing = false;
            // A fresh opening re-reads the archive's sticker
            // scan: stickers received since the last opening
            // join the synced sections' resolution table.
            self.conversation.picker.synced_sticker_refs = None;
            // A fresh opening starts unfiltered, like the
            // contact picker: last time's query must not
            // greet the user as an empty grid.
            self.conversation.picker.emoji_search.clear();
            self.conversation.picker.sticker_search.clear();
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("emoji_category_active"), 0usize));
            // The local pack list is re-read here, once per
            // opening (and after a pack changes), not on
            // every frame the picker is drawn.
            self.refresh_sticker_packs();
        }
        if !self.conversation.picker.open && self.shell.anim.picker_was_open {
            // The exit retargets from wherever the entrance had
            // reached, momentum included; closing a settled
            // picker (empty slot) starts the exit from rest at
            // full opacity. Animations off lands on the target
            // in `drive`, so the panel is simply gone.
            self.shell.anim.started += 1;
            self.shell.anim.picker = Some(match self.shell.anim.picker {
                Some(run) => run.retarget(now, 0.0, crate::motion::Spring::EXIT),
                None => {
                    crate::motion::Anim::spring_to(now, 1.0, 0.0, 0.0, crate::motion::Spring::EXIT)
                }
            });
            self.shell.anim.picker_closing = true;
        }
        // Switching to the stickers tab re-reads the packs
        // too: it is the user's next look at the list, so a
        // listing that failed at open time (or packs that
        // changed outside the app) recovers there instead
        // of waiting for a reopen, still without any
        // per-frame disk work.
        if self.conversation.picker.open
            && self.conversation.picker.tab == "stickers"
            && self.shell.anim.picker_tab_was != "stickers"
        {
            self.refresh_sticker_packs();
        }
        self.shell.anim.picker_tab_was = self.conversation.picker.tab.clone();
        self.shell.anim.picker_was_open = self.conversation.picker.open;
        was_open
    }

    pub(crate) fn draw_picker(&mut self, ctx: &egui::Context) {
        // Motion: fade in/out on WA Web's sourced FADE token;
        // the invented 12 px rise had no WA source .
        let now = ctx.input(|i| i.time);
        let was_open = self.arm_picker_phase(ctx);
        if !self.conversation.picker.open && !self.shell.anim.picker_closing {
            return;
        }
        let run_p = crate::motion::Anim::drive(&mut self.shell.anim.picker, ctx, now);
        if self.shell.anim.picker_closing && self.shell.anim.picker.is_none() {
            self.shell.anim.picker_closing = false;
            return;
        }
        // Visual openness is the run's own value: the entrance
        // travels 0 to 1 and the exit retargets back to 0, so
        // an interrupted toggle never jumps.
        let picker_p = run_p.clamp(0.0, 1.0);
        // The pack list is refreshed when the picker
        // opens and after a pack changes (see
        // `refresh_sticker_packs`), never per frame: the
        // listing walks every pack directory on disk,
        // which made the whole picker feel sticky.
        let screen = ctx.content_rect();
        let t = self.shell.tokens;
        // The panel anchors to the composer's left edge,
        // never a hard-coded screen offset.
        let anchor_left =
            crate::state::composer_left(screen, self.shell.single_pane, self.shell.portrait);
        let (panel, content) = picker_panel(screen, anchor_left);
        // Fake-frost underlay behind the panel, padded a
        // little on every side and clipped to the window.
        let underlay = panel.expand(10.0).intersect(screen);
        // The underlay fades with the panel: painted at full
        // strength it appeared before the panel and vanished
        // a frame after it, a visible pop at both ends.
        let under = crate::theme::glass_underlay(t);
        let under = egui::Color32::from_rgba_unmultiplied(
            under.r(),
            under.g(),
            under.b(),
            (f32::from(under.a()) * picker_p) as u8,
        );
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            underlay,
            CornerRadius::same(t.radius.panel),
            under,
        );
        let panel_resp = egui::Area::new(egui::Id::unique("media_picker"))
            .fixed_pos(panel.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                show_popup(self.popup_frame(), self.shell.tokens, ui, |ui| {
                    if picker_p < 0.999 {
                        ui.set_opacity(picker_p);
                    }
                    ui.set_width(content.x);
                    ui.set_height(content.y);
                    // Native anatomy: the icon tab row sits
                    // on top of the pane, not as text chips
                    // along the bottom .
                    let active = self.conversation.picker.tab.clone();
                    super::picker_cells::picker_tab_row(self, ui, t, &active);
                    crate::widgets::soft_separator(ui, t);
                    match self.conversation.picker.tab.as_str() {
                        "stickers" => self.picker_stickers_tab(ui),
                        _ => self.picker_emoji_tab(ui, t),
                    }
                });
            });
        if self.shell.anim.picker_closing {
            // The exiting panel is scenery, not a control: a
            // transparent blocker over its rect absorbs clicks
            // for the exit's span, so a tap aimed at the
            // composer under the fading panel cannot insert an
            // emoji on its way through.
            let rect = panel_resp.response.rect;
            egui::Area::new(egui::Id::unique("media_picker_exit_blocker"))
                .fixed_pos(rect.min)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    ui.allocate_exact_size(rect.size(), egui::Sense::click());
                });
        }
        self.dismiss_picker_on_click_away(ctx, was_open, panel_resp.response.rect);
    }
    /// Dismissal without a close button: Escape
    /// closes, and a primary click outside the panel closes
    /// it (the panel rect is the Area's own record from this
    /// frame, the same pattern the menus use for outside
    /// dismissal). The composer emoji button toggle still
    /// closes it too. Only fires on a click that lands while
    /// the picker was already open: the click that opens it
    /// (the composer emoji button, drawn before this popup)
    /// must not dismiss it in the same frame.
    fn dismiss_picker_on_click_away(
        &mut self,
        ctx: &egui::Context,
        was_open: bool,
        panel: egui::Rect,
    ) {
        if !self.conversation.picker.open {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.conversation.picker.open = false;
        } else if was_open && ctx.input(|i| i.pointer.primary_clicked()) {
            let outside =
                ctx.input(|i| i.pointer.interact_pos().is_some_and(|pos| !panel.contains(pos)));
            if outside {
                self.conversation.picker.open = false;
            }
        }
    }

    /// The emoji tab, WA Web anatomy: the shared search pill,
    /// the skin-tone selector, the horizontal category tabs,
    /// then the Recent strip and the categorized grid. The
    /// tab row lives
    /// outside the panes (draw_picker paints it on top for
    /// both tabs).
    fn picker_emoji_tab(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        // First need of the color-emoji font: drive its lazy install.
        crate::emoji_font::poll_lazy_install(ui.ctx());
        // The shared search pill; matching folds case itself.
        crate::widgets::search_pill(
            ui,
            t,
            egui::Id::unique("emoji_search"),
            &crate::i18n::t("emoji.search_hint"),
            &crate::i18n::t("search.clear"),
            &mut self.conversation.picker.emoji_search,
        );
        super::picker_cells::picker_skin_tone_row(self, ui);
        ui.add_space(SP_1);
        let query = self.conversation.picker.emoji_search.trim().to_owned();
        let recents = self.conversation.picker.emoji_recents.clone();
        let tone = self.conversation.picker.emoji_skin_tone;
        let jump = self.conversation.picker.emoji_category_jump;
        let mut jumped = false;
        if query.is_empty() {
            super::picker_cells::picker_category_tabs(self, ui);
            ui.add_space(SP_1);
        }
        let grid_w = ui.available_width();
        ui.vertical(|ui| {
            crate::widgets::show_scroll_area(
                ui,
                "emoji_grid",
                egui::ScrollArea::vertical().max_height(176.0),
                |ui| {
                    ui.set_width(grid_w);
                    let mut used: Option<String> = None;
                    // Folded into the paint loop below: a
                    // separate any-hit scan plus a collected
                    // hit list per group walked the whole
                    // table twice more per frame.
                    let mut any_hit = false;
                    if query.is_empty() && !recents.is_empty() {
                        section_label(ui, t, &crate::i18n::t("emoji.recent"));
                        ui.horizontal_wrapped(|ui| {
                            for (pos, emoji) in
                                recents.iter().take(crate::rich_ui::emoji::RECENT_CAP).enumerate()
                            {
                                if emoji_button(ui, t, emoji, ("recent", pos)) {
                                    used = Some(emoji.clone());
                                }
                            }
                        });
                        ui.add_space(SP_1_5);
                    }
                    for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                        if query.is_empty() {
                            let label = ui.label(
                                RichText::new(crate::i18n::t(group.label_key))
                                    .font(egui::FontId::proportional(crate::tokens::TEXT_BODY2))
                                    .color(rgb(t.text_secondary)),
                            );
                            ui.add_space(SP_1);
                            if jump == Some(idx) {
                                label.scroll_to_me(Some(egui::Align::TOP));
                                jumped = true;
                            }
                        }
                        let mut painted = false;
                        ui.horizontal_wrapped(|ui| {
                            for (pos, emoji) in
                                group.emoji.iter().filter(|e| emoji::matches(e, &query)).enumerate()
                            {
                                painted = true;
                                any_hit = true;
                                let shown = crate::rich_ui::emoji::apply_skin_tone(emoji.0, tone);
                                if emoji_button(ui, t, &shown, (idx, pos)) {
                                    used = Some(shown.into_owned());
                                }
                            }
                        });
                        if painted {
                            ui.add_space(SP_1_5);
                        }
                    }
                    if !query.is_empty() && !any_hit {
                        super::picker_cells::picker_empty_search(ui, t);
                    }
                    if let Some(emoji) = used {
                        emoji::note_used(&mut self.conversation.picker.emoji_recents, &emoji);
                        emoji::insert_emoji_at_caret(
                            ui.ctx(),
                            crate::conversation::composer_input_id(),
                            &mut self.conversation.composer.draft,
                            &emoji,
                        );
                    }
                },
            );
        });
        if jumped {
            self.conversation.picker.emoji_category_jump = None;
        }
    }

    /// The stickers tab's synced sections: the account's
    /// favorite stickers and its recent stickers, resolved
    /// against the references the archive recorded for the
    /// messages that carried them. A filehash the archive
    /// holds no reference for is skipped: there is nothing to
    /// fetch it with, and a tile that cannot ever paint or
    /// send would be a dead control. Both sections show only
    /// when non-empty.
    fn synced_sticker_sections(&mut self, ui: &mut egui::Ui) {
        // Resolve the archive scan once per picker opening
        // (draw_picker clears the cache as the picker opens).
        if self.conversation.picker.synced_sticker_refs.is_none() {
            let rows = self
                .session
                .live
                .as_ref()
                .and_then(|s| s.store.as_ref())
                .and_then(|store| store.sticker_refs_by_filehash().ok())
                .unwrap_or_default();
            self.conversation.picker.synced_sticker_refs = Some(rows);
        }
        let scan = self.conversation.picker.synced_sticker_refs.clone().unwrap_or_default();
        // Both sections follow the scan's newest-first order:
        // favorites by their newest archived occurrence, and
        // recents as the scan minus the occurrences the
        // synced removals cover (a removal covers the uses
        // at or before its own point; a later use is recent
        // again), bounded so the section
        // stays a strip.
        let favorites: Vec<String> = scan
            .iter()
            .map(|(hash, _, _)| hash.clone())
            .filter(|hash| self.session.synced_sticker_favorites.contains(hash))
            .collect();
        let recents: Vec<String> = scan
            .iter()
            .filter(|(hash, _, ts)| {
                !crate::live::recent_sticker_suppressed(
                    &self.session.synced_recent_sticker_removals,
                    hash,
                    *ts,
                )
            })
            .map(|(hash, _, _)| hash.clone())
            .take(SYNCED_RECENTS_CAP)
            .collect();
        let t = self.shell.tokens;
        if !favorites.is_empty() {
            section_label(ui, t, &crate::i18n::t("pickers.favorites"));
            self.synced_sticker_row(ui, &favorites, &scan);
        }
        if !recents.is_empty() {
            section_label(ui, t, &crate::i18n::t("pickers.recents"));
            self.synced_sticker_row(ui, &recents, &scan);
        }
        if !favorites.is_empty() || !recents.is_empty() {
            ui.add_space(SP_2_5);
        }
    }

    /// One synced section's tiles. A resolved tile with no
    /// bytes yet queues its by-reference fetch on first sight
    /// (once: the in-flight and failed sets remember), under
    /// a small in-flight budget the row refills as fetches
    /// settle; when the bytes land, the tile paints the
    /// sticker, and a click sends it through the picker's
    /// sticker send. A tile whose fetch failed is not
    /// drawn at all: the reference is dead for this
    /// session (the CDN answered 403/404), and an inert
    /// placeholder that ignores clicks only reads as a
    /// sticker that never loads.
    fn synced_sticker_row(
        &mut self,
        ui: &mut egui::Ui,
        hashes: &[String],
        scan: &[(String, backend::StickerRef, i64)],
    ) {
        let t = self.shell.tokens;
        let to_fetch = synced_sticker_fetch_plan(
            hashes,
            scan,
            |hash| {
                self.conversation.picker.synced_sticker_textures.get(hash).is_none()
                    && !self.conversation.picker.synced_sticker_bytes.contains_key(hash)
                    && !self.conversation.picker.synced_sticker_fetching.contains(hash)
                    && !self.conversation.picker.synced_sticker_failed.contains(hash)
            },
            self.conversation.picker.synced_sticker_fetching.len(),
        );
        let mut to_send: Option<Vec<u8>> = None;
        ui.horizontal_wrapped(|ui| {
            for hash in hashes {
                if self.conversation.picker.synced_sticker_failed.contains(hash) {
                    continue;
                }
                let texture_id =
                    self.conversation.picker.synced_sticker_textures.get(hash).map(|h| h.id());
                let clicked = match texture_id {
                    Some(id) => tile_add(ui, t, |ui| {
                        let resp = ui.add(egui::Button::image(egui::load::SizedTexture::new(
                            id,
                            Vec2::new(52.0, 52.0),
                        )));
                        super::picker_cells::tile_label(&resp, crate::i18n::t("stickers.sticker"));
                        resp.on_hover_text(crate::i18n::t("stickers.sticker")).clicked()
                    }),
                    None => tile_add(ui, t, |ui| {
                        // Two no-texture states share this
                        // tile. While the by-reference fetch
                        // is still in flight the tile spins
                        // (the pack tiles' wait-tile language,
                        // staggered by the tile's hash, frozen
                        // under Motion Off) and senses hover
                        // only: a click has nothing to send
                        // yet, so the tile must not promise
                        // one. Once the bytes have landed
                        // without producing a texture the
                        // decode has failed, and it will not
                        // be retried: the landing handler
                        // decodes once, and the fetch plan
                        // never refetches a hash that holds
                        // bytes. That tile therefore comes to
                        // rest at full strength with the pack
                        // tiles' failed look, border included,
                        // and takes clicks after all: the
                        // bytes themselves still send, exactly
                        // as a pack tile whose preview failed
                        // still sends its file. Before this
                        // distinction existed the failed tiles
                        // rested forever, indistinguishable
                        // from stickers still on their way.
                        let landed =
                            self.conversation.picker.synced_sticker_bytes.contains_key(hash);
                        let sense =
                            if landed { egui::Sense::click() } else { egui::Sense::hover() };
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(52.0, 52.0), sense);
                        // Loading is the native wait tile: soft
                        // gray rounded square, circular spinner.
                        // No skeleton glimmer anywhere (owner,
                        // 9 Dec 2026).
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(12),
                            rgb(core::theme::mix(t.bg_panel_alt, t.border, 0.35)),
                        );
                        if !landed {
                            let spin =
                                egui::Rect::from_center_size(rect.center(), Vec2::splat(20.0));
                            let mut slot = ui.new_child(egui::UiBuilder::new().max_rect(spin));
                            crate::widgets::spinner(&mut slot, 16.0);
                        }
                        if landed {
                            ui.painter().rect_stroke(
                                rect,
                                CornerRadius::same(tokens::RADIUS_SMALL),
                                egui::Stroke::new(
                                    1.0_f32,
                                    rgb(core::theme::mix(t.border, t.text_faint, 0.45)),
                                ),
                                egui::StrokeKind::Inside,
                            );
                            super::picker_cells::tile_label(
                                &resp,
                                crate::i18n::t("stickers.sticker"),
                            );
                        }
                        resp.clicked()
                    }),
                };
                if clicked {
                    // A click sends only when the bytes are
                    // already in; a tile still fetching has
                    // nothing to send yet.
                    if let Some(bytes) = self.conversation.picker.synced_sticker_bytes.get(hash) {
                        to_send = Some(bytes.clone());
                    }
                }
            }
        });
        for (filehash, sticker_ref) in to_fetch {
            if self.send_backend_outcome(backend::BackendCommand::FetchStickerByRef {
                filehash: filehash.clone(),
                sticker_ref,
            }) {
                self.conversation.picker.synced_sticker_fetching.insert(filehash);
            }
        }
        if let Some(bytes) = to_send {
            self.send_sticker_bytes(ui.ctx(), bytes);
        }
    }

    fn picker_stickers_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.shell.tokens;
        // Native sticker search, over the names this client
        // actually holds: local pack names and sticker file
        // names. A pack whose name matches keeps all its
        // stickers; otherwise only matching stickers stay.
        // The synced favorites/recents carry no names, so
        // they stand aside while searching rather than
        // pretending to be searched.
        crate::widgets::search_pill(
            ui,
            t,
            egui::Id::unique("sticker_search"),
            &crate::i18n::t("pickers.search_hint"),
            &crate::i18n::t("search.clear"),
            &mut self.conversation.picker.sticker_search,
        );
        ui.add_space(SP_1);
        let query = self.conversation.picker.sticker_search.trim().to_owned();
        // Without a search the packs move out for the draw
        // and back after it: cloning every pack and sticker
        // path per frame was the tab's standing cost. A
        // search filters a clone, because retaining must not
        // destroy the unfiltered list.
        let searching = !query.is_empty();
        let mut packs = if searching {
            self.conversation.picker.sticker_packs.clone()
        } else {
            std::mem::take(&mut self.conversation.picker.sticker_packs)
        };
        if searching {
            packs.retain_mut(|pack| {
                if crate::rich_ui::emoji::sticker_name_matches(&pack.name, &query) {
                    return true;
                }
                pack.stickers.retain(|sticker| {
                    let name = sticker
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    crate::rich_ui::emoji::sticker_name_matches(&name, &query)
                });
                !pack.stickers.is_empty()
            });
        }
        // The synced sections sit above the local packs,
        // separate from them: favorites and recents are the
        // account's stickers, the packs below are this
        // device's files.
        // The whole tab scrolls, like the emoji
        // tab: without a scroll area the content (synced
        // sections and packs) grew the panel
        // past its 340 px and out over the composer, where
        // it ate the send button's clicks.
        let missing = crate::widgets::show_scroll_area(
            ui,
            "stickers_grid",
            egui::ScrollArea::vertical(),
            |ui| {
                if self.session.live_mode && query.is_empty() {
                    self.synced_sticker_sections(ui);
                }
                if packs.is_empty() {
                    crate::empty_states::inline(
                        ui,
                        t,
                        crate::empty_states::Pictogram::Media,
                        &crate::i18n::t(if query.is_empty() {
                            "pickers.no_packs_yet"
                        } else {
                            "search.no_results"
                        }),
                    );
                }
                // Stickers with no texture yet, queued for the preview
                // worker after the draw. The draw path only binds
                // already-decoded textures; reading and decoding happen
                // on the worker (see extras::request_sticker_previews).
                let mut missing: Vec<std::path::PathBuf> = Vec::new();
                for pack in &packs {
                    // The pack header opens the pack view, the
                    // same surface a sticker bubble click opens:
                    // the pack's name, icon and full grid. It
                    // reads as the door it is: a full-width row
                    // with the hover wash, the sticker count
                    // the pack actually holds, and the chevron
                    // the other drill-in rows wear. A bare text
                    // button gave no sign it opened anything.
                    let (head_rect, head_resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 32.0),
                        egui::Sense::click(),
                    );
                    let head_hov = crate::anim::hover_factor(
                        ui,
                        ("sticker_pack_head", &pack.name),
                        head_resp.hovered(),
                    );
                    if head_hov > 0.001 {
                        ui.painter().rect_filled(
                            head_rect,
                            CornerRadius::same(t.radius.micro),
                            rgb(core::theme::mix(t.bg_panel, t.bg_panel_alt, head_hov)),
                        );
                    }
                    if head_resp.has_focus() {
                        ui.painter().rect_stroke(
                            head_rect.shrink(0.75),
                            CornerRadius::same(t.radius.micro),
                            egui::Stroke::new(1.5_f32, rgb(t.accent)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.painter().text(
                        egui::pos2(head_rect.left() + 4.0, head_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        &pack.name,
                        crate::theme::medium(crate::tokens::TEXT_LABEL),
                        rgb(t.text_primary),
                    );
                    ui.painter().text(
                        egui::pos2(head_rect.right() - 24.0, head_rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        pack.stickers.len().to_string(),
                        egui::FontId::proportional(crate::tokens::TEXT_LABEL),
                        rgb(t.text_faint),
                    );
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::ChevronRight,
                        egui::pos2(head_rect.right() - 10.0, head_rect.center().y),
                        16.0,
                        rgb(core::theme::mix(t.text_faint, t.text_secondary, head_hov)),
                        rgb(t.bg_panel),
                    );
                    super::picker_cells::tile_label(&head_resp, pack.name.clone());
                    if head_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.open_sticker_pack(pack);
                    }
                    ui.horizontal_wrapped(|ui| {
                        for sticker in &pack.stickers {
                            let name = sticker
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let texture_id = self
                                .conversation
                                .picker
                                .sticker_textures
                                .get(sticker)
                                .map(|h| h.id());
                            if texture_id.is_none()
                                && !self.conversation.picker.sticker_pending.contains(sticker)
                                && !self.conversation.picker.sticker_failures.still_failed(sticker)
                            {
                                missing.push(sticker.clone());
                            }
                            let clicked = match texture_id {
                                Some(id) => tile_add(ui, t, |ui| {
                                    let resp = ui.add(egui::Button::image(
                                        egui::load::SizedTexture::new(id, Vec2::new(52.0, 52.0)),
                                    ));
                                    super::picker_cells::tile_label(&resp, name.clone());
                                    resp.on_hover_text(&name).clicked()
                                }),
                                None => tile_add(ui, t, |ui| {
                                    // No art yet: the tile speaks the
                                    // picker's wait-tile language instead of
                                    // wearing a stock button (a pending
                                    // preview pulses, a failed one rests
                                    // static), and it still sends on
                                    // click, as before.
                                    let failed = self
                                        .conversation
                                        .picker
                                        .sticker_failures
                                        .still_failed(sticker);
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(52.0, 52.0),
                                        egui::Sense::click(),
                                    );
                                    // Soft gray rounded tile plus
                                    // spinner while fetching; a failed
                                    // preview rests static.
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(12),
                                        rgb(core::theme::mix(t.bg_panel_alt, t.border, 0.35)),
                                    );
                                    if !failed {
                                        let spin = egui::Rect::from_center_size(
                                            rect.center(),
                                            Vec2::splat(20.0),
                                        );
                                        let mut slot =
                                            ui.new_child(egui::UiBuilder::new().max_rect(spin));
                                        crate::widgets::spinner(&mut slot, 16.0);
                                    }
                                    // The stroke follows the fill's
                                    // 12 pt radius (the micro radius
                                    // poked past the corners) in the
                                    // stepped edge tone tile_add
                                    // gives the textured tiles.
                                    ui.painter().rect_stroke(
                                        rect,
                                        CornerRadius::same(tokens::RADIUS_SMALL),
                                        egui::Stroke::new(
                                            1.0_f32,
                                            rgb(core::theme::mix(t.border, t.text_faint, 0.45)),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    super::picker_cells::tile_label(&resp, name.clone());
                                    resp.on_hover_text(&name).clicked()
                                }),
                            };
                            if clicked {
                                self.send_sticker(ui.ctx(), sticker, &name);
                            }
                        }
                    });
                }
                missing
            },
        )
        .inner;
        if !searching {
            self.conversation.picker.sticker_packs = packs;
        }
        self.request_sticker_previews(missing);
    }

    /// Photos for the forward picker's target rows, resolved
    /// up front through the shared funnel: the resolver needs
    /// `&mut App`, and the rows paint inside closures that
    /// only borrow the painter. One entry per target chat
    /// whose picture the funnel resolves (a DM's portrait, a
    /// group's or channel's own picture in a live session);
    /// every other row keeps the painted fallback it has
    /// today.
    pub(crate) fn forward_photos(
        &mut self,
        ctx: &egui::Context,
    ) -> std::collections::HashMap<u64, crate::widgets::AvatarPhoto> {
        let current = self.chatlist.selected_chat;
        // Identity tuples only: cloning every chat (message
        // history included) to resolve avatars was the
        // forward picker's per-frame cost, and the funnel
        // reads nothing but id, kind and title.
        let targets: Vec<(u64, core::model::ChatKind, String)> = self
            .chatlist
            .chats
            .iter()
            .filter(|c| c.id != current)
            .map(|c| (c.id, c.kind, c.title.clone()))
            .collect();
        let mut photos = std::collections::HashMap::with_capacity(targets.len());
        for (id, kind, title) in &targets {
            photos.insert(*id, self.chat_avatar_state_for(ctx, *id, *kind, title));
        }
        photos
    }

    /// The forward picker's target rows: every chat but the
    /// open one, carrying its display title (the self chat's
    /// "(You)" form), seed, kind and resolved photo.
    fn forward_targets(
        &mut self,
        ctx: &egui::Context,
    ) -> Vec<(u64, String, u8, bool, crate::widgets::AvatarPhoto)> {
        let current = self.chatlist.selected_chat;
        let photos = self.forward_photos(ctx);
        self.chatlist
            .chats
            .iter()
            .filter(|c| c.id != current)
            .map(|c| {
                (
                    c.id,
                    self.display_chat_title(c),
                    c.avatar_seed,
                    c.kind == core::model::ChatKind::Group,
                    photos.get(&c.id).copied().unwrap_or_default(),
                )
            })
            .collect()
    }

    /// Opens the forward picker over one message, from a
    /// fresh draft: the picks and the search from any
    /// earlier forward are dropped, so a reopened picker
    /// never inherits them.
    pub(crate) fn open_forward_picker(&mut self, msg_id: u64) {
        self.conversation.forward_targets.clear();
        self.conversation.forward_search.clear();
        self.conversation.forward_from = Some(msg_id);
    }

    /// The forward target picker: the native "Forward
    /// message to" modal: a search field, the recent chats
    /// in a section, multi-select with the accent check disc
    /// on picked rows, the picked chats as removable chips,
    /// and the round green send button once at least one
    /// chat is picked. A row tap toggles the pick; only the
    /// send button forwards, to every picked chat at once.
    pub(crate) fn draw_forward_picker(&mut self, ctx: &egui::Context) {
        let t = self.shell.tokens;
        if let Some(id) = self.conversation.forward_from {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("forward_snap"), id));
        }
        let Some(fwd_p) = crate::anim::popup_phase(
            ctx,
            "forward_picker",
            self.conversation.forward_from.is_some(),
        ) else {
            return;
        };
        let exiting = self.conversation.forward_from.is_none();
        let Some(msg_id) = ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("forward_snap"))) else {
            return;
        };
        let targets = self.forward_targets(ctx);
        // The search text is drafted locally and written
        // back after the draw, so the field below borrows
        // no app state while the popup closure runs.
        let mut query = self.conversation.forward_search.clone();
        let picked = self.conversation.forward_targets.clone();
        // The picked rows' display data, cloned out up
        // front for the chips strip (the rows paint inside
        // closures that only borrow the painter).
        let picked_rows: Vec<(u64, String, u8, bool, crate::widgets::AvatarPhoto)> = picked
            .iter()
            .filter_map(|id| targets.iter().find(|(tid, _, _, _, _)| tid == id).cloned())
            .collect();
        let shown: Vec<&(u64, String, u8, bool, crate::widgets::AvatarPhoto)> = targets
            .iter()
            .filter(|(_, title, _, _, _)| forward_target_matches(title, &query))
            .collect();
        let searching = !query.trim().is_empty();
        let list_h = forward_target_list_height(shown.len(), searching);
        let mut toggled: Option<u64> = None;
        let mut cap_hit = false;
        let mut removed: Option<u64> = None;
        let mut send = false;
        let mut close = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if crate::widgets::dialog_backdrop(ctx, "forward_picker", t, fwd_p) && !exiting {
            close = true;
        }
        egui::Area::new(egui::Id::unique("forward_picker"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if fwd_p < 0.999 {
                    ui.set_opacity(fwd_p);
                }
                show_popup(self.dialog_frame(), self.shell.tokens, ui, |ui| {
                    // The footer is laid out first
                    // (bottom-up) so the list above it gets
                    // the remaining height: the send button
                    // sits at the dialog's bottom right once
                    // at least one chat is picked, the same
                    // wrap the new-group participant picker
                    // uses. The whole dialog is disabled while
                    // it exits, send button included.
                    ui.add_enabled_ui(!exiting, |ui| {
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            if !picked.is_empty() {
                                ui.add_space(SP_2);
                                if forward_send_button(ui, t) {
                                    send = true;
                                }
                            }
                            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                ui.set_width(crate::widgets::dialog_content_width(ctx));
                                crate::widgets::dialog_title(ui, &crate::i18n::t("forward.title"));
                                ui.add_space(SP_2);
                                crate::widgets::search_pill(
                                    ui,
                                    t,
                                    egui::Id::unique("forward_search"),
                                    &crate::i18n::t("forward.search"),
                                    &crate::i18n::t("search.clear"),
                                    &mut query,
                                );
                                if !picked_rows.is_empty() {
                                    if let Some(id) = forward_picked_chips(ui, t, &picked_rows) {
                                        removed = Some(id);
                                    }
                                }
                                let list_out = ui.allocate_ui_with_layout(
                                    egui::vec2(crate::widgets::dialog_content_width(ctx), list_h),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| forward_target_list(ui, t, &shown, &picked, searching),
                                );
                                if let Some(id) = list_out.inner {
                                    toggled = Some(id);
                                }
                            });
                        });
                    });
                });
            });
        crate::anim::menu_transform(
            ctx,
            egui::Id::unique("forward_picker"),
            ctx.content_rect().center(),
            fwd_p,
        );
        self.conversation.forward_search = query;
        if let Some(id) = toggled {
            if !toggle_forward_target(&mut self.conversation.forward_targets, id) {
                cap_hit = true;
            }
        }
        if cap_hit {
            self.shell.notice = Some(Notice::info(crate::i18n::t("forward.limit_five")));
        }
        if let Some(id) = removed {
            self.conversation.forward_targets.retain(|t| *t != id);
        }
        if send {
            for target in self.conversation.forward_targets.clone() {
                self.do_forward(msg_id, target);
            }
            close = true;
        }
        if close {
            self.conversation.forward_from = None;
            self.conversation.forward_targets.clear();
            self.conversation.forward_search.clear();
        }
    }

    /// Sends one sticker from the picker. Demo: a sticker
    /// bubble in the demo conversation. Live: the pack file is
    /// converted to a 512x512 WebP and sent through the
    /// backend; the echo bubble is replaced by the backend's
    /// own upsert when it lands.
    pub(crate) fn send_sticker(&mut self, ctx: &egui::Context, path: &std::path::Path, name: &str) {
        if !self.session.live_mode {
            self.send_demo_sticker(path, name);
            return;
        }
        let Some(jid) = self.live_jid(self.chatlist.selected_chat) else {
            self.shell.notice = Some(Notice::info(crate::i18n::t("attach.open_live_first")));
            return;
        };
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.shell.notice =
                    Some(Notice::error(format!("Could not read the sticker file: {e}")));
                return;
            }
        };
        let webp = match sticker_webp(&bytes) {
            Ok(w) => w,
            Err(e) => {
                self.shell.notice = Some(Notice::error(format!("Sticker: {e}")));
                return;
            }
        };
        self.send_sticker_webp(ctx, jid, webp);
        self.conversation.picker.open = false;
    }

    /// Sends one sticker whose WebP bytes are already in hand:
    /// a synced favorite or recent, whose bytes were fetched
    /// by reference, so there is no pack file to read or
    /// convert. Live only; the caller checks the mode.
    pub(crate) fn send_sticker_bytes(&mut self, ctx: &egui::Context, webp: Vec<u8>) {
        let Some(jid) = self.live_jid(self.chatlist.selected_chat) else {
            self.shell.notice = Some(Notice::info(crate::i18n::t("attach.open_live_first")));
            return;
        };
        self.send_sticker_webp(ctx, jid, webp);
        self.conversation.picker.open = false;
    }

    /// The live sticker send's shared tail: the WebP goes out
    /// as a sticker media send, and the local echo is a
    /// sticker bubble whose texture is seeded from the very
    /// bytes sent, so the echo paints the sticker at once
    /// instead of waiting for a fetch of the message it
    /// becomes.
    fn send_sticker_webp(&mut self, ctx: &egui::Context, jid: String, webp: Vec<u8>) {
        let texture = crate::media::decode_photo(ctx, &webp);
        let proto_id = backend::mint_message_id();
        let dispatched = self.send_backend_outcome(backend::BackendCommand::SendMedia {
            chat_jid: jid.clone(),
            send_id: Some(proto_id.clone()),
            kind: backend::MediaKind::Sticker,
            data: webp,
            mime: "image/webp".to_owned(),
            caption: String::new(),
            file_name: None,
            gif_playback: false,
            seconds: 0,
            view_once: false,
            ephemeral_secs: self.ephemeral_secs_of(self.chatlist.selected_chat),
        });
        let echo_id = self.echo_live_media(
            self.chatlist.selected_chat,
            MessageKind::Sticker,
            "Sticker",
            &proto_id,
        );
        if !dispatched {
            self.fail_chat_sending_echo(&jid, &proto_id);
        }
        if let Some(tex) = texture {
            // The texture binds to the echo's own id, the photo
            // echo's seeding arrangement.
            self.media.textures.insert(echo_id, tex);
        }
    }

    /// The demo sticker send: files the sticker as a sticker
    /// bubble in the demo conversation, not as a photo, and
    /// carries the picker's decoded texture over to the
    /// bubble's id when the picker has one, so the bubble
    /// paints the sticker it sent.
    fn send_demo_sticker(&mut self, path: &std::path::Path, name: &str) {
        self.conversation.sent_counter += 1;
        let id = 900 + self.conversation.sent_counter;
        let msg =
            Message { kind: MessageKind::Sticker, ..Message::mine(id, String::new(), "19:36") };
        self.conversation.conversation.push(msg.clone());
        let chat_id = self.chatlist.selected_chat;
        if let Some(chat) = self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
            chat.messages.push(msg);
            chat.preview = format!("Sticker: {name}");
        }
        if let Some(tex) = self.conversation.picker.sticker_textures.get(path) {
            let tex = tex.clone();
            self.media.textures.insert(id, tex);
        }
        self.conversation.picker.open = false;
    }

    /// Pushes the local echo for a live media send into the live
    /// mirror and the archive, filed under the protocol ID minted
    /// at compose time (the pattern `send_live_text` uses): the
    /// backend upsert for the same message replaces the row when
    /// it arrives, and a quit before it lands cannot lose a send
    /// the server already accepted. Returns the echo's app ID so
    /// callers can bind pixels to the same bubble.
    pub(crate) fn echo_live_media(
        &mut self,
        chat_id: u64,
        kind: MessageKind,
        body: &str,
        proto_id: &str,
    ) -> u64 {
        self.conversation.sent_counter += 1;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        // The echo expires on the chat's timer just like the
        // backend upsert that replaces it.
        let timer = self.ephemeral_secs_of(chat_id);
        let expires_at =
            if timer > 0 { u64::try_from(now + i64::from(timer)).unwrap_or(0) } else { 0 };
        let jid = self.live_jid(chat_id);
        let echo_id = jid.as_ref().map_or(9_000_000 + self.conversation.sent_counter, |j| {
            crate::live::message_id(j, proto_id)
        });
        let echo = Message {
            kind: kind.clone(),
            delivery: Some(core::model::Delivery::Sending),
            expires_at,
            ..Message::mine(echo_id, body.to_owned(), "…")
        };
        if jid.is_some() {
            self.session.protocol_ids.insert(echo_id, proto_id.to_owned());
        }
        self.push_local_message(chat_id, now, echo);
        if let Some(session) = &mut self.session.live {
            if let (Some(store), Some(jid)) = (&session.store, &jid) {
                let mut archived = backend::LiveMessage::text(
                    proto_id.to_owned(),
                    jid.clone(),
                    None,
                    body.to_owned(),
                    now,
                    true,
                );
                archived.kind = live_kind_for_media_echo(&kind);
                archived.delivery = Some(backend::DeliveryState::Sending);
                archived.view_once = matches!(
                    &kind,
                    MessageKind::Image { view_once: true, .. }
                        | MessageKind::Video { view_once: true, .. }
                );
                if let MessageKind::Document { name, .. } = &kind {
                    archived.document_name = Some(name.clone());
                }
                if timer > 0 {
                    archived.expires_at = now + i64::from(timer);
                }
                let _ = store.upsert_message(&archived, 0);
            }
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
        echo_id
    }
}

#[cfg(test)]
#[path = "pickers_tests.rs"]
mod tests;

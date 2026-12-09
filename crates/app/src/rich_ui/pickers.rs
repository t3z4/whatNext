//! Pickers and media sending: the emoji/sticker picker, the forward picker, and the media send paths behind them.

use super::picker_cells::{emoji_button, section_label};
use super::*;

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
        // The panel anchors to the composer's left edge (the
        // conversation column's left edge, never a hard-coded
        // screen offset: ); the vertical slot is
        // unchanged (bottom-470, 340 panel).
        let left = crate::state::composer_left(screen, self.shell.single_pane, self.shell.portrait);
        // Fake-frost underlay behind the panel: the panel's outer
        // size is its 340 px content plus the popup frame's
        // margins, and the underlay rect pads it a little on every
        // side. Painted on the background layer, it deepens the
        // frost under the near-opaque panel fill so stream text
        // stops bleeding through in two layers.
        let underlay = egui::Rect::from_min_size(
            egui::Pos2::new(left - 10.0, screen.bottom() - 470.0 - 10.0),
            Vec2::new(364.0 + 20.0, 360.0 + 20.0),
        );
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
            .fixed_pos(egui::Pos2::new(left, screen.bottom() - 470.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                show_popup(self.popup_frame(), self.shell.tokens, ui, |ui| {
                    if picker_p < 0.999 {
                        ui.set_opacity(picker_p);
                    }
                    ui.set_width(340.0);
                    ui.set_height(340.0);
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
        // The shared search pill; filtering lowercases the query.
        // The query keeps the case the user typed; matching
        // folds case itself (emoji::matches).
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
        // ArrowDown from the search field enters the grid
        // at its first cell; the grid then walks by column.
        crate::widgets::list_nav_begin(
            ui.ctx(),
            "emoji_grid",
            Some(egui::Id::unique("emoji_search")),
            None,
            176.0,
        );
        ui.vertical(|ui| {
            crate::widgets::show_scroll_area(
                ui,
                "emoji_grid",
                egui::ScrollArea::vertical().max_height(176.0),
                |ui| {
                    ui.set_width(340.0);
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
        crate::widgets::list_nav_end(ui.ctx(), "emoji_grid");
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
                        crate::widgets::list_nav_register(ui, &resp);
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
                            CornerRadius::same(tokens::RADIUS_SMALL),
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
                            crate::widgets::list_nav_register(ui, &resp);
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
        crate::widgets::list_nav_begin(
            ui.ctx(),
            "stickers_grid",
            Some(egui::Id::unique("sticker_search")),
            None,
            ui.available_height(),
        );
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
                                    crate::widgets::list_nav_register(ui, &resp);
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
                                        CornerRadius::same(tokens::RADIUS_SMALL),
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
                                    crate::widgets::list_nav_register(ui, &resp);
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
        crate::widgets::list_nav_end(ui.ctx(), "stickers_grid");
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

/// The archive kind a live media echo is filed under: the
/// persisted form of the echo's bubble kind, so a restart
/// restores the same bubble the mirror showed.
fn live_kind_for_media_echo(kind: &MessageKind) -> backend::LiveMessageKind {
    use backend::{LiveMessageKind, MediaKind};
    match kind {
        MessageKind::Image { caption, .. } => LiveMessageKind::Media {
            media: MediaKind::Photo,
            caption: caption.clone(),
            seconds: 0,
            size_bytes: 0,
        },
        MessageKind::Video { caption, secs, .. } => LiveMessageKind::Media {
            media: MediaKind::Video,
            caption: caption.clone(),
            seconds: *secs,
            size_bytes: 0,
        },
        MessageKind::Document { name, size_bytes, .. } => LiveMessageKind::Media {
            media: MediaKind::Document,
            caption: name.clone(),
            seconds: 0,
            size_bytes: *size_bytes,
        },
        MessageKind::Voice { secs, .. } => LiveMessageKind::Media {
            media: MediaKind::Voice,
            caption: String::new(),
            seconds: *secs,
            size_bytes: 0,
        },
        MessageKind::Audio { name, secs, size_bytes } => LiveMessageKind::Media {
            media: MediaKind::Audio,
            caption: name.clone(),
            seconds: *secs,
            size_bytes: *size_bytes,
        },
        MessageKind::Sticker => LiveMessageKind::Media {
            media: MediaKind::Sticker,
            caption: String::new(),
            seconds: 0,
            size_bytes: 0,
        },
        MessageKind::Location { name, latitude, longitude } => LiveMessageKind::Location {
            name: name.clone(),
            latitude: *latitude,
            longitude: *longitude,
        },
        MessageKind::Contact { name, phone } => {
            LiveMessageKind::Contact { name: name.clone(), phone: phone.clone() }
        }
        _ => LiveMessageKind::Other(String::new()),
    }
}

/// The most recents the picker's synced Recents section
/// shows: the section is a strip above the local packs, not
/// a second archive browser.
const SYNCED_RECENTS_CAP: usize = 40;

/// How many by-reference sticker fetches may be in
/// flight at once across the synced sections. Opening
/// the tab used to queue one fetch per unresolved tile
/// in a single burst (46 within milliseconds in one
/// reported session, most of them dead references the
/// CDN rejected at once); the rows refill this budget
/// as fetches settle.
const SYNCED_STICKER_FETCH_BUDGET: usize = 6;

/// Plans one draw's by-reference sticker fetches: the
/// hashes that still need their bytes, in row order,
/// limited to the in-flight budget that is still free.
/// Pure, so the burst shape is testable without a UI.
fn synced_sticker_fetch_plan(
    hashes: &[String],
    scan: &[(String, backend::StickerRef, i64)],
    mut needs_fetch: impl FnMut(&str) -> bool,
    in_flight: usize,
) -> Vec<(String, backend::StickerRef)> {
    let mut budget = SYNCED_STICKER_FETCH_BUDGET.saturating_sub(in_flight);
    let mut plan = Vec::new();
    for hash in hashes {
        if budget == 0 {
            break;
        }
        if !needs_fetch(hash) {
            continue;
        }
        if let Some((_, reference, _)) = scan.iter().find(|(h, _, _)| h == hash) {
            plan.push((hash.clone(), reference.clone()));
            budget -= 1;
        }
    }
    plan
}

/// Converts a sticker image (the packs render PNG) into the WebP
/// form WhatsApp stickers use: square 512x512, transparent
/// background preserved, image fitted inside without distortion.
pub(crate) fn sticker_webp(bytes: &[u8]) -> Result<Vec<u8>, String> {
    // Sticker source bytes can come from an imported pack, so
    // they decode under the shared dimension limits.
    let img = crate::extras::decode_image_limited(bytes)
        .ok_or_else(|| "not a readable image, or it exceeds the size limits".to_owned())?;
    let fitted = img.resize(512, 512, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(512, 512);
    let x = (512u32.saturating_sub(fitted.width())) / 2;
    let y = (512u32.saturating_sub(fitted.height())) / 2;
    image::imageops::overlay(&mut canvas, &fitted.to_rgba8(), i64::from(x), i64::from(y));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(canvas)
        .write_to(&mut out, image::ImageFormat::WebP)
        .map_err(|e| format!("WebP encode failed: {e}"))?;
    Ok(out.into_inner())
}

/// WhatsApp's per-forward cap: one forwarded message goes
/// to at most five chats at once.
pub(crate) const FORWARD_MAX_TARGETS: usize = 5;

/// Whether one forward target matches the picker's search:
/// a case-insensitive substring of the chat title, with an
/// empty query matching every target. Pure, so the filter is
/// testable without a UI.
fn forward_target_matches(title: &str, query: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    title.to_lowercase().contains(&query.to_lowercase())
}

/// Toggles one chat id in the forward picker's pick list, in
/// pick order. Returns false when the pick would pass the
/// five-chat cap, leaving the list untouched; the caller
/// reports the refusal. Pure, so the cap is testable without
/// a UI.
fn toggle_forward_target(targets: &mut Vec<u64>, id: u64) -> bool {
    if let Some(pos) = targets.iter().position(|t| *t == id) {
        targets.remove(pos);
        true
    } else if targets.len() >= FORWARD_MAX_TARGETS {
        false
    } else {
        targets.push(id);
        true
    }
}

/// One picked chat's chip on the forward picker: the chat's
/// photo (or initials avatar), the name, and a trailing x,
/// on a pill. Returns true when the x is clicked (the pick
/// is removed). The new-group participant picker's chip,
/// repainted for a chat instead of a contact.
fn forward_target_chip(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    title: &str,
    seed: u8,
    group: bool,
    photo: crate::widgets::AvatarPhoto,
) -> bool {
    let mut remove = false;
    egui::Frame::new()
        .fill(rgb(t.bg_panel_alt))
        .corner_radius(egui::CornerRadius::same(tokens::rich::CHIP_RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                crate::widgets::paint_avatar_state(
                    ui.painter(),
                    rect.center(),
                    12.0,
                    title,
                    group,
                    seed,
                    photo,
                );
                // Long names truncate in the chip; the full
                // name stays on hover and in the label below.
                ui.scope(|ui| {
                    ui.set_max_width(180.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(title)
                                .size(tokens::rich::BODY_SIZE)
                                .color(rgb(t.text_primary)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(title);
                });
                // 24 pt hit target, the WCAG 2.5.8 AA floor.
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                if resp.has_focus() {
                    ui.painter().circle_stroke(
                        rect.center(),
                        11.25,
                        egui::Stroke::new(1.5_f32, rgb(t.accent)),
                    );
                }
                crate::icons::draw(
                    ui.painter(),
                    crate::icons::Icon::X,
                    rect.center(),
                    crate::icons::SIZE_BADGE,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel_alt),
                );
                let remove_label = crate::i18n::tf("common.remove_named", "name", title);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, remove_label.clone())
                });
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(remove_label)
                    .clicked()
                {
                    remove = true;
                }
            });
        });
    remove
}

/// The forward picker's round green send button: the
/// native forward affordance, a 48 px accent disc with a
/// light send glyph, at the dialog's bottom right. Returns
/// true when clicked. The new-group flow's action button,
/// with the send glyph instead of the next check.
fn forward_send_button(ui: &mut egui::Ui, t: core::theme::Tokens) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::click());
    ui.painter().circle_filled(rect.center(), 24.0, rgb(t.accent));
    crate::icons::draw(
        ui.painter(),
        crate::icons::Icon::Send,
        rect.center(),
        // Derived scale: half the 48 px hit box, the FAB's
        // own proportion.
        24.0,
        rgb(t.on_accent()),
        rgb(t.accent),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One forward target row: the avatar slot is part of the
/// row itself, covered by its wash and click, with the
/// accent check disc on a picked row and nothing at all on
/// an unpicked one. Returns true when clicked (a click
/// toggles the pick; nothing forwards here).
#[allow(clippy::too_many_arguments)]
fn forward_target_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    id: u64,
    title: &str,
    seed: u8,
    group: bool,
    photo: crate::widgets::AvatarPhoto,
    selected: bool,
) -> bool {
    let row = crate::widgets::list_row(
        ui,
        t,
        ("forward_target", id),
        36.0,
        selected,
        egui::Sense::click(),
    );
    let center = egui::pos2(row.rect.left() + 13.0, row.rect.center().y);
    // A chat with a resolved photo wears it, clipped to
    // the disc the same way the chat list's photo branch
    // paints it. The rest keep the same no-photo avatar the
    // chat list paints for this chat (the initial in the
    // identity's tint pair, the group tile for groups).
    crate::widgets::paint_avatar_state(ui.painter(), center, 13.0, title, group, seed, photo);
    // The title stops short of the check disc's zone at
    // the right edge, so a long name never runs under it.
    ui.painter().text(
        egui::pos2(row.rect.left() + 36.0, row.rect.center().y),
        egui::Align2::LEFT_CENTER,
        crate::widgets::ellipsize(
            ui,
            title,
            crate::theme::medium(tokens::TEXT_CAPTION),
            (row.rect.right() - 52.0 - (row.rect.left() + 36.0)).max(0.0),
        ),
        crate::theme::medium(tokens::TEXT_CAPTION),
        rgb(t.text_primary),
    );
    // WhatsApp paints the accent disc with its check on a
    // picked row and nothing at all on an unpicked one.
    if selected {
        let disc = egui::pos2(row.rect.right() - 26.0, row.rect.center().y);
        ui.painter().circle_filled(disc, 11.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            disc,
            crate::icons::SIZE_ROW,
            rgb(t.on_accent()),
            rgb(t.accent),
        );
    }
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The forward picker's list height: the scroll area's
/// viewport, sized to its content up to the 320 pt cap, so
/// the dialog shows eight rows when the roster is long and
/// stays compact when it is short. The Area sizes itself
/// to its content, so without this fixed allocation the
/// viewport collapses to whatever height the area happens
/// to converge on (about four rows in an 800 px window).
/// The pitch is the row height (36) plus the layout's row
/// gap, measured at 38.7 in the headless harness; the
/// section header and the empty state are one spaced label
/// each (SP_2 + a 13 pt line + SP_1).
fn forward_target_list_height(shown: usize, searching: bool) -> f32 {
    const ROW_PITCH: f32 = 39.0;
    const LABEL_BLOCK: f32 = SP_2 + 17.0 + SP_1;
    if shown == 0 {
        return LABEL_BLOCK;
    }
    let header = if searching { 0.0 } else { LABEL_BLOCK };
    (header + shown as f32 * ROW_PITCH).min(320.0)
}

/// The forward picker's target list: the scroll area with
/// the Recent chats section over the unfiltered list (a
/// search shows its matches flat, with no section to
/// name), or the no-match line when the filter is empty.
/// Returns the toggled target, if a row was clicked.
fn forward_target_list(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    shown: &[&(u64, String, u8, bool, crate::widgets::AvatarPhoto)],
    picked: &[u64],
    searching: bool,
) -> Option<u64> {
    let mut toggled = None;
    crate::widgets::show_scroll_area(
        ui,
        "forward_targets",
        egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]),
        |ui| {
            if shown.is_empty() {
                ui.add_space(SP_2);
                crate::empty_states::inline(
                    ui,
                    t,
                    crate::empty_states::Pictogram::Media,
                    &crate::i18n::t("chats.no_match"),
                );
                ui.add_space(SP_1);
                return;
            }
            if !searching {
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(crate::i18n::t("forward.recent_chats"))
                        .size(tokens::rich::BODY_SIZE)
                        .color(rgb(t.text_secondary)),
                );
                ui.add_space(SP_1);
            }
            for target in shown {
                let id = target.0;
                if forward_target_row(
                    ui,
                    t,
                    id,
                    &target.1,
                    target.2,
                    target.3,
                    target.4,
                    picked.contains(&id),
                ) {
                    toggled = Some(id);
                }
            }
        },
    );
    toggled
}

/// The forward picker's picked-chips strip: one removable
/// chip per picked chat, above the target list. Returns the
/// removed target, if a chip's x was clicked.
fn forward_picked_chips(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    picked_rows: &[(u64, String, u8, bool, crate::widgets::AvatarPhoto)],
) -> Option<u64> {
    let mut remove = None;
    ui.add_space(SP_2);
    ui.horizontal_wrapped(|ui| {
        for target in picked_rows {
            if forward_target_chip(ui, t, &target.1, target.2, target.3, target.4) {
                remove = Some(target.0);
            }
        }
    });
    remove
}

#[cfg(test)]
mod tests {
    use super::forward_target_matches;
    use super::sticker_webp;
    use super::synced_sticker_fetch_plan;
    use super::toggle_forward_target;
    use super::Message;
    use super::MessageKind;
    use super::SYNCED_STICKER_FETCH_BUDGET;

    fn scan_of(hashes: &[String]) -> Vec<(String, backend::StickerRef, i64)> {
        hashes
            .iter()
            .map(|h| {
                (
                    h.clone(),
                    backend::StickerRef {
                        direct_path: format!("/{h}"),
                        media_key: vec![0; 32],
                        file_sha256: vec![0; 32],
                        file_enc_sha256: vec![0; 32],
                        file_length: 1,
                    },
                    0,
                )
            })
            .collect()
    }

    /// Opening the tab plans at most the budget of
    /// fetches, however many tiles are unresolved: the
    /// rest wait for later draws as fetches settle.
    #[test]
    fn the_fetch_plan_never_exceeds_the_in_flight_budget() {
        let hashes: Vec<String> = (0..46).map(|i| format!("hash-{i}")).collect();
        let scan = scan_of(&hashes);
        let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, 0);
        assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET);
        assert_eq!(plan[0].0, "hash-0", "the plan keeps the row order");
        let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, 4);
        assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET - 4);
        let plan = synced_sticker_fetch_plan(&hashes, &scan, |_| true, SYNCED_STICKER_FETCH_BUDGET);
        assert!(plan.is_empty(), "a full in-flight set plans nothing new");
    }

    /// Hashes that need nothing (bytes in, in flight, or
    /// failed) never enter the plan and never consume
    /// budget.
    #[test]
    fn the_fetch_plan_skips_hashes_that_need_nothing() {
        let hashes: Vec<String> = (0..10).map(|i| format!("hash-{i}")).collect();
        let scan = scan_of(&hashes);
        let plan = synced_sticker_fetch_plan(&hashes, &scan, |h| h != "hash-0" && h != "hash-1", 0);
        assert_eq!(plan.len(), SYNCED_STICKER_FETCH_BUDGET);
        assert_eq!(plan[0].0, "hash-2", "skipped hashes consume no budget");
        assert!(plan.iter().all(|(h, _)| h != "hash-0" && h != "hash-1"));
    }

    use crate::state::{App, Args};

    /// A demo-mode app with the popup motion off, so the
    /// forward picker paints at its final geometry right
    /// away (the same harness shape as the context menu
    /// tests in menus.rs).
    fn picker_app(ctx: &egui::Context) -> App {
        crate::theme::install_fonts(ctx);
        // The test constructor keeps App::new out of live
        // mode, so no real session starts against this
        // machine's data dir; the test owns the state from
        // here and wants the plain demo roster.
        let mut app = App::new(Args::for_test(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app.chatlist.chats = core::model::demo_chats();
        app.chatlist.selected_chat = 1;
        app
    }

    fn run_picker(
        app: &mut App,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_forward_picker(ctx));
        // No renderer will ever apply this frame's texture
        // deltas; clear them so dropping the output is quiet.
        out.textures_delta.clear();
        out
    }

    /// Runs one headless frame of the media picker at the
    /// screenshot rig's viewport (1440x900), the same
    /// harness shape as [`run_picker`].
    fn run_sticker_picker(app: &mut App, ctx: &egui::Context, time: f64) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1440.0, 900.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_pass(input, |ctx| app.draw_picker(ctx));
        out.textures_delta.clear();
        out
    }

    /// The painted bounds of one output shape, for the
    /// shapes the picker paints: frame rects, tile
    /// wait tiles and their labels, texture meshes, discs.
    fn shape_bounds(shape: &egui::Shape) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Rect(r) => Some(r.rect),
            egui::Shape::Text(t) => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
            egui::Shape::Mesh(m) => {
                let mut bounds: Option<egui::Rect> = None;
                for v in &m.vertices {
                    let point = egui::Rect::from_min_size(v.pos, egui::Vec2::ZERO);
                    bounds = Some(bounds.map_or(point, |b| b.union(point)));
                }
                bounds
            }
            egui::Shape::Circle(c) => {
                Some(egui::Rect::from_center_size(c.center, egui::Vec2::splat(2.0 * c.radius)))
            }
            _ => None,
        }
    }

    fn paints_texture(out: &egui::FullOutput, tex: egui::TextureId) -> bool {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) => mesh.texture_id == tex,
            _ => false,
        })
    }

    fn paints_text(out: &egui::FullOutput, text: &str) -> bool {
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(t) => t.galley.job.text == text,
            _ => false,
        })
    }

    /// An emoji search with no match paints the composed
    /// empty state, not a blank grid.
    #[test]
    fn emoji_search_with_no_match_says_so() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.picker.open = true;
        app.conversation.picker.tab = "emoji".to_owned();
        // A fresh opening clears the search, so the query
        // lands after the first frame, as typing would.
        let mut out = run_sticker_picker(&mut app, &ctx, 0.0);
        app.conversation.picker.emoji_search = "zzqqx".to_owned();
        for i in 1..10 {
            out = run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05);
        }
        assert!(
            paints_text(&out, &crate::i18n::t("search.no_results")),
            "the empty search names itself"
        );
    }

    /// A staged live session (the literal mirrors the one in
    /// the demo_avatars gate tests): no backend behind it,
    /// just the session state the avatar funnel reads.
    fn staged_session() -> crate::live::LiveSession {
        use std::collections::{HashMap, HashSet};
        let (cmd_tx, _cmd_rx) = std::sync::mpsc::channel::<backend::BackendCommand>();
        let (_evt_tx, evt_rx) = std::sync::mpsc::channel::<backend::BackendEvent>();
        crate::live::LiveSession {
            saved_contacts: HashMap::new(),
            saved_contact_forms: HashMap::new(),
            retired_contact_forms: HashMap::new(),
            saved_contacts_report_step: 0,
            orphaned_contact_forms: HashSet::new(),
            chat_positions: HashMap::new(),
            pending_archive: None,
            channels: backend::BackendChannels { commands: cmd_tx, events: evt_rx },
            status: crate::live::LinkStatus::Linked,
            qr: None,
            qr_expires_at: None,
            pair_code: None,
            pair_code_at: None,
            passkey: None,
            passkey_ceremony: Default::default(),
            account: String::new(),
            meta_ai_jid: None,
            connected_at: None,
            syncing: false,
            sync_paused: false,
            sync_last_activity: None,
            synced_once: false,
            roster_generation: 0,
            archive_starred_generation: 0,
            seeded_unread: HashSet::new(),
            msg_index: HashMap::new(),
            msg_index_complete: HashSet::new(),
            ephemeral_index: std::collections::BTreeMap::new(),
            store: None,
            jids: HashMap::new(),
            messages: HashMap::new(),
            times: HashMap::new(),
            fake: false,
            logout_requested: false,
            flags: HashMap::new(),
            engaged_chats: HashSet::new(),
            photo_refs: HashMap::new(),
            voice_refs: HashMap::new(),
            video_refs: HashMap::new(),
            video_thumbs: HashMap::new(),
            poster_refs: HashMap::new(),
            video_dims: HashMap::new(),
            document_refs: HashMap::new(),
            gif_videos: HashSet::new(),
            sticker_anim: HashMap::new(),
            sticker_thumbs: HashMap::new(),
            document_thumbs: HashMap::new(),
            location_thumbs: HashMap::new(),
            preview_thumbs: HashMap::new(),
            view_once_ids: HashSet::new(),
            verified_names: HashMap::new(),
            verified_levels: HashMap::new(),
            verified_checked: HashSet::new(),
            sticker_refs: HashMap::new(),
            photo_thumbs: HashMap::new(),
            message_mentions: HashMap::new(),
            names: HashMap::new(),
            avatar_bytes: HashMap::new(),
            media_thumb_budget: crate::live::ByteBudget::default(),
            avatar_byte_budget: crate::live::ByteBudget::default(),
            avatar_missing: HashMap::new(),
            avatar_requested: HashSet::new(),
            history: HashMap::new(),
            channel_meta: HashMap::new(),
            channel_infos: HashMap::new(),
            server_ids: HashMap::new(),
            channel_history: HashMap::new(),
            pending_channel_votes: HashMap::new(),
            channels_list_requested: false,
            channel_info_requested: HashSet::new(),
            history_armed: HashSet::new(),
            paged_chats: HashSet::new(),
            paged_to_start: HashSet::new(),
            history_boundary: HashSet::new(),
            poll_ballots: HashMap::new(),
            event_ballots: HashMap::new(),
        }
    }

    /// A demo sticker send files a sticker bubble, not a
    /// photo: the demo conversation shows the same kind the
    /// live echo and the received-message path use.
    #[test]
    fn demo_sticker_files_as_a_sticker_bubble() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        // Args::parse defaults to live mode, where the send
        // takes the backend path and files no demo bubble;
        // the demo send under test needs the demo dataset.
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        let before = app.conversation.conversation.len();
        app.send_sticker(&ctx, std::path::Path::new("star.png"), "Star");
        assert_eq!(app.conversation.conversation.len(), before + 1);
        let sent = app.conversation.conversation.last().expect("the sticker is filed");
        assert!(matches!(sent.kind, MessageKind::Sticker), "got {:?}", sent.kind);
    }

    /// The pack list follows the disk when it is
    /// refreshed (picker open, pack changes) instead of
    /// being re-listed on every drawn frame.
    #[test]
    fn refresh_sticker_packs_reflects_the_disk() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx);
        let mut app = crate::state::App::new(crate::state::Args::for_test(), &ctx);
        let root = crate::extras::feature_state_dir().join("stickers");
        let name = format!("refresh-probe-{}", std::process::id());
        let dir = root.join(&name);
        std::fs::create_dir_all(&dir).expect("the probe pack dir is created");
        std::fs::write(dir.join("name.txt"), &name).expect("the probe pack is named");
        app.refresh_sticker_packs();
        assert!(
            app.conversation.picker.sticker_packs.iter().any(|p| p.name == name),
            "a refresh lists the pack that exists on disk"
        );
        std::fs::remove_dir_all(&dir).expect("the probe pack is removed");
        app.refresh_sticker_packs();
        assert!(
            !app.conversation.picker.sticker_packs.iter().any(|p| p.name == name),
            "a refresh after the delete no longer lists it"
        );
    }

    /// The sticker picker is a bounded panel: its content
    /// is 340 pt wide inside the popup frame (364 with the
    /// frame's margins), anchored at the composer's left edge
    /// (the conversation column's left edge, never a
    /// hard-coded screen offset). However many stickers a
    /// pack holds, the tiles wrap into rows inside that
    /// panel; nothing the picker paints may leave the
    /// panel's bounds. A pack with far more stickers than
    /// one row holds is the case that used to stretch the
    /// panel across the whole window. The bounds below derive
    /// from that anchor (12 pt of slack each side), not from
    /// a hard-coded position, so the test follows the anchor
    /// when the layout does.
    #[test]
    fn sticker_picker_stays_bounded_with_a_large_pack() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        // Stage the large pack on the real feature dir
        // (the refresh test's pattern), under a probe name
        // this test removes again before it asserts.
        let root = crate::extras::feature_state_dir().join("stickers");
        let name = format!("bounds-probe-{}", std::process::id());
        let dir = root.join(&name);
        std::fs::create_dir_all(&dir).expect("the probe pack dir is created");
        std::fs::write(dir.join("name.txt"), &name).expect("the probe pack is named");
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([180, 60, 60, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png encode");
        let png = png.into_inner();
        for i in 0..20 {
            std::fs::write(dir.join(format!("s{i:02}.png")), &png).expect("sticker file");
        }
        app.conversation.picker.open = true;
        app.conversation.picker.tab = "stickers".to_owned();
        let mut out = None;
        for i in 0..4 {
            out = Some(run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05));
        }
        let out = out.expect("the picker painted");
        std::fs::remove_dir_all(&dir).expect("the probe pack is removed");
        assert!(paints_text(&out, &name), "control: the probe pack section painted");
        let mut max_x = f32::MIN;
        let mut min_x = f32::MAX;
        let mut tile_rows: std::collections::BTreeSet<i32> = std::collections::BTreeSet::new();
        let mut tiles = 0usize;
        assert!(!paints_text(&out, "Sticker"), "no placeholder label on wait tiles");
        for clipped in &out.shapes {
            if let egui::Shape::Rect(r) = &clipped.shape {
                let size = r.rect.size();
                if (50.0..=54.0).contains(&size.x)
                    && (50.0..=54.0).contains(&size.y)
                    && r.fill.a() > 0
                {
                    tiles += 1;
                    tile_rows.insert((r.rect.center().y / 10.0).round() as i32);
                }
            }
            if let Some(rect) = shape_bounds(&clipped.shape) {
                max_x = max_x.max(rect.max.x);
                min_x = min_x.min(rect.min.x);
            }
        }
        assert!(tiles >= 15, "control: the probe pack's tiles painted as wait tiles ({tiles})");
        assert!(
            tile_rows.len() >= 3,
            "the tiles wrap into rows inside the panel ({} row bands)",
            tile_rows.len()
        );
        // The panel's left edge in this harness viewport
        // (1440x900, two-pane): the same anchor the draw path
        // reads, with the test app's own layout flags.
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 900.0));
        let left = crate::state::composer_left(screen, app.shell.single_pane, app.shell.portrait);
        assert!(
            max_x <= left + 376.0,
            "nothing the picker paints leaves the panel's right edge (max x {max_x})"
        );
        assert!(
            min_x >= left - 12.0,
            "nothing the picker paints leaves the panel's left edge (min x {min_x})"
        );
    }

    /// A synced tile whose bytes landed but produced no
    /// texture (the landing decode failed, and it is never
    /// retried) rests at full strength with a border, the
    /// pack tiles' failed look, instead of spinning
    /// forever like a sticker still being fetched. The
    /// still-fetching tile next to it keeps its spinner.
    #[test]
    fn synced_tile_with_undecodable_bytes_comes_to_rest() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let landed = "landed-hash".to_owned();
        let fetching = "fetching-hash".to_owned();
        let hashes = vec![landed.clone(), fetching.clone()];
        app.conversation.picker.open = true;
        app.conversation.picker.tab = "stickers".to_owned();
        // The first frame plays the opening transition,
        // which clears the synced scan cache; the staging
        // lands after it, the way a resolved archive scan
        // would.
        let mut warm = run_sticker_picker(&mut app, &ctx, 0.0);
        warm.textures_delta.clear();
        app.session.live_mode = true;
        app.conversation.picker.synced_sticker_refs = Some(scan_of(&hashes));
        app.session.synced_sticker_favorites.insert(landed.clone());
        app.session.synced_sticker_favorites.insert(fetching.clone());
        // A removal at the scan's own timestamp covers the
        // use, so both hashes stay out of Recents and each
        // paints exactly once, in Favorites.
        app.session.synced_recent_sticker_removals.insert(landed.clone(), 0);
        app.session.synced_recent_sticker_removals.insert(fetching.clone(), 0);
        // The landed tile's bytes are in (they arrived with
        // the fetch), but no texture was ever made from
        // them: the decode failed on landing.
        app.conversation.picker.synced_sticker_bytes.insert(landed, vec![1, 2, 3]);
        let mut out = None;
        for i in 1..4 {
            out = Some(run_sticker_picker(&mut app, &ctx, f64::from(i) * 0.05));
        }
        let out = out.expect("the picker painted");
        // The synced sections paint first in the tab, in
        // scan order, so the first two tile fills in paint
        // order are the two Favorites tiles (the landed one
        // first). Pack tiles paint below them and are not
        // consulted: the packs on disk are shared with the
        // suite's other tests, so their number and labels
        // are not this test's business.
        let mut fills: Vec<(egui::Rect, u8)> = Vec::new();
        let mut bordered: Vec<egui::Rect> = Vec::new();
        for clipped in &out.shapes {
            if let egui::Shape::Rect(r) = &clipped.shape {
                let s = r.rect.size();
                if (50.0..=54.0).contains(&s.x) && (50.0..=54.0).contains(&s.y) {
                    if r.stroke.width > 0.0 {
                        bordered.push(r.rect);
                    } else if r.fill.a() > 0 {
                        fills.push((r.rect, r.fill.a()));
                    }
                }
            }
        }
        assert!(fills.len() >= 2, "control: both synced tiles painted");
        let (landed_rect, landed_alpha) = fills[0];
        let (_, fetching_alpha) = fills[1];
        assert_eq!(bordered.first(), Some(&landed_rect), "the landed tile wears a border");
        // Both tiles wear the same soft gray wait fill at
        // the same strength: no skeleton pulse separates
        // them (owner, 9 Dec 2026). The landed tile's border
        // and the fetching tile's spinner are the states.
        assert_eq!(landed_alpha, fetching_alpha, "both wait tiles paint at full strength");
    }

    #[test]
    fn sticker_webp_produces_a_512_square_webp() {
        // A small non-square PNG, like the packs render.
        let img = image::RgbaImage::from_pixel(100, 50, image::Rgba([200, 30, 30, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png encode");
        let webp = sticker_webp(&png.into_inner()).expect("conversion");
        let decoded = image::load_from_memory(&webp).expect("webp decodes");
        assert_eq!((decoded.width(), decoded.height()), (512, 512));
    }

    #[test]
    fn sticker_webp_rejects_non_image_bytes() {
        assert!(sticker_webp(b"not an image").is_err());
    }

    /// The forward picker's DM rows: a contact whose portrait
    /// the chat list paints (the shared funnel resolves it)
    /// must wear that portrait in the picker too, not the
    /// initials disc.
    #[test]
    fn forward_picker_paints_a_dm_targets_portrait() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let liam = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Liam Walker")
            .expect("the demo set carries Liam")
            .clone();
        let portrait = app
            .chat_avatar_state(&ctx, &liam)
            .photo()
            .expect("control: the funnel resolves the portrait the chat list paints");
        app.conversation.forward_from = Some(9001);
        // The first frame only sizes the popup area; the rows
        // are readable on the second.
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        assert!(paints_text(&painted, "Liam Walker"), "control: the picker painted its rows");
        assert!(
            paints_texture(&painted, portrait),
            "the DM row wears the portrait, not the initials disc"
        );
        assert!(!paints_text(&painted, "LW"), "no initials disc for a contact with a photo");
    }

    /// The forward picker's group and channel rows in a live
    /// session: the funnel resolves a group's and a channel's
    /// own picture through their JIDs (the chat list paints
    /// them), so the picker rows must wear those pictures
    /// instead of the group glyph and the initials disc.
    #[test]
    fn forward_picker_paints_live_group_and_channel_photos() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        let group_jid = "120363000000000003@g.us";
        let channel_jid = "120363000000000005@newsletter";
        let mut session = staged_session();
        session.jids.insert(3, group_jid.to_owned());
        session.jids.insert(5, channel_jid.to_owned());
        app.session.live = Some(session);
        app.session.live_mode = true;
        let group_tex = ctx.load_texture(
            "fwd-test-group",
            egui::ColorImage::new([4, 4], vec![egui::Color32::from_rgb(200, 40, 40); 16]),
            egui::TextureOptions::default(),
        );
        let group_photo = group_tex.id();
        app.media.live_avatar_textures.insert(group_jid.to_owned(), group_tex);
        let channel_tex = ctx.load_texture(
            "fwd-test-channel",
            egui::ColorImage::new([4, 4], vec![egui::Color32::from_rgb(40, 40, 200); 16]),
            egui::TextureOptions::default(),
        );
        let channel_photo = channel_tex.id();
        app.media.live_avatar_textures.insert(channel_jid.to_owned(), channel_tex);
        let group = app.chatlist.chats.iter().find(|c| c.id == 3).expect("demo group").clone();
        let channel = app.chatlist.chats.iter().find(|c| c.id == 5).expect("demo channel").clone();
        assert_eq!(
            app.chat_avatar_state(&ctx, &group),
            crate::widgets::AvatarPhoto::Photo(group_photo),
            "control: the funnel resolves the group's own picture"
        );
        assert_eq!(
            app.chat_avatar_state(&ctx, &channel),
            crate::widgets::AvatarPhoto::Photo(channel_photo),
            "control: the funnel resolves the channel's own picture"
        );
        app.conversation.forward_from = Some(9001);
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        assert!(paints_texture(&painted, group_photo), "the group row wears its own picture");
        assert!(paints_texture(&painted, channel_photo), "the channel row wears its own picture");
    }

    /// The resolver behind the rows: for every target it
    /// returns exactly what the shared funnel resolves for
    /// that chat, and it invents nothing for a chat with no
    /// photo anywhere.
    #[test]
    fn forward_photos_match_the_funnel_for_every_target() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        // A DM with no portrait anywhere joins the roster as
        // the no-photo control.
        let mut no_photo =
            app.chatlist.chats.iter().find(|c| c.title == "David Kim").expect("demo DM").clone();
        no_photo.id = 990;
        no_photo.title = "Zed Noportrait".to_owned();
        app.chatlist.chats.push(no_photo);
        let photos = app.forward_photos(&ctx);
        let selected = app.chatlist.selected_chat;
        let chats: Vec<core::model::Chat> = app.chatlist.chats.clone();
        for chat in chats.iter().filter(|c| c.id != selected) {
            assert_eq!(
                photos.get(&chat.id).copied().unwrap_or_default(),
                app.chat_avatar_state(&ctx, chat),
                "row {} resolves exactly what the funnel resolves",
                chat.title
            );
        }
        let liam = chats.iter().find(|c| c.title == "Liam Walker").expect("demo DM");
        assert!(photos.contains_key(&liam.id), "a DM portrait resolves in demo mode");
        let group =
            chats.iter().find(|c| c.kind == core::model::ChatKind::Group).expect("demo group");
        assert_eq!(
            photos.get(&group.id).copied().unwrap_or_default(),
            crate::widgets::AvatarPhoto::Absent,
            "demo groups have no photo to resolve"
        );
        assert_eq!(
            photos.get(&990).copied(),
            Some(crate::widgets::AvatarPhoto::Absent),
            "nothing is invented for a photo-less DM"
        );
        assert!(!photos.contains_key(&app.chatlist.selected_chat), "the open chat is not a target");
    }

    /// The centre of the last painted label `label`: the
    /// row's copy when the picked-chips strip paints the same
    /// name above it.
    fn row_label_centre(out: &egui::FullOutput, label: &str) -> Option<egui::Pos2> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.job.text == label => {
                    let size = text.galley.size();
                    Some(egui::pos2(text.pos.x + size.x / 2.0, text.pos.y + size.y / 2.0))
                }
                _ => None,
            })
            .next_back()
    }

    /// Presses and releases the primary button at `at`,
    /// driving `draw_forward_picker` for both halves of the
    /// click (the menus.rs click harness, for this picker).
    fn click(app: &mut App, ctx: &egui::Context, at: egui::Pos2, time: f64) {
        let press = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = run_picker(app, ctx, press, time);
        let release = vec![egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let _ = run_picker(app, ctx, release, time + 0.05);
    }

    /// The centre of the send button's disc in a frame's
    /// output shapes: the only disc above 20 px the picker
    /// paints (the check discs are 11 px and the avatars
    /// 13 px). The radius is matched loosely, not exactly:
    /// the popup's enter scale shrinks every painted radius
    /// a little while the dialog fades in, so the 24 px disc
    /// reads a touch under 24 in a mid-animation frame.
    fn fab_centre(out: &egui::FullOutput) -> Option<egui::Pos2> {
        out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Circle(c) if c.radius > 20.0 => Some(c.center),
            _ => None,
        })
    }

    /// The filter is a case-insensitive substring of the
    /// chat title, and an empty query matches everything.
    #[test]
    fn forward_target_matches_is_case_insensitive() {
        assert!(forward_target_matches("Liam Walker", ""));
        assert!(forward_target_matches("Liam Walker", "  "));
        assert!(forward_target_matches("Liam Walker", "liam"));
        assert!(forward_target_matches("Liam Walker", "LIAM"));
        assert!(forward_target_matches("Liam Walker", "Walker"));
        assert!(!forward_target_matches("Liam Walker", "ethan"));
    }

    /// The five-chat cap: picks toggle off freely, a sixth
    /// pick is refused, and the refusal leaves the list
    /// untouched.
    #[test]
    fn toggle_forward_target_caps_at_five() {
        let mut targets = vec![1, 2, 3, 4, 5];
        assert!(!toggle_forward_target(&mut targets, 6));
        assert_eq!(targets, vec![1, 2, 3, 4, 5]);
        assert!(toggle_forward_target(&mut targets, 3), "unpicking still works at the cap");
        assert_eq!(targets, vec![1, 2, 4, 5]);
        assert!(toggle_forward_target(&mut targets, 6), "the freed slot takes a new pick");
        assert_eq!(targets, vec![1, 2, 4, 5, 6]);
    }

    /// The unfiltered list carries the Recent chats section
    /// header and the native title.
    #[test]
    fn forward_picker_shows_the_recent_chats_section() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.forward_from = Some(9001);
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        assert!(paints_text(&painted, "Recent chats"), "the section header paints");
        assert!(paints_text(&painted, "Forward message to"), "the native title paints");
    }

    /// The search filters the target list by title: only
    /// the match paints, and the section header stays off
    /// a filtered list.
    #[test]
    fn forward_search_filters_targets_by_title() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.forward_from = Some(9001);
        app.conversation.forward_search = "liam".to_owned();
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        assert!(paints_text(&painted, "Liam Walker"), "the match paints");
        assert!(!paints_text(&painted, "Ethan Brooks"), "a non-match does not paint");
        assert!(!paints_text(&painted, "Recent chats"), "no section header on a filtered list");
    }

    /// A row tap toggles the pick and forwards nothing:
    /// the picker stays open, no copy lands anywhere, and
    /// a second tap unpicks.
    #[test]
    fn forward_row_tap_toggles_the_pick_and_forwards_nothing() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.forward_from = Some(9001);
        let liam = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Liam Walker")
            .expect("the demo set carries Liam")
            .id;
        let before: Vec<usize> = app.chatlist.chats.iter().map(|c| c.messages.len()).collect();
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        let at = row_label_centre(&painted, "Liam Walker").expect("the picker painted its rows");
        click(&mut app, &ctx, at, 0.10);
        assert_eq!(app.conversation.forward_targets, vec![liam], "the tap picked the row");
        assert!(app.conversation.forward_from.is_some(), "the picker stays open after a pick");
        let after: Vec<usize> = app.chatlist.chats.iter().map(|c| c.messages.len()).collect();
        assert_eq!(before, after, "a pick forwards nothing");
        // The chips strip moved the rows down since the
        // first tap, so the row's centre is re-measured
        // before the second tap.
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.20);
        let at =
            row_label_centre(&painted, "Liam Walker").expect("the row still paints after a pick");
        click(&mut app, &ctx, at, 0.25);
        assert!(app.conversation.forward_targets.is_empty(), "a second tap unpicks");
    }

    /// The send button forwards to every picked chat at
    /// once and closes the picker, clearing the draft.
    #[test]
    fn forward_send_button_forwards_to_every_picked_target_and_closes() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.conversation =
            vec![Message::theirs(9001, "Alice", "hello there", "09:41")];
        app.conversation.forward_from = Some(9001);
        let liam = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Liam Walker")
            .expect("the demo set carries Liam")
            .id;
        let ethan = app
            .chatlist
            .chats
            .iter()
            .find(|c| c.title == "Ethan Brooks")
            .expect("the demo set carries Ethan")
            .id;
        app.conversation.forward_targets = vec![liam, ethan];
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        let at = fab_centre(&painted).expect("the send button paints once a chat is picked");
        click(&mut app, &ctx, at, 0.10);
        assert_eq!(app.conversation.forward_from, None, "the send closes the picker");
        assert!(app.conversation.forward_targets.is_empty(), "the draft clears on send");
        for title in ["Liam Walker", "Ethan Brooks"] {
            let chat = app.chatlist.chats.iter().find(|c| c.title == title).expect("demo chat");
            assert!(chat.messages.iter().any(|m| m.forwarded), "the copy landed in {title}");
        }
    }

    /// The sixth pick is refused at the cap: the list
    /// stays at five and the picker reports it. The five
    /// picks are the later chats, so the first rows stay
    /// unpicked: the headless viewport shows only the
    /// first few rows, and a row below the fold is painted
    /// but not clickable, so the refused pick has to target
    /// a visible row.
    #[test]
    fn forward_cap_refuses_the_sixth_pick() {
        let ctx = egui::Context::default();
        let mut app = picker_app(&ctx);
        app.conversation.forward_from = Some(9001);
        // Five picks: City News Daily, Maple Street
        // Neighbors, Emma Wilson, Downtown Book Club, Rust
        // Weekly. Liam Walker stays unpicked and visible.
        app.conversation.forward_targets = vec![5, 6, 7, 8, 9];
        let _ = run_picker(&mut app, &ctx, Vec::new(), 0.0);
        let painted = run_picker(&mut app, &ctx, Vec::new(), 0.05);
        let at = row_label_centre(&painted, "Liam Walker").expect("the next row paints");
        click(&mut app, &ctx, at, 0.10);
        assert_eq!(
            app.conversation.forward_targets,
            vec![5, 6, 7, 8, 9],
            "the sixth pick is refused"
        );
        assert!(app.shell.notice.is_some(), "the refusal is reported");
    }
}

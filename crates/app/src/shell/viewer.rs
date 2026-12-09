use super::viewer_helpers::{
    video_clock, video_size, video_transport, viewer_backdrop, viewer_icon_button, TransportAction,
    VIEWER_TEXT, VIEWER_TEXT_SECONDARY,
};
use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use eframe::egui::{self};

impl App {
    /// Full-screen photo viewer. Regular photos open freely; a
    /// view-once photo consumes its allowance on close, and only
    /// when its real pixels were actually shown during the
    /// viewing: the bubble then collapses to the "Opened" receipt
    /// and can never be viewed again, like the real thing. A
    /// view-once photo whose bytes never arrived keeps its
    /// allowance (see `App::close_photo_viewer`).
    pub(crate) fn draw_photo_viewer(&mut self, root: &mut egui::Ui) {
        // Snapshot the photo id while open: the exit animation
        // outlives the state, like the other popups.
        if let Some(id) = self.media.viewing_photo {
            root.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("photo_snap"), id));
        }
        let Some(view_p) = crate::anim::popup_phase(
            root.ctx(),
            "photo_viewer",
            self.media.viewing_photo.is_some(),
        ) else {
            return;
        };
        let exiting = self.media.viewing_photo.is_none();
        let Some(id) = root.ctx().data(|d| d.get_temp::<u64>(egui::Id::unique("photo_snap")))
        else {
            return;
        };
        let t = self.tokens();
        // Closing stays manual (Close button or Escape);
        // nothing here auto-closes.
        let open_now = !exiting;
        let was_open: bool =
            root.ctx().data(|d| d.get_temp(egui::Id::unique("viewer_was_open"))).unwrap_or(false);
        // Navigation inside the viewer swaps the viewed item
        // without closing: the reveal and the fetch trigger below
        // key on the item changing, not only on the viewer
        // opening, so a stepped-to photo loads and reveals
        // exactly like a freshly opened one.
        let last_id: Option<u64> =
            root.ctx().data(|d| d.get_temp(egui::Id::unique("viewer_last_id")));
        let id_changed = open_now && was_open && last_id != Some(id);
        root.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("viewer_was_open"), open_now));
        root.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("viewer_last_id"), id));
        let (caption, view_once, is_photo, video_secs, sender_name, day_label, time_label, starred) =
            self.conversation
                .conversation
                .iter()
                .find(|m| m.id == id)
                .map(|m| {
                    let (caption, view_once, is_photo, video_secs) = match &m.kind {
                        core::model::MessageKind::Image { caption, view_once } => {
                            (caption.clone(), *view_once, true, 0)
                        }
                        core::model::MessageKind::Video { caption, view_once, secs } => {
                            (caption.clone(), *view_once, false, *secs)
                        }
                        _ => (String::new(), false, false, 0),
                    };
                    // The metadata row's sender: the message's own
                    // sender, or the account itself for outgoing media
                    // (Message::sender is None for "me" by contract).
                    let sender_name =
                        m.sender.clone().unwrap_or_else(|| crate::i18n::t("viewer.you"));
                    (
                        caption,
                        view_once,
                        is_photo,
                        video_secs,
                        sender_name,
                        m.day.clone(),
                        m.time.clone(),
                        m.starred,
                    )
                })
                .unwrap_or_default();
        // The conversation's media items in stream order: the
        // viewer's navigation set (see `viewer_media_ids`).
        let media_ids = viewer_media_ids(&self.conversation.conversation, id, view_once);
        let media_index = media_ids.iter().position(|&mid| mid == id);
        let prev_id = media_index.and_then(|i| i.checked_sub(1)).map(|i| media_ids[i]);
        let next_id = media_index.and_then(|i| media_ids.get(i + 1)).copied();
        // The size half of the metadata row, where the session
        // actually holds the bytes: a fetched video's byte count.
        // Photos keep no byte store (textures only), and the
        // Image/Video kinds carry no file name, so those parts of
        // the row are simply absent rather than invented.
        let size_label = if is_photo {
            None
        } else {
            self.media
                .video_bytes
                .get(&id)
                .map(|b| b.len() as u64)
                .or_else(|| {
                    self.media
                        .video_files
                        .get(&id)
                        .and_then(|p| std::fs::metadata(p).ok())
                        .map(|m| m.len())
                })
                .map(video_size)
        };
        // Opening the viewer on a photo is what starts (or
        // retries) its display fetch: bubbles fetch regular
        // photos on sight, but a view-once photo is fetched only
        // once the user actually opens it.
        if open_now && (!was_open || id_changed) && is_photo {
            match self.photo_tile(id) {
                crate::media::PhotoTile::Idle => self.ensure_photo_fetch(id),
                crate::media::PhotoTile::Failed => self.retry_photo_fetch(id),
                _ => {}
            }
        }
        let tile = self.photo_tile(id);
        let paintable =
            matches!(tile, crate::media::PhotoTile::Real | crate::media::PhotoTile::Demo);
        // The photo paints as soon as its real pixels are
        // paintable; until then a skeleton block in the photo
        // frame speaks for it, and a failed fetch never reveals a substitute
        // image. The staged 260 ms crossfade with a 0.96 scale
        // had no WA source and is removed (RIF-200); the
        // viewer's own popup fade (popup_phase) still runs.
        let photo_a = if paintable { 1.0 } else { 0.0 };
        let skeleton_a =
            if exiting || paintable || tile == crate::media::PhotoTile::Failed { 0.0 } else { 1.0 };
        if tile == crate::media::PhotoTile::Demo && self.media.photo_texture.is_none() {
            self.media.photo_texture = Some(crate::media::demo_photo(root.ctx()));
        }
        let screen_rect = root.ctx().content_rect();
        let mut close = !exiting && root.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        // Keyboard navigation rides the same focus the Escape
        // close already assumes: while the viewer is up, the
        // arrow keys step through the conversation's media.
        let mut nav_to: Option<u64> = None;
        let mut download_clicked = false;
        let mut star_clicked = false;
        let mut forward_clicked = false;
        let mut info_clicked = false;
        let mut delete_clicked = false;
        // The overflow menu's open state rides the frame's temp
        // data, like the viewer's other cross-frame state.
        let overflow_id = egui::Id::unique("viewer_overflow_open");
        let mut overflow_open: bool = root.ctx().data(|d| d.get_temp(overflow_id)).unwrap_or(false);
        if open_now {
            if root.ctx().input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                nav_to = prev_id.or(nav_to);
            }
            if root.ctx().input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                nav_to = next_id.or(nav_to);
            }
        }
        egui::Area::new(egui::Id::unique("photo_viewer"))
            .fixed_pos(screen_rect.min)
            .order(egui::Order::Foreground)
            .show(root.ctx(), |ui| {
                if view_p < 0.999 {
                    ui.set_opacity(view_p);
                }
                let (rect, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::hover());
                ui.painter().rect_filled(rect, egui::CornerRadius::ZERO, viewer_backdrop());
                // Videos paint through their own body (the real
                // thumbnail, real decoded frames, honest states);
                // photos paint below once paintable.
                let mut video_a = 0.0;
                if !is_photo {
                    video_a = self.draw_video_body(ui, rect, id, view_once, video_secs, exiting);
                }
                // The loading phase: a skeleton block in the
                // photo frame, until its pixels are paintable.
                if is_photo && skeleton_a > 0.001 {
                    ui.set_opacity(skeleton_a * view_p);
                    let frame_w = (rect.width() - 48.0).clamp(80.0, 720.0);
                    let frame_h = (frame_w * 2.0 / 3.0).min((rect.height() - 120.0).max(80.0));
                    let frame = egui::Rect::from_center_size(
                        egui::Pos2::new(rect.center().x, rect.center().y - 24.0),
                        egui::vec2(frame_w, frame_h),
                    );
                    crate::widgets::paint_skeleton_block(
                        ui.painter(),
                        frame,
                        tokens::RADIUS_MICRO,
                        t,
                        (id % 10) as usize,
                    );
                    ui.set_opacity(view_p);
                }
                // The photo's own pixels: the decoded real bytes,
                // or the demo fixture where that is the disclosed
                // content. A live photo whose bytes are not here
                // paints nothing in this block; the loading phase
                // or the failure note speaks for it instead.
                let mut photo_bottom: Option<f32> = None;
                if is_photo && photo_a > 0.001 {
                    ui.set_opacity(photo_a);
                    let tex = self.media.textures.get(&id).cloned().or_else(|| {
                        if tile == crate::media::PhotoTile::Demo {
                            self.media.photo_texture.clone()
                        } else {
                            None
                        }
                    });
                    if let Some(tex) = &tex {
                        if view_once && tile == crate::media::PhotoTile::Real {
                            // The real pixels are on screen: this
                            // viewing is what spends the single
                            // view, recorded for the close path.
                            self.media.view_once_shown = Some(id);
                        }
                        let max_w = (rect.width() - 48.0).max(80.0);
                        // Fit the texture's real aspect inside
                        // the stage, letterboxed: a portrait or
                        // square photo must never be stretched
                        // into a fixed landscape frame.
                        let tex_size = tex.size_vec2();
                        let aspect = if tex_size.y > 0.0 {
                            (tex_size.x / tex_size.y).clamp(0.05, 20.0)
                        } else {
                            1.0
                        };
                        let max_h = (rect.height() - 150.0).max(80.0);
                        let mut size = egui::Vec2::new(max_w, max_w / aspect);
                        if size.y > max_h {
                            size = egui::Vec2::new(max_h * aspect, max_h);
                        }
                        let img_rect = egui::Rect::from_center_size(
                            egui::Pos2::new(rect.center().x, rect.center().y + 16.0),
                            size,
                        );
                        photo_bottom = Some(img_rect.bottom());
                        ui.painter().image(
                            tex.id(),
                            img_rect,
                            egui::Rect::from_min_max(
                                egui::Pos2::new(0.0, 0.0),
                                egui::Pos2::new(1.0, 1.0),
                            ),
                            egui::Color32::WHITE,
                        );
                    }
                    ui.set_opacity(view_p);
                }
                // A failed fetch says so, in place of any image.
                if is_photo && !exiting && tile == crate::media::PhotoTile::Failed {
                    ui.painter().text(
                        egui::Pos2::new(rect.center().x, rect.center().y - 24.0),
                        egui::Align2::CENTER_CENTER,
                        crate::i18n::t("viewer.photo_failed"),
                        egui::FontId::proportional(tokens::viewer::CAPTION_SIZE),
                        VIEWER_TEXT_SECONDARY,
                    );
                }
                // The caption reveals with the content, not
                // before it. It renders through the SAME
                // markdown pipeline the bubble caption uses
                // (markdown::galley: WhatsApp formatting, mention
                // color, wrapped at a width), so a long caption
                // wraps inside the stage instead of running off
                // it as the old single painter run did.
                let content_a = if is_photo { photo_a } else { video_a };
                if content_a > 0.001 && !caption.is_empty() {
                    let cap_y = photo_bottom.map_or_else(
                        || rect.center().y + (rect.width().min(740.0) * 400.0 / 600.0) / 2.0 + 2.0,
                        |bottom| bottom + 8.0,
                    );
                    ui.set_opacity(content_a * view_p);
                    let galley = crate::markdown::galley(
                        ui,
                        &core::bidi::display(&caption),
                        crate::theme::TEXT_BODY,
                        tokens::viewer::CAPTION_TEXT,
                        tokens::viewer::CAPTION_CODE_BG,
                        rgb(t.tick_read),
                        (rect.width() - 120.0).clamp(80.0, 860.0),
                    );
                    // The caption sits in its own translucent
                    // pill, the same stage band as the top
                    // bar, so a caption over the photo's foot
                    // stays readable.
                    let cap_pill = egui::Rect::from_min_size(
                        egui::Pos2::new(
                            rect.center().x - galley.size().x / 2.0 - 14.0,
                            cap_y - 7.0,
                        ),
                        galley.size() + egui::Vec2::new(28.0, 14.0),
                    );
                    ui.painter().rect_filled(
                        cap_pill,
                        egui::CornerRadius::same(t.radius.panel),
                        tokens::viewer::CONTROL_BAR,
                    );
                    ui.painter().galley(
                        egui::Pos2::new(rect.center().x - galley.size().x / 2.0, cap_y),
                        galley,
                        tokens::viewer::CAPTION_TEXT,
                    );
                    ui.set_opacity(view_p);
                }
                // Top bar, the native anatomy: the sender and
                // the date on the LEFT, the actions on the RIGHT,
                // over the black stage. There is no centred kind
                // header, no filmstrip and no bottom chrome row,
                // and closing is the bar's close icon (or Escape),
                // never a Close pill.
                if !exiting {
                    let bar =
                        egui::Rect::from_min_size(rect.min, egui::Vec2::new(rect.width(), 64.0));
                    // The top bar rides a translucent stage
                    // band: sender, date and actions stay
                    // readable over a bright photo instead of
                    // washing out against it, and the hairline
                    // under the band separates chrome from
                    // picture without a card.
                    ui.painter().rect_filled(
                        bar,
                        egui::CornerRadius::ZERO,
                        tokens::viewer::CONTROL_BAR,
                    );
                    ui.painter().hline(
                        bar.x_range(),
                        bar.bottom(),
                        egui::Stroke::new(
                            1.0,
                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                        ),
                    );
                    let when = if day_label.is_empty() {
                        time_label.clone()
                    } else {
                        format!("{} {time_label}", crate::live::day_label_display(&day_label))
                    };
                    let mut meta_parts: Vec<String> = Vec::new();
                    if !when.trim().is_empty() {
                        meta_parts.push(when);
                    }
                    if let Some(size) = &size_label {
                        meta_parts.push(size.clone());
                    }
                    ui.painter().text(
                        egui::Pos2::new(bar.left() + 20.0, bar.top() + 12.0),
                        egui::Align2::LEFT_TOP,
                        sender_name.clone(),
                        egui::FontId::proportional(tokens::viewer::CAPTION_SIZE),
                        VIEWER_TEXT,
                    );
                    if !meta_parts.is_empty() {
                        ui.painter().text(
                            egui::Pos2::new(bar.left() + 20.0, bar.top() + 36.0),
                            egui::Align2::LEFT_TOP,
                            meta_parts.join("  \u{00b7}  "),
                            egui::FontId::proportional(tokens::TEXT_LABEL),
                            VIEWER_TEXT_SECONDARY,
                        );
                    }
                    // The right-hand action set, laid out from the
                    // bar's right edge: close, overflow, download,
                    // forward, star. View-once media offers none of
                    // star / forward / download (it is viewed once,
                    // in place, and never kept or relayed; the
                    // actions refuse as a backstop too).
                    let mut bx = bar.right() - 12.0;
                    let mut slot = || {
                        bx -= 40.0;
                        egui::Rect::from_min_size(
                            egui::Pos2::new(bx, bar.top() + 12.0),
                            egui::Vec2::splat(40.0),
                        )
                    };
                    let close_rect = slot();
                    if viewer_icon_button(
                        ui,
                        close_rect,
                        crate::icons::Icon::Cancel,
                        &crate::i18n::t("common.close"),
                        false,
                    ) {
                        close = true;
                    }
                    let overflow_rect = slot();
                    if viewer_icon_button(
                        ui,
                        overflow_rect,
                        crate::icons::Icon::MoreVert,
                        &crate::i18n::t("conversation.more_options"),
                        overflow_open,
                    ) {
                        overflow_open = !overflow_open;
                    }
                    if !view_once {
                        let dl_rect = slot();
                        if viewer_icon_button(
                            ui,
                            dl_rect,
                            crate::icons::Icon::Download,
                            &crate::i18n::t("viewer.download"),
                            false,
                        ) {
                            download_clicked = true;
                        }
                        let fwd_rect = slot();
                        if viewer_icon_button(
                            ui,
                            fwd_rect,
                            crate::icons::Icon::Forward,
                            &crate::i18n::t("menu.forward"),
                            false,
                        ) {
                            forward_clicked = true;
                        }
                        let star_rect = slot();
                        if viewer_icon_button(
                            ui,
                            star_rect,
                            crate::icons::Icon::Star,
                            &crate::i18n::t(if starred { "menu.unstar" } else { "menu.star" }),
                            starred,
                        ) {
                            star_clicked = true;
                        }
                    }
                    // The overflow menu: the viewer's remaining
                    // real per-message actions (message info and
                    // delete for me, both owned by the same menu
                    // code as the bubble's context menu). Choosing
                    // one closes the viewer onto that surface.
                    if overflow_open {
                        let menu_w = 208.0;
                        let menu_rect = egui::Rect::from_min_size(
                            egui::Pos2::new(bar.right() - 12.0 - menu_w, bar.bottom() + 4.0),
                            egui::Vec2::new(menu_w, 84.0),
                        );
                        ui.painter().add(
                            crate::theme::overlay_shadow(t)
                                .as_shape(menu_rect, egui::CornerRadius::same(t.radius.panel)),
                        );
                        ui.painter().rect_filled(
                            menu_rect,
                            egui::CornerRadius::same(t.radius.panel),
                            tokens::viewer::OVERFLOW_MENU_FILL,
                        );
                        let info_label = crate::i18n::t("menu.message_info");
                        let delete_label = crate::i18n::t("menu.delete_for_me");
                        let rows: [(&str, u8); 2] = [(&info_label, 0), (&delete_label, 1)];
                        for (label, which) in rows {
                            let row = egui::Rect::from_min_size(
                                egui::Pos2::new(
                                    menu_rect.left(),
                                    menu_rect.top() + f32::from(which) * 42.0,
                                ),
                                egui::Vec2::new(menu_w, 42.0),
                            );
                            let resp = ui.interact(
                                row,
                                egui::Id::unique(("viewer_overflow_row", which)),
                                egui::Sense::click(),
                            );
                            let row_hov = crate::anim::hover_factor(
                                ui,
                                ("viewer_overflow_row", which),
                                resp.hovered(),
                            );
                            if row_hov > 0.001 {
                                ui.painter().rect_filled(
                                    row.shrink2(egui::Vec2::new(6.0, 3.0)),
                                    egui::CornerRadius::same(t.radius.micro),
                                    egui::Color32::from_rgba_unmultiplied(
                                        255,
                                        255,
                                        255,
                                        (row_hov * 14.0) as u8,
                                    ),
                                );
                            }
                            ui.painter().text(
                                egui::Pos2::new(row.left() + 14.0, row.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                egui::FontId::proportional(tokens::viewer::ROW_LABEL_SIZE),
                                VIEWER_TEXT,
                            );
                            if resp.clicked() {
                                overflow_open = false;
                                if which == 0 {
                                    info_clicked = true;
                                } else {
                                    delete_clicked = true;
                                }
                            }
                        }
                    }
                    // Side navigation: the previous and next media
                    // items ride the stage's side edges, as in the
                    // native viewer; each arrow exists only when
                    // its target does, and the arrow keys above
                    // step the same way.
                    if let Some(pid) = prev_id {
                        let r = egui::Rect::from_center_size(
                            egui::Pos2::new(rect.left() + 36.0, rect.center().y),
                            egui::Vec2::splat(40.0),
                        );
                        ui.painter()
                            .circle_filled(r.center(), 20.0, tokens::viewer::CONTROL_BAR);
                        if viewer_icon_button(
                            ui,
                            r,
                            crate::icons::Icon::ChevronLeft,
                            &crate::i18n::t("viewer.previous"),
                            false,
                        ) {
                            nav_to = Some(pid);
                        }
                    }
                    if let Some(nid) = next_id {
                        let r = egui::Rect::from_center_size(
                            egui::Pos2::new(rect.right() - 36.0, rect.center().y),
                            egui::Vec2::splat(40.0),
                        );
                        ui.painter()
                            .circle_filled(r.center(), 20.0, tokens::viewer::CONTROL_BAR);
                        if viewer_icon_button(
                            ui,
                            r,
                            crate::icons::Icon::ChevronRight,
                            &crate::i18n::t("viewer.next"),
                            false,
                        ) {
                            nav_to = Some(nid);
                        }
                    }
                }
            });
        root.ctx().data_mut(|d| d.insert_temp(overflow_id, overflow_open && !exiting));
        if star_clicked && !exiting {
            // The real star path, the same one the message menu
            // owns: local state, archive flag and the backend
            // StarMessage command in live mode.
            self.toggle_star_message(id);
        }
        if forward_clicked && !exiting {
            // The real forward path: the shared target picker,
            // opened over the conversation once the viewer has
            // closed onto it (the picker's own funnel forwards
            // exactly once per chosen target).
            self.close_photo_viewer(id, view_once);
            self.open_forward_picker(id);
        }
        if info_clicked && !exiting {
            self.close_photo_viewer(id, view_once);
            self.open_message_info(id);
        }
        if delete_clicked && !exiting {
            self.close_photo_viewer(id, view_once);
            self.delete_for_me(id);
        }
        if download_clicked && !exiting {
            // The same save-to-device path the bubble's context
            // menu owns: it fetches through the backend and
            // speaks its outcome as a notice.
            self.download_media(id);
        }
        if let Some(target) = nav_to.filter(|&target| target != id && !close) {
            if !exiting {
                // Stepping away from a view-once item ends its
                // viewing exactly like closing does (the spend
                // decision and cleanup live in
                // close_photo_viewer); the viewer then reopens
                // on the target item in the same frame, so the
                // popup phase never sees the viewer close.
                self.close_photo_viewer(id, view_once);
                self.media.viewing_photo = Some(target);
            }
        }
        if close && !exiting {
            // Only a view-once photo consumes its allowance, and
            // only when its real pixels were actually shown;
            // regular photos reopen freely. The decision and the
            // cleanup live in close_photo_viewer.
            self.close_photo_viewer(id, view_once);
        }
    }
}

impl App {
    /// The video half of the media viewer. The video's own
    /// thumbnail is its poster; once its bytes are here the real
    /// player presents decoded frames with a working play/pause
    /// and seek bar; while the bytes are missing the states are
    /// honest (loading, failed with a retry, the test-mode note
    /// in demo mode). No substitute image is ever painted.
    /// Returns 1.0 when real content (the thumbnail or a decoded
    /// frame) is on screen, else 0.0; presenting real content of
    /// a view-once video is recorded here for the close path's
    /// spend decision.
    fn draw_video_body(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: u64,
        view_once: bool,
        secs: u32,
        exiting: bool,
    ) -> f32 {
        let route = self.video_play_route(id);
        // A GIF loops and wears no transport: the player starts
        // playing on sight and restarts at the end.
        let is_gif = self.session.live.as_ref().is_some_and(|s| s.gif_videos.contains(&id));
        // Opening the viewer is what starts the byte fetch, and
        // landed bytes start the player (paused on its first
        // frame).
        if !exiting {
            match route {
                crate::media::VideoPlayRoute::Idle => self.ensure_video_fetch(id, view_once),
                crate::media::VideoPlayRoute::Ready => self.start_video_player(id, secs),
                _ => {}
            }
        }
        let (content_a, retry) =
            self.paint_video_stage(ui, rect, id, view_once, secs, exiting, route, is_gif);
        if retry {
            self.retry_video_fetch(id, view_once);
        }
        content_a
    }
}

impl App {
    /// Paints the video stage itself: the poster or decoded
    /// frame, the transport when a player is running, and the
    /// loading / failed / demo states of the fetch. Shared by
    /// the photo viewer's video body and the status viewer:
    /// the two surfaces differ in chrome and in which fetch a
    /// retry re-runs, never in how a video presents. The retry
    /// click is reported back (`true` in the second return
    /// value) for the caller to dispatch against its own
    /// message source; the first value is the painted
    /// content's opacity factor, as in `draw_video_body`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_video_stage(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: u64,
        view_once: bool,
        secs: u32,
        exiting: bool,
        route: crate::media::VideoPlayRoute,
        is_gif: bool,
    ) -> (f32, bool) {
        let t = self.tokens();
        let mut retry_clicked = false;
        // The poster: the video's own thumbnail.
        let thumb =
            Self::video_thumb_texture(&mut self.media, self.session.live.as_ref(), ui.ctx(), id)
                .map(|(id, _aspect)| id);
        let thumb_aspect = self
            .media
            .video_textures
            .get(&id)
            .map(|h| h.aspect_ratio())
            .filter(|a| a.is_finite() && *a > 0.05);
        // Pump the player and upload its presented frame.
        let mut playing = false;
        let mut position = 0.0;
        let mut duration = f64::from(secs);
        let mut player_failed: Option<String> = None;
        let mut audio_note: Option<String> = None;
        let mut has_player = false;
        let mut muted = None;
        if let Some(player) = self.media.video_player.as_mut().filter(|p| p.key == id) {
            has_player = true;
            player.pump();
            if is_gif && self.settings.animated_autoplay && player.ended {
                // The loop: an ended GIF starts over at once.
                player.play();
            }
            if let Some(frame) = &player.current {
                let key = (id, frame.pts.to_bits());
                if self.media.video_frame_key != Some(key) {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [frame.width as usize, frame.height as usize],
                        &frame.rgba,
                    );
                    match &mut self.media.video_frame {
                        Some(handle) => handle.set(image, egui::TextureOptions::LINEAR),
                        None => {
                            self.media.video_frame = Some(ui.ctx().load_texture(
                                "video-frame",
                                image,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                    self.media.video_frame_key = Some(key);
                }
            }
            playing = player.is_playing();
            muted = player.has_audio().then(|| player.is_muted());
            position = player.position();
            duration = player.info.duration_secs;
            player_failed = player.failed.clone();
            audio_note = player.audio_note.clone();
            if player.current.is_some() && view_once {
                self.media.video_presented = Some(id);
            }
            if playing {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
            } else if player.current.is_none() && player_failed.is_none() {
                // The first frame is still decoding.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(30));
            }
        }
        // A player that exists but has presented no frame and
        // has not failed is still decoding its first frame: a
        // wait the body must show, not a silent neutral tile.
        let player_waiting_frame = has_player
            && player_failed.is_none()
            && self
                .media
                .video_player
                .as_ref()
                .filter(|p| p.key == id)
                .is_some_and(|p| p.current.is_none());
        let frame_aspect = self
            .media
            .video_player
            .as_ref()
            .filter(|p| p.key == id)
            .and_then(|p| p.current.as_ref())
            .map(|f| f.width as f32 / f.height.max(1) as f32)
            .filter(|a| a.is_finite() && *a > 0.05);
        let aspect = frame_aspect.or(thumb_aspect).unwrap_or(600.0 / 400.0);
        let max_w = (rect.width() - 48.0).max(80.0);
        let mut frame_rect = egui::Rect::from_center_size(
            egui::Pos2::new(rect.center().x, rect.center().y - 24.0),
            egui::Vec2::new(max_w, max_w / aspect),
        );
        // A tall video in a short stage (a portrait status in a
        // short window) must fit the stage's height too: the
        // frame shrinks to the height the stage can spare,
        // keeping its aspect, instead of painting over the
        // chrome above and below it.
        let max_h = (rect.height() - 120.0).max(80.0);
        if frame_rect.height() > max_h {
            frame_rect = egui::Rect::from_center_size(
                frame_rect.center(),
                egui::Vec2::new(max_h * aspect, max_h),
            );
        }
        let painter = ui.painter().clone();
        painter.rect_filled(
            frame_rect,
            egui::CornerRadius::same(t.radius.micro),
            rgb(t.bg_panel_alt),
        );
        let mut content_a = 0.0;
        // A decoded frame wins; the thumbnail is the poster
        // until (and unless) the player presents.
        let frame_tex = if self.media.video_frame_key.is_some_and(|(mid, _)| mid == id) {
            self.media.video_frame.as_ref().map(egui::TextureHandle::id)
        } else {
            None
        };
        if let Some(tex) = frame_tex {
            painter.image(
                tex,
                frame_rect,
                egui::Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            content_a = 1.0;
        } else if let Some(tex) = thumb {
            painter.image(
                tex,
                frame_rect,
                egui::Rect::from_min_max(egui::Pos2::new(0.0, 0.0), egui::Pos2::new(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            content_a = 1.0;
            if view_once {
                self.media.video_presented = Some(id);
            }
        } else if player_failed.is_none()
            && matches!(
                route,
                crate::media::VideoPlayRoute::Loading | crate::media::VideoPlayRoute::Idle
            )
        {
            // No poster yet and the bytes are still coming:
            // the frame is a skeleton block, never a glyph.
            crate::widgets::paint_skeleton_block(
                &painter,
                frame_rect,
                tokens::RADIUS_MICRO,
                t,
                (id % 10) as usize,
            );
        } else {
            // A genuinely absent poster (failed or demo): the
            // neutral tile, a video glyph on the panel.
            crate::icons::draw(
                &painter,
                crate::icons::Icon::Video,
                frame_rect.center(),
                crate::icons::SIZE_DISPLAY,
                rgb(t.text_faint),
                rgb(t.bg_panel_alt),
            );
        }
        let note_color = VIEWER_TEXT_SECONDARY;
        if let Some(message) = &player_failed {
            // A decode or read failure, in the player's own
            // user-facing words.
            painter.text(
                frame_rect.center() + egui::Vec2::new(0.0, 44.0),
                egui::Align2::CENTER_CENTER,
                message,
                egui::FontId::proportional(tokens::TEXT_LABEL),
                note_color,
            );
        } else if player_waiting_frame {
            // The first frame is still decoding: if no poster
            // covers the frame, it stays a skeleton block
            // instead of transport controls for a frame that
            // is not on screen yet.
            if thumb.is_none() && frame_tex.is_none() {
                crate::widgets::paint_skeleton_block(
                    &painter,
                    frame_rect,
                    tokens::RADIUS_MICRO,
                    t,
                    (id % 10) as usize,
                );
            }
        } else if has_player && is_gif && self.settings.animated_autoplay {
            // A GIF wears no transport: it plays and loops. The
            // badge at the frame's corner is its whole chrome.
            // With animated autoplay off a GIF falls through
            // to the transport below and plays on demand.
            painter.text(
                frame_rect.left_bottom() + egui::Vec2::new(10.0, -8.0),
                egui::Align2::LEFT_BOTTOM,
                "GIF",
                egui::FontId::proportional(tokens::TEXT_LABEL),
                note_color,
            );
        } else if has_player {
            let bar_h = 40.0;
            let control = egui::Rect::from_min_size(
                egui::Pos2::new(frame_rect.left(), frame_rect.bottom() - bar_h),
                egui::Vec2::new(frame_rect.width(), bar_h),
            );
            let fullscreen = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
            if exiting && fullscreen {
                // Leaving the viewer leaves fullscreen too:
                // the window must not stay full-screen over
                // the conversation the viewer closed onto.
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            let action = video_transport(
                ui,
                control,
                rgb(t.accent),
                playing,
                position,
                duration,
                muted,
                fullscreen,
            );
            if !exiting {
                match action {
                    Some(TransportAction::TogglePlay) => {
                        if let Some(player) =
                            self.media.video_player.as_mut().filter(|p| p.key == id)
                        {
                            player.toggle();
                        }
                    }
                    Some(TransportAction::Seek(target)) => {
                        if let Some(player) =
                            self.media.video_player.as_mut().filter(|p| p.key == id)
                        {
                            player.seek(target);
                        }
                    }
                    Some(TransportAction::ToggleMute) => {
                        if let Some(player) =
                            self.media.video_player.as_mut().filter(|p| p.key == id)
                        {
                            player.toggle_mute();
                        }
                    }
                    Some(TransportAction::ToggleFullscreen) => {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
                    }
                    None => {}
                }
            }
            if let Some(note) = &audio_note {
                // The sound situation, stated plainly under
                // the frame: a sound track that exists but
                // is not playing is never left as
                // unexplained silence.
                painter.text(
                    egui::Pos2::new(frame_rect.left(), frame_rect.bottom() + 8.0),
                    egui::Align2::LEFT_TOP,
                    note,
                    egui::FontId::proportional(tokens::TEXT_LABEL),
                    note_color,
                );
            }
        } else {
            match route {
                crate::media::VideoPlayRoute::DemoUnavailable => {
                    painter.text(
                        frame_rect.center() + egui::Vec2::new(0.0, 44.0),
                        egui::Align2::CENTER_CENTER,
                        crate::i18n::t("video.demo_unavailable"),
                        egui::FontId::proportional(tokens::TEXT_LABEL),
                        note_color,
                    );
                }
                crate::media::VideoPlayRoute::Failed => {
                    painter.text(
                        frame_rect.center() + egui::Vec2::new(0.0, 44.0),
                        egui::Align2::CENTER_CENTER,
                        crate::i18n::t("viewer.video_failed"),
                        egui::FontId::proportional(tokens::TEXT_LABEL),
                        note_color,
                    );
                    // Clicking the tile retries the fetch.
                    let resp = ui.interact(
                        frame_rect,
                        egui::Id::unique("video_retry"),
                        egui::Sense::click(),
                    );
                    if resp.clicked() && !exiting {
                        retry_clicked = true;
                    }
                }
                crate::media::VideoPlayRoute::Loading | crate::media::VideoPlayRoute::Idle => {
                    // The bytes are on their way: the skeleton
                    // frame (or the poster, when one landed)
                    // speaks for the wait, with a repaint tick
                    // so it lands without waiting for input.
                    if thumb.is_none() {
                        crate::widgets::paint_skeleton_block(
                            &painter,
                            frame_rect,
                            tokens::RADIUS_MICRO,
                            t,
                            (id % 10) as usize,
                        );
                    }
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
                }
                crate::media::VideoPlayRoute::Ready => {}
            }
            // The video's facts, under the poster: duration and,
            // once the bytes are here, their size.
            let size_bytes =
                self.media.video_bytes.get(&id).map(|b| b.len() as u64).or_else(|| {
                    self.media
                        .video_files
                        .get(&id)
                        .and_then(|p| std::fs::metadata(p).ok())
                        .map(|m| m.len())
                });
            let facts = match size_bytes {
                Some(bytes) => {
                    format!("{}  ·  {}", video_clock(f64::from(secs)), video_size(bytes))
                }
                None => video_clock(f64::from(secs)),
            };
            painter.text(
                egui::Pos2::new(frame_rect.center().x, frame_rect.bottom() + 12.0),
                egui::Align2::CENTER_TOP,
                facts,
                egui::FontId::proportional(tokens::TEXT_LABEL),
                note_color,
            );
        }
        (content_a, retry_clicked)
    }
}

/// The viewer's navigation set for the item `id`. A view-once
/// item stands alone: native gives its viewer no lateral
/// prev/next, so from a view-once photo there is no stepping
/// to a regular one (RIF-217). From a regular item the set is
/// the conversation's regular media in stream order; no
/// view-once item joins it, because an opened one has
/// collapsed to its receipt and an unopened one's thumbnail
/// must not be shown here (the bubble withholds it too).
fn viewer_media_ids(messages: &[core::model::Message], id: u64, view_once: bool) -> Vec<u64> {
    if view_once {
        return vec![id];
    }
    messages
        .iter()
        .filter(|m| {
            matches!(
                m.kind,
                core::model::MessageKind::Image { .. } | core::model::MessageKind::Video { .. }
            ) && !m.is_view_once()
        })
        .map(|m| m.id)
        .collect()
}

#[cfg(test)]
mod viewer_media_ids_tests {
    use super::viewer_media_ids;
    use core::model::{Message, MessageKind};

    fn media(id: u64, view_once: bool) -> Message {
        let mut m = Message::theirs(id, "Sarah", "", "10:00");
        m.kind = MessageKind::Image { caption: String::new(), view_once };
        m
    }

    #[test]
    fn view_once_viewer_has_no_lateral_navigation() {
        let messages = vec![media(1, false), media(2, true), media(3, false)];
        assert_eq!(viewer_media_ids(&messages, 2, true), vec![2]);
    }

    #[test]
    fn regular_viewer_steps_over_view_once_items() {
        let messages = vec![media(1, false), media(2, true), media(3, false)];
        assert_eq!(viewer_media_ids(&messages, 1, false), vec![1, 3]);
    }
}

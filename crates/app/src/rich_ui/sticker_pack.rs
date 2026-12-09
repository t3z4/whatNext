//! The sticker pack view: the surface a sticker bubble click
//! (and a picker pack header click) opens, following the
//! native anatomy: pack icon and name at the head, the pack's
//! full sticker grid under it with the tapped sticker
//! highlighted, and a grid tap sending that sticker.
//!
//! The surface itself follows WA Web's modal protocol, the
//! Sticker Store family the sticker click opens into: a
//! centered dialog over the tinted modal backdrop, framed as a
//! dialog (not a floating popover), dismissed by the backdrop,
//! the header's close button, or Escape, on the modal motion
//! (fade and rise), never the popover scale.
//!
//! The view is fed only by data the app already holds. Local
//! packs are the `stickers::Pack` set the picker lists (name
//! plus its sticker files on disk); that is the only pack
//! grouping in the client. A received sticker carries no pack
//! name or publisher in the data model: the wire translation
//! keeps only its re-download reference, so no pack header is
//! invented for it. What a bubble click can honestly add is
//! the sticker itself (its decoded texture), its sync filehash
//! and its synced-favorite membership on the live path, and,
//! when the sticker's texture is the very handle a local pack
//! file decoded to (a sticker sent from the picker in this
//! session), that pack, with the matched file highlighted.

use super::*;
use crate::tokens::{
    rich::{ROW_SIZE, STICKER_RADIUS},
    TEXT_CAPTION as CAPTION, TEXT_MICRO as MICRO,
};

/// Finds the local pack file whose decoded texture is
/// `target`: the one honest link between a sticker bubble and
/// a local pack, since a sticker sent from the picker carries
/// the pack file's texture handle over to its bubble (see
/// `send_demo_sticker`). Returns the pack and the matched
/// file. Pure, so the matching is testable without a window.
pub(crate) fn pack_file_for_texture(
    packs: &[stickers::Pack],
    texture_ids: &[(std::path::PathBuf, egui::TextureId)],
    target: egui::TextureId,
) -> Option<(stickers::Pack, std::path::PathBuf)> {
    let (path, _) = texture_ids.iter().find(|(_, id)| *id == target)?;
    let pack = packs.iter().find(|p| p.stickers.contains(path))?;
    Some((pack.clone(), path.clone()))
}

impl App {
    /// Opens the sticker pack view for one local pack, the
    /// picker pack header's gesture: the whole pack, no single
    /// sticker highlighted.
    pub(crate) fn open_sticker_pack(&mut self, pack: &stickers::Pack) {
        self.conversation.picker.sticker_pack_view =
            Some(crate::state::StickerPackView::for_pack(pack));
    }

    /// Opens the sticker pack view from a sticker bubble
    /// click: resolves everything the app actually knows about
    /// that sticker (see the module docs) into the view's
    /// snapshot. The pack list is re-read only when the picker
    /// has not read it yet this session; the draw path itself
    /// never lists packs.
    pub(crate) fn open_sticker_pack_view(&mut self, msg_id: u64) {
        if self.conversation.picker.sticker_packs.is_empty() {
            self.refresh_sticker_packs();
        }
        let packs = self.conversation.picker.sticker_packs.clone();
        let matched = self.media.textures.get(&msg_id).and_then(|handle| {
            let texture_ids: Vec<(std::path::PathBuf, egui::TextureId)> = packs
                .iter()
                .flat_map(|p| p.stickers.iter())
                .filter_map(|path| {
                    self.conversation
                        .picker
                        .sticker_textures
                        .get(path)
                        .map(|h| (path.clone(), h.id()))
                })
                .collect();
            pack_file_for_texture(&packs, &texture_ids, handle.id())
        });
        let filehash = self.session.live.as_ref().and_then(|s| {
            s.sticker_refs.get(&msg_id).map(|r| core::model::sticker_filehash(&r.file_sha256))
        });
        let favorite =
            filehash.as_ref().is_some_and(|h| self.session.synced_sticker_favorites.contains(h));
        let view = match matched {
            Some((pack, file)) => crate::state::StickerPackView {
                highlight: Some(file),
                message_id: Some(msg_id),
                filehash,
                favorite,
                ..crate::state::StickerPackView::for_pack(&pack)
            },
            None => crate::state::StickerPackView {
                pack_name: None,
                pack_dir: None,
                stickers: Vec::new(),
                highlight: None,
                message_id: Some(msg_id),
                filehash,
                favorite,
            },
        };
        self.conversation.picker.sticker_pack_view = Some(view);
    }

    /// Draws the sticker pack view, when open (or while its
    /// exit run plays): WA Web's modal for the pack, a centered
    /// dialog over the tinted modal backdrop, with the pack
    /// header and its close button, the tapped sticker's large
    /// preview when the view came from a bubble, the favorite
    /// state when the sync data carries one, and the pack grid
    /// whose tiles send, scrolling inside the dialog.
    /// The sticker pack view's modal snapshot for this frame:
    /// consumes the QA open hook, stashes the live view so the
    /// exit animation can keep painting it, and resolves the
    /// modal phase. `None` when the view is fully closed.
    fn sticker_pack_snapshot(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<(f32, bool, crate::state::StickerPackView)> {
        // The QA hook opens the view on the first local pack
        // once the packs are read; consuming it here keeps the
        // opening on the draw path that can refresh the list.
        if self.conversation.picker.sticker_pack_arg {
            self.conversation.picker.sticker_pack_arg = false;
            if self.conversation.picker.sticker_pack_view.is_none() {
                self.refresh_sticker_packs();
                if let Some(pack) = self.conversation.picker.sticker_packs.first().cloned() {
                    self.open_sticker_pack(&pack);
                }
            }
        }
        if let Some(view) = &self.conversation.picker.sticker_pack_view {
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique("sticker_pack_snap"), view.clone());
            });
        }
        let p = crate::anim::modal_phase(
            ctx,
            "sticker_pack_view",
            self.conversation.picker.sticker_pack_view.is_some(),
        )?;
        let exiting = self.conversation.picker.sticker_pack_view.is_none();
        let view = ctx.data(|d| {
            d.get_temp::<crate::state::StickerPackView>(egui::Id::unique("sticker_pack_snap"))
        })?;
        Some((p, exiting, view))
    }

    pub(crate) fn draw_sticker_pack_view(&mut self, ctx: &egui::Context) {
        let Some((p, exiting, view)) = self.sticker_pack_snapshot(ctx) else {
            return;
        };
        let t = self.shell.tokens;
        // The pack grid's height as the last frame measured
        // it, so the dialog sizes to the whole grid; read
        // before the Area, stored again after the grid draws.
        let grid_h = ctx
            .data(|d| d.get_temp::<f32>(egui::Id::unique("sticker_pack_grid_h")))
            .unwrap_or(320.0);
        let mut close = false;
        if !exiting && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close = true;
        }
        let backdrop_hit = crate::widgets::dialog_backdrop(ctx, "sticker_pack_view", t, p);
        close |= !exiting && backdrop_hit;
        // The tapped sticker's own texture, when the view came
        // from a bubble and its bytes are decoded.
        let preview = view.message_id.and_then(|id| self.media.textures.get(&id).map(|h| h.id()));
        // Pack textures already decoded, plus the files whose
        // previews this draw queues for the worker.
        let mut missing: Vec<std::path::PathBuf> = Vec::new();
        let mut send: Option<std::path::PathBuf> = None;
        egui::Area::new(egui::Id::unique("sticker_pack_view"))
            .pivot(Align2::CENTER_CENTER)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                show_popup(self.dialog_frame(), t, ui, |ui| {
                    // The pack grid keeps its wider 400 pt content, clamped narrow.
                    ui.set_width(crate::widgets::dialog_content_width_for(
                        ui.ctx().content_rect().width(),
                        400.0,
                    ));
                    ui.add_enabled_ui(!exiting, |ui| {
                        // Header: the pack's first decoded
                        // sticker as its icon beside the name,
                        // the native pack page's head. A view
                        // with no known pack heads with the
                        // tapped sticker itself and the plain
                        // kind label: no name is invented.
                        ui.horizontal(|ui| {
                            let icon = preview.or_else(|| {
                                view.stickers.iter().find_map(|path| {
                                    self.conversation
                                        .picker
                                        .sticker_textures
                                        .get(path)
                                        .map(|h| h.id())
                                })
                            });
                            if let Some(id) = icon {
                                ui.add(egui::Image::new((id, Vec2::splat(40.0))));
                                ui.add_space(SP_1);
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(
                                        view.pack_name
                                            .clone()
                                            .unwrap_or_else(|| crate::i18n::t("stickers.sticker")),
                                    )
                                    .font(crate::theme::semibold(ROW_SIZE)),
                                );
                                if view.pack_name.is_some() {
                                    ui.label(
                                        RichText::new(crate::i18n::tf(
                                            "stickers.pack_count",
                                            "count",
                                            &view.stickers.len().to_string(),
                                        ))
                                        .size(CAPTION)
                                        .color(rgb(t.text_secondary)),
                                    );
                                }
                            });
                            // The dialog's close button rides
                            // the header's right end; the modal
                            // is not dismissed from a menu row.
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                if crate::widgets::icon_button(
                                    ui,
                                    t,
                                    crate::icons::Icon::X,
                                    26.0,
                                    &crate::i18n::t("common.close"),
                                    None,
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                            });
                        });
                        // The tapped sticker, large, when the
                        // view came from a bubble: the sticker
                        // the user tapped is the subject, above
                        // the grid it belongs to.
                        if let (Some(id), Some(_)) = (preview, view.message_id) {
                            if view.pack_name.is_some() {
                                ui.add_space(SP_2);
                                ui.vertical_centered(|ui| {
                                    ui.add(egui::Image::new((id, Vec2::splat(120.0))));
                                });
                            }
                        }
                        // Favorite state, only when the sync
                        // data carries it (a filehash and the
                        // synced set): favorites are set by the
                        // phone's sync, so the row reports the
                        // state and offers no toggle.
                        if view.filehash.is_some() && view.favorite {
                            ui.add_space(SP_1_5);
                            ui.horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::Vec2::splat(crate::icons::SIZE_BADGE),
                                    egui::Sense::hover(),
                                );
                                crate::icons::draw(
                                    ui.painter(),
                                    crate::icons::Icon::Star,
                                    rect.center(),
                                    crate::icons::SIZE_BADGE,
                                    rgb(t.accent),
                                    rgb(t.bg_panel),
                                );
                                ui.label(
                                    RichText::new(crate::i18n::t("stickers.in_favorites"))
                                        .size(CAPTION)
                                        .color(rgb(t.text_secondary)),
                                );
                            });
                        }
                        // The pack grid: one tile per sticker
                        // file, the tapped one ringed in the
                        // accent, a tap sending that sticker
                        // through the picker's own send path.
                        if !view.stickers.is_empty() {
                            ui.add_space(SP_2);
                            // The dialog Area sizes to its
                            // content, so a bare scroll area
                            // would shrink the Area to one row
                            // and hide the rest of the pack
                            // below the fold. The scope fixes
                            // the grid region to the height the
                            // last frame measured, so the
                            // viewport fits the whole grid; the
                            // scroll area still caps a long pack
                            // at 320.
                            let scroll_out = ui
                                .scope(|ui| {
                                    ui.set_height(grid_h);
                                    egui::ScrollArea::vertical()
                                        .id_salt("sticker_pack_grid")
                                        .max_height(320.0)
                                        .show(ui, |ui| {
                                            // Pin the wrapped grid to the
                                            // viewport width: inside a
                                            // scroll area egui measures the
                                            // wrapped content before the
                                            // viewport is fixed, so an
                                            // unpinned wrap reads as one
                                            // row and the dialog hides the
                                            // rest of the pack below the
                                            // fold.
                                            ui.set_width(ui.available_width());
                                            ui.horizontal_wrapped(|ui| {
                                                for path in &view.stickers {
                                                    let name = path
                                                        .file_stem()
                                                        .map(|s| s.to_string_lossy().into_owned())
                                                        .unwrap_or_default();
                                                    let texture_id = self
                                                        .conversation
                                                        .picker
                                                        .sticker_textures
                                                        .get(path)
                                                        .map(|h| h.id());
                                                    if texture_id.is_none()
                                                        && !self
                                                            .conversation
                                                            .picker
                                                            .sticker_pending
                                                            .contains(path)
                                                        && !self
                                                            .conversation
                                                            .picker
                                                            .sticker_failures
                                                            .still_failed(path)
                                                    {
                                                        missing.push(path.clone());
                                                    }
                                                    let highlighted =
                                                        view.highlight.as_ref() == Some(path);
                                                    let clicked = tile_add(ui, t, |ui| {
                                                        let resp = match texture_id {
                                                            Some(id) => {
                                                                ui.add(egui::Button::image(
                                                                    egui::load::SizedTexture::new(
                                                                        id,
                                                                        Vec2::new(52.0, 52.0),
                                                                    ),
                                                                ))
                                                            }
                                                            None => {
                                                                let (rect, resp) = ui
                                                                    .allocate_exact_size(
                                                                        Vec2::new(52.0, 52.0),
                                                                        egui::Sense::click(),
                                                                    );
                                                                ui.painter().rect_filled(
                                                                    rect,
                                                                    CornerRadius::same(
                                                                        crate::tokens::RADIUS_SMALL,
                                                                    ),
                                                                    rgb(t.bg_panel_alt),
                                                                );
                                                                ui.painter().text(
                                                                    rect.center(),
                                                                    egui::Align2::CENTER_CENTER,
                                                                    crate::i18n::t(
                                                                        "stickers.sticker",
                                                                    ),
                                                                    egui::FontId::proportional(
                                                                        MICRO,
                                                                    ),
                                                                    rgb(t.text_faint),
                                                                );
                                                                resp
                                                            }
                                                        };
                                                        if highlighted {
                                                            ui.painter().rect_stroke(
                                                                resp.rect.expand(2.0),
                                                                CornerRadius::same(STICKER_RADIUS),
                                                                egui::Stroke::new(
                                                                    2.0,
                                                                    rgb(t.accent),
                                                                ),
                                                                egui::StrokeKind::Outside,
                                                            );
                                                        }
                                                        resp.on_hover_text(&name).clicked()
                                                    });
                                                    if clicked {
                                                        send = Some(path.clone());
                                                    }
                                                }
                                            });
                                        })
                                })
                                .inner;
                            ctx.data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique("sticker_pack_grid_h"),
                                    scroll_out.content_size.y,
                                );
                            });
                        }
                    });
                });
            });
        crate::anim::modal_transform(
            ctx,
            egui::Id::unique("sticker_pack_view"),
            ctx.content_rect().center(),
            p,
        );
        self.request_sticker_previews(missing);
        if let Some(path) = send {
            let name =
                path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            self.conversation.picker.sticker_pack_view = None;
            self.send_sticker(ctx, &path, &name);
        } else if close {
            self.conversation.picker.sticker_pack_view = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(name: &str, files: &[&str]) -> stickers::Pack {
        stickers::Pack {
            name: name.to_owned(),
            dir: std::path::PathBuf::from(format!("/packs/{name}")),
            stickers: files.iter().map(std::path::PathBuf::from).collect(),
        }
    }

    #[test]
    fn pack_view_for_pack_snapshots_the_real_pack() {
        let view = crate::state::StickerPackView::for_pack(&pack(
            "Faces",
            &["/packs/Faces/a.png", "/packs/Faces/b.png"],
        ));
        assert_eq!(view.pack_name.as_deref(), Some("Faces"));
        assert_eq!(view.stickers.len(), 2);
        assert_eq!(view.highlight, None);
        assert_eq!(view.message_id, None);
        assert_eq!(view.filehash, None);
        assert!(!view.favorite);
    }

    #[test]
    fn texture_match_finds_the_pack_and_file_that_decoded_to_it() {
        let packs = vec![
            pack("Faces", &["/packs/Faces/a.png"]),
            pack("Words", &["/packs/Words/b.png", "/packs/Words/c.png"]),
        ];
        let ids = vec![
            (std::path::PathBuf::from("/packs/Faces/a.png"), egui::TextureId::Managed(1)),
            (std::path::PathBuf::from("/packs/Words/b.png"), egui::TextureId::Managed(2)),
            (std::path::PathBuf::from("/packs/Words/c.png"), egui::TextureId::Managed(3)),
        ];
        let (found, file) = pack_file_for_texture(&packs, &ids, egui::TextureId::Managed(3))
            .expect("the c sticker matches");
        assert_eq!(found.name, "Words");
        assert_eq!(file, std::path::PathBuf::from("/packs/Words/c.png"));
        // A texture no pack file decoded to matches nothing:
        // the view then opens without a pack rather than with
        // an invented one.
        assert!(pack_file_for_texture(&packs, &ids, egui::TextureId::Managed(99)).is_none());
    }

    /// Opening the view from a bubble whose sticker is in no
    /// local pack still opens it: the snapshot carries the
    /// message and its filehash, and no pack fields.
    #[test]
    fn bubble_open_without_a_pack_match_keeps_the_pack_fields_empty() {
        let mut app =
            crate::state::App::new(crate::state::Args::for_test(), &egui::Context::default());
        app.conversation.picker.sticker_packs = vec![pack("Faces", &["/packs/Faces/a.png"])];
        app.open_sticker_pack_view(4242);
        let view = app
            .conversation
            .picker
            .sticker_pack_view
            .as_ref()
            .expect("the view opens even without a pack match");
        assert_eq!(view.message_id, Some(4242));
        assert_eq!(view.pack_name, None);
        assert!(view.stickers.is_empty());
        assert_eq!(view.highlight, None);
    }
}

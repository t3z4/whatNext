//! Local sticker pack management for the picker: the
//! delete/create forms behind the stickers tab's manage
//! toggle. Split out of `pickers.rs` for the module fence;
//! behaviour is unchanged.

use super::*;

/// The manage-packs section at the end of the stickers tab.
pub(crate) fn sticker_manage_section(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    packs: &[stickers::Pack],
    root: &std::path::Path,
) {
    // Pack management lives behind one toggle at
    // the end of the tab, not interleaved with the
    // grids: the native picker this panel mirrors
    // is browse-and-send only (its packs are
    // browsed, never managed inline), while local
    // packs are this app's own extra, so their
    // delete buttons and create forms keep a home
    // here without sitting in the picker's primary
    // surface. The toggle's state rides in the
    // context's temp data, the same place the
    // forward picker keeps its snapshot.
    let manage_id = egui::Id::unique("sticker_manage_packs_open");
    let manage_open = ui.ctx().data(|d| d.get_temp::<bool>(manage_id).unwrap_or(false));
    if crate::widgets::button(
        ui,
        t,
        &crate::i18n::t("pickers.manage_packs"),
        crate::widgets::Btn::Secondary,
    )
    .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(manage_id, !manage_open));
    }
    if manage_open {
        ui.add_space(SP_2);
        for pack in packs {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&pack.name).size(12.0).strong());
                if crate::widgets::button(
                    ui,
                    t,
                    "Delete pack",
                    crate::widgets::Btn::Danger,
                )
                .clicked()
                {
                    // Deleting a pack removes files with no
                    // undo: it confirms through the shared modal
                    // (section 24), which also speaks the result.
                    app.shell.ui_confirm =
                        Some(crate::state::UiConfirm::DeleteStickerPack {
                            dir: pack.dir.clone(),
                            name: pack.name.clone(),
                        });
                }
            });
        }
        ui.add_space(SP_2);
        ui.label(
            RichText::new(crate::i18n::t("pickers.new_pack_name"))
                .size(12.0)
                .color(rgb(t.text_secondary)),
        );
        ui.horizontal(|ui| {
            crate::widgets::text_field(
                ui,
                t,
                &mut app.conversation.picker.sticker_new_pack,
                "",
                220.0,
            );
            if crate::widgets::button(ui, t, "New pack", crate::widgets::Btn::Secondary)
                .clicked()
                && !app.conversation.picker.sticker_new_pack.trim().is_empty()
            {
                let name = app.conversation.picker.sticker_new_pack.clone();
                match stickers::create_pack(&root, &name) {
                    Ok(_) => {
                        app.conversation.picker.sticker_new_pack.clear();
                        app.refresh_sticker_packs();
                    }
                    Err(e) => {
                        app.shell.notice = Some(Notice::error(e));
                        // A create that failed partway can
                        // leave the pack directory behind;
                        // the cache re-reads so the row
                        // exists and can be deleted.
                        app.refresh_sticker_packs();
                    }
                }
            }
        });
        ui.label(
            RichText::new(crate::i18n::t("pickers.new_sticker_text"))
                .size(12.0)
                .color(rgb(t.text_secondary)),
        );
        ui.horizontal(|ui| {
            crate::widgets::text_field(
                ui,
                t,
                &mut app.conversation.picker.sticker_new_text,
                "",
                220.0,
            );
            if crate::widgets::button(
                ui,
                t,
                "Add text sticker",
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                if let Some(first) = packs.first() {
                    let text = app.conversation.picker.sticker_new_text.clone();
                    match stickers::add_text_sticker(&first.dir, &text) {
                        Ok(_) => {
                            app.conversation.picker.sticker_new_text.clear();
                            app.refresh_sticker_packs();
                        }
                        Err(e) => app.shell.notice = Some(Notice::error(e)),
                    }
                } else {
                    app.shell.notice =
                        Some(Notice::info("Create a pack first.".to_owned()));
                }
            }
        });
        ui.label(
            RichText::new(crate::i18n::t("pickers.text_stickers_first_pack"))
                .size(10.0)
                .color(rgb(app.shell.tokens.text_faint)),
        );
    }
}

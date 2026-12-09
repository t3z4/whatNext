//! The inline editor's frame-data state: which field
//! is open, its focus request, and its cancel snapshot.

use super::*;

/// Which field the panel's inline editor is open on. View
/// state only, held in egui's frame data like the business
/// panel's hours expansion: not account state, so it does
/// not belong in [`MyProfileState`] (the statefield fence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EditField {
    Name,
}

/// The frame-data slot for [`EditField`], as a plain tag.
fn editing_tag(ui: &egui::Ui) -> u8 {
    ui.data_mut(|d| d.get_persisted::<u8>(egui::Id::unique("my_profile_editing"))).unwrap_or(0)
}

pub(super) fn editing_field(ui: &egui::Ui) -> Option<EditField> {
    match editing_tag(ui) {
        1 => Some(EditField::Name),
        _ => None,
    }
}

pub(super) fn set_editing_field(ui: &mut egui::Ui, field: Option<EditField>) {
    let tag: u8 = match field {
        None => 0,
        Some(EditField::Name) => 1,
    };
    ui.data_mut(|d| d.insert_persisted(egui::Id::unique("my_profile_editing"), tag));
    if field.is_some() {
        ui.data_mut(|d| d.insert_persisted(egui::Id::unique("my_profile_focus"), tag));
    }
}

/// True once per editor opening: the caller focuses the
/// field and the flag is spent.
pub(super) fn take_focus_request(ui: &mut egui::Ui, field: EditField) -> bool {
    let want: u8 = match field {
        EditField::Name => 1,
    };
    let pending =
        ui.data_mut(|d| d.get_persisted::<u8>(egui::Id::unique("my_profile_focus"))).unwrap_or(0);
    if pending == want {
        ui.data_mut(|d| d.insert_persisted(egui::Id::unique("my_profile_focus"), 0_u8));
        true
    } else {
        false
    }
}

/// Opens `field`'s inline editor, remembering the buffer's
/// current value as the cancel snapshot: the text field
/// edits the buffer live, so without a snapshot there
/// would be nothing to restore.
pub(super) fn open_editor(ui: &mut egui::Ui, field: EditField, current: &str) {
    set_editing_field(ui, Some(field));
    ui.data_mut(|d| {
        d.insert_persisted(egui::Id::unique("my_profile_snapshot"), current.to_owned())
    });
}

/// The cancel snapshot left by [`open_editor`] (empty when
/// the editor was opened without one, as the test harness
/// does when it seeds the editing tag directly).
pub(super) fn editor_snapshot(ui: &egui::Ui) -> String {
    ui.data_mut(|d| d.get_persisted::<String>(egui::Id::unique("my_profile_snapshot")))
        .unwrap_or_default()
}

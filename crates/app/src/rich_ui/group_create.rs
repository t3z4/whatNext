//! The new-group flow: two pages inside the new-chat panel
//! (the participant picker, then the group-info page), plus
//! the panel's post-draw action application for them. The
//! flow lives in the panel, never in a centered dialog and
//! never in the conversation's popup pass, so its entry
//! points work with no conversation open. (The flow used to
//! be a centered modal armed by a flag that only the
//! conversation popup pass rendered: from the new-chat
//! picker, with no chat open, "New group" dead-ended on the
//! plain chat list.)
//!
//! Free functions over the app state, per MODULES.md rule
//! 3; the panel in `menus` and the entry points elsewhere
//! call in here.

use crate::tokens;
use eframe::egui::{self, RichText, Vec2};

use crate::theme::{rgb, SP_1, SP_2, SP_3};

/// Drops the new-group draft (name, picked participants,
/// picker search, inline error): the flow's pages read only
/// this state, so a draft never survives the panel closing
/// or the flow being re-entered.
pub(crate) fn reset_group_draft(app: &mut crate::state::App) {
    app.panels.groups.create_name.clear();
    app.panels.groups.create_participants.clear();
    app.panels.groups.create_search.clear();
    app.panels.groups.create_error = None;
    app.panels.groups.create_picture = None;
}

/// Opens the new-group flow on its first page, the
/// participant picker, inside the new-chat panel: the panel
/// is shell-drawn, so the flow works with no conversation
/// open. Every entry (the picker's New group row, the New
/// group shortcut, the chat list kebab) starts from a fresh
/// draft.
pub(crate) fn start_new_group(app: &mut crate::state::App) {
    reset_group_draft(app);
    // The group flow takes over the shared new-chat state:
    // abandon any lookup or save the step being left had in
    // flight, so its late outcome cannot act on the panel
    // (a resolved lookup would open the found chat over the
    // picker and discard the draft being started).
    app.panels.new_chat.clear_lookup_state();
    app.panels.new_chat.saving = None;
    app.panels.new_chat.open = true;
    app.panels.new_chat.step = crate::state::NewChatStep::GroupParticipants;
}

/// Whether two picker contacts are the same participant:
/// the full identity (chat, JID, name, phone), never the
/// (name, phone) pair alone, which two distinct contacts
/// can share (the same name and no known number, reached
/// through different chats or JIDs).
pub(crate) fn same_participant(
    a: &crate::state::NewChatContact,
    b: &crate::state::NewChatContact,
) -> bool {
    a.chat_id == b.chat_id && a.jid == b.jid && a.name == b.name && a.phone == b.phone
}

/// Toggles one contact in the group draft's participant
/// selection, keyed on the full participant identity.
pub(crate) fn toggle_participant(
    app: &mut crate::state::App,
    contact: &crate::state::NewChatContact,
) {
    let selected = &mut app.panels.groups.create_participants;
    if let Some(pos) = selected.iter().position(|c| same_participant(c, contact)) {
        selected.remove(pos);
    } else {
        selected.push(contact.clone());
    }
}

/// The addresses the create sends for the picked
/// participants: each one's phone number when known (the
/// backend normalises numbers and JIDs alike), else the
/// person's own JID. A display name is not an address the
/// backend can parse, so it goes out only for a contact
/// with neither (a demo roster entry), which is all the
/// demo create has ever carried.
pub(crate) fn participant_addresses(participants: &[crate::state::NewChatContact]) -> Vec<String> {
    participants
        .iter()
        .map(|c| {
            if !c.phone.trim().is_empty() {
                c.phone.clone()
            } else if !c.jid.trim().is_empty() {
                c.jid.clone()
            } else {
                c.name.clone()
            }
        })
        .collect()
}

/// Applies the new-chat panel's post-draw actions for the
/// group flow and for Back, in the panel's own order: the
/// participants page's next, the info page's create, then
/// one level of Back (the group-info page returns to the
/// participant picker with the draft intact; leaving the
/// participant picker abandons the draft; any other
/// sub-step returns to the picker and abandons what it
/// started, so a late lookup or save outcome cannot move
/// the panel after the user left the step).
pub(crate) fn apply_panel_actions(
    app: &mut crate::state::App,
    step: crate::state::NewChatStep,
    back: bool,
    group_next: bool,
    group_create: bool,
) {
    if group_next {
        app.panels.new_chat.step = crate::state::NewChatStep::GroupInfo;
    }
    if group_create && app.do_create_group() {
        // A failed create returns false and the group-info
        // page stays open with the error inline.
        app.close_new_chat();
    }
    if back {
        match step {
            crate::state::NewChatStep::GroupInfo => {
                app.panels.new_chat.step = crate::state::NewChatStep::GroupParticipants;
            }
            crate::state::NewChatStep::GroupParticipants => {
                reset_group_draft(app);
                app.panels.new_chat.step = crate::state::NewChatStep::Picker;
            }
            _ => {
                app.panels.new_chat.step = crate::state::NewChatStep::Picker;
                app.panels.new_chat.checking = None;
                app.panels.new_chat.saving = None;
                app.panels.new_chat.not_found = None;
                app.panels.new_chat.error = None;
                app.panels.new_chat.save_error = None;
            }
        }
    }
}

/// The new-group flow's first page, the native
/// construction: a search field, the picked participants
/// as removable chips, and the contact list in alphabetical
/// sections, a picked row carrying the accent check disc
/// (an unpicked row carries nothing, as WhatsApp paints
/// it). The accent next button sits at the panel's bottom
/// right once at least one participant is picked, and
/// reports through `go_next`.
pub(crate) fn draw_participants_page(
    app: &mut crate::state::App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    go_next: &mut bool,
) {
    // The footer is laid out first (bottom-up) so the list
    // above it gets the remaining height.
    ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
        if !app.panels.groups.create_participants.is_empty() {
            ui.add_space(SP_2);
            if action_button(ui, t, crate::icons::Icon::ArrowForward) {
                *go_next = true;
            }
        }
        ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
            ui.set_width(ui.available_width());
            crate::widgets::search_pill(
                ui,
                t,
                egui::Id::unique("new_group_search"),
                &crate::i18n::t("chats.search_name_number_username"),
                &crate::i18n::t("search.clear"),
                &mut app.panels.groups.create_search,
            );
            if !app.panels.groups.create_participants.is_empty() {
                ui.add_space(SP_2);
                // Photos resolve up front, like the list's:
                // the resolver needs the app mutably, so the
                // picks are cloned out of it first.
                let picked = app.panels.groups.create_participants.clone();
                let photos: Vec<crate::widgets::AvatarPhoto> = picked
                    .iter()
                    .map(|contact| app.new_chat_contact_photo(ui.ctx(), contact))
                    .collect();
                let mut remove: Option<usize> = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, contact) in picked.iter().enumerate() {
                        if participant_chip(ui, t, contact, photos[i]) {
                            remove = Some(i);
                        }
                    }
                });
                if let Some(i) = remove {
                    app.panels.groups.create_participants.remove(i);
                }
            }
            draw_participant_list(app, ui, t);
        });
    });
}

/// The participant picker's contact list: the new-chat
/// picker's merged contacts under the page's own search,
/// in alphabetical sections, each row carrying its pick
/// checkbox. An empty result paints the same no-contacts
/// line the picker paints.
fn draw_participant_list(app: &mut crate::state::App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    let contacts = crate::live::filter_new_chat_contacts(
        &app.new_chat_contacts(),
        &app.panels.groups.create_search,
    );
    app.ensure_picker_abouts(&contacts);
    if contacts.is_empty() {
        ui.add_space(SP_2);
        crate::empty_states::inline(
            ui,
            t,
            crate::empty_states::Pictogram::Person,
            &crate::i18n::t("chats.no_contacts"),
        );
        ui.add_space(SP_1);
        return;
    }
    // Photos resolve up front, like the picker's: the
    // resolver needs the app mutably.
    let photos: Vec<crate::widgets::AvatarPhoto> =
        contacts.iter().map(|contact| app.new_chat_contact_photo(ui.ctx(), contact)).collect();
    egui::ScrollArea::vertical().id_salt("new_group_contacts").show(ui, |ui| {
        let mut section: Option<char> = None;
        for (contact, photo) in contacts.iter().zip(photos.iter()) {
            let key = super::menus::new_chat_section_key(&contact.name);
            if section != Some(key) {
                section = Some(key);
                ui.add_space(SP_2);
                ui.label(
                    RichText::new(key.to_string())
                        .size(tokens::rich::BODY_SIZE)
                        .color(rgb(t.text_secondary)),
                );
                ui.add_space(SP_1);
            }
            let selected =
                app.panels.groups.create_participants.iter().any(|c| same_participant(c, contact));
            if contact_row(ui, t, contact, *photo, selected) {
                toggle_participant(app, contact);
            }
        }
    });
}

/// The new-group flow's second page, the native
/// construction: the group photo circle, the subject field,
/// and the accent create button at the panel's bottom
/// right, reporting through `create`. A failed create keeps
/// the page open with the error inline (see
/// App::do_create_group).
pub(crate) fn draw_info_page(
    app: &mut crate::state::App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    create: &mut bool,
) {
    ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
        ui.add_space(SP_2);
        if action_button(ui, t, crate::icons::Icon::Check) {
            *create = true;
        }
        // The content scrolls under the pinned create
        // button, so on a short panel the photo circle and
        // the subject field stay reachable instead of
        // clipping under the button. Inside the scroll
        // area the layout returns to top-down (the page's
        // bottom-up layout would otherwise stack the
        // content from the bottom, subject field above
        // the photo circle), the same wrap the
        // participants page uses.
        egui::ScrollArea::vertical().id_salt("new_group_info").show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(ui.available_width());
                draw_info_content(app, ui, t);
            });
        });
    });
}

/// One contact row of the group participant picker: the
/// new-chat picker's row (photo or initials avatar, then
/// the name), plus the selection disc at the right edge on
/// a picked row only: WhatsApp paints the accent disc with
/// its check on a picked contact and nothing at all on an
/// unpicked one. Returns true when clicked (a click
/// toggles the pick).
fn contact_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    contact: &crate::state::NewChatContact,
    photo: crate::widgets::AvatarPhoto,
    selected: bool,
) -> bool {
    let row = crate::widgets::list_row_std(
        ui,
        t,
        ("new_group_contact", contact.name.clone(), contact.phone.clone()),
        selected,
        egui::Sense::click(),
    );
    crate::widgets::paint_avatar_state(
        ui.painter(),
        row.avatar_center(),
        25.0,
        &contact.name,
        false,
        super::menus::new_chat_seed(&contact.name, &contact.phone),
        photo,
    );
    crate::widgets::paint_row_title(
        ui,
        &row,
        &contact.name,
        crate::theme::medium(tokens::rich::TITLE_SIZE),
        rgb(t.text_primary),
        row.rect.width() - 86.0,
    );
    if !contact.about.is_empty() {
        crate::widgets::paint_row_snippet(
            ui,
            &row,
            &contact.about,
            egui::FontId::proportional(tokens::TEXT_BODY2),
            rgb(t.text_secondary),
            row.rect.right() - 52.0,
        );
    }
    let center = egui::pos2(row.rect.right() - 26.0, row.rect.center().y);
    if selected {
        ui.painter().circle_filled(center, 11.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            center,
            crate::icons::SIZE_ROW,
            rgb(t.on_accent()),
            rgb(t.accent),
        );
    }
    let row_label = if contact.about.is_empty() {
        contact.name.clone()
    } else {
        format!("{}, {}", contact.name, contact.about)
    };
    row.response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, selected, row_label.clone())
    });
    row.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One picked participant's chip on the participant
/// picker: the contact's photo (or initials avatar), the
/// name, and a trailing x, on a pill. Returns true when
/// the x is clicked (the pick is removed).
fn participant_chip(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    contact: &crate::state::NewChatContact,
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
                    &contact.name,
                    false,
                    super::menus::new_chat_seed(&contact.name, &contact.phone),
                    photo,
                );
                // A long name truncates inside the chip
                // instead of pushing the remove target past
                // the dialog edge; the full name stays on
                // hover and in the remove label below.
                ui.scope(|ui| {
                    ui.set_max_width(180.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&contact.name)
                                .size(tokens::rich::BODY_SIZE)
                                .color(rgb(t.text_primary)),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&contact.name);
                });
                // 24 pt hit target, the WCAG 2.5.8 AA floor;
                // the glyph keeps its native size and the
                // chip keeps its native height.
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
                let remove_label = crate::i18n::tf("common.remove_named", "name", &contact.name);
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

/// WhatsApp's group subject limit, in characters: the
/// subject field stops taking input there, and its counter
/// counts down from it.
pub(crate) const GROUP_SUBJECT_MAX: usize = 100;

/// Truncates a group subject to [`GROUP_SUBJECT_MAX`]
/// characters, on a character boundary. Applied to the
/// field's value after every edit, so the draft the create
/// sends can never carry a longer subject than WhatsApp
/// accepts.
pub(crate) fn truncate_subject(value: &mut String) {
    if value.chars().count() > GROUP_SUBJECT_MAX {
        *value = value.chars().take(GROUP_SUBJECT_MAX).collect();
    }
}

/// The characters a group subject may still take.
pub(crate) fn subject_remaining(value: &str) -> usize {
    GROUP_SUBJECT_MAX.saturating_sub(value.chars().count())
}

/// The group subject field, the native anatomy: frameless
/// text over a baseline rule instead of a boxed field, the
/// rule faint at rest and in the accent at full weight
/// while the field has keyboard focus, and the remaining
/// character count at the field's right end while the field
/// is in use (focused, or holding text). Input stops at
/// WhatsApp's 100-character subject limit.
fn subject_field(ui: &mut egui::Ui, t: core::theme::Tokens, value: &mut String, hint: &str) {
    let width = ui.available_width();
    // A subject holding text reserves the counter's slot at
    // the field's right end, so a near-limit subject never
    // runs under its own count.
    let reserve = if value.is_empty() { 0.0 } else { 28.0 };
    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(2, 8));
    let shown = frame.show(ui, |ui| {
        ui.add(
            egui::TextEdit::singleline(value)
                .frame(egui::Frame::NONE)
                .hint_text(hint)
                .desired_width((width - 4.0 - reserve).max(0.0)),
        )
    });
    truncate_subject(value);
    let rect = shown.response.rect;
    let y = rect.bottom() + 1.0;
    let focused = shown.inner.has_focus();
    let (color, weight) = if focused { (rgb(t.accent), 2.0) } else { (rgb(t.text_faint), 1.0) };
    ui.painter().hline(rect.x_range(), y, egui::Stroke::new(weight, color));
    if focused || !value.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 2.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            subject_remaining(value).to_string(),
            egui::FontId::proportional(tokens::TEXT_CAPTION),
            rgb(t.text_secondary),
        );
    }
}

/// The group flow's circular accent action button (the
/// native next / create affordance): a 48 px accent disc
/// with a light glyph, painted like the portrait FAB.
/// Returns true when clicked.
fn action_button(ui: &mut egui::Ui, t: core::theme::Tokens, icon: crate::icons::Icon) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::click());
    ui.painter().circle_filled(rect.center(), 24.0, rgb(t.accent));
    crate::icons::draw(
        ui.painter(),
        icon,
        rect.center(),
        // Derived scale: half the 48 px hit box, the FAB's
        // own proportion.
        24.0,
        rgb(t.on_accent()),
        rgb(t.accent),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The group-info page's content: the photo circle and the
/// subject field, and nothing else: WhatsApp's step carries
/// no participant listing (the picks are reviewed on the
/// participants page, and Back returns there with the draft
/// intact). Drawn inside the page's scroll area (see
/// draw_info_page).
fn draw_info_content(app: &mut crate::state::App, ui: &mut egui::Ui, t: core::theme::Tokens) {
    // The photo circle: the group's avatar with the
    // camera affordance, the native page's
    // centrepiece, and the whole circle is the
    // picker: a click opens the file dialog and the
    // picked picture previews in the circle (the
    // channel create page's construction). The
    // circle is painted in a fixed-height row,
    // centered by hand: a `vertical_centered` child
    // here claims the scroll area's whole viewport
    // height for itself and pushes the subject field
    // below the fold (the defect the 1:1 rig probe
    // caught on the nightly build as well).
    let (row, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), egui::Sense::click());
    let center = row.center();
    // Only the circle is the picker, not the row's
    // empty flanks.
    let pick = resp.clicked()
        && resp.interact_pointer_pos().is_some_and(|pos| pos.distance(center) <= 60.0);
    match &app.panels.groups.create_picture {
        Some((_, tex)) => {
            crate::widgets::paint_photo_avatar(ui.painter(), center, 60.0, tex.id());
        }
        None => {
            ui.painter().circle_filled(center, 60.0, rgb(t.bg_panel_alt));
            crate::icons::draw(
                ui.painter(),
                crate::icons::Icon::PhotoCamera,
                center,
                crate::icons::SIZE_LARGE,
                rgb(t.text_secondary),
                rgb(t.bg_panel_alt),
            );
        }
    }
    if resp.hovered()
        && ui.ctx().input(|i| i.pointer.hover_pos()).is_some_and(|pos| pos.distance(center) <= 60.0)
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if pick {
        pick_group_create_picture(app, ui.ctx());
    }
    ui.add_space(SP_3);
    subject_field(ui, t, &mut app.panels.groups.create_name, &crate::i18n::t("groups.name_label"));
    if let Some(error) = &app.panels.groups.create_error {
        ui.add_space(SP_1);
        ui.label(RichText::new(error.clone()).size(tokens::TEXT_CAPTION).color(rgb(t.danger)));
    }
}

/// Claims the answering upsert for an in-flight
/// CreateGroup (P2-31): the group exists now, so the
/// Busy banner becomes the Info outcome. The caller
/// settles the staged create picture at the end of the
/// upsert, once the group's JID is registered.
pub(crate) fn claim_group_create(app: &mut crate::state::App, kind: backend::LiveChatKind) -> bool {
    let claimed = app.panels.groups.create_pending && kind == backend::LiveChatKind::Group;
    if claimed {
        app.panels.groups.create_pending = false;
        app.shell.notice = Some(crate::state::Notice::info(crate::i18n::t("notice.group_created")));
    }
    claimed
}

/// Sends the picture picked on the group-info page for
/// the group whose creation just landed. Its own
/// Busy/outcome notices replace the created Info, the
/// channel create's ordering.
pub(crate) fn settle_group_create_picture(app: &mut crate::state::App, chat_id: u64) {
    if let Some(picture) = app.panels.groups.pending_create_picture.take() {
        app.set_group_picture(chat_id, Some(picture));
    }
}

/// Picks the new group's picture: a blocking OS file
/// dialog, then the own-profile preparation (square 640
/// JPEG). A file that cannot be read or is not an image
/// is an honest error before anything is stored, in the
/// preparation's own words. The bytes ride the pending
/// create and are sent as the group's picture once the
/// creation lands; the circle previews the decoded pick.
/// The channel create's picker, same preparation.
fn pick_group_create_picture(app: &mut crate::state::App, ctx: &egui::Context) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
        .set_title(crate::i18n::t("groups.add_photo"))
        .pick_file()
    else {
        return;
    };
    let prepared = std::fs::read(&path)
        .map_err(|e| format!("Could not read that file: {e}"))
        .and_then(|bytes| crate::profile::prepare_profile_jpeg(&bytes));
    match prepared {
        Ok(jpeg) => match image::load_from_memory(&jpeg) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let tex = ctx.load_texture(
                    "group_create_photo",
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
                    egui::TextureOptions::default(),
                );
                app.panels.groups.create_picture = Some((jpeg, tex));
            }
            Err(e) => {
                app.shell.notice =
                    Some(crate::state::Notice::error(format!("That image cannot be used: {e}")));
            }
        },
        Err(e) => {
            app.shell.notice = Some(crate::state::Notice::error(e));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The subject cap: a value at the limit keeps every
    /// character, a longer one truncates to exactly the
    /// limit, on a character boundary (a multi-byte character
    /// at the cut is never split).
    #[test]
    fn truncate_subject_stops_at_the_limit() {
        let mut at = "a".repeat(GROUP_SUBJECT_MAX);
        truncate_subject(&mut at);
        assert_eq!(at.chars().count(), GROUP_SUBJECT_MAX);
        let mut over = "a".repeat(GROUP_SUBJECT_MAX + 25);
        truncate_subject(&mut over);
        assert_eq!(over.chars().count(), GROUP_SUBJECT_MAX);
        let mut wide = "é".repeat(GROUP_SUBJECT_MAX + 1);
        truncate_subject(&mut wide);
        assert_eq!(wide.chars().count(), GROUP_SUBJECT_MAX);
        assert!(wide.chars().all(|c| c == 'é'), "no split characters: {wide}");
    }

    /// The counter counts characters down from the limit and
    /// never goes negative on an over-limit draft (a pasted
    /// value the field has not truncated yet).
    #[test]
    fn subject_remaining_counts_down_and_floors_at_zero() {
        assert_eq!(subject_remaining(""), GROUP_SUBJECT_MAX);
        assert_eq!(subject_remaining("Halo"), GROUP_SUBJECT_MAX - 4);
        assert_eq!(subject_remaining(&"a".repeat(GROUP_SUBJECT_MAX + 3)), 0);
    }
}

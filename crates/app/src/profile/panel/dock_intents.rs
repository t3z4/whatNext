//! Applying the profile dock's gathered intents after the draw:
//! disappearing actions, gallery actions, the `ProfileIntents`
//! flags, and the close leg. All helpers here are moves of the
//! post-draw tail of `draw_profile_dock`.

use super::super::ProfileKind;
use super::dock_parts::ProfileDockCtx;
use crate::state::{App, Notice, UiConfirm};

pub(crate) fn apply_profile_dock_actions(app: &mut App, dock: &mut ProfileDockCtx) {
    if dock.disappearing_actions.back {
        app.shell.disappearing_open = false;
    }
    if let Some(secs) = dock.disappearing_actions.pick {
        app.set_disappearing_timer(dock.chat.id, secs);
    }
    if dock.disappearing_actions.open_settings {
        // The footer's link lands on the default-timer row
        // of Settings > Privacy & Security, the real
        // account default this panel's footer names.
        app.shell.disappearing_open = false;
        app.panels.profile_open = false;
        app.shell.screen = crate::state::Screen::Settings;
        app.open_setting("Privacy & Security", "privacy.default_timer");
    }
    app.apply_gallery_actions(std::mem::take(&mut dock.gallery_actions));
    if dock.intents.toggle_block {
        app.toggle_block_contact(dock.chat.id);
    }
    if dock.intents.report {
        app.report_chat(dock.chat.id);
    }
    if dock.intents.open_verify {
        app.panels.profile_verify = true;
    }
    if dock.intents.open_starred {
        app.panels.profile_starred = true;
    }
    if dock.intents.open_chat_lock {
        app.panels.profile_chat_lock = true;
    }
    if let Some(page) = dock.intents.open_group_page {
        app.panels.groups.profile_group_page = Some(page);
        if page == "invite" {
            if let Some(jid) = app.live_jid(dock.chat.id) {
                app.send_backend(backend::BackendCommand::FetchGroupInviteLink {
                    chat_jid: jid,
                    reset: false,
                });
            }
        }
    }
    if dock.intents.open_notifications {
        app.panels.profile_notifications = true;
    }
    if let Some(msg_id) = dock.subpage_actions.open_message {
        // A starred entry click locates the message in the
        // conversation and closes the dock onto it, the way
        // the global starred panel treats the open dock.chat.
        app.conversation.scroll_to_message = Some(msg_id);
        app.conversation.highlight_message = Some(msg_id);
        app.conversation.highlight_started = None;
        app.panels.profile_starred = false;
        dock.close = true;
    }
    if dock.intents.toggle_favorite {
        app.apply_favorite(dock.chat.id, !dock.chat.favorite);
    }
    if dock.intents.open_labels {
        // The Add to list row opens the same label
        // checklist the dock.chat row menu's Labels entry opens.
        app.panels.business.label_picker =
            Some(crate::state::LabelPickerTarget::Chat(dock.chat.id));
    }
    if let Some(id) = dock.intents.open_chat {
        dock.open_sibling = Some(id);
    }
    if dock.intents.toggle_lock {
        app.request_lock_chat(dock.chat.id, !dock.chat.locked);
    }
    if dock.intents.toggle_mute {
        dock.toggle_mute = true;
    }
}

pub(crate) fn apply_profile_dock_confirm(app: &mut App, dock: &mut ProfileDockCtx) {
    if dock.business_share {
        app.shell.notice = Some(Notice::info(crate::i18n::t("business.profile_copied")));
    }
    if dock.add_contact {
        // The Add circle opens the app's add-contact
        // path, the new-contact form, prefilled with this
        // contact's name and number; its save sends the
        // SaveContact command. The dock closes onto it.
        // The prefill number is the contact's phone form
        // (never an @lid's digits), and the form takes
        // over the shared new-dock.chat state clean: a lookup
        // or save still in flight from the form's previous
        // use is keyed on the markers below, and its late
        // outcome would otherwise act on this form (a
        // landed save starts a lookup for this number, a
        // landed lookup opens the old contact's dock.chat).
        let number =
            dock.user_id_line.as_deref().map(|jid| app.contact_phone_form(jid)).unwrap_or_default();
        app.panels.new_chat.first_name = dock.chat.title.clone();
        app.panels.new_chat.last_name = String::new();
        app.panels.new_chat.phone = number;
        app.panels.new_chat.form_dirty = false;
        app.panels.new_chat.save_error = None;
        app.panels.new_chat.error = None;
        app.panels.new_chat.not_found = None;
        app.panels.new_chat.checking = None;
        app.panels.new_chat.saving = None;
        app.panels.new_chat.username_checking = None;
        app.panels.new_chat.open = true;
        app.panels.new_chat.step = crate::state::NewChatStep::ContactForm;
        dock.close = true;
    }
    if dock.intents.clear_chat {
        // No reset here or at the other entry points: the
        // confirm's Keep-starred toggle opens at the user's
        // last choice (default OFF), never re-armed.
        app.shell.ui_confirm =
            Some(UiConfirm::ClearChat { chat_id: dock.chat.id, name: dock.chat.title.clone() });
    }
    if dock.intents.delete_chat {
        app.shell.ui_confirm =
            Some(UiConfirm::DeleteChat { chat_id: dock.chat.id, name: dock.chat.title.clone() });
    }
    if dock.intents.exit_group {
        let confirm =
            super::super::community::leave_confirm(&dock.chat, dock.kind, dock.community.as_ref());
        app.shell.ui_confirm = Some(confirm);
    }
    if dock.intents.remove_contact {
        app.shell.ui_confirm = Some(UiConfirm::RemoveContact {
            chat_id: dock.chat.id,
            name: app.display_chat_title(&dock.chat),
        });
    }
    if let Some(secs) = dock.intents.ephemeral_pick {
        app.set_disappearing_timer(dock.chat.id, secs);
    }
    if dock.intents.open_disappearing {
        app.shell.disappearing_open = true;
    }
    if let Some(section) = dock.intents.gallery {
        app.panels.gallery_section = Some(section);
    }
}

pub(crate) fn apply_profile_dock_close(app: &mut App, dock: &mut ProfileDockCtx) {
    if dock.toggle_mute {
        // Same routing as the header menu: apply_chat_action
        // flips locally at once and sends the backend command
        // in live mode.
        app.apply_chat_action(dock.chat.id, dock.chat.archived, dock.chat.pinned, !dock.chat.muted);
    }
    if let Some(id) = dock.open_sibling {
        app.select_chat_now(id);
        dock.close = true;
    }
    if dock.group_photo_pick {
        // The pick itself: a blocking OS dialog, then the
        // own-profile preparation (square 640 JPEG), then
        // the command. A file that cannot be read or is not
        // an image is an honest error before anything is
        // sent, in the preparation's own words.
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
            .pick_file()
        {
            match std::fs::read(&path) {
                Ok(bytes) => match super::super::my_profile::prepare_profile_jpeg(&bytes) {
                    Ok(jpeg) => app.set_group_picture(dock.chat.id, Some(jpeg)),
                    Err(e) => app.shell.notice = Some(Notice::error(e)),
                },
                Err(e) => {
                    app.shell.notice =
                        Some(Notice::error(crate::i18n::tf(
                            "profile.group_picture_read_failed",
                            "error",
                            &e.to_string(),
                        )));
                }
            }
        }
    }
    if dock.intents.focus_search {
        // The dock's Search action promises search inside
        // this conversation (its placement beside the call
        // action says so): open the in-dock.chat search panel for
        // the dock.chat the dock describes (the panel takes the
        // dock slot over), and dock.close the dock back onto the
        // conversation. (Before this fix the action focused
        // the dock.chat-list search instead, which searches other
        // chats entirely.)
        app.open_chat_search();
        app.conversation.chat_search.chat_id = app.chatlist.selected_chat;
        dock.close = true;
    }
    if let Some(text) = dock.intents.suggestion.take() {
        app.conversation.composer.draft = text;
        dock.close = true;
    }
    if dock.intents.start_call {
        app.start_call_from_header();
    }
    app.dispatch_dock_commands(std::mem::take(&mut dock.dock_commands));
    if dock.edit_pencil {
        // The header pencil performs the panel's own edit
        // action: for a group it toggles the description
        // editor, exactly like the pencil beside the
        // description; for the own dock.chat it opens the own
        // profile editor.
        if dock.kind == ProfileKind::Group {
            app.panels.group_desc_edit_open = !app.panels.group_desc_edit_open;
        } else {
            app.open_my_profile();
        }
    }
    if dock.close || dock.intents.close {
        app.panels.profile_open = false;
        app.panels.business.catalog_open_for = None;
        app.panels.gallery_section = None;
        app.shell.disappearing_open = false;
        app.panels.profile_starred = false;
        app.panels.profile_chat_lock = false;
        app.panels.profile_notifications = false;
        app.panels.profile_form_for = None;
        app.panels.groups.members_requested.remove(&dock.chat.id);
        if let Some(jid) = app.live_jid(dock.chat.id) {
            app.panels.business.profiles_failed.remove(&jid);
        }
    }
}

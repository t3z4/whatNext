use crate::state::App;
use crate::theme::rgb;
use core::filter::ChatFilter;
use core::theme::Tokens;
use eframe::egui::{self, RichText};

impl App {
    /// The single-pane chat list header: the app name on the
    /// left and a kebab menu on the right carrying the
    /// destinations the rail holds in two-pane mode (New
    /// chat, Starred, Settings), the phone pattern of one
    /// title and one menu.
    /// On a filtered page (Channels, Groups, Archived) the
    /// header is instead a back chevron and the destination's
    /// own title: those pages are full-screen here, and the
    /// chevron is the way back to the chat list.
    pub(super) fn draw_chat_list_header_portrait(&mut self, ui: &mut egui::Ui, t: Tokens) {
        let mut go: Option<crate::state::Screen> = None;
        let mut new_chat = false;
        let mut select_chats = false;
        ui.horizontal(|ui| {
            if self.shell.screen.is_filtered_list() {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronLeft,
                    32.0,
                    &crate::i18n::ts("common.back"),
                    None,
                )
                .clicked()
                {
                    go = Some(crate::state::Screen::Chats);
                }
                ui.set_max_width((ui.available_width() - 8.0).max(60.0));
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::i18n::ts(self.shell.screen.filtered_title_key()))
                            .font(crate::theme::medium(15.0))
                            .color(rgb(t.text_primary)),
                    )
                    .truncate(),
                );
                return;
            }
            // The app name is the title, like the phone client:
            // the brand is a name, not a localized string.
            ui.label(
                RichText::new("whatNext")
                    .font(crate::theme::semibold(19.0))
                    .color(rgb(t.text_primary)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let kebab = crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::MoreVert,
                    32.0,
                    &crate::i18n::ts("conversation.more_options"),
                    None,
                );
                crate::widgets::stock_menu_popup(
                    &kebab,
                    t,
                    Some(220.0),
                    crate::widgets::StockMenuFrame::Menu,
                    |ui| match portrait_kebab_menu(ui, t) {
                        PortraitPick::NewChat => new_chat = true,
                        PortraitPick::Starred => go = Some(crate::state::Screen::Starred),
                        PortraitPick::SelectChats => select_chats = true,
                        PortraitPick::Settings => go = Some(crate::state::Screen::Settings),
                        PortraitPick::None => {}
                    },
                );
            });
        });
        if new_chat {
            self.panels.new_chat.open = true;
        }
        if select_chats {
            super::select::start_chat_selection(ui.ctx());
        }
        if let Some(screen) = go {
            self.shell.screen = screen;
            if screen == crate::state::Screen::Chats {
                self.chatlist.filter = ChatFilter::All;
            }
        }
    }
}

/// What the single-pane header kebab was picked for.
enum PortraitPick {
    None,
    NewChat,
    Starred,
    SelectChats,
    Settings,
}

/// The single-pane header kebab's rows: the destinations
/// the rail holds in two-pane mode, plus Select chats.
fn portrait_kebab_menu(ui: &mut egui::Ui, t: Tokens) -> PortraitPick {
    let mut pick = PortraitPick::None;
    for (icon, key, value) in [
        (crate::icons::Icon::Chat, "chats.new_chat", PortraitPick::NewChat),
        (crate::icons::Icon::Star, "nav.starred", PortraitPick::Starred),
        (crate::icons::Icon::CheckCircle, "chats.select_chats", PortraitPick::SelectChats),
        (crate::icons::Icon::Settings, "nav.settings", PortraitPick::Settings),
    ] {
        if crate::widgets::menu_item_icon(ui, t, Some(icon), crate::i18n::ts(key), None).clicked() {
            pick = value;
            ui.close();
        }
    }
    pick
}

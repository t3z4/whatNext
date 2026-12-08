use crate::state::App;
use eframe::egui::{self};

impl App {
    /// The content area next to the rail and the left panel:
    /// the conversation. The community home is not drawn here:
    /// native renders it as a left-panel page, so the shell's
    /// panel dispatch draws it in place of the panel (see
    /// `draw_community_home`). On a filtered list destination
    /// (Channels, Groups, Archived) whose filter does not
    /// contain the selected chat, the empty conversation
    /// placeholder takes the conversation's place, so the two
    /// panes never disagree about what is selected.
    /// The left panel for a list screen: the screen's own
    /// panel, except an open community home takes the slot
    /// (native renders the home in the left panel), whichever
    /// surface opened it, while the content area keeps the
    /// conversation.
    pub(super) fn draw_left_panel(&mut self, root: &mut egui::Ui, home_open: bool) {
        if home_open {
            self.draw_community_home(root);
        } else {
            match self.shell.screen {
                crate::state::Screen::Starred => self.draw_starred_panel(root),
                crate::state::Screen::Labels => self.draw_labels_panel(root),
                crate::state::Screen::Calls => self.draw_calls_panel(root),
                crate::state::Screen::Channels => self.draw_channels_panel(root),
                crate::state::Screen::Communities => self.draw_communities_panel(root),
                crate::state::Screen::BugCenter => {
                    crate::bug_center::draw_bug_center_panel(self, root)
                }
                _ if self.panels.new_chat.open => self.draw_new_chat_panel(root),
                _ => self.draw_chat_list(root),
            }
        }
    }

    pub(super) fn draw_content(&mut self, root: &mut egui::Ui) {
        if !self.selection_in_current_filter() || !self.shell.conversation_open {
            // No conversation is open in the pane: the
            // destination's own empty state takes the pane
            // (NUI-9), never a foreign chat and never the old
            // generic placeholder.
            self.draw_conversation_placeholder(root);
        } else {
            self.draw_conversation(root);
        }
    }
}

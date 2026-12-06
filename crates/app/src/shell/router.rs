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

//! The Help and feedback page: the project presented in
//! the content area, not drilled into the settings panel.
//! In the two-pane layout the panel keeps the settings menu
//! (the Help row shows selected) and this page takes the
//! conversation area; in the single-pane layout the settings
//! dispatch swaps the panel for it like every other page.
//!
//! The page is an index, not a dump: the identity block
//! over three chevron rows, one per sub-page, and each
//! sub-page drills in inside the same area (the native
//! settings drill-in, the Privacy page's pattern). The
//! About sub-page carries the app facts (version, license,
//! creator, built with, the unofficial-client note) and the
//! Updates group, so the update dot on the Help row lands on
//! the status and the action it points at; the
//! project sub-page carries this project's own doors (the
//! GitHub repository, its releases, the bug report); the
//! WhatsApp help sub-page carries WhatsApp's own help (the
//! Help Center and the Privacy Policy are WhatsApp's and
//! Meta's pages, for the WhatsApp service and the reader's
//! WhatsApp account, not this app's support). Two owners
//! stay apart: no sub-page mixes them. The About page
//! still exists behind the launch screen argument; the
//! About sub-page's version, license and creator rows and
//! its Updates group are the same rows that page paints.

use super::*;
use crate::tokens;

/// The WhatsApp Help Center the WhatsApp group's row opens.
const HELP_CENTER_URL: &str = "https://faq.whatsapp.com";
/// The WhatsApp Privacy Policy the WhatsApp group's row opens.
const PRIVACY_POLICY_URL: &str = "https://www.whatsapp.com/legal/privacy-policy";

/// Whether a stored Help sub-page name is one the page
/// can paint. Anything else is stale state and clears
/// back to the index instead of falling through to the
/// WhatsApp sub-page under a wrong title.
fn help_sub_valid(sub: &str) -> bool {
    matches!(sub, "about" | "github" | "whatsapp")
}

/// A Help sub-page's title: the same wording the index
/// row that opens it carries.
fn help_sub_title(sub: &str) -> String {
    match sub {
        "about" => crate::i18n::t("help_page.about_row"),
        "github" => crate::i18n::t("help_page.group_project"),
        _ => crate::i18n::t("help_page.group_whatsapp"),
    }
}

impl App {
    /// The open Help sub-page when it names a real
    /// sub-page; stale names clear to the index.
    fn valid_help_subpage(&mut self) -> Option<&'static str> {
        match self.panels.help_subpage {
            Some(name) if help_sub_valid(name) => Some(name),
            Some(_) => {
                self.panels.help_subpage = None;
                None
            }
            None => None,
        }
    }

    /// The page body, painted by the settings dispatch where
    /// the shared header already carries the title (the
    /// single-pane layout). The two-pane layout presents the
    /// same bodies through `draw_help_page` instead. An open
    /// sub-page slides in over the index, the Privacy page's
    /// drill treatment.
    pub(crate) fn page_help(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let sub = self.valid_help_subpage();
        let (key, depth) = match sub {
            Some(name) => (crate::shell::panel_key_str(name), 1),
            None => (0, 0),
        };
        self.with_subpanel_slide(ui, key, depth, |this, ui| {
            if let Some(sub) = sub {
                this.help_subpage(ui, t, sub);
            } else {
                this.help_index_body(ui, t);
            }
        });
    }

    /// The page in the two-pane content area: the page's own
    /// header over a scrolled column centred in the area,
    /// the presentation the other full-pane surfaces use.
    /// With a sub-page open the header is the sub-page's
    /// back step and title; the body below is the index or
    /// the sub-page, in the same column.
    pub(crate) fn draw_help_page(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let sub = self.valid_help_subpage();
        ui.add_space(SP_4);
        ui.horizontal(|ui| {
            ui.add_space(28.0);
            if let Some(sub) = sub {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::ChevronLeft,
                    32.0,
                    &crate::i18n::t("common.back"),
                    None,
                )
                .clicked()
                {
                    self.panels.help_subpage = None;
                }
                ui.add_space(SP_1);
                ui.label(
                    RichText::new(help_sub_title(sub))
                        .font(crate::theme::semibold(tokens::settings::HEADING_SIZE)),
                );
            } else {
                ui.label(
                    RichText::new(crate::i18n::t("settings.panel_help"))
                        .font(crate::theme::semibold(tokens::settings::HEADING_SIZE)),
                );
            }
        });
        ui.add_space(SP_4);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let width = (ui.available_width() - 32.0).clamp(0.0, 720.0);
            let offset = ((ui.available_width() - width) / 2.0).max(0.0);
            ui.horizontal(|ui| {
                ui.add_space(offset);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    if let Some(sub) = sub {
                        self.help_sub_body(ui, t, sub);
                    } else {
                        self.help_index_body(ui, t);
                    }
                });
            });
            ui.add_space(SP_4);
        });
    }

    /// One sub-page in the single-pane presentation: its
    /// own back header over its body. The two-pane layout
    /// paints the same body under `draw_help_page`'s header
    /// instead.
    fn help_subpage(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, sub: &'static str) {
        if self.help_sub_header(ui, t, sub) {
            self.panels.help_subpage = None;
            return;
        }
        self.help_sub_body(ui, t, sub);
    }

    /// A sub-page's header in the single-pane presentation:
    /// a back chevron to the index and the sub-page's own
    /// title, the Privacy sub-pages' pattern. Returns true
    /// when back was clicked; the caller closes the
    /// sub-page and returns.
    fn help_sub_header(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, sub: &str) -> bool {
        let mut back = false;
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronLeft,
                28.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.label(
                RichText::new(help_sub_title(sub))
                    .font(crate::theme::semibold(crate::theme::TEXT_TITLE)),
            );
        });
        ui.add_space(SP_4);
        back
    }

    /// The index: the identity block (the app's own mark,
    /// its name and the one-line description the README
    /// leads with) over one card of chevron rows, one per
    /// sub-page. The About row carries the running version
    /// as its value, the native settings-row grammar.
    fn help_index_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        ui.horizontal(|ui| {
            if let Some(tex) = crate::widgets::brand_texture(ui.ctx(), t) {
                ui.image((tex, egui::Vec2::splat(44.0)));
            }
            ui.add_space(SP_2);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("whatNext")
                        .font(crate::theme::semibold(tokens::settings::WORDMARK_SIZE)),
                );
                ui.label(
                    RichText::new(crate::i18n::t("help_page.tagline"))
                        .font(FontId::proportional(tokens::TEXT_BODY2))
                        .color(rgb(t.text_secondary)),
                );
            });
        });
        ui.add_space(SP_4);
        ui.add_space(SP_2);
        let mut open: Option<&'static str> = None;
        settings_card(ui, t, |ui| {
            if nav_row(
                ui,
                "help.about",
                t,
                &crate::i18n::t("help_page.about_row"),
                &version_label(),
            ) {
                open = Some("about");
            }
            divider(ui, t);
            if nav_row(ui, "help.github", t, &crate::i18n::t("help_page.group_project"), "") {
                open = Some("github");
            }
            divider(ui, t);
            if nav_row(ui, "help.whatsapp", t, &crate::i18n::t("help_page.group_whatsapp"), "") {
                open = Some("whatsapp");
            }
        });
        if let Some(sub) = open {
            self.panels.help_subpage = Some(sub);
        }
    }

    /// A sub-page's body, shared by both presentations.
    fn help_sub_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens, sub: &str) {
        match sub {
            "about" => self.help_about_body(ui, t),
            "github" => self.help_github_body(ui, t),
            _ => self.help_whatsapp_body(ui, t),
        }
    }

    /// The About sub-page: the app facts, the same rows
    /// the About page paints, then its Updates group. The
    /// Help row carries the update dot, so this sub-page is
    /// where that dot's status, check and offer must answer;
    /// the rail entry alone left portrait layouts (no rail)
    /// and dot followers with a version number and no way
    /// to act on it.
    fn help_about_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        settings_card(ui, t, |ui| {
            row_with(ui, t, &crate::i18n::t("about_page.version"), "", |ui| {
                ui.label(RichText::new(version_label()).color(rgb(t.text_secondary)));
            });
            divider(ui, t);
            row_with(ui, t, &crate::i18n::t("about_page.license"), "", |ui| {
                ui.label(RichText::new("MIT").color(rgb(t.text_secondary)));
            });
            divider(ui, t);
            row_with(ui, t, &crate::i18n::t("about_page.created_by"), "", |ui| {
                ui.label(RichText::new("t3z4").color(rgb(t.text_secondary)));
            });
            divider(ui, t);
            row_with(
                ui,
                t,
                &crate::i18n::t("about_page.built_with"),
                &crate::i18n::t("about_page.built_with_summary"),
                |_| {},
            );
            divider(ui, t);
            row_with(
                ui,
                t,
                &crate::i18n::t("about_page.unofficial"),
                &crate::i18n::t("about_page.unofficial_body"),
                |_| {},
            );
        });
        self.updates_section(ui, t);
    }

    /// The project sub-page: this project's own doors. The
    /// bug report keeps the existing flow exactly: the
    /// prefilled issue page, opened (or copied, when no
    /// opener answers) as the About page's row opens it;
    /// nothing is submitted from inside the app.
    fn help_github_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        let mut report_bug = false;
        let mut open: Option<String> = None;
        settings_card(ui, t, |ui| {
            if let Some(url) = self.github_row(ui, t) {
                open = Some(url);
            }
            divider(ui, t);
            if let Some(url) = self.releases_row(ui, t) {
                open = Some(url);
            }
            divider(ui, t);
            row_with(ui, t, &crate::i18n::t("help_page.contact_us"), "", |ui| {
                let label = crate::i18n::t("about_page.report_bug");
                if crate::widgets::button(ui, t, &label, crate::widgets::Btn::Secondary).clicked() {
                    report_bug = true;
                }
            });
        });
        if let Some(url) = open {
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
        if report_bug {
            let url = core::crash::bug_issue_url();
            crate::crash_ui::open_or_copy(self, ui, &url);
        }
    }

    /// The WhatsApp help sub-page: WhatsApp's own doors,
    /// under the note that keeps the two owners apart:
    /// these pages are WhatsApp's, and they cover the
    /// WhatsApp service and account, not this app.
    fn help_whatsapp_body(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) {
        ui.label(
            RichText::new(crate::i18n::t("help_page.whatsapp_note"))
                .font(FontId::proportional(tokens::TEXT_BODY2))
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_2);
        // Every external link on this page opens through the
        // shared open-or-copy helper, like the bug report: a
        // machine with no browser opener gets the address on
        // the clipboard and a notice, never a silent dead
        // click from a raw hyperlink.
        let mut open: Option<&'static str> = None;
        settings_card(ui, t, |ui| {
            if link_row(ui, t, &crate::i18n::t("help_page.help_center"), "faq.whatsapp.com") {
                open = Some(HELP_CENTER_URL);
            }
            divider(ui, t);
            if link_row(
                ui,
                t,
                &crate::i18n::t("help_page.privacy_policy"),
                "whatsapp.com/legal/privacy-policy",
            ) {
                open = Some(PRIVACY_POLICY_URL);
            }
        });
        if let Some(url) = open {
            crate::crash_ui::open_or_copy(self, ui, url);
        }
    }
}

/// One external-link row: the title with the address as
/// its link, stacked under the title where the two would
/// meet, the GitHub and Releases rows' rule. The privacy
/// policy address is wider than its title at the minimum
/// window, so there the link takes its own line instead
/// of painting over the title. Returns whether the link
/// was clicked; the caller opens it.
fn link_row(ui: &mut egui::Ui, t: core::theme::Tokens, title: &str, link_text: &str) -> bool {
    let title_w = text_w(ui, title, 15.0);
    let link_w = text_w(ui, link_text, 15.0);
    let mut clicked = false;
    let control = |ui: &mut egui::Ui| {
        if super::link_action(ui, t, link_text) {
            clicked = true;
        }
    };
    if super::single_control_row_stacks(ui.available_width(), title_w, link_w) {
        super::row_stacked(ui, t, title, "", control);
    } else {
        row_with(ui, t, title, "", control);
    }
    clicked
}

impl App {
    /// The GitHub row: the GitHub mark beside the repository
    /// link. The mark and the link together are wider than
    /// the title at narrow widths, so there the control
    /// stacks under the label, the About page's rule for its
    /// wide rows.
    fn github_row(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) -> Option<String> {
        let repo = core::crash::GITHUB_REPO;
        let repo_url = format!("https://github.com/{repo}");
        let link_text = format!("github.com/{repo}");
        let title_w = text_w(ui, "GitHub", 15.0);
        let control_w =
            crate::icons::SIZE_ROW + ui.spacing().item_spacing.x + text_w(ui, &link_text, 15.0);
        let mark = crate::widgets::github_texture(ui.ctx(), t);
        let mut clicked = false;
        let control = |ui: &mut egui::Ui| {
            if let Some(tex) = mark {
                ui.image((tex, egui::Vec2::splat(crate::icons::SIZE_ROW)));
            }
            if super::link_action(ui, t, &link_text) {
                clicked = true;
            }
        };
        if super::single_control_row_stacks(ui.available_width(), title_w, control_w) {
            super::row_stacked(ui, t, "GitHub", "", control);
        } else {
            row_with(ui, t, "GitHub", "", control);
        }
        clicked.then_some(repo_url)
    }

    /// The Releases row: the repository's release page,
    /// where the builds this page's version names live.
    fn releases_row(&mut self, ui: &mut egui::Ui, t: core::theme::Tokens) -> Option<String> {
        let repo = core::crash::GITHUB_REPO;
        let releases_url = format!("https://github.com/{repo}/releases");
        let link_text = format!("github.com/{repo}/releases");
        let title = crate::i18n::t("help_page.releases");
        let title_w = text_w(ui, &title, 15.0);
        let link_w = text_w(ui, &link_text, 15.0);
        let mut clicked = false;
        let control = |ui: &mut egui::Ui| {
            if super::link_action(ui, t, &link_text) {
                clicked = true;
            }
        };
        if super::single_control_row_stacks(ui.available_width(), title_w, link_w) {
            super::row_stacked(ui, t, &title, "", control);
        } else {
            row_with(ui, t, &title, "", control);
        }
        clicked.then_some(releases_url)
    }
}

/// The natural single-line width of `text` at `size`, for
/// the stacking predicates (the About page keeps the same
/// helper for the same rows).
fn text_w(ui: &mut egui::Ui, text: &str, size: f32) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.into(), egui::FontId::proportional(size), egui::Color32::WHITE)
            .size()
            .x
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Args;

    /// A plain demo-shell app for the navigation tests (the
    /// settings module's own jump tests build the same
    /// state): no live session, the state owned by the test.
    fn demo_app(ctx: &egui::Context) -> App {
        crate::theme::install_fonts(ctx);
        let mut app = App::new(Args::from_env(), ctx);
        app.session.live = None;
        app.session.live_mode = false;
        app
    }

    #[test]
    fn open_setting_for_help_rows_opens_the_subpage_that_paints_them() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        // The WhatsApp pair paints inside the WhatsApp help
        // sub-page, so the jump has to open it, or the
        // highlight fires on a surface not on screen.
        app.open_setting("Help", "help.help_center");
        assert_eq!(app.settings.settings_tab.tab, "Help");
        assert_eq!(app.panels.help_subpage, Some("whatsapp"));
        app.open_setting("Help", "help.privacy_policy");
        assert_eq!(app.panels.help_subpage, Some("whatsapp"));
        // Contact us paints inside the project sub-page.
        app.open_setting("Help", "help.contact_us");
        assert_eq!(app.panels.help_subpage, Some("github"));
        // A jump anywhere else clears a stale Help sub-page,
        // so its rows are never hidden behind one.
        app.open_setting("Chats", "chats.theme");
        assert_eq!(app.panels.help_subpage, None);
    }

    #[test]
    fn help_sub_titles_name_the_three_subpages() {
        // Each sub-page's title is the wording of the index
        // row that opens it (the About row, the two group
        // names), in whichever locale is active.
        assert_eq!(help_sub_title("about"), crate::i18n::t("help_page.about_row"));
        assert_eq!(help_sub_title("github"), crate::i18n::t("help_page.group_project"));
        assert_eq!(help_sub_title("whatsapp"), crate::i18n::t("help_page.group_whatsapp"));
    }

    #[test]
    fn stale_help_subpage_clears_to_the_index() {
        let ctx = egui::Context::default();
        let mut app = demo_app(&ctx);
        app.panels.help_subpage = Some("whatsapp");
        assert_eq!(app.valid_help_subpage(), Some("whatsapp"));
        app.panels.help_subpage = Some("removed-page");
        assert_eq!(app.valid_help_subpage(), None);
        assert_eq!(app.panels.help_subpage, None);
    }
}

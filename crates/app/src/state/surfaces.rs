//! QA surface catalog (RIF-271): every surface reachable
//! by `--surface <name>`, mapped to the screen or QA hook
//! that opens it.

use super::*;

impl Args {
    /// Opens the named QA surface (RIF-271): a top-level
    /// screen by name, or one of the dialog/panel surfaces in
    /// [`QA_SURFACES`], each mapped to the existing QA hook
    /// that seeds it. Unknown names are ignored, like every
    /// QA hook. Returns whether the name was known.
    pub(crate) fn apply_surface(&mut self, name: &str) -> bool {
        if let Some(screen) = Screen::parse(name) {
            self.screen = screen;
            self.screen_explicit = true;
            if screen == Screen::Debug {
                self.debug = true;
            }
            return true;
        }
        match name {
            "new-chat" => self.new_chat_open = true,
            "new-contact" => self.new_contact_form = true,
            "new-group" => self.new_group = true,
            "new-group-info" => self.new_group_info = true,
            "create-community" => self.create_community = true,
            "calls-picker" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.calls_picker = true;
            }
            "call-link-create" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.call_link_create = true;
            }
            "calls-join-link" => {
                self.screen = Screen::Calls;
                self.screen_explicit = true;
                self.calls_join_link = true;
            }
            "profile" => self.profile = true,
            "verify" => {
                self.verify = true;
                self.profile = true;
            }
            "catalog" => {
                self.catalog = true;
                self.profile = true;
            }
            "help" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.help_page = true;
            }
            "blocked" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.blocked_page = true;
            }
            "own-business-editor" => {
                self.screen = Screen::Settings;
                self.screen_explicit = true;
                self.own_business_editor = Some(OwnBusinessQa::Hours);
            }
            "status-composer" => {
                self.screen = Screen::Updates;
                self.screen_explicit = true;
                self.status_composer = true;
            }
            "status-viewer" => {
                self.screen = Screen::Updates;
                self.screen_explicit = true;
                self.status_viewer = true;
            }
            "pair-form" => {
                self.screen = Screen::Connect;
                self.screen_explicit = true;
                self.pair_form = true;
            }
            "gallery-item-menu" => {
                self.gallery_item_menu = true;
                self.gallery = Some("media".to_owned());
                self.profile = true;
            }
            "event-calendar" => {
                self.event_calendar = true;
                self.event_builder = true;
            }
            "lock-prompt" => self.lock_prompt = true,
            "error-notice" => self.error_notice = true,
            _ => return false,
        }
        true
    }
}

/// Every surface reachable by `--surface <name>` (RIF-271):
/// all top-level screens plus the dialog/panel surfaces.
/// The dev protocol's `surfaces` action returns this list;
/// keep it in lockstep with `apply_surface`.
pub(crate) const QA_SURFACES: &[&str] = &[
    "chats",
    "calls",
    "channels",
    "groups",
    "communities",
    "starred",
    "archived",
    "locked",
    "labels",
    "updates",
    "bug-center",
    "settings",
    "connect",
    "debug",
    "new-chat",
    "new-contact",
    "new-group",
    "new-group-info",
    "create-community",
    "calls-picker",
    "call-link-create",
    "calls-join-link",
    "profile",
    "verify",
    "catalog",
    "help",
    "blocked",
    "own-business-editor",
    "status-composer",
    "status-viewer",
    "pair-form",
    "gallery-item-menu",
    "event-calendar",
    "lock-prompt",
    "error-notice",
];

#[cfg(test)]
mod surface_tests {
    use super::*;

    fn parse(argv: &[&str]) -> Args {
        Args::parse(argv.iter().map(|s| (*s).to_owned()).collect())
    }

    #[test]
    fn every_catalog_surface_is_reachable_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for name in QA_SURFACES {
            assert!(seen.insert(*name), "duplicate surface {name}");
            let mut args = parse(&["whatNext"]);
            assert!(args.apply_surface(name), "surface {name} is catalogued but not reachable");
        }
        for screen in Screen::ALL {
            assert!(QA_SURFACES.contains(&screen.name()), "screen {} missing", screen.name());
        }
    }

    #[test]
    fn menu_calendar_hooks_imply_their_surfaces() {
        let args = parse(&["whatNext", "--gallery-item-menu", "--event-calendar"]);
        assert!(args.gallery_item_menu && args.profile);
        assert_eq!(args.gallery.as_deref(), Some("media"));
        assert!(args.event_calendar && args.event_builder);
    }

    #[test]
    fn dev_flags_parse() {
        let args = parse(&[
            "whatNext",
            "--dev-protocol",
            "--state-dump",
            "/tmp/dump.json",
            "--diagnostic-bundle",
            "--surface",
            "calls-picker",
        ]);
        assert!(args.dev_protocol && args.debug && args.diagnostic_bundle);
        assert_eq!(args.state_dump.as_deref(), Some("/tmp/dump.json"));
        assert!(args.calls_picker && args.screen == Screen::Calls);
        let plain = parse(&["whatNext"]);
        assert!(!plain.dev_protocol && !plain.diagnostic_bundle && plain.state_dump.is_none());
    }
}

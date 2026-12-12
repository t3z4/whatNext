//! Secondary surface routing for the GPUI rewrite.
//!
//! This module names the secondary surfaces reachable from the
//! rail or from inside another surface and, per surface, where
//! its real page stands ([`Surface::deep_route`]), so a shell
//! door never has to guess. Every surface has a deep home: the
//! deep status, channels, communities, calls, search and media
//! modules the shell routes to with real state, a deep settings
//! page, the media location picker, or the app lock gate. The
//! generic stand-in slicing that once painted these surfaces
//! statelessly is gone; there is no fallback page left to paint
//! a surface its deep module does not own.

use crate::settings_deep::SettingsPage;

/// Where a surface's real page stands, for a shell door
/// deciding what to paint. Every route names the deep entry
/// the door calls; no route means a generic page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeepRoute {
    /// A deep settings page, painted through
    /// `settings_deep::render_page` (or its named doors
    /// `render_custom_theme` and `render_app_lock_setup`)
    /// from the caller's standing `SettingsDeepState`.
    /// Theme routes to Chats, the page its row lives on:
    /// the chooser itself is a dialog over that page,
    /// never a page of its own.
    Settings(SettingsPage),
    /// The media location picker, painted through
    /// `media::render_location` from a caller-owned
    /// `LocationState`.
    LocationPicker,
    /// A deep module of its own (status, channels,
    /// communities, calls, search, the media gallery, the
    /// archived page inside search) that the shell already
    /// routes to with real state.
    ShellDeep,
    /// The unlock screen, painted through
    /// `app_lock::render_gate` from the caller's standing
    /// `GateState`. It takes the whole window, never the
    /// panel.
    AppLock,
}

/// A secondary surface reachable from the rail or from settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Status,
    Channels,
    Communities,
    Calls,
    Settings,
    Theme,
    Lock,
    Location,
    Media,
    Search,
    Archived,
    About,
}

impl Surface {
    pub const ALL: [Self; 12] = [
        Self::Status,
        Self::Channels,
        Self::Communities,
        Self::Calls,
        Self::Settings,
        Self::Theme,
        Self::Lock,
        Self::Location,
        Self::Media,
        Self::Search,
        Self::Archived,
        Self::About,
    ];

    /// The stable machine-readable name (state dump), never
    /// localized and never renamed for display reasons.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Channels => "channels",
            Self::Communities => "communities",
            Self::Calls => "calls",
            Self::Settings => "settings",
            Self::Theme => "theme",
            Self::Lock => "lock",
            Self::Location => "location",
            Self::Media => "media",
            Self::Search => "search",
            Self::Archived => "archived",
            Self::About => "about",
        }
    }

    /// Rail surfaces; the rest are reached from inside another
    /// surface. The native rail carries Calls, Updates,
    /// Channels and Communities as its surface stops, with no
    /// Settings gear: search and archived live inside the
    /// chat list, never as rail stops of their own.
    #[must_use]
    pub const fn is_primary(self) -> bool {
        matches!(self, Self::Calls | Self::Status | Self::Channels | Self::Communities)
    }

    /// Where this surface's real page stands; see
    /// [`DeepRoute`]. The mapping is the contract a shell
    /// door routes by, so it is total over [`Surface::ALL`]
    /// and pinned by test: a new surface cannot land
    /// without naming its deep home.
    ///
    /// Two entries deserve their reasons. `About` routes
    /// to the deep Help page because the native client has
    /// no standalone about page; the version and project
    /// rows stand on Help. `Lock` routes to the app lock
    /// gate on purpose: it is the unlock screen a locked
    /// window shows, while `SettingsPage::AppLockSetup`
    /// arms and changes the code, so routing lock-now to
    /// setup would paint the enable switch where the code
    /// prompt belongs. Setup is reached from inside
    /// settings, the native door, never from the lock
    /// surface.
    #[must_use]
    pub const fn deep_route(self) -> DeepRoute {
        match self {
            Self::Status
            | Self::Channels
            | Self::Communities
            | Self::Calls
            | Self::Media
            | Self::Search
            | Self::Archived => DeepRoute::ShellDeep,
            Self::Settings => DeepRoute::Settings(SettingsPage::Root),
            Self::Theme => DeepRoute::Settings(SettingsPage::Chats),
            Self::About => DeepRoute::Settings(SettingsPage::Help),
            Self::Location => DeepRoute::LocationPicker,
            Self::Lock => DeepRoute::AppLock,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_stops_are_the_native_surface_destinations() {
        let primary: Vec<Surface> =
            Surface::ALL.into_iter().filter(|surface| surface.is_primary()).collect();
        assert_eq!(
            primary,
            [Surface::Status, Surface::Channels, Surface::Communities, Surface::Calls]
        );
        // Settings has no rail gear, search and archived are
        // chat-list doors, and the drilled surfaces stay off
        // the rail too.
        for surface in [
            Surface::Settings,
            Surface::Search,
            Surface::Archived,
            Surface::Theme,
            Surface::Lock,
            Surface::Location,
            Surface::Media,
            Surface::About,
        ] {
            assert!(!surface.is_primary(), "{surface:?}");
        }
    }

    #[test]
    fn every_surface_names_its_deep_home() {
        // The routing contract, pinned whole: a surface that
        // gains or loses a deep page changes this table in
        // the same commit, never silently.
        let expected = [
            (Surface::Status, DeepRoute::ShellDeep),
            (Surface::Channels, DeepRoute::ShellDeep),
            (Surface::Communities, DeepRoute::ShellDeep),
            (Surface::Calls, DeepRoute::ShellDeep),
            (Surface::Settings, DeepRoute::Settings(SettingsPage::Root)),
            (Surface::Theme, DeepRoute::Settings(SettingsPage::Chats)),
            (Surface::Lock, DeepRoute::AppLock),
            (Surface::Location, DeepRoute::LocationPicker),
            (Surface::Media, DeepRoute::ShellDeep),
            (Surface::Search, DeepRoute::ShellDeep),
            (Surface::Archived, DeepRoute::ShellDeep),
            (Surface::About, DeepRoute::Settings(SettingsPage::Help)),
        ];
        assert_eq!(expected.len(), Surface::ALL.len());
        for (surface, route) in expected {
            assert_eq!(surface.deep_route(), route, "{surface:?}");
        }
        // App lock setup is a different page from the
        // unlock screen: no surface routes to it.
        for surface in Surface::ALL {
            assert_ne!(
                surface.deep_route(),
                DeepRoute::Settings(SettingsPage::AppLockSetup),
                "{surface:?} must not stand setup in for another page"
            );
        }
    }
}

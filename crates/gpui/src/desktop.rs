//! Desktop integration backends for the GPUI shell: the
//! system tray and autostart registration, the operating
//! system half of the decisions `platform.rs` makes.
//!
//! The tray backends are the egui shell's, per platform:
//! Linux is ksni, a pure-Rust StatusNotifierItem over
//! D-Bus (no native appindicator library); Windows and
//! macOS share tray-icon with its re-exported muda menu,
//! over Shell_NotifyIcon and NSStatusItem respectively,
//! the egui backends whole. Genuinely hosted on Linux is
//! two facts, not one: the StatusNotifier watcher
//! accepted the item's registration AND a
//! StatusNotifierHost is registered with that watcher to
//! display it. A watcher with no host displays nothing,
//! so `hosted()` reads the conjunction. On Windows and
//! macOS the one liveness fact is the icon's creation:
//! Explorer displays what Shell_NotifyIcon accepted and
//! tray-icon re-registers the icon itself when Explorer
//! restarts, and the menu bar does not withdraw a status
//! item the app still owns. Every other platform
//! compiles an honest stub: no icon is rendered and
//! `hosted()` is always false.
//!
//! The tray-icon event handlers only forward picks into
//! the action channel, with no repaint wake: the egui
//! shell wakes its frame step because a hidden window
//! may not run it, but this window is never hidden (see
//! [`WINDOW_HIDE_SUPPORTED`]) and the shell's 200 ms poll
//! timer drains the channel in Live mode regardless of
//! input, so a pick lands within one poll tick.
//!
//! Close-to-tray residence is off, honestly: gpui-ce
//! 0.2.2 exposes no window hide, show or visibility API
//! (see [`WINDOW_HIDE_SUPPORTED`]), so closing the window
//! quits even while the tray icon stands. The tray menu's
//! Open and Quit and a click on the icon itself still
//! work, and the settings caption says closing quits
//! instead of promising a hide this build cannot perform.
//! Minimizing is not a substitute and is never used as
//! one.
//!
//! Menu picks queue as [`TrayAction`] values for the shell
//! to drain; the ksni service thread never touches the
//! GPUI window itself, because GPUI entities live on the
//! foreground thread.
//!
//! Autostart registration mirrors the egui shell: a Linux
//! XDG autostart entry and a macOS LaunchAgent plist are
//! plain file writes, and Windows writes the per-user Run
//! key, all compare-first so a steady state costs one
//! comparison and a moved binary repairs its entry. Every
//! other platform returns an honest unsupported error from
//! [`sync_autostart`], and the settings switch reverts
//! instead of claiming a registration that never landed.
//!
//! Deep links and desktop install ride the same split.
//! The scheme is the egui shell's `whatNext://` with its
//! two payloads (`chat/<jid>`, `join/<code>`); parsing and
//! holding live in `platform.rs`. Delivery per OS, read in
//! the pinned gpui-ce 0.2.2 sources: the Linux and Windows
//! platforms store the `Application::on_open_urls` callback
//! and never invoke it, and their `register_url_scheme`
//! answers unimplemented, so there the OS launches a second
//! process with the URL as one argv element and the
//! single-instance lock plus link inbox below forward it
//! to the running app, the egui mechanism whole. The macOS
//! platform does invoke `on_open_urls` from its
//! `application:openURLs:` delegate and its
//! `register_url_scheme` sets the default handler for a
//! bundled app, so macOS links queue through
//! [`queue_open_urls`] and registration is that one call
//! from `main`; the egui `macos-url` Apple Event handler
//! is not reused, because gpui-ce's delegate already owns
//! that delivery and a second handler would supersede it.
//! Linux registration is the installed desktop entry's
//! `MimeType=x-scheme-handler/whatNext` line, written with
//! the themed icons by [`ensure_desktop_integration`], the
//! egui self-install. Windows registration is the per-user
//! protocol keys under `Software\Classes`, the egui write.
//!
//! The lock and the inbox live in this binary's account
//! slot (`accounts/gpui/` under the data dir), not at the
//! egui app's data-dir root: the two binaries own separate
//! session stores and may run side by side, so each holds
//! its own lock and drains its own inbox. Whichever binary
//! launched last owns the shared desktop entry, the same
//! keyed-to-the-running-executable rule autostart already
//! follows.

#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "linux")]
use std::sync::{Arc, Mutex};

use crate::platform::{TrayAction, TrayState};

/// Whether this build can hide the main window to the
/// tray. It cannot, read in the pinned registry sources:
/// gpui-ce 0.2.2 `Window` offers `activate_window` and
/// `minimize_window` and no hide, show or visibility
/// method, its `PlatformWindow` trait likewise offers
/// `activate` and `minimize` only, and the one hide that
/// exists, `App::hide`, is a logged no-op in the Linux
/// platform (gpui_ce_linux 0.1.0, "hide is not implemented
/// on Linux, ignoring the call"). The `is_visible` and
/// `set_visible` names in gpui-ce belong to the macOS
/// system window tab controller, not to a window. Until
/// gpui-ce grows a real window hide, close-to-tray
/// residence stays off and closing the window quits; the
/// platform tray state machine stands ready for the day
/// the API lands. PARITY.md records the blocker.
pub const WINDOW_HIDE_SUPPORTED: bool = false;

/// Whether the tray icon is genuinely displayed: the
/// watcher accepted the registration AND a host displays
/// the item. Either half alone displays nothing reachable.
#[must_use]
pub const fn genuinely_hosted(watcher_live: bool, host_registered: bool) -> bool {
    watcher_live && host_registered
}

/// The running tray backend. On Linux this owns the ksni
/// service handle and the host monitor, on Windows and
/// macOS the tray-icon icon and its menu items; elsewhere
/// it is a stub that renders nothing and never reports
/// hosting.
pub struct TrayRuntime {
    #[cfg(target_os = "linux")]
    handle: ksni::Handle<LinuxTrayState>,
    #[cfg(target_os = "linux")]
    live: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    host: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    monitor_stop: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    labels: Arc<Mutex<(String, String)>>,
    /// The tray icon: the notification-area icon on
    /// Windows, the status item on macOS. Dropping it
    /// removes it from the tray; it is held for exactly
    /// the runtime's lifetime and touched only from the
    /// shell's foreground thread, where the platform
    /// event loop the crate requires already runs (the
    /// main thread on macOS). `None` when creation failed
    /// (no shell to host it): closes then behave
    /// normally, the analogue of the Linux tray never
    /// becoming genuinely hosted.
    #[cfg(any(windows, target_os = "macos"))]
    icon: Option<tray_icon::TrayIcon>,
    /// The menu items, kept so a live language switch can
    /// relabel them, and the labels last pushed, so an
    /// unchanged language issues no OS call.
    #[cfg(any(windows, target_os = "macos"))]
    open_item: tray_icon::menu::MenuItem,
    #[cfg(any(windows, target_os = "macos"))]
    quit_item: tray_icon::menu::MenuItem,
    #[cfg(any(windows, target_os = "macos"))]
    last_labels: (String, String),
    /// The tooltip last pushed, so an unchanged count
    /// does not re-issue the update.
    #[cfg(any(windows, target_os = "macos"))]
    last_tooltip: Option<String>,
    /// The status item title last pushed (the unread
    /// count beside the icon, macOS only, where a status
    /// item has no badge), so an unchanged count does not
    /// re-issue the update.
    #[cfg(target_os = "macos")]
    last_title: Option<Option<String>>,
    actions: std::sync::mpsc::Receiver<TrayAction>,
    last_unread: u32,
}

impl TrayRuntime {
    /// Starts the tray backend with the menu labels in the
    /// active interface language and the standing unread
    /// count. Creation does not fail on Linux: a missing
    /// session bus reads as no host, the safe direction.
    #[must_use]
    pub fn start(open_label: String, quit_label: String, unread: u32) -> Self {
        let (sender, actions) = std::sync::mpsc::channel();
        #[cfg(target_os = "linux")]
        {
            let live = Arc::new(AtomicBool::new(false));
            let host = Arc::new(AtomicBool::new(false));
            let monitor_stop = Arc::new(AtomicBool::new(false));
            spawn_host_monitor(host.clone(), monitor_stop.clone());
            let labels = Arc::new(Mutex::new((open_label, quit_label)));
            let state = LinuxTrayState {
                unread,
                live: live.clone(),
                labels: labels.clone(),
                actions: sender,
            };
            let service = ksni::TrayService::new(state);
            let handle = service.handle();
            service.spawn();
            Self { handle, live, host, monitor_stop, labels, actions, last_unread: unread }
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};

            *TRAY_ACTION_SINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
                Some(sender);
            install_tray_event_handlers();
            let open_item = MenuItem::with_id(TRAY_MENU_ID_OPEN, &open_label, true, None);
            let quit_item = MenuItem::with_id(TRAY_MENU_ID_QUIT, &quit_label, true, None);
            let menu = Menu::new();
            // Menu construction failure reads as no tray:
            // the same safe direction as every other
            // liveness failure in the tray design.
            let menu_built = menu.append(&open_item).is_ok()
                && menu.append(&PredefinedMenuItem::separator()).is_ok()
                && menu.append(&quit_item).is_ok();
            let tooltip = tray_title(unread);
            #[cfg(target_os = "macos")]
            let title = macos_title_for(unread);
            let icon = menu_built.then(|| {
                let mut builder = tray_icon::TrayIconBuilder::new()
                    .with_menu(Box::new(menu))
                    .with_tooltip(&tooltip)
                    .with_icon(tray_icon_image()?);
                // Left click shows the menu on Windows by
                // default in tray-icon; the Linux behavior
                // is click opens, menu on right click.
                // Match Linux: a left click is Open (the
                // handler below), the menu stays on the
                // context click. The egui macOS backend
                // sets no such flag, so macOS keeps the
                // crate default there.
                #[cfg(windows)]
                {
                    builder = builder.with_menu_on_left_click(false);
                }
                // The unread count rides in the status
                // item's title on macOS, the egui form: a
                // status item has no badge, so the count
                // is text beside the icon and the tooltip
                // carries the full tray_title form.
                #[cfg(target_os = "macos")]
                if let Some(title) = &title {
                    builder = builder.with_title(title);
                }
                builder.build().ok()
            });
            Self {
                icon: icon.flatten(),
                open_item,
                quit_item,
                last_labels: (open_label, quit_label),
                last_tooltip: Some(tooltip),
                #[cfg(target_os = "macos")]
                last_title: Some(title),
                actions,
                last_unread: unread,
            }
        }
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        {
            let _ = (open_label, quit_label, sender);
            Self { actions, last_unread: unread }
        }
    }

    /// The tray icon is really displayed. Always false
    /// where no backend renders an icon.
    #[must_use]
    pub fn hosted(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            genuinely_hosted(self.live.load(Ordering::Relaxed), self.host.load(Ordering::Relaxed))
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.icon.is_some()
        }
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        {
            false
        }
    }

    /// Pushes the unread count to the tray when it
    /// changed, through the same title formatter the
    /// platform state carries (`whatNext (7)`, capped like
    /// the rail badge): the ksni title on Linux, the
    /// tooltip on Windows and macOS, plus the count alone
    /// as the status item title on macOS.
    pub fn set_unread(&mut self, unread: u32) {
        if unread == self.last_unread {
            return;
        }
        self.last_unread = unread;
        #[cfg(target_os = "linux")]
        self.handle.update(|tray| tray.unread = unread);
        #[cfg(any(windows, target_os = "macos"))]
        {
            let tooltip = tray_title(unread);
            if self.last_tooltip.as_deref() != Some(tooltip.as_str()) {
                if let Some(icon) = &self.icon {
                    // A failed tooltip update is cosmetic
                    // and must never take the shell down
                    // with it.
                    let _ = icon.set_tooltip(Some(&tooltip));
                }
                self.last_tooltip = Some(tooltip);
            }
            #[cfg(target_os = "macos")]
            {
                let title = macos_title_for(unread);
                if self.last_title.as_ref() != Some(&title) {
                    if let Some(icon) = &self.icon {
                        // A failed title update is cosmetic
                        // the same way.
                        icon.set_title(title.as_deref());
                    }
                    self.last_title = Some(title);
                }
            }
        }
    }

    /// Pushes the menu labels in the active language. The
    /// Linux menu is rebuilt by the host's own query, so it
    /// reads the standing labels there and a language switch
    /// reaches the tray on the next menu open; the
    /// tray-icon menu items are relabeled in place.
    pub fn set_labels(&mut self, open_label: String, quit_label: String) {
        #[cfg(target_os = "linux")]
        {
            let mut labels = self.labels.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if labels.0 != open_label || labels.1 != quit_label {
                *labels = (open_label, quit_label);
            }
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            if self.last_labels.0 != open_label {
                self.open_item.set_text(&open_label);
                self.last_labels.0 = open_label;
            }
            if self.last_labels.1 != quit_label {
                self.quit_item.set_text(&quit_label);
                self.last_labels.1 = quit_label;
            }
        }
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        let _ = (open_label, quit_label);
    }

    /// Drains the menu picks since the last call.
    pub fn poll_actions(&mut self) -> Vec<TrayAction> {
        self.actions.try_iter().collect()
    }

    /// Removes the icon and stops the host monitor. Called
    /// when the tray setting turns off.
    pub fn shutdown(&mut self) {
        #[cfg(target_os = "linux")]
        {
            self.monitor_stop.store(true, Ordering::Relaxed);
            self.handle.shutdown();
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            // Dropping the TrayIcon removes it from the
            // notification area or the menu bar. The sink
            // is cleared so late events forward nowhere.
            self.icon = None;
            *TRAY_ACTION_SINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        }
    }
}

/// The ksni tray item's state, owned by the service
/// thread. Picks queue for the shell; this thread never
/// touches the GPUI window.
#[cfg(target_os = "linux")]
struct LinuxTrayState {
    unread: u32,
    live: Arc<AtomicBool>,
    labels: Arc<Mutex<(String, String)>>,
    actions: std::sync::mpsc::Sender<TrayAction>,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTrayState {
    fn id(&self) -> String {
        "whatNext".to_owned()
    }

    fn title(&self) -> String {
        let state = TrayState { unread: self.unread, ..TrayState::default() };
        state.title()
    }

    fn icon_name(&self) -> String {
        // The themed icon the desktop integration installs,
        // resolved by the tray host, the egui name.
        "whatNext".to_owned()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        // A click on the icon itself is Open.
        let _ = self.actions.send(TrayAction::Open);
    }

    /// The item's registration with the watcher landed:
    /// half of genuine hosting.
    fn watcher_online(&self) {
        self.live.store(true, Ordering::Relaxed);
    }

    /// The watcher went away: the item is displayed
    /// nowhere, so closes must be real closes again. The
    /// service stays up (the true return) so it can
    /// register again when a watcher returns.
    fn watcher_offine(&self) -> bool {
        self.live.store(false, Ordering::Relaxed);
        true
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{MenuItem, StandardItem};
        // Read at menu-build time, so the host's next query
        // after a language switch serves the new labels.
        let (open_label, quit_label) =
            self.labels.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        vec![
            StandardItem {
                label: open_label,
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.actions.send(TrayAction::Open);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: quit_label,
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.actions.send(TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// The tray text for a given unread count, through the
/// platform state's one formatter, so the tray-icon
/// tooltip and the Linux title cannot drift apart.
#[cfg(any(windows, target_os = "macos"))]
fn tray_title(unread: u32) -> String {
    TrayState { unread, ..TrayState::default() }.title()
}

/// The macOS status item title for a given unread count:
/// the count alone beside the icon through the shared
/// badge formatter, or no title at zero, the egui form.
/// The tooltip carries the full tray_title form; the
/// title is the glanceable badge macOS status items have
/// instead of a count bubble.
#[cfg(target_os = "macos")]
fn macos_title_for(unread: u32) -> Option<String> {
    if unread > 0 {
        Some(crate::platform::format_count(u64::from(unread)))
    } else {
        None
    }
}

/// Menu item ids, matched against muda MenuEvent ids. The
/// strings are internal routing keys, never displayed; the
/// egui tray-icon backends' ids whole.
#[cfg(any(windows, target_os = "macos"))]
const TRAY_MENU_ID_OPEN: &str = "whatNext.tray.open";
#[cfg(any(windows, target_os = "macos"))]
const TRAY_MENU_ID_QUIT: &str = "whatNext.tray.quit";

/// The action sender the global handlers write to.
/// tray-icon's set_event_handler installs a process-global
/// callback, so the current backend registers its sender
/// here on creation and the handlers (installed once)
/// forward to whichever backend is live. One backend
/// exists at a time: the shell owns it.
#[cfg(any(windows, target_os = "macos"))]
static TRAY_ACTION_SINK: std::sync::Mutex<Option<std::sync::mpsc::Sender<TrayAction>>> =
    std::sync::Mutex::new(None);

/// Installs the process-global tray-icon and muda event
/// handlers exactly once. Each handler only forwards the
/// action to the live backend's channel: the shell's poll
/// timer drains it within one tick and the window is never
/// hidden, so no repaint wake is needed (the module docs
/// carry the reasoning).
#[cfg(any(windows, target_os = "macos"))]
fn install_tray_event_handlers() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        tray_icon::TrayIconEvent::set_event_handler(Some(|event| {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            let is_open_click = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. }
            );
            if is_open_click {
                forward_tray_action(TrayAction::Open);
            }
        }));
        tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(
            |event: tray_icon::menu::MenuEvent| {
                let action = if event.id() == TRAY_MENU_ID_OPEN {
                    Some(TrayAction::Open)
                } else if event.id() == TRAY_MENU_ID_QUIT {
                    Some(TrayAction::Quit)
                } else {
                    None
                };
                if let Some(action) = action {
                    forward_tray_action(action);
                }
            },
        )));
    });
}

/// Sends an action to the live tray-icon backend, if one is
/// registered. Events that arrive with no backend (the
/// setting was just turned off) are dropped: there is no
/// tray to act from then.
#[cfg(any(windows, target_os = "macos"))]
fn forward_tray_action(action: TrayAction) {
    if let Some(sink) =
        TRAY_ACTION_SINK.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref()
    {
        let _ = sink.send(action);
    }
}

/// The tray icon image: the same bundled plate mark the
/// desktop install writes, decoded through the image crate
/// this crate already depends on, in the RGBA form
/// tray-icon consumes.
#[cfg(any(windows, target_os = "macos"))]
fn tray_icon_image() -> Option<tray_icon::Icon> {
    const BYTES: &[u8] = include_bytes!("../../../packaging/icons/whatNext-plate-256.png");
    let image = image::load_from_memory(BYTES).ok()?.into_rgba8();
    let (width, height) = image.dimensions();
    tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
}

/// How often the host monitor re-reads the watcher's host
/// property. Readers take the shared flag, never the bus,
/// so a wedged bus cannot stall a frame; the worst case
/// is a sub-second stale answer.
#[cfg(target_os = "linux")]
const HOST_POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// How long one host-property read may take before it
/// counts as no host. The bus library has no call timeout,
/// so reads run on a helper thread and this deadline is
/// what the monitor waits on, the egui bound.
#[cfg(target_os = "linux")]
const HOST_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// Whether a session bus is plausibly there to talk to:
/// an explicit address, or the well-known socket under
/// the runtime directory every desktop session sets.
#[cfg(target_os = "linux")]
fn session_bus_reachable() -> bool {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|value| !value.is_empty()) {
        return true;
    }
    let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return false;
    };
    std::path::Path::new(&runtime_dir).join("bus").exists()
}

/// Polls the StatusNotifier watcher's
/// `IsStatusNotifierHostRegistered` property into the
/// shared flag until told to stop. Any failure (no session
/// bus, no watcher, no answer, a read past its deadline)
/// reads as no host, the safe direction.
#[cfg(target_os = "linux")]
fn spawn_host_monitor(host: Arc<AtomicBool>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        if !session_bus_reachable() {
            return;
        }
        // The reader thread owns the connection and does
        // the blocking reads; the monitor only waits on it
        // with a deadline, so a wedged watcher can stall
        // the reader but never the answer. Reads are
        // numbered, and a late answer to an older read is
        // dropped rather than mistaken for the current one.
        let (ask_tx, ask_rx) = std::sync::mpsc::channel::<u64>();
        let (tell_tx, tell_rx) = std::sync::mpsc::channel::<(u64, bool)>();
        std::thread::spawn(move || {
            let connection = std::panic::catch_unwind(zbus::blocking::Connection::session)
                .ok()
                .and_then(|result| result.ok());
            while let Ok(seq) = ask_rx.recv() {
                let registered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    connection.as_ref().and_then(host_registered)
                }))
                .ok()
                .flatten()
                .unwrap_or(false);
                if tell_tx.send((seq, registered)).is_err() {
                    return;
                }
            }
        });
        let mut seq = 0_u64;
        while !stop.load(Ordering::Relaxed) {
            seq += 1;
            if ask_tx.send(seq).is_err() {
                return;
            }
            let deadline = std::time::Instant::now() + HOST_READ_TIMEOUT;
            let mut registered = false;
            while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) {
                match tell_rx.recv_timeout(remaining) {
                    Ok((answered, value)) if answered == seq => {
                        registered = value;
                        break;
                    }
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            host.store(registered, Ordering::Relaxed);
            let mut waited = std::time::Duration::ZERO;
            while waited < HOST_POLL && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(50));
                waited += std::time::Duration::from_millis(50);
            }
        }
    });
}

/// One read of the watcher's host property through the
/// standard properties interface, uncached so every poll
/// asks the watcher as it is now.
#[cfg(target_os = "linux")]
fn host_registered(connection: &zbus::blocking::Connection) -> Option<bool> {
    let proxy: zbus::blocking::Proxy = zbus::blocking::ProxyBuilder::new(connection)
        .destination("org.kde.StatusNotifierWatcher")
        .ok()?
        .path("/StatusNotifierWatcher")
        .ok()?
        .interface("org.kde.StatusNotifierWatcher")
        .ok()?
        .cache_properties(zbus::CacheProperties::No)
        .build()
        .ok()?;
    proxy.get_property("IsStatusNotifierHostRegistered").ok()
}

// ---------------------------------------------------------------------------
// Autostart
// ---------------------------------------------------------------------------

/// Writes one file only when its content differs, so a
/// steady state costs one comparison per launch. The
/// write is atomic through a sibling temp file, so a
/// crash mid-write never leaves a torn entry the desktop
/// would try to launch. Only the Linux and macOS file
/// entries and the Linux desktop install use it; the
/// Windows Run value never touches a file, and the unit
/// test exercises it on every platform.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn write_if_changed(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|current| current == bytes) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// Removes a file, treating an already-absent file as
/// success: absence is the desired end state of disabling.
/// Same gate as `write_if_changed`.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn remove_if_present(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Makes one file-backed autostart entry match `enabled`:
/// the entry text for the running executable when on,
/// absence when off. Same gate as `write_if_changed`.
#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn sync_file_entry(
    path: &std::path::Path,
    enabled: bool,
    entry: impl FnOnce(&std::path::Path) -> String,
) -> std::io::Result<()> {
    if enabled {
        let exec_path = std::env::current_exe()?;
        write_if_changed(path, entry(&exec_path).as_bytes())
    } else {
        remove_if_present(path)
    }
}

#[cfg(target_os = "linux")]
fn linux_autostart_path() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|dirs| {
        dirs.config_dir().join("autostart").join(crate::platform::AUTOSTART_DESKTOP_FILE)
    })
}

#[cfg(target_os = "macos")]
fn macos_launch_agent_path() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|dirs| {
        dirs.home_dir()
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{}.plist", crate::platform::BUNDLE_ID))
    })
}

/// Makes the OS autostart state match `enabled` for the
/// running executable. Compare-first and idempotent.
/// Linux writes the XDG autostart entry, macOS the
/// LaunchAgent plist, Windows the per-user Run key, all
/// the egui shell's mechanisms. Every other platform
/// returns an unsupported error: the registration is not
/// ported there yet, and the caller reverts the switch
/// rather than claiming autostart the OS never recorded.
pub fn sync_autostart(enabled: bool) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        let Some(path) = linux_autostart_path() else {
            return Ok(());
        };
        sync_file_entry(&path, enabled, crate::platform::linux_autostart_entry)
    }
    #[cfg(target_os = "macos")]
    {
        let Some(path) = macos_launch_agent_path() else {
            return Ok(());
        };
        sync_file_entry(&path, enabled, crate::platform::macos_launch_agent_plist)
    }
    #[cfg(windows)]
    {
        windows_sync_autostart(enabled)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = enabled;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "start at login is not available on this platform yet",
        ))
    }
}

/// The Windows Run-key write, the egui shell's whole:
/// enable sets the value to the quoted running executable
/// (compare-first, so a steady state writes nothing and a
/// moved binary repairs its value), disable deletes it,
/// and an already-absent value is success because absence
/// is the desired end state of disabling.
#[cfg(windows)]
fn windows_sync_autostart(enabled: bool) -> std::io::Result<()> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hkcu.create_subkey_with_flags(
        r"Software\Microsoft\Windows\CurrentVersion\Run",
        KEY_READ | KEY_WRITE,
    )?;
    if enabled {
        let want = crate::platform::windows_run_value(&std::env::current_exe()?);
        set_value_if_changed(&run, crate::platform::AUTOSTART_RUN_VALUE_NAME, &want)
    } else {
        match run.delete_value(crate::platform::AUTOSTART_RUN_VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

// ---------------------------------------------------------------------------
// Deep links: single instance, link inbox, protocol registration
// ---------------------------------------------------------------------------

/// Raw URLs the platform delivered through
/// `Application::on_open_urls` and the shell has not
/// drained yet. Only the macOS platform invokes that
/// callback in the pinned gpui-ce; on Linux and Windows
/// links arrive as argv and through the inbox below, and
/// this queue simply stays empty.
static OPEN_URLS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Queues platform-delivered URLs for the shell's link
/// poll. Every string still passes the platform parser
/// before it can act, exactly like an argv token.
pub fn queue_open_urls(urls: Vec<String>) {
    if let Ok(mut queue) = OPEN_URLS.lock() {
        queue.extend(urls);
    }
}

/// Drains every queued platform URL, oldest first.
pub fn take_open_urls() -> Vec<String> {
    OPEN_URLS.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
}

/// This binary's account slot under the data dir: its
/// session store, settings, archive, instance lock and
/// link inbox all live here, apart from the egui app's
/// `default` slot.
#[must_use]
pub fn gpui_slot_dir() -> std::path::PathBuf {
    backend::data_dir().join("accounts").join("gpui")
}

/// The single-instance lock: the open file in the slot
/// directory whose exclusive lock the running instance
/// holds for its whole life. The operating system
/// releases the lock when the process ends, however it
/// ends, so a crashed instance never blocks the next
/// launch.
pub struct InstanceLock {
    _file: std::fs::File,
}

/// The outcome of taking the instance lock: held by this
/// process, held by another live instance, or not
/// decidable because the lock file itself is broken. The
/// third case must never be reported as the second: a
/// slot directory that cannot be opened is a real error,
/// not a second instance.
pub enum LockOutcome {
    Acquired(InstanceLock),
    Held,
    Failed(std::io::Error),
}

/// Takes the instance lock inside `dir`.
pub fn acquire_instance_lock_in(dir: &std::path::Path) -> LockOutcome {
    let _ = std::fs::create_dir_all(dir);
    let file = match std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))
    {
        Ok(file) => file,
        Err(error) => return LockOutcome::Failed(error),
    };
    match file.try_lock() {
        Ok(()) => LockOutcome::Acquired(InstanceLock { _file: file }),
        Err(std::fs::TryLockError::WouldBlock) => LockOutcome::Held,
        Err(std::fs::TryLockError::Error(error)) => LockOutcome::Failed(error),
    }
}

/// The link inbox inside the slot directory: one file per
/// forwarded link, written by a second process that found
/// the instance lock held, drained by the running app.
fn inbox_dir(slot_dir: &std::path::Path) -> std::path::PathBuf {
    slot_dir.join("link-inbox")
}

/// Validates `raw` and, only if valid, writes it as one
/// inbox file for the running app (temp file plus rename,
/// so the reader never sees a partial URL). Returns
/// whether a file was written. An invalid link writes
/// nothing: a malformed link must not become a way to
/// make the running app show notices on demand.
pub fn forward_link(slot_dir: &std::path::Path, raw: &str) -> bool {
    if crate::platform::parse_link(raw).is_none() {
        return false;
    }
    let dir = inbox_dir(slot_dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let base = format!("link-{}-{stamp}", std::process::id());
    let tmp = dir.join(format!("{base}.tmp"));
    if std::fs::write(&tmp, raw).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, dir.join(format!("{base}.link"))).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// The per-poll inbox budget: at most eight files and
/// 16 KiB of reads per drain, so one poll never collects,
/// sorts, reads, and processes an unbounded backlog.
/// Files past the budget wait for the next poll, oldest
/// first; a file larger than any link can be is dropped
/// unread, since the parser rejects it. The listing cap
/// bounds the scan the same way: four times the file
/// budget, so oversize files ahead of a valid link cannot
/// starve it for many polls.
const MAX_INBOX_FILES_PER_POLL: usize = 8;
const MAX_INBOX_BYTES_PER_POLL: usize = 16 * 1024;
const MAX_INBOX_LIST_PER_POLL: usize = 32;

/// Reads and deletes inbox files, oldest name first,
/// within the poll budget. Deleting after a successful
/// read gives at-most-once delivery per file; a crash
/// between read and apply loses that one link, which is
/// acceptable because every payload is a navigation or a
/// confirmation prompt, never an irreversible action.
/// Every attempted file spends one file slot before it is
/// read: an oversize file is deleted on its slot and a
/// file that is not valid UTF-8 is dropped like one, so
/// neither can slip past the budget by failing to become
/// a link. A file the byte budget defers spends no slot;
/// it only waits, because no work was done on it. A read
/// that fails for an I/O error leaves the file in place:
/// a transient failure must not lose a link. The shell
/// re-validates every returned string; same-user input is
/// not trusted input.
pub fn drain_link_inbox(slot_dir: &std::path::Path) -> Vec<String> {
    let Ok(read) = std::fs::read_dir(inbox_dir(slot_dir)) else {
        return Vec::new();
    };
    let mut paths: Vec<std::path::PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "link"))
        .take(MAX_INBOX_LIST_PER_POLL)
        .collect();
    paths.sort();
    let mut files_left = MAX_INBOX_FILES_PER_POLL;
    let mut bytes_left = MAX_INBOX_BYTES_PER_POLL;
    let mut links = Vec::new();
    for path in paths {
        if files_left == 0 {
            break;
        }
        let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0) as usize;
        if size > crate::platform::MAX_LINK_LEN {
            files_left -= 1;
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if bytes_left < size {
            break;
        }
        files_left -= 1;
        if let Ok(bytes) = std::fs::read(&path) {
            match String::from_utf8(bytes) {
                Ok(text) => {
                    bytes_left -= text.len();
                    links.push(text);
                    let _ = std::fs::remove_file(&path);
                }
                Err(_) => {
                    let _ = std::fs::remove_file(&path);
                }
            }
        }
    }
    links
}

/// Drops every inbox file unread: logout's counterpart
/// to clearing the held link. A file left behind would
/// be drained by the next session's poll and could select
/// a matching chat or prefill an invite for the next
/// account. Uncapped on purpose: logout is not a poll,
/// and a leftover past the listing cap would survive it.
pub fn discard_link_inbox(slot_dir: &std::path::Path) {
    let Ok(read) = std::fs::read_dir(inbox_dir(slot_dir)) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "link") {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Refreshes the Windows protocol registration for the
/// running executable (the scheme in
/// [`crate::platform::DEEP_LINK_SCHEMES`]). The portable
/// executable's only registration path; the installer's
/// `[Registry]` section writes the identical keys.
/// Compare-first, like the autostart reconcile. A no-op
/// off Windows: Linux registers through the desktop
/// entry and macOS through the bundle declaration plus
/// gpui-ce's `register_url_scheme`.
pub fn sync_protocol_handler() {
    #[cfg(windows)]
    {
        let _ = windows_sync_protocol_handler();
    }
}

#[cfg(windows)]
fn windows_sync_protocol_handler() -> std::io::Result<()> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    let exec_path = std::env::current_exe()?;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    for scheme in crate::platform::DEEP_LINK_SCHEMES {
        let root_path = format!(r"Software\Classes\{scheme}");
        let (root, _) = hkcu.create_subkey_with_flags(&root_path, KEY_READ | KEY_WRITE)?;
        set_value_if_changed(&root, "", "URL:whatNext Protocol")?;
        set_value_if_changed(&root, "URL Protocol", "")?;
        let (icon, _) = hkcu
            .create_subkey_with_flags(format!(r"{root_path}\DefaultIcon"), KEY_READ | KEY_WRITE)?;
        set_value_if_changed(&icon, "", &format!("\"{}\",0", exec_path.display()))?;
        let (command, _) = hkcu.create_subkey_with_flags(
            format!(r"{root_path}\shell\open\command"),
            KEY_READ | KEY_WRITE,
        )?;
        set_value_if_changed(&command, "", &crate::platform::windows_open_command(&exec_path))?;
    }
    Ok(())
}

#[cfg(windows)]
fn set_value_if_changed(key: &winreg::RegKey, name: &str, want: &str) -> std::io::Result<()> {
    let current: std::io::Result<String> = key.get_value(name);
    if current.is_ok_and(|cur| cur == want) {
        return Ok(());
    }
    key.set_value(name, &want)
}

// ---------------------------------------------------------------------------
// Desktop install (Linux)
// ---------------------------------------------------------------------------

/// The icon set this installer writes. The staleness
/// check is content comparison, so a new set replaces
/// the old one on the next launch by itself; this marker
/// names the set in the installed tree, so a stale
/// install is identifiable from the files alone. Set 2
/// is the plate set below, the egui installer's marker.
#[cfg(target_os = "linux")]
const ICON_SET_VERSION: &str = "2";

/// The themed icon payloads: the plate rasters (the
/// white mark on its dark plate), embedded from the
/// shipped packaging set. A freedesktop icon theme
/// cannot follow the panel's darkness, so the OS-facing
/// set is the plated variant, which stays legible on
/// light and dark panels alike.
#[cfg(target_os = "linux")]
fn icon_payloads() -> [(u32, &'static [u8]); 8] {
    [
        (16, include_bytes!("../../../packaging/icons/whatNext-plate-16.png")),
        (24, include_bytes!("../../../packaging/icons/whatNext-plate-24.png")),
        (32, include_bytes!("../../../packaging/icons/whatNext-plate-32.png")),
        (48, include_bytes!("../../../packaging/icons/whatNext-plate-48.png")),
        (64, include_bytes!("../../../packaging/icons/whatNext-plate-64.png")),
        (128, include_bytes!("../../../packaging/icons/whatNext-plate-128.png")),
        (256, include_bytes!("../../../packaging/icons/whatNext-plate-256.png")),
        (512, include_bytes!("../../../packaging/icons/whatNext-plate-512.png")),
    ]
}

/// Installs (or refreshes) the user-level desktop entry
/// and themed icons under `data_home` for `exec_path`.
/// On Wayland the compositor resolves the window icon
/// from the app_id through this entry and the icon
/// theme; the entry's `MimeType` line is also the
/// `whatNext://` scheme registration. The write is
/// idempotent and best-effort: a packaged install's
/// system files are never touched (the user copies
/// shadow them, with the same content), and any failure
/// is silent, because desktop integration must never
/// block the app from starting.
#[cfg(target_os = "linux")]
pub fn ensure_desktop_integration_in(data_home: &std::path::Path, exec_path: &std::path::Path) {
    let entry = crate::platform::linux_desktop_entry(exec_path);
    let _ = write_if_changed(&data_home.join("applications/whatNext.desktop"), entry.as_bytes());
    for (size, bytes) in icon_payloads() {
        let path = data_home.join(format!("icons/hicolor/{size}x{size}/apps/whatNext.png"));
        let _ = write_if_changed(&path, bytes);
    }
    let _ = write_if_changed(
        &data_home.join("icons/hicolor/.whatNext-icon-set"),
        format!("{ICON_SET_VERSION}\n").as_bytes(),
    );
}

/// Installs the desktop integration for the running
/// executable into the user's data home. Called once at
/// startup on Linux; every error is swallowed by the
/// caller-visible `()` contract.
#[cfg(target_os = "linux")]
pub fn ensure_desktop_integration() {
    let Some(dirs) = directories::BaseDirs::new() else { return };
    let Ok(exec_path) = std::env::current_exe() else { return };
    ensure_desktop_integration_in(dirs.data_dir(), &exec_path);
}

// ---------------------------------------------------------------------------
// System appearance
// ---------------------------------------------------------------------------

/// How long one system-scheme probe stands before the
/// next read asks the desktop again: a settings sync
/// burst probes once, and a desktop flip lands within
/// the span on the next settings event or relaunch.
const SYSTEM_SCHEME_TTL: std::time::Duration = std::time::Duration::from_secs(10);

static SYSTEM_SCHEME: std::sync::Mutex<Option<(std::time::Instant, Option<crate::theme::Scheme>)>> =
    std::sync::Mutex::new(None);

/// The desktop's standing color scheme, for the theme
/// picker's System choice: the XDG appearance portal
/// on Linux (the GTK settings file behind it), the
/// per-user personalize value on Windows, and the
/// global interface style on macOS. `None` when the
/// desktop states no preference or no probe answers;
/// the caller keeps its standing scheme then, never a
/// guessed one.
#[must_use]
pub fn system_scheme() -> Option<crate::theme::Scheme> {
    if let Ok(cache) = SYSTEM_SCHEME.lock() {
        if let Some((probed, scheme)) = *cache {
            if probed.elapsed() < SYSTEM_SCHEME_TTL {
                return scheme;
            }
        }
    }
    let scheme = probe_system_scheme();
    if let Ok(mut cache) = SYSTEM_SCHEME.lock() {
        *cache = Some((std::time::Instant::now(), scheme));
    }
    scheme
}

/// The portal color-scheme value: 1 prefers dark, 2
/// prefers light, 0 states no preference.
fn scheme_from_portal_value(value: u32) -> Option<crate::theme::Scheme> {
    match value {
        1 => Some(crate::theme::Scheme::Dark),
        2 => Some(crate::theme::Scheme::Light),
        _ => None,
    }
}

/// The GTK settings file's dark preference, when it
/// states one.
fn scheme_from_gtk_settings(text: &str) -> Option<crate::theme::Scheme> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "gtk-application-prefer-dark-theme" {
            return match value.trim() {
                "1" | "true" | "True" | "TRUE" => Some(crate::theme::Scheme::Dark),
                "0" | "false" | "False" | "FALSE" => Some(crate::theme::Scheme::Light),
                _ => None,
            };
        }
    }
    None
}

/// The Windows personalize value: 0 is dark apps, 1
/// is light apps.
#[cfg(any(windows, test))]
fn scheme_from_windows_value(value: u32) -> Option<crate::theme::Scheme> {
    match value {
        0 => Some(crate::theme::Scheme::Dark),
        1 => Some(crate::theme::Scheme::Light),
        _ => None,
    }
}

/// The macOS global interface style: `Dark` states
/// dark, and the key standing absent is light.
#[cfg(any(target_os = "macos", test))]
fn scheme_from_macos_style(style: Option<&str>) -> Option<crate::theme::Scheme> {
    match style {
        Some("Dark") => Some(crate::theme::Scheme::Dark),
        Some(_) => None,
        None => Some(crate::theme::Scheme::Light),
    }
}

#[cfg(target_os = "linux")]
fn probe_system_scheme() -> Option<crate::theme::Scheme> {
    portal_color_scheme().or_else(gtk_color_scheme)
}

/// One portal read on a worker thread with a deadline,
/// the tray host monitor's rule: a wedged session bus
/// stalls the worker, never the shell.
#[cfg(target_os = "linux")]
fn portal_color_scheme() -> Option<crate::theme::Scheme> {
    let (tell_tx, tell_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let scheme = std::panic::catch_unwind(|| {
            let connection = zbus::blocking::Connection::session().ok()?;
            let proxy: zbus::blocking::Proxy = zbus::blocking::ProxyBuilder::new(&connection)
                .destination("org.freedesktop.portal.Desktop")
                .ok()?
                .path("/org/freedesktop/portal/desktop")
                .ok()?
                .interface("org.freedesktop.portal.Settings")
                .ok()?
                .build()
                .ok()?;
            let reply: zbus::zvariant::OwnedValue =
                proxy.call("Read", &("org.freedesktop.appearance", "color-scheme")).ok()?;
            let value: zbus::zvariant::Value = reply.into();
            let number = match value {
                zbus::zvariant::Value::U32(number) => number,
                zbus::zvariant::Value::Value(inner) => match *inner {
                    zbus::zvariant::Value::U32(number) => number,
                    _ => return None,
                },
                _ => return None,
            };
            scheme_from_portal_value(number)
        })
        .ok()
        .flatten();
        let _ = tell_tx.send(scheme);
    });
    tell_rx.recv_timeout(std::time::Duration::from_millis(300)).ok().flatten()
}

#[cfg(target_os = "linux")]
fn gtk_color_scheme() -> Option<crate::theme::Scheme> {
    let dirs = directories::BaseDirs::new()?;
    for name in ["gtk-4.0/settings.ini", "gtk-3.0/settings.ini"] {
        if let Ok(text) = std::fs::read_to_string(dirs.config_dir().join(name)) {
            if let Some(scheme) = scheme_from_gtk_settings(&text) {
                return Some(scheme);
            }
        }
    }
    None
}

#[cfg(windows)]
fn probe_system_scheme() -> Option<crate::theme::Scheme> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    let personalize = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_READ,
        )
        .ok()?;
    let value: u32 = personalize.get_value("AppsUseLightTheme").ok()?;
    scheme_from_windows_value(value)
}

#[cfg(target_os = "macos")]
fn probe_system_scheme() -> Option<crate::theme::Scheme> {
    let output = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .ok()?;
    if output.status.success() {
        scheme_from_macos_style(Some(String::from_utf8_lossy(&output.stdout).trim()))
    } else {
        scheme_from_macos_style(None)
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
fn probe_system_scheme() -> Option<crate::theme::Scheme> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_scheme_parsers_state_only_what_the_desktop_said() {
        use crate::theme::Scheme;
        assert_eq!(scheme_from_portal_value(1), Some(Scheme::Dark));
        assert_eq!(scheme_from_portal_value(2), Some(Scheme::Light));
        assert_eq!(scheme_from_portal_value(0), None, "no preference stated");
        assert_eq!(
            scheme_from_gtk_settings("[Settings]\ngtk-application-prefer-dark-theme=1\n"),
            Some(Scheme::Dark)
        );
        assert_eq!(
            scheme_from_gtk_settings("gtk-application-prefer-dark-theme = false\n"),
            Some(Scheme::Light)
        );
        assert_eq!(scheme_from_gtk_settings("[Settings]\n"), None);
        assert_eq!(scheme_from_windows_value(0), Some(Scheme::Dark));
        assert_eq!(scheme_from_windows_value(1), Some(Scheme::Light));
        assert_eq!(scheme_from_windows_value(7), None);
        assert_eq!(scheme_from_macos_style(Some("Dark")), Some(Scheme::Dark));
        assert_eq!(scheme_from_macos_style(None), Some(Scheme::Light));
    }

    #[test]
    fn genuine_hosting_needs_a_watcher_and_a_host() {
        assert!(genuinely_hosted(true, true));
        assert!(!genuinely_hosted(true, false), "a watcher with no host displays nothing");
        assert!(!genuinely_hosted(false, true));
        assert!(!genuinely_hosted(false, false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tray_menu_offers_open_and_quit_in_the_standing_labels() {
        let state = LinuxTrayState {
            unread: 7,
            live: Arc::new(AtomicBool::new(false)),
            labels: Arc::new(Mutex::new(("Open whatNext".to_owned(), "Quit".to_owned()))),
            actions: std::sync::mpsc::channel().0,
        };
        assert_eq!(ksni::Tray::title(&state), "whatNext (7)");
        assert_eq!(ksni::Tray::icon_name(&state), "whatNext");
        let labels: Vec<String> = ksni::Tray::menu(&state)
            .into_iter()
            .filter_map(|item| match item {
                ksni::menu::MenuItem::Standard(item) => Some(item.label),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["Open whatNext", "Quit"]);
        ksni::Tray::watcher_online(&state);
        assert!(state.live.load(Ordering::Relaxed));
        assert!(ksni::Tray::watcher_offine(&state), "the service stays up for a returning watcher");
        assert!(!state.live.load(Ordering::Relaxed));
    }

    #[test]
    fn file_entry_sync_writes_and_removes() {
        let dir = std::env::temp_dir()
            .join(format!("whatNext-gpui-autostart-test-{}", std::process::id()));
        let path = dir.join("nested/whatNext.desktop");
        sync_file_entry(&path, true, crate::platform::linux_autostart_entry)
            .expect("enable writes the entry");
        let text = std::fs::read_to_string(&path).expect("entry reads back");
        assert!(text.contains("[Desktop Entry]"));
        assert!(text.contains("X-GNOME-Autostart-enabled=true"));
        // Steady state and disable are both success.
        sync_file_entry(&path, true, crate::platform::linux_autostart_entry)
            .expect("steady enable is a no-op success");
        sync_file_entry(&path, false, crate::platform::linux_autostart_entry)
            .expect("disable removes the entry");
        assert!(!path.exists());
        sync_file_entry(&path, false, crate::platform::linux_autostart_entry)
            .expect("disabling an absent entry is success");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_slot(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("whatNext-gpui-{tag}-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn instance_lock_refuses_a_second_holder_and_releases() {
        let dir = temp_slot("instance-lock");
        let first = acquire_instance_lock_in(&dir);
        assert!(matches!(first, LockOutcome::Acquired(_)));
        // A second launch while the first holds the lock
        // is the forwarding case, never a second window.
        assert!(matches!(acquire_instance_lock_in(&dir), LockOutcome::Held));
        drop(first);
        // After the holder ends, the next launch acquires:
        // a crashed instance never blocks the next start.
        assert!(matches!(acquire_instance_lock_in(&dir), LockOutcome::Acquired(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unopenable_lock_file_is_a_failure_not_a_second_instance() {
        let dir = temp_slot("instance-lock-broken");
        std::fs::create_dir_all(dir.join("instance.lock")).unwrap();
        assert!(matches!(acquire_instance_lock_in(&dir), LockOutcome::Failed(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn forwarded_links_drain_once_and_invalid_links_write_nothing() {
        let slot = temp_slot("link-inbox");
        assert!(forward_link(&slot, "whatNext://join/AbCdEfGh12345678"));
        assert!(!forward_link(&slot, "whatNext://join/short"), "invalid writes nothing");
        assert!(!forward_link(&slot, "https://example.com/AbCdEfGh12345678"));
        assert_eq!(drain_link_inbox(&slot), ["whatNext://join/AbCdEfGh12345678"]);
        assert!(drain_link_inbox(&slot).is_empty(), "at most once per file");
        let _ = std::fs::remove_dir_all(&slot);
    }

    #[test]
    fn inbox_drain_drops_oversize_and_non_utf8_and_discards_unread() {
        let slot = temp_slot("link-inbox-junk");
        let dir = inbox_dir(&slot);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("link-1.link"), "x".repeat(crate::platform::MAX_LINK_LEN + 1))
            .unwrap();
        std::fs::write(dir.join("link-2.link"), [0xff, 0xfe]).unwrap();
        std::fs::write(dir.join("link-3.link"), "whatNext://chat/12345@s.whatsapp.net").unwrap();
        assert_eq!(drain_link_inbox(&slot), ["whatNext://chat/12345@s.whatsapp.net"]);
        assert!(forward_link(&slot, "whatNext://join/AbCdEfGh12345678"));
        discard_link_inbox(&slot);
        assert!(drain_link_inbox(&slot).is_empty(), "logout discards unread");
        let _ = std::fs::remove_dir_all(&slot);
    }

    #[test]
    fn platform_urls_queue_and_drain_oldest_first() {
        let _ = take_open_urls();
        queue_open_urls(vec!["whatNext://join/AbCdEfGh12345678".to_owned()]);
        queue_open_urls(vec!["whatNext://chat/12345@s.whatsapp.net".to_owned()]);
        assert_eq!(
            take_open_urls(),
            ["whatNext://join/AbCdEfGh12345678", "whatNext://chat/12345@s.whatsapp.net"]
        );
        assert!(take_open_urls().is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_install_writes_entry_icons_and_marker_idempotently() {
        let data = temp_slot("desktop-install");
        let exec = std::path::Path::new("/home/user/whatNext-gpui");
        ensure_desktop_integration_in(&data, exec);
        let entry = std::fs::read_to_string(data.join("applications/whatNext.desktop")).unwrap();
        assert!(entry.contains("Exec=/home/user/whatNext-gpui %u\n"));
        assert!(entry.contains("MimeType=x-scheme-handler/whatNext;\n"));
        for (size, bytes) in icon_payloads() {
            assert!(bytes.starts_with(b"\x89PNG"), "size {size} is not a PNG");
            let installed =
                std::fs::read(data.join(format!("icons/hicolor/{size}x{size}/apps/whatNext.png")))
                    .unwrap();
            assert_eq!(installed, bytes, "size {size} installed bytes differ");
        }
        assert_eq!(
            std::fs::read_to_string(data.join("icons/hicolor/.whatNext-icon-set")).unwrap(),
            "2\n"
        );
        // A moved binary repairs its entry on the next
        // launch; a steady state rewrites nothing.
        ensure_desktop_integration_in(&data, std::path::Path::new("/opt/whatNext-gpui"));
        let entry = std::fs::read_to_string(data.join("applications/whatNext.desktop")).unwrap();
        assert!(entry.contains("Exec=/opt/whatNext-gpui %u\n"));
        let _ = std::fs::remove_dir_all(&data);
    }
}

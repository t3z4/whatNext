//! Desktop integration backends for the GPUI shell: the
//! system tray and autostart registration, the operating
//! system half of the decisions `platform.rs` makes.
//!
//! The tray is Linux only in this crate today: ksni, a
//! pure-Rust StatusNotifierItem over D-Bus, the egui
//! shell's backend whole (no native appindicator library).
//! Genuinely hosted is two facts, not one: the
//! StatusNotifier watcher accepted the item's registration
//! AND a StatusNotifierHost is registered with that
//! watcher to display it. A watcher with no host displays
//! nothing, so a window hidden on the watcher's say-so
//! alone would vanish with no visible way back and no
//! reachable Quit; `hosted()` therefore reads the
//! conjunction, and the shell brings a hidden window back
//! when the hosting disappears under it. Other platforms
//! compile an honest stub: no icon is rendered, `hosted()`
//! is always false, and closes quit for real instead of
//! hiding into a tray that is not there. The egui shell's
//! Windows and macOS tray-icon backends are not ported yet;
//! PARITY.md records that gap rather than this module
//! pretending otherwise.
//!
//! Menu picks queue as [`TrayAction`] values for the shell
//! to drain; the ksni service thread never touches the
//! GPUI window itself, because GPUI entities live on the
//! foreground thread.
//!
//! Autostart registration mirrors the egui shell: a Linux
//! XDG autostart entry and a macOS LaunchAgent plist are
//! plain file writes, compare-first so a steady state
//! costs one comparison and a moved binary repairs its
//! entry. Windows registers through the per-user Run key
//! in the egui shell; that registry write is not ported
//! yet, so [`sync_autostart`] returns an honest
//! unsupported error there and the settings switch reverts
//! instead of claiming a registration that never landed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::platform::{CloseDecision, TrayAction, TrayState};

/// The close decision state shared between the shell and
/// the window's should-close callback. The callback runs
/// with a `Window` and an `App`, never with the shell
/// entity, so the tray state it decides from stands here
/// behind a mutex; the shell keeps `enabled`, `hosted`,
/// `unread` and the notice lines current on every tray
/// step, and the callback records hides, shows and the
/// hide-failure latch back into the same value.
#[derive(Debug, Clone)]
pub struct TrayClose {
    /// The tray residence state machine.
    pub state: TrayState,
    /// The first-hide notice has fired this run.
    pub hide_notice_shown: bool,
    /// The hide-failure notice has fired this run.
    pub hide_failed_notice_shown: bool,
    /// Localized first-hide notice lines, refreshed by the
    /// shell when the interface language changes.
    pub still_running: (String, String),
    /// Localized hide-failure notice lines.
    pub hide_failed: (String, String),
}

impl Default for TrayClose {
    fn default() -> Self {
        Self {
            state: TrayState::default(),
            hide_notice_shown: false,
            hide_failed_notice_shown: false,
            still_running: (String::new(), String::new()),
            hide_failed: (String::new(), String::new()),
        }
    }
}

/// One should-close decision, applied to the shared state.
/// `presenting` is whether the platform is presenting the
/// window's frames right now (`Window::is_visible`): a
/// close that finds a previously hidden window presenting
/// again past the verify grace proves the hide never took,
/// which latches in the state machine. A close aimed at a
/// window that was never hidden is aimed at a shown (or
/// minimized) window, so it can hide. The caller hides the
/// window and cancels the close on
/// [`CloseDecision::HideToTray`], and fires `notice` when
/// one stands: the first hide says where the window went,
/// a proven hide failure says why closes quit from now on,
/// each once per run, the egui rule.
pub fn decide_window_close(
    close: &mut TrayClose,
    presenting: bool,
    now_ms: u64,
) -> (CloseDecision, Option<(String, String)>) {
    close.state.window_visible = close.state.hidden_since_ms.is_none() || presenting;
    let was_failed = close.state.hide_failed;
    let decision = close.state.decide_close(now_ms);
    let notice = match decision {
        CloseDecision::HideToTray => {
            close.state.record_hide(now_ms);
            if close.hide_notice_shown {
                None
            } else {
                close.hide_notice_shown = true;
                Some(close.still_running.clone())
            }
        }
        CloseDecision::Quit if close.state.hide_failed && !was_failed => {
            if close.hide_failed_notice_shown {
                None
            } else {
                close.hide_failed_notice_shown = true;
                Some(close.hide_failed.clone())
            }
        }
        _ => None,
    };
    (decision, notice)
}

/// Whether the tray can genuinely take the window: the
/// watcher accepted the registration AND a host displays
/// the item. Either half alone displays nothing reachable.
#[must_use]
pub const fn genuinely_hosted(watcher_live: bool, host_registered: bool) -> bool {
    watcher_live && host_registered
}

/// The running tray backend. On Linux this owns the ksni
/// service handle and the host monitor; elsewhere it is a
/// stub that renders nothing and never reports hosting.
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
    actions: std::sync::mpsc::Receiver<TrayAction>,
    last_unread: u32,
}

impl TrayRuntime {
    /// Starts the tray backend with the menu labels in the
    /// active interface language and the standing unread
    /// count. Creation does not fail on Linux: a missing
    /// session bus reads as no host, the safe direction,
    /// and closes behave normally until a watcher and a
    /// host both stand.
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
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (open_label, quit_label, sender);
            Self { actions, last_unread: unread }
        }
    }

    /// The tray is really displayed: a close may hide into
    /// it. Always false where no backend renders an icon.
    #[must_use]
    pub fn hosted(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            genuinely_hosted(self.live.load(Ordering::Relaxed), self.host.load(Ordering::Relaxed))
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    /// Pushes the unread count to the tray title when it
    /// changed, through the same title formatter the
    /// platform state carries (`whatNext (7)`, capped like
    /// the rail badge).
    pub fn set_unread(&mut self, unread: u32) {
        if unread == self.last_unread {
            return;
        }
        self.last_unread = unread;
        #[cfg(target_os = "linux")]
        self.handle.update(|tray| tray.unread = unread);
    }

    /// Pushes the menu labels in the active language. The
    /// Linux menu is rebuilt by the host's own query, so it
    /// reads the standing labels there; a language switch
    /// reaches the tray on the next menu open.
    pub fn set_labels(&mut self, open_label: String, quit_label: String) {
        #[cfg(target_os = "linux")]
        {
            let mut labels = self.labels.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if labels.0 != open_label || labels.1 != quit_label {
                *labels = (open_label, quit_label);
            }
        }
        #[cfg(not(target_os = "linux"))]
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

/// How often the host monitor re-reads the watcher's host
/// property. The close path reads the shared flag, never
/// the bus, so a wedged bus cannot stall a frame; the
/// worst case is a sub-second stale answer, and the
/// shell's unhide step covers a hide that lands inside
/// that gap.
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
/// reads as no host: the safe direction, since a window
/// that cannot prove it would be displayed must not hide.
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
            while let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now())
            {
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
/// would try to launch.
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
fn remove_if_present(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Makes one file-backed autostart entry match `enabled`:
/// the entry text for the running executable when on,
/// absence when off.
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
    directories::BaseDirs::new()
        .map(|dirs| dirs.config_dir().join("autostart").join(crate::platform::AUTOSTART_DESKTOP_FILE))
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
/// LaunchAgent plist, both the egui shell's mechanisms.
/// Every other platform returns an unsupported error: the
/// registration is not ported there yet, and the caller
/// reverts the switch rather than claiming autostart the
/// OS never recorded.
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
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = enabled;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "start at login is not available on this platform yet",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live_close() -> TrayClose {
        TrayClose {
            state: TrayState { enabled: true, hosted: true, ..TrayState::default() },
            still_running: ("still".to_owned(), "running".to_owned()),
            hide_failed: ("cannot".to_owned(), "hide".to_owned()),
            ..TrayClose::default()
        }
    }

    #[test]
    fn genuine_hosting_needs_a_watcher_and_a_host() {
        assert!(genuinely_hosted(true, true));
        assert!(!genuinely_hosted(true, false), "a watcher with no host displays nothing");
        assert!(!genuinely_hosted(false, true));
        assert!(!genuinely_hosted(false, false));
    }

    #[test]
    fn close_hides_once_with_notice_then_stays_silent() {
        let mut close = live_close();
        let (decision, notice) = decide_window_close(&mut close, true, 1_000);
        assert_eq!(decision, CloseDecision::HideToTray);
        assert_eq!(notice, Some(("still".to_owned(), "running".to_owned())));
        assert!(close.state.hidden());
        // Shown again, closed again: hides, no second notice.
        close.state.record_show();
        let (decision, notice) = decide_window_close(&mut close, true, 5_000);
        assert_eq!(decision, CloseDecision::HideToTray);
        assert_eq!(notice, None);
    }

    #[test]
    fn close_without_hosting_or_with_quit_quits() {
        let mut close = live_close();
        close.state.hosted = false;
        assert_eq!(decide_window_close(&mut close, true, 0).0, CloseDecision::Quit);
        let mut close = live_close();
        close.state.quit_requested = true;
        assert_eq!(decide_window_close(&mut close, true, 0).0, CloseDecision::Quit);
        let mut close = live_close();
        close.state.enabled = false;
        assert_eq!(decide_window_close(&mut close, true, 0).0, CloseDecision::Quit);
    }

    #[test]
    fn close_aimed_at_the_hidden_window_passes_through() {
        let mut close = live_close();
        assert_eq!(decide_window_close(&mut close, true, 0).0, CloseDecision::HideToTray);
        // Still hidden and not presenting: a shell Quit
        // aimed at the hidden window is a real close.
        assert_eq!(decide_window_close(&mut close, false, 500).0, CloseDecision::PassThrough);
    }

    #[test]
    fn an_ignored_hide_latches_and_notices_once() {
        let mut close = live_close();
        assert_eq!(decide_window_close(&mut close, true, 0).0, CloseDecision::HideToTray);
        // Past the grace the window is presenting again:
        // the platform ignored the hide, so this close is
        // real, the failure latches, and the notice fires.
        let (decision, notice) = decide_window_close(&mut close, true, 2_000);
        assert_eq!(decision, CloseDecision::Quit);
        assert_eq!(notice, Some(("cannot".to_owned(), "hide".to_owned())));
        assert!(close.state.hide_failed);
        let (decision, notice) = decide_window_close(&mut close, true, 9_000);
        assert_eq!(decision, CloseDecision::Quit, "later closes stay real");
        assert_eq!(notice, None, "the failure notice fires once");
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
        let dir =
            std::env::temp_dir().join(format!("whatNext-gpui-autostart-test-{}", std::process::id()));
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
}

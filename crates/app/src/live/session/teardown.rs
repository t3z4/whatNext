//! Session teardown helpers: the per-account mirrors an
//! ended session takes with it. Split out of `session.rs`
//! under the module fences' successor-swap pattern (see
//! MODULES.md).

/// The status feed is a live data mirror like the chats:
/// what the ended account received, posted, viewed and
/// muted is not the next account's to see, and the viewer
/// walking it goes with it. Statuses are receive-driven,
/// so a fresh link's feed is whatever its own sync
/// redelivers.
pub(super) fn clear_status_mirror(app: &mut crate::state::App) {
    app.panels.updates.feed.clear();
    app.panels.updates.mine.clear();
    app.panels.updates.viewed.clear();
    app.panels.updates.status_muted.clear();
    app.panels.updates.reaction_actors.clear();
    app.panels.updates.status_viewers.clear();
    app.panels.updates.viewer = None;
}

/// Removes the ended session's local archive so a later
/// session can never read it (RIF-245): the archive file and
/// its SQLCipher sidecars go, the in-memory blocked set goes
/// with it (it would otherwise migrate into the next
/// session's fresh archive at start), and the stale reopen
/// coordinates go too. Best effort throughout: a file that is
/// already gone is success, and any other failure is left for
/// the next logout to retry rather than failing the teardown.
/// Only a real session owns an archive: a fake session never
/// linked a real account, so the caller gates on that.
pub(super) fn clear_ended_session_store(app: &mut crate::state::App) {
    let data_dir = backend::data_dir();
    // Only the ended slot's archive goes: other stored
    // accounts keep theirs.
    let archive = super::archive_path_for(&data_dir, &app.session.account_id);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", archive.display()));
    }
    app.session.blocked_chats.clear();
    app.session.archive_reopen = None;
}

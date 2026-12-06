//! Byte budgets for the live mirrors: retention and paging constants, media thumb budgets and the ByteBudget tracker. Split out of `live/mod.rs` under the module fences successor-swap pattern (see MODULES.md).

use super::*;

/// How many of a chat's newest messages the in-RAM mirror
/// retains per chat. The
/// archive store is the source of truth and stays complete;
/// the mirror is a working set. The background tier below is
/// the standing retention: a chat the user has not opened is
/// a roster entry plus its newest page, and 250 rows cover
/// its list preview, its unread bookkeeping and the stream's
/// painted window several times over. A chat the user opens
/// or extends leaves the tier: scroll-up pages older rows in
/// from the archive through the store's paged read (see
/// `store::Store::messages_before` and
/// `App::load_older_from_store`), the full-history consumers
/// page the chat in whole, and either way the chat joins
/// `paged_chats`, exempt from this trim for the rest of the
/// session. Before the tiers, every chat retained 1500 rows;
/// the mirror's size is now a roster-times-page figure
/// instead of a roster-times-history one.
pub(crate) const MIRROR_RETENTION_BACKGROUND: usize = 250;

/// How many older messages one scroll-to-top page loads from
/// the archive. A page is a bounded store read plus a bounded
/// prepend; several pages of deep scrollback stay cheap
/// individually and the stream's anchor keeps the view still
/// across each prepend.
pub(crate) const MIRROR_PAGE: usize = 200;

/// Combined byte budget for the session's photo and video
/// thumbnail bytes. Wire thumbnails run roughly 5 to 30 KB, so
/// 96 MB keeps several thousand recent thumbnails resident: a
/// large account's working set of recent media stays in memory,
/// and only the long tail is evicted. An evicted thumbnail
/// behaves exactly like a cold cache miss (the archive still
/// holds the bytes for the next session, and a video tile falls
/// back to its poster fetch), so eviction costs a repaint path,
/// never correctness.
pub(crate) const MEDIA_THUMB_BUDGET_BYTES: usize = 96 * 1024 * 1024;

/// Byte budget for the session's staged profile picture bytes,
/// sized the same way: thousands of avatars stay resident and
/// the long tail is evicted into the `ensure_avatar` refetch
/// path, which is the same path a cold start takes.
pub(crate) const AVATAR_BUDGET_BYTES: usize = 32 * 1024 * 1024;

/// Which thumbnail map one entry of the combined media budget
/// lives in, so a single eviction order can span both maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MediaThumbKey {
    Photo(u64),
    Video(u64),
}

/// Byte accounting for one capped byte map (or, for the media
/// thumbnails, a pair of maps under one combined budget): the
/// total bytes held and the keys in insertion order, oldest
/// first. The maps themselves stay plain `HashMap`s and every
/// read site is unchanged; all writes route through the
/// `LiveSession` helpers, which keep this tracker in step.
///
/// The accounting is only as exact as its call sites: a removal
/// that bypassed the tracker would leave its bytes counted, so
/// the total can only over-count, which evicts earlier than
/// strictly needed and never leaks. Every insert and remove
/// site found in the codebase routes through the helpers, so
/// in practice the total is exact.
#[derive(Debug)]
pub(crate) struct ByteBudget<K, const LIMIT: usize> {
    pub(super) total_bytes: usize,
    pub(super) order: VecDeque<K>,
}

impl<K: Clone + PartialEq, const LIMIT: usize> ByteBudget<K, LIMIT> {
    pub(crate) fn new() -> Self {
        Self { total_bytes: 0, order: VecDeque::new() }
    }

    pub(crate) fn over_budget(&self) -> bool {
        self.total_bytes > LIMIT
    }

    /// The oldest-inserted key still tracked, if any.
    pub(crate) fn oldest(&self) -> Option<K> {
        self.order.front().cloned()
    }

    /// Records an insert of `new_bytes` under `key`;
    /// `replaced` is the byte count the key already held, when
    /// it held an entry. A re-insert refreshes the key's
    /// eviction position: its bytes are the freshest copy, so
    /// it should be evicted last, and the replaced bytes must
    /// not count twice. A fresh insert skips the order scan, so
    /// seeding thousands of entries at session start stays
    /// linear instead of quadratic.
    pub(crate) fn track_insert(&mut self, key: K, replaced: Option<usize>, new_bytes: usize) {
        if replaced.is_some() {
            self.order.retain(|held| held != &key);
        }
        self.order.push_back(key);
        self.total_bytes = self.total_bytes.saturating_sub(replaced.unwrap_or(0)) + new_bytes;
    }

    /// Records the removal of `removed_bytes` under `key`.
    pub(crate) fn track_remove(&mut self, key: &K, removed_bytes: usize) {
        self.order.retain(|held| held != key);
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
    }

    /// Records the eviction of the oldest key, whose map entry
    /// held `removed_bytes`. The caller obtained the key from
    /// [`Self::oldest`], so it sits at the front of the order
    /// and no scan is needed.
    pub(crate) fn track_eviction(&mut self, removed_bytes: usize) {
        self.order.pop_front();
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
    }
}

impl<K: Clone + PartialEq, const LIMIT: usize> Default for ByteBudget<K, LIMIT> {
    fn default() -> Self {
        Self::new()
    }
}

//! The root App struct and its small shared helpers.

use super::*;

pub(crate) struct App {
    pub(crate) settings: SettingsState,
    pub(crate) shell: ShellState,
    pub(crate) chatlist: ChatListState,
    pub(crate) conversation: ConversationState,
    pub(crate) panels: PanelState,
    /// Calls state: the call log behind the Calls panel, its search and filters, the new-call picker, and the one live call's UI state.
    pub(crate) calls: CallState,
    pub(crate) session: SessionState,
    pub(crate) services: Services,
    /// Media state: decoded photo textures, the photo viewer and view-once tracking, and voice-note playback.
    pub(crate) media: MediaState,
}

/// Current Unix time in seconds.
pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `YYYY-MM-DD` for today (local), computed without a date library.
pub(crate) fn today_string() -> String {
    let days = crate::live::local_day(now_unix() as i64);
    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// Where the conversation's unread divider sits: a snapshot
/// taken when a chat is opened. `count` is the unread count at
/// open time and `first_unread_id` the earliest message of the
/// trailing unread run. Snapshotting keeps the divider fixed in
/// place while the read-by-action flush clears the live badge
/// underneath it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UnreadDivider {
    /// Unread count at the moment the chat was opened.
    pub(crate) count: u32,
    /// The message the divider is painted above.
    pub(crate) first_unread_id: u64,
}

/// Computes the unread divider for a conversation being opened:
/// walking from the newest message backwards over incoming
/// messages, the divider belongs above the earliest of the last
/// `unread` of them. `None` when nothing is unread, or when the
/// loaded history holds no incoming message to anchor to.
pub(crate) fn unread_divider_for(unread: u32, messages: &[Message]) -> Option<UnreadDivider> {
    if unread == 0 {
        return None;
    }
    let mut remaining = unread;
    let mut first: Option<u64> = None;
    for m in messages.iter().rev() {
        if remaining == 0 {
            break;
        }
        if !m.is_mine()
            && m.kind != core::model::MessageKind::System
            && !matches!(m.kind, core::model::MessageKind::Notice(_))
        {
            first = Some(m.id);
            remaining -= 1;
        }
    }
    first.map(|first_unread_id| UnreadDivider { count: unread, first_unread_id })
}

impl App {
    /// The stored playback rate for a voice message (1.0 when
    /// the user never touched its speed pill).
    pub(crate) fn voice_speed(&self, id: u64) -> f32 {
        self.media.voice_rates.get(&id).copied().unwrap_or(1.0)
    }

    /// Advances a voice message's stored rate to the next pill
    /// step (1x to 1.5x to 2x, then back to 1x) and returns the
    /// new rate.
    pub(crate) fn cycle_voice_speed(&mut self, id: u64) -> f32 {
        let next = crate::bubble::next_voice_speed(self.voice_speed(id));
        self.media.voice_rates.insert(id, next);
        next
    }

    /// Steps a voice message's stored rate one pill step up
    /// or down (clamped at the ends, never wrapping), the
    /// keyboard form of the speed pill, and drives the live
    /// session too when this note is the one loaded.
    pub(crate) fn step_voice_speed(&mut self, id: u64, up: bool) -> f32 {
        let current = self.voice_speed(id);
        let next = if up {
            crate::bubble::next_voice_speed(current)
        } else {
            crate::bubble::prev_voice_speed(current)
        };
        // The pill cycles (2x steps back to 1x); a directional
        // step must not wrap, so an up-step that landed below
        // the current rate stays at the top instead.
        let next = if up && next < current { current } else { next };
        self.media.voice_rates.insert(id, next);
        if let Some(player) = &self.media.voice_player {
            if player.id == id {
                player.set_rate(f64::from(next));
            }
        }
        next
    }
}

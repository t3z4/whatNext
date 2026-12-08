//! Message-level mirror work: upserts, polls, reactions,
//! receipt pruning, message flags, view-once, revokes and
//! typing indicators.

use super::*;

mod mirror;
mod polls_events;
mod upsert;
mod upsert_parts;

#[cfg(test)]
mod mirror_pruning_tests;
#[cfg(test)]
mod poll_draft_tests;
#[cfg(test)]
mod reaction_tests;

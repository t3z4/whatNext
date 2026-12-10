//! The pairing country table, moved to
//! `core::countries` in batch 28 so the GPUI shell
//! pairs against the same roster. This shim keeps the
//! `crate::countries::` paths every call site uses.

pub(crate) use core::countries::*;

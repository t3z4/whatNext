//! The passkey ceremony, extracted to the shared
//! `passkey` crate in batch 28 so the GPUI shell drives
//! the same engine, request parsing and assertion
//! assembly as this shell. This shim keeps the
//! `crate::passkey::` paths every call site already uses.

pub(crate) use passkey::*;

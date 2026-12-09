//! Dock input types (split from dock.rs).

/// The contact-only bottom rows' inputs: the display name
/// the Block and Report rows carry, and the contact's
/// current block state, which flips the Block row to its
/// Unblock form.
pub(crate) struct ContactRows {
    /// The contact's display title.
    pub name: String,
    /// Whether the contact is currently blocked.
    pub blocked: bool,
}

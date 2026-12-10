//! The identity book: every identity source a session has
//! learned, indexed for resolution (split from the translate
//! module root).

use super::{
    bare_jid, is_masked_phone_title, is_plausible_phone_user, masked_user_part,
    system_account_name, user_part,
};
use crate::{BackendEvent, EventSink};

/// The identity sources a session has learned, indexed for resolution. A person appears under two JID forms (phone number
/// and LID); sources are keyed by whichever form they used, so every lookup tries the JID itself and its counterpart form.
/// The session owns one book for its whole life: history payloads are absorbed into it, live messages register their sender's
/// push name and counterpart mapping into it, and contact updates land in it as saved names, so the live translation path
/// resolves sender labels, quoted authors and direct-chat titles from the same sources the history path uses, in the same
/// order (saved contact name, push name, formatted phone number).
#[derive(Default)]
pub(in super::super) struct IdentityBook {
    /// Saved contact names (inline contacts: full name, else
    /// first name, else username), by JID in either form.
    pub(super) saved: std::collections::HashMap<String, String>,
    /// Push names, by JID in either form.
    pub(super) push: std::collections::HashMap<String, String>,
    /// LID JID to phone-number JID.
    pub(super) lid_to_pn: std::collections::HashMap<String, String>,
    /// Phone-number JID to LID JID.
    pub(super) pn_to_lid: std::collections::HashMap<String, String>,
    /// Bumped whenever what the saved-contacts report carries
    /// actually changes: a saved pair added, changed, or
    /// forgotten, or a form mapping learned for a person the
    /// saved map holds (their reported entry gains the other
    /// form, or merges with it). The saved set can then be
    /// reported whole exactly when it moved.
    pub(super) saved_revision: u64,
    /// The revision the last saved-contacts report carried.
    pub(super) saved_reported: u64,
}

/// What one pair learning did to an [`IdentityBook`], so the
/// learning paths can keep the saved revision truthful: the
/// revision moves when what the saved-contacts report carries
/// changed, and only then.
#[derive(Default)]
pub(super) struct PairLearning {
    /// The pairing maps or the saved map moved: the asserted
    /// pair was not already recorded exactly as asserted.
    changed: bool,
    /// A saved entry moved to the new number (or was dropped
    /// because the new number already held one) as part of a
    /// re-point, so the report's entries changed, not just an
    /// entry's alternate form.
    saved_moved: bool,
    /// The forms this learning unlinked: the LID's previous
    /// phone number and the number's previous LID.
    retired: Vec<String>,
}

impl IdentityBook {
    pub(in super::super) fn from_sync(sync: &whatsapp_rust::prelude::wa::HistorySync) -> Self {
        let mut book = Self::default();
        for contact in &sync.inline_contacts {
            // A contact record carrying both JID forms is
            // itself the evidence that the forms are one
            // person, the same evidence a contact update's
            // JID pair carries: record the pairing, or the
            // two forms stand as two people downstream (the
            // saved set reports both, the audience counts
            // both, an exception naming one form misses the
            // other). The pairing is an identity fact, so it
            // is learned whether or not the record carries a
            // name; only the saved name below is name-gated.
            // Keys are stored bare: a history record
            // may carry a device-suffixed JID, and lookups
            // normalize the query, not the stored key, so a
            // suffixed key would be unreachable and would leak
            // verbatim through saved_contacts().
            if let (Some(pn), Some(lid)) = (&contact.pn_jid, &contact.lid_jid) {
                book.learn_pair(&bare_jid(lid), &bare_jid(pn));
            }
            let usable = |n: &String| !n.trim().is_empty() && !is_masked_phone_title(n);
            let name = contact
                .full_name
                .clone()
                .filter(|n| usable(n))
                .or_else(|| contact.first_name.clone().filter(|n| usable(n)))
                .or_else(|| contact.username.clone().filter(|n| usable(n)));
            if let Some(name) = name {
                if let Some(pn) = &contact.pn_jid {
                    book.saved.insert(bare_jid(pn), name.clone());
                }
                if let Some(lid) = &contact.lid_jid {
                    book.saved.insert(bare_jid(lid), name);
                }
            }
        }
        book.push = sync
            .pushnames
            .iter()
            .filter_map(|p| Some((bare_jid(p.id.as_deref()?), p.pushname.clone()?)))
            .filter(|(_, name)| !name.trim().is_empty() && !is_masked_phone_title(name))
            .collect();
        for mapping in &sync.phone_number_to_lid_mappings {
            if let (Some(pn), Some(lid)) = (&mapping.pn_jid, &mapping.lid_jid) {
                book.learn_pair(&bare_jid(lid), &bare_jid(pn));
            }
        }
        book
    }

    /// Merges another book (one history payload's sources) into
    /// this one. Later sources win within their own map; the
    /// resolution order keeps the maps apart, so a push name can
    /// never downgrade a saved name no matter the merge order.
    pub(super) fn absorb(&mut self, other: IdentityBook) {
        // The saved revision moves only when an incoming pair
        // is new or changes a stored value: a replayed payload
        // must not re-report an unchanged address book.
        let saved_changed = other.saved.iter().any(|(jid, name)| self.saved.get(jid) != Some(name));
        // A mapping this payload teaches for a person the
        // address book holds (already, or in this same payload)
        // changes what the report carries for them the same
        // way: their entry gains the other form, or two
        // entries merge into one. The revision moves for those
        // too, so the set is re-reported with current forms.
        // A mapping for anyone outside the book changes
        // nothing the report carries and must not move it.
        // The comparison runs in both directions and over the
        // forms a re-point retires (the LID's previous number,
        // the number's previous LID): a payload that moves a
        // held contact to a new number changes their reported
        // entry even when neither asserted form is itself a
        // saved key, because the retired number's entry is
        // what moves.
        let mapping_touches_saved = other.lid_to_pn.iter().any(|(lid, pn)| {
            let differs = self.lid_to_pn.get(lid).map(String::as_str) != Some(pn.as_str())
                || self.pn_to_lid.get(pn).map(String::as_str) != Some(lid.as_str());
            if !differs {
                return false;
            }
            let mut involved: Vec<&str> = vec![lid.as_str(), pn.as_str()];
            if let Some(old_pn) = self.lid_to_pn.get(lid) {
                involved.push(old_pn.as_str());
            }
            if let Some(old_lid) = self.pn_to_lid.get(pn) {
                involved.push(old_lid.as_str());
            }
            involved
                .iter()
                .copied()
                .any(|form| self.saved.contains_key(form) || other.saved.contains_key(form))
        });
        self.saved.extend(other.saved);
        if saved_changed || mapping_touches_saved {
            self.saved_revision += 1;
        }
        self.push.extend(other.push.into_iter().filter(|(_, name)| !is_masked_phone_title(name)));
        // The payload's pairings join through the one learning
        // path, so a pair this payload re-points retires the
        // stale edges it replaces here too, and a saved entry
        // held under a retired number follows the person.
        for (lid, pn) in &other.lid_to_pn {
            self.learn_pair(lid, pn);
        }
    }

    /// Records a saved contact name for a JID (a contact update,
    /// or a history payload's inline contact).
    pub(in super::super) fn note_saved(&mut self, jid: &str, name: &str) {
        let jid = &bare_jid(jid);
        if !name.trim().is_empty()
            && !is_masked_phone_title(name)
            && self.saved.get(jid).map(String::as_str) != Some(name)
        {
            self.saved.insert(jid.to_owned(), name.to_owned());
            self.saved_revision += 1;
        }
    }

    /// Forgets a saved contact (a contact removal synced from
    /// another device): the saved entries under the JID and
    /// its counterpart form both go, and the saved revision
    /// moves only when an entry actually went, so an unchanged
    /// book reports nothing. Push names and the form mappings
    /// stay: they are identity facts, not address-book facts,
    /// and name resolution simply falls back to them the way
    /// it does for anyone who was never a contact.
    pub(in super::super) fn forget_saved(&mut self, jid: &str) {
        let mut removed = self.saved.remove(jid).is_some();
        if let Some(other) = self.counterpart(jid).map(str::to_owned) {
            removed |= self.saved.remove(&other).is_some();
        }
        if removed {
            self.saved_revision += 1;
        }
    }

    /// The canonical key [`Self::saved_contacts`] reports for
    /// the person a JID names, in whichever form the JID
    /// arrives: a LID whose phone-number counterpart is saved
    /// stands under that phone-number JID; a phone-number JID
    /// that is not itself saved but whose LID counterpart is
    /// stands under the LID; anything else stands as itself.
    /// Lists recorded against the account (the status privacy
    /// list is the standing example) are rewritten through
    /// this, so an entry recorded under one form still names
    /// the person under the form the saved set uses.
    pub(in super::super) fn canonical_key(&self, jid: &str) -> String {
        if let Some(pn) = self.lid_to_pn.get(jid) {
            if self.saved.contains_key(pn) {
                return pn.clone();
            }
        }
        if let Some(lid) = self.pn_to_lid.get(jid) {
            if !self.saved.contains_key(jid) && self.saved.contains_key(lid) {
                return lid.clone();
            }
        }
        jid.to_owned()
    }

    /// The saved contacts as one entry per person: a LID entry
    /// whose phone-number counterpart (through the learned
    /// mappings) is also saved is represented by that
    /// phone-number entry; phone-number entries and LIDs with
    /// no known counterpart stand for themselves. Each entry
    /// carries the person's other known JID form alongside, so
    /// a consumer holding a JID in either form can resolve it
    /// to the entry's canonical key. Sorted by JID, so the
    /// report is deterministic.
    pub(in super::super) fn saved_contacts(&self) -> Vec<crate::SavedContact> {
        let mut out: Vec<crate::SavedContact> = Vec::new();
        for (jid, name) in &self.saved {
            if let Some(pn) = self.lid_to_pn.get(jid) {
                if self.saved.contains_key(pn) {
                    continue;
                }
            }
            let alt_jids = match self.counterpart(jid) {
                Some(other) => vec![other.to_owned()],
                None => Vec::new(),
            };
            out.push(crate::SavedContact { jid: jid.clone(), name: name.clone(), alt_jids });
        }
        out.sort_by(|a, b| a.jid.cmp(&b.jid));
        out
    }

    /// Reports the saved contacts whole on `sink` when they
    /// changed since the last report, and marks them reported.
    /// Every growth path (history payloads absorbed into the
    /// book, contact updates noted into it, mappings learned
    /// for people it holds) funnels through the callers of
    /// this helper, so one check covers them all.
    pub(in super::super) fn report_saved_contacts(&mut self, sink: &EventSink) {
        if self.saved_revision != self.saved_reported {
            self.saved_reported = self.saved_revision;
            sink.emit(BackendEvent::SavedContacts { contacts: self.saved_contacts() });
        }
    }

    /// Records a push name for a JID (a live message carries its
    /// sender's current push name).
    pub(in super::super) fn note_push(&mut self, jid: &str, name: &str) {
        if !name.trim().is_empty() && !is_masked_phone_title(name) {
            self.push.insert(bare_jid(jid), name.to_owned());
        }
    }

    /// Records one (LID, phone number) pairing, keeping the
    /// two pairing maps exact inverses of each other. Every
    /// pairing source (a history contact record, the payload
    /// mappings table, an absorbed payload book, a contact
    /// update, a live message's alternate address) learns
    /// through here, so the invariant lives in one place.
    ///
    /// A pairing is revised, not just learned: when the LID
    /// was paired with a different number (the contact changed
    /// numbers; the LID is the stable identity), the old
    /// number's reverse edge is retired, and symmetrically for
    /// a number whose LID changed. Without the retirement the
    /// maps stop being inverses, `counterpart` turns
    /// direction-dependent, and one person stands in the saved
    /// set as two entries (the old number's entry keeps the
    /// LID as its alternate alongside the new number's entry).
    ///
    /// A saved entry held under the retired number follows
    /// the person to the new number: the old number's entry is
    /// the ghost the re-point would otherwise leave behind,
    /// and a recycled number would inherit the person's name.
    /// (The symmetric case, a number whose LID changed, means
    /// the number changed hands; the old LID's saved entry is
    /// that person's own and stays, it only loses the edge.)
    ///
    /// A self-pair (a corrupt record naming one JID as both
    /// forms) teaches nothing. The saved revision is the
    /// callers' business; this reports what moved.
    pub(super) fn learn_pair(&mut self, lid: &str, pn: &str) -> PairLearning {
        if lid == pn {
            return PairLearning::default();
        }
        let prev_pn = self.lid_to_pn.get(lid).cloned();
        let prev_lid = self.pn_to_lid.get(pn).cloned();
        if prev_pn.as_deref() == Some(pn) && prev_lid.as_deref() == Some(lid) {
            return PairLearning::default();
        }
        let mut retired = Vec::new();
        if let Some(old_pn) = &prev_pn {
            if old_pn != pn {
                if self.pn_to_lid.get(old_pn).map(String::as_str) == Some(lid) {
                    self.pn_to_lid.remove(old_pn);
                }
                retired.push(old_pn.clone());
            }
        }
        if let Some(old_lid) = &prev_lid {
            if old_lid != lid {
                if self.lid_to_pn.get(old_lid).map(String::as_str) == Some(pn) {
                    self.lid_to_pn.remove(old_lid);
                }
                retired.push(old_lid.clone());
            }
        }
        self.lid_to_pn.insert(lid.to_owned(), pn.to_owned());
        self.pn_to_lid.insert(pn.to_owned(), lid.to_owned());
        let saved_moved = self.move_displaced_saved(lid, pn, &prev_pn, &prev_lid);
        PairLearning { changed: true, saved_moved, retired }
    }

    /// Records that two JIDs are the same person's two forms
    /// (phone number and LID), from whichever source learned it:
    /// a payload mapping, a contact update's JID pair, or a live
    /// message's alternate sender address. Returns the
    /// (LID, phone) JID pair when this call changed the pairing
    /// (a first learning, or a re-point to a new form), so the
    /// caller can re-run the healing the mapping unlocks; a pair
    /// the book already knew reports nothing.
    pub(in super::super) fn note_mapping(&mut self, a: &str, b: &str) -> Option<(String, String)> {
        let a = &bare_jid(a);
        let b = &bare_jid(b);
        if a == b {
            return None;
        }
        let (lid, pn) = if a.ends_with("@lid") && b.ends_with("@s.whatsapp.net") {
            (a, b)
        } else if b.ends_with("@lid") && a.ends_with("@s.whatsapp.net") {
            (b, a)
        } else {
            return None;
        };
        let learned = self.learn_pair(lid, pn);
        if !learned.changed {
            return None;
        }
        // A mapping learned for a person the address book
        // holds changes what the saved-contacts report
        // carries for them (their entry gains the other form,
        // merges with it, or moves to their new number), so
        // the saved revision moves with it and the next report
        // hook re-reports the set with current forms. A
        // mapping for anyone else changes nothing the report
        // carries and leaves the revision alone, so report
        // volume stays bounded by actual changes to the book's
        // saved persons. A re-point counts the forms it
        // retired as held: the entry that stood under the old
        // number is the one that moved.
        if learned.saved_moved
            || self.saved.contains_key(lid)
            || self.saved.contains_key(pn)
            || learned.retired.iter().any(|form| self.saved.contains_key(form))
        {
            self.saved_revision += 1;
        }
        Some((lid.to_owned(), pn.to_owned()))
    }

    /// The same person's other JID form, when the payload's
    /// mappings know it.
    pub(in super::super) fn counterpart(&self, jid: &str) -> Option<&str> {
        self.lid_to_pn.get(jid).or_else(|| self.pn_to_lid.get(jid)).map(String::as_str)
    }

    /// The best display name the payload knows for a JID: a
    /// WhatsApp system account (see [`system_account_name`])
    /// outranks every payload source, since its address is
    /// not a phone number and no number fallback may ever
    /// stand in for its name; then a saved contact name, then
    /// the well-known service name the address itself carries
    /// (the assistant's two addresses are "Meta AI" from the
    /// address mapping alone; see
    /// `super::super::bots::well_known_name`), then a push name, each
    /// tried under the JID itself and under its counterpart
    /// form. A candidate in the server-masked phone shape is
    /// not a name (see [`is_masked_phone_title`]): it is
    /// skipped, so resolution falls through to the next source
    /// instead of settling on the mask.
    pub(in super::super) fn name_for(&self, jid: &str) -> Option<String> {
        if let Some(name) = system_account_name(jid) {
            return Some(name.to_owned());
        }
        self.saved_name_for(jid)
            .or_else(|| super::super::bots::well_known_name(jid).map(ToOwned::to_owned))
            .or_else(|| self.push_name_for(jid))
    }

    /// The display label for a live message's sender: the book's
    /// best name (saved contact name first), then the push name
    /// this message itself carries, then the formatted phone
    /// number, and the masked identifier only when nothing
    /// better exists in any source: the raw digits are never a
    /// display name.
    pub(in super::super) fn sender_label(&self, sender_jid: &str, own_push: &str) -> String {
        if let Some(name) = self.name_for(sender_jid) {
            return name;
        }
        if !own_push.trim().is_empty() && !is_masked_phone_title(own_push) {
            return own_push.to_owned();
        }
        if let Some(phone) = self.phone_for(sender_jid) {
            return phone;
        }
        masked_user_part(sender_jid)
    }

    /// The display label for an author named only by JID (a
    /// quoted message's author, a reaction's actor): the book's
    /// best name, then the formatted phone number, then the
    /// masked identifier.
    pub(in super::super) fn author_label(&self, author_jid: &str) -> String {
        self.name_for(author_jid)
            .or_else(|| self.phone_for(author_jid))
            .unwrap_or_else(|| masked_user_part(author_jid))
    }

    /// The title a live arrival gives its direct chat: the book's
    /// name for the chat itself first (a name recorded under the
    /// counterpart JID form counts), then the sender's label,
    /// then the chat's formatted phone number, then the masked
    /// identifier.
    pub(in super::super) fn dm_title(&self, chat_jid: &str, sender_label: Option<&str>) -> String {
        self.name_for(chat_jid)
            .or_else(|| sender_label.filter(|n| !is_masked_phone_title(n)).map(ToOwned::to_owned))
            .or_else(|| self.phone_for(chat_jid))
            .unwrap_or_else(|| masked_user_part(chat_jid))
    }

    /// The person's phone number, formatted for display, when the
    /// payload's mappings (or the JID itself, when it already is
    /// a phone-number JID) provide one. The user part must be a
    /// plausible phone number (see [`is_plausible_phone_user`]):
    /// a system address on the phone-number server (the official
    /// account's `0`) is not a subscriber number, and formatting
    /// it would mint a fake number as the person's label.
    pub(in super::super) fn phone_for(&self, jid: &str) -> Option<String> {
        let bare = bare_jid(jid);
        let pn = if bare.ends_with("@lid") {
            self.lid_to_pn.get(&bare)?
        } else if bare.ends_with("@s.whatsapp.net") {
            &bare
        } else {
            return None;
        };
        let user = user_part(pn);
        is_plausible_phone_user(&user).then(|| format!("+{user}"))
    }
}

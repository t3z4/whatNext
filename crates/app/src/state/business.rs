//! Own business profile form state.

use super::*;

/// What the label checklist popup is tagging: a whole chat
/// or one message in a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelPickerTarget {
    /// A chat, by app chat id.
    Chat(u64),
    /// One message: (chat id, message id).
    #[allow(dead_code)]
    Message(u64, u64),
}

/// One day's row in the own business profile editor: the
/// wire day name and mode verbatim, and the open and close
/// times as `HH:MM` text (used only by `specific_hours`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnBusinessDayForm {
    pub(crate) day: String,
    pub(crate) mode: String,
    pub(crate) open: String,
    pub(crate) close: String,
}

/// One category row in the own business profile editor:
/// the profile's own category, kept or removed. New
/// categories cannot be added: the protocol offers no
/// category directory to a linked device (see the update
/// type's docs), so the form only carries the ones the
/// profile already has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnBusinessCategoryForm {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) keep: bool,
}

/// One field of the own business profile, for the
/// per-field edit rhythm: the summary shows every field
/// read-only with its own pencil, and committing one field
/// sends only that field's delta. The business name is the
/// account name, edited here through the push-name path
/// (`UpdateOwnProfile`); it never rides the business
/// profile delta, which carries no name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnBusinessField {
    Name,
    Description,
    Email,
    Address,
    Websites,
    Categories,
    Hours,
}

/// The own business profile editor's draft: every field
/// the `UpdateOwnBusinessProfile` delta can carry, seeded
/// from the fetched own profile, plus the business name,
/// seeded from the account name and saved through the
/// push-name path instead of the business delta. The
/// contract profile has no business name field; the
/// business's display name is the account name, and this
/// draft carries it so the section can edit it first, the
/// way the native business info panel lists the name
/// first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnBusinessForm {
    /// The business name (the account name).
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) email: String,
    pub(crate) address: String,
    /// Website boxes, one entry per box (two at most, the
    /// native cap). A trailing empty entry is a box the
    /// add-another line just opened: it lives in the draft
    /// itself, so it survives the next frame instead of
    /// being rebuilt away from a joined string.
    pub(crate) websites: Vec<String>,
    pub(crate) timezone: String,
    /// Free-text note under the hours (update-only: the
    /// profile read carries no note, so it starts empty).
    pub(crate) hours_note: String,
    pub(crate) categories: Vec<OwnBusinessCategoryForm>,
    pub(crate) days: Vec<OwnBusinessDayForm>,
}

/// Why a field's draft was refused before anything was
/// sent, so the editor words the actual field's problem
/// instead of blaming the hours for every refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnBusinessInvalid {
    Hours,
    Email,
    Websites,
}

/// Formats minutes past midnight as `HH:MM`.
fn minutes_to_hhmm(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Parses an `HH:MM` field into minutes past midnight.
/// Digits only, one or two per side: a signed, spaced or
/// worded time is refused, not reinterpreted. `24:00`
/// parses to 1440 and is only a valid close (the caller
/// bounds each side).
fn hhmm_to_minutes(text: &str) -> Option<u32> {
    let (h, m) = text.trim().split_once(':')?;
    let digits = |part: &str| {
        (!part.is_empty() && part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    let (h, m) = (digits(h)?, digits(m)?);
    if h > 24 || m > 59 || (h == 24 && m != 0) {
        return None;
    }
    Some(h * 60 + m)
}

/// Whether an email draft is one plain address, the same
/// rule the profile dock uses before handing an address
/// to the OS: no parameters, no second recipient, no
/// whitespace or control characters.
fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let plain = |part: &str, extra: &[char]| {
        !part.is_empty()
            && part.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '.' | '-' | '_' | '+' | '%')
                    || extra.contains(&c)
            })
    };
    plain(local, &['\''])
        && plain(domain, &[])
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains("..")
}

/// Whether a website draft is one plain web address:
/// http or https when a scheme is stated, a dotted host,
/// and no whitespace or control characters anywhere.
fn valid_website(site: &str) -> bool {
    if site.is_empty() || site.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = match site.split_once("://") {
        Some((scheme, rest)) => {
            if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
                return false;
            }
            rest
        }
        None => site,
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    host.contains('.')
        && host
            .split('.')
            .all(|label| !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-'))
}

impl OwnBusinessForm {
    /// Seeds the draft from one fetched own profile and
    /// the account name (the business name).
    pub(crate) fn seed(profile: &backend::LiveBusinessProfile, account_name: &str) -> Self {
        Self {
            name: account_name.to_owned(),
            description: profile.description.clone(),
            email: profile.email.clone().unwrap_or_default(),
            address: profile.address.clone().unwrap_or_default(),
            // Seed at most the native two boxes; a profile
            // carrying more keeps the rest server-side and
            // the commit re-appends them (see
            // `fill_field_update`), so the cap never drops
            // data the panel cannot show. An empty profile
            // seeds one empty box, the native first box.
            websites: if profile.websites.is_empty() {
                vec![String::new()]
            } else {
                profile.websites.iter().take(2).cloned().collect()
            },
            timezone: profile.hours_timezone.clone().unwrap_or_default(),
            hours_note: String::new(),
            categories: profile
                .categories
                .iter()
                .map(|c| OwnBusinessCategoryForm {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    keep: true,
                })
                .collect(),
            days: if profile.hours.is_empty() {
                // No stated hours: seed the week as closed
                // rows so the user can state hours for the
                // first time. `build_update` treats an
                // all-closed seeded week against an empty
                // profile as unchanged, so the rows alone
                // never send an hours delta.
                ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
                    .iter()
                    .map(|day| OwnBusinessDayForm {
                        day: (*day).to_owned(),
                        mode: "closed".to_owned(),
                        open: String::new(),
                        close: String::new(),
                    })
                    .collect()
            } else {
                profile
                    .hours
                    .iter()
                    .map(|d| OwnBusinessDayForm {
                        day: d.day.clone(),
                        mode: d.mode.clone(),
                        open: d
                            .open_minutes
                            .filter(|m| *m < 1440)
                            .map_or_else(String::new, minutes_to_hhmm),
                        close: d
                            .close_minutes
                            .filter(|m| *m <= 1440)
                            .map_or_else(String::new, minutes_to_hhmm),
                    })
                    .collect()
            },
        }
    }

    /// Opens another website box, the add-another line's
    /// action: pushes one empty box while fewer than the
    /// native two boxes exist. Returns whether a box was
    /// added. The empty box is draft state, so the next
    /// frame paints it again (the regression this guards:
    /// rebuilding the boxes from a joined string dropped
    /// the trailing empty line and the box vanished).
    pub(crate) fn add_website_box(&mut self) -> bool {
        if self.websites.len() >= 2 {
            return false;
        }
        self.websites.push(String::new());
        true
    }

    /// Builds the save delta against the fetched profile:
    /// only the fields the draft actually changed are set,
    /// so a save can never clear a field the form did not
    /// touch. `Ok(None)` means nothing changed. An `Err`
    /// names the field whose draft is not sendable; the
    /// caller words that for the user.
    #[allow(dead_code)]
    pub(crate) fn build_update(
        &self,
        profile: &backend::LiveBusinessProfile,
    ) -> Result<Option<backend::LiveBusinessProfileUpdate>, OwnBusinessInvalid> {
        let mut update = backend::LiveBusinessProfileUpdate::default();
        for field in [
            OwnBusinessField::Description,
            OwnBusinessField::Address,
            OwnBusinessField::Hours,
            OwnBusinessField::Categories,
            OwnBusinessField::Websites,
            OwnBusinessField::Email,
        ] {
            self.fill_field_update(field, profile, &mut update)?;
        }
        if update == backend::LiveBusinessProfileUpdate::default() {
            Ok(None)
        } else {
            Ok(Some(update))
        }
    }

    /// Builds the delta for one field only, for the
    /// per-field edit rhythm: committing one field sends
    /// exactly that field's change, and the rest of the
    /// profile stays untouched. Same `Ok(None)` / `Err`
    /// contract as [`build_update`](Self::build_update).
    /// The name carries no business delta (it travels on
    /// `UpdateOwnProfile`): `Ok(None)` for it always.
    pub(crate) fn build_field_update(
        &self,
        field: OwnBusinessField,
        profile: &backend::LiveBusinessProfile,
    ) -> Result<Option<backend::LiveBusinessProfileUpdate>, OwnBusinessInvalid> {
        let mut update = backend::LiveBusinessProfileUpdate::default();
        self.fill_field_update(field, profile, &mut update)?;
        if update == backend::LiveBusinessProfileUpdate::default() {
            Ok(None)
        } else {
            Ok(Some(update))
        }
    }

    /// The business name's delta against the account
    /// name, for the push-name save: `Ok(None)` when the
    /// draft names the account as it already is,
    /// `Ok(Some(name))` with the trimmed new name when it
    /// changed, `Err(())` when the draft is empty or all
    /// whitespace (WhatsApp requires a name; the caller
    /// words that for the user).
    pub(crate) fn name_delta(&self, current_name: &str) -> Result<Option<String>, ()> {
        let new = self.name.trim();
        if new.is_empty() {
            return Err(());
        }
        if new == current_name.trim() {
            Ok(None)
        } else {
            Ok(Some(new.to_owned()))
        }
    }

    /// Fills `update` with one field's delta against the
    /// fetched profile, leaving the other fields alone.
    /// Returns an `Err` naming the field when its draft
    /// is not sendable.
    fn fill_field_update(
        &self,
        field: OwnBusinessField,
        profile: &backend::LiveBusinessProfile,
        update: &mut backend::LiveBusinessProfileUpdate,
    ) -> Result<(), OwnBusinessInvalid> {
        match field {
            OwnBusinessField::Name => {
                // The name travels on UpdateOwnProfile, never
                // the business delta: nothing to fill here.
            }
            OwnBusinessField::Description => {
                update.description =
                    text_delta(&self.description, Some(profile.description.as_str()));
            }
            OwnBusinessField::Email => {
                let email = self.email.trim();
                if !email.is_empty() && !valid_email(email) {
                    return Err(OwnBusinessInvalid::Email);
                }
                update.email = text_delta(&self.email, profile.email.as_deref());
            }
            OwnBusinessField::Address => {
                update.address = text_delta(&self.address, profile.address.as_deref());
            }
            OwnBusinessField::Websites => {
                let mut websites: Vec<String> = Vec::new();
                for site in self.websites.iter().map(|site| site.trim()).filter(|s| !s.is_empty())
                {
                    if !valid_website(site) {
                        return Err(OwnBusinessInvalid::Websites);
                    }
                    // The same site in both boxes is one
                    // link, stated once.
                    if !websites.iter().any(|w| w.eq_ignore_ascii_case(site)) {
                        websites.push(site.to_owned());
                    }
                    if websites.len() == 2 {
                        break;
                    }
                }
                // A profile carrying more than the native
                // two sites keeps the extras: the panel
                // shows two boxes, and committing them must
                // not silently drop what it cannot show.
                websites.extend(profile.websites.iter().skip(2).cloned());
                if websites != profile.websites {
                    update.websites = Some(websites);
                }
            }
            OwnBusinessField::Categories => {
                // At most the native three categories commit
                // from the editor; a profile carrying more
                // keeps the extras (re-appended below), so
                // the cap never drops data the panel cannot
                // show.
                let mut kept: Vec<String> = self
                    .categories
                    .iter()
                    .filter(|c| c.keep)
                    .map(|c| c.id.clone())
                    .take(3)
                    .collect();
                for extra in profile.categories.iter().skip(3) {
                    if !kept.contains(&extra.id) {
                        kept.push(extra.id.clone());
                    }
                }
                let current_ids: Vec<String> =
                    profile.categories.iter().map(|c| c.id.clone()).collect();
                if kept != current_ids {
                    update.categories = Some(kept);
                }
            }
            OwnBusinessField::Hours => {
                update.hours = self.build_hours_update(profile)?;
            }
        }
        Ok(())
    }

    /// Builds the hours half of a delta against the fetched
    /// profile: `None` when neither the days, the timezone
    /// nor the note changed (an all-closed seeded week
    /// against an empty profile counts as unchanged, so
    /// the rows alone never send an hours delta).
    /// An `Err` means a `specific_hours` day carries a
    /// time that is not a usable `HH:MM` interval.
    fn build_hours_update(
        &self,
        profile: &backend::LiveBusinessProfile,
    ) -> Result<Option<backend::LiveBusinessHoursUpdate>, OwnBusinessInvalid> {
        let mut days = Vec::with_capacity(self.days.len());
        for day in &self.days {
            let (open, close) = if day.mode == "specific_hours" {
                let open = hhmm_to_minutes(&day.open).ok_or(OwnBusinessInvalid::Hours)?;
                let close = hhmm_to_minutes(&day.close).ok_or(OwnBusinessInvalid::Hours)?;
                // The open sits inside the day, the close
                // at or before midnight (24:00), and an
                // equal pair is not an interval: a 24 hour
                // day is the open_24h mode, not 09:00-09:00.
                if open >= 1440 || close > 1440 || open == close {
                    return Err(OwnBusinessInvalid::Hours);
                }
                (Some(open), Some(close))
            } else {
                (None, None)
            };
            days.push(backend::LiveBusinessDayHours {
                day: day.day.clone(),
                mode: day.mode.clone(),
                open_minutes: open,
                close_minutes: close,
            });
        }
        let timezone = {
            let tz = self.timezone.trim();
            if tz.is_empty() {
                None
            } else {
                Some(tz.to_owned())
            }
        };
        let days_changed = days != profile.hours
            && !(profile.hours.is_empty() && days.iter().all(|d| d.mode == "closed"));
        if days_changed || timezone != profile.hours_timezone || !self.hours_note.trim().is_empty()
        {
            Ok(Some(backend::LiveBusinessHoursUpdate {
                timezone,
                note: {
                    let note = self.hours_note.trim();
                    if note.is_empty() {
                        None
                    } else {
                        Some(note.to_owned())
                    }
                },
                days,
            }))
        } else {
            Ok(None)
        }
    }
}

/// One text field's delta against the fetched value:
/// `None` when unchanged, `Some(None)` when cleared,
/// `Some(Some(text))` when set. A blank draft reads as
/// cleared, matching the form's empty-means-absent rule.
fn text_delta(form: &str, current: Option<&str>) -> Option<Option<String>> {
    let form = form.trim();
    let form_opt = if form.is_empty() { None } else { Some(form.to_owned()) };
    if form_opt.as_deref() == current {
        None
    } else {
        Some(form_opt)
    }
}

/// Which own business surface the QA hook stages
/// (--own-business-editor): the opening-hours editor, the
/// categories editor scrolled into view, or the closed
/// section scrolled to its foot (week list, category
/// chips, Links, Contact information).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnBusinessQa {
    Hours,
    Categories,
    BelowFold,
}

/// Business state (parity P10): synced labels and quick
/// replies, business profiles and catalogs, and the editors
/// over them. Live data arrives through the backend's sync
/// events and typed fetch answers; the archive tables are
/// the launch seed and the write-through target.
pub(crate) struct BusinessState {
    /// QA hook (--catalog): stage the catalog sub-view open
    /// for the selected chat's business (screenshots only).
    pub(crate) catalog_qa_open: bool,
    /// Synced label definitions, in arrival order (the
    /// surfaces sort by name).
    pub(crate) labels: Vec<backend::LiveLabel>,
    /// Label ids deleted this session whose definition
    /// has not returned: an association report naming one
    /// is a stale echo from before the deletion, and
    /// re-applying it would leave an association no
    /// surface can remove.
    pub(crate) deleted_label_ids: std::collections::HashSet<String>,
    /// Chat JID -> label ids on that chat.
    pub(crate) chat_labels: std::collections::HashMap<String, std::collections::HashSet<String>>,
    /// (chat JID, protocol message id) -> label ids on that
    /// message.
    pub(crate) message_labels:
        std::collections::HashMap<(String, String), std::collections::HashSet<String>>,
    /// Synced quick replies, in arrival order.
    pub(crate) quick_replies: Vec<backend::LiveQuickReply>,
    /// The chat list's active label filter (a label id).
    pub(crate) label_filter: Option<String>,
    /// The lists intro dialog (native WA Lists onboarding)
    /// is open: shown by the filter dropdown's new-list
    /// door while no lists exist yet.
    pub(crate) lists_intro_open: bool,
    /// The lists create draft while its page (or the
    /// member picker over it) replaces the chat list.
    pub(crate) lists_create: Option<ListsCreateDraft>,
    /// Label saves in flight: label id -> the definition
    /// before the save (rollback snapshot).
    pub(crate) pending_label_saves: std::collections::HashMap<String, Option<backend::LiveLabel>>,
    /// Chat-label toggles in flight: (label id, chat JID)
    /// -> whether the chat carried the label before.
    pub(crate) pending_chat_labels: std::collections::HashMap<(String, String), bool>,
    /// Message-label toggles in flight: (label id, chat JID,
    /// message id) -> whether the message carried it before.
    pub(crate) pending_message_labels: std::collections::HashMap<(String, String, String), bool>,
    /// Quick reply saves in flight: id -> the reply before
    /// the save (rollback snapshot).
    pub(crate) pending_quick_saves:
        std::collections::HashMap<String, Option<backend::LiveQuickReply>>,
    /// The label checklist popup's target, when open.
    pub(crate) label_picker: Option<LabelPickerTarget>,
    /// Where the label checklist menu hangs: the pointer
    /// position captured on its first frame (the menu row
    /// that opened it), cleared when it closes.
    pub(crate) label_picker_anchor: Option<(f32, f32)>,
    /// The label editor's draft, when open.
    pub(crate) label_editor: Option<LabelForm>,
    /// The label editor's inline failure.
    pub(crate) label_editor_error: Option<String>,
    /// Whether the label editor's inline failure came from
    /// the backend (true) rather than local validation
    /// (false); only backend failures offer the error
    /// report actions.
    pub(crate) label_editor_error_reportable: bool,
    /// Business profiles by chat JID, once fetched (`Some`
    /// key with a `None` value is a fetched non-business).
    pub(crate) profiles: std::collections::HashMap<String, Option<backend::LiveBusinessProfile>>,
    /// Profile fetch failures by chat JID, in user words.
    pub(crate) profiles_failed: std::collections::HashMap<String, String>,
    /// Profile fetches in flight, by chat JID.
    pub(crate) profile_fetching: std::collections::HashSet<String>,
    /// Chats whose unknown-business safety card the user
    /// dismissed with its keep action this session, by chat
    /// id. Session-only: the card's other exits (a reply, a
    /// saved contact, a block) are data and need no latch.
    pub(crate) safety_card_dismissed: std::collections::HashSet<u64>,
    /// Catalogs by business JID.
    pub(crate) catalogs: std::collections::HashMap<String, CatalogState>,
    /// Product images by URL.
    pub(crate) product_images: ProductImageMap,
    /// The JID whose catalog the profile dock is showing
    /// instead of the profile sections.
    pub(crate) catalog_open_for: Option<String>,
    /// The open product detail inside the catalog: the
    /// product whose row was clicked, shown instead of the
    /// catalog list until its back row returns.
    pub(crate) product_detail: Option<crate::state::ProductDetail>,
    /// QA hook (--product-detail): stage the first
    /// catalog product's detail open once the catalog lands
    /// (screenshots only).
    pub(crate) product_detail_qa_open: bool,
    /// The open order details dialog.
    pub(crate) order_dialog: Option<OrderDialog>,
    /// The account's own business profile: outer `None`
    /// until fetched, inner `None` for a non-business
    /// account.
    pub(crate) own_profile: Option<Option<backend::LiveBusinessProfile>>,
    /// The own profile fetch's failure, in user words.
    pub(crate) own_profile_failed: Option<String>,
    /// An own profile fetch is in flight.
    pub(crate) own_profile_fetching: bool,
    /// The own business profile editor's draft, while the
    /// editor is open in the Edit profile panel.
    pub(crate) own_editor: Option<OwnBusinessForm>,
    /// An own business profile save is in flight.
    pub(crate) own_saving: bool,
    /// Whether the in-flight own business save is a
    /// business-name save (on `UpdateOwnProfile`, not the
    /// business delta): its landing is the account
    /// read-back, not the business saved event, so the
    /// landing has to know which save to close.
    pub(crate) own_name_saving: bool,
    /// The own business profile save's failure, in user
    /// words, shown inside the editor.
    pub(crate) own_save_failed: Option<String>,
    /// The business category directory, once fetched
    /// (`None` until a fetch lands): the pickable id and
    /// name pairs the own business editor's category picker
    /// offers, fetched on demand when the picker opens.
    pub(crate) business_categories: Option<Vec<backend::LiveBusinessCategory>>,
    /// A category directory fetch is in flight.
    pub(crate) business_categories_fetching: bool,
    /// The category directory fetch's failure, in user
    /// words (`None` when the last fetch landed or none
    /// has run).
    pub(crate) business_categories_failed: Option<String>,
    /// QA hook (--own-business-editor [hours|categories|
    /// below-fold]): stage that business surface once the
    /// own profile lands (screenshots only).
    pub(crate) own_editor_qa_open: Option<OwnBusinessQa>,
    /// Per-session counter for generated label and quick
    /// reply ids.
    pub(crate) id_counter: u64,
}

impl BusinessState {
    pub(crate) fn new() -> Self {
        Self {
            catalog_qa_open: false,
            labels: Vec::new(),
            deleted_label_ids: std::collections::HashSet::new(),
            chat_labels: std::collections::HashMap::new(),
            message_labels: std::collections::HashMap::new(),
            quick_replies: Vec::new(),
            label_filter: None,
            lists_intro_open: false,
            lists_create: None,
            pending_label_saves: std::collections::HashMap::new(),
            pending_chat_labels: std::collections::HashMap::new(),
            pending_message_labels: std::collections::HashMap::new(),
            pending_quick_saves: std::collections::HashMap::new(),
            label_picker: None,
            label_picker_anchor: None,
            label_editor: None,
            label_editor_error: None,
            label_editor_error_reportable: false,
            profiles: std::collections::HashMap::new(),
            profiles_failed: std::collections::HashMap::new(),
            profile_fetching: std::collections::HashSet::new(),
            safety_card_dismissed: std::collections::HashSet::new(),
            catalogs: std::collections::HashMap::new(),
            product_images: ProductImageMap::new(),
            catalog_open_for: None,
            product_detail: None,
            product_detail_qa_open: false,
            order_dialog: None,
            own_profile: None,
            own_profile_failed: None,
            own_profile_fetching: false,
            own_editor: None,
            own_saving: false,
            own_name_saving: false,
            own_save_failed: None,
            business_categories: None,
            business_categories_fetching: false,
            business_categories_failed: None,
            own_editor_qa_open: None,
            id_counter: 0,
        }
    }
}

#[cfg(test)]
mod own_business_form_tests {
    use super::*;

    fn an_own_profile() -> backend::LiveBusinessProfile {
        backend::LiveBusinessProfile {
            description: "The account's own shop.".to_owned(),
            email: Some("shop@example.com".to_owned()),
            websites: vec!["https://shop.example".to_owned()],
            categories: vec![
                backend::LiveBusinessCategory { id: "cat-cafe".into(), name: "Cafe".into() },
                backend::LiveBusinessCategory { id: "cat-bakery".into(), name: "Bakery".into() },
            ],
            address: Some("Jl. Kopi No. 8".to_owned()),
            hours_timezone: Some("Asia/Makassar".to_owned()),
            hours: Vec::new(),
        }
    }

    /// The add-another line opens a second website box
    /// that stays open: the empty box is draft state, so
    /// repainting the editor (which used to rebuild the
    /// boxes from a joined string and drop the trailing
    /// empty line) keeps both boxes, a third never opens,
    /// and committing with the second box still empty
    /// sends nothing.
    #[test]
    fn own_business_second_website_box_survives_and_commits() {
        let profile = an_own_profile();
        let mut form = OwnBusinessForm::seed(&profile, "Shop Owner");
        assert_eq!(form.websites.len(), 1, "one site seeds one box");
        assert!(form.add_website_box(), "the add-another line opens a second box");
        assert_eq!(
            form.websites,
            vec!["https://shop.example".to_owned(), String::new()],
            "the empty second box is draft state across frames"
        );
        assert!(!form.add_website_box(), "the native cap is two boxes");
        assert_eq!(
            form.build_field_update(OwnBusinessField::Websites, &profile),
            Ok(None),
            "an untouched empty second box commits nothing"
        );
        form.websites[1] = "https://second.example".to_owned();
        let update = form
            .build_field_update(OwnBusinessField::Websites, &profile)
            .expect("valid hours")
            .expect("a delta");
        assert_eq!(
            update.websites,
            Some(vec!["https://shop.example".to_owned(), "https://second.example".to_owned()]),
            "both boxes commit in order"
        );
    }

    /// The native caps never drop data the panel cannot
    /// show: a profile with more than two websites or
    /// three categories seeds only the shown boxes, an
    /// untouched commit sends nothing, and an edit keeps
    /// the overflow entries in the replacement list.
    #[test]
    fn own_business_caps_preserve_overflow_data() {
        let mut profile = an_own_profile();
        profile.websites = vec![
            "https://one.example".to_owned(),
            "https://two.example".to_owned(),
            "https://three.example".to_owned(),
        ];
        profile.categories = ["cat-a", "cat-b", "cat-c", "cat-d"]
            .iter()
            .map(|id| backend::LiveBusinessCategory {
                id: (*id).to_owned(),
                name: (*id).to_owned(),
            })
            .collect();
        let mut form = OwnBusinessForm::seed(&profile, "Shop Owner");
        assert_eq!(form.websites.len(), 2, "only the native two boxes seed");
        assert_eq!(
            form.build_field_update(OwnBusinessField::Websites, &profile),
            Ok(None),
            "an untouched capped commit drops nothing"
        );
        assert_eq!(
            form.build_field_update(OwnBusinessField::Categories, &profile),
            Ok(None),
            "an untouched capped category commit drops nothing"
        );
        form.websites[0] = "https://new.example".to_owned();
        let update = form
            .build_field_update(OwnBusinessField::Websites, &profile)
            .expect("valid hours")
            .expect("a delta");
        assert_eq!(
            update.websites,
            Some(vec![
                "https://new.example".to_owned(),
                "https://two.example".to_owned(),
                "https://three.example".to_owned()
            ]),
            "the overflow website survives the edit"
        );
        form.categories[0].keep = false;
        let update = form
            .build_field_update(OwnBusinessField::Categories, &profile)
            .expect("valid hours")
            .expect("a delta");
        assert_eq!(
            update.categories,
            Some(vec!["cat-b".to_owned(), "cat-c".to_owned(), "cat-d".to_owned()]),
            "removing a shown category promotes the overflow one"
        );
    }

    /// The business name's delta is a push-name delta:
    /// unchanged sends nothing, a new name sends the
    /// trimmed name, and an empty draft is refused before
    /// anything is sent.
    #[test]
    fn own_business_name_delta() {
        let profile = an_own_profile();
        let mut form = OwnBusinessForm::seed(&profile, "Shop Owner");
        assert_eq!(form.name_delta("Shop Owner"), Ok(None), "an unchanged name sends nothing");
        form.name = "  Roast House  ".to_owned();
        assert_eq!(
            form.name_delta("Shop Owner"),
            Ok(Some("Roast House".to_owned())),
            "a changed name sends trimmed"
        );
        form.name = "   ".to_owned();
        assert_eq!(form.name_delta("Shop Owner"), Err(()), "an empty name is refused");
        // The name never rides the business delta, changed
        // or not: the profile update carries no name.
        assert_eq!(
            form.build_field_update(OwnBusinessField::Name, &profile),
            Ok(None),
            "the name carries no business delta"
        );
    }
    /// Bad contact drafts are refused in the editor with
    /// the field named, a duplicated website commits once,
    /// and a midnight close (24:00) is a real interval
    /// while an equal open and close is not.
    #[test]
    fn own_business_contact_and_hours_validation() {
        let profile = an_own_profile();
        let mut form = OwnBusinessForm::seed(&profile, "Shop Owner");
        form.email = "shop@example.com, other@example.com".to_owned();
        assert_eq!(
            form.build_field_update(OwnBusinessField::Email, &profile),
            Err(OwnBusinessInvalid::Email)
        );
        form.websites = vec!["file:///etc/passwd".to_owned()];
        assert_eq!(
            form.build_field_update(OwnBusinessField::Websites, &profile),
            Err(OwnBusinessInvalid::Websites)
        );
        form.websites = vec!["example.com".to_owned(), "EXAMPLE.com".to_owned()];
        let update = form
            .build_field_update(OwnBusinessField::Websites, &profile)
            .expect("valid website")
            .expect("a delta");
        assert_eq!(update.websites, Some(vec!["example.com".to_owned()]));
        form.days = vec![OwnBusinessDayForm {
            day: "mon".to_owned(),
            mode: "specific_hours".to_owned(),
            open: "09:00".to_owned(),
            close: "24:00".to_owned(),
        }];
        let update = form
            .build_field_update(OwnBusinessField::Hours, &profile)
            .expect("midnight close")
            .expect("a delta");
        assert_eq!(update.hours.expect("hours").days[0].close_minutes, Some(1440));
        form.days[0].close = "09:00".to_owned();
        assert_eq!(
            form.build_field_update(OwnBusinessField::Hours, &profile),
            Err(OwnBusinessInvalid::Hours),
            "an equal pair is not a 24 hour day"
        );
        form.days[0].close = "+17:00".to_owned();
        assert_eq!(
            form.build_field_update(OwnBusinessField::Hours, &profile),
            Err(OwnBusinessInvalid::Hours)
        );
    }

}

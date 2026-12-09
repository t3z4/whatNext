//! The business surfaces inside the contact profile dock
//! (parity P10, rows 130): the fetched business profile as a
//! dock section, and the catalog as a dock sub-view that
//! takes the body over the way the gallery does.
//!
//! Both are free functions over the business state: the dock
//! draws inside a scroll closure that cannot call `&mut App`
//! methods, so fetches leave as commands the dock sends when
//! the draw is done.

use super::dock::{dock_prose, dock_row, dock_separator};
use crate::icons::Icon;
use crate::state::{BusinessState, ProductImageState};
use crate::theme::{rgb, SP_1, SP_2, SP_3, SP_4};
use crate::tokens::{profile, TEXT_BODY2, TEXT_CAPTION};
use backend::{BackendCommand, LiveBusinessProfile, LiveProduct};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

/// Starts a product image fetch when the URL has none yet.
fn ensure_image(business: &mut BusinessState, commands: &mut Vec<BackendCommand>, url: &str) {
    if url.is_empty() || business.product_images.contains_key(url) {
        return;
    }
    business.product_images.insert(url.to_owned(), ProductImageState::Loading);
    commands.push(BackendCommand::FetchProductImage { url: url.to_owned() });
}

/// Lays text out the way the bubble module does.
fn layout_text(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    wrap: f32,
) -> std::sync::Arc<egui::Galley> {
    ui.ctx().fonts_mut(|f| f.layout(text.to_owned(), font, color, wrap))
}

/// The wire day name's locale key, or `None` for a day
/// name this client does not know: an unknown day must
/// never be relabelled Sunday.
fn day_key(day: &str) -> Option<&'static str> {
    Some(match day {
        "mon" => "business.day_mon",
        "tue" => "business.day_tue",
        "wed" => "business.day_wed",
        "thu" => "business.day_thu",
        "fri" => "business.day_fri",
        "sat" => "business.day_sat",
        "sun" => "business.day_sun",
        _ => return None,
    })
}

/// Sunday-first position of a wire day name, for the week
/// list's order; unknown names sort after the week.
fn day_order(day: &str) -> usize {
    ["sun", "mon", "tue", "wed", "thu", "fri", "sat"].iter().position(|d| *d == day).unwrap_or(7)
}

/// A specific-hours interval the wire can actually mean:
/// both ends present, the open inside the day, the close
/// at or before midnight, and the two ends different (an
/// equal pair is not a 24 hour day; that is `open_24h`).
/// A close before the open is the overnight form.
fn valid_interval(day: &backend::LiveBusinessDayHours) -> Option<(u32, u32)> {
    let (open, close) = (day.open_minutes?, day.close_minutes?);
    (open < 1440 && close <= 1440 && open != close).then_some((open, close))
}

/// One day's hours as display text: the mode word, or the
/// open and close times for specific hours.
fn day_hours_text(day: &backend::LiveBusinessDayHours) -> String {
    match day.mode.as_str() {
        "open_24h" => crate::i18n::t("business.open_24h"),
        "appointment_only" => crate::i18n::t("business.appointment_only"),
        "specific_hours" => {
            let fmt = |mins: u32| format!("{:02}:{:02}", mins / 60, mins % 60);
            match valid_interval(day) {
                Some((o, c)) => format!("{} - {}", fmt(o), fmt(c)),
                // Stated as specific hours but carrying no
                // usable interval: name the mode, never
                // invent a 24 hour day for it.
                None => crate::i18n::t("business.day_specific"),
            }
        }
        "closed" => crate::i18n::t("business.closed"),
        // A mode this client does not know reads verbatim,
        // the own editor's rule, instead of as Closed.
        other => other.to_owned(),
    }
}

/// The fetched business profile for `jid`, when the fetch
/// answered with one: the one existence test every business
/// surface in the dock shares.
pub(super) fn business_profile(business: &BusinessState, jid: &str) -> Option<LiveBusinessProfile> {
    business.profiles.get(jid).cloned().flatten()
}

/// Whether the business is open at `now_unix`, and the
/// one-line hours summary the native status row carries.
/// Computed from the profile's real hours in the profile's
/// own timezone (the device zone when the profile names
/// none or an unknown one). `None` when the profile states
/// no hours at all, in which case no status row is painted.
pub(super) fn open_status(profile: &LiveBusinessProfile, now_unix: i64) -> Option<(bool, String)> {
    // Only days this client can name count as stated
    // hours; a profile whose rows are all unreadable
    // paints no status row rather than a guessed one.
    let stated: Vec<&backend::LiveBusinessDayHours> =
        profile.hours.iter().filter(|d| day_key(&d.day).is_some()).collect();
    if stated.is_empty() {
        return None;
    }
    let zone = profile.hours_timezone.as_deref().and_then(tzdb::tz_by_name).or_else(tzdb::local_tz);
    let offset = zone
        .and_then(|z| z.find_local_time_type(now_unix).ok())
        .map_or(0, |local| i64::from(local.ut_offset()));
    let local = now_unix + offset;
    let day_index = local.div_euclid(86_400);
    let minute = (local.rem_euclid(86_400) / 60) as u32;
    // Day 0 of the unix epoch was a Thursday.
    const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
    let today_index = ((day_index.rem_euclid(7) + 4) % 7) as usize;
    let today = DAYS[today_index];
    let yesterday = DAYS[(today_index + 6) % 7];
    // Open around the clock only when every day of the
    // week states it; seven copies of one day do not.
    if DAYS.iter().all(|day| stated.iter().any(|d| d.day == *day && d.mode == "open_24h")) {
        return Some((true, crate::i18n::t("business.open_24h_short")));
    }
    let todays: Vec<&&backend::LiveBusinessDayHours> =
        stated.iter().filter(|d| d.day == today).collect();
    // The entry that makes the business open now, when
    // one does. An overnight interval belongs to the day
    // it opens: its evening part is today's row, its
    // after-midnight part is yesterday's row spilling
    // into today, and neither half may borrow the other
    // day's row.
    let mut open_entry: Option<&backend::LiveBusinessDayHours> = None;
    for day in &todays {
        let open = match day.mode.as_str() {
            "open_24h" => true,
            "specific_hours" => valid_interval(day).is_some_and(|(o, c)| {
                if c > o {
                    minute >= o && minute < c
                } else {
                    minute >= o
                }
            }),
            _ => false,
        };
        if open {
            open_entry = Some(day);
            break;
        }
    }
    if open_entry.is_none() {
        open_entry = stated.iter().copied().find(|day| {
            day.day == yesterday
                && day.mode == "specific_hours"
                && valid_interval(day).is_some_and(|(o, c)| c < o && minute < c)
        });
    }
    if let Some(entry) = open_entry {
        return Some((true, day_hours_text(entry)));
    }
    if todays.is_empty() {
        return Some((false, crate::i18n::t("business.closed")));
    }
    // Closed now: the summary names today's most specific
    // stated form, so a duplicate closed row cannot hide
    // the day's real hours behind it.
    let rank = |day: &backend::LiveBusinessDayHours| match day.mode.as_str() {
        "specific_hours" if valid_interval(day).is_some() => 0,
        "open_24h" => 1,
        "appointment_only" => 2,
        "specific_hours" => 3,
        "closed" => 4,
        _ => 5,
    };
    let summary = todays.iter().min_by_key(|day| rank(day)).expect("today stated");
    Some((false, day_hours_text(summary)))
}

/// What the business identity area's action circles ask
/// the panel to do after the draw.
#[derive(Default)]
pub(super) struct BusinessIdentityActions {
    /// The Share circle was clicked (the profile text is
    /// already on the clipboard; the panel posts its notice).
    pub share: bool,
    /// The Add circle was clicked: open the new-contact form
    /// prefilled with this contact, the app's add-contact
    /// path (its save sends the SaveContact command).
    pub add: bool,
}

/// The native identity lines under a business contact's
/// name: the category line, then the open line in the
/// accent colour when the business is open now, then the
/// two action circles the native identity area carries,
/// Add and Share side by side with their labels under
/// them.
pub(super) fn business_identity_lines(
    ui: &mut egui::Ui,
    t: Tokens,
    profile: &LiveBusinessProfile,
    share_text: &str,
) -> BusinessIdentityActions {
    let mut actions = BusinessIdentityActions::default();
    let names: Vec<&str> =
        profile.categories.iter().map(|c| c.name.trim()).filter(|name| !name.is_empty()).collect();
    if !names.is_empty() {
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(names.join(" • ")).size(TEXT_CAPTION).color(rgb(t.text_secondary)),
            );
        });
    }
    if let Some((open, summary)) = open_status(profile, crate::state::now_unix() as i64) {
        if open {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(summary).size(TEXT_CAPTION).color(rgb(t.accent)));
            });
        }
    }
    ui.add_space(SP_2);
    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            if identity_circle_button(ui, t, Icon::PersonAdd, "business.add", "business_add_circle")
            {
                actions.add = true;
            }
            ui.add_space(SP_4);
            if identity_circle_button(
                ui,
                t,
                Icon::Share,
                "business.share_profile",
                "business_share_circle",
            ) {
                ui.ctx().copy_text(share_text.to_owned());
                actions.share = true;
            }
        });
    });
    actions
}

/// One action circle of the business identity area: a
/// filled disc carrying its glyph with its label under it,
/// the native Add / Share controls. Returns true on the
/// click frame.
fn identity_circle_button(
    ui: &mut egui::Ui,
    t: Tokens,
    icon: Icon,
    label_key: &'static str,
    anim_id: &'static str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(64.0, 76.0), egui::Sense::click());
    let center = egui::pos2(rect.center().x, rect.top() + 26.0);
    let base = t.bg_panel_alt;
    let hov = crate::anim::hover_factor(ui, (anim_id,), resp.hovered());
    let fill =
        if hov > 0.001 { core::theme::mix(base, core::theme::hover_step(base), hov) } else { base };
    ui.painter().circle_filled(center, 26.0, rgb(fill));
    crate::icons::draw(ui.painter(), icon, center, 22.0, rgb(t.text_primary), rgb(fill));
    ui.painter().text(
        egui::pos2(rect.center().x, rect.top() + 66.0),
        egui::Align2::CENTER_CENTER,
        crate::i18n::t(label_key),
        egui::FontId::proportional(TEXT_CAPTION),
        rgb(t.text_primary),
    );
    let clicked = resp.clicked();
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

/// The business section of a contact profile, in its native
/// upper-panel form: the "This is a business account." line,
/// the open/closed status row computed from the real hours
/// (an expander: its chevron reveals the week's hours list
/// under the row), then description, the email and website
/// link lines, address, and the row that opens the catalog.
/// The Add and Share circles live in the identity area
/// above (see [`business_identity_lines`]), and the
/// category line lives there too, under the name. Drawn
/// only when the fetch answered with a profile; a contact
/// with no business profile gets no section at all.
pub(super) fn business_section(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    jid: &str,
    commands: &mut Vec<BackendCommand>,
) {
    let Some(profile) = business_profile(business, jid) else {
        if business.profile_fetching.contains(jid) {
            crate::widgets::loading_fields(ui, t, 3);
        } else if business.profiles_failed.contains_key(jid) && !business.profiles.contains_key(jid)
        {
            // The fetch failed: say so in place instead of
            // presenting the contact as a plain non-business
            // account. Closing and reopening the dock
            // re-asks (the failure latch clears then).
            dock_prose(ui, |ui| {
                ui.label(
                    RichText::new(crate::i18n::t("business.profile_failed"))
                        .size(profile::BODY_SIZE)
                        .color(rgb(t.text_secondary)),
                );
            });
        }
        return;
    };
    {
        // The native business marker line: the line at the
        // prose inset, the small info glyph at the right
        // edge.
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 42.0), egui::Sense::hover());
        ui.painter().text(
            egui::pos2(rect.left() + super::dock::DOCK_LABEL_X, rect.center().y),
            egui::Align2::LEFT_CENTER,
            crate::i18n::t("business.this_is_business"),
            crate::theme::medium(profile::ROW_SIZE),
            rgb(t.text_primary),
        );
        crate::icons::draw(
            ui.painter(),
            Icon::Info,
            egui::pos2(rect.right() - 14.0, rect.center().y),
            18.0,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        ui.add_space(SP_1);
        if let Some((open, summary)) = open_status(&profile, crate::state::now_unix() as i64) {
            let (label, color) = if open {
                (crate::i18n::t("business.open_now"), t.accent)
            } else {
                (crate::i18n::t("business.closed_now"), t.text_primary)
            };
            let expanded = hours_expanded(ui.ctx(), jid);
            let resp = super::dock::dock_info_row(
                ui,
                t,
                Some((Icon::Schedule, t.text_secondary)),
                &label,
                Some(&summary),
                None,
                color,
            );
            // The native status row is an expander: the
            // chevron at its right edge points down while
            // the week's hours are hidden and up while they
            // show under the row.
            crate::icons::draw(
                ui.painter(),
                hours_chevron(expanded),
                egui::pos2(resp.rect.right() - 14.0, resp.rect.center().y),
                crate::icons::SIZE_ROW,
                rgb(t.text_faint),
                rgb(t.bg_panel),
            );
            if resp.clicked() {
                toggle_hours_expanded(ui.ctx(), jid);
            }
            if expanded {
                hours_list(ui, t, &profile);
            }
        }
        dock_separator(ui, t);
        if !profile.description.trim().is_empty() {
            dock_prose(ui, |ui| {
                ui.label(
                    RichText::new(profile.description.trim())
                        .size(profile::ROW_SIZE)
                        .color(rgb(t.text_primary)),
                );
            });
            ui.add_space(SP_1);
        }
        if let Some(email) = profile.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
            match email_target(email) {
                Some(target) => link_line(ui, t, email, &target),
                None => info_line(ui, t, email),
            }
        }
        for site in profile.websites.iter().map(|site| site.trim()).filter(|s| !s.is_empty()) {
            match website_target(site) {
                Some(target) => link_line(ui, t, site, &target),
                None => info_line(ui, t, site),
            }
        }
        if let Some(address) = profile.address.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
            info_line(ui, t, address);
        }
        ui.add_space(SP_2);
        dock_separator(ui, t);
        if dock_row(
            ui,
            t,
            Some((Icon::Storefront, t.text_secondary)),
            &crate::i18n::t("business.view_catalog"),
            t.text_primary,
            true,
        )
        .clicked()
        {
            business.catalog_open_for = Some(jid.to_owned());
            let plan = business.catalogs.get(jid).map(|state| state.fetch_plan());
            let (fetch_catalog, fetch_collections) = match plan {
                None => (true, true),
                Some((catalog, collections)) => (catalog, collections),
            };
            if fetch_collections {
                if let Some(state) = business.catalogs.get_mut(jid) {
                    state.collections_loading = true;
                }
                commands.push(BackendCommand::FetchCollections { chat_jid: jid.to_owned() });
            }
            if fetch_catalog {
                // The first page's in-flight entry exists
                // from the ask: entries were
                // created only by the answer arms, so a
                // back-and-reopen before the answer asked
                // twice and the page landed twice.
                business.catalogs.entry(jid.to_owned()).or_insert_with(|| {
                    crate::state::CatalogState {
                        products: Vec::new(),
                        after: None,
                        loading: true,
                        failed: None,
                        collections: None,
                        collections_failed: None,
                        collections_loading: false,
                        landed: false,
                    }
                });
                commands
                    .push(BackendCommand::FetchCatalog { chat_jid: jid.to_owned(), after: None });
            }
        }
    }
}

/// The week's hours list the status row expands to: one
/// row per stated day, the day name on the label line and
/// its hours right-aligned. Only painted while the status
/// row is expanded (see [`hours_expanded`]).
fn hours_list(ui: &mut egui::Ui, t: Tokens, profile: &LiveBusinessProfile) {
    ui.add_space(SP_2);
    // Sunday first, the native week order, whatever order
    // the wire stated the rows in; a day name this client
    // cannot name is skipped, never relabelled.
    let mut days: Vec<&backend::LiveBusinessDayHours> =
        profile.hours.iter().filter(|d| day_key(&d.day).is_some()).collect();
    days.sort_by_key(|d| day_order(&d.day));
    for day in days {
        let Some(key) = day_key(&day.day) else { continue };
        ui.horizontal(|ui| {
            ui.add_space(super::dock::DOCK_LABEL_X);
            ui.label(
                RichText::new(crate::i18n::t(key)).size(TEXT_CAPTION).color(rgb(t.text_secondary)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(SP_3);
                ui.label(
                    RichText::new(day_hours_text(day))
                        .size(TEXT_CAPTION)
                        .color(rgb(t.text_primary)),
                );
            });
        });
    }
}

/// The data key for one business's hours expansion. The
/// expansion is view state, not app state: it lives in the
/// frame data under the business's own id, the way the
/// composer keeps its per-frame marks there.
fn hours_expanded_id(jid: &str) -> egui::Id {
    egui::Id::unique(("business_hours_expanded", jid))
}

/// Whether the hours list under `jid`'s status row is
/// expanded. Collapsed is the default, chosen from the
/// native form: the status row itself already carries
/// today's state ("Open now" plus today's hours), so the
/// week's list is revealed on demand, not stacked open.
pub(super) fn hours_expanded(ctx: &egui::Context, jid: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(hours_expanded_id(jid))).unwrap_or(false)
}

/// Flips `jid`'s hours expansion: the status row's click.
pub(super) fn toggle_hours_expanded(ctx: &egui::Context, jid: &str) {
    let next = !hours_expanded(ctx, jid);
    ctx.data_mut(|d| d.insert_temp(hours_expanded_id(jid), next));
}

/// The status row's chevron for an expansion state: down
/// while the hours are hidden, up while they show, the
/// expand_more / expand_less pair of the native rows.
pub(super) fn hours_chevron(expanded: bool) -> Icon {
    if expanded {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    }
}

/// A secondary info line inside the business section.
fn info_line(ui: &mut egui::Ui, t: Tokens, text: &str) {
    dock_prose(ui, |ui| {
        ui.label(RichText::new(text).size(TEXT_CAPTION).color(rgb(t.text_secondary)));
    });
}

/// The OS target for one business website value, or None
/// when the value names a scheme this surface will not
/// hand to the OS. Only http and https open; a scheme-less
/// value takes https. A business profile is remote data:
/// a file: or custom scheme in it must not reach whatever
/// local handler claims it from a single click (the chat
/// link opener enforces the same policy). A refused value
/// renders as plain text instead of a link.
pub(super) fn website_target(site: &str) -> Option<String> {
    // Whitespace or control characters anywhere refuse the
    // value outright: an OS handler that trims or splits on
    // them could open a different target than the one shown.
    if site.is_empty() || site.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    if let Some((scheme, _)) = site.split_once("://") {
        if matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
            Some(site.to_owned())
        } else {
            None
        }
    } else {
        Some(format!("https://{site}"))
    }
}

/// The OS target for one business email value, or None
/// when the value is not a single plain address. The
/// profile is remote data: an address carrying mailto
/// parameters (`?subject=`, `&body=`, a second recipient
/// after a comma) or whitespace and control characters
/// must not smuggle a prefilled message past the click.
/// A refused value renders as plain text instead of a link.
pub(super) fn email_target(email: &str) -> Option<String> {
    let (local, domain) = email.split_once('@')?;
    let plain = |part: &str, extra: &[char]| {
        !part.is_empty()
            && part.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '.' | '-' | '_' | '+' | '%')
                    || extra.contains(&c)
            })
    };
    // An apostrophe is a plain local-part character
    // (o'connor@example.com) and carries no mailto meaning.
    if !plain(local, &['\'']) || !plain(domain, &[]) || !domain.contains('.') {
        return None;
    }
    Some(format!("mailto:{email}"))
}

/// One contact link line of the business section: the email
/// or website in the native green link style at the prose
/// inset, opening its target with the OS handler the way
/// chat links open. The open runs in the background: the
/// synchronous opener can block on a slow handler, which
/// would freeze the draw that called it.
fn link_line(ui: &mut egui::Ui, t: Tokens, text: &str, target: &str) {
    dock_prose(ui, |ui| {
        let resp = ui
            .label(RichText::new(text).size(profile::ROW_SIZE).color(rgb(t.accent)))
            .interact(egui::Sense::click());
        if resp.clicked() {
            let _ = open::that_in_background(target);
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    });
}

/// One product row: the thumbnail when its bytes are here
/// (a neutral tile while they load or when they failed),
/// the name, and the price line with the sale price struck
/// through beside it when one is set. A click opens the
/// product's detail page; returns true on the click frame.
fn product_row(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    commands: &mut Vec<BackendCommand>,
    product: &LiveProduct,
) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 56.0), egui::Sense::click());
    let painter = ui.painter().clone();
    // The row lights up on hover, like the dock rows: the
    // click is real now, so the row must read clickable.
    let hov = crate::anim::hover_factor(ui, ("product_row", product.id.as_str()), resp.hovered());
    if hov > 0.001 {
        let fill = core::theme::mix(t.bg_panel, core::theme::hover_step(t.bg_panel), hov);
        painter.rect_filled(rect, egui::CornerRadius::same(t.radius.small), rgb(fill));
    }
    // The thumbnail slot.
    let tile = egui::Rect::from_min_size(
        egui::pos2(rect.left() + super::dock::DOCK_LABEL_X, rect.top() + 4.0),
        egui::vec2(48.0, 48.0),
    );
    painter.rect_filled(tile, egui::CornerRadius::same(t.radius.micro), rgb(t.bg_panel_alt));
    let image_url: &str = product.image_url.as_deref().unwrap_or("");
    if !image_url.is_empty() {
        ensure_image(business, commands, image_url);
    }
    match business.product_images.get(image_url) {
        Some(ProductImageState::Ready(handle)) => {
            crate::widgets::paint_rounded_image(
                &painter,
                handle.id(),
                tile,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::CornerRadius::same(t.radius.micro),
                egui::Color32::WHITE,
            );
        }
        Some(ProductImageState::Loading) => {
            crate::widgets::paint_loading_block(&painter, tile, 8, t, 0);
        }
        _ => {
            crate::icons::draw(
                &painter,
                Icon::Storefront,
                tile.center(),
                20.0,
                rgb(t.text_faint),
                rgb(t.bg_panel_alt),
            );
        }
    }
    let text_x = tile.right() + 10.0;
    let text_w = (rect.right() - text_x - 8.0).max(0.0);
    // One line, ellipsized: the row is a fixed height, so
    // a long name must not wrap over the price line.
    let name = product.name.as_deref().unwrap_or("").trim();
    let name =
        crate::widgets::ellipsize(ui, name, crate::theme::semibold(profile::ROW_SIZE), text_w);
    let name_g = layout_text(
        ui,
        &name,
        crate::theme::semibold(profile::ROW_SIZE),
        rgb(t.text_primary),
        text_w,
    );
    painter.galley(egui::pos2(text_x, rect.top() + 8.0), name_g, rgb(t.text_primary));
    // The price line as segments: sale price first (it is
    // the price that applies), the regular price struck
    // through after it, then the stock note.
    let currency = product.price_currency.as_deref().unwrap_or("");
    let mut segments: Vec<(String, bool)> = Vec::new();
    if let Some(sale) = product.sale_amount_1000 {
        segments.push((crate::live::format_money(sale, currency), false));
        if let Some(price) = product.price_amount_1000 {
            segments.push((crate::live::format_money(price, currency), true));
        }
    } else if let Some(price) = product.price_amount_1000 {
        segments.push((crate::live::format_money(price, currency), false));
    }
    if product.availability.as_deref() == Some("OUT_OF_STOCK") {
        if !segments.is_empty() {
            segments.push(("·".to_owned(), false));
        }
        segments.push((crate::i18n::t("business.out_of_stock"), false));
    }
    let mut x = text_x;
    for (text, struck) in segments {
        if x >= rect.right() - 8.0 {
            break;
        }
        let text = crate::widgets::ellipsize(
            ui,
            &text,
            egui::FontId::proportional(TEXT_CAPTION),
            rect.right() - x - 8.0,
        );
        let galley = layout_text(
            ui,
            &text,
            egui::FontId::proportional(TEXT_CAPTION),
            rgb(t.text_secondary),
            rect.right() - x - 8.0,
        );
        let w = galley.size().x;
        let y = rect.top() + 30.0;
        painter.galley(egui::pos2(x, y), galley, rgb(t.text_secondary));
        if struck {
            painter.hline(x..=(x + w), y + 8.0, egui::Stroke::new(1.0_f32, rgb(t.text_secondary)));
        }
        x += w + 8.0;
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The product detail page: the catalog row's destination,
/// drawn in place of the catalog list while it is open.
/// The large image first, then the name, the price (the
/// sale price with the regular price struck through when
/// one runs), the description when the product states one,
/// and the retailer line naming the business the catalog
/// belongs to. Only the wire fields paint: a product with
/// no image keeps the neutral tile, one with no description
/// shows no description line, and one with no price shows
/// no price line.
pub(super) fn product_detail_body(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    detail: &crate::state::ProductDetail,
    business_name: &str,
    commands: &mut Vec<BackendCommand>,
) {
    // Back row: returns to the catalog list.
    if dock_row(
        ui,
        t,
        Some((Icon::ArrowBack, t.text_secondary)),
        &crate::i18n::t("business.catalog_title"),
        t.text_primary,
        false,
    )
    .clicked()
    {
        business.product_detail = None;
        return;
    }
    ui.add_space(SP_3);
    let product = &detail.product;
    // The large image: a square tile at the dock width,
    // the row thumbnail's fetch shared, so a row already
    // seen paints at once and a fresh one loads the same
    // way.
    let size = ui.available_width().min(320.0);
    let image_url: &str = product.image_url.as_deref().unwrap_or("");
    if !image_url.is_empty() {
        ensure_image(business, commands, image_url);
    }
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        let tile = egui::Rect::from_min_size(rect.min, egui::vec2(size, size));
        ui.painter().rect_filled(
            tile,
            egui::CornerRadius::same(t.radius.micro),
            rgb(t.bg_panel_alt),
        );
        match business.product_images.get(image_url) {
            Some(ProductImageState::Ready(handle)) => {
                crate::widgets::paint_rounded_image(
                    ui.painter(),
                    handle.id(),
                    tile,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::CornerRadius::same(t.radius.micro),
                    egui::Color32::WHITE,
                );
            }
            Some(ProductImageState::Loading) => {
                crate::widgets::paint_loading_block(ui.painter(), tile, 8, t, 0);
            }
            _ => {
                crate::icons::draw(
                    ui.painter(),
                    Icon::Storefront,
                    tile.center(),
                    32.0,
                    rgb(t.text_faint),
                    rgb(t.bg_panel_alt),
                );
            }
        }
    });
    ui.add_space(SP_3);
    let name = product.name.as_deref().unwrap_or("");
    if !name.is_empty() {
        dock_prose(ui, |ui| {
            ui.label(
                RichText::new(name)
                    .font(crate::theme::semibold(profile::PRODUCT_TITLE_SIZE))
                    .color(rgb(t.text_primary)),
            );
        });
    }
    // The price line: the sale price first (it is the price
    // that applies), the regular price struck through after
    // it; a product with no price at all shows no line.
    let currency = product.price_currency.as_deref().unwrap_or("");
    if product.sale_amount_1000.is_some() || product.price_amount_1000.is_some() {
        dock_prose(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(sale) = product.sale_amount_1000 {
                    ui.label(
                        RichText::new(crate::live::format_money(sale, currency))
                            .font(crate::theme::semibold(profile::ROW_SIZE))
                            .color(rgb(t.text_primary)),
                    );
                    if let Some(price) = product.price_amount_1000 {
                        ui.label(
                            RichText::new(crate::live::format_money(price, currency))
                                .size(profile::ROW_SIZE)
                                .strikethrough()
                                .color(rgb(t.text_secondary)),
                        );
                    }
                } else if let Some(price) = product.price_amount_1000 {
                    ui.label(
                        RichText::new(crate::live::format_money(price, currency))
                            .font(crate::theme::semibold(profile::ROW_SIZE))
                            .color(rgb(t.text_primary)),
                    );
                }
            });
        });
    }
    if product.availability.as_deref() == Some("OUT_OF_STOCK") {
        dock_prose(ui, |ui| {
            ui.label(
                RichText::new(crate::i18n::t("business.out_of_stock"))
                    .size(TEXT_BODY2)
                    .color(rgb(t.text_secondary)),
            );
        });
    }
    if let Some(description) = product.description.as_deref().filter(|d| !d.trim().is_empty()) {
        ui.add_space(SP_2);
        dock_prose(ui, |ui| {
            ui.label(RichText::new(description).size(profile::ROW_SIZE).color(rgb(t.text_primary)));
        });
    }
    // The retailer line only when the business has a
    // name to state; an empty name paints no dangling
    // "Sold by" and no separator for it.
    let business_name = business_name.trim();
    if !business_name.is_empty() {
        ui.add_space(SP_2);
        dock_separator(ui, t);
        ui.add_space(SP_1);
        dock_prose(ui, |ui| {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                crate::icons::draw(
                    ui.painter(),
                    Icon::Storefront,
                    rect.center(),
                    18.0,
                    rgb(t.text_secondary),
                    rgb(t.bg_panel),
                );
                ui.label(
                    RichText::new(crate::i18n::tf(
                        "business.product_sold_by",
                        "name",
                        business_name,
                    ))
                    .size(TEXT_BODY2)
                    .color(rgb(t.text_secondary)),
                );
            });
        });
    }
}

/// Opens one product's detail page for `jid`: the row
/// click's effect, and the QA hook's staging (see
/// [`catalog_body`]). The product is cloned out of the
/// catalog state, so the detail view does not borrow the
/// catalog it draws from.
fn open_product_detail(business: &mut BusinessState, jid: &str, product: &LiveProduct) {
    business.product_detail =
        Some(crate::state::ProductDetail { jid: jid.to_owned(), product: product.clone() });
}

/// The catalog takes the dock body over while it is open
/// for this chat, like the gallery. True when it drew the
/// body, so the caller returns from its scroll closure.
pub(crate) fn draw_catalog_when_open(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    kind: super::ProfileKind,
    user_id_line: &Option<String>,
    business_name: &str,
    commands: &mut Vec<BackendCommand>,
) -> bool {
    if kind != super::ProfileKind::User {
        return false;
    }
    let Some(jid) = user_id_line else { return false };
    if business.catalog_open_for.as_deref() != Some(jid.as_str()) {
        return false;
    }
    let jid = jid.clone();
    catalog_body(ui, t, business, &jid, business_name, commands);
    true
}

/// The catalog sub-view: collections as sections when the
/// business has them, otherwise the flat paged product list,
/// with the load-more row while the server offers a cursor.
/// A clicked product row opens that product's detail page
/// in place of the list; the detail's back row returns
/// here. `business_name` is the contact's display name,
/// the retailer line the detail page carries.
pub(crate) fn catalog_body(
    ui: &mut egui::Ui,
    t: Tokens,
    business: &mut BusinessState,
    jid: &str,
    business_name: &str,
    commands: &mut Vec<BackendCommand>,
) {
    // The open product detail takes the body over while it
    // is open for this business, the way the catalog takes
    // the profile body over.
    if let Some(detail) = business.product_detail.clone().filter(|d| d.jid == jid) {
        product_detail_body(ui, t, business, &detail, business_name, commands);
        return;
    }
    // Back row.
    if dock_row(
        ui,
        t,
        Some((Icon::ArrowBack, t.text_secondary)),
        &crate::i18n::t("business.catalog_title"),
        t.text_primary,
        false,
    )
    .clicked()
    {
        business.catalog_open_for = None;
        business.product_detail = None;
        return;
    }
    ui.add_space(SP_3);
    let Some(state) = business.catalogs.get(jid) else {
        crate::widgets::loading_rows(ui, t, 4, 64.0, 24.0);
        return;
    };
    // The draw needs owned copies: painting a row can queue
    // an image fetch against the same state.
    let products = state.products.clone();
    let collections = state.collections.clone();
    let after = state.after.clone();
    let loading = state.loading;
    let catalog_failed = state.failed.is_some();
    let collections_failed = state.collections_failed.is_some();
    let view = state.view_kind();
    let offers_next_page = state.offers_next_page();
    // QA hook (--product-detail): stage the first visible
    // product's detail open once the catalog has landed,
    // so the rig captures the detail page, not the list.
    if business.product_detail_qa_open && business.product_detail.is_none() {
        let first = products.iter().find(|p| !p.hidden).or_else(|| {
            collections
                .as_ref()
                .and_then(|c| c.iter().flat_map(|c| c.products.iter()).find(|p| !p.hidden))
        });
        if let Some(product) = first {
            open_product_detail(business, jid, product);
        }
    }
    // One honest state at a time (see `CatalogView`): a
    // fetch in flight is loading, never the empty text; a
    // failure with nothing landed offers its retry here
    // instead of stranding the view until a reopen; empty
    // means both legs landed with nothing to show.
    match view {
        crate::state::CatalogView::Loading => {
            crate::widgets::loading_rows(ui, t, 4, 64.0, 24.0);
            return;
        }
        crate::state::CatalogView::Failed => {
            crate::empty_states::inline(
                ui,
                t,
                crate::empty_states::Pictogram::Catalog,
                &crate::i18n::t("business.catalog_failed"),
            );
            ui.add_space(SP_2);
            if crate::widgets::button(
                ui,
                t,
                &crate::i18n::t("business.retry"),
                crate::widgets::Btn::Secondary,
            )
            .clicked()
            {
                retry_catalog(business, jid, commands);
            }
            return;
        }
        crate::state::CatalogView::Empty => {
            crate::empty_states::inline(
                ui,
                t,
                crate::empty_states::Pictogram::Catalog,
                &crate::i18n::t("business.catalog_empty"),
            );
            // An empty view with a surviving cursor still
            // owes the load-more row below: it is the only
            // route to the next page (a page of only hidden
            // products lands here with its cursor alive).
            if !offers_next_page {
                return;
            }
        }
        crate::state::CatalogView::Content => {
            // A partial failure keeps the content and says
            // what is missing, with its retry, instead of
            // silently presenting a partial catalog as
            // whole.
            if collections_failed {
                partial_failure_line(ui, t, "business.collections_failed");
                if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("business.retry"),
                    crate::widgets::Btn::Secondary,
                )
                .clicked()
                {
                    if let Some(state) = business.catalogs.get_mut(jid) {
                        state.collections_loading = true;
                        state.collections_failed = None;
                    }
                    commands.push(BackendCommand::FetchCollections { chat_jid: jid.to_owned() });
                }
                ui.add_space(SP_2);
            } else if catalog_failed && after.is_none() {
                partial_failure_line(ui, t, "business.catalog_page_failed");
                if crate::widgets::button(
                    ui,
                    t,
                    &crate::i18n::t("business.retry"),
                    crate::widgets::Btn::Secondary,
                )
                .clicked()
                {
                    retry_catalog(business, jid, commands);
                }
                ui.add_space(SP_2);
            }
        }
    }
    let collections: Vec<backend::LiveCollection> = collections.unwrap_or_default();
    // Collections as sections only when a collection has
    // something customer-facing in it; a hidden-only or
    // empty collection leaves no orphan header, and a
    // nameless one paints its products without a blank
    // title line.
    let visible_collections: Vec<&backend::LiveCollection> =
        collections.iter().filter(|c| c.products.iter().any(|p| !p.hidden)).collect();
    if !visible_collections.is_empty() {
        for collection in visible_collections {
            if let Some(name) = collection.name.as_deref().map(str::trim).filter(|n| !n.is_empty())
            {
                dock_prose(ui, |ui| {
                    ui.label(
                        RichText::new(name)
                            .font(crate::theme::semibold(profile::ROW_SIZE))
                            .color(rgb(t.text_primary)),
                    );
                });
                ui.add_space(SP_1);
            }
            for product in collection.products.iter().filter(|p| !p.hidden) {
                if product_row(ui, t, business, commands, product) {
                    open_product_detail(business, jid, product);
                }
            }
            ui.add_space(SP_3);
        }
    } else {
        for product in products.iter().filter(|p| !p.hidden) {
            if product_row(ui, t, business, commands, product) {
                open_product_detail(business, jid, product);
            }
        }
    }
    if loading {
        crate::widgets::loading_rows(ui, t, 2, 64.0, 24.0);
    } else if let Some(after) = &after {
        let after = after.clone();
        // After a failed page this row is that page's
        // retry, and it says so.
        let label = if catalog_failed {
            crate::i18n::t("business.retry")
        } else {
            crate::i18n::t("business.load_more")
        };
        if crate::widgets::button(ui, t, &label, crate::widgets::Btn::Secondary).clicked() {
            if let Some(state) = business.catalogs.get_mut(jid) {
                state.loading = true;
            }
            commands.push(BackendCommand::FetchCatalog {
                chat_jid: jid.to_owned(),
                after: Some(after),
            });
        }
    }
}

/// Re-asks whichever catalog legs the fetch plan owes:
/// the failed view's retry, in place, without a back and
/// reopen round trip.
fn retry_catalog(business: &mut BusinessState, jid: &str, commands: &mut Vec<BackendCommand>) {
    let Some(state) = business.catalogs.get_mut(jid) else {
        return;
    };
    let (fetch_catalog, fetch_collections) = state.fetch_plan();
    // A recorded collections failure re-asks even when an
    // older directory landed: the plan alone would leave
    // the failure standing over the retry.
    let fetch_collections = fetch_collections || state.collections_failed.is_some();
    // A landed-but-failed first page is in the plan; a
    // collections failure with no landed collections is
    // too. When neither leg is owed (a failure recorded
    // over landed content), re-ask the catalog page so
    // the retry is never a dead button.
    if fetch_collections {
        state.collections_loading = true;
        state.collections_failed = None;
        commands.push(BackendCommand::FetchCollections { chat_jid: jid.to_owned() });
    }
    if fetch_catalog || !fetch_collections {
        state.loading = true;
        commands.push(BackendCommand::FetchCatalog {
            chat_jid: jid.to_owned(),
            after: state.after.clone(),
        });
    }
}

/// The partial-failure note over catalog content: what
/// could not load, in the secondary voice at the prose
/// inset.
fn partial_failure_line(ui: &mut egui::Ui, t: Tokens, key: &'static str) {
    dock_prose(ui, |ui| {
        ui.label(
            RichText::new(crate::i18n::t(key))
                .size(profile::BODY_SIZE)
                .color(rgb(t.text_secondary)),
        );
    });
    ui.add_space(SP_1);
}

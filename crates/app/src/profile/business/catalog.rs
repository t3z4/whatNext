//! The business catalog sub-view inside the contact profile
//! dock: collections and the flat product list, with the
//! product detail page opening in place of the list.

use super::{dock_prose, dock_row, product_detail_body, product_row};
use crate::icons::Icon;
use crate::state::BusinessState;
use crate::theme::{rgb, SP_1, SP_2, SP_3};
use crate::tokens::profile::{BODY_SIZE, ROW_SIZE};
use backend::{BackendCommand, LiveProduct};
use core::theme::Tokens;
use eframe::egui::{self, RichText};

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
    kind: super::super::ProfileKind,
    user_id_line: &Option<String>,
    business_name: &str,
    commands: &mut Vec<BackendCommand>,
) -> bool {
    if kind != super::super::ProfileKind::User {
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
                            .font(crate::theme::semibold(ROW_SIZE))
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
        ui.label(RichText::new(crate::i18n::t(key)).size(BODY_SIZE).color(rgb(t.text_secondary)));
    });
    ui.add_space(SP_1);
}

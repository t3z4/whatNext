//! Catalog, product image and order dialog state.

/// The lists create page's draft (the filter dropdown's
/// new-list door, native WA Lists anatomy): a name and the
/// chats picked for the Includes section, applied to the
/// real label store on create.
pub(crate) struct ListsCreateDraft {
    /// List name as typed.
    pub(crate) name: String,
    /// Chat ids picked for the Includes section.
    pub(crate) picked: Vec<u64>,
    /// The people/group picker is open over the page.
    pub(crate) picker_open: bool,
    /// The picker's search text.
    pub(crate) picker_search: String,
}

/// The label editor's draft (Labels panel and Settings):
/// `id` is `None` for a label being created.
pub(crate) struct LabelForm {
    /// Label id being edited; `None` creates a new label.
    pub(crate) id: Option<String>,
    /// Name as typed.
    pub(crate) name: String,
    /// Color index into the label palette.
    pub(crate) color: i32,
}

/// One business's catalog as the dock's catalog view shows
/// it: the flat pages loaded so far, the collections answer
/// and the paging state.
pub(crate) struct CatalogState {
    /// Products loaded so far, in catalog order (hidden
    /// products filtered out at apply time).
    pub(crate) products: Vec<backend::LiveProduct>,
    /// Cursor for the next page; `None` ends the catalog.
    pub(crate) after: Option<String>,
    /// A page fetch is in flight.
    pub(crate) loading: bool,
    /// The last page fetch's failure, in user words.
    pub(crate) failed: Option<String>,
    /// Collections, once fetched (`None` until then).
    pub(crate) collections: Option<Vec<backend::LiveCollection>>,
    /// The last collections fetch's failure, in user
    /// words: the distinction between "the fetch failed"
    /// and "the merchant has no collections" (a landed
    /// empty answer), which `collections: None` alone
    /// cannot express.
    pub(crate) collections_failed: Option<String>,
    /// A collections fetch is in flight.
    pub(crate) collections_loading: bool,
    /// A first page has landed for this entry: the
    /// landed/missing distinction the collections side
    /// gets from its `Option`. Without it, a first page
    /// whose fetch died with its session (its loading
    /// flag released at the boundary, no failure
    /// recorded, no products, no cursor) is
    /// indistinguishable from a landed empty catalog,
    /// and no opener would ever ask for it again.
    pub(crate) landed: bool,
}

/// The catalog view's four honest states; see
/// [`CatalogState::view_kind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogView {
    Loading,
    Failed,
    Empty,
    Content,
}

impl CatalogState {
    /// Which fetches opening the catalog must dispatch for
    /// this state, as (catalog page, collections): a failed
    /// first page is retried on reopen (the
    /// entry creation made the failure record permanent,
    /// and an opener that only fetches for a missing entry
    /// could never retry it), a first page that never
    /// landed at all is asked for on the same reasoning
    /// (its fetch died with a session end, which releases
    /// the loading flag and records no failure, so only
    /// the landed mark tells it apart from a landed empty
    /// catalog), and collections that never
    /// landed are asked for unless a fetch is already in
    /// flight (a failed fetch and one stranded
    /// by a session end both leave collections missing, and
    /// only the in-flight flag tells them apart from a
    /// landed answer; a landed empty answer is
    /// `Some(empty)`, so it is never re-asked). A later
    /// page's failure is not in the plan: its retry is the
    /// load-more row, which follows the surviving cursor.
    pub(crate) fn fetch_plan(&self) -> (bool, bool) {
        let catalog =
            !self.loading && (!self.landed || (self.failed.is_some() && self.products.is_empty()));
        let collections = self.collections.is_none() && !self.collections_loading;
        (catalog, collections)
    }

    /// What the catalog view paints for this state. The
    /// order is the honesty rule: content already on
    /// screen wins over every later failure, a fetch in
    /// flight (or one that has not answered at all) reads
    /// as loading and never as an empty catalog, a landed
    /// failure with nothing to show reads as failed, and
    /// empty is reserved for both legs landed with
    /// nothing customer-facing in either.
    pub(crate) fn view_kind(&self) -> CatalogView {
        let has_content = self.products.iter().any(|p| !p.hidden)
            || self
                .collections
                .as_ref()
                .is_some_and(|c| c.iter().any(|c| c.products.iter().any(|p| !p.hidden)));
        if has_content {
            CatalogView::Content
        } else if self.loading || self.collections_loading {
            CatalogView::Loading
        } else if self.failed.is_some() || self.collections_failed.is_some() {
            CatalogView::Failed
        } else if !self.landed || self.collections.is_none() {
            CatalogView::Loading
        } else {
            CatalogView::Empty
        }
    }

    /// Whether the load-more row must be offered: a next
    /// page exists and no fetch is in flight. The row is
    /// the only route to that page, so the offer must
    /// survive an empty view too: a page of only hidden
    /// products lands empty with its cursor alive, and an
    /// empty branch that returns first strands the rest
    /// of the catalog.
    pub(crate) fn offers_next_page(&self) -> bool {
        self.after.is_some() && !self.loading
    }
}

/// One open product detail: the business JID the catalog
/// belongs to and the product itself, cloned out of the
/// catalog state so the detail view does not borrow the
/// catalog it draws from. Set by clicking a catalog row,
/// cleared by the detail's back row (or when the catalog
/// itself closes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductDetail {
    pub(crate) jid: String,
    pub(crate) product: backend::LiveProduct,
}

/// A product image's fetch state, by image URL.
pub(crate) enum ProductImageState {
    /// The fetch is in flight.
    Loading,
    /// The decoded texture.
    Ready(eframe::egui::TextureHandle),
    /// The fetch or the decode failed; the tile shows its
    /// placeholder and does not retry on its own.
    Failed,
}

/// The most product images retained at once. A catalog can
/// run to thousands of products, and a `Ready` entry holds a
/// decoded texture: without a bound, every image a process
/// ever fetched stayed alive, because the session end only
/// drops `Loading` entries. Sized like the sticker texture
/// cache.
pub(crate) const MAX_PRODUCT_IMAGES: usize = 256;

/// Product images by URL, bounded to `MAX_PRODUCT_IMAGES`.
/// Insertions past the cap evict the oldest settled entries
/// first (`Ready`, then `Failed`); a `Loading` entry goes
/// only when nothing else can, so an in-flight fetch keeps
/// its slot. An evicted tile simply asks again when painted,
/// the texture caches' contract.
pub(crate) struct ProductImageMap {
    entries: std::collections::HashMap<String, ProductImageState>,
    /// Keys in insertion order, oldest first; re-inserting a
    /// key moves it to the back.
    order: std::collections::VecDeque<String>,
}

impl ProductImageMap {
    pub(crate) fn new() -> Self {
        Self { entries: std::collections::HashMap::new(), order: std::collections::VecDeque::new() }
    }

    pub(crate) fn insert(
        &mut self,
        url: String,
        state: ProductImageState,
    ) -> Option<ProductImageState> {
        let previous = self.entries.insert(url.clone(), state);
        if previous.is_some() {
            if let Some(pos) = self.order.iter().position(|k| *k == url) {
                self.order.remove(pos);
            }
        }
        self.order.push_back(url);
        self.evict_past_cap();
        previous
    }

    pub(crate) fn get(&self, url: &str) -> Option<&ProductImageState> {
        self.entries.get(url)
    }

    pub(crate) fn contains_key(&self, url: &str) -> bool {
        self.entries.contains_key(url)
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&String, &mut ProductImageState) -> bool) {
        self.entries.retain(|k, v| keep(k, v));
        self.order.retain(|k| self.entries.contains_key(k));
    }

    /// Drops the oldest entries until the cap holds.
    fn evict_past_cap(&mut self) {
        while self.entries.len() > MAX_PRODUCT_IMAGES {
            let oldest = if self.order.is_empty() { None } else { Some(0) };
            let victim = self
                .order
                .iter()
                .position(|k| matches!(self.entries.get(k), Some(ProductImageState::Ready(_))))
                .or_else(|| {
                    self.order.iter().position(|k| {
                        matches!(self.entries.get(k), Some(ProductImageState::Failed))
                    })
                })
                .or(oldest);
            let Some(idx) = victim else { break };
            if let Some(key) = self.order.remove(idx) {
                self.entries.remove(&key);
            }
        }
    }
}

/// The order details dialog's load state.
#[derive(Clone)]
pub(crate) enum OrderDialogState {
    /// The details fetch is in flight.
    Loading,
    /// The order's line items and totals.
    Loaded(backend::LiveOrder),
    /// The fetch failed, in user words.
    Failed(String),
}

/// The open order details dialog: which order, in which
/// chat, and where its fetch stands.
pub(crate) struct OrderDialog {
    /// The chat's JID (the fetch's address).
    pub(crate) chat_jid: String,
    /// The order's id.
    pub(crate) order_id: String,
    /// Item count the message payload states.
    pub(crate) item_count: u32,
    /// Total the message payload states, in thousandths.
    pub(crate) total_amount_1000: i64,
    /// Currency code of that total.
    pub(crate) currency: String,
    /// Status the message payload states, wire spelling.
    pub(crate) status: String,
    /// Load state.
    pub(crate) state: OrderDialogState,
}

#[cfg(test)]
mod catalog_view_tests {
    use super::*;

    fn state() -> CatalogState {
        CatalogState {
            products: Vec::new(),
            after: None,
            loading: false,
            failed: None,
            collections: None,
            collections_failed: None,
            collections_loading: false,
            landed: false,
        }
    }

    fn product(hidden: bool) -> backend::LiveProduct {
        backend::LiveProduct {
            id: "p1".to_owned(),
            name: Some("Beans".to_owned()),
            description: None,
            price_amount_1000: None,
            sale_amount_1000: None,
            price_currency: None,
            availability: None,
            hidden,
            image_url: None,
        }
    }

    #[test]
    fn a_catalog_still_loading_never_reads_as_empty() {
        let mut s = state();
        s.loading = true;
        assert_eq!(s.view_kind(), CatalogView::Loading);
        // Landed empty on one leg while the other has not
        // answered is still loading, not empty.
        s.loading = false;
        s.landed = true;
        assert_eq!(s.view_kind(), CatalogView::Loading);
        s.collections = Some(Vec::new());
        assert_eq!(s.view_kind(), CatalogView::Empty, "both legs landed empty");
    }

    #[test]
    fn failure_and_content_outrank_empty() {
        let mut s = state();
        s.landed = true;
        s.collections_failed = Some("boom".to_owned());
        assert_eq!(s.view_kind(), CatalogView::Failed);
        s.products.push(product(false));
        assert_eq!(s.view_kind(), CatalogView::Content, "content survives a partial failure");
        s.products[0].hidden = true;
        assert_eq!(s.view_kind(), CatalogView::Failed, "hidden-only is not content");
    }
}

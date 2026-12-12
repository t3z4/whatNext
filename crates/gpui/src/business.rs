//! Business surfaces for the GPUI rewrite, sliced in the
//! WhatsApp Business native anatomy: the Business tools list,
//! the catalog (collections as sections over the flat product
//! list, the way the settled egui dock draws it), the product
//! detail page, the cart, orders and the order details, the
//! business profile (another business's section and the own
//! profile editor), opening hours, the away and greeting
//! message pages, quick replies, labels, and payments.
//!
//! Discipline, following `media` and `settings_deep`: pure
//! state the caller entity owns ([`BusinessState`] plus the
//! drafts), caller-resolved data in [`BusinessProps`], and
//! stateless render helpers that build a fresh element tree
//! each frame. One [`BusinessAction`] per tap goes back
//! through a plain function pointer wired with
//! `Context::listener`. [`BusinessState::apply`] settles what
//! this module can settle itself (navigation, toggles,
//! pickers, cart quantities, the hours expander) and returns
//! `false` for what only the caller can run (saving, sending,
//! placing an order, opening a link, deleting), so no tap is
//! silently swallowed. Text entry belongs to the caller's
//! text field: form rows paint the caller's value and ask for
//! focus with [`BusinessAction::FocusField`], they never edit.
//!
//! Wording and row order port the settled egui surfaces and
//! their English locale strings where they exist (catalog,
//! product detail, order details, business profile, hours,
//! labels); the pages the egui shell has not sliced yet (away
//! and greeting messages, the cart, the orders list, payments)
//! follow the native WhatsApp Business pages row for row, no
//! invented rows. Every painted string resolves through the
//! catalog in the shell locale: egui keys where they carry
//! the line, GPUI-only keys (English the standing paint,
//! Indonesian authored in the catalogs' style) for the rest. Payments has no contract command in this
//! client, so while it stands unavailable or loading the page
//! paints only that state, never method or history sections
//! over empty lists; the native sections paint only when a
//! caller answers available with its real lists. Order
//! placement, order status updates, catalog item edits and
//! automatic message saves likewise have no contract
//! command: the cart, the order detail, the catalog item
//! editor and the away and greeting pages state the reason
//! up front and offer no enabled control for them until a
//! caller answers available.
//!
//! No fake final data anywhere: every list is caller-supplied
//! and an empty list renders its native empty state, a fetch
//! in flight renders loading rows and never the empty text,
//! and a failure says so with its retry (the catalog honesty
//! rule from the egui `CatalogState::view_kind`). Hidden
//! products are not customer-facing and never paint in the
//! browsing catalog. Icons paint through the vector
//! [`crate::icons`] facade (WDS and Material paths, never
//! font glyphs); the cart button and the incoming-payment
//! arrow use the nearest facade marks (storefront, download)
//! because the bundled Material subset carries no cart or
//! downward-arrow glyph. Light and dark paint through the one
//! [`Theme`] token set; the only raw colors are the label
//! palette, ported from core's `LABEL_PALETTE` (WhatsApp's
//! Android label palette in native order).

use gpui::{
    div, img, prelude::*, px, AnyElement, Context, Div, FontWeight, ImageSource, ObjectFit, Role,
    Stateful, StyledImage,
};

use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::model::ChatId;
use crate::theme::{Color, Theme};

/// One catalog string in `locale` as a static slice,
/// falling back to the English source wording.
fn text(key: &str, locale: Locale, fallback: &'static str) -> &'static str {
    i18n::try_t(key, locale).unwrap_or(fallback)
}

// ----------------------------------------------------------------
// Geometry
// ----------------------------------------------------------------

/// Panel width in points: the native list width these pages
/// replace (`Layout::chat_list`), the settings panel's width.
/// The caller places the panel; this module never positions
/// itself.
pub const WIDTH: f32 = 440.0;
/// Product row height (egui `product_row`).
pub const PRODUCT_ROW_H: f32 = 56.0;
/// Product thumbnail edge inside its row (egui tile).
pub const PRODUCT_THUMB: f32 = 48.0;
/// Largest product detail image edge (egui detail tile cap).
pub const PRODUCT_IMAGE_MAX: f32 = 320.0;
/// Minimum page row height; two-line rows grow past it, the
/// settings panel's row floor.
pub const ROW_MIN_H: f32 = 52.0;
/// Most websites the own profile editor offers boxes for, the
/// native cap the egui form enforces.
pub const MAX_WEBSITES: usize = 2;
/// Most categories the own profile editor offers chips for,
/// the native cap the egui form enforces.
pub const MAX_CATEGORIES: usize = 3;
/// Most items one cart line may hold; the stepper stops here
/// instead of running away on a held tap.
pub const MAX_CART_QUANTITY: u32 = 99;

// ----------------------------------------------------------------
// Pages
// ----------------------------------------------------------------

/// Which business page stands open. `Tools` is the Business
/// tools list every other page drills from, except the
/// customer-side pages (catalog, product detail, cart) which
/// also open from a business chat; their back steps still
/// land where [`BusinessPage::parent`] says, and a caller
/// that opened them from a chat intercepts `Back` first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BusinessPage {
    /// The Business tools list.
    #[default]
    Tools,
    /// Business profile: the own editor, or another
    /// business's section, per [`BusinessProps::own`].
    Profile,
    /// Opening hours editor, drilled from the profile.
    Hours,
    /// The catalog: collections and products.
    Catalog,
    /// One product's detail page, in place of the list.
    ProductDetail,
    /// Add or edit one catalog item (own catalog only).
    CatalogItemEditor,
    /// The cart for one business.
    Cart,
    /// Orders list.
    Orders,
    /// One order's details.
    OrderDetail,
    /// Away message settings.
    AwayMessage,
    /// Greeting message settings.
    GreetingMessage,
    /// Quick replies list.
    QuickReplies,
    /// Add or edit one quick reply.
    QuickReplyEditor,
    /// Labels list.
    Labels,
    /// Add or edit one label.
    LabelEditor,
    /// Create one custom list: name, included people and
    /// groups, and the member picker over it, the egui
    /// lists create page. Its back step leaves the
    /// business panel for the chat list it was opened
    /// from, so `parent` is `None` and the caller runs
    /// that step.
    ListsCreate,
    /// Payments, native anatomy over caller data.
    Payments,
}

impl BusinessPage {
    /// Header title, the native page names.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Tools => "Business tools",
            Self::Profile => "Business profile",
            Self::Hours => "Opening hours",
            Self::Catalog => "Catalog",
            Self::ProductDetail => "Catalog",
            Self::CatalogItemEditor => "Add new item",
            Self::Cart => "Cart",
            Self::Orders => "Orders",
            Self::OrderDetail => "Order details",
            Self::AwayMessage => "Away message",
            Self::GreetingMessage => "Greeting message",
            Self::QuickReplies => "Quick replies",
            Self::QuickReplyEditor => "Add quick reply",
            Self::Labels => "Labels",
            Self::LabelEditor => "New label",
            Self::ListsCreate => "Create new list",
            Self::Payments => "Payments",
        }
    }

    /// Header title in `locale`, every page through the
    /// catalog: the egui keys where they carry the page
    /// name, GPUI-only keys for the pages egui never
    /// sliced.
    #[must_use]
    pub fn title_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Tools => text("business.tools", locale, self.title()),
            Self::Profile => text("business.profile_page", locale, self.title()),
            Self::Hours => text("business.hours", locale, self.title()),
            Self::Catalog | Self::ProductDetail => {
                text("business.catalog_title", locale, self.title())
            }
            Self::CatalogItemEditor => text("business.catalog_add_item", locale, self.title()),
            Self::Cart => text("business.cart_title", locale, self.title()),
            Self::Orders => text("business.orders_title", locale, self.title()),
            Self::OrderDetail => text("business.order_details", locale, self.title()),
            Self::AwayMessage => text("business.away_title", locale, self.title()),
            Self::GreetingMessage => text("business.greeting_title", locale, self.title()),
            Self::QuickReplies => text("business.quick_replies_title", locale, self.title()),
            Self::QuickReplyEditor => text("business.quick_reply_add", locale, self.title()),
            Self::Labels => text("labels.title", locale, self.title()),
            Self::LabelEditor => text("labels.new", locale, self.title()),
            Self::ListsCreate => text("lists.create_title", locale, self.title()),
            Self::Payments => text("shell.action_payments", locale, self.title()),
        }
    }

    /// Where the header back arrow steps; `None` at the tools
    /// list, whose header carries no back control. Editors
    /// drill inside their lists and the hours page inside the
    /// profile, the native steps.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Tools | Self::ListsCreate => None,
            Self::Hours => Some(Self::Profile),
            Self::ProductDetail | Self::CatalogItemEditor | Self::Cart => Some(Self::Catalog),
            Self::OrderDetail => Some(Self::Orders),
            Self::QuickReplyEditor => Some(Self::QuickReplies),
            Self::LabelEditor => Some(Self::Labels),
            _ => Some(Self::Tools),
        }
    }
}

// ----------------------------------------------------------------
// Money
// ----------------------------------------------------------------

/// Formats an amount in thousandths of a currency unit: the
/// currency code, the grouped whole part, and the fraction
/// only when there is one. Ported from the egui shell's
/// `format_money`, so prices read identically in both shells.
#[must_use]
pub fn format_money(amount_1000: i64, currency: &str) -> String {
    let sign = if amount_1000 < 0 { "-" } else { "" };
    let abs = amount_1000.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    let digits = whole.to_string();
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let amount = if frac == 0 {
        grouped
    } else if frac.is_multiple_of(10) {
        format!("{grouped}.{:02}", frac / 10)
    } else {
        format!("{grouped}.{frac:03}")
    };
    if currency.is_empty() {
        format!("{sign}{amount}")
    } else {
        format!("{currency} {sign}{amount}")
    }
}

// ----------------------------------------------------------------
// Catalog data
// ----------------------------------------------------------------

/// One product in a business catalog, caller-resolved from
/// the backend's `LiveProduct`. Only `id` is guaranteed by
/// the server; every other field is optional because the
/// server omits rather than blanks, and the surfaces paint
/// only the fields that stand. No `PartialEq`/`Eq`: the
/// image source has neither, and everything holding a
/// product (`Collection`, `CatalogData`, `CartItem`,
/// `Cart`, `BusinessState`) drops the derives with it;
/// identity is the `id`, compared as a string.
#[derive(Clone)]
pub struct Product {
    /// Product id.
    pub id: String,
    /// Display name.
    pub name: Option<String>,
    /// Description.
    pub description: Option<String>,
    /// Price in thousandths of the currency unit.
    pub price_amount_1000: Option<i64>,
    /// Sale price, same scale, while a sale runs.
    pub sale_amount_1000: Option<i64>,
    /// ISO 4217 currency code of the prices.
    pub price_currency: Option<String>,
    /// Availability, wire spelling (`IN_STOCK`,
    /// `OUT_OF_STOCK`, or a later spelling carried verbatim).
    pub availability: Option<String>,
    /// Whether the merchant hides this product from
    /// customers. Hidden products never paint in the
    /// browsing catalog; the own catalog marks them instead.
    pub hidden: bool,
    /// Product image, once the caller fetched its bytes. A
    /// product with no image keeps the neutral tile, never a
    /// fake photo.
    pub image: Option<ImageSource>,
}

impl std::fmt::Debug for Product {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Product")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("price_amount_1000", &self.price_amount_1000)
            .field("hidden", &self.hidden)
            .finish_non_exhaustive()
    }
}

impl Product {
    /// The price that applies: the sale price while a sale
    /// runs, else the regular price.
    #[must_use]
    pub fn effective_price_1000(&self) -> Option<i64> {
        self.sale_amount_1000.or(self.price_amount_1000)
    }

    /// Whether the wire availability says out of stock. Any
    /// other spelling, known or not, is not this.
    #[must_use]
    pub fn out_of_stock(&self) -> bool {
        self.availability.as_deref() == Some("OUT_OF_STOCK")
    }

    /// Whether the product can go in a cart: priced or not,
    /// an out-of-stock or hidden product cannot.
    #[must_use]
    pub fn purchasable(&self) -> bool {
        !self.hidden && !self.out_of_stock()
    }
}

/// A named group of products within a catalog. The products
/// are a prefix of the collection (the protocol returns the
/// first page inline and offers no cursor into a collection),
/// so the surface never dresses a prefix as the whole.
#[derive(Debug, Clone)]
pub struct Collection {
    /// Collection id.
    pub id: Option<String>,
    /// Display name; a nameless collection paints its
    /// products without a blank title line.
    pub name: Option<String>,
    /// The inline products (a prefix; see the type docs).
    pub products: Vec<Product>,
}

/// Where one catalog stands. The four honest states and
/// their precedence port the egui `CatalogState::view_kind`:
/// content already on screen wins over every later failure, a
/// fetch in flight reads as loading and never as an empty
/// catalog, a landed failure with nothing to show reads as
/// failed, and empty is reserved for both legs landed with
/// nothing customer-facing in either.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogView {
    /// A fetch is in flight, or has not answered at all.
    Loading,
    /// A fetch failed and nothing landed to show.
    Failed,
    /// Both legs landed, nothing customer-facing.
    Empty,
    /// Products or collections to paint.
    Content,
}

/// One business's catalog as the caller holds it: the flat
/// pages loaded so far, the collections answer and the paging
/// state, mirroring the egui `CatalogState`.
#[derive(Debug, Clone, Default)]
pub struct CatalogData {
    /// Products loaded so far, in catalog order.
    pub products: Vec<Product>,
    /// Collections, once fetched (`None` until then).
    pub collections: Option<Vec<Collection>>,
    /// A catalog page fetch is in flight.
    pub loading: bool,
    /// A collections fetch is in flight.
    pub collections_loading: bool,
    /// The last page fetch's failure, in user words.
    pub failed: Option<String>,
    /// The last collections fetch's failure, in user words.
    pub collections_failed: Option<String>,
    /// A next page exists behind the load-more row.
    pub has_next_page: bool,
    /// A first page has landed; without it a stranded fetch
    /// is indistinguishable from a landed empty catalog.
    pub landed: bool,
}

impl CatalogData {
    /// What the catalog view paints for this state. In the
    /// own catalog hidden products are content too (the
    /// merchant manages them); browsing, only
    /// customer-facing products count.
    #[must_use]
    pub fn view_kind(&self, own: bool) -> CatalogView {
        let visible = |p: &Product| own || !p.hidden;
        let has_content = self.products.iter().any(visible)
            || self
                .collections
                .as_ref()
                .is_some_and(|c| c.iter().any(|c| c.products.iter().any(visible)));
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

    /// Whether the load-more row must be offered: a next page
    /// exists and no fetch is in flight. The offer survives
    /// an empty view too, or a page of only hidden products
    /// strands the rest of the catalog.
    #[must_use]
    pub fn offers_next_page(&self) -> bool {
        self.has_next_page && !self.loading
    }

    /// One product by id, flat list first, then the
    /// collections: a product that stands only inside a
    /// collection is still the same product to open, add
    /// or edit.
    #[must_use]
    pub fn product(&self, id: &str) -> Option<&Product> {
        self.products.iter().find(|p| p.id == id).or_else(|| {
            self.collections
                .as_deref()
                .unwrap_or_default()
                .iter()
                .flat_map(|c| c.products.iter())
                .find(|p| p.id == id)
        })
    }

    /// Collections with something to paint, in caller order.
    /// A hidden-only or empty collection leaves no orphan
    /// header in the browsing catalog.
    #[must_use]
    pub fn visible_collections(&self, own: bool) -> Vec<&Collection> {
        self.collections
            .as_deref()
            .unwrap_or_default()
            .iter()
            .filter(|c| c.products.iter().any(|p| own || !p.hidden))
            .collect()
    }

    /// Which legs the catalog retry re-asks, as (catalog
    /// page, collections), the egui retry rule: a failed
    /// collections leg is re-asked even when the flat page
    /// landed empty, so the failed view's retry is never a
    /// dead button over a collections failure alone, and a
    /// failure recorded over landed content re-asks the
    /// catalog page when neither leg is otherwise owed.
    #[must_use]
    pub fn retry_plan(&self) -> (bool, bool) {
        let collections = !self.collections_loading
            && (self.collections.is_none() || self.collections_failed.is_some());
        let catalog_owed = !self.landed || (self.failed.is_some() && self.products.is_empty());
        let catalog = !self.loading && (catalog_owed || !collections);
        (catalog, collections)
    }

    /// Flat products a search still owes below the
    /// collection sections: matches the sections do not
    /// already paint. Collections replace the flat list
    /// while browsing, but a search that only read the
    /// sections would call a flat-only match no results.
    /// `query` stands trimmed and lowercased; an empty
    /// query owes no tail, the sections are the page.
    #[must_use]
    pub fn search_tail(&self, own: bool, query: &str) -> Vec<&Product> {
        if query.is_empty() {
            return Vec::new();
        }
        let collections = self.visible_collections(own);
        if collections.is_empty() {
            return Vec::new();
        }
        let painted: Vec<&str> = collections
            .iter()
            .flat_map(|collection| collection.products.iter())
            .filter(|product| (own || !product.hidden) && matches_catalog_query(product, query))
            .map(|product| product.id.as_str())
            .collect();
        let mut tail: Vec<&Product> = Vec::new();
        for product in self.products.iter().filter(|product| {
            (own || !product.hidden)
                && matches_catalog_query(product, query)
                && !painted.contains(&product.id.as_str())
        }) {
            if !tail.iter().any(|seen| seen.id == product.id) {
                tail.push(product);
            }
        }
        tail
    }
}

/// Whether one product answers a catalog search: the name
/// or the description carries the query. `query` stands
/// trimmed and lowercased, the caller's normalization.
fn matches_catalog_query(product: &Product, query: &str) -> bool {
    query.is_empty()
        || product.name.as_deref().is_some_and(|name| name.to_lowercase().contains(query))
        || product.description.as_deref().is_some_and(|text| text.to_lowercase().contains(query))
}

// ----------------------------------------------------------------
// Cart
// ----------------------------------------------------------------

/// One cart line: the product as it stood when added (the
/// price snapshot an order quotes) and how many.
#[derive(Debug, Clone)]
pub struct CartItem {
    /// The product snapshot.
    pub product: Product,
    /// Quantity, at least one while the line stands.
    pub quantity: u32,
}

impl CartItem {
    /// The line total in thousandths, when the product is
    /// priced. An unpriced product contributes no total; the
    /// order message still carries it.
    #[must_use]
    pub fn line_total_1000(&self) -> Option<i64> {
        self.product
            .effective_price_1000()
            .map(|price| price.saturating_mul(i64::from(self.quantity)))
    }
}

/// The cart for one business. Pure state the caller owns
/// inside [`BusinessState`]; placing the order is the
/// caller's send, this only keeps the lines honest.
#[derive(Debug, Clone, Default)]
pub struct Cart {
    /// Lines in the order they were added.
    pub items: Vec<CartItem>,
    /// The order note as typed ("Add a note" in the native
    /// cart); editing is the caller's text field.
    pub note: String,
}

impl Cart {
    /// Adds one of a product, or one more of a line already
    /// standing. Refuses hidden and out-of-stock products
    /// and a line already at [`MAX_CART_QUANTITY`]; returns
    /// whether the cart changed.
    pub fn add(&mut self, product: Product) -> bool {
        if !product.purchasable() {
            return false;
        }
        if let Some(line) = self.items.iter_mut().find(|i| i.product.id == product.id) {
            if line.quantity >= MAX_CART_QUANTITY {
                return false;
            }
            line.quantity += 1;
            return true;
        }
        self.items.push(CartItem { product, quantity: 1 });
        true
    }

    /// Sets one line's quantity. Zero removes the line, the
    /// native stepper's floor behaviour; values past the cap
    /// clamp to it. Returns whether the cart changed.
    pub fn set_quantity(&mut self, product_id: &str, quantity: u32) -> bool {
        let Some(position) = self.items.iter().position(|i| i.product.id == product_id) else {
            return false;
        };
        if quantity == 0 {
            self.items.remove(position);
            return true;
        }
        let clamped = quantity.min(MAX_CART_QUANTITY);
        if self.items[position].quantity == clamped {
            return false;
        }
        self.items[position].quantity = clamped;
        true
    }

    /// Removes one line outright.
    pub fn remove(&mut self, product_id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.product.id != product_id);
        self.items.len() != before
    }

    /// Total units across lines, the cart badge count.
    #[must_use]
    pub fn unit_count(&self) -> u32 {
        self.items.iter().map(|i| i.quantity).sum()
    }

    /// The subtotal in thousandths and its currency, when
    /// every line is priced and they agree on one currency.
    /// Mixed currencies, an unpriced line and an empty cart
    /// state no subtotal rather than a partial one dressed
    /// as the checkout total.
    #[must_use]
    pub fn subtotal(&self) -> Option<(i64, String)> {
        let mut total: i64 = 0;
        let mut currency: Option<String> = None;
        for line in &self.items {
            let line_total = line.line_total_1000()?;
            let line_currency = line.product.price_currency.clone().unwrap_or_default();
            match &currency {
                None => currency = Some(line_currency),
                Some(standing) if *standing != line_currency => return None,
                Some(_) => {}
            }
            total = total.saturating_add(line_total);
        }
        currency.map(|currency| (total, currency))
    }
}

// ----------------------------------------------------------------
// Orders
// ----------------------------------------------------------------

/// An order's status. The three wire spellings the egui
/// shell names, plus any later spelling carried verbatim so
/// nothing the server said is silently rewritten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStatus {
    /// `INQUIRY`: placed, awaiting the business.
    Inquiry,
    /// `ACCEPTED`.
    Accepted,
    /// `DECLINED`.
    Declined,
    /// A spelling this client does not name, verbatim.
    Unknown(String),
}

impl OrderStatus {
    /// From the wire spelling.
    #[must_use]
    pub fn from_wire(status: &str) -> Self {
        match status {
            "INQUIRY" => Self::Inquiry,
            "ACCEPTED" => Self::Accepted,
            "DECLINED" => Self::Declined,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// The display word; `None` for an unnamed spelling, the
    /// egui order dialog's rule (no invented status word).
    #[must_use]
    pub fn word(&self) -> Option<&str> {
        self.word_in(Locale::En)
    }

    /// [`Self::word`] in `locale`, through the catalog's
    /// order status table.
    #[must_use]
    pub fn word_in(&self, locale: Locale) -> Option<&str> {
        match self {
            Self::Inquiry => Some(text("business.order_status_inquiry", locale, "Inquiry")),
            Self::Accepted => Some(text("business.order_status_accepted", locale, "Accepted")),
            Self::Declined => Some(text("business.order_status_declined", locale, "Declined")),
            Self::Unknown(_) => None,
        }
    }
}

/// The items line for an order summary: "1 item" or
/// "{count} items", the egui wording.
#[must_use]
pub fn order_items_text(item_count: u32) -> String {
    order_items_text_in(item_count, Locale::En)
}

/// [`order_items_text`] in `locale`, through the
/// catalog's counted order lines.
#[must_use]
pub fn order_items_text_in(item_count: u32, locale: Locale) -> String {
    if item_count == 1 {
        text("business.order_one_item", locale, "1 item").to_owned()
    } else {
        i18n::tf("business.order_items", locale, &[("count", &item_count.to_string())])
    }
}

/// The order card's summary line: items, total, and the
/// status word when the spelling is named, the egui
/// `order_summary_line` whole.
#[must_use]
pub fn order_summary_line(
    item_count: u32,
    total_amount_1000: i64,
    currency: &str,
    status: &str,
    locale: Locale,
) -> String {
    let mut line = format!(
        "{} \u{b7} {}",
        order_items_text_in(item_count, locale),
        format_money(total_amount_1000, currency),
    );
    if let Some(word) = OrderStatus::from_wire(status).word_in(locale) {
        line.push_str(" \u{b7} ");
        line.push_str(word);
    }
    line
}

/// One order in the orders list, caller-resolved from the
/// order message payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderSummary {
    /// The order's id.
    pub id: String,
    /// The other party's display name: the customer in the
    /// business's list, the business in the customer's.
    pub peer_name: String,
    /// Item count the message payload states.
    pub item_count: u32,
    /// Total the message payload states, in thousandths.
    pub total_amount_1000: i64,
    /// Currency code of that total.
    pub currency: String,
    /// Status the message payload states.
    pub status: OrderStatus,
    /// When it was placed, caller-formatted ("Today" and
    /// clock labels belong to the caller's clock).
    pub placed_label: String,
}

/// One line item of an order, as a snapshot: the price is
/// what was quoted when the order was placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderItem {
    /// Product name.
    pub name: Option<String>,
    /// Unit price in thousandths of the currency unit.
    pub price_amount_1000: Option<i64>,
    /// ISO 4217 currency code of the price.
    pub price_currency: Option<String>,
    /// Quantity ordered.
    pub quantity: Option<i64>,
    /// The chosen variant as (dimension, value) pairs.
    pub variant: Vec<(String, String)>,
}

/// An order's line items and totals, fetched on demand for
/// one order message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    /// Line items, in the order's own order.
    pub items: Vec<OrderItem>,
    /// Subtotal in thousandths of the currency unit.
    pub subtotal_amount_1000: Option<i64>,
    /// Total in thousandths of the currency unit.
    pub total_amount_1000: Option<i64>,
    /// ISO 4217 currency code of the totals.
    pub currency: Option<String>,
}

/// The order details load state, mirroring the egui order
/// dialog: the summary paints at once, the fetched lines
/// land under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderLoad {
    /// The details fetch is in flight.
    Loading,
    /// The order's line items and totals.
    Loaded(Order),
    /// The fetch failed, in user words.
    Failed(String),
}

// ----------------------------------------------------------------
// Business profile and hours
// ----------------------------------------------------------------

/// A weekday, for opening hours. Sunday first is the native
/// week order the hours list paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weekday {
    /// Sunday.
    Sunday,
    /// Monday.
    Monday,
    /// Tuesday.
    Tuesday,
    /// Wednesday.
    Wednesday,
    /// Thursday.
    Thursday,
    /// Friday.
    Friday,
    /// Saturday.
    Saturday,
}

impl Weekday {
    /// The week in native (Sunday-first) order.
    pub const WEEK: [Self; 7] = [
        Self::Sunday,
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
    ];

    /// The display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Sunday => "Sunday",
            Self::Monday => "Monday",
            Self::Tuesday => "Tuesday",
            Self::Wednesday => "Wednesday",
            Self::Thursday => "Thursday",
            Self::Friday => "Friday",
            Self::Saturday => "Saturday",
        }
    }

    /// The display name in `locale`, through the core
    /// catalog's weekday table.
    #[must_use]
    pub fn name_in(self, locale: Locale) -> &'static str {
        i18n::weekday_name(locale, self.order() as u32)
    }

    /// From the wire day name (`sun` to `sat`, full names
    /// accepted too); `None` for a name this client cannot
    /// name, which surfaces skip rather than relabel.
    #[must_use]
    pub fn from_wire(day: &str) -> Option<Self> {
        Some(match day {
            "sun" | "sunday" => Self::Sunday,
            "mon" | "monday" => Self::Monday,
            "tue" | "tuesday" => Self::Tuesday,
            "wed" | "wednesday" => Self::Wednesday,
            "thu" | "thursday" => Self::Thursday,
            "fri" | "friday" => Self::Friday,
            "sat" | "saturday" => Self::Saturday,
            _ => return None,
        })
    }

    /// Sunday-first position, for the week list's order.
    #[must_use]
    pub const fn order(self) -> usize {
        match self {
            Self::Sunday => 0,
            Self::Monday => 1,
            Self::Tuesday => 2,
            Self::Wednesday => 3,
            Self::Thursday => 4,
            Self::Friday => 5,
            Self::Saturday => 6,
        }
    }

    /// The day before, for overnight intervals.
    #[must_use]
    pub const fn previous(self) -> Self {
        Self::WEEK[(self.order() + 6) % 7]
    }
}

/// One day's opening-hours mode. The wire spellings the egui
/// editor offers, plus an unknown mode carried verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoursMode {
    /// `open_24h`.
    Open24h,
    /// `specific_hours`: open and close in minutes past
    /// local midnight. A close before the open is the
    /// overnight form; `None` ends state the mode without a
    /// usable interval.
    Specific {
        /// Opening minute.
        open_minutes: Option<u32>,
        /// Closing minute (1440 is midnight).
        close_minutes: Option<u32>,
    },
    /// `appointment_only`.
    AppointmentOnly,
    /// `closed`.
    Closed,
    /// A mode this client does not know, verbatim.
    Unknown(String),
}

impl HoursMode {
    /// From the wire mode and its interval ends.
    #[must_use]
    pub fn from_wire(mode: &str, open_minutes: Option<u32>, close_minutes: Option<u32>) -> Self {
        match mode {
            "open_24h" => Self::Open24h,
            "specific_hours" => Self::Specific { open_minutes, close_minutes },
            "appointment_only" => Self::AppointmentOnly,
            "closed" => Self::Closed,
            other => Self::Unknown(other.to_owned()),
        }
    }

    /// A specific-hours interval the wire can actually mean:
    /// both ends present, the open inside the day, the close
    /// at or before midnight, and the two ends different (an
    /// equal pair is not a 24 hour day; that is `open_24h`).
    #[must_use]
    pub fn valid_interval(&self) -> Option<(u32, u32)> {
        let Self::Specific { open_minutes, close_minutes } = self else {
            return None;
        };
        let (open, close) = ((*open_minutes)?, (*close_minutes)?);
        (open < 1440 && close <= 1440 && open != close).then_some((open, close))
    }

    /// The mode as display text: the mode word, or the open
    /// and close times for specific hours. Ported from the
    /// egui `day_hours_text`.
    #[must_use]
    pub fn text(&self) -> String {
        self.text_in(Locale::En)
    }

    /// [`Self::text`] in `locale`: the mode word through
    /// the core catalog, the interval and an unknown mode
    /// verbatim in every locale.
    #[must_use]
    pub fn text_in(&self, locale: Locale) -> String {
        match self {
            Self::Open24h => i18n::t("business.open_24h", locale).to_owned(),
            Self::AppointmentOnly => i18n::t("business.appointment_only", locale).to_owned(),
            Self::Specific { .. } => match self.valid_interval() {
                Some((open, close)) => {
                    format!("{} - {}", format_minutes(open), format_minutes(close))
                }
                // Stated as specific hours but carrying no
                // usable interval: name the mode, never
                // invent a 24 hour day for it.
                None => i18n::t("business.day_specific", locale).to_owned(),
            },
            Self::Closed => i18n::t("business.closed", locale).to_owned(),
            Self::Unknown(mode) => mode.clone(),
        }
    }
}

/// Minutes past midnight as `HH:MM`.
#[must_use]
pub fn format_minutes(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Parses an `HH:MM` field into minutes past midnight.
/// Digits only, one or two per side: a signed, spaced or
/// worded time is refused, not reinterpreted. `24:00` parses
/// to 1440 and is only a valid close (the caller bounds each
/// side). Ported from the egui own-profile form.
#[must_use]
pub fn parse_hhmm(text: &str) -> Option<u32> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let digits = |part: &str| {
        (!part.is_empty() && part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u32>().ok())
            .flatten()
    };
    let (hours, minutes) = (digits(hours)?, digits(minutes)?);
    (hours <= 24 && minutes < 60 && (hours < 24 || minutes == 0)).then_some(hours * 60 + minutes)
}

/// One day's opening hours on a business profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayHours {
    /// The day.
    pub day: Weekday,
    /// The day's mode.
    pub mode: HoursMode,
}

/// A business profile as the protocol reports it. The
/// display name rides alongside because the contract profile
/// has no name field: the business's name is the account
/// name, and surfaces list it first.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BusinessProfile {
    /// The business name (the account name).
    pub name: String,
    /// Free-text description (empty when none was set).
    pub description: String,
    /// Contact email, when stated.
    pub email: Option<String>,
    /// Websites, in the profile's own order.
    pub websites: Vec<String>,
    /// Category display names, in profile order.
    pub categories: Vec<String>,
    /// Street address, when stated.
    pub address: Option<String>,
    /// IANA timezone of the opening hours, when stated.
    pub hours_timezone: Option<String>,
    /// Opening hours by day (only the days stated).
    pub hours: Vec<DayHours>,
}

impl BusinessProfile {
    /// The category line under the name: names joined the
    /// native way, `None` when the profile states none.
    #[must_use]
    pub fn category_line(&self) -> Option<String> {
        let names: Vec<&str> =
            self.categories.iter().map(|c| c.trim()).filter(|n| !n.is_empty()).collect();
        (!names.is_empty()).then(|| names.join(" \u{2022} "))
    }

    /// Whether the business is open at a caller-resolved
    /// local weekday and minute, and the one-line hours
    /// summary the native status row carries. The caller
    /// resolves the profile's timezone; this stays pure.
    /// `None` when the profile states no hours at all, in
    /// which case no status row paints. Ported from the egui
    /// `open_status`, overnight spill included.
    #[must_use]
    pub fn open_status(&self, today: Weekday, minute: u32) -> Option<(bool, String)> {
        self.open_status_in(today, minute, Locale::En)
    }

    /// [`Self::open_status`] with the summary in `locale`.
    #[must_use]
    pub fn open_status_in(
        &self,
        today: Weekday,
        minute: u32,
        locale: Locale,
    ) -> Option<(bool, String)> {
        if self.hours.is_empty() {
            return None;
        }
        // Open around the clock only when every day of the
        // week states it; seven copies of one day do not.
        if Weekday::WEEK
            .iter()
            .all(|day| self.hours.iter().any(|d| d.day == *day && d.mode == HoursMode::Open24h))
        {
            return Some((true, i18n::t("business.open_24h", locale).to_owned()));
        }
        let todays: Vec<&DayHours> = self.hours.iter().filter(|d| d.day == today).collect();
        let mut open_entry: Option<&DayHours> = None;
        for day in &todays {
            let open = match &day.mode {
                HoursMode::Open24h => true,
                HoursMode::Specific { .. } => day.mode.valid_interval().is_some_and(|(o, c)| {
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
            // Yesterday's overnight interval spilling into
            // today; neither half borrows the other day's row.
            open_entry = self.hours.iter().find(|day| {
                day.day == today.previous()
                    && day.mode.valid_interval().is_some_and(|(o, c)| c < o && minute < c)
            });
        }
        if let Some(entry) = open_entry {
            return Some((true, entry.mode.text_in(locale)));
        }
        if todays.is_empty() {
            return Some((false, i18n::t("business.closed", locale).to_owned()));
        }
        // Closed now: the summary names today's most specific
        // stated form, so a duplicate closed row cannot hide
        // the day's real hours behind it.
        let rank = |day: &DayHours| match &day.mode {
            HoursMode::Specific { .. } if day.mode.valid_interval().is_some() => 0,
            HoursMode::Open24h => 1,
            HoursMode::AppointmentOnly => 2,
            HoursMode::Specific { .. } => 3,
            HoursMode::Closed => 4,
            HoursMode::Unknown(_) => 5,
        };
        let summary = todays.iter().min_by_key(|day| rank(day)).expect("today stated");
        Some((false, summary.mode.text_in(locale)))
    }
}

/// Where a business profile fetch stands. A fetched
/// non-business is its own answer, never an empty profile:
/// the distinction is the answer, not a gap in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileLoad {
    /// The fetch is in flight, or has not been asked.
    Loading,
    /// The fetch failed, in user words.
    Failed(String),
    /// Fetched: this account has no business profile.
    NotBusiness,
    /// Fetched: the profile.
    Loaded(BusinessProfile),
}

// ----------------------------------------------------------------
// Away and greeting messages
// ----------------------------------------------------------------

/// When the away message sends, the native schedule choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AwaySchedule {
    /// Always send.
    #[default]
    Always,
    /// Custom schedule; the window labels ride in
    /// [`AutoMessage::schedule_label`], caller-formatted.
    Custom,
    /// Outside business hours, from the profile's hours.
    OutsideBusinessHours,
}

impl AwaySchedule {
    /// Every choice, native order.
    pub const ALL: [Self; 3] = [Self::Always, Self::Custom, Self::OutsideBusinessHours];

    /// The row label in `locale`.
    #[must_use]
    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Always => text("business.schedule_always", locale, "Always send"),
            Self::Custom => text("business.schedule_custom", locale, "Custom schedule"),
            Self::OutsideBusinessHours => {
                text("business.schedule_outside_hours", locale, "Outside business hours")
            }
        }
    }
}

/// Who an automatic message goes to, the native recipient
/// choices shared by away and greeting messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Recipients {
    /// Everyone.
    #[default]
    Everyone,
    /// Everyone not in address book.
    NotInAddressBook,
    /// Everyone except a caller-picked exclusion list.
    EveryoneExcept,
    /// Only send to a caller-picked list.
    OnlySendTo,
}

impl Recipients {
    /// Every choice, native order.
    pub const ALL: [Self; 4] =
        [Self::Everyone, Self::NotInAddressBook, Self::EveryoneExcept, Self::OnlySendTo];

    /// The row label in `locale`.
    #[must_use]
    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Everyone => text("profile.everyone", locale, "Everyone"),
            Self::NotInAddressBook => text(
                "business.recipients_not_in_address_book",
                locale,
                "Everyone not in address book",
            ),
            Self::EveryoneExcept => {
                text("business.recipients_everyone_except", locale, "Everyone except\u{2026}")
            }
            Self::OnlySendTo => {
                text("business.recipients_only_send_to", locale, "Only send to\u{2026}")
            }
        }
    }

    /// Whether the choice needs the caller's contact picker
    /// after the tap; `apply` hands such a pick back
    /// unsettled, so the choice stands only once the picker
    /// confirms it, the native cancel rule.
    #[must_use]
    pub const fn needs_list(self) -> bool {
        matches!(self, Self::EveryoneExcept | Self::OnlySendTo)
    }
}

/// One automatic message's settings: away or greeting. The
/// schedule fields are the away page's; the greeting page
/// paints no schedule section and ignores them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AutoMessage {
    /// The send switch.
    pub enabled: bool,
    /// The message text as typed; editing is the caller's
    /// text field. Empty paints the native placeholder, never
    /// an invented default message.
    pub message: String,
    /// Away schedule choice.
    pub schedule: AwaySchedule,
    /// The custom schedule window, caller-formatted (dates
    /// and times belong to the caller's clock); empty states
    /// no window.
    pub schedule_label: String,
    /// Recipient choice.
    pub recipients: Recipients,
    /// How many contacts the exclusion or inclusion list
    /// holds, for the row's count line.
    pub recipient_count: usize,
}

impl AutoMessage {
    /// Whether the page may save: an enabled message needs
    /// text, the native save gate. A disabled page saves its
    /// switch alone.
    #[must_use]
    pub fn can_save(&self) -> bool {
        !self.enabled || !self.message.trim().is_empty()
    }

    /// Whether the page's Save answers a tap: the save gate
    /// above, no save already in flight, and a caller that
    /// answers available for the automatic message save.
    #[must_use]
    pub fn save_enabled(&self, saving: bool, availability: &BusinessActionAvailability) -> bool {
        self.can_save() && !saving && availability.is_available()
    }
}

// ----------------------------------------------------------------
// Quick replies
// ----------------------------------------------------------------

/// One synced business quick reply: a `/shortcut` and the
/// text it expands to. Account state, synced between the
/// phone and linked devices like labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickReply {
    /// Quick reply id (an opaque index key).
    pub id: String,
    /// The `/`-typed trigger, without the slash.
    pub shortcut: String,
    /// The expanded message text.
    pub message: String,
    /// Extra search terms the reply is indexed under.
    pub keywords: Vec<String>,
    /// Usage counter the official clients maintain.
    pub count: i32,
}

/// The quick reply editor's draft; `id` is `None` for a
/// reply being created.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuickReplyDraft {
    /// Id being edited; `None` creates a new reply.
    pub id: Option<String>,
    /// Message text as typed.
    pub message: String,
    /// Shortcut as typed, without the slash.
    pub shortcut: String,
    /// Keywords as typed, comma-separated in the native form.
    pub keywords: String,
}

impl QuickReplyDraft {
    /// Seeded from a standing reply for the editor.
    #[must_use]
    pub fn from_reply(reply: &QuickReply) -> Self {
        Self {
            id: Some(reply.id.clone()),
            message: reply.message.clone(),
            shortcut: reply.shortcut.clone(),
            keywords: reply.keywords.join(", "),
        }
    }

    /// Why the draft cannot save yet, as a catalog key
    /// [`validation_error_text`] resolves; `None` when it
    /// can. The shortcut is typed after `/`, so a slash
    /// or a space inside it can never trigger.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.message.trim().is_empty() {
            return Some("business.quick_reply_message_required");
        }
        let shortcut = self.shortcut.trim();
        if shortcut.is_empty() {
            return Some("business.quick_reply_shortcut_required");
        }
        if shortcut.chars().any(|c| c == '/' || c.is_whitespace()) {
            return Some("business.quick_reply_shortcut_invalid");
        }
        None
    }
}

// ----------------------------------------------------------------
// Labels
// ----------------------------------------------------------------

/// WhatsApp's Android label palette in native order, ported
/// from core's `LABEL_PALETTE` so a label paints the same
/// color in both shells. The index is the synced truth;
/// rendering maps it through this table.
pub const LABEL_PALETTE: [u32; 20] = [
    0xff_9485, 0x64_c4ff, 0xff_d429, 0xdf_aef0, 0x99_b6c1, 0x55_ccb3, 0xff_9dff, 0xd3_a91d,
    0x6d_7cce, 0xd7_e752, 0x00_d0e2, 0xff_c5c7, 0x93_ceac, 0xf7_4848, 0x00_a0f2, 0x83_e422,
    0xff_af04, 0xb5_ebff, 0x9b_a6ff, 0x93_68cf,
];

/// The palette color for a synced label color index, wrapped
/// the way the egui shell wraps it.
#[must_use]
pub fn label_color(index: i32) -> Color {
    let wrapped = usize::try_from(index.rem_euclid(20)).unwrap_or(0);
    Color::opaque(LABEL_PALETTE[wrapped])
}

/// One label definition with its tagged-chat count, as the
/// labels list paints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Label id (an opaque index key, not a JID).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Color index into [`LABEL_PALETTE`].
    pub color: i32,
    /// Chats carrying this label, caller-counted.
    pub chat_count: usize,
}

/// Labels in name order, case-folded: a list named in
/// lowercase sits with its letter, not after every
/// capitalized name. The raw name breaks fold ties so the
/// order stays stable across frames (the egui rule).
pub fn sort_labels_by_name(labels: &mut [Label]) {
    labels.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
    });
}

/// The label editor's draft; `id` is `None` for a label
/// being created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelDraft {
    /// Id being edited; `None` creates a new label.
    pub id: Option<String>,
    /// Name as typed.
    pub name: String,
    /// Color index into [`LABEL_PALETTE`].
    pub color: i32,
}

impl Default for LabelDraft {
    /// A new label opens on palette index 5, the egui
    /// editor's standing color, not on the first swatch.
    fn default() -> Self {
        Self { id: None, name: String::new(), color: 5 }
    }
}

/// The native label-name cap (WAWeb
/// `LABEL_NAME_MAX_LENGTH`): editor fields truncate at
/// 100 characters on a character boundary.
pub const LABEL_NAME_MAX: usize = 100;

/// Truncates a label name being typed to
/// [`LABEL_NAME_MAX`] characters.
pub fn cap_label_name(name: &mut String) {
    if name.chars().count() > LABEL_NAME_MAX {
        *name = name.chars().take(LABEL_NAME_MAX).collect();
    }
}

impl LabelDraft {
    /// Why the draft cannot save yet, against the standing
    /// labels, as an i18n key the caller resolves in its
    /// locale; `None` when it can. A name another label
    /// already holds is refused under a Unicode case fold
    /// (the egui `label_name_error` rule), the native
    /// editor's rule; the label being edited never blocks
    /// itself.
    #[must_use]
    pub fn validation_error(&self, standing: &[Label]) -> Option<&'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            return Some("labels.name_required");
        }
        let folded = name.to_lowercase();
        let taken = standing.iter().any(|label| {
            Some(&label.id) != self.id.as_ref() && label.name.trim().to_lowercase() == folded
        });
        taken.then_some("labels.name_in_use")
    }
}

/// One label validation key in `locale`, resolved
/// through literal lookups so the i18n guard can trace
/// every key the editor can paint.
#[must_use]
pub fn label_error_text(key: &str, locale: Locale) -> &'static str {
    match key {
        "labels.name_in_use" => i18n::t("labels.name_in_use", locale),
        _ => i18n::t("labels.name_required", locale),
    }
}

/// One business validation key in `locale`;
/// the drafts answer catalog keys, the label editor's
/// discipline, so the refusal paints in the shell
/// locale instead of its English source.
#[must_use]
pub fn validation_error_text(key: &'static str, locale: Locale) -> &'static str {
    match key {
        "business.own_name_empty" => {
            text("business.own_name_empty", locale, "The business name cannot be empty.")
        }
        "business.own_email_invalid" => text(
            "business.own_email_invalid",
            locale,
            "Enter one email address, for example shop@example.com.",
        ),
        "business.own_website_invalid" => text(
            "business.own_website_invalid",
            locale,
            "Enter a website address, for example example.com.",
        ),
        "business.own_hours_invalid" => text(
            "business.own_hours_invalid",
            locale,
            "Opening hours need times as HH:MM, for example 09:00 and 17:00.",
        ),
        "business.quick_reply_message_required" => {
            text("business.quick_reply_message_required", locale, "Enter a message.")
        }
        "business.quick_reply_shortcut_required" => {
            text("business.quick_reply_shortcut_required", locale, "Enter a shortcut.")
        }
        "business.quick_reply_shortcut_invalid" => text(
            "business.quick_reply_shortcut_invalid",
            locale,
            "Shortcuts can't contain spaces or slashes.",
        ),
        "business.item_name_required" => {
            text("business.item_name_required", locale, "Enter an item name.")
        }
        "business.item_price_required" => {
            text("business.item_price_required", locale, "Enter a price.")
        }
        "business.item_price_invalid" => text(
            "business.item_price_invalid",
            locale,
            "Enter a price as a number, for example 25000.",
        ),
        "business.item_link_invalid" => text(
            "business.item_link_invalid",
            locale,
            "Enter a link address, for example example.com.",
        ),
        other => other,
    }
}

/// One label tag pill: a 20 pt pill in the label's
/// tinted fill with its identity dot and name in the
/// contrast-stepped ink, the egui `paint_label_tag`
/// geometry whole. The chat row snippet line and the
/// bubble tag strip paint this one construction; the
/// name truncates inside a capped width so a long label
/// never pushes its neighbours off the line.
pub fn label_tag_pill(theme: Theme, name: &str, color_index: i32) -> Div {
    let colors = theme.colors;
    let color = label_color(color_index);
    let fill = colors.bg_panel.mix(color, 0.22);
    let ink = label_tag_ink(color, colors.bg_panel, colors.text_primary);
    div()
        .h(px(20.0))
        .flex_none()
        .max_w(px(120.0))
        .px(px(8.0))
        .rounded_full()
        .bg(fill.gpui())
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(div().size(px(8.0)).flex_none().rounded_full().bg(ink.gpui()))
        .child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .truncate()
                .text_size(px(12.0))
                .text_color(ink.gpui())
                .child(name.to_owned()),
        )
}

/// The tag chip ink for one label color over the panel:
/// the palette color stepped toward the primary text
/// token until it clears 4.5:1 on its own tinted fill,
/// core's `label_tag_color` rule, so a pale palette
/// color never paints illegible tag text.
#[must_use]
pub fn label_tag_ink(color: Color, panel: Color, text: Color) -> Color {
    fn luminance(color: Color) -> f32 {
        let channel = |shift: u32| {
            let value = ((color.hex >> shift) & 0xff) as f32 / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    fn contrast(a: Color, b: Color) -> f32 {
        let (hi, lo) = {
            let (x, y) = (luminance(a), luminance(b));
            if x >= y {
                (x, y)
            } else {
                (y, x)
            }
        };
        (hi + 0.05) / (lo + 0.05)
    }
    let fill = panel.mix(color, 0.22);
    for step in 0..=20 {
        let candidate = color.mix(text, step as f32 / 20.0);
        if contrast(candidate, fill) >= 4.5 {
            return candidate;
        }
    }
    text
}

// ----------------------------------------------------------------
// Payments (placeholder anatomy)
// ----------------------------------------------------------------

/// Where payments stand for this account. This client has
/// no payments backend: the caller states `Unavailable`
/// with its reason and the page paints the native anatomy
/// over that truth instead of inventing money state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentsAvailability {
    /// The availability check is in flight.
    Loading,
    /// Payments cannot be used here; the reason, in user
    /// words, paints in the business notice card.
    Unavailable(String),
    /// Payments answered; methods and history are the
    /// caller's real lists (possibly empty).
    Available,
}

impl PaymentsAvailability {
    /// Whether the method and history sections may paint.
    /// Loading and unavailable paint only their own state:
    /// sections over empty lists would claim an account with
    /// no methods and no history that nobody fetched.
    #[must_use]
    pub const fn shows_sections(&self) -> bool {
        matches!(self, Self::Available)
    }
}

/// Where one business action stands. The backend contract
/// carries catalog and order reads only: no command places
/// an order from a cart, accepts or declines one, saves or
/// deletes a catalog item, or saves an automatic message, so
/// the shell states `Unavailable` with its reason and the
/// surfaces offer no enabled control until a contract
/// command exists for a caller to answer with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusinessActionAvailability {
    /// The contract command exists; the action may run.
    Available,
    /// The action cannot run here; the reason, in user
    /// words, paints where the control would stand.
    Unavailable(String),
}

impl BusinessActionAvailability {
    /// Whether the action's control may answer a tap.
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }

    /// The unavailable reason, when there is one.
    #[must_use]
    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Available => None,
            Self::Unavailable(reason) => Some(reason),
        }
    }
}

/// One payment method row, caller-resolved. The detail line
/// is the caller's masked statement; nothing here formats
/// or invents an account number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentMethod {
    /// Method id.
    pub id: String,
    /// Display name ("Bank account", a bank's name).
    pub name: String,
    /// Masked detail line, when the caller states one.
    pub detail: Option<String>,
}

/// One payment history row, caller-resolved, amount already
/// formatted by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentRecord {
    /// Record id.
    pub id: String,
    /// The other party or the payment's title.
    pub title: String,
    /// Date and status line, caller-formatted.
    pub subtitle: String,
    /// Signed amount, caller-formatted.
    pub amount_label: String,
    /// Whether money came in; paints the amount in the
    /// accent voice, the native history treatment.
    pub incoming: bool,
}

// ----------------------------------------------------------------
// Editor drafts
// ----------------------------------------------------------------

/// One day's row in the hours editor: the mode choice and
/// the open and close times as `HH:MM` text, used only by
/// specific hours. An unknown standing mode rides through
/// verbatim so a save never silently rewrites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DayForm {
    /// The day.
    pub day: Weekday,
    /// The standing mode.
    pub mode: HoursMode,
    /// Open time as typed (`HH:MM`).
    pub open: String,
    /// Close time as typed (`HH:MM`).
    pub close: String,
}

impl DayForm {
    /// A closed day with empty time boxes.
    #[must_use]
    pub fn closed(day: Weekday) -> Self {
        Self { day, mode: HoursMode::Closed, open: String::new(), close: String::new() }
    }

    /// Seeded from a stated day.
    #[must_use]
    pub fn from_day_hours(day: &DayHours) -> Self {
        let (open, close) = match &day.mode {
            HoursMode::Specific { open_minutes, close_minutes } => (
                open_minutes.map(format_minutes).unwrap_or_default(),
                close_minutes.map(format_minutes).unwrap_or_default(),
            ),
            _ => (String::new(), String::new()),
        };
        Self { day: day.day, mode: day.mode.clone(), open, close }
    }

    /// The mode this row saves: specific hours re-read from
    /// the time boxes, every other mode as it stands.
    #[must_use]
    pub fn saved_mode(&self) -> HoursMode {
        match &self.mode {
            HoursMode::Specific { .. } => HoursMode::Specific {
                open_minutes: parse_hhmm(&self.open),
                close_minutes: parse_hhmm(&self.close),
            },
            other => other.clone(),
        }
    }

    /// Whether a specific-hours row's boxes hold a usable
    /// interval: open inside the day, close at or before
    /// midnight, ends different.
    #[must_use]
    pub fn interval_valid(&self) -> bool {
        !matches!(self.mode, HoursMode::Specific { .. })
            || self.saved_mode().valid_interval().is_some()
    }
}

/// The hours editor's draft: one row per weekday in native
/// order, seeded from the profile. Days the profile never
/// stated start closed, which is what an absent day means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoursDraft {
    /// Seven rows, Sunday first.
    pub days: Vec<DayForm>,
    /// Free-text note under the hours, as typed.
    pub note: String,
}

impl Default for HoursDraft {
    fn default() -> Self {
        Self {
            days: Weekday::WEEK.iter().map(|day| DayForm::closed(*day)).collect(),
            note: String::new(),
        }
    }
}

impl HoursDraft {
    /// Seeded from a profile's stated hours.
    #[must_use]
    pub fn from_profile(profile: &BusinessProfile) -> Self {
        let mut draft = Self::default();
        for stated in &profile.hours {
            if let Some(row) = draft.days.iter_mut().find(|row| row.day == stated.day) {
                *row = DayForm::from_day_hours(stated);
            }
        }
        draft
    }

    /// Why the draft cannot save yet; `None` when it can.
    /// The egui editor's wording for the same refusal.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        self.days.iter().any(|day| !day.interval_valid()).then_some("business.own_hours_invalid")
    }
}

/// Which own-profile field one edit row belongs to, the
/// egui editor's per-field rhythm: the summary shows every
/// field with its own Edit pill, committing one field sends
/// only that field's delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProfileField {
    /// Business name (the account name).
    Name,
    /// Description.
    Description,
    /// Email.
    Email,
    /// Address.
    Address,
    /// Websites (two boxes at most).
    Websites,
    /// Categories.
    Categories,
    /// Opening hours (drills to the hours page).
    Hours,
}

impl ProfileField {
    /// The field's small label in `locale` through the
    /// catalog's business field table.
    #[must_use]
    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Name => text("business.business_name", locale, self.label()),
            Self::Description => text("business.description", locale, self.label()),
            Self::Email => text("business.email", locale, self.label()),
            Self::Address => text("business.address", locale, self.label()),
            Self::Websites => text("business.websites", locale, self.label()),
            Self::Categories => text("business.categories", locale, self.label()),
            Self::Hours => text("business.hours", locale, self.label()),
        }
    }

    /// The field's small label, the native panel's voice.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Business name",
            Self::Description => "Description",
            Self::Email => "Email",
            Self::Address => "Address",
            Self::Websites => "Website",
            Self::Categories => "Categories",
            Self::Hours => "Opening hours",
        }
    }
}

/// The business category directory as the caller fetched
/// it: the pickable names once landed, the in-flight and
/// failed standings beside them, so the editor never reads
/// an unlanded directory as no categories to add. A
/// directory fetched earlier survives a failed refresh.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CategoryDirectory {
    /// Pickable category names, in directory order.
    pub names: Vec<String>,
    /// A fetch stands in flight.
    pub loading: bool,
    /// The last fetch failure, in user words.
    pub failed: Option<String>,
    /// A fetch has landed at least once.
    pub landed: bool,
}

/// The own business profile editor's draft: every field the
/// profile delta can carry, seeded from the fetched own
/// profile. The business name is the account name and saves
/// through the push-name path; the caller routes it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileDraft {
    /// The business name (the account name).
    pub name: String,
    /// Description as typed.
    pub description: String,
    /// Email as typed.
    pub email: String,
    /// Address as typed.
    pub address: String,
    /// Website boxes, one entry per box ([`MAX_WEBSITES`] at
    /// most). A trailing empty entry is a box the add-another
    /// line just opened.
    pub websites: Vec<String>,
    /// Category names kept ([`MAX_CATEGORIES`] at most),
    /// seeded from the profile and added from the fetched
    /// category directory, the egui editor's chips.
    pub categories: Vec<String>,
}

impl ProfileDraft {
    /// Seeded from the fetched own profile. Only the native
    /// caps seed: a profile carrying more websites or
    /// categories keeps the extras server-side and the
    /// caller's delta re-appends them, the egui form's rule,
    /// so the editor never paints a box or chip whose edit
    /// the delta would silently drop.
    #[must_use]
    pub fn from_profile(profile: &BusinessProfile) -> Self {
        Self {
            name: profile.name.clone(),
            description: profile.description.clone(),
            email: profile.email.clone().unwrap_or_default(),
            address: profile.address.clone().unwrap_or_default(),
            websites: profile.websites.iter().take(MAX_WEBSITES).cloned().collect(),
            categories: profile.categories.iter().take(MAX_CATEGORIES).cloned().collect(),
        }
    }

    /// Adds one directory category while under the native
    /// cap. Returns whether it joined: a name already kept
    /// and a fourth category refuse, the egui editor's rule.
    pub fn add_category(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty()
            || self.categories.len() >= MAX_CATEGORIES
            || self.categories.iter().any(|kept| kept == name)
        {
            return false;
        }
        self.categories.push(name.to_owned());
        true
    }

    /// The directory names this draft may still add, in
    /// directory order: the kept names leave the offered
    /// row, a repeated directory name offers once, and at
    /// the native cap nothing offers, the egui editor.
    #[must_use]
    pub fn offered_categories<'a>(&self, directory: &'a CategoryDirectory) -> Vec<&'a str> {
        if self.categories.len() >= MAX_CATEGORIES {
            return Vec::new();
        }
        let mut offered: Vec<&str> = Vec::new();
        for name in &directory.names {
            let name = name.trim();
            if !name.is_empty()
                && !self.categories.iter().any(|kept| kept == name)
                && !offered.contains(&name)
            {
                offered.push(name);
            }
        }
        offered
    }

    /// Opens another website box while under the native cap.
    /// Returns whether a box opened.
    pub fn add_website_box(&mut self) -> bool {
        if self.websites.len() >= MAX_WEBSITES {
            return false;
        }
        self.websites.push(String::new());
        true
    }

    /// Why the draft cannot save yet; `None` when it can.
    /// The egui editor's refusals, in its wording: the name
    /// cannot empty, a stated email must be one plain
    /// address, a stated website must be one plain address.
    /// The editor rules are stricter than the link-opener
    /// rules below: a remote profile's stated site still
    /// opens, but the own editor never saves a host with
    /// no dot or a domain with a doubled or edge dot.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("business.own_name_empty");
        }
        let email = self.email.trim();
        if !email.is_empty() && !valid_email(email) {
            return Some("business.own_email_invalid");
        }
        if self
            .websites
            .iter()
            .map(|site| site.trim())
            .filter(|site| !site.is_empty())
            .any(|site| !valid_website(site))
        {
            return Some("business.own_website_invalid");
        }
        None
    }
}

/// Whether an email draft is one plain address, the egui
/// own business editor's rule (`valid_email` in the egui
/// state): no parameters, no second recipient, no
/// whitespace or control characters, and a dotted domain
/// with no doubled or edge dot. Stricter than
/// [`email_target`], which only decides whether a remote
/// profile's stated address may open.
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

/// Whether a website draft is one plain web address, the
/// egui own business editor's rule (`valid_website` in
/// the egui state): http or https when a scheme is
/// stated, a dotted host of plain labels, and no
/// whitespace or control characters anywhere. Stricter
/// than [`website_target`], which only decides whether a
/// remote profile's stated site may open.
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
        && host.split('.').all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

/// The OS target for one business website value, or `None`
/// when the value names a scheme this surface will not hand
/// to the OS. Only http and https open; a scheme-less value
/// takes https. A business profile is remote data: a refused
/// value renders as plain text instead of a link. Ported
/// from the egui business section.
#[must_use]
pub fn website_target(site: &str) -> Option<String> {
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

/// The OS target for one business email value, or `None`
/// when the value is not a single plain address: a value
/// carrying mailto parameters or a second recipient must not
/// smuggle a prefilled message past the click. Ported from
/// the egui business section.
#[must_use]
pub fn email_target(email: &str) -> Option<String> {
    let (local, domain) = email.split_once('@')?;
    let plain = |part: &str, extra: &[char]| {
        !part.is_empty()
            && part.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(c, '.' | '-' | '_' | '+' | '%')
                    || extra.contains(&c)
            })
    };
    if !plain(local, &['\'']) || !plain(domain, &[]) || !domain.contains('.') {
        return None;
    }
    Some(format!("mailto:{email}"))
}

/// The catalog item editor's draft (own catalog): the native
/// Add new item form. Price stays text as typed; the caller
/// parses it against the account currency on save, this
/// module never guesses a currency.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProductDraft {
    /// Product id being edited; `None` adds a new item.
    pub id: Option<String>,
    /// Item name as typed.
    pub name: String,
    /// Price as typed, in the account currency.
    pub price: String,
    /// Description as typed.
    pub description: String,
    /// Link as typed (optional in the native form).
    pub link: String,
    /// Item code as typed (optional in the native form).
    pub item_code: String,
    /// Whether the item is hidden from customers.
    pub hidden: bool,
}

impl ProductDraft {
    /// Seeded from a standing item for the editor. The
    /// price box carries the regular price, never the sale
    /// price: seeding the sale price would rewrite the
    /// item's price the moment the draft saved. Link and
    /// item code have no wire field in this client, so they
    /// open empty rather than invented.
    #[must_use]
    pub fn from_product(product: &Product) -> Self {
        Self {
            id: Some(product.id.clone()),
            name: product.name.clone().unwrap_or_default(),
            price: product
                .price_amount_1000
                .map(|price| {
                    format_money(price, product.price_currency.as_deref().unwrap_or_default())
                })
                .unwrap_or_default(),
            description: product.description.clone().unwrap_or_default(),
            link: String::new(),
            item_code: String::new(),
            hidden: product.hidden,
        }
    }

    /// Why the draft cannot save yet, as a catalog key
    /// [`validation_error_text`] resolves; `None` when it
    /// can. The native form requires a name and a price;
    /// a stated price must read as one non-negative number
    /// (the seeded currency code and grouping commas ride
    /// along) and a stated link as one plain address, the
    /// profile editor's refusals.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("business.item_name_required");
        }
        let price = self.price.trim();
        if price.is_empty() {
            return Some("business.item_price_required");
        }
        if !price_reads_as_number(price) {
            return Some("business.item_price_invalid");
        }
        let link = self.link.trim();
        if !link.is_empty() && !valid_website(link) {
            return Some("business.item_link_invalid");
        }
        None
    }
}

/// Whether one typed price reads as a single non-negative
/// number: an optional leading currency code, digits with
/// grouping commas, and at most one decimal point with
/// digits on both sides. Signs, exponents and second
/// numbers refuse, so a save never guesses at the amount.
fn price_reads_as_number(price: &str) -> bool {
    let amount = match price.split_once(' ') {
        Some((code, rest)) if !code.is_empty() && code.chars().all(|c| c.is_ascii_alphabetic()) => {
            rest.trim()
        }
        _ => price,
    };
    let ungrouped: String = amount.chars().filter(|c| *c != ',').collect();
    let mut parts = ungrouped.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    parts.next().is_none()
        && !whole.is_empty()
        && whole.chars().all(|c| c.is_ascii_digit())
        && fraction.is_none_or(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))
}

// ----------------------------------------------------------------
// Actions
// ----------------------------------------------------------------

/// Which text field asks for focus. Editing belongs to the
/// caller's text field; these rows only paint and ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FieldId {
    /// Catalog search.
    CatalogSearch,
    /// Orders search.
    OrdersSearch,
    /// Cart order note.
    CartNote,
    /// Away message text.
    AwayMessage,
    /// Greeting message text.
    GreetingMessage,
    /// Quick reply message.
    QuickReplyMessage,
    /// Quick reply shortcut.
    QuickReplyShortcut,
    /// Quick reply keywords.
    QuickReplyKeywords,
    /// Label name.
    LabelName,
    /// Lists create name.
    ListsName,
    /// Lists member picker search.
    ListsPickerSearch,
    /// One own-profile field.
    Profile(ProfileField),
    /// One website box by index.
    Website(usize),
    /// One day's open time, by Sunday-first index.
    HoursOpen(usize),
    /// One day's close time, by Sunday-first index.
    HoursClose(usize),
    /// Hours note.
    HoursNote,
    /// Catalog item name.
    ProductName,
    /// Catalog item price.
    ProductPrice,
    /// Catalog item description.
    ProductDescription,
    /// Catalog item link.
    ProductLink,
    /// Catalog item code.
    ProductCode,
}

/// Which search field a clear tap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchTarget {
    /// Catalog search.
    Catalog,
    /// Orders search.
    Orders,
    /// Lists member picker search.
    ListsPicker,
}

/// Which automatic message a tap belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AutoKind {
    /// Away message.
    Away,
    /// Greeting message.
    Greeting,
}

/// Everything these surfaces can ask the caller to do. State
/// mutations [`BusinessState::apply`] can settle are reported
/// the same way as the ones only the caller can run, so
/// render stays stateless and ownership stays in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BusinessAction {
    /// Open a page (a tools row, a drill row).
    OpenPage(BusinessPage),
    /// Header back arrow.
    Back,
    /// A text field asks for focus and editing.
    FocusField(FieldId),
    /// Clear a search field.
    ClearSearch(SearchTarget),
    /// Retry the catalog fetch (the failed view, or a partial
    /// failure over content).
    RetryCatalog,
    /// Load the next catalog page (the load-more row; after a
    /// failed page this row is that page's retry).
    LoadMoreCatalog,
    /// Retry the collections fetch over standing content.
    RetryCollections,
    /// Open one product's detail page.
    OpenProduct(String),
    /// Message the business about the open product (the
    /// detail page's message action; the caller opens the
    /// chat with the product quoted).
    MessageBusiness(String),
    /// Add one product to the cart (catalog row or detail).
    AddToCart(String),
    /// Set one cart line's quantity; zero removes the line.
    SetCartQuantity {
        /// The line's product id.
        product_id: String,
        /// The new quantity.
        quantity: u32,
    },
    /// Remove one cart line outright.
    RemoveCartItem(String),
    /// Place the order: the caller sends the order message
    /// with the cart and its note.
    PlaceOrder,
    /// Open one order's details.
    OpenOrder(String),
    /// Retry the open order's details fetch.
    RetryOrder,
    /// Accept or decline the open order; the caller sends the
    /// status update. `true` accepts.
    SetOrderAccepted(bool),
    /// Expand or collapse the week's hours under the status
    /// row.
    ToggleHoursExpanded,
    /// Open a link line's OS target (website or mailto); the
    /// target was validated by [`website_target`] or
    /// [`email_target`] before it could paint as a link.
    OpenLink(String),
    /// Share the business profile (the identity circle).
    ShareProfile,
    /// Add the business as a contact (the identity circle).
    AddContact,
    /// Edit one own-profile field (its Edit pill).
    EditProfileField(ProfileField),
    /// Open another website box in the profile editor.
    AddWebsiteBox,
    /// Remove one category from the profile draft.
    RemoveCategory(String),
    /// Add one directory category to the profile draft.
    AddCategory(String),
    /// Retry the category directory fetch.
    RetryCategories,
    /// Save the own profile draft; the caller sends the delta.
    SaveProfile,
    /// Retry the own profile fetch.
    RetryProfile,
    /// Pick one day's hours mode in the hours editor.
    SetDayMode {
        /// Sunday-first day index.
        day_index: usize,
        /// The picked mode (specific hours keeps the boxes).
        mode: HoursMode,
    },
    /// Save the hours draft; the caller sends the delta.
    SaveHours,
    /// Flip an automatic message's send switch.
    ToggleAutoMessage(AutoKind),
    /// Pick the away schedule.
    SetAwaySchedule(AwaySchedule),
    /// Pick an automatic message's recipients. A choice that
    /// [`Recipients::needs_list`] also asks the caller for
    /// its contact picker.
    SetRecipients {
        /// Which message.
        kind: AutoKind,
        /// The picked choice.
        recipients: Recipients,
    },
    /// Save an automatic message page.
    SaveAutoMessage(AutoKind),
    /// Open the quick reply editor on one reply, or on a new
    /// one (`None`).
    EditQuickReply(Option<String>),
    /// Save the quick reply draft.
    SaveQuickReply,
    /// Delete the quick reply being edited; confirmation is
    /// the caller's.
    DeleteQuickReply,
    /// Open the label editor on one label, or on a new one
    /// (`None`).
    EditLabel(Option<String>),
    /// Pick the label draft's color.
    SetLabelColor(i32),
    /// Save the label draft.
    SaveLabel,
    /// Delete the label being edited; confirmation is the
    /// caller's.
    DeleteLabel,
    /// Filter the chat list by one label (the labels list
    /// row body).
    FilterByLabel(String),
    /// Open the lists member picker over the create page.
    OpenListsPicker,
    /// Toggle one chat in the lists create draft.
    ToggleListsPick(ChatId),
    /// Remove one picked chat from the lists create draft.
    RemoveListsPick(ChatId),
    /// Open the emoji picker for the lists name field; a
    /// pick appends to the name, the egui rule.
    PickListsEmoji,
    /// Create the list from the draft; the caller saves
    /// it and tags the picked chats.
    CreateList,
    /// Open the catalog item editor on one item, or on a new
    /// one (`None`, own catalog only).
    EditCatalogItem(Option<String>),
    /// Flip the catalog item draft's hidden switch.
    ToggleProductHidden,
    /// Save the catalog item draft.
    SaveCatalogItem,
    /// Delete the catalog item being edited; confirmation is
    /// the caller's.
    DeleteCatalogItem,
    /// Add a payment method; only offered while payments are
    /// available.
    AddPaymentMethod,
    /// Open one payment method.
    OpenPaymentMethod(String),
    /// Open one payment history record.
    OpenPaymentRecord(String),
}

/// Callback into the caller entity, one action per tap. A
/// plain function pointer, like `media::MediaHandler`.
pub type BusinessHandler<T> = fn(&mut T, BusinessAction, &mut Context<T>);

// ----------------------------------------------------------------
// State
// ----------------------------------------------------------------

/// The lists create draft, the egui `ListsCreateDraft`:
/// the name as typed, the picked chats in pick order,
/// and the member picker standing over the page with
/// its search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListsCreateDraft {
    /// List name as typed.
    pub name: String,
    /// Picked chats, in pick order.
    pub picked: Vec<ChatId>,
    /// The member picker stands over the create page.
    pub picker_open: bool,
    /// Member picker search as typed.
    pub picker_search: String,
}

/// One row the lists member picker offers: a person or
/// a group the caller resolved from its roster. Locked
/// and archived chats and channels never reach it, the
/// egui `lists_create_roster` rule the caller applies.
#[derive(Clone)]
pub struct ListsRosterRow {
    /// The chat the row toggles.
    pub chat_id: ChatId,
    /// Display name.
    pub name: String,
    /// A group row paints the group avatar form.
    pub group: bool,
    /// Avatar tint seed.
    pub avatar_seed: u8,
    /// Profile photo, when the roster carries one.
    pub photo: Option<ImageSource>,
}

/// Business state the caller entity owns: the open page, the
/// searches, the cart, the automatic messages and the editor
/// drafts. Loaded data (catalog, profile, orders, labels,
/// quick replies, payments) stays with the caller and is
/// passed per frame in [`BusinessProps`], so it can be
/// rebuilt without stale copies.
#[derive(Debug, Clone, Default)]
pub struct BusinessState {
    /// The open page.
    pub page: BusinessPage,
    /// Catalog search text as typed.
    pub catalog_query: String,
    /// Orders search text as typed.
    pub orders_query: String,
    /// The product whose detail page stands open.
    pub open_product_id: Option<String>,
    /// The order whose details stand open.
    pub open_order_id: Option<String>,
    /// The week's hours stand expanded under the status row.
    pub hours_expanded: bool,
    /// The cart for the business being browsed.
    pub cart: Cart,
    /// Away message settings.
    pub away: AutoMessage,
    /// Greeting message settings.
    pub greeting: AutoMessage,
    /// Own profile editor draft.
    pub profile_draft: ProfileDraft,
    /// Hours editor draft.
    pub hours_draft: HoursDraft,
    /// Quick reply editor draft.
    pub quick_reply_draft: QuickReplyDraft,
    /// Label editor draft.
    pub label_draft: LabelDraft,
    /// Lists create draft.
    pub lists_create: ListsCreateDraft,
    /// Catalog item editor draft.
    pub product_draft: ProductDraft,
    /// The field the caller's text field is editing, for the
    /// accent edge.
    pub focused: Option<FieldId>,
    /// A save is in flight; save buttons rest disabled and
    /// the page says so instead of double-sending.
    pub saving: bool,
    /// The last save's failure, in user words, shown inside
    /// the editor that attempted it.
    pub save_failed: Option<String>,
    /// Scroll state of the catalog list past the
    /// virtualization line, persistent across frames.
    pub catalog_scroll: crate::r#virtual::VariableScroll,
    /// Scroll state of the cart list past the line.
    pub cart_scroll: crate::r#virtual::VariableScroll,
    /// Scroll state of the orders list past the line.
    pub orders_scroll: crate::r#virtual::VariableScroll,
    /// Scroll state of the quick replies list past the line.
    pub quick_scroll: crate::r#virtual::VariableScroll,
    /// Scroll state of the labels list past the line.
    pub labels_scroll: crate::r#virtual::VariableScroll,
    /// Scroll state of the payments list past the line.
    pub payments_scroll: crate::r#virtual::VariableScroll,
    /// Standing scroll below the virtualization line,
    /// keyed by page identity so another business or
    /// page opens at the top at any count.
    pub standing_scroll: crate::r#virtual::StandingScroll,
}

impl BusinessState {
    /// The automatic message settings for a kind.
    #[must_use]
    pub fn auto_message(&self, kind: AutoKind) -> &AutoMessage {
        match kind {
            AutoKind::Away => &self.away,
            AutoKind::Greeting => &self.greeting,
        }
    }

    fn auto_message_mut(&mut self, kind: AutoKind) -> &mut AutoMessage {
        match kind {
            AutoKind::Away => &mut self.away,
            AutoKind::Greeting => &mut self.greeting,
        }
    }

    /// Fold one tap into the state. Returns `true` when the
    /// action settled here (navigation, a toggle, a picker, a
    /// cart quantity); `false` hands the action back to the
    /// caller, which owns the account, the sends and the OS.
    /// Two cases deserve care:
    ///
    /// * A recipients pick that [`Recipients::needs_list`]
    ///   hands back unsettled for the caller's contact
    ///   picker; the standing choice moves only once the
    ///   picker confirms, so a cancelled picker (or no
    ///   picker at all) leaves the page as it stood.
    /// * `AddToCart` needs the product itself, which lives in
    ///   the caller's catalog data; the caller adds it with
    ///   [`Cart::add`] and opens the cart or not, its call.
    pub fn apply(&mut self, action: BusinessAction) -> bool {
        match action {
            BusinessAction::OpenPage(page) => {
                self.page = page;
                self.save_failed = None;
                true
            }
            BusinessAction::Back
                if self.page == BusinessPage::ListsCreate && self.lists_create.picker_open =>
            {
                self.lists_create.picker_open = false;
                true
            }
            BusinessAction::Back => match self.page.parent() {
                Some(parent) => {
                    self.page = parent;
                    self.save_failed = None;
                    true
                }
                None => false,
            },
            BusinessAction::FocusField(field) => {
                self.focused = Some(field);
                true
            }
            BusinessAction::ClearSearch(target) => {
                match target {
                    SearchTarget::Catalog => self.catalog_query.clear(),
                    SearchTarget::Orders => self.orders_query.clear(),
                    SearchTarget::ListsPicker => self.lists_create.picker_search.clear(),
                }
                true
            }
            BusinessAction::OpenProduct(id) => {
                self.open_product_id = Some(id);
                self.page = BusinessPage::ProductDetail;
                true
            }
            BusinessAction::SetCartQuantity { product_id, quantity } => {
                self.cart.set_quantity(&product_id, quantity);
                true
            }
            BusinessAction::RemoveCartItem(id) => {
                self.cart.remove(&id);
                true
            }
            BusinessAction::OpenOrder(id) => {
                self.open_order_id = Some(id);
                self.page = BusinessPage::OrderDetail;
                true
            }
            BusinessAction::ToggleHoursExpanded => {
                self.hours_expanded = !self.hours_expanded;
                true
            }
            BusinessAction::AddWebsiteBox => {
                self.profile_draft.add_website_box();
                true
            }
            BusinessAction::RemoveCategory(name) => {
                self.profile_draft.categories.retain(|c| c != &name);
                true
            }
            BusinessAction::AddCategory(name) => {
                self.profile_draft.add_category(&name);
                true
            }
            BusinessAction::SetDayMode { day_index, mode } => {
                if let Some(day) = self.hours_draft.days.get_mut(day_index) {
                    // Picking specific hours keeps the typed
                    // boxes; leaving it clears them, the egui
                    // mode picker's rule.
                    if !matches!(mode, HoursMode::Specific { .. }) {
                        day.open.clear();
                        day.close.clear();
                    }
                    day.mode = mode;
                }
                true
            }
            BusinessAction::ToggleAutoMessage(kind) => {
                let message = self.auto_message_mut(kind);
                message.enabled = !message.enabled;
                true
            }
            BusinessAction::SetAwaySchedule(schedule) => {
                self.away.schedule = schedule;
                true
            }
            BusinessAction::SetRecipients { kind, recipients } if !recipients.needs_list() => {
                self.auto_message_mut(kind).recipients = recipients;
                true
            }
            BusinessAction::OpenListsPicker => {
                self.lists_create.picker_open = true;
                true
            }
            BusinessAction::ToggleListsPick(chat_id) => {
                if self.lists_create.picked.contains(&chat_id) {
                    self.lists_create.picked.retain(|picked| *picked != chat_id);
                } else {
                    self.lists_create.picked.push(chat_id);
                }
                true
            }
            BusinessAction::RemoveListsPick(chat_id) => {
                self.lists_create.picked.retain(|picked| *picked != chat_id);
                true
            }
            BusinessAction::SetLabelColor(color) => {
                self.label_draft.color = color;
                true
            }
            BusinessAction::ToggleProductHidden => {
                self.product_draft.hidden = !self.product_draft.hidden;
                true
            }
            // Everything else runs in the caller: fetches,
            // sends, saves, deletes, links, pickers and the
            // chat list filter.
            _ => false,
        }
    }
}

// ----------------------------------------------------------------
// Props
// ----------------------------------------------------------------

/// Everything one frame of the business surfaces paints.
/// Every list is the caller's; an empty list renders its
/// empty state, never invented business data.
#[derive(Clone, Copy)]
pub struct BusinessProps<'a> {
    /// Tokens for the active scheme.
    pub theme: Theme,
    /// Caller-owned business state.
    pub state: &'a BusinessState,
    /// Whether this is the account's own business (tools,
    /// editors, own catalog) or another business being
    /// browsed (profile section, catalog, cart).
    pub own: bool,
    /// The business's display name, the retailer line and
    /// catalog header voice.
    pub business_name: &'a str,
    /// The browsed business's chat, the catalog and cart
    /// scroll identity; `None` stands for the account's
    /// own business. The display name never keys scroll:
    /// two businesses can share one.
    pub business_chat: Option<ChatId>,
    /// Where the profile fetch stands.
    pub profile: &'a ProfileLoad,
    /// The catalog as loaded so far.
    pub catalog: &'a CatalogData,
    /// Orders, newest first.
    pub orders: &'a [OrderSummary],
    /// The open order's details load state, while the order
    /// detail page stands open.
    pub order_load: Option<&'a OrderLoad>,
    /// Quick replies in synced order.
    pub quick_replies: &'a [QuickReply],
    /// Labels with their chat counts; the list sorts by name.
    pub labels: &'a [Label],
    /// The category directory the own profile editor
    /// offers under its kept chips.
    pub category_directory: &'a CategoryDirectory,
    /// People and groups the lists member picker offers,
    /// in roster order; empty outside the create page.
    pub lists_roster: &'a [ListsRosterRow],
    /// Where payments stand for this account.
    pub payments: &'a PaymentsAvailability,
    /// Payment methods, while payments are available.
    pub payment_methods: &'a [PaymentMethod],
    /// Payment history, newest first.
    pub payment_history: &'a [PaymentRecord],
    /// Where placing an order from the cart stands.
    pub order_placement: &'a BusinessActionAvailability,
    /// Where accepting or declining an order stands.
    pub order_update: &'a BusinessActionAvailability,
    /// Where saving or deleting a catalog item stands.
    pub catalog_edit: &'a BusinessActionAvailability,
    /// Where saving an away or greeting message stands.
    pub automatic_messages: &'a BusinessActionAvailability,
    /// The caller's local weekday and minute, for the
    /// open/closed status row; `None` paints no status row
    /// rather than a guessed one.
    pub now: Option<(Weekday, u32)>,
    /// Content width the product image sizes off, padding
    /// excluded.
    pub width: f32,
    /// Locale the labels and lists surfaces resolve in,
    /// and the business strings whose catalog keys
    /// already stand. The remaining business wording
    /// still paints its English source strings.
    pub locale: Locale,
}

impl<'a> BusinessProps<'a> {
    /// The open product, resolved from the catalog data
    /// (flat list first, then collections).
    #[must_use]
    pub fn open_product(&self) -> Option<&'a Product> {
        self.catalog.product(self.state.open_product_id.as_deref()?)
    }

    /// The open order's summary, resolved from the list.
    #[must_use]
    pub fn open_order(&self) -> Option<&'a OrderSummary> {
        let id = self.state.open_order_id.as_deref()?;
        self.orders.iter().find(|o| o.id == id)
    }
}

// ----------------------------------------------------------------
// Render helpers
// ----------------------------------------------------------------

/// A round icon control: hit target, hover wash, one action.
fn icon_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: &'static str,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    icon_button_enabled(theme, id, icon, label, true, action, weak, on_action)
}

/// [`icon_button`] with its enabled state: a disabled
/// control rests faint and answers no click, so a stepper
/// at its cap looks capped instead of silently refusing.
#[allow(clippy::too_many_arguments)]
fn icon_button_enabled<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    label: &'static str,
    enabled: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let ink = if enabled { theme.colors.text_primary } else { theme.colors.text_faint };
    let button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .child(icons::element_resting(icon, icons::SIZE_MENU, ink));
    if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.bg(theme.colors.bg_search.gpui()))
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else {
        button
    }
}

/// A pill action button; disabled rests in the search rung
/// and answers no click, so a blocked save looks blocked.
fn pill_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    enabled: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let button = div()
        .id(id)
        .px(px(theme.spacing.s5))
        .py(px(theme.spacing.s2_5))
        .rounded(px(theme.radius.button_medium))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .child(label);
    if enabled {
        button
            .bg(colors.accent.gpui())
            .text_color(colors.on_accent.gpui())
            .cursor_pointer()
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else {
        button.bg(colors.bg_search.gpui()).text_color(colors.text_faint.gpui())
    }
}

/// A quiet text button for secondary actions.
fn text_button<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    danger: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    text_button_enabled(theme, id, label, danger, true, action, weak, on_action)
}

/// [`text_button`] with its enabled state: disabled rests
/// faint and answers no click, the pill button's rule, so
/// a secondary action beside a disabled primary (Decline
/// while an order update saves) cannot still fire.
#[allow(clippy::too_many_arguments)]
fn text_button_enabled<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    danger: bool,
    enabled: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let ink = if !enabled {
        colors.text_faint
    } else if danger {
        colors.danger
    } else {
        colors.accent
    };
    let button = div()
        .id(id)
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .rounded(px(theme.radius.button_medium))
        .text_color(ink.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .child(label);
    if enabled {
        button
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else {
        button
    }
}

/// A search pill: search icon, query or placeholder, clear control
/// while a query stands. Editing is the caller's text field.
#[allow(clippy::too_many_arguments)]
fn search_field<T: 'static>(
    theme: Theme,
    id: &'static str,
    query: &str,
    placeholder: &'static str,
    field: FieldId,
    target: SearchTarget,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let empty = query.is_empty();
    let mut row = div()
        .id(id)
        .h(px(theme.layout.search_pill))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .bg(colors.bg_search.gpui())
        .cursor_pointer()
        .child(icons::element_resting(Icon::Search, icons::SIZE_MENU, colors.text_secondary))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder.to_string() } else { query.to_string() }),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            BusinessAction::FocusField(field),
            false,
        ));
    if !empty {
        row = row.child(
            div()
                .id((id, 1usize))
                .size(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(icons::element_resting(Icon::X, icons::SIZE_ROW, colors.text_secondary))
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    BusinessAction::ClearSearch(target),
                    false,
                )),
        );
    }
    row
}

/// One labelled form field. The value paints as the caller
/// holds it; a tap asks for focus and the caller's text
/// field edits. Focused fields wear the accent edge.
#[allow(clippy::too_many_arguments)]
fn form_field<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    value: &str,
    placeholder: &'static str,
    field: FieldId,
    focused: Option<FieldId>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let colors = theme.colors;
    let empty = value.is_empty();
    div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(label),
        )
        .child(
            div()
                .id(id)
                .min_h(px(theme.layout.search_pill))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .rounded(px(theme.radius.small))
                .bg(colors.bg_search.gpui())
                .border_1()
                .border_color(
                    if focused == Some(field) { colors.accent } else { colors.border }.gpui(),
                )
                .cursor_pointer()
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(
                            if empty { colors.text_secondary } else { colors.text_primary }.gpui(),
                        )
                        .child(if empty { placeholder.to_string() } else { value.to_string() }),
                )
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    BusinessAction::FocusField(field),
                    false,
                )),
        )
}

/// The switch itself, shared by every toggle row.
fn switch(theme: Theme, on: bool) -> Div {
    let colors = theme.colors;
    div()
        .w(px(40.0))
        .h(px(24.0))
        .flex_none()
        .relative()
        .rounded_full()
        .bg(if on { colors.accent } else { colors.bg_search }.gpui())
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .left(px(if on { 18.0 } else { 2.0 }))
                .size(px(20.0))
                .rounded_full()
                .bg(colors.popup.gpui())
                .border_1()
                .border_color(colors.hairline.gpui()),
        )
}

/// A toggle row: label and optional caption left, switch
/// right, whole row tappable.
#[allow(clippy::too_many_arguments)]
fn toggle_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &'static str,
    caption: Option<&'static str>,
    on: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body))
                        .text_color(colors.text_primary.gpui())
                        .child(label),
                )
                .when_some(caption, |col, caption| {
                    col.child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(caption),
                    )
                }),
        )
        .child(switch(theme, on))
        .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
}

/// A radio row: label left, the standing choice checked at
/// the right, the native picker anatomy.
#[allow(clippy::too_many_arguments)]
fn radio_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    caption: Option<String>,
    selected: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body))
                        .text_color(colors.text_primary.gpui())
                        .child(label),
                )
                .when_some(caption, |col, caption| {
                    col.child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(caption),
                    )
                }),
        )
        .child(
            div()
                .size(px(20.0))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(if selected { colors.accent } else { colors.text_faint }.gpui())
                .flex()
                .items_center()
                .justify_center()
                .when(selected, |ring| {
                    ring.child(div().size(px(10.0)).rounded_full().bg(colors.accent.gpui()))
                }),
        )
        .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
}

/// A navigation row: icon seat, title and subtitle, the
/// chevron at the right edge. A disabled row rests in the
/// faint voice and answers no click (payments while
/// unavailable), so a blocked door looks blocked.
#[allow(clippy::too_many_arguments)]
fn nav_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    icon: Icon,
    title: String,
    subtitle: Option<String>,
    enabled: bool,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let row = div()
        .id(id)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .child(
            div()
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    icon,
                    icons::SIZE_MENU,
                    if enabled { colors.text_secondary } else { colors.text_faint },
                )),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .text_size(px(theme.type_scale.body))
                        .text_color(
                            if enabled { colors.text_primary } else { colors.text_faint }.gpui(),
                        )
                        .child(title),
                )
                .when_some(subtitle, |col, subtitle| {
                    col.child(
                        div()
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_secondary.gpui())
                            .child(subtitle),
                    )
                }),
        )
        .child(icons::element_resting(Icon::ChevronRight, icons::SIZE_MENU, colors.text_faint));
    if enabled {
        row.cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
    } else {
        row
    }
}

/// A section label over a group of rows, the native small
/// caps voice without the caps.
fn section_label(theme: Theme, label: &'static str) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s5))
        .pb(px(theme.spacing.s2))
        .text_size(px(theme.type_scale.caption))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.text_secondary.gpui())
        .child(label)
}

/// A hairline between sections, inset like the rows.
fn divider(theme: Theme) -> Div {
    div()
        .mx(px(theme.spacing.s4))
        .my(px(theme.spacing.s2))
        .h(px(1.0))
        .bg(theme.colors.border.gpui())
}

/// Prose at the row inset: captions and explanations in the
/// secondary voice.
fn prose(theme: Theme, text: String) -> Div {
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s1))
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .text_color(theme.colors.text_secondary.gpui())
        .child(text)
}

/// The native empty state: icon disc, centred title over
/// its caption, nothing else, centred in the space given.
fn empty_state(theme: Theme, icon: Icon, title: &'static str, body: &'static str) -> Div {
    let colors = theme.colors;
    div()
        .flex_1()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(theme.spacing.s2))
        .px(px(theme.spacing.s6))
        .py(px(theme.spacing.s6))
        .child(
            div()
                .size(px(64.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(icon, icons::SIZE_LARGE, colors.text_secondary)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.heading))
                .text_color(colors.text_primary.gpui())
                .child(title),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body2))
                .line_height(px(theme.type_scale.leading_body2))
                .text_color(colors.text_secondary.gpui())
                .child(body),
        )
}

/// Loading rows: neutral blocks at row geometry, so a fetch
/// in flight never reads as an empty list and layout does
/// not shift when the answer lands.
fn loading_rows(theme: Theme, count: usize) -> Div {
    let colors = theme.colors;
    let rows: Vec<Div> = (0..count)
        .map(|_| {
            div()
                .h(px(PRODUCT_ROW_H))
                .px(px(theme.spacing.s4))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .size(px(PRODUCT_THUMB))
                        .flex_none()
                        .rounded(px(theme.radius.micro))
                        .bg(colors.bg_tile.gpui()),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.s2))
                        .child(
                            div()
                                .h(px(12.0))
                                .w(px(160.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(colors.bg_tile.gpui()),
                        )
                        .child(
                            div()
                                .h(px(10.0))
                                .w(px(96.0))
                                .rounded(px(theme.radius.tiny))
                                .bg(colors.bg_tile.gpui()),
                        ),
                )
        })
        .collect();
    div().flex().flex_col().py(px(theme.spacing.s2)).children(rows)
}

/// A failed fetch in place: the honest line and its retry,
/// instead of stranding the view until a reopen.
fn failed_state<T: 'static>(
    theme: Theme,
    locale: Locale,
    icon: Icon,
    title: &'static str,
    retry: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(empty_state(
            theme,
            icon,
            title,
            text("business.check_connection", locale, "Check your connection and try again."),
        ))
        .child(div().flex().justify_center().pb(px(theme.spacing.s6)).child(pill_button(
            theme,
            "business-retry",
            text("business.retry", locale, "Retry").to_owned(),
            true,
            retry,
            weak,
            on_action,
        )))
}

/// The business-platform notice card: the native tinted
/// surface with its own text token, for the payments
/// placeholder and profile notices.
fn notice_card(theme: Theme, text: String) -> Div {
    notice_card_inset(theme, text, true)
}

/// [`notice_card`] flush with its parent's inset, for a
/// body that already pads its column (the catalog item
/// editor): the card keeps the form's edge instead of
/// doubling it.
fn notice_card_flush(theme: Theme, text: String) -> Div {
    notice_card_inset(theme, text, false)
}

fn notice_card_inset(theme: Theme, text: String, inset: bool) -> Div {
    let colors = theme.colors;
    div()
        .mx(px(if inset { theme.spacing.s4 } else { 0.0 }))
        .my(px(if inset { theme.spacing.s3 } else { 0.0 }))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .rounded(px(theme.radius.panel))
        .bg(colors.notice_business.gpui())
        .text_size(px(theme.type_scale.body2))
        .line_height(px(theme.type_scale.leading_body2))
        .text_color(colors.notice_business_text.gpui())
        .child(text)
}

/// Error line under a form, danger ink, only while blocked
/// for a reason worth saying before the tap.
fn error_line(theme: Theme, error: Option<String>) -> Div {
    match error {
        Some(error) => div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s2))
            .text_size(px(theme.type_scale.body2))
            .text_color(theme.colors.danger.gpui())
            .child(error),
        None => div(),
    }
}

/// A struck-through price segment: the regular price beside
/// a running sale, the egui price line's treatment.
fn struck(theme: Theme, text: String) -> Div {
    div()
        .relative()
        .text_size(px(theme.type_scale.caption))
        .text_color(theme.colors.text_secondary.gpui())
        .child(text)
        .child(
            div()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .top(px(8.0))
                .h(px(1.0))
                .bg(theme.colors.text_secondary.gpui()),
        )
}

/// The price line as segments: sale price first (it is the
/// price that applies), the regular price struck through
/// after it, then the stock note. A product with no price
/// and stock to state shows no line at all.
fn price_line(theme: Theme, locale: Locale, product: &Product, own: bool) -> Div {
    let colors = theme.colors;
    let currency = product.price_currency.as_deref().unwrap_or_default();
    let mut line = div().flex().items_center().gap(px(theme.spacing.s2));
    if let Some(sale) = product.sale_amount_1000 {
        line = line.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(format_money(sale, currency)),
        );
        if let Some(price) = product.price_amount_1000 {
            line = line.child(struck(theme, format_money(price, currency)));
        }
    } else if let Some(price) = product.price_amount_1000 {
        line = line.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(format_money(price, currency)),
        );
    }
    let mut notes: Vec<&'static str> = Vec::new();
    if product.out_of_stock() {
        notes.push(text("business.out_of_stock", locale, "Out of stock"));
    }
    if own && product.hidden {
        notes.push(text("business.catalog_hidden", locale, "Hidden"));
    }
    // The separator stands between segments only: an
    // unpriced product's stock or hidden note opens the
    // line, the egui segment rule.
    let mut started = product.sale_amount_1000.is_some() || product.price_amount_1000.is_some();
    for note in notes {
        if started {
            line = line.child(
                div()
                    .text_size(px(theme.type_scale.caption))
                    .text_color(colors.text_faint.gpui())
                    .child("\u{00b7}"),
            );
        }
        started = true;
        line = line.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(note),
        );
    }
    line
}

/// One product image at an explicit size with loading and
/// fallback placeholders, so layout never shifts when pixels
/// land. No image keeps the neutral storefront tile: never
/// a fake photo.
fn product_image(theme: Theme, product: &Product, size: f32) -> AnyElement {
    let colors = theme.colors;
    match &product.image {
        Some(source) => {
            let loading = theme;
            let fallback = theme;
            img(source.clone())
                .w(px(size))
                .h(px(size))
                .rounded(px(theme.radius.micro))
                .object_fit(ObjectFit::Cover)
                .with_loading(move || {
                    div()
                        .size(px(size))
                        .rounded(px(loading.radius.micro))
                        .bg(loading.colors.bg_tile.gpui())
                        .into_any_element()
                })
                .with_fallback(move || {
                    div()
                        .size(px(size))
                        .rounded(px(fallback.radius.micro))
                        .bg(fallback.colors.bg_tile.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_resting(
                            Icon::Storefront,
                            icons::SIZE_MENU,
                            fallback.colors.text_faint,
                        ))
                        .into_any_element()
                })
                .into_any_element()
        }
        None => div()
            .size(px(size))
            .flex_none()
            .rounded(px(theme.radius.micro))
            .bg(colors.bg_panel_alt.gpui())
            .flex()
            .items_center()
            .justify_center()
            .child(icons::element_resting(
                Icon::Storefront,
                if size > PRODUCT_THUMB { icons::SIZE_LARGE } else { icons::SIZE_MENU },
                colors.text_faint,
            ))
            .into_any_element(),
    }
}

/// Page header: back arrow left of the title on drilled
/// pages, bare title at the tools list, the native header.
fn header<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let page = props.state.page;
    // Editors name the thing being edited once it stands:
    // "Edit label" over "New label", the native titles.
    let title = match page {
        BusinessPage::Labels => text("labels.title", props.locale, "Labels"),
        BusinessPage::LabelEditor if props.state.label_draft.id.is_some() => {
            text("labels.edit", props.locale, "Edit label")
        }
        BusinessPage::LabelEditor => text("labels.new", props.locale, "New label"),
        BusinessPage::ListsCreate if props.state.lists_create.picker_open => {
            text("lists.add_people", props.locale, "Add people or groups")
        }
        BusinessPage::ListsCreate => text("lists.create_title", props.locale, "Create new list"),
        BusinessPage::QuickReplyEditor if props.state.quick_reply_draft.id.is_some() => {
            text("business.quick_reply_edit", props.locale, "Edit quick reply")
        }
        BusinessPage::CatalogItemEditor if props.state.product_draft.id.is_some() => {
            text("business.catalog_edit_item", props.locale, "Edit item")
        }
        BusinessPage::Profile if props.own => {
            text("business.own_title", props.locale, "Business information")
        }
        other => other.title_in(props.locale),
    };
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .when(page.parent().is_some() || page == BusinessPage::ListsCreate, |bar| {
            bar.child(icon_button(
                theme,
                "business-back",
                Icon::ArrowBack,
                text("common.back", props.locale, "Back"),
                BusinessAction::Back,
                weak,
                on_action,
            ))
        })
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .when(page == BusinessPage::Catalog && !props.own, |bar| {
            let count = props.state.cart.unit_count();
            bar.child(
                div()
                    .id("business-cart-open")
                    .role(Role::Button)
                    .aria_label(text("business.cart_title", props.locale, "Cart"))
                    .size(px(theme.layout.hit_target_min))
                    .flex_none()
                    .relative()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                    .child(icons::element_resting(
                        Icon::Storefront,
                        icons::SIZE_MENU,
                        theme.colors.text_primary,
                    ))
                    .when(count > 0, |button| {
                        button.child(
                            div()
                                .absolute()
                                .top(px(0.0))
                                .right(px(0.0))
                                .min_w(px(18.0))
                                .h(px(18.0))
                                .px(px(theme.spacing.s1))
                                .rounded_full()
                                .bg(theme.colors.badge_bg.gpui())
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(theme.colors.badge_text.gpui())
                                .child(count.to_string()),
                        )
                    })
                    .on_click(crate::r#virtual::dispatch(
                        weak,
                        on_action,
                        BusinessAction::OpenPage(BusinessPage::Cart),
                        false,
                    )),
            )
        })
}

// ----------------------------------------------------------------
// Render
// ----------------------------------------------------------------

/// Render the open business page: header, then the page body
/// in one scroll. The caller places the panel as the left
/// column or, in single-pane mode, full width; this module
/// never positions itself.
pub fn render<T: 'static>(
    props: &BusinessProps<'_>,
    cx: &mut Context<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let weak = cx.entity().downgrade();
    let (body, virtualized): (AnyElement, bool) = match props.state.page {
        BusinessPage::Tools => (tools_body(props, &weak, on_action).into_any_element(), false),
        BusinessPage::Profile => (profile_body(props, &weak, on_action).into_any_element(), false),
        BusinessPage::Hours => (hours_body(props, &weak, on_action).into_any_element(), false),
        BusinessPage::Catalog => catalog_body(props, &weak, on_action),
        BusinessPage::ProductDetail => {
            (product_detail_body(props, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::CatalogItemEditor => {
            (catalog_item_editor_body(props, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::Cart => cart_body(props, &weak, on_action),
        BusinessPage::Orders => orders_body(props, &weak, on_action),
        BusinessPage::OrderDetail => {
            (order_detail_body(props, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::AwayMessage => {
            (auto_message_body(props, AutoKind::Away, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::GreetingMessage => (
            auto_message_body(props, AutoKind::Greeting, &weak, on_action).into_any_element(),
            false,
        ),
        BusinessPage::QuickReplies => quick_replies_body(props, &weak, on_action),
        BusinessPage::QuickReplyEditor => {
            (quick_reply_editor_body(props, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::Labels => labels_body(props, &weak, on_action),
        BusinessPage::LabelEditor => {
            (label_editor_body(props, &weak, on_action).into_any_element(), false)
        }
        BusinessPage::Payments => payments_body(props, &weak, on_action),
        BusinessPage::ListsCreate => {
            (lists_create_body(props, &weak, on_action).into_any_element(), false)
        }
    };
    // Record the page identity at any count, so a page
    // that virtualized still breaks the standing key:
    // coming back below the line to another business or
    // page opens at the top, never at a stale offset.
    props.state.standing_scroll.reset_for(standing_identity(props));
    div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.colors.bg_panel.gpui())
        .text_color(theme.colors.text_primary.gpui())
        .child(header(props, &weak, on_action))
        .child(if virtualized {
            // The variable list owns the scroll past the
            // line; no outer scroller nests around it.
            div().flex_1().min_h(px(0.0)).pb(px(theme.spacing.s6)).child(body).into_any_element()
        } else {
            // Below the line the standing paint scrolls
            // here on the keyed handle above.
            div()
                .id("business-scroll")
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(props.state.standing_scroll.handle())
                .flex()
                .flex_col()
                .pb(px(theme.spacing.s6))
                .child(body)
                .into_any_element()
        })
}

/// Flattened items of one list page: chrome chunks and
/// rows as thunks, painted in order at or below the
/// virtualization line and windowed past it.
type Items<T> = Vec<crate::r#virtual::RowThunk<T>>;

fn item<T: 'static>(
    build: impl Fn(&gpui::WeakEntity<T>) -> AnyElement + 'static,
) -> crate::r#virtual::RowThunk<T> {
    std::rc::Rc::new(build)
}

/// Paint one list page's flattened items: windowed through
/// the variable height list past the virtualization line
/// (counted on rows, chrome riding the same scroller),
/// every item in order below it. `identity` keys the
/// scroll (the browsed business and search query where
/// they can change under the state, the page alone where
/// reopening keeps its scroll) and `revision` the
/// same-length content changes. The bool tells the shell
/// whether the list owns the scroll.
fn finish<T: 'static>(
    scroll: &crate::r#virtual::VariableScroll,
    items: Items<T>,
    weak: &gpui::WeakEntity<T>,
    rows: usize,
    identity: impl std::hash::Hash,
    revision: impl std::hash::Hash,
) -> (AnyElement, bool) {
    let virtualized = crate::r#virtual::virtualizes(rows);
    (
        crate::r#virtual::paint_items(scroll, items, weak.clone(), virtualized, identity, revision),
        virtualized,
    )
}

/// One Business tools entry before rendering.
struct ToolEntry {
    page: BusinessPage,
    icon: Icon,
    subtitle: &'static str,
}

/// The Business tools rows in native order: profile and
/// catalog first (the storefront), then the messaging tools,
/// then orders and payments.
const TOOLS: &[ToolEntry] = &[
    ToolEntry {
        page: BusinessPage::Profile,
        icon: Icon::Storefront,
        subtitle: "Address, hours, email, websites",
    },
    ToolEntry {
        page: BusinessPage::Catalog,
        icon: Icon::GridView,
        subtitle: "Showcase products and services",
    },
    ToolEntry {
        page: BusinessPage::AwayMessage,
        icon: Icon::Schedule,
        subtitle: "Reply automatically when you're away",
    },
    ToolEntry {
        page: BusinessPage::GreetingMessage,
        icon: Icon::Chat,
        subtitle: "Welcome new customers automatically",
    },
    ToolEntry {
        page: BusinessPage::QuickReplies,
        icon: Icon::Reply,
        subtitle: "Reuse frequent messages",
    },
    ToolEntry {
        page: BusinessPage::Labels,
        icon: Icon::Label,
        subtitle: "Organize chats and customers",
    },
    ToolEntry {
        page: BusinessPage::Orders,
        icon: Icon::Receipt,
        subtitle: "Track orders from your catalog",
    },
    ToolEntry {
        page: BusinessPage::Payments,
        icon: Icon::Bolt,
        subtitle: "Payment methods and history",
    },
];

fn tools_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    // A non-business account gets the honest line over the
    // tools instead of a storefront it does not have; the
    // messaging tools still stand (labels and quick replies
    // are account state either way).
    let mut body = div().flex().flex_col();
    if matches!(props.profile, ProfileLoad::NotBusiness) {
        body = body.child(notice_card(
            theme,
            text(
                "business.own_not_business",
                props.locale,
                "This account has no business profile.",
            )
            .to_owned(),
        ));
    }
    let rows: Vec<AnyElement> = TOOLS
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            // The payments row states its standing instead
            // of promising methods and history nobody can
            // fetch while payments stand unavailable.
            let subtitle = match entry.page {
                BusinessPage::Profile => {
                    text("business.profile_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::Catalog => {
                    text("business.tools_catalog_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::AwayMessage => {
                    text("business.away_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::GreetingMessage => {
                    text("business.greeting_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::QuickReplies => {
                    text("business.quick_replies_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::Labels => {
                    text("business.labels_subtitle", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::Orders => {
                    text("business.orders_caption", props.locale, entry.subtitle).to_owned()
                }
                BusinessPage::Payments => match props.payments {
                    PaymentsAvailability::Available => {
                        text("business.payments_caption", props.locale, entry.subtitle).to_owned()
                    }
                    PaymentsAvailability::Loading => {
                        text("business.payments_checking", props.locale, "Checking availability")
                            .to_owned()
                    }
                    PaymentsAvailability::Unavailable(reason) => reason.clone(),
                },
                _ => entry.subtitle.to_owned(),
            };
            nav_row(
                theme,
                ("business-tool", index),
                entry.icon,
                entry.page.title_in(props.locale).to_owned(),
                Some(subtitle),
                true,
                BusinessAction::OpenPage(entry.page),
                weak,
                on_action,
            )
            .into_any_element()
        })
        .collect();
    body.children(rows)
}

// ----------------------------------------------------------------
// Catalog
// ----------------------------------------------------------------

/// One product row: the thumbnail, the name, and the price
/// line. A tap opens the detail page; browsing, the add
/// control at the right edge puts one in the cart without
/// leaving the list, the native catalog row.
fn product_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    own: bool,
    index: usize,
    product: &Product,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let name = product.name.as_deref().unwrap_or_default().trim().to_owned();
    let id = product.id.clone();
    let mut row = div()
        .id(("business-product", index))
        .h(px(PRODUCT_ROW_H))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(product_image(theme, product, PRODUCT_THUMB))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.text_primary.gpui())
                        .child(name),
                )
                .child(price_line(theme, locale, product, own)),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            BusinessAction::OpenProduct(id.clone()),
            false,
        ));
    if !own && product.purchasable() {
        row = row.child(icon_button(
            theme,
            ("business-product-add", index),
            Icon::Plus,
            text("shell.action_add_to_cart", locale, "Add to cart"),
            BusinessAction::AddToCart(product.id.clone()),
            weak,
            on_action,
        ));
    }
    row
}

/// The catalog list identity the scroll states key on:
/// own or browsed, the browsed business's chat and the
/// search query. Never the display name, which two
/// businesses can share.
fn catalog_identity(
    own: bool,
    business_chat: Option<ChatId>,
    query: &str,
) -> (bool, Option<ChatId>, &str) {
    (own, business_chat, query)
}

/// The catalog content revision the scroll remeasures on:
/// every leg that can change a painted height, the
/// collections included. Sections landing over a flat
/// list of the same item count still remeasure, so a
/// section header never inherits a product row's cached
/// height.
fn catalog_revision(catalog: &CatalogData, business_name: &str) -> u64 {
    fn product(product: &Product) -> (&str, Option<&str>, Option<usize>) {
        (product.id.as_str(), product.name.as_deref(), product.description.as_deref().map(str::len))
    }
    crate::r#virtual::key_hash(&(
        catalog.loading,
        catalog.collections_loading,
        catalog.landed,
        catalog.collections_failed.is_some(),
        catalog.failed.is_some(),
        catalog.offers_next_page(),
        business_name,
        catalog.products.iter().map(product).collect::<Vec<_>>(),
        catalog.collections.as_ref().map(|collections| {
            collections
                .iter()
                .map(|collection| {
                    (
                        collection.id.as_deref(),
                        collection.name.as_deref(),
                        collection.products.iter().map(product).collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        }),
    ))
}

/// The cart list identity, the catalog's without the
/// query: one cart per browsed business chat.
fn cart_identity(own: bool, business_chat: Option<ChatId>) -> (bool, Option<ChatId>) {
    (own, business_chat)
}

/// The standing page identity below the virtualization
/// line, mirroring each list page's virtual identity:
/// catalog and cart key on the business chat (and the
/// catalog query), orders on their query, the own list
/// pages on the page alone, and every other page on
/// itself plus the business chat and the open product
/// or order, so another page or business opens at the
/// top and the standing page keeps its position.
fn standing_identity(props: &BusinessProps<'_>) -> u64 {
    use crate::r#virtual::key_hash;
    let state = props.state;
    match state.page {
        BusinessPage::Catalog => key_hash(&(
            state.page,
            catalog_identity(props.own, props.business_chat, &state.catalog_query),
        )),
        BusinessPage::Cart => {
            key_hash(&(state.page, cart_identity(props.own, props.business_chat)))
        }
        BusinessPage::Orders => key_hash(&(state.page, state.orders_query.as_str())),
        BusinessPage::QuickReplies | BusinessPage::Labels | BusinessPage::Payments => {
            key_hash(&(state.page,))
        }
        page => key_hash(&(
            page,
            props.own,
            props.business_chat,
            state.open_product_id.as_deref(),
            state.open_order_id.as_deref(),
        )),
    }
}

/// The catalog: search, then collections as sections when
/// the business has them, otherwise the flat paged product
/// list, with the load-more row while the server offers a
/// cursor. One honest state at a time (see [`CatalogView`]).
fn catalog_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let own = props.own;
    let catalog = props.catalog;
    let query = props.state.catalog_query.trim().to_lowercase();
    // Another browsed business or a new search opens at
    // the top; load flags and product swaps remeasure.
    let identity = catalog_identity(own, props.business_chat, &props.state.catalog_query);
    let revision = catalog_revision(catalog, props.business_name);
    let matches = |product: &Product| matches_catalog_query(product, &query);
    let mut items: Items<T> = Vec::new();
    if !props.business_name.trim().is_empty() {
        let name = props.business_name.trim().to_owned();
        items.push(item(move |_weak| prose(theme, name.clone()).into_any_element()));
    }
    let search_query = props.state.catalog_query.clone();
    items.push(item(move |weak| {
        div()
            .px(px(theme.spacing.s4))
            .pb(px(theme.spacing.s3))
            .child(search_field(
                theme,
                "business-catalog-search",
                &search_query,
                text("business.catalog_search", locale, "Search catalog"),
                FieldId::CatalogSearch,
                SearchTarget::Catalog,
                weak,
                on_action,
            ))
            .into_any_element()
    }));
    if own {
        items.push(item(move |weak| {
            nav_row(
                theme,
                "business-catalog-add",
                Icon::Plus,
                text("business.catalog_add_item", locale, "Add new item").to_owned(),
                None,
                true,
                BusinessAction::EditCatalogItem(None),
                weak,
                on_action,
            )
            .into_any_element()
        }));
    }
    let view = catalog.view_kind(own);
    match view {
        CatalogView::Loading => {
            items.push(item(move |_weak| loading_rows(theme, 4).into_any_element()));
            return finish(&props.state.catalog_scroll, items, weak, 0, identity, revision);
        }
        CatalogView::Failed => {
            items.push(item(move |weak| {
                failed_state(
                    theme,
                    locale,
                    Icon::GridView,
                    text("business.catalog_failed", locale, "The catalog could not be loaded."),
                    BusinessAction::RetryCatalog,
                    weak,
                    on_action,
                )
                .into_any_element()
            }));
            return finish(&props.state.catalog_scroll, items, weak, 0, identity, revision);
        }
        CatalogView::Empty => {
            items.push(item(move |_weak| {
                empty_state(
                    theme,
                    Icon::GridView,
                    text("business.catalog_empty_title", locale, "No catalog items"),
                    if own {
                        text(
                            "business.catalog_add_caption",
                            locale,
                            "Add items to showcase your products and services.",
                        )
                    } else {
                        text(
                            "business.catalog_empty",
                            locale,
                            "This business shows no catalog items.",
                        )
                    },
                )
                .into_any_element()
            }));
            if !catalog.offers_next_page() {
                return finish(&props.state.catalog_scroll, items, weak, 0, identity, revision);
            }
        }
        CatalogView::Content => {
            if catalog.collections_failed.is_some() {
                items.push(item(move |_weak| {
                    prose(
                        theme,
                        text(
                            "business.collections_failed",
                            locale,
                            "Collections could not be loaded.",
                        )
                        .to_owned(),
                    )
                    .into_any_element()
                }));
                items.push(item(move |weak| {
                    div()
                        .px(px(theme.spacing.s4))
                        .pb(px(theme.spacing.s2))
                        .child(text_button(
                            theme,
                            "business-collections-retry",
                            text("business.retry", locale, "Retry"),
                            false,
                            BusinessAction::RetryCollections,
                            weak,
                            on_action,
                        ))
                        .into_any_element()
                }));
            } else if catalog.failed.is_some() && !catalog.has_next_page {
                items.push(item(move |_weak| {
                    prose(
                        theme,
                        text(
                            "business.catalog_page_failed",
                            locale,
                            "More catalog items could not be loaded.",
                        )
                        .to_owned(),
                    )
                    .into_any_element()
                }));
                items.push(item(move |weak| {
                    div()
                        .px(px(theme.spacing.s4))
                        .pb(px(theme.spacing.s2))
                        .child(text_button(
                            theme,
                            "business-catalog-retry",
                            text("business.retry", locale, "Retry"),
                            false,
                            BusinessAction::RetryCatalog,
                            weak,
                            on_action,
                        ))
                        .into_any_element()
                }));
            }
        }
    }
    let collections = catalog.visible_collections(own);
    let mut index = 0usize;
    let mut any_visible = false;
    if !collections.is_empty() {
        for collection in collections {
            let products: Vec<&Product> =
                collection.products.iter().filter(|p| (own || !p.hidden) && matches(p)).collect();
            if products.is_empty() {
                continue;
            }
            any_visible = true;
            if let Some(name) = collection.name.as_deref().map(str::trim).filter(|n| !n.is_empty())
            {
                let name = name.to_owned();
                items.push(item(move |_weak| {
                    div()
                        .px(px(theme.spacing.s4))
                        .pt(px(theme.spacing.s5))
                        .pb(px(theme.spacing.s2))
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.colors.text_primary.gpui())
                        .child(name.clone())
                        .into_any_element()
                }));
            }
            for product in products {
                let product = product.clone();
                let row_index = index;
                items.push(item(move |weak| {
                    product_row(theme, locale, own, row_index, &product, weak, on_action)
                        .into_any_element()
                }));
                index += 1;
            }
        }
        // A search still owes the flat matches no section
        // painted, or a flat-only item reads as no results
        // while it stands in the catalog.
        for product in catalog.search_tail(own, &query) {
            any_visible = true;
            let product = product.clone();
            let row_index = index;
            items.push(item(move |weak| {
                product_row(theme, locale, own, row_index, &product, weak, on_action)
                    .into_any_element()
            }));
            index += 1;
        }
    } else {
        for product in catalog.products.iter().filter(|p| (own || !p.hidden) && matches(p)) {
            any_visible = true;
            let product = product.clone();
            let row_index = index;
            items.push(item(move |weak| {
                product_row(theme, locale, own, row_index, &product, weak, on_action)
                    .into_any_element()
            }));
            index += 1;
        }
    }
    // No results is a content view's answer to a search;
    // an empty catalog already stated itself above and
    // never stacks a second empty state under it.
    if view == CatalogView::Content && !any_visible && !query.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Search,
                text("search.no_results", locale, "No results"),
                text("business.catalog_no_match", locale, "No catalog items match your search."),
            )
            .into_any_element()
        }));
    }
    // Either leg still in flight over standing content
    // says so at the foot, the egui loading rows: content
    // from one leg never dresses the other leg's wait as
    // the whole catalog.
    if catalog.loading || catalog.collections_loading {
        items.push(item(move |_weak| loading_rows(theme, 2).into_any_element()));
    } else if catalog.offers_next_page() {
        let label = if catalog.failed.is_some() {
            text("business.retry", locale, "Retry")
        } else {
            text("business.load_more", locale, "Load more")
        };
        items.push(item(move |weak| {
            div()
                .flex()
                .justify_center()
                .py(px(theme.spacing.s4))
                .child(pill_button(
                    theme,
                    "business-catalog-more",
                    label.to_owned(),
                    true,
                    BusinessAction::LoadMoreCatalog,
                    weak,
                    on_action,
                ))
                .into_any_element()
        }));
    }
    finish(&props.state.catalog_scroll, items, weak, index, identity, revision)
}

/// The product detail page: the large image first, then the
/// name, the price (sale first, regular struck through),
/// the description when stated, and the retailer line. Only
/// the wire fields paint. Browsing, the footer carries the
/// native pair: Message business and Add to cart; the own
/// catalog carries Edit instead.
fn product_detail_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(product) = props.open_product() else {
        return div().flex().flex_col().child(empty_state(
            theme,
            Icon::GridView,
            text("business.catalog_item_unavailable", props.locale, "Item unavailable"),
            text(
                "business.catalog_item_unavailable_caption",
                props.locale,
                "This catalog item is no longer available.",
            ),
        ));
    };
    let size = (props.width - theme.spacing.s4 * 2.0).clamp(0.0, PRODUCT_IMAGE_MAX);
    let mut body = div().flex().flex_col().child(
        div()
            .flex()
            .justify_center()
            .py(px(theme.spacing.s3))
            .child(product_image(theme, product, size)),
    );
    let name = product.name.as_deref().unwrap_or_default().trim();
    if !name.is_empty() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_primary.gpui())
                .child(name.to_owned()),
        );
    }
    if product.sale_amount_1000.is_some() || product.price_amount_1000.is_some() {
        let currency = product.price_currency.as_deref().unwrap_or_default();
        let mut line = div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s1))
            .flex()
            .items_center()
            .gap(px(theme.spacing.s2));
        if let Some(sale) = product.sale_amount_1000 {
            line = line.child(
                div()
                    .text_size(px(theme.type_scale.body))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format_money(sale, currency)),
            );
            if let Some(price) = product.price_amount_1000 {
                line = line.child(struck(theme, format_money(price, currency)));
            }
        } else if let Some(price) = product.price_amount_1000 {
            line = line.child(
                div()
                    .text_size(px(theme.type_scale.body))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format_money(price, currency)),
            );
        }
        body = body.child(line);
    }
    if product.out_of_stock() {
        body = body.child(prose(
            theme,
            text("business.out_of_stock", props.locale, "Out of stock").to_owned(),
        ));
    }
    if props.own && product.hidden {
        body = body.child(prose(
            theme,
            text("business.catalog_hidden_customers", props.locale, "Hidden from customers")
                .to_owned(),
        ));
    }
    if let Some(description) =
        product.description.as_deref().map(str::trim).filter(|d| !d.is_empty())
    {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .text_color(colors.text_primary.gpui())
                .child(description.to_owned()),
        );
    }
    // The retailer line only when the business has a name to
    // state; an empty name paints no dangling "Sold by".
    let business_name = props.business_name.trim();
    if !business_name.is_empty() {
        body = body.child(divider(theme)).child(prose(
            theme,
            i18n::tf("business.product_sold_by", props.locale, &[("name", business_name)]),
        ));
    }
    body = body.child(div().h(px(theme.spacing.s5)));
    if props.own {
        body = body.child(div().flex().justify_center().child(pill_button(
            theme,
            "business-product-edit",
            text("business.catalog_edit_item", props.locale, "Edit item").to_owned(),
            true,
            BusinessAction::EditCatalogItem(Some(product.id.clone())),
            weak,
            on_action,
        )));
    } else {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .gap(px(theme.spacing.s3))
                .child(pill_button(
                    theme,
                    "business-product-message",
                    text("business.catalog_message_business", props.locale, "Message business")
                        .to_owned(),
                    true,
                    BusinessAction::MessageBusiness(product.id.clone()),
                    weak,
                    on_action,
                ))
                .child(pill_button(
                    theme,
                    "business-product-add-cart",
                    text("shell.action_add_to_cart", props.locale, "Add to cart").to_owned(),
                    product.purchasable(),
                    BusinessAction::AddToCart(product.id.clone()),
                    weak,
                    on_action,
                )),
        );
    }
    body
}

/// The catalog item editor: the native Add new item form.
/// Save rests disabled until the draft validates; delete
/// stands only while editing a standing item. While no
/// contract command can save or delete, the reason stands
/// up front and neither control answers a tap, the cart
/// and order detail rule.
fn catalog_item_editor_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let draft = &props.state.product_draft;
    let focused = props.state.focused;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s4))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .child(form_field(
            theme,
            "business-item-name",
            text("business.catalog_item_name", props.locale, "Item name"),
            &draft.name,
            text("business.catalog_item_name", props.locale, "Item name"),
            FieldId::ProductName,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-item-price",
            text("business.catalog_item_price", props.locale, "Price"),
            &draft.price,
            text("business.catalog_item_price", props.locale, "Price"),
            FieldId::ProductPrice,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-item-description",
            text("business.description", props.locale, "Description"),
            &draft.description,
            text(
                "business.catalog_item_description_optional",
                props.locale,
                "Description (optional)",
            ),
            FieldId::ProductDescription,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-item-link",
            text("event.link", props.locale, "Link"),
            &draft.link,
            text("business.catalog_item_link_optional", props.locale, "Link (optional)"),
            FieldId::ProductLink,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-item-code",
            text("business.catalog_item_code", props.locale, "Item code"),
            &draft.item_code,
            text("business.catalog_item_code_optional", props.locale, "Item code (optional)"),
            FieldId::ProductCode,
            focused,
            weak,
            on_action,
        ));
    body = body.child(toggle_row(
        theme,
        "business-item-hidden",
        text("business.catalog_hide_item", props.locale, "Hide item"),
        Some(text(
            "business.catalog_hide_item_caption",
            props.locale,
            "Hidden items don't show in your catalog",
        )),
        draft.hidden,
        BusinessAction::ToggleProductHidden,
        weak,
        on_action,
    ));
    if let Some(reason) = props.catalog_edit.reason() {
        body = body.child(notice_card_flush(theme, reason.to_owned()));
    }
    let error = draft
        .validation_error()
        .map(|key| validation_error_text(key, props.locale).to_owned())
        .or_else(|| props.state.save_failed.clone());
    let can_save = draft.validation_error().is_none()
        && !props.state.saving
        && props.catalog_edit.is_available();
    body = body.child(error_line(theme, error)).child(div().flex().justify_center().child(
        pill_button(
            theme,
            "business-item-save",
            if props.state.saving {
                text("common.saving", props.locale, "Saving\u{2026}").to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            can_save,
            BusinessAction::SaveCatalogItem,
            weak,
            on_action,
        ),
    ));
    if draft.id.is_some() && props.catalog_edit.is_available() {
        body = body.child(div().flex().justify_center().child(text_button_enabled(
            theme,
            "business-item-delete",
            text("business.catalog_item_delete", props.locale, "Delete item"),
            true,
            !props.state.saving,
            BusinessAction::DeleteCatalogItem,
            weak,
            on_action,
        )));
    }
    body
}

// ----------------------------------------------------------------
// Cart
// ----------------------------------------------------------------

/// The quantity stepper: minus, count, plus. Minus at one
/// removes the line, the native floor; plus rests disabled
/// at the cart cap instead of tapping into silence.
fn quantity_stepper<T: 'static>(
    theme: Theme,
    locale: Locale,
    index: usize,
    product_id: &str,
    quantity: u32,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let colors = theme.colors;
    div()
        .flex()
        .items_center()
        .gap(px(theme.spacing.s1))
        .rounded_full()
        .border_1()
        .border_color(colors.border.gpui())
        .px(px(theme.spacing.s1))
        .py(px(theme.spacing.half))
        .child(icon_button(
            theme,
            ("business-cart-minus", index),
            Icon::Minus,
            text("business.quantity_remove_one", locale, "Remove one"),
            BusinessAction::SetCartQuantity {
                product_id: product_id.to_owned(),
                quantity: quantity.saturating_sub(1),
            },
            weak,
            on_action,
        ))
        .child(
            div()
                .min_w(px(24.0))
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.body2))
                .font_weight(FontWeight::MEDIUM)
                .child(quantity.to_string()),
        )
        .child(icon_button_enabled(
            theme,
            ("business-cart-plus", index),
            Icon::Plus,
            text("business.quantity_add_one", locale, "Add one"),
            quantity < MAX_CART_QUANTITY,
            BusinessAction::SetCartQuantity {
                product_id: product_id.to_owned(),
                quantity: quantity.saturating_add(1),
            },
            weak,
            on_action,
        ))
}

/// The cart: lines with steppers, the order note, the
/// subtotal when the priced lines agree on a currency, and
/// Place order. An empty cart is its empty state, never a
/// zero total dressed as an order.
fn cart_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    index: usize,
    line: &CartItem,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let colors = theme.colors;
    let product = &line.product;
    let currency = product.price_currency.as_deref().unwrap_or_default();
    let mut column = div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.half))
        .child(
            div()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .child(product.name.as_deref().unwrap_or_default().trim().to_owned()),
        )
        .child(price_line(theme, locale, product, false));
    if let Some(total) = line.line_total_1000() {
        column = column.child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(format_money(total, currency)),
        );
    }
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .child(product_image(theme, product, PRODUCT_THUMB))
        .child(column)
        .child(quantity_stepper(theme, locale, index, &product.id, line.quantity, weak, on_action))
        .child(icon_button(
            theme,
            ("business-cart-remove", index),
            Icon::X,
            text("business.remove_item", locale, "Remove item"),
            BusinessAction::RemoveCartItem(product.id.clone()),
            weak,
            on_action,
        ))
}

/// The cart content revision: line identities and
/// quantities, so a same-length swap remeasures.
fn cart_revision<'a>(props: &BusinessProps<'a>) -> Vec<(&'a str, u32)> {
    props.state.cart.items.iter().map(|line| (line.product.id.as_str(), line.quantity)).collect()
}

fn cart_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let cart = &props.state.cart;
    let mut items: Items<T> = Vec::new();
    if cart.items.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Storefront,
                text("business.cart_empty", locale, "Your cart is empty"),
                text(
                    "business.cart_empty_caption",
                    locale,
                    "Items you add from the catalog will show here.",
                ),
            )
            .into_any_element()
        }));
        return finish(
            &props.state.cart_scroll,
            items,
            weak,
            0,
            cart_identity(props.own, props.business_chat),
            cart_revision(props),
        );
    }
    if !props.business_name.trim().is_empty() {
        let name = props.business_name.trim().to_owned();
        items.push(item(move |_weak| prose(theme, name.clone()).into_any_element()));
    }
    for (index, line) in cart.items.iter().enumerate() {
        let line = line.clone();
        items.push(item(move |weak| {
            cart_row(theme, locale, index, &line, weak, on_action).into_any_element()
        }));
    }
    let rows = cart.items.len();
    let note = cart.note.clone();
    let focused = props.state.focused;
    items.push(item(move |weak| {
        div()
            .flex()
            .flex_col()
            .child(divider(theme))
            .child(div().px(px(theme.spacing.s4)).py(px(theme.spacing.s2)).child(form_field(
                theme,
                "business-cart-note",
                text("business.cart_note", locale, "Note"),
                &note,
                text("business.cart_note_hint", locale, "Add a note"),
                FieldId::CartNote,
                focused,
                weak,
                on_action,
            )))
            .into_any_element()
    }));
    if let Some((subtotal, currency)) = cart.subtotal() {
        let amount = format_money(subtotal, &currency);
        items.push(item(move |_weak| {
            money_row(
                theme,
                text("business.order_subtotal", locale, "Subtotal"),
                amount.clone(),
                false,
            )
            .into_any_element()
        }));
    }
    let saving = props.state.saving;
    let placement = props.order_placement.clone();
    items.push(item(move |weak| {
        // No contract command places this order: the reason
        // stands where the sent-as-message promise stood and
        // the pill rests disabled, so the cart never claims
        // an order it cannot send.
        let line = match placement.reason() {
            Some(reason) => reason.to_owned(),
            None => text(
                "business.cart_sent_as_message",
                locale,
                "Your order will be sent to the business as a message.",
            )
            .to_owned(),
        };
        div()
            .flex()
            .flex_col()
            .child(prose(theme, line))
            .child(div().flex().justify_center().py(px(theme.spacing.s4)).child(pill_button(
                theme,
                "business-cart-place-order",
                text("business.cart_place_order", locale, "Place order").to_owned(),
                placement.is_available() && !saving,
                BusinessAction::PlaceOrder,
                weak,
                on_action,
            )))
            .into_any_element()
    }));
    finish(
        &props.state.cart_scroll,
        items,
        weak,
        rows,
        cart_identity(props.own, props.business_chat),
        cart_revision(props),
    )
}

/// One money row: label left, amount right, the total in
/// the stronger voice. The egui order dialog's row.
fn money_row(theme: Theme, label: &'static str, amount: String, strong: bool) -> Div {
    let colors = theme.colors;
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s1))
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .text_size(px(theme.type_scale.body))
                .text_color(if strong { colors.text_primary } else { colors.text_secondary }.gpui())
                .child(label),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .font_weight(if strong { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .text_color(if strong { colors.text_primary } else { colors.text_secondary }.gpui())
                .child(amount),
        )
}

// ----------------------------------------------------------------
// Orders
// ----------------------------------------------------------------

/// The status chip on an order row: the status word in its
/// native voice, accepted in the accent, declined in
/// danger, inquiry quiet. An unnamed spelling paints no
/// chip rather than an invented word.
fn status_chip(theme: Theme, status: &OrderStatus) -> Div {
    let colors = theme.colors;
    match status.word() {
        Some(word) => {
            let (fill, ink) = match status {
                OrderStatus::Accepted => (colors.chip_active, colors.accent),
                OrderStatus::Declined => (colors.bg_search, colors.danger),
                _ => (colors.bg_search, colors.text_secondary),
            };
            div()
                .px(px(theme.spacing.s2_5))
                .py(px(theme.spacing.s1))
                .rounded_full()
                .bg(fill.gpui())
                .text_size(px(theme.type_scale.caption))
                .font_weight(FontWeight::MEDIUM)
                .text_color(ink.gpui())
                .child(word.to_string())
        }
        None => div(),
    }
}

/// The orders list: search, then one row per order (peer,
/// items and total, placed label, status chip), newest
/// first as the caller ordered them.
fn order_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    index: usize,
    order: &OrderSummary,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let id = order.id.clone();
    div()
        .id(("business-order", index))
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    Icon::Receipt,
                    icons::SIZE_MENU,
                    colors.text_secondary,
                )),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme.spacing.s2))
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(theme.type_scale.body))
                                .font_weight(FontWeight::MEDIUM)
                                .child(order.peer_name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_faint.gpui())
                                .child(order.placed_label.clone()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(format!(
                            "{} \u{00b7} {}",
                            order_items_text_in(order.item_count, locale),
                            format_money(order.total_amount_1000, &order.currency)
                        )),
                ),
        )
        .child(status_chip(theme, &order.status))
        .on_click(crate::r#virtual::dispatch(weak, on_action, BusinessAction::OpenOrder(id), false))
}

/// The orders content revision: order identities and
/// totals, so a same-length swap remeasures.
fn orders_revision<'a>(props: &BusinessProps<'a>) -> Vec<(&'a str, u32, i64)> {
    props
        .orders
        .iter()
        .map(|order| (order.id.as_str(), order.item_count, order.total_amount_1000))
        .collect()
}

fn orders_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let query = props.state.orders_query.trim().to_lowercase();
    let mut items: Items<T> = Vec::new();
    let search_query = props.state.orders_query.clone();
    items.push(item(move |weak| {
        div()
            .px(px(theme.spacing.s4))
            .pb(px(theme.spacing.s3))
            .child(search_field(
                theme,
                "business-orders-search",
                &search_query,
                text("business.orders_search", locale, "Search orders"),
                FieldId::OrdersSearch,
                SearchTarget::Orders,
                weak,
                on_action,
            ))
            .into_any_element()
    }));
    if props.orders.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Receipt,
                text("business.orders_empty", locale, "No orders yet"),
                text(
                    "business.orders_empty_caption",
                    locale,
                    "Orders from your catalog will show here.",
                ),
            )
            .into_any_element()
        }));
        return finish(
            &props.state.orders_scroll,
            items,
            weak,
            0,
            props.state.orders_query.as_str(),
            orders_revision(props),
        );
    }
    let mut rows = 0usize;
    for (index, order) in props.orders.iter().enumerate() {
        if !query.is_empty() && !order.peer_name.to_lowercase().contains(&query) {
            continue;
        }
        rows += 1;
        let order = order.clone();
        items.push(item(move |weak| {
            order_row(theme, locale, index, &order, weak, on_action).into_any_element()
        }));
    }
    if rows == 0 {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Search,
                text("search.no_results", locale, "No results"),
                text("business.orders_no_match", locale, "No orders match your search."),
            )
            .into_any_element()
        }));
    }
    finish(
        &props.state.orders_scroll,
        items,
        weak,
        rows,
        props.state.orders_query.as_str(),
        orders_revision(props),
    )
}

/// The order details: the message's own summary first
/// (items, total, status), then the fetched line items when
/// they land, then subtotal and total. An inquiry the
/// business can still answer carries Accept and Decline.
fn order_detail_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let Some(order) = props.open_order() else {
        return div().flex().flex_col().child(empty_state(
            theme,
            Icon::Receipt,
            text("business.order_unavailable", props.locale, "Order unavailable"),
            text(
                "business.order_unavailable_caption",
                props.locale,
                "This order is no longer available.",
            ),
        ));
    };
    let mut summary = format!(
        "{} \u{00b7} {}",
        order_items_text_in(order.item_count, props.locale),
        format_money(order.total_amount_1000, &order.currency)
    );
    if let Some(word) = order.status.word_in(props.locale) {
        summary.push_str(" \u{00b7} ");
        summary.push_str(word);
    }
    let mut body = div()
        .flex()
        .flex_col()
        .child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(order.peer_name.clone()),
        )
        .child(prose(theme, summary));
    match props.order_load {
        None | Some(OrderLoad::Loading) => {
            body = body.child(loading_rows(theme, 3));
        }
        Some(OrderLoad::Failed(message)) => {
            body = body.child(error_line(theme, Some(message.clone()))).child(
                div().px(px(theme.spacing.s4)).child(text_button(
                    theme,
                    "business-order-retry",
                    text("business.retry", props.locale, "Retry"),
                    false,
                    BusinessAction::RetryOrder,
                    weak,
                    on_action,
                )),
            );
        }
        Some(OrderLoad::Loaded(loaded)) => {
            body = body.child(divider(theme));
            for item in &loaded.items {
                let mut line = item.name.clone().unwrap_or_default();
                if let Some(quantity) = item.quantity {
                    if quantity != 1 {
                        line = format!("{line} \u{00d7} {quantity}");
                    }
                }
                let mut row = div()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s1))
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.body))
                            .child(line),
                    );
                if let Some(price) = item.price_amount_1000 {
                    let currency = item.price_currency.clone().unwrap_or_default();
                    let quantity = item.quantity.unwrap_or(1).max(1);
                    row = row.child(
                        div()
                            .text_size(px(theme.type_scale.body))
                            .text_color(colors.text_secondary.gpui())
                            .child(format_money(price.saturating_mul(quantity), &currency)),
                    );
                }
                body = body.child(row);
                for (name, value) in &item.variant {
                    body = body.child(
                        div()
                            .px(px(theme.spacing.s4))
                            .text_size(px(theme.type_scale.caption))
                            .text_color(colors.text_faint.gpui())
                            .child(format!("{name}: {value}")),
                    );
                }
            }
            body = body.child(divider(theme));
            if let Some(subtotal) = loaded.subtotal_amount_1000 {
                body = body.child(money_row(
                    theme,
                    text("business.order_subtotal", props.locale, "Subtotal"),
                    format_money(subtotal, loaded.currency.as_deref().unwrap_or_default()),
                    false,
                ));
            }
            if let Some(total) = loaded.total_amount_1000 {
                body = body.child(money_row(
                    theme,
                    text("business.order_total", props.locale, "Total"),
                    format_money(total, loaded.currency.as_deref().unwrap_or_default()),
                    true,
                ));
            }
        }
    }
    if props.own && order.status == OrderStatus::Inquiry {
        if let Some(reason) = props.order_update.reason() {
            // No contract command answers this order: the
            // reason stands instead of Accept and Decline
            // controls that could only refuse the tap.
            body = body.child(notice_card(theme, reason.to_owned()));
        } else {
            body = body.child(
                div()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s5))
                    .flex()
                    .gap(px(theme.spacing.s3))
                    .child(pill_button(
                        theme,
                        "business-order-accept",
                        text("business.accept_order", props.locale, "Accept order").to_owned(),
                        !props.state.saving,
                        BusinessAction::SetOrderAccepted(true),
                        weak,
                        on_action,
                    ))
                    .child(text_button_enabled(
                        theme,
                        "business-order-decline",
                        text("call.decline", props.locale, "Decline"),
                        true,
                        !props.state.saving,
                        BusinessAction::SetOrderAccepted(false),
                        weak,
                        on_action,
                    )),
            );
        }
    }
    body
}

// ----------------------------------------------------------------
// Business profile
// ----------------------------------------------------------------

/// One contact link line: the email or website in the native
/// green link style, opening its validated OS target. A
/// refused value renders as plain text instead of a link.
fn link_line<T: 'static>(
    theme: Theme,
    index: usize,
    text: &str,
    target: Option<String>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> AnyElement {
    let colors = theme.colors;
    match target {
        Some(target) => div()
            .id(("business-link", index))
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s1))
            .text_size(px(theme.type_scale.body))
            .text_color(colors.accent.gpui())
            .cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .child(text.to_owned())
            .on_click(crate::r#virtual::dispatch(
                weak,
                on_action,
                BusinessAction::OpenLink(target.clone()),
                false,
            ))
            .into_any_element(),
        None => div()
            .px(px(theme.spacing.s4))
            .py(px(theme.spacing.s1))
            .text_size(px(theme.type_scale.caption))
            .text_color(colors.text_secondary.gpui())
            .child(text.to_owned())
            .into_any_element(),
    }
}

/// The text the Share circle copies, the egui share
/// text whole: the business name over its number in
/// international form. A business whose number form
/// is not known shares its name alone; a LID's digits
/// never stand in as a number.
#[must_use]
pub fn share_profile_text(name: &str, phone: Option<&str>) -> String {
    match phone.map(str::trim).filter(|phone| !phone.is_empty()) {
        Some(phone) => format!("{name}\n+{phone}"),
        None => name.to_owned(),
    }
}

/// One action circle of the business identity area: a filled
/// disc carrying its icon with its label under it, the
/// native Add / Share controls.
fn identity_circle<T: 'static>(
    theme: Theme,
    id: &'static str,
    icon: Icon,
    label: &'static str,
    action: BusinessAction,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(id)
        .w(px(64.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .cursor_pointer()
        .child(
            div()
                .size(px(52.0))
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(icon, icons::SIZE_MENU, colors.text_primary)),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_primary.gpui())
                .child(label),
        )
        .on_click(crate::r#virtual::dispatch(weak, on_action, action.clone(), false))
}

/// Another business's profile section, in its native form:
/// the category line, the open line, Add and Share circles,
/// "This is a business account.", the open/closed status row
/// (an expander over the week's hours), description, email
/// and website link lines, address, and the row that opens
/// the catalog. Ported from the egui business section.
fn other_profile_body<T: 'static>(
    props: &BusinessProps<'_>,
    profile: &BusinessProfile,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let status =
        props.now.and_then(|(day, minute)| profile.open_status_in(day, minute, props.locale));
    let mut body = div().flex().flex_col();
    if !profile.name.trim().is_empty() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s2))
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.heading))
                .font_weight(FontWeight::SEMIBOLD)
                .child(profile.name.trim().to_owned()),
        );
    }
    if let Some(categories) = profile.category_line() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(categories),
        );
    }
    if let Some((true, summary)) = &status {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .justify_center()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.accent.gpui())
                .child(summary.clone()),
        );
    }
    body = body.child(
        div()
            .py(px(theme.spacing.s4))
            .flex()
            .justify_center()
            .gap(px(theme.spacing.s5))
            .child(identity_circle(
                theme,
                "business-add-circle",
                Icon::PersonAdd,
                text("business.add", props.locale, "Add"),
                BusinessAction::AddContact,
                weak,
                on_action,
            ))
            .child(identity_circle(
                theme,
                "business-share-circle",
                Icon::Share,
                text("business.share_profile", props.locale, "Share"),
                BusinessAction::ShareProfile,
                weak,
                on_action,
            )),
    );
    body = body.child(
        div()
            .h(px(42.0))
            .px(px(theme.spacing.s4))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .text_size(px(theme.type_scale.body))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(
                        "business.this_is_business",
                        props.locale,
                        "This is a business account.",
                    )),
            )
            .child(icons::element_resting(Icon::Info, icons::SIZE_MENU, colors.accent)),
    );
    if let Some((open, summary)) = &status {
        let expanded = props.state.hours_expanded;
        body = body.child(
            div()
                .id("business-hours-status")
                .min_h(px(ROW_MIN_H))
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s2_5))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s4))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.bg_tile.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_resting(
                            Icon::Schedule,
                            icons::SIZE_MENU,
                            colors.text_secondary,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(theme.spacing.half))
                        .child(
                            div()
                                .text_size(px(theme.type_scale.body))
                                .text_color(
                                    if *open { colors.accent } else { colors.text_primary }.gpui(),
                                )
                                .child(if *open {
                                    text("business.open_now", props.locale, "Open now")
                                } else {
                                    text("business.closed_now", props.locale, "Closed")
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(theme.type_scale.caption))
                                .text_color(colors.text_secondary.gpui())
                                .child(summary.clone()),
                        ),
                )
                .child(icons::element_resting(
                    if expanded { Icon::ChevronUp } else { Icon::ChevronDown },
                    icons::SIZE_MENU,
                    colors.text_faint,
                ))
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    BusinessAction::ToggleHoursExpanded,
                    false,
                )),
        );
        if expanded {
            body = body.child(hours_list(theme, props.locale, profile));
        }
    }
    body = body.child(divider(theme));
    if !profile.description.trim().is_empty() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s1))
                .text_size(px(theme.type_scale.body))
                .line_height(px(theme.type_scale.leading_body))
                .child(profile.description.trim().to_owned()),
        );
    }
    let mut link_index = 0usize;
    if let Some(email) = profile.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
        body =
            body.child(link_line(theme, link_index, email, email_target(email), weak, on_action));
        link_index += 1;
    }
    for site in profile.websites.iter().map(|site| site.trim()).filter(|s| !s.is_empty()) {
        body =
            body.child(link_line(theme, link_index, site, website_target(site), weak, on_action));
        link_index += 1;
    }
    if let Some(address) = profile.address.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        body = body.child(prose(theme, address.to_owned()));
    }
    body = body.child(divider(theme)).child(nav_row(
        theme,
        "business-view-catalog",
        Icon::GridView,
        text("business.view_catalog", props.locale, "View catalog").to_owned(),
        None,
        true,
        BusinessAction::OpenPage(BusinessPage::Catalog),
        weak,
        on_action,
    ));
    body
}

/// The week's hours list the status row expands to: one row
/// per stated day, Sunday first, the day name on the label
/// line and its hours right-aligned.
fn hours_list(theme: Theme, locale: Locale, profile: &BusinessProfile) -> Div {
    let colors = theme.colors;
    let mut days: Vec<&DayHours> = profile.hours.iter().collect();
    days.sort_by_key(|day| day.day.order());
    let rows: Vec<Div> = days
        .iter()
        .map(|day| {
            div()
                .px(px(theme.spacing.s4))
                .py(px(theme.spacing.s1))
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(day.day.name_in(locale)),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_primary.gpui())
                        .child(day.mode.text_in(locale)),
                )
        })
        .collect();
    div().flex().flex_col().py(px(theme.spacing.s2)).children(rows)
}

/// One own-profile field block: the small label, the value
/// box (or the field name as its placeholder while empty),
/// and the Edit pill at the right edge. A tap on either asks
/// for the field's editor, the egui per-field rhythm.
fn profile_field_block<T: 'static>(
    props: &BusinessProps<'_>,
    index: usize,
    field: ProfileField,
    value: &str,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let empty = value.trim().is_empty();
    div()
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2))
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s1_5))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(field.label_in(props.locale)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(
                    div()
                        .id(("business-profile-field", index))
                        .flex_1()
                        .min_h(px(theme.layout.search_pill))
                        .px(px(theme.spacing.s4))
                        .py(px(theme.spacing.s2_5))
                        .flex()
                        .items_center()
                        .rounded(px(theme.radius.micro))
                        .border_1()
                        .border_color(colors.border.gpui())
                        .cursor_pointer()
                        .child(
                            div()
                                .flex_1()
                                .overflow_hidden()
                                .truncate()
                                .text_size(px(theme.type_scale.body2))
                                .text_color(
                                    if empty { colors.text_secondary } else { colors.text_primary }
                                        .gpui(),
                                )
                                .child(if empty {
                                    field.label_in(props.locale).to_owned()
                                } else {
                                    value.trim().to_owned()
                                }),
                        )
                        .on_click(crate::r#virtual::dispatch(
                            weak,
                            on_action,
                            BusinessAction::EditProfileField(field),
                            false,
                        )),
                )
                .child(
                    div()
                        .id(("business-profile-edit", index))
                        .w(px(64.0))
                        .h(px(32.0))
                        .flex_none()
                        .rounded(px(theme.radius.panel))
                        .bg(colors.bg_tile.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(theme.type_scale.body2))
                        .text_color(colors.text_primary.gpui())
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.bg_tile_alt.gpui()))
                        .child(text("common.edit", props.locale, "Edit"))
                        .on_click(crate::r#virtual::dispatch(
                            weak,
                            on_action,
                            BusinessAction::EditProfileField(field),
                            false,
                        )),
                ),
        )
}

/// The own business profile editor: every field read-only
/// with its Edit pill, the Links and Contact information
/// sections, categories as removable chips over the
/// directory's offered chips, and the hours
/// row drilling to the hours page. Save rests disabled while
/// the draft refuses or a save is in flight.
fn own_profile_body<T: 'static>(
    props: &BusinessProps<'_>,
    profile: &BusinessProfile,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let draft = &props.state.profile_draft;
    let mut body = div().flex().flex_col();
    body = body
        .child(profile_field_block(props, 0, ProfileField::Name, &draft.name, weak, on_action))
        .child(profile_field_block(
            props,
            1,
            ProfileField::Description,
            &draft.description,
            weak,
            on_action,
        ));
    body = body.child(section_label(theme, text("business.links_title", props.locale, "Links")));
    for (index, site) in draft.websites.iter().enumerate() {
        body =
            body.child(div().px(px(theme.spacing.s4)).py(px(theme.spacing.s2)).child(form_field(
                theme,
                ("business-website", index),
                text("business.websites", props.locale, "Website"),
                site,
                text("business.websites", props.locale, "Website"),
                FieldId::Website(index),
                props.state.focused,
                weak,
                on_action,
            )));
    }
    if draft.websites.len() < MAX_WEBSITES {
        body = body.child(div().px(px(theme.spacing.s4)).child(text_button(
            theme,
            "business-add-website",
            text("business.add_website", props.locale, "Add another website"),
            false,
            BusinessAction::AddWebsiteBox,
            weak,
            on_action,
        )));
    }
    body = body.child(section_label(
        theme,
        text("business.contact_title", props.locale, "Contact information"),
    ));
    body = body
        .child(profile_field_block(props, 2, ProfileField::Email, &draft.email, weak, on_action))
        .child(profile_field_block(
            props,
            3,
            ProfileField::Address,
            &draft.address,
            weak,
            on_action,
        ));
    body =
        body.child(section_label(theme, text("business.categories", props.locale, "Categories")));
    if !draft.categories.is_empty() {
        let chips: Vec<AnyElement> = draft
            .categories
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let remove = name.clone();
                div()
                    .id(("business-category", index))
                    .role(Role::Button)
                    .aria_label(name.clone())
                    .px(px(theme.spacing.s3))
                    .py(px(theme.spacing.s1_5))
                    .rounded_full()
                    .bg(colors.chip_active.gpui())
                    .flex()
                    .items_center()
                    .gap(px(theme.spacing.s2))
                    .text_size(px(theme.type_scale.body2))
                    .text_color(colors.text_primary.gpui())
                    .cursor_pointer()
                    .child(name.clone())
                    .child(icons::element_resting(
                        Icon::X,
                        icons::SIZE_BADGE,
                        colors.text_secondary,
                    ))
                    .on_click(crate::r#virtual::dispatch(
                        weak,
                        on_action,
                        BusinessAction::RemoveCategory(remove.clone()),
                        false,
                    ))
                    .into_any_element()
            })
            .collect();
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .flex()
                .flex_wrap()
                .gap(px(theme.spacing.s2))
                .children(chips),
        );
    }
    // Under the native cap the directory offers its
    // remaining categories as outlined chips, the egui
    // editor; an unlanded directory paints its loading or
    // failed standing with the retry, never the empty line
    // a landed directory with nothing left earns.
    if draft.categories.len() < MAX_CATEGORIES {
        let directory = props.category_directory;
        if !directory.landed && directory.loading {
            body = body.child(loading_rows(theme, 3));
        } else if !directory.landed {
            if let Some(failed) = &directory.failed {
                body = body.child(
                    div()
                        .px(px(theme.spacing.s4))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.danger.gpui())
                        .child(failed.clone()),
                );
            }
            body = body.child(div().px(px(theme.spacing.s4)).child(text_button(
                theme,
                "business-categories-retry",
                text("business.retry", props.locale, "Retry"),
                false,
                BusinessAction::RetryCategories,
                weak,
                on_action,
            )));
        } else {
            let offered = draft.offered_categories(directory);
            if offered.is_empty() {
                body = body.child(prose(
                    theme,
                    text("business.categories_empty", props.locale, "No more categories to add.")
                        .to_owned(),
                ));
            } else {
                let chips: Vec<AnyElement> = offered
                    .into_iter()
                    .enumerate()
                    .map(|(index, name)| {
                        div()
                            .id(("business-category-offered", index))
                            .role(Role::Button)
                            .aria_label(name.to_owned())
                            .px(px(theme.spacing.s3))
                            .py(px(theme.spacing.s1_5))
                            .rounded_full()
                            .border_1()
                            .border_color(colors.border.gpui())
                            .flex()
                            .items_center()
                            .text_size(px(theme.type_scale.body2))
                            .text_color(colors.text_primary.gpui())
                            .cursor_pointer()
                            .child(name.to_owned())
                            .on_click(crate::r#virtual::dispatch(
                                weak,
                                on_action,
                                BusinessAction::AddCategory(name.to_owned()),
                                false,
                            ))
                            .into_any_element()
                    })
                    .collect();
                body = body.child(
                    div()
                        .px(px(theme.spacing.s4))
                        .py(px(theme.spacing.s2))
                        .flex()
                        .flex_wrap()
                        .gap(px(theme.spacing.s2))
                        .children(chips),
                );
            }
        }
    }
    body = body.child(divider(theme)).child(nav_row(
        theme,
        "business-profile-hours",
        Icon::Schedule,
        text("business.hours", props.locale, "Opening hours").to_owned(),
        Some(hours_summary(&profile.hours, props.locale)),
        true,
        BusinessAction::OpenPage(BusinessPage::Hours),
        weak,
        on_action,
    ));
    let error = draft
        .validation_error()
        .map(|key| validation_error_text(key, props.locale).to_owned())
        .or_else(|| props.state.save_failed.clone());
    let can_save = draft.validation_error().is_none() && !props.state.saving;
    body = body.child(error_line(theme, error)).child(
        div().flex().justify_center().py(px(theme.spacing.s4)).child(pill_button(
            theme,
            "business-profile-save",
            if props.state.saving {
                text("business.own_saving", props.locale, "Saving your business profile\u{2026}")
                    .to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            can_save,
            BusinessAction::SaveProfile,
            weak,
            on_action,
        )),
    );
    body
}

/// The hours row's one-line summary in the profile editor:
/// the schedule template the stated days name, in WA's own
/// template wording, ported from the egui `hours_template`.
/// It reads the saved profile's stated days, not the editor
/// draft: the draft pads unstated days closed, so a profile
/// stating only closed or appointment days would otherwise
/// read as no hours or as open days.
fn hours_summary(hours: &[DayHours], locale: Locale) -> String {
    if hours.is_empty() {
        return text("business.add_hours", locale, "Add opening hours").to_owned();
    }
    if hours.iter().all(|day| day.mode == HoursMode::Closed) {
        text("business.closed", locale, "Closed").to_owned()
    } else if hours.iter().all(|day| day.mode == HoursMode::Open24h) {
        text("business.always_open", locale, "Always open").to_owned()
    } else if hours.iter().all(|day| day.mode == HoursMode::AppointmentOnly) {
        text("business.appointments_only", locale, "Appointments only").to_owned()
    } else {
        text("business.selected_hours", locale, "Open for selected hours").to_owned()
    }
}

/// The profile page: the own editor or another business's
/// section, over the fetch's honest states. A failed fetch
/// says so in place instead of presenting the contact as a
/// plain non-business account.
fn profile_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    match props.profile {
        ProfileLoad::Loading => div().flex().flex_col().child(loading_rows(theme, 3)),
        ProfileLoad::Failed(_) => div().flex().flex_col().child(failed_state(
            theme,
            props.locale,
            Icon::Storefront,
            if props.own {
                text(
                    "business.own_failed",
                    props.locale,
                    "Your business profile could not be loaded.",
                )
            } else {
                text(
                    "business.profile_failed",
                    props.locale,
                    "Business information could not be loaded.",
                )
            },
            BusinessAction::RetryProfile,
            weak,
            on_action,
        )),
        ProfileLoad::NotBusiness => div().flex().flex_col().child(empty_state(
            theme,
            Icon::Storefront,
            text("business.profile_none", props.locale, "No business profile"),
            text(
                "business.own_not_business",
                props.locale,
                "This account has no business profile.",
            ),
        )),
        ProfileLoad::Loaded(profile) => {
            if props.own {
                own_profile_body(props, profile, weak, on_action)
            } else {
                other_profile_body(props, profile, weak, on_action)
            }
        }
    }
}

// ----------------------------------------------------------------
// Opening hours editor
// ----------------------------------------------------------------

/// The mode choices one day row offers, native order. An
/// unknown standing mode joins the list verbatim so picking
/// around it never silently rewrites it.
fn day_mode_choices(standing: &HoursMode) -> Vec<HoursMode> {
    let mut choices = vec![
        HoursMode::Specific { open_minutes: None, close_minutes: None },
        HoursMode::Open24h,
        HoursMode::AppointmentOnly,
        HoursMode::Closed,
    ];
    if let HoursMode::Unknown(_) = standing {
        choices.push(standing.clone());
    }
    choices
}

/// The hours editor: one row per weekday with its mode
/// picker and, for specific hours, the open and close boxes;
/// the note under the hours; Save gated on every interval.
fn hours_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let draft = &props.state.hours_draft;
    let mut body = div().flex().flex_col();
    for (index, day) in draft.days.iter().enumerate() {
        body = body.child(
            div()
                .px(px(theme.spacing.s4))
                .pt(px(theme.spacing.s4))
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .child(day.day.name_in(props.locale)),
        );
        for (choice_index, choice) in day_mode_choices(&day.mode).into_iter().enumerate() {
            let selected = std::mem::discriminant(&choice) == std::mem::discriminant(&day.mode);
            let label = match &choice {
                HoursMode::Specific { .. } => {
                    text("business.day_specific", props.locale, "Specific hours").to_owned()
                }
                other => other.text_in(props.locale),
            };
            body = body.child(radio_row(
                theme,
                ("business-day-mode", index * 8 + choice_index),
                label,
                None,
                selected,
                BusinessAction::SetDayMode { day_index: index, mode: choice },
                weak,
                on_action,
            ));
        }
        if matches!(day.mode, HoursMode::Specific { .. }) {
            body = body.child(
                div()
                    .px(px(theme.spacing.s4))
                    .py(px(theme.spacing.s2))
                    .flex()
                    .gap(px(theme.spacing.s3))
                    .child(div().flex_1().child(form_field(
                        theme,
                        ("business-hours-open", index),
                        text("business.hours_opens", props.locale, "Opens"),
                        &day.open,
                        "09:00",
                        FieldId::HoursOpen(index),
                        props.state.focused,
                        weak,
                        on_action,
                    )))
                    .child(div().flex_1().child(form_field(
                        theme,
                        ("business-hours-close", index),
                        text("business.hours_closes", props.locale, "Closes"),
                        &day.close,
                        "17:00",
                        FieldId::HoursClose(index),
                        props.state.focused,
                        weak,
                        on_action,
                    ))),
            );
            if !day.interval_valid() {
                body = body.child(
                    div()
                        .px(px(theme.spacing.s4))
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.danger.gpui())
                        .child(text(
                            "business.hours_times_hint",
                            props.locale,
                            "Enter times as HH:MM, for example 09:00 and 17:00.",
                        )),
                );
            }
        }
        if index + 1 < draft.days.len() {
            body = body.child(divider(theme));
        }
    }
    body = body.child(div().px(px(theme.spacing.s4)).py(px(theme.spacing.s4)).child(form_field(
        theme,
        "business-hours-note",
        text("business.cart_note", props.locale, "Note"),
        &draft.note,
        text("business.hours_note_optional", props.locale, "Add a note (optional)"),
        FieldId::HoursNote,
        props.state.focused,
        weak,
        on_action,
    )));
    let error = draft
        .validation_error()
        .map(|key| validation_error_text(key, props.locale).to_owned())
        .or_else(|| props.state.save_failed.clone());
    let can_save = draft.validation_error().is_none() && !props.state.saving;
    body = body.child(error_line(theme, error)).child(
        div().flex().justify_center().py(px(theme.spacing.s4)).child(pill_button(
            theme,
            "business-hours-save",
            if props.state.saving {
                text("common.saving", props.locale, "Saving\u{2026}").to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            can_save,
            BusinessAction::SaveHours,
            weak,
            on_action,
        )),
    );
    body
}

// ----------------------------------------------------------------
// Away and greeting messages
// ----------------------------------------------------------------

/// The away and greeting pages share one anatomy: the send
/// switch, the message, (away only) the schedule choices,
/// the recipient choices, and Save. The sections under the
/// switch rest while it is off, the native treatment: they
/// state the standing choices without offering taps the
/// switch would ignore.
fn auto_message_body<T: 'static>(
    props: &BusinessProps<'_>,
    kind: AutoKind,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let settings = props.state.auto_message(kind);
    let (switch_label, caption, field, field_id) = match kind {
        AutoKind::Away => (
            text("business.away_send", props.locale, "Send away message"),
            text(
                "business.away_send_caption",
                props.locale,
                "Automatically reply when you're away",
            ),
            FieldId::AwayMessage,
            "business-away-message",
        ),
        AutoKind::Greeting => (
            text("business.greeting_send", props.locale, "Send greeting message"),
            text(
                "business.greeting_send_caption",
                props.locale,
                "Automatically greet customers when they first message you",
            ),
            FieldId::GreetingMessage,
            "business-greeting-message",
        ),
    };
    let mut body = div()
        .flex()
        .flex_col()
        .child(toggle_row(
            theme,
            "business-auto-switch",
            switch_label,
            Some(caption),
            settings.enabled,
            BusinessAction::ToggleAutoMessage(kind),
            weak,
            on_action,
        ))
        .child(div().px(px(theme.spacing.s4)).py(px(theme.spacing.s3)).child(form_field(
            theme,
            field_id,
            text("business.message_label", props.locale, "Message"),
            &settings.message,
            text("business.message_placeholder", props.locale, "Enter your message"),
            field,
            props.state.focused,
            weak,
            on_action,
        )));
    if kind == AutoKind::Away {
        body =
            body.child(section_label(theme, text("business.schedule", props.locale, "Schedule")));
        for (index, schedule) in AwaySchedule::ALL.iter().enumerate() {
            let caption = match schedule {
                AwaySchedule::Custom if !settings.schedule_label.trim().is_empty() => {
                    Some(settings.schedule_label.trim().to_owned())
                }
                AwaySchedule::OutsideBusinessHours => Some(
                    text(
                        "business.schedule_uses_hours",
                        props.locale,
                        "Uses your business profile hours",
                    )
                    .to_owned(),
                ),
                _ => None,
            };
            body = body.child(radio_row(
                theme,
                ("business-away-schedule", index),
                schedule.label_in(props.locale).to_owned(),
                caption,
                settings.schedule == *schedule,
                BusinessAction::SetAwaySchedule(*schedule),
                weak,
                on_action,
            ));
        }
    }
    body =
        body.child(section_label(theme, text("business.recipients", props.locale, "Recipients")));
    for (index, recipients) in Recipients::ALL.iter().enumerate() {
        let caption = if recipients.needs_list() && settings.recipients == *recipients {
            Some(match settings.recipient_count {
                0 => {
                    text("business.contacts_none", props.locale, "No contacts selected").to_owned()
                }
                count => i18n::plural(
                    "business.contacts_one",
                    "business.contacts_many",
                    count as u64,
                    props.locale,
                ),
            })
        } else {
            None
        };
        body = body.child(radio_row(
            theme,
            ("business-auto-recipients", index),
            recipients.label_in(props.locale).to_owned(),
            caption,
            settings.recipients == *recipients,
            BusinessAction::SetRecipients { kind, recipients: *recipients },
            weak,
            on_action,
        ));
    }
    if let Some(reason) = props.automatic_messages.reason() {
        // No contract command saves this page: the reason
        // stands up front and Save rests disabled, the
        // catalog item editor's rule, instead of the page
        // refusing only at the tap.
        body = body.child(notice_card(theme, reason.to_owned()));
    }
    let error = if settings.enabled && settings.message.trim().is_empty() {
        Some(
            text("business.quick_reply_message_required", props.locale, "Enter a message.")
                .to_owned(),
        )
    } else {
        props.state.save_failed.clone()
    };
    body = body.child(error_line(theme, error)).child(
        div().flex().justify_center().py(px(theme.spacing.s4)).child(pill_button(
            theme,
            "business-auto-save",
            if props.state.saving {
                text("common.saving", props.locale, "Saving\u{2026}").to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            settings.save_enabled(props.state.saving, props.automatic_messages),
            BusinessAction::SaveAutoMessage(kind),
            weak,
            on_action,
        )),
    );
    body
}

// ----------------------------------------------------------------
// Quick replies
// ----------------------------------------------------------------

/// The quick replies list: the add row first, then one row
/// per reply (shortcut over message), the native list. An
/// empty list is its empty state with the add row standing,
/// so the first reply is one tap away.
fn quick_reply_row<T: 'static>(
    theme: Theme,
    index: usize,
    reply: &QuickReply,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let id = reply.id.clone();
    div()
        .id(("business-quick-reply", index))
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_secondary.gpui())
                .child("/"),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!("/{}", reply.shortcut)),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(reply.message.clone()),
                ),
        )
        .child(icons::element_resting(Icon::ChevronRight, icons::SIZE_MENU, colors.text_faint))
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            BusinessAction::EditQuickReply(Some(id)),
            false,
        ))
}

/// The quick replies content revision: reply
/// identities and message lengths.
fn quick_revision<'a>(props: &BusinessProps<'a>) -> Vec<(&'a str, usize)> {
    props.quick_replies.iter().map(|reply| (reply.id.as_str(), reply.message.len())).collect()
}

fn quick_replies_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let mut items: Items<T> = Vec::new();
    items.push(item(move |weak| {
        nav_row(
            theme,
            "business-quick-add",
            Icon::Plus,
            text("business.quick_reply_add", locale, "Add quick reply").to_owned(),
            None,
            true,
            BusinessAction::EditQuickReply(None),
            weak,
            on_action,
        )
        .into_any_element()
    }));
    if props.quick_replies.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Reply,
                text("business.quick_reply_empty", locale, "No quick replies yet"),
                text(
                    "business.quick_reply_empty_caption",
                    locale,
                    "Create shortcuts for messages you send often. Type / in a chat to use one.",
                ),
            )
            .into_any_element()
        }));
        return finish(
            &props.state.quick_scroll,
            items,
            weak,
            0,
            "business-quick-replies",
            quick_revision(props),
        );
    }
    for (index, reply) in props.quick_replies.iter().enumerate() {
        let reply = reply.clone();
        items.push(item(move |weak| {
            quick_reply_row(theme, index, &reply, weak, on_action).into_any_element()
        }));
    }
    finish(
        &props.state.quick_scroll,
        items,
        weak,
        props.quick_replies.len(),
        "business-quick-replies",
        quick_revision(props),
    )
}

/// The quick reply editor: message, shortcut, keywords, the
/// native form. Save rests disabled until the draft
/// validates; delete stands only while editing.
fn quick_reply_editor_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let draft = &props.state.quick_reply_draft;
    let focused = props.state.focused;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s4))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .child(form_field(
            theme,
            "business-quick-message",
            text("business.message_label", props.locale, "Message"),
            &draft.message,
            text("business.message_placeholder", props.locale, "Enter your message"),
            FieldId::QuickReplyMessage,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-quick-shortcut",
            text("business.quick_reply_shortcut", props.locale, "Shortcut"),
            &draft.shortcut,
            text("business.quick_reply_shortcut", props.locale, "Shortcut"),
            FieldId::QuickReplyShortcut,
            focused,
            weak,
            on_action,
        ))
        .child(form_field(
            theme,
            "business-quick-keywords",
            text("business.quick_reply_keywords", props.locale, "Keywords"),
            &draft.keywords,
            text("business.quick_reply_keywords_optional", props.locale, "Keywords (optional)"),
            FieldId::QuickReplyKeywords,
            focused,
            weak,
            on_action,
        ));
    body = body.child(prose(
        theme,
        text(
            "business.quick_reply_hint",
            props.locale,
            "Type / followed by the shortcut in a chat to insert this message.",
        )
        .to_owned(),
    ));
    let error = draft
        .validation_error()
        .map(|key| validation_error_text(key, props.locale).to_owned())
        .or_else(|| props.state.save_failed.clone());
    body = body.child(error_line(theme, error)).child(div().flex().justify_center().child(
        pill_button(
            theme,
            "business-quick-save",
            if props.state.saving {
                text("common.saving", props.locale, "Saving\u{2026}").to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            draft.validation_error().is_none() && !props.state.saving,
            BusinessAction::SaveQuickReply,
            weak,
            on_action,
        ),
    ));
    if draft.id.is_some() {
        body = body.child(div().flex().justify_center().child(text_button(
            theme,
            "business-quick-delete",
            text("business.quick_reply_delete", props.locale, "Delete quick reply"),
            true,
            BusinessAction::DeleteQuickReply,
            weak,
            on_action,
        )));
    }
    body
}

// ----------------------------------------------------------------
// Labels
// ----------------------------------------------------------------

/// The labels list: the new-label row first, then labels in
/// name order (color dot in its tinted seat, name, tagged
/// chat count). The row body filters the chat list; the
/// trailing control opens the editor, so opening the editor
/// never filters. Ported from the egui labels panel.
fn label_row<T: 'static>(
    theme: Theme,
    locale: Locale,
    index: usize,
    label: &Label,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let color = label_color(label.color);
    let seat = colors.bg_panel.mix(color, 0.22);
    let filter_id = label.id.clone();
    let edit_id = label.id.clone();
    let count_text = if label.chat_count == 1 {
        text("labels.chat_count_one", locale, "1 chat").to_owned()
    } else {
        i18n::tf("labels.chat_count_many", locale, &[("count", &label.chat_count.to_string())])
    };
    let row_label = format!("{}, {}", label.name, count_text);
    let edit_label = format!("{}: {}", text("labels.edit", locale, "Edit label"), label.name);
    div()
        .id(("business-label", index))
        .role(Role::Button)
        .aria_label(row_label)
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(28.0))
                .flex_none()
                .rounded_full()
                .bg(seat.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(14.0)).rounded_full().bg(color.gpui())),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(label.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(count_text),
                ),
        )
        .child(
            icon_button(
                theme,
                ("business-label-edit", index),
                Icon::Edit,
                text("labels.edit", locale, "Edit label"),
                BusinessAction::EditLabel(Some(edit_id)),
                weak,
                on_action,
            )
            .aria_label(edit_label),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            BusinessAction::FilterByLabel(filter_id),
            false,
        ))
}

/// The labels content revision: label identities,
/// names and chat counts.
fn labels_revision<'a>(props: &BusinessProps<'a>) -> Vec<(&'a str, &'a str, usize)> {
    props
        .labels
        .iter()
        .map(|label| (label.id.as_str(), label.name.as_str(), label.chat_count))
        .collect()
}

fn labels_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let mut items: Items<T> = Vec::new();
    items.push(item(move |weak| {
        nav_row(
            theme,
            "business-label-add",
            Icon::Plus,
            text("labels.new", locale, "New label").to_owned(),
            None,
            true,
            BusinessAction::EditLabel(None),
            weak,
            on_action,
        )
        .into_any_element()
    }));
    if props.labels.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Label,
                text("labels.empty", locale, "No labels yet"),
                text(
                    "labels.empty_caption",
                    locale,
                    "Labels keep chats and messages organized, synced across your devices.",
                ),
            )
            .into_any_element()
        }));
        return finish(
            &props.state.labels_scroll,
            items,
            weak,
            0,
            "business-labels",
            labels_revision(props),
        );
    }
    let mut labels: Vec<Label> = props.labels.to_vec();
    sort_labels_by_name(&mut labels);
    let rows = labels.len();
    for (index, label) in labels.into_iter().enumerate() {
        items.push(item(move |weak| {
            label_row(theme, locale, index, &label, weak, on_action).into_any_element()
        }));
    }
    finish(&props.state.labels_scroll, items, weak, rows, "business-labels", labels_revision(props))
}

/// The label editor: name, the palette as a swatch grid
/// with the standing color ringed, Save gated on the name
/// rules, delete while editing.
fn label_editor_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let draft = &props.state.label_draft;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(theme.spacing.s4))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s3))
        .child(form_field(
            theme,
            "business-label-name",
            text("labels.name", props.locale, "Name"),
            &draft.name,
            text("labels.name", props.locale, "Name"),
            FieldId::LabelName,
            props.state.focused,
            weak,
            on_action,
        ))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(text("labels.color", props.locale, "Color")),
        );
    // Five swatches a row over the twenty-color palette.
    for (row_index, row) in LABEL_PALETTE.chunks(5).enumerate() {
        let swatches: Vec<AnyElement> = row
            .iter()
            .enumerate()
            .map(|(column, hex)| {
                let index = (row_index * 5 + column) as i32;
                let selected = draft.color.rem_euclid(20) == index;
                div()
                    .id(("business-label-color", index as usize))
                    .role(Role::Button)
                    .aria_label(i18n::tf(
                        "labels.color_number",
                        props.locale,
                        &[("number", &(index + 1).to_string())],
                    ))
                    .size(px(44.0))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(if selected { colors.accent } else { colors.border }.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(32.0))
                            .rounded_full()
                            .bg(Color::opaque(*hex).gpui())
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(selected, |disc| {
                                disc.child(icons::element_resting(
                                    Icon::Check,
                                    icons::SIZE_ROW,
                                    colors.on_accent,
                                ))
                            }),
                    )
                    .on_click(crate::r#virtual::dispatch(
                        weak,
                        on_action,
                        BusinessAction::SetLabelColor(index),
                        false,
                    ))
                    .into_any_element()
            })
            .collect();
        body = body.child(div().flex().gap(px(theme.spacing.s3)).children(swatches));
    }
    let error = draft
        .validation_error(props.labels)
        .map(|key| label_error_text(key, props.locale).to_owned())
        .or_else(|| props.state.save_failed.clone());
    body = body.child(error_line(theme, error)).child(div().flex().justify_center().child(
        pill_button(
            theme,
            "business-label-save",
            if props.state.saving {
                text("common.saving", props.locale, "Saving\u{2026}").to_owned()
            } else {
                text("common.save", props.locale, "Save").to_owned()
            },
            draft.validation_error(props.labels).is_none() && !props.state.saving,
            BusinessAction::SaveLabel,
            weak,
            on_action,
        ),
    ));
    if draft.id.is_some() {
        body = body.child(div().flex().justify_center().child(text_button(
            theme,
            "business-label-delete",
            text("labels.delete", props.locale, "Delete label"),
            true,
            BusinessAction::DeleteLabel,
            weak,
            on_action,
        )));
    }
    body
}

/// One lists roster avatar at the picker seat.
fn lists_avatar(theme: Theme, row: &ListsRosterRow, size: f32) -> AnyElement {
    crate::avatar::seeded(
        theme,
        &row.name,
        if row.group {
            crate::avatar::AvatarKind::Group
        } else {
            crate::avatar::AvatarKind::Person
        },
        row.photo.as_ref(),
        size,
        row.avatar_seed,
    )
}

/// The lists create page and the member picker over it,
/// the egui page whole: back header (the business
/// header, title switching with the picker), the name
/// field over its underline with the emoji button, the
/// Included section with its add row and picked rows,
/// and the create pill pinned to the foot, live once a
/// name stands. The picker paints its search pill over
/// the roster rows with their check discs; a search
/// that matches nothing paints the composed empty
/// state. Picked rows name chats the roster still
/// holds; a picked chat that left the roster paints
/// nothing and tags nothing on create.
fn lists_create_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let colors = theme.colors;
    let locale = props.locale;
    let draft = &props.state.lists_create;
    if draft.picker_open {
        let needle = draft.picker_search.trim().to_lowercase();
        let mut body = div().flex().flex_col().px(px(theme.spacing.s4)).pt(px(theme.spacing.s3));
        body = body.child(search_field(
            theme,
            "business-lists-picker-search",
            &draft.picker_search,
            text("chats.search_hint", locale, "Search or start new chat"),
            FieldId::ListsPickerSearch,
            SearchTarget::ListsPicker,
            weak,
            on_action,
        ));
        let visible: Vec<&ListsRosterRow> = props
            .lists_roster
            .iter()
            .filter(|row| needle.is_empty() || row.name.to_lowercase().contains(&needle))
            .collect();
        if visible.is_empty() {
            return body.child(empty_state(
                theme,
                Icon::Search,
                text("chats.no_match", locale, "No chats match this filter."),
                text("chats.no_match_caption", locale, "Try a different search or filter."),
            ));
        }
        for (index, row) in visible.into_iter().enumerate() {
            let picked = draft.picked.contains(&row.chat_id);
            let check = if picked {
                div()
                    .size(px(22.0))
                    .flex_none()
                    .rounded_full()
                    .bg(colors.accent.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::element_resting(Icon::Check, 14.0, colors.on_accent))
            } else {
                div()
                    .size(px(22.0))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(colors.text_secondary.gpui())
            };
            body = body.child(
                crate::a11y::checkbox(row.name.clone(), crate::a11y::TriState::from_bool(picked))
                    .apply(
                        div()
                            .id(("business-lists-pick", index))
                            .h(px(56.0))
                            .flex()
                            .items_center()
                            .gap(px(theme.spacing.s3))
                            .cursor_pointer()
                            .hover(|style| style.bg(colors.bg_search.gpui())),
                    )
                    .child(lists_avatar(theme, row, 40.0))
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .truncate()
                            .text_size(px(theme.type_scale.body))
                            .child(row.name.clone()),
                    )
                    .child(check)
                    .on_click(crate::r#virtual::dispatch(
                        weak,
                        on_action,
                        BusinessAction::ToggleListsPick(row.chat_id),
                        false,
                    )),
            );
        }
        return body;
    }
    let name_empty = draft.name.trim().is_empty();
    let name_label = text("lists.name_label", locale, "List name");
    let mut body = div()
        .flex()
        .flex_col()
        .h_full()
        .px(px(theme.spacing.s4))
        .pt(px(theme.spacing.s4))
        .child(
            div()
                .text_size(px(theme.type_scale.caption))
                .text_color(colors.text_secondary.gpui())
                .child(name_label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(theme.spacing.s2))
                .child(
                    crate::a11y::text_input(name_label, draft.name.clone(), name_label).apply(
                        div()
                            .id("business-lists-name")
                            .flex_1()
                            .min_h(px(theme.layout.search_pill))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .child(
                                div()
                                    .flex_1()
                                    .overflow_hidden()
                                    .truncate()
                                    .text_size(px(theme.type_scale.body))
                                    .text_color(
                                        if draft.name.is_empty() {
                                            colors.text_secondary
                                        } else {
                                            colors.text_primary
                                        }
                                        .gpui(),
                                    )
                                    .child(if draft.name.is_empty() {
                                        name_label.to_owned()
                                    } else {
                                        draft.name.clone()
                                    }),
                            )
                            .on_click(crate::r#virtual::dispatch(
                                weak,
                                on_action,
                                BusinessAction::FocusField(FieldId::ListsName),
                                false,
                            )),
                    ),
                )
                .child(icon_button(
                    theme,
                    "business-lists-emoji",
                    Icon::Smile,
                    text("emoji.tab", locale, "Emoji"),
                    BusinessAction::PickListsEmoji,
                    weak,
                    on_action,
                )),
        )
        .child(
            div().h(px(1.5)).bg(if props.state.focused == Some(FieldId::ListsName) {
                colors.accent
            } else {
                colors.border
            }
            .gpui()),
        )
        .child(
            div()
                .pt(px(theme.spacing.s6))
                .pb(px(theme.spacing.s2))
                .text_size(px(theme.type_scale.caption))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.text_secondary.gpui())
                .child(text("lists.includes", locale, "Included")),
        )
        .child(
            div()
                .id("business-lists-add-people")
                .role(Role::Button)
                .aria_label(text("lists.add_people", locale, "Add people or groups"))
                .h(px(48.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded_full()
                        .bg(colors.accent.gpui())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::element_resting(Icon::Plus, 20.0, colors.on_accent)),
                )
                .child(div().text_size(px(theme.type_scale.body)).child(text(
                    "lists.add_people",
                    locale,
                    "Add people or groups",
                )))
                .on_click(crate::r#virtual::dispatch(
                    weak,
                    on_action,
                    BusinessAction::OpenListsPicker,
                    false,
                )),
        );
    for (index, chat_id) in draft.picked.iter().enumerate() {
        let Some(row) = props.lists_roster.iter().find(|row| row.chat_id == *chat_id) else {
            continue;
        };
        let remove_label = format!("{}, {}", text("common.remove", locale, "Remove"), row.name);
        body = body.child(
            div()
                .h(px(40.0))
                .flex()
                .items_center()
                .gap(px(theme.spacing.s3))
                .child(lists_avatar(theme, row, 40.0))
                .child(
                    div()
                        .flex_1()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .child(row.name.clone()),
                )
                .child(
                    icon_button(
                        theme,
                        ("business-lists-remove", index),
                        Icon::X,
                        text("common.remove", locale, "Remove"),
                        BusinessAction::RemoveListsPick(*chat_id),
                        weak,
                        on_action,
                    )
                    .aria_label(remove_label),
                ),
        );
    }
    body.child(error_line(theme, props.state.save_failed.clone())).child(div().flex_1()).child(
        div().flex().justify_center().pb(px(theme.spacing.s3)).child(pill_button(
            theme,
            "business-lists-create",
            text("lists.create_action", locale, "Create list").to_owned(),
            !name_empty && !props.state.saving,
            BusinessAction::CreateList,
            weak,
            on_action,
        )),
    )
}

// ----------------------------------------------------------------
// Payments
// ----------------------------------------------------------------

/// Payments over caller truth: loading rows while the check
/// stands in flight, the notice card alone while unavailable,
/// and the native Payment methods and History sections only
/// once payments answer available. No balance, method or
/// history entry is ever invented here, and no section paints
/// over lists nobody fetched.
fn payment_record_row<T: 'static>(
    theme: Theme,
    index: usize,
    record: &PaymentRecord,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    let id = record.id.clone();
    div()
        .id(("business-payment-record", index))
        .min_h(px(ROW_MIN_H))
        .px(px(theme.spacing.s4))
        .py(px(theme.spacing.s2_5))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s4))
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(
            div()
                .size(px(40.0))
                .flex_none()
                .rounded_full()
                .bg(colors.bg_tile.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(
                    if record.incoming { Icon::Download } else { Icon::ArrowUp },
                    icons::SIZE_MENU,
                    colors.text_secondary,
                )),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(theme.spacing.half))
                .child(
                    div()
                        .overflow_hidden()
                        .truncate()
                        .text_size(px(theme.type_scale.body))
                        .font_weight(FontWeight::MEDIUM)
                        .child(record.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(theme.type_scale.caption))
                        .text_color(colors.text_secondary.gpui())
                        .child(record.subtitle.clone()),
                ),
        )
        .child(
            div()
                .text_size(px(theme.type_scale.body))
                .font_weight(FontWeight::MEDIUM)
                .text_color(
                    if record.incoming { colors.accent } else { colors.text_primary }.gpui(),
                )
                .child(record.amount_label.clone()),
        )
        .on_click(crate::r#virtual::dispatch(
            weak,
            on_action,
            BusinessAction::OpenPaymentRecord(id),
            false,
        ))
}

/// The payments content revision: method and history
/// identities.
fn payments_revision<'a>(props: &BusinessProps<'a>) -> (Vec<&'a str>, Vec<&'a str>) {
    (
        props.payment_methods.iter().map(|method| method.id.as_str()).collect(),
        props.payment_history.iter().map(|record| record.id.as_str()).collect(),
    )
}

fn payments_body<T: 'static>(
    props: &BusinessProps<'_>,
    weak: &gpui::WeakEntity<T>,
    on_action: BusinessHandler<T>,
) -> (AnyElement, bool) {
    let theme = props.theme;
    let locale = props.locale;
    let mut items: Items<T> = Vec::new();
    if !props.payments.shows_sections() {
        match props.payments {
            PaymentsAvailability::Loading => {
                items.push(item(move |_weak| loading_rows(theme, 2).into_any_element()));
            }
            PaymentsAvailability::Unavailable(reason) => {
                let reason = reason.clone();
                items
                    .push(item(move |_weak| notice_card(theme, reason.clone()).into_any_element()));
            }
            PaymentsAvailability::Available => {}
        }
        return finish(
            &props.state.payments_scroll,
            items,
            weak,
            0,
            "business-payments",
            payments_revision(props),
        );
    }
    items.push(item(move |_weak| {
        section_label(theme, text("business.payments_methods", locale, "Payment methods"))
            .into_any_element()
    }));
    if props.payment_methods.is_empty() {
        items.push(item(move |_weak| {
            prose(
                theme,
                text(
                    "business.payments_add_caption",
                    locale,
                    "Add a payment method to send and receive payments.",
                )
                .to_owned(),
            )
            .into_any_element()
        }));
    }
    for (index, method) in props.payment_methods.iter().enumerate() {
        let method = method.clone();
        items.push(item(move |weak| {
            nav_row(
                theme,
                ("business-payment-method", index),
                Icon::Bolt,
                method.name.clone(),
                method.detail.clone(),
                true,
                BusinessAction::OpenPaymentMethod(method.id.clone()),
                weak,
                on_action,
            )
            .into_any_element()
        }));
    }
    items.push(item(move |weak| {
        nav_row(
            theme,
            "business-payment-add",
            Icon::Plus,
            text("business.payments_add", locale, "Add payment method").to_owned(),
            None,
            true,
            BusinessAction::AddPaymentMethod,
            weak,
            on_action,
        )
        .into_any_element()
    }));
    items.push(item(move |_weak| {
        section_label(theme, text("business.payments_history", locale, "History"))
            .into_any_element()
    }));
    let rows = props.payment_methods.len() + props.payment_history.len();
    if props.payment_history.is_empty() {
        items.push(item(move |_weak| {
            empty_state(
                theme,
                Icon::Bolt,
                text("business.payments_history_empty", locale, "No payment history"),
                text(
                    "business.payments_history_empty_caption",
                    locale,
                    "Payments you send and receive will show here.",
                ),
            )
            .into_any_element()
        }));
        return finish(
            &props.state.payments_scroll,
            items,
            weak,
            rows,
            "business-payments",
            payments_revision(props),
        );
    }
    for (index, record) in props.payment_history.iter().enumerate() {
        let record = record.clone();
        items.push(item(move |weak| {
            payment_record_row(theme, index, &record, weak, on_action).into_any_element()
        }));
    }
    finish(
        &props.state.payments_scroll,
        items,
        weak,
        rows,
        "business-payments",
        payments_revision(props),
    )
}

// ----------------------------------------------------------------
// Tests
// ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Scheme;

    fn product(id: &str, price: Option<i64>) -> Product {
        Product {
            id: id.to_owned(),
            name: Some(format!("Item {id}")),
            description: None,
            price_amount_1000: price,
            sale_amount_1000: None,
            price_currency: Some("IDR".to_owned()),
            availability: None,
            hidden: false,
            image: None,
        }
    }

    #[test]
    fn money_formats_like_the_egui_shell() {
        assert_eq!(format_money(1_990, "USD"), "USD 1.99");
        assert_eq!(format_money(25_000_000, "IDR"), "IDR 25,000");
        assert_eq!(format_money(1_234_567, "IDR"), "IDR 1,234.567");
        assert_eq!(format_money(0, "IDR"), "IDR 0");
        assert_eq!(format_money(-500, ""), "-0.50");
    }

    #[test]
    fn share_profile_text_names_the_business_over_its_number() {
        assert_eq!(
            share_profile_text("Demo Shop", Some("6281200000002")),
            "Demo Shop\n+6281200000002"
        );
        // No known number form shares the name alone,
        // never a blank or invented number line.
        assert_eq!(share_profile_text("Demo Shop", None), "Demo Shop");
        assert_eq!(share_profile_text("Demo Shop", Some("  ")), "Demo Shop");
    }

    #[test]
    fn pages_drill_and_return() {
        assert_eq!(BusinessPage::Tools.parent(), None);
        assert_eq!(BusinessPage::Hours.parent(), Some(BusinessPage::Profile));
        assert_eq!(BusinessPage::ProductDetail.parent(), Some(BusinessPage::Catalog));
        assert_eq!(BusinessPage::Cart.parent(), Some(BusinessPage::Catalog));
        assert_eq!(BusinessPage::LabelEditor.parent(), Some(BusinessPage::Labels));
        assert_eq!(BusinessPage::Payments.title(), "Payments");
    }

    #[test]
    fn catalog_and_cart_scroll_key_on_the_business_chat_not_the_name() {
        // Two businesses sharing one display name are
        // different lists; one business renamed is the
        // same list. The name is not an identity input.
        assert_ne!(
            catalog_identity(false, Some(ChatId(1)), ""),
            catalog_identity(false, Some(ChatId(2)), "")
        );
        assert_ne!(cart_identity(false, Some(ChatId(1))), cart_identity(false, Some(ChatId(2))));
        assert_eq!(cart_identity(true, None), cart_identity(true, None));
        assert_ne!(cart_identity(true, None), cart_identity(false, Some(ChatId(1))));
        // The standing identity follows the same rule on
        // both pages, whatever name paints.
        let profile = ProfileLoad::Loading;
        let catalog = CatalogData::default();
        let payments = PaymentsAvailability::Loading;
        let category_directory = CategoryDirectory::default();
        let order_action = BusinessActionAvailability::Available;
        let standing = |page, name, chat| {
            let state = BusinessState { page, ..BusinessState::default() };
            let props = BusinessProps {
                theme: Theme::for_scheme(Scheme::Dark),
                state: &state,
                own: false,
                business_name: name,
                business_chat: chat,
                profile: &profile,
                catalog: &catalog,
                orders: &[],
                order_load: None,
                quick_replies: &[],
                labels: &[],
                category_directory: &category_directory,
                lists_roster: &[],
                payments: &payments,
                payment_methods: &[],
                payment_history: &[],
                order_placement: &order_action,
                order_update: &order_action,
                catalog_edit: &order_action,
                automatic_messages: &order_action,
                now: None,
                width: WIDTH,
                locale: Locale::En,
            };
            standing_identity(&props)
        };
        for page in [BusinessPage::Catalog, BusinessPage::Cart] {
            assert_eq!(
                standing(page, "Toko Berkah", Some(ChatId(1))),
                standing(page, "Berkah Store", Some(ChatId(1)))
            );
            assert_ne!(
                standing(page, "Toko Berkah", Some(ChatId(1))),
                standing(page, "Toko Berkah", Some(ChatId(2)))
            );
        }
        assert_ne!(
            standing(BusinessPage::Catalog, "Toko", Some(ChatId(1))),
            standing(BusinessPage::Cart, "Toko", Some(ChatId(1)))
        );
    }

    #[test]
    fn catalog_never_reads_loading_as_empty() {
        let mut catalog = CatalogData { loading: true, ..CatalogData::default() };
        assert_eq!(catalog.view_kind(false), CatalogView::Loading);
        // Landed empty: both legs answered, nothing to show.
        catalog.loading = false;
        catalog.landed = true;
        catalog.collections = Some(Vec::new());
        assert_eq!(catalog.view_kind(false), CatalogView::Empty);
        // A hidden-only page is empty for customers, content
        // for the merchant, and its cursor still offers.
        let mut hidden = product("1", Some(1000));
        hidden.hidden = true;
        catalog.products = vec![hidden];
        catalog.has_next_page = true;
        assert_eq!(catalog.view_kind(false), CatalogView::Empty);
        assert_eq!(catalog.view_kind(true), CatalogView::Content);
        assert!(catalog.offers_next_page());
        // Content wins over a later failure.
        catalog.products = vec![product("2", Some(1000))];
        catalog.failed = Some("boom".to_owned());
        assert_eq!(catalog.view_kind(false), CatalogView::Content);
        // Failure with nothing landed reads failed.
        catalog.products.clear();
        assert_eq!(catalog.view_kind(false), CatalogView::Failed);
    }

    #[test]
    fn catalog_retry_reasks_the_failed_collections_leg() {
        // A collections failure over a landed empty page
        // reads failed, and its retry owes the collections
        // alone: re-asking the landed page would latch in
        // the adapter and leave the failure standing.
        let mut catalog = CatalogData {
            landed: true,
            collections_failed: Some("boom".to_owned()),
            ..CatalogData::default()
        };
        assert_eq!(catalog.view_kind(false), CatalogView::Failed);
        assert_eq!(catalog.retry_plan(), (false, true));
        // Both legs failed with nothing landed: both retry.
        catalog.landed = false;
        catalog.failed = Some("boom".to_owned());
        assert_eq!(catalog.retry_plan(), (true, true));
        // A page failure over landed content with the
        // collections answered re-asks the page, never a
        // dead button.
        catalog.landed = true;
        catalog.collections = Some(Vec::new());
        catalog.collections_failed = None;
        catalog.products = vec![product("1", Some(1000))];
        assert_eq!(catalog.retry_plan(), (true, false));
        // A leg already in flight is never re-asked.
        catalog.loading = true;
        catalog.collections_loading = true;
        catalog.collections_failed = Some("boom".to_owned());
        assert_eq!(catalog.retry_plan(), (false, false));
    }

    #[test]
    fn catalog_search_owes_flat_matches_below_the_sections() {
        let mut flat_only = product("2", Some(1000));
        flat_only.name = Some("Beans".to_owned());
        let mut hidden = product("3", Some(1000));
        hidden.name = Some("Beans hidden".to_owned());
        hidden.hidden = true;
        let catalog = CatalogData {
            products: vec![product("1", Some(1000)), flat_only, hidden],
            collections: Some(vec![Collection {
                id: Some("c1".to_owned()),
                name: Some("Kits".to_owned()),
                products: vec![product("1", Some(1000))],
            }]),
            landed: true,
            ..CatalogData::default()
        };
        // The section paints item 1; the flat-only match
        // still stands below it, and the hidden match
        // stays out of the browsing catalog.
        let tail = catalog.search_tail(false, "beans");
        assert_eq!(tail.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["2"]);
        // The merchant sees the hidden match too.
        let tail = catalog.search_tail(true, "beans");
        assert_eq!(tail.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["2", "3"]);
        // No query, no tail: the sections are the page.
        assert!(catalog.search_tail(false, "").is_empty());
        // A match the section already paints owes no tail.
        assert!(catalog.search_tail(false, "item 1").is_empty());
    }

    #[test]
    fn catalog_revision_remeasures_when_collections_land() {
        let flat = CatalogData {
            products: vec![product("1", Some(1000))],
            landed: true,
            ..CatalogData::default()
        };
        let mut sectioned = flat.clone();
        sectioned.collections = Some(vec![Collection {
            id: Some("c1".to_owned()),
            name: Some("Kits".to_owned()),
            products: vec![product("1", Some(1000))],
        }]);
        // Same flat list, same item count once the header
        // stands: the revision still moves, so the header
        // never inherits a product row's cached height.
        assert_ne!(catalog_revision(&flat, "Toko"), catalog_revision(&sectioned, "Toko"));
        assert_eq!(catalog_revision(&sectioned, "Toko"), catalog_revision(&sectioned, "Toko"));
        // The collections wait and the header name are
        // painted heights too.
        let mut waiting = sectioned.clone();
        waiting.collections_loading = true;
        assert_ne!(catalog_revision(&sectioned, "Toko"), catalog_revision(&waiting, "Toko"));
        assert_ne!(
            catalog_revision(&sectioned, "Toko"),
            catalog_revision(&sectioned, "Toko Berkah")
        );
    }

    #[test]
    fn cart_quantities_and_subtotal_stay_honest() {
        let mut cart = Cart::default();
        assert!(cart.add(product("1", Some(10_000))));
        assert!(cart.add(product("1", Some(10_000))));
        assert_eq!(cart.unit_count(), 2);
        assert_eq!(cart.subtotal(), Some((20_000, "IDR".to_owned())));
        // An unpriced line states no subtotal: the priced
        // sum alone would dress a partial total as the
        // checkout total.
        assert!(cart.add(product("2", None)));
        assert_eq!(cart.subtotal(), None);
        assert!(cart.remove("2"));
        assert!(cart.add(product("2", None)));
        // Mixed currencies state no subtotal.
        let mut foreign = product("3", Some(5_000));
        foreign.price_currency = Some("USD".to_owned());
        assert!(cart.add(foreign));
        assert_eq!(cart.subtotal(), None);
        // Out of stock and hidden never enter.
        let mut sold_out = product("4", Some(1_000));
        sold_out.availability = Some("OUT_OF_STOCK".to_owned());
        assert!(!cart.add(sold_out));
        let mut hidden = product("5", Some(1_000));
        hidden.hidden = true;
        assert!(!cart.add(hidden));
        // Zero removes, the cap clamps.
        assert!(cart.set_quantity("1", 0));
        assert!(cart.items.iter().all(|i| i.product.id != "1"));
        assert!(cart.set_quantity("2", 10_000));
        assert_eq!(cart.items[0].quantity, MAX_CART_QUANTITY);
        assert!(!cart.set_quantity("missing", 1));
    }

    #[test]
    fn sale_price_is_the_price_that_applies() {
        let mut item = product("1", Some(10_000));
        assert_eq!(item.effective_price_1000(), Some(10_000));
        item.sale_amount_1000 = Some(7_500);
        assert_eq!(item.effective_price_1000(), Some(7_500));
    }

    #[test]
    fn catalog_item_editor_seeds_and_validates_honestly() {
        // A product standing only in a collection resolves
        // for the editor, and the draft seeds its regular
        // price, never the sale price a save would rewrite.
        let mut item = product("7", Some(25_000_000));
        item.sale_amount_1000 = Some(20_000_000);
        item.hidden = true;
        let catalog = CatalogData {
            collections: Some(vec![Collection {
                id: Some("c1".to_owned()),
                name: Some("Drinks".to_owned()),
                products: vec![item],
            }]),
            ..CatalogData::default()
        };
        let found = catalog.product("7").expect("collection product resolves");
        let mut draft = ProductDraft::from_product(found);
        assert_eq!(draft.id.as_deref(), Some("7"));
        assert_eq!(draft.price, "IDR 25,000");
        assert!(draft.hidden);
        assert_eq!(draft.validation_error(), None);
        // Typed prices read as one non-negative number.
        for bad in ["abc", "-5", "1.2.3", "25 000", ".5", "5."] {
            draft.price = bad.to_owned();
            assert_eq!(draft.validation_error(), Some("business.item_price_invalid"), "{bad}");
        }
        draft.price = "25000.50".to_owned();
        assert_eq!(draft.validation_error(), None);
        // A stated link must be one plain address.
        draft.link = "file:///etc/passwd".to_owned();
        assert_eq!(draft.validation_error(), Some("business.item_link_invalid"));
        draft.link = "localhost".to_owned();
        assert_eq!(draft.validation_error(), Some("business.item_link_invalid"));
        draft.link = "example.com/item".to_owned();
        assert_eq!(draft.validation_error(), None);
        assert_eq!(
            validation_error_text("business.item_price_invalid", Locale::Id),
            "Masukkan harga sebagai angka, misalnya 25000."
        );
    }

    #[test]
    fn payments_sections_wait_for_an_available_answer() {
        assert!(!PaymentsAvailability::Loading.shows_sections());
        assert!(!PaymentsAvailability::Unavailable("not here".to_owned()).shows_sections());
        assert!(PaymentsAvailability::Available.shows_sections());
    }

    #[test]
    fn business_actions_state_their_reason_until_available() {
        let unavailable = BusinessActionAvailability::Unavailable("no contract command".to_owned());
        assert!(!unavailable.is_available());
        assert_eq!(unavailable.reason(), Some("no contract command"));
        assert!(BusinessActionAvailability::Available.is_available());
        assert_eq!(BusinessActionAvailability::Available.reason(), None);
    }

    #[test]
    fn order_status_words_and_items_line() {
        assert_eq!(OrderStatus::from_wire("INQUIRY").word(), Some("Inquiry"));
        assert_eq!(OrderStatus::from_wire("ACCEPTED").word(), Some("Accepted"));
        assert_eq!(OrderStatus::from_wire("DECLINED").word(), Some("Declined"));
        assert_eq!(OrderStatus::from_wire("SHIPPED").word(), None);
        assert_eq!(order_items_text(1), "1 item");
        assert_eq!(order_items_text(3), "3 items");
        // The card summary line, the egui wording: an
        // unnamed status adds no invented word.
        assert_eq!(
            order_summary_line(2, 2000, "IDR", "INQUIRY", Locale::En),
            "2 items \u{b7} IDR 2 \u{b7} Inquiry"
        );
        assert_eq!(
            order_summary_line(1, 1500, "IDR", "SHIPPED", Locale::En),
            "1 item \u{b7} IDR 1.50"
        );
    }

    #[test]
    fn hours_text_and_interval_rules() {
        let specific = HoursMode::Specific { open_minutes: Some(540), close_minutes: Some(1020) };
        assert_eq!(specific.text(), "09:00 - 17:00");
        assert_eq!(specific.valid_interval(), Some((540, 1020)));
        // An equal pair is not a 24 hour day.
        let equal = HoursMode::Specific { open_minutes: Some(540), close_minutes: Some(540) };
        assert_eq!(equal.valid_interval(), None);
        assert_eq!(equal.text(), "Specific hours");
        assert_eq!(HoursMode::Open24h.text(), "Open 24 hours");
        assert_eq!(HoursMode::from_wire("whenever", None, None).text(), "whenever");
        assert_eq!(parse_hhmm("9:05"), Some(545));
        assert_eq!(parse_hhmm("24:00"), Some(1440));
        assert_eq!(parse_hhmm("24:01"), None);
        assert_eq!(parse_hhmm("9 :05"), None);
        assert_eq!(parse_hhmm("-1:00"), None);
    }

    #[test]
    fn open_status_handles_overnight_and_always_open() {
        let mut profile = BusinessProfile {
            hours: vec![DayHours {
                day: Weekday::Monday,
                mode: HoursMode::Specific {
                    open_minutes: Some(22 * 60),
                    close_minutes: Some(2 * 60),
                },
            }],
            ..BusinessProfile::default()
        };
        // Monday 23:00 is inside the evening half.
        assert_eq!(profile.open_status(Weekday::Monday, 23 * 60).map(|s| s.0), Some(true));
        // Tuesday 01:00 is yesterday's spill.
        assert_eq!(profile.open_status(Weekday::Tuesday, 60).map(|s| s.0), Some(true));
        // Tuesday noon: no stated day, closed.
        assert_eq!(profile.open_status(Weekday::Tuesday, 12 * 60).map(|s| s.0), Some(false));
        // No hours stated: no status row at all.
        profile.hours.clear();
        assert_eq!(profile.open_status(Weekday::Monday, 600), None);
        // Always open needs all seven days.
        profile.hours = Weekday::WEEK
            .iter()
            .map(|day| DayHours { day: *day, mode: HoursMode::Open24h })
            .collect();
        assert_eq!(
            profile.open_status(Weekday::Friday, 0),
            Some((true, "Open 24 hours".to_owned()))
        );
        // The same standings in Indonesian, for the info
        // drawer business section.
        assert_eq!(
            profile.open_status_in(Weekday::Friday, 0, Locale::Id),
            Some((true, "Buka 24 jam".to_owned()))
        );
        assert_eq!(HoursMode::Closed.text_in(Locale::Id), "Tutup");
        assert_eq!(HoursMode::AppointmentOnly.text_in(Locale::Id), "Hanya dengan janji temu");
        assert_eq!(Weekday::Monday.name_in(Locale::Id), "Senin");
        assert_eq!(Weekday::Monday.name_in(Locale::En), "Monday");
    }

    #[test]
    fn profile_draft_validation_and_website_cap() {
        let mut draft = ProfileDraft { name: "Shop".to_owned(), ..ProfileDraft::default() };
        assert_eq!(draft.validation_error(), None);
        assert!(draft.add_website_box());
        assert!(draft.add_website_box());
        assert!(!draft.add_website_box());
        draft.email = "shop@example.com?subject=hi".to_owned();
        assert!(draft.validation_error().is_some());
        // The editor rule refuses a domain the link opener
        // would still open: a doubled or edge dot.
        for bad in ["shop@.example.com", "shop@example..com", "shop@example.com."] {
            draft.email = bad.to_owned();
            assert_eq!(draft.validation_error(), Some("business.own_email_invalid"), "{bad}");
        }
        draft.email = "shop@example.com".to_owned();
        draft.websites[0] = "file:///etc/passwd".to_owned();
        assert!(draft.validation_error().is_some());
        // The editor rule refuses a site the link opener
        // would still open: no dotted host, an empty host
        // behind a stated scheme, a doubled host dot.
        for bad in ["localhost", "https://", "example..com"] {
            draft.websites[0] = bad.to_owned();
            assert_eq!(draft.validation_error(), Some("business.own_website_invalid"), "{bad}");
        }
        draft.websites[0] = "example.com".to_owned();
        assert_eq!(draft.validation_error(), None);
        draft.name = "  ".to_owned();
        assert_eq!(draft.validation_error(), Some("business.own_name_empty"));
    }

    #[test]
    fn profile_draft_seeds_only_the_native_caps() {
        // A profile carrying more than the native two
        // websites or three categories seeds only the shown
        // boxes and chips, the egui form's rule: the extras
        // stay server-side for the delta to re-append, and
        // no painted box or chip carries an edit the delta
        // would silently drop.
        let profile = BusinessProfile {
            name: "Shop".to_owned(),
            websites: vec![
                "https://one.example".to_owned(),
                "https://two.example".to_owned(),
                "https://three.example".to_owned(),
            ],
            categories: vec![
                "Cafe".to_owned(),
                "Bakery".to_owned(),
                "Books".to_owned(),
                "Flowers".to_owned(),
            ],
            ..BusinessProfile::default()
        };
        let draft = ProfileDraft::from_profile(&profile);
        assert_eq!(draft.websites, profile.websites[..MAX_WEBSITES]);
        assert_eq!(draft.categories, profile.categories[..MAX_CATEGORIES]);
        assert_eq!(draft.validation_error(), None);
    }

    #[test]
    fn profile_draft_adds_directory_categories_to_the_cap() {
        // The egui editor: kept chips leave the offered
        // row, a repeated directory name offers once, and
        // the fourth category refuses at the native cap.
        let directory = CategoryDirectory {
            names: vec![
                "Cafe".to_owned(),
                "Bakery".to_owned(),
                "Bakery".to_owned(),
                "Books".to_owned(),
                "Flowers".to_owned(),
            ],
            landed: true,
            ..CategoryDirectory::default()
        };
        let mut state = BusinessState::default();
        state.profile_draft.categories = vec!["Cafe".to_owned()];
        assert_eq!(
            state.profile_draft.offered_categories(&directory),
            ["Bakery", "Books", "Flowers"]
        );
        assert!(state.apply(BusinessAction::AddCategory("Bakery".to_owned())));
        assert!(!state.profile_draft.add_category("Bakery"), "already kept");
        assert!(state.apply(BusinessAction::AddCategory("Books".to_owned())));
        assert_eq!(state.profile_draft.categories, ["Cafe", "Bakery", "Books"]);
        assert!(state.profile_draft.offered_categories(&directory).is_empty(), "at the cap");
        assert!(!state.profile_draft.add_category("Flowers"), "fourth refuses");
        assert!(state.apply(BusinessAction::RemoveCategory("Books".to_owned())));
        assert_eq!(state.profile_draft.offered_categories(&directory), ["Books", "Flowers"]);
        assert!(
            !state.apply(BusinessAction::RetryCategories),
            "the directory retry runs in the caller"
        );
    }

    #[test]
    fn link_targets_refuse_smuggled_schemes() {
        assert_eq!(website_target("example.com").as_deref(), Some("https://example.com"));
        assert_eq!(website_target("https://example.com").as_deref(), Some("https://example.com"));
        assert_eq!(website_target("file:///etc/passwd"), None);
        assert_eq!(website_target("exa mple.com"), None);
        assert_eq!(email_target("a@b.co").as_deref(), Some("mailto:a@b.co"));
        assert_eq!(email_target("a@b.co,c@d.co"), None);
        assert_eq!(email_target("a@localhost"), None);
    }

    #[test]
    fn hours_draft_seeds_and_validates() {
        let profile = BusinessProfile {
            hours: vec![DayHours {
                day: Weekday::Wednesday,
                mode: HoursMode::Specific { open_minutes: Some(540), close_minutes: Some(1020) },
            }],
            ..BusinessProfile::default()
        };
        let mut draft = HoursDraft::from_profile(&profile);
        assert_eq!(draft.days.len(), 7);
        assert_eq!(draft.days[0].day, Weekday::Sunday);
        assert_eq!(draft.validation_error(), None);
        draft.days[3].open = "nine".to_owned();
        assert!(draft.validation_error().is_some());
        // The summary names the egui schedule templates
        // from the stated days alone.
        let stated = |modes: &[HoursMode]| {
            modes
                .iter()
                .map(|mode| DayHours { day: Weekday::Monday, mode: mode.clone() })
                .collect::<Vec<_>>()
        };
        assert_eq!(hours_summary(&[], Locale::En), "Add opening hours");
        assert_eq!(
            hours_summary(&stated(&[HoursMode::Open24h, HoursMode::Open24h]), Locale::En),
            "Always open"
        );
        assert_eq!(
            hours_summary(&stated(&[HoursMode::AppointmentOnly]), Locale::En),
            "Appointments only"
        );
        assert_eq!(
            hours_summary(
                &stated(&[
                    HoursMode::Specific { open_minutes: Some(540), close_minutes: Some(1020) },
                    HoursMode::Closed,
                ]),
                Locale::En,
            ),
            "Open for selected hours"
        );
        assert_eq!(
            hours_summary(&stated(&[HoursMode::Closed, HoursMode::Closed]), Locale::En),
            "Closed"
        );
        assert_eq!(
            hours_summary(&stated(&[HoursMode::AppointmentOnly]), Locale::Id),
            "Hanya dengan janji temu"
        );
    }

    #[test]
    fn auto_message_save_gate_and_recipient_lists() {
        let mut away = AutoMessage { enabled: true, ..AutoMessage::default() };
        assert!(!away.can_save());
        away.message = "We are away.".to_owned();
        assert!(away.can_save());
        away.enabled = false;
        away.message.clear();
        assert!(away.can_save());
        // Save answers only while a caller answers
        // available and no save stands in flight, so the
        // page never offers a save it would refuse.
        let unavailable = BusinessActionAvailability::Unavailable("no contract command".to_owned());
        assert!(!away.save_enabled(false, &unavailable));
        assert!(!away.save_enabled(true, &BusinessActionAvailability::Available));
        assert!(away.save_enabled(false, &BusinessActionAvailability::Available));
        assert!(Recipients::EveryoneExcept.needs_list());
        assert!(!Recipients::Everyone.needs_list());
    }

    #[test]
    fn quick_reply_and_label_draft_rules() {
        let mut reply = QuickReplyDraft::default();
        assert!(reply.validation_error().is_some());
        reply.message = "Thanks!".to_owned();
        reply.shortcut = "two words".to_owned();
        assert!(reply.validation_error().is_some());
        reply.shortcut = "thanks".to_owned();
        assert_eq!(reply.validation_error(), None);

        let standing =
            vec![Label { id: "1".to_owned(), name: "Orders".to_owned(), color: 0, chat_count: 2 }];
        let mut label = LabelDraft { name: "orders".to_owned(), ..LabelDraft::default() };
        assert_eq!(label.validation_error(&standing), Some("labels.name_in_use"));
        label.id = Some("1".to_owned());
        assert_eq!(label.validation_error(&standing), None);
        // The duplicate fold is Unicode, not ASCII only,
        // and the error is a key each locale resolves.
        let accented = vec![Label {
            id: "2".to_owned(),
            name: "\u{c9}cole".to_owned(),
            color: 0,
            chat_count: 0,
        }];
        let draft = LabelDraft { name: "\u{e9}cole".to_owned(), ..LabelDraft::default() };
        assert_eq!(draft.validation_error(&accented), Some("labels.name_in_use"));
        assert_eq!(LabelDraft::default().validation_error(&[]), Some("labels.name_required"));
        // A new label opens on the egui editor's color.
        assert_eq!(LabelDraft::default().color, 5);
        let mut long = "a".repeat(120);
        cap_label_name(&mut long);
        assert_eq!(long.chars().count(), LABEL_NAME_MAX);
        // A pale palette color steps toward the ink on
        // its tint; a legible one stands as itself.
        let panel = Color::opaque(0xff_ffff);
        let text = Color::opaque(0x11_1b21);
        assert_ne!(label_tag_ink(label_color(2), panel, text), label_color(2));
    }

    #[test]
    fn lists_create_draft_picks_and_business_locale_resolves() {
        let mut state = BusinessState { page: BusinessPage::ListsCreate, ..Default::default() };
        assert!(state.apply(BusinessAction::OpenListsPicker));
        assert!(state.lists_create.picker_open);
        assert!(state.apply(BusinessAction::ToggleListsPick(ChatId(3))));
        assert!(state.apply(BusinessAction::ToggleListsPick(ChatId(5))));
        assert!(state.apply(BusinessAction::ToggleListsPick(ChatId(3))));
        assert_eq!(state.lists_create.picked, vec![ChatId(5)]);
        // Back peels the picker before it leaves the page.
        assert!(state.apply(BusinessAction::Back));
        assert!(!state.lists_create.picker_open);
        assert_eq!(state.page, BusinessPage::ListsCreate);
        assert!(!state.apply(BusinessAction::Back), "the caller leaves for the chat list");
        assert!(state.apply(BusinessAction::RemoveListsPick(ChatId(5))));
        assert!(state.lists_create.picked.is_empty());
        assert!(state.apply(BusinessAction::ClearSearch(SearchTarget::ListsPicker)));
        // Business wording resolves in the shell locale
        // on every page, the GPUI-only keys included.
        assert_eq!(BusinessPage::Catalog.title_in(Locale::Id), "Katalog");
        assert_eq!(BusinessPage::ListsCreate.title_in(Locale::Id), "Buat daftar baru");
        assert_eq!(BusinessPage::QuickReplies.title_in(Locale::Id), "Balasan cepat");
        assert_eq!(BusinessPage::Cart.title_in(Locale::Id), "Keranjang");
        assert_eq!(BusinessPage::Payments.title_in(Locale::Id), "Pembayaran");
        assert_eq!(AwaySchedule::Always.label_in(Locale::Id), "Selalu kirim");
        assert_eq!(Recipients::Everyone.label_in(Locale::Id), "Semua orang");
        assert_eq!(
            validation_error_text("business.quick_reply_shortcut_invalid", Locale::Id),
            "Pintasan tidak boleh berisi spasi atau garis miring."
        );
        assert_eq!(
            validation_error_text("business.item_price_required", Locale::Id),
            "Masukkan harga."
        );
        assert_eq!(OrderStatus::Accepted.word_in(Locale::Id), Some("Diterima"));
        assert_eq!(order_items_text_in(2, Locale::Id), "2 item");
        assert_eq!(ProfileField::Hours.label_in(Locale::Id), "Jam buka");
        assert_eq!(
            validation_error_text("business.own_name_empty", Locale::Id),
            "Nama bisnis tidak boleh kosong."
        );
    }

    #[test]
    fn label_palette_wraps_and_sort_folds_case() {
        assert_eq!(label_color(0).hex, LABEL_PALETTE[0]);
        assert_eq!(label_color(20).hex, LABEL_PALETTE[0]);
        assert_eq!(label_color(-1).hex, LABEL_PALETTE[19]);
        let mut labels = vec![
            Label { id: "1".to_owned(), name: "Zebra".to_owned(), color: 0, chat_count: 0 },
            Label { id: "2".to_owned(), name: "apple".to_owned(), color: 1, chat_count: 0 },
        ];
        sort_labels_by_name(&mut labels);
        assert_eq!(labels[0].name, "apple");
    }

    #[test]
    fn apply_settles_local_taps_and_hands_back_the_rest() {
        let mut state = BusinessState::default();
        assert!(state.apply(BusinessAction::OpenPage(BusinessPage::Catalog)));
        assert!(state.apply(BusinessAction::OpenProduct("9".to_owned())));
        assert_eq!(state.page, BusinessPage::ProductDetail);
        assert!(state.apply(BusinessAction::Back));
        assert_eq!(state.page, BusinessPage::Catalog);
        assert!(state.apply(BusinessAction::ToggleAutoMessage(AutoKind::Away)));
        assert!(state.away.enabled);
        assert!(state.apply(BusinessAction::SetRecipients {
            kind: AutoKind::Greeting,
            recipients: Recipients::NotInAddressBook,
        }));
        assert_eq!(state.greeting.recipients, Recipients::NotInAddressBook);
        // A list choice hands back unsettled for the
        // caller's picker: the standing choice does not
        // move until the picker confirms it.
        assert!(!state.apply(BusinessAction::SetRecipients {
            kind: AutoKind::Greeting,
            recipients: Recipients::OnlySendTo,
        }));
        assert_eq!(state.greeting.recipients, Recipients::NotInAddressBook);
        assert!(!state.apply(BusinessAction::SetRecipients {
            kind: AutoKind::Away,
            recipients: Recipients::EveryoneExcept,
        }));
        assert_eq!(state.away.recipients, Recipients::Everyone);
        // Caller-run actions hand back untouched.
        assert!(!state.apply(BusinessAction::PlaceOrder));
        assert!(!state.apply(BusinessAction::SaveProfile));
        assert!(!state.apply(BusinessAction::AddToCart("9".to_owned())));
        assert!(!state.apply(BusinessAction::OpenLink("https://example.com".to_owned())));
        // Back at the root hands back too.
        state.page = BusinessPage::Tools;
        assert!(!state.apply(BusinessAction::Back));
    }

    #[test]
    fn both_schemes_paint_through_tokens() {
        // The notice card pair exists and differs per scheme;
        // surfaces read it instead of raw colors.
        let dark = Theme::for_scheme(Scheme::Dark);
        let light = Theme::for_scheme(Scheme::Light);
        assert_ne!(dark.colors.notice_business, light.colors.notice_business);
        assert_ne!(dark.colors.bg_panel, light.colors.bg_panel);
    }
}

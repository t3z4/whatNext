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
//! invented rows. Payments is a placeholder in the native
//! anatomy only: this client has no payments backend, so the
//! page paints the native sections over caller data and, while
//! unavailable, the business notice card saying so. It never
//! invents a balance, a method or a history entry.
//!
//! No fake final data anywhere: every list is caller-supplied
//! and an empty list renders its native empty state, a fetch
//! in flight renders loading rows and never the empty text,
//! and a failure says so with its retry (the catalog honesty
//! rule from the egui `CatalogState::view_kind`). Hidden
//! products are not customer-facing and never paint in the
//! browsing catalog. Glyphs stand in for the WDS SVG icons
//! until the asset pipeline lands, the same stand-in the
//! other surfaces use. Light and dark paint through the one
//! [`Theme`] token set; the only raw colors are the label
//! palette, ported from core's `LABEL_PALETTE` (WhatsApp's
//! Android label palette in native order).

use gpui::{
    div, img, prelude::*, px, AnyElement, Context, Div, FontWeight, ImageSource, ObjectFit, Role,
    Stateful, StyledImage,
};

use crate::theme::{Color, Theme};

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
            Self::Payments => "Payments",
        }
    }

    /// Where the header back arrow steps; `None` at the tools
    /// list, whose header carries no back control. Editors
    /// drill inside their lists and the hours page inside the
    /// profile, the native steps.
    #[must_use]
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Tools => None,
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
/// only the fields that stand.
#[derive(Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
}

// ----------------------------------------------------------------
// Cart
// ----------------------------------------------------------------

/// One cart line: the product as it stood when added (the
/// price snapshot an order quotes) and how many.
#[derive(Debug, Clone, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    /// every priced line agrees on one currency. Mixed
    /// currencies and a cart with no priced line state no
    /// subtotal rather than a wrong one; unpriced lines ride
    /// along without contributing.
    #[must_use]
    pub fn subtotal(&self) -> Option<(i64, String)> {
        let mut total: i64 = 0;
        let mut currency: Option<String> = None;
        for line in &self.items {
            let Some(line_total) = line.line_total_1000() else {
                continue;
            };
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
        match self {
            Self::Inquiry => Some("Inquiry"),
            Self::Accepted => Some("Accepted"),
            Self::Declined => Some("Declined"),
            Self::Unknown(_) => None,
        }
    }
}

/// The items line for an order summary: "1 item" or
/// "{count} items", the egui wording.
#[must_use]
pub fn order_items_text(item_count: u32) -> String {
    if item_count == 1 {
        "1 item".to_owned()
    } else {
        format!("{item_count} items")
    }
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
        match self {
            Self::Open24h => "Open 24 hours".to_owned(),
            Self::AppointmentOnly => "Appointment only".to_owned(),
            Self::Specific { .. } => match self.valid_interval() {
                Some((open, close)) => {
                    format!("{} - {}", format_minutes(open), format_minutes(close))
                }
                // Stated as specific hours but carrying no
                // usable interval: name the mode, never
                // invent a 24 hour day for it.
                None => "Specific hours".to_owned(),
            },
            Self::Closed => "Closed".to_owned(),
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
    (hours <= 24 && minutes < 60 && (hours < 24 || minutes == 0))
        .then_some(hours * 60 + minutes)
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
        if self.hours.is_empty() {
            return None;
        }
        // Open around the clock only when every day of the
        // week states it; seven copies of one day do not.
        if Weekday::WEEK
            .iter()
            .all(|day| self.hours.iter().any(|d| d.day == *day && d.mode == HoursMode::Open24h))
        {
            return Some((true, "Open 24 hours".to_owned()));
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
            return Some((true, entry.mode.text()));
        }
        if todays.is_empty() {
            return Some((false, "Closed".to_owned()));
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
        Some((false, summary.mode.text()))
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

    /// The row label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Always => "Always send",
            Self::Custom => "Custom schedule",
            Self::OutsideBusinessHours => "Outside business hours",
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
    pub const ALL: [Self; 4] = [
        Self::Everyone,
        Self::NotInAddressBook,
        Self::EveryoneExcept,
        Self::OnlySendTo,
    ];

    /// The row label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Everyone => "Everyone",
            Self::NotInAddressBook => "Everyone not in address book",
            Self::EveryoneExcept => "Everyone except\u{2026}",
            Self::OnlySendTo => "Only send to\u{2026}",
        }
    }

    /// Whether the choice needs the caller's contact picker
    /// after the tap; `apply` settles the choice, the caller
    /// still opens its picker.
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

    /// Why the draft cannot save yet, in user words; `None`
    /// when it can. The shortcut is typed after `/`, so a
    /// slash or a space inside it can never trigger.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.message.trim().is_empty() {
            return Some("Enter a message.");
        }
        let shortcut = self.shortcut.trim();
        if shortcut.is_empty() {
            return Some("Enter a shortcut.");
        }
        if shortcut.chars().any(|c| c == '/' || c.is_whitespace()) {
            return Some("Shortcuts can't contain spaces or slashes.");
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LabelDraft {
    /// Id being edited; `None` creates a new label.
    pub id: Option<String>,
    /// Name as typed.
    pub name: String,
    /// Color index into [`LABEL_PALETTE`].
    pub color: i32,
}

impl LabelDraft {
    /// Why the draft cannot save yet, against the standing
    /// labels; `None` when it can. A name another label
    /// already holds is refused, the native editor's rule;
    /// the label being edited never blocks itself.
    #[must_use]
    pub fn validation_error(&self, standing: &[Label]) -> Option<&'static str> {
        let name = self.name.trim();
        if name.is_empty() {
            return Some("Choose a name for your label.");
        }
        let taken = standing.iter().any(|label| {
            Some(&label.id) != self.id.as_ref()
                && label.name.trim().eq_ignore_ascii_case(name)
        });
        taken.then_some("This name is in use. Choose a different name.")
    }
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
        Self { days: Weekday::WEEK.iter().map(|day| DayForm::closed(*day)).collect(), note: String::new() }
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
        self.days
            .iter()
            .any(|day| !day.interval_valid())
            .then_some("Opening hours need times as HH:MM, for example 09:00 and 17:00.")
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
    /// Category names kept; new categories cannot be added
    /// (the protocol offers no directory to a linked device),
    /// so the form only carries the ones the profile has.
    pub categories: Vec<String>,
}

impl ProfileDraft {
    /// Seeded from the fetched own profile.
    #[must_use]
    pub fn from_profile(profile: &BusinessProfile) -> Self {
        Self {
            name: profile.name.clone(),
            description: profile.description.clone(),
            email: profile.email.clone().unwrap_or_default(),
            address: profile.address.clone().unwrap_or_default(),
            websites: profile.websites.clone(),
            categories: profile.categories.clone(),
        }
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
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("The business name cannot be empty.");
        }
        let email = self.email.trim();
        if !email.is_empty() && email_target(email).is_none() {
            return Some("Enter one email address, for example shop@example.com.");
        }
        if self
            .websites
            .iter()
            .map(|site| site.trim())
            .filter(|site| !site.is_empty())
            .any(|site| website_target(site).is_none())
        {
            return Some("Enter a website address, for example example.com.");
        }
        None
    }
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
    /// Why the draft cannot save yet; `None` when it can.
    /// The native form requires a name and a price.
    #[must_use]
    pub fn validation_error(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            return Some("Enter an item name.");
        }
        if self.price.trim().is_empty() {
            return Some("Enter a price.");
        }
        None
    }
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

/// Business state the caller entity owns: the open page, the
/// searches, the cart, the automatic messages and the editor
/// drafts. Loaded data (catalog, profile, orders, labels,
/// quick replies, payments) stays with the caller and is
/// passed per frame in [`BusinessProps`], so it can be
/// rebuilt without stale copies.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    /// * A recipients pick settles the choice but the caller
    ///   still opens its contact picker when
    ///   [`Recipients::needs_list`].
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
            BusinessAction::SetRecipients { kind, recipients } => {
                self.auto_message_mut(kind).recipients = recipients;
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
#[derive(Debug, Clone, Copy)]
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
    /// Where payments stand for this account.
    pub payments: &'a PaymentsAvailability,
    /// Payment methods, while payments are available.
    pub payment_methods: &'a [PaymentMethod],
    /// Payment history, newest first.
    pub payment_history: &'a [PaymentRecord],
    /// The caller's local weekday and minute, for the
    /// open/closed status row; `None` paints no status row
    /// rather than a guessed one.
    pub now: Option<(Weekday, u32)>,
    /// Content width the product image sizes off, padding
    /// excluded.
    pub width: f32,
}

impl<'a> BusinessProps<'a> {
    /// The open product, resolved from the catalog data
    /// (flat list first, then collections).
    #[must_use]
    pub fn open_product(&self) -> Option<&'a Product> {
        let id = self.state.open_product_id.as_deref()?;
        self.catalog
            .products
            .iter()
            .find(|p| p.id == id)
            .or_else(|| {
                self.catalog
                    .collections
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|c| c.products.iter())
                    .find(|p| p.id == id)
            })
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
    glyph: &'static str,
    label: &'static str,
    action: BusinessAction,
    cx: &mut Context<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .size(px(theme.layout.hit_target_min))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.colors.text_primary.gpui())
        .text_size(px(theme.type_scale.heading))
        .cursor_pointer()
        .hover(|style| style.bg(theme.colors.bg_search.gpui()))
        .child(glyph)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A pill action button; disabled rests in the search rung
/// and answers no click, so a blocked save looks blocked.
fn pill_button<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: String,
    enabled: bool,
    action: BusinessAction,
    cx: &mut Context<T>,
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
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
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
    cx: &mut Context<T>,
    on_action: BusinessHandler<T>,
) -> Stateful<Div> {
    let colors = theme.colors;
    div()
        .id(id)
        .px(px(theme.spacing.s3))
        .py(px(theme.spacing.s2))
        .rounded(px(theme.radius.button_medium))
        .text_color(if danger { colors.danger } else { colors.accent }.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A search pill: glyph, query or placeholder, clear control
/// while a query stands. Editing is the caller's text field.
fn search_field<T: 'static>(
    theme: Theme,
    id: &'static str,
    query: &str,
    placeholder: &'static str,
    field: FieldId,
    target: SearchTarget,
    cx: &mut Context<T>,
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
        .child(div().text_color(colors.text_secondary.gpui()).child("\u{2315}"))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .truncate()
                .text_size(px(theme.type_scale.body2))
                .text_color(if empty { colors.text_secondary } else { colors.text_primary }.gpui())
                .child(if empty { placeholder.to_string() } else { query.to_string() }),
        )
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, BusinessAction::FocusField(field), cx);
        }));
    if !empty {
        row = row.child(
            div()
                .id((id, 1usize))
                .size(px(24.0))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_secondary.gpui())
                .cursor_pointer()
                .child("\u{2715}")
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, BusinessAction::ClearSearch(target), cx);
                })),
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
    cx: &mut Context<T>,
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
                .border_color(if focused == Some(field) { colors.accent } else { colors.border }.gpui())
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
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, BusinessAction::FocusField(field), cx);
                })),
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
fn toggle_row<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &'static str,
    caption: Option<&'static str>,
    on: bool,
    action: BusinessAction,
    cx: &mut Context<T>,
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
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A radio row: label left, the standing choice checked at
/// the right, the native picker anatomy.
fn radio_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    label: String,
    caption: Option<String>,
    selected: bool,
    action: BusinessAction,
    cx: &mut Context<T>,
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
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action.clone(), cx);
        }))
}

/// A navigation row: glyph seat, title and subtitle, the
/// chevron at the right edge. A disabled row rests in the
/// faint voice and answers no click (payments while
/// unavailable), so a blocked door looks blocked.
#[allow(clippy::too_many_arguments)]
fn nav_row<T: 'static>(
    theme: Theme,
    id: impl Into<gpui::ElementId>,
    glyph: &'static str,
    title: String,
    subtitle: Option<String>,
    enabled: bool,
    action: BusinessAction,
    cx: &mut Context<T>,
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
                .text_size(px(theme.type_scale.body))
                .text_color(
                    if enabled { colors.text_secondary } else { colors.text_faint }.gpui(),
                )
                .child(glyph),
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
        .child(
            div()
                .text_color(colors.text_faint.gpui())
                .text_size(px(theme.type_scale.body))
                .child("\u{203a}"),
        );
    if enabled {
        row.cursor_pointer()
            .hover(|style| style.bg(colors.bg_search.gpui()))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                on_action(this, action.clone(), cx);
            }))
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

/// The native empty state: glyph disc, centred title over
/// its caption, nothing else, centred in the space given.
fn empty_state(theme: Theme, glyph: &'static str, title: &'static str, body: &'static str) -> Div {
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
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.headline1))
                .child(glyph),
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
                        .child(div().h(px(12.0)).w(px(160.0)).rounded(px(theme.radius.tiny)).bg(colors.bg_tile.gpui()))
                        .child(div().h(px(10.0)).w(px(96.0)).rounded(px(theme.radius.tiny)).bg(colors.bg_tile.gpui())),
                )
        })
        .collect();
    div().flex().flex_col().py(px(theme.spacing.s2)).children(rows)
}

/// A failed fetch in place: the honest line and its retry,
/// instead of stranding the view until a reopen.
fn failed_state<T: 'static>(
    theme: Theme,
    glyph: &'static str,
    title: &'static str,
    retry: BusinessAction,
    cx: &mut Context<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(empty_state(theme, glyph, title, "Check your connection and try again."))
        .child(
            div()
                .flex()
                .justify_center()
                .pb(px(theme.spacing.s6))
                .child(pill_button(theme, "business-retry", "Retry".to_owned(), true, retry, cx, on_action)),
        )
}

/// The business-platform notice card: the native tinted
/// surface with its own text token, for the payments
/// placeholder and profile notices.
fn notice_card(theme: Theme, text: String) -> Div {
    let colors = theme.colors;
    div()
        .mx(px(theme.spacing.s4))
        .my(px(theme.spacing.s3))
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
fn price_line(theme: Theme, product: &Product, own: bool) -> Div {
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
        notes.push("Out of stock");
    }
    if own && product.hidden {
        notes.push("Hidden");
    }
    for note in notes {
        line = line
            .child(div().text_size(px(theme.type_scale.caption)).text_color(colors.text_faint.gpui()).child("\u{00b7}"))
            .child(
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
                        .text_color(fallback.colors.text_faint.gpui())
                        .child("\u{25a3}")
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
            .text_color(colors.text_faint.gpui())
            .text_size(px(if size > PRODUCT_THUMB { theme.type_scale.title } else { theme.type_scale.body }))
            .child("\u{25a3}")
            .into_any_element(),
    }
}

/// Page header: back arrow left of the title on drilled
/// pages, bare title at the tools list, the native header.
fn header<T: 'static>(
    props: &BusinessProps<'_>,
    cx: &mut Context<T>,
    on_action: BusinessHandler<T>,
) -> Div {
    let theme = props.theme;
    let page = props.state.page;
    // Editors name the thing being edited once it stands:
    // "Edit label" over "New label", the native titles.
    let title = match page {
        BusinessPage::LabelEditor if props.state.label_draft.id.is_some() => "Edit label",
        BusinessPage::QuickReplyEditor if props.state.quick_reply_draft.id.is_some() => {
            "Edit quick reply"
        }
        BusinessPage::CatalogItemEditor if props.state.product_draft.id.is_some() => "Edit item",
        BusinessPage::Profile if props.own => "Business information",
        other => other.title(),
    };
    div()
        .h(px(theme.layout.header))
        .px(px(theme.spacing.s4))
        .flex()
        .items_center()
        .gap(px(theme.spacing.s3))
        .when(page.parent().is_some(), |bar| {
            bar.child(icon_button(
                theme,
                "business-back",
                "\u{2190}",
                "Back",
                BusinessAction::Back,
                cx,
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
                    .aria_label("Cart")
                    .size(px(theme.layout.hit_target_min))
                    .flex_none()
                    .relative()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme.colors.text_primary.gpui())
                    .text_size(px(theme.type_scale.heading))
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.colors.bg_search.gpui()))
                    .child("\u{25a6}")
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
                    .on_click(cx.listener(move |this, _event, _window, cx| {
                        on_action(this, BusinessAction::OpenPage(BusinessPage::Cart), cx);
                    })),
            )
        })
}

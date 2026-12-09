//! Updates screen: the status surface. Its structure follows
//! the reference layout in every mode: the title with its
//! kebab and outline plus circle, a My Status row (my avatar
//! with an add badge, the row title, and a subtitle that
//! reflects the real state), a "Recent updates" section, and
//! the feed of other people's statuses under it, split into
//! recent and viewed like the reference client, with muted
//! authors filed behind the one Hidden row and its Show
//! action. In two-pane mode the right side is the Status
//! destination's own share placeholder, not the generic
//! conversation placeholder.
//!
//! What is real here is dictated by how statuses move: the
//! pinned protocol library posts text, photo and video
//! statuses and revokes them (`BackendCommand::PostTextStatus`,
//! `PostMediaStatus`, `DeleteStatus`), and received statuses
//! arrive with the message flow (live, and redelivered by
//! history sync at link time) as `StatusReceived` events.
//! There is no fetch for a status in the library, so the feed
//! is exactly what arrived while linked
//! (plus what history sync still held), kept for this session
//! only, and a status expires out of it 24 hours after it was
//! posted. Nothing is fabricated: an account whose contacts
//! posted nothing sees the honest empty state.
//!
//! Layout: on desktop the screen is a left list panel in the
//! Starred / Calls family (see `App::list_panel`), with the
//! conversation placeholder in the right pane. In single-pane
//! modes (portrait included) this content is the top section
//! of the combined Updates surface (portrait.rs), over the
//! Channels section. The viewer is a full-screen overlay in
//! the media viewer's family, opened from a feed row or from
//! My Status.

use crate::empty_states::composed as empty;
use crate::icons::Icon;
use crate::state::upsert_status;
use crate::state::{App, Notice, PhotoFetchState, StagedStatusMedia, StatusEntry, StatusViewer};
use crate::theme::{rgb, SP_1, SP_2, SP_3};
use crate::tokens;
use eframe::egui::{self, Align2, CornerRadius, FontId, Margin, Pos2, RichText, Sense, Vec2};

/// The portrait status card's size: the phone client's
/// tall card, wide enough for three across a phone width
/// with the row's gaps.
const STATUS_CARD_W: f32 = 104.0;
const STATUS_CARD_H: f32 = 156.0;

/// The status card's corner radius.
const STATUS_CARD_RADIUS: f32 = 16.0;

/// The status card's avatar radius: the ringed disc near
/// the card's top, at the phone client's proportion.
const STATUS_CARD_AVATAR_R: f32 = 21.0;

/// A status's lifetime: it leaves the feed 24 hours after it
/// was posted.
const STATUS_LIFETIME_SECS: i64 = 24 * 3600;

/// One feed section label: the reference panel's small
/// uppercase section language ("RECENT UPDATES", "VIEWED
/// UPDATES", "HIDDEN"), not a sentence-case header.
fn section_label(ui: &mut egui::Ui, t: core::theme::Tokens, key: &str) {
    ui.label(
        RichText::new(crate::i18n::t(key).to_uppercase())
            .font(crate::theme::semibold(tokens::TEXT_LABEL))
            .color(rgb(t.text_secondary)),
    );
}

/// The background a text status post carries, as an ARGB
/// word: the house green. The backend stamps the same value
/// on the wire (its own copy lives with the post path); this
/// one colors the locally applied demo post's stage.
const TEXT_STATUS_BACKGROUND_ARGB: u32 = 0xFF00_A884;

/// One feed row's display data, gathered before painting so
/// the row pass holds no borrow of the app while it clicks.
/// What one status media pick attempt did, so a caller can
/// react: the header opens the composer for a staged file
/// and for a refusal (the composer is where the refusal
/// renders), while a cancelled dialog changes nothing and
/// stays silent.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusPickOutcome {
    Staged,
    Refused,
    Cancelled,
}

struct FeedRow {
    /// The author's JID.
    author_jid: String,
    /// The author's display name.
    name: String,
    /// The author's run in oldest-first order, one flag per
    /// status: true once that status has been viewed. The ring
    /// paints one arc per flag (accent while unviewed, faint
    /// once viewed), so the ring reads the run's shape instead
    /// of one circle for any count.
    segments: Vec<bool>,
    /// The author's newest status's timestamp.
    latest: i64,
    /// How many statuses the author has in the feed.
    count: usize,
    /// How many of them are still unviewed.
    unviewed: usize,
    /// Index into the author's run (oldest first) the viewer
    /// opens at: the first unviewed status, or the first.
    open_index: usize,
    /// The author is muted: their row files under the feed's
    /// Muted section instead of Recent or Viewed.
    muted: bool,
}

/// What one feed row interaction asked for.
enum FeedRowAction {
    /// Nothing.
    None,
    /// Open the author's run in the viewer.
    Open,
    /// Flip the author's status mute.
    ToggleMute,
}
/// The status create menu (Photos & videos, Text): the
/// panel header's outline plus, the portrait Add status
/// card and the portrait compose FAB all open this same
/// menu, same entries, same order. The picks land in the
/// flags and the caller applies them with
/// `App::open_status_create`.
pub(crate) fn status_create_menu(
    t: core::theme::Tokens,
    anchor: &egui::Response,
    media: &mut bool,
    composer: &mut bool,
) {
    crate::widgets::stock_menu_popup(
        anchor,
        t,
        Some(220.0),
        crate::widgets::StockMenuFrame::Menu,
        |ui| {
            if crate::widgets::menu_item_icon(
                ui,
                t,
                None,
                &crate::i18n::t("updates.menu_photos_videos"),
                None,
            )
            .clicked()
            {
                *media = true;
                ui.close();
            }
            if crate::widgets::menu_item_icon(
                ui,
                t,
                None,
                &crate::i18n::t("updates.menu_text"),
                None,
            )
            .clicked()
            {
                *composer = true;
                ui.close();
            }
        },
    );
}

/// What a tap on one status-audience row means: nothing, a
/// tap on the row body (select that audience), or a tap on
/// the row's Edit subline (open the picker for that row's
/// audience, selected or not).
pub(crate) enum AudienceRowAction {
    None,
    Select,
    OpenPicker,
}

/// One row of the Status privacy audience list, the native
/// anatomy (owner's native shot): a 64 pt row, a 40 pt disc
/// at left+24 with a 20 pt glyph, the 15 pt label at left+56,
/// and a radio at right-14. A subline under the label reads
/// the list's size (or the picker invitation) with an "Edit"
/// action and a chevron; the whole subline is its own hit
/// area and opens the picker for this row's audience. The
/// share-with disc composes the person glyph with a small
/// check badge, like the My Status add badge. The rows are
/// shared by the panel's Status privacy page and the
/// Settings status section, so both pages read identical.
#[allow(clippy::too_many_arguments)]
pub(crate) fn status_audience_row(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    icon: crate::icons::Icon,
    check_badge: bool,
    glyph_color: Option<egui::Color32>,
    label: &str,
    subline: Option<&str>,
    selected: bool,
) -> AudienceRowAction {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::click());
    // The shared row wash carries hover, press and the
    // keyboard focus ring; the row painted none of them,
    // so tabbing through the audience list was invisible.
    crate::widgets::paint_list_row_wash(ui, t, rect, &resp, ("status_audience_row", label), false);
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::RadioButton, true, label.to_owned());
        info.selected = Some(selected);
        info
    });
    let painter = ui.painter();
    let disc_center = Pos2::new(rect.left() + 24.0, rect.center().y);
    painter.circle_filled(disc_center, 20.0, rgb(t.bg_search));
    let glyph = glyph_color.unwrap_or(rgb(t.text_primary));
    crate::icons::draw(
        painter,
        icon,
        disc_center,
        crate::icons::SIZE_MENU,
        glyph,
        rgb(t.bg_search),
    );
    if check_badge {
        // The person-plus-check disc: the small check badge
        // rides at the disc's lower right, the My Status
        // add badge's composition in miniature.
        painter.circle_filled(disc_center + Vec2::new(11.0, 11.0), 6.0, rgb(t.text_primary));
        crate::icons::draw(
            painter,
            crate::icons::Icon::Check,
            disc_center + Vec2::new(11.0, 11.0),
            11.0,
            rgb(t.bg_search),
            rgb(t.text_primary),
        );
    }
    let cy = rect.center().y;
    let text_left = rect.left() + 56.0;
    let label_dy = if subline.is_some() { cy - 11.0 } else { cy };
    painter.text(
        Pos2::new(text_left, label_dy),
        Align2::LEFT_CENTER,
        crate::widgets::ellipsize(
            ui,
            label,
            FontId::proportional(tokens::TEXT_BODY),
            (rect.right() - 32.0 - text_left).max(0.0),
        ),
        FontId::proportional(tokens::TEXT_BODY),
        rgb(t.text_primary),
    );
    let mut action = AudienceRowAction::None;
    if let Some(subline) = subline {
        // The subline is its own hit area: "N included ·
        // Edit" with a chevron, the native row's Edit action.
        // It is painted as one galley so its width is exact,
        // then registered after the row's own interact so the
        // subline tap wins the click.
        let sub = format!("{subline} · {}", crate::i18n::t("common.edit"),);
        let galley = painter.layout_no_wrap(
            sub,
            FontId::proportional(tokens::status::META_SIZE),
            rgb(t.accent),
        );
        let sub_y = cy + 11.0;
        painter.galley(
            Pos2::new(text_left, sub_y - galley.size().y / 2.0),
            galley.clone(),
            rgb(t.accent),
        );
        let sub_rect = egui::Rect::from_min_size(
            Pos2::new(text_left, sub_y - galley.size().y / 2.0),
            Vec2::new(galley.size().x + 16.0, galley.size().y),
        );
        crate::icons::draw(
            painter,
            crate::icons::Icon::ChevronRight,
            Pos2::new(text_left + galley.size().x + 8.0, sub_y),
            12.0,
            rgb(t.accent),
            rgb(t.bg_panel),
        );
        let sub_resp = ui.interact(
            sub_rect,
            egui::Id::unique(("status_audience_edit", label)),
            Sense::click(),
        );
        sub_resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!("{}: {}", crate::i18n::t("common.edit"), label),
            )
        });
        if sub_resp.has_focus() {
            painter.rect_stroke(
                sub_rect.expand(2.0),
                egui::CornerRadius::same(t.radius.micro),
                egui::Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Outside,
            );
        }
        if sub_resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            action = AudienceRowAction::OpenPicker;
        }
    }
    // The radio at the row's right edge, the ui-kit radio
    // shape: an 8 pt ring, a 1.6 pt accent stroke, a 4.5 pt
    // filled centre when selected.
    let radio_center = Pos2::new(rect.right() - 14.0, cy);
    painter.circle_stroke(
        radio_center,
        8.0,
        egui::Stroke::new(1.6, rgb(if selected { t.accent } else { t.text_faint })),
    );
    if selected {
        painter.circle_filled(radio_center, 4.5, rgb(t.accent));
    }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
        && matches!(action, AudienceRowAction::None)
    {
        action = AudienceRowAction::Select;
    }
    action
}

/// The four status-audience rows both privacy surfaces paint
/// (the panel page and the Settings section): one tuple per
/// audience with its value, label key, glyph, check badge,
/// glyph tint and subline. The excluded count and the
/// share-with audience label come from the caller's live state.
pub(crate) type StatusAudienceRow =
    (&'static str, &'static str, crate::icons::Icon, bool, Option<egui::Color32>, Option<String>);

pub(crate) fn status_audience_rows(
    excluded: usize,
    audience_label: String,
) -> Vec<StatusAudienceRow> {
    vec![
        ("contacts", "privacy.status_contacts", crate::icons::Icon::Person, false, None, None),
        (
            "except",
            "privacy.status_except",
            crate::icons::Icon::PersonRemove,
            false,
            None,
            Some(crate::i18n::tf("privacy.status_excluded_short", "count", &excluded.to_string())),
        ),
        (
            "share_with",
            "privacy.status_share_with",
            crate::icons::Icon::Person,
            true,
            None,
            Some(audience_label),
        ),
        (
            "close_friends",
            "privacy.status_close_friends",
            crate::icons::Icon::Heart,
            false,
            Some(tokens::status::CLOSE_FRIENDS_PURPLE),
            Some(crate::i18n::t("privacy.status_close_friends_include")),
        ),
    ]
}

/// The cross-post section under the audience list, shared
/// by the panel's Status privacy page and the Settings
/// status section: a caption and the Facebook / Instagram
/// switch rows writing the record's share flags. Returns
/// the one flag a tap changed, as the command's pair.
pub(crate) fn status_cross_post_rows(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    share_fb: bool,
    share_ig: bool,
) -> Option<(Option<bool>, Option<bool>)> {
    ui.label(
        RichText::new(crate::i18n::t("privacy.status_cross_post_caption"))
            .size(tokens::TEXT_BODY2)
            .color(rgb(t.text_secondary)),
    );
    let mut changed = None;
    for (key, on, is_fb) in [
        ("privacy.status_share_facebook", share_fb, true),
        ("privacy.status_share_instagram", share_ig, false),
    ] {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
        crate::widgets::paint_list_row_wash(ui, t, rect, &resp, ("status_cross_post", key), false);
        resp.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::Switch, true, crate::i18n::t(key));
            info.selected = Some(on);
            info
        });
        ui.painter().text(
            Pos2::new(rect.left() + 56.0, rect.center().y),
            Align2::LEFT_CENTER,
            crate::widgets::ellipsize(
                ui,
                &crate::i18n::t(key),
                FontId::proportional(tokens::TEXT_BODY),
                (rect.right() - 72.0 - (rect.left() + 56.0)).max(0.0),
            ),
            FontId::proportional(tokens::TEXT_BODY),
            rgb(t.text_primary),
        );
        let switch_rect = egui::Rect::from_center_size(
            Pos2::new(rect.right() - 32.0, rect.center().y),
            Vec2::new(44.0, 26.0),
        );
        crate::widgets::switch_hosted(
            ui,
            switch_rect,
            t,
            on,
            resp.id,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            changed = Some(if is_fb { (Some(!on), None) } else { (None, Some(!on)) });
        }
    }
    changed
}

impl App {
    /// The Updates screen: a left list panel with the
    /// conversation placeholder beside it in two-pane mode,
    /// the same content full-screen in single-pane modes,
    /// and in portrait the phone client's combined surface
    /// takes over (see `draw_updates_portrait` in
    /// portrait.rs: the Status section over the Channels
    /// section, one scroll).
    pub(crate) fn draw_updates(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        if self.shell.portrait {
            self.draw_updates_portrait(root);
            return;
        }
        if self.shell.single_pane {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::new()
                        .fill(rgb(t.bg_panel))
                        .inner_margin(Margin::symmetric(16, 10)),
                )
                .show(root, |ui| {
                    // The content renders its rows directly
                    // with no scroll of its own, so the
                    // single-pane surface wraps it in the
                    // panel-edge vertical scroll the other
                    // list panels use: without it a feed
                    // taller than the window leaves its lower
                    // rows unreachable.
                    crate::widgets::show_scroll_area_at_panel_edge(
                        ui,
                        "updates_single_pane",
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        |ui| self.updates_content(ui, false),
                    );
                });
            return;
        }
        let panel = self.list_panel(root);
        let panel = panel
            .frame(
                egui::Frame::new()
                    .fill(rgb(t.bg_panel))
                    .inner_margin(Margin::symmetric(crate::theme::LIST_PANEL_INSET_X, 8)),
            )
            .show(root, |ui| self.updates_content(ui, true));
        crate::widgets::soft_right_edge(root, panel.response.rect, t);
        self.draw_status_placeholder(root);
    }

    /// The Status destination's own right side, per the native
    /// catalogue: the grey status glyph, the "Share status"
    /// title, one subtitle line, and the two creation ovals
    /// (Text status / Photo and video, S11, measured 60x47
    /// pt). The ovals open the same create paths as the panel
    /// header's plus menu. The surface is the right side's
    /// ladder rung (the rail token), not the chat ground.
    fn draw_status_placeholder(&mut self, root: &mut egui::Ui) {
        let t = self.tokens();
        let mut create_media = false;
        let mut create_text = false;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(rgb(t.bg_app))).show(
            root,
            |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.30).max(0.0));
                    // The native share mark alone: WhatsApp's
                    // filled status ring glyph in plain grey,
                    // centred in the same slot the title and
                    // creation circles were measured against.
                    // No segmented ring and no illustration
                    // inside it; native carries neither.
                    let (glyph_rect, _) =
                        ui.allocate_exact_size(Vec2::new(132.0, 132.0), Sense::hover());
                    let pictogram = crate::empty_states::Pictogram::Status;
                    let inner =
                        egui::Rect::from_center_size(glyph_rect.center(), pictogram.display_size());
                    crate::empty_states::paint_pictogram(ui, pictogram, inner);
                    ui.add_space(SP_3);
                    ui.label(
                        RichText::new(crate::i18n::t("updates.share_title"))
                            .size(tokens::TEXT_TITLE)
                            .color(rgb(t.text_primary)),
                    );
                    ui.add_space(SP_1);
                    ui.label(
                        RichText::new(crate::i18n::t("updates.share_subtitle"))
                            .size(tokens::TEXT_BODY2)
                            .color(rgb(t.text_secondary)),
                    );
                    // The two circular creation actions the
                    // WA Web share empty state carries: the
                    // pencil "Text status" circle and the
                    // camera "Photo and video" circle, 64 pt
                    // on a 104 pt pitch, labels beneath. The
                    // strip is one centred allocation; the
                    // circles sit on its left and right ends.
                    ui.add_space(28.0);
                    let (strip, _) = ui.allocate_exact_size(Vec2::new(168.0, 92.0), Sense::hover());
                    let oval = |i: usize| {
                        egui::Rect::from_min_size(
                            Pos2::new(strip.left() + i as f32 * 104.0, strip.top()),
                            Vec2::splat(64.0),
                        )
                    };
                    if share_oval(
                        ui,
                        t,
                        "text",
                        crate::icons::Icon::Edit,
                        &crate::i18n::t("updates.share_text"),
                        oval(0),
                    ) {
                        create_text = true;
                    }
                    if share_oval(
                        ui,
                        t,
                        "media",
                        crate::icons::Icon::PhotoCamera,
                        &crate::i18n::t("updates.share_media"),
                        oval(1),
                    ) {
                        create_media = true;
                    }
                });
            },
        );
        self.open_status_create(create_media, create_text);
    }

    /// The Updates content, shared by the panel and the
    /// portrait combined surface's Status section: title, My
    /// Status row, then the feed grouped by author under
    /// Recent updates / Viewed headers, or the feed's empty
    /// state. The title is the panel-header semibold 19 on
    /// both surfaces, the reference client's panel header
    /// treatment.
    pub(crate) fn updates_content(&mut self, ui: &mut egui::Ui, _panel: bool) {
        let t = self.tokens();
        let now = self.status_now();
        self.prune_statuses();
        // The Status privacy page and its contact picker
        // replace the feed while they are open, the panel's
        // drill-in shape.
        if let Some(mode) = self.panels.updates.privacy_picker.clone() {
            self.status_privacy_picker(ui, &mode);
            return;
        }
        if self.panels.updates.privacy_open {
            self.status_privacy_page(ui);
            return;
        }
        // Header: the shared panel treatment (destination
        // title at semibold 22), the kebab, and the outline
        // plus circle, the reference panel's construction. The
        // plus opens the native create menu (Photos & videos,
        // Text); the kebab carries Status privacy alone, which
        // opens the panel's own Status privacy page.
        let mut header_composer = false;
        let mut header_media = false;
        let mut header_privacy = false;
        ui.horizontal(|ui| {
            crate::widgets::panel_title(ui, t, &crate::i18n::t("updates.title"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let plus = crate::widgets::outline_plus_circle_response(
                    ui,
                    t,
                    "status_header_plus",
                    &crate::i18n::t("updates.composer_title"),
                );
                status_create_menu(t, &plus, &mut header_media, &mut header_composer);
                ui.add_space(SP_1);
                let kebab = crate::widgets::panel_kebab(
                    ui,
                    t,
                    &crate::i18n::t("conversation.more_options"),
                );
                crate::widgets::stock_menu_popup(
                    &kebab,
                    t,
                    Some(220.0),
                    crate::widgets::StockMenuFrame::Menu,
                    |ui| {
                        if crate::widgets::menu_item_icon(
                            ui,
                            t,
                            Some(crate::icons::Icon::Lock),
                            &crate::i18n::t("updates.status_privacy"),
                            None,
                        )
                        .clicked()
                        {
                            header_privacy = true;
                            ui.close();
                        }
                    },
                );
            });
        });
        self.open_status_create(header_media, header_composer);
        if header_privacy {
            // Status privacy opens as the panel's own page,
            // over the feed, like the native client's drill
            // from the Status screen.
            self.panels.updates.privacy_open = true;
        }
        ui.add_space(SP_2);
        // The My Status row: my avatar with the add badge, the
        // title, and the state subtitle. The badge zone opens
        // the composer; the rest of the row opens my statuses
        // in the viewer when I have any, and the composer when
        // I have none (the reference client's split).
        let (open_composer, open_mine) = crate::status_row::my_status_row(self, ui, t, now);
        if open_composer {
            self.panels.updates.composer_open = true;
            self.panels.updates.error = None;
        }
        if open_mine {
            self.open_status_viewer(None, true, 0);
        }
        ui.add_space(SP_3);
        // The feed, grouped by author. Recent holds the
        // authors with anything unviewed; Viewed the rest.
        let rows = self.feed_rows();
        if rows.is_empty() {
            empty(ui, t, Icon::Status, "updates.empty", "updates.empty_caption");
            return;
        }
        let mut header_shown = false;
        let mut open: Option<(String, usize)> = None;
        let mut mute_toggle: Option<String> = None;
        for row in rows.iter().filter(|r| !r.muted && r.unviewed > 0) {
            if !header_shown {
                section_label(ui, t, "updates.recent");
                header_shown = true;
            }
            match self.feed_row(ui, row, now) {
                FeedRowAction::Open => open = Some((row.author_jid.clone(), row.open_index)),
                FeedRowAction::ToggleMute => mute_toggle = Some(row.author_jid.clone()),
                FeedRowAction::None => {}
            }
        }
        let mut viewed_header_shown = false;
        for row in rows.iter().filter(|r| !r.muted && r.unviewed == 0) {
            if !viewed_header_shown {
                ui.add_space(SP_3);
                section_label(ui, t, "updates.viewed");
                viewed_header_shown = true;
            }
            match self.feed_row(ui, row, now) {
                FeedRowAction::Open => open = Some((row.author_jid.clone(), row.open_index)),
                FeedRowAction::ToggleMute => mute_toggle = Some(row.author_jid.clone()),
                FeedRowAction::None => {}
            }
        }
        // Muted authors file behind the one Hidden row, like
        // the reference client: the row carries the green Show
        // action, and the muted rows themselves appear only
        // once it is used (Show becomes Hide while expanded).
        // Muted updates never surface as recent or carry the
        // unviewed ring there.
        let muted_rows: Vec<&FeedRow> = rows.iter().filter(|r| r.muted).collect();
        if !muted_rows.is_empty() {
            ui.add_space(SP_3);
            let mut toggle_muted = false;
            ui.horizontal(|ui| {
                // The Hidden row's own label stays sentence
                // case at row size: in the reference only the
                // Recent and Viewed section labels are
                // uppercase; Hidden reads as a plain row label
                // beside its green Show action (critique pass
                // 3, measured on the native zoom crop).
                ui.label(
                    RichText::new(crate::i18n::t("updates.hidden"))
                        .size(tokens::TEXT_BODY2)
                        .color(rgb(t.text_secondary)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let action = crate::i18n::t(if self.panels.updates.muted_expanded {
                        "updates.hide"
                    } else {
                        "updates.show"
                    });
                    if ui
                        .add(
                            egui::Label::new(
                                RichText::new(action.to_uppercase())
                                    .font(crate::theme::medium(tokens::status::META_SIZE))
                                    .color(rgb(t.accent)),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        toggle_muted = true;
                    }
                });
            });
            if toggle_muted {
                self.panels.updates.muted_expanded = !self.panels.updates.muted_expanded;
            }
            if self.panels.updates.muted_expanded {
                for row in muted_rows {
                    match self.feed_row(ui, row, now) {
                        FeedRowAction::Open => {
                            open = Some((row.author_jid.clone(), row.open_index));
                        }
                        FeedRowAction::ToggleMute => {
                            mute_toggle = Some(row.author_jid.clone());
                        }
                        FeedRowAction::None => {}
                    }
                }
            }
        }
        if let Some(author) = mute_toggle {
            let muted = !self.panels.updates.status_muted.contains(&author);
            self.set_status_muted(&author, muted);
        }
        if let Some((author, index)) = open {
            self.open_status_viewer(Some(author), false, index);
        }
    }

    /// Applies a status create-menu pick: Text opens the
    /// composer; Photos & videos runs the media picker and
    /// opens the composer once a photo or video is staged,
    /// or when the pick is refused, so the refusal renders.
    pub(crate) fn open_status_create(&mut self, media: bool, composer: bool) {
        if composer {
            self.panels.updates.composer_open = true;
            self.panels.updates.error = None;
        }
        if media {
            // While a post is in flight the composer sits in
            // its posting state; staging another file here
            // would swap the media under that post, so the
            // header pick waits for the post to settle (the
            // composer's own pick is guarded the same way).
            if !self.panels.updates.posting {
                match self.pick_status_media() {
                    StatusPickOutcome::Staged => {
                        self.panels.updates.composer_open = true;
                    }
                    StatusPickOutcome::Refused => {
                        // The refusal renders inside the
                        // composer; open it with the error
                        // intact instead of leaving the error
                        // set where nothing paints it.
                        self.panels.updates.composer_open = true;
                    }
                    StatusPickOutcome::Cancelled => {}
                }
            }
        }
    }

    /// The portrait Updates surface's Status section: the
    /// phone client's anatomy, a horizontal row of tall
    /// cards under the section title. My own newest status
    /// leads when I have one, then the Add status card,
    /// then one card per author (unviewed first, then
    /// viewed, then muted, newest first inside each class:
    /// the feed's own grouping, laid out as cards).
    /// `query` is the surface's one search text; authors
    /// filter by name. With no feed the Add card stands
    /// over the section's honest empty note.
    pub(crate) fn updates_status_section_portrait(&mut self, ui: &mut egui::Ui, query: &str) {
        let t = self.tokens();
        self.prune_statuses();
        ui.label(
            RichText::new(crate::i18n::t("updates.title"))
                .font(crate::theme::semibold(tokens::status::HEADING_SIZE))
                .color(rgb(t.text_primary)),
        );
        ui.add_space(SP_2);
        let rows = self.feed_rows();
        let query = query.trim().to_lowercase();
        let mut open: Option<(String, usize)> = None;
        let mut mute_toggle: Option<String> = None;
        let mut create_media = false;
        let mut create_text = false;
        egui::ScrollArea::horizontal()
            .id_salt("updates_status_cards")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SP_2;
                    if !self.panels.updates.mine.is_empty() && self.my_status_card(ui) {
                        self.open_status_viewer(None, true, 0);
                    }
                    self.add_status_card(ui, &mut create_media, &mut create_text);
                    let ordered = rows
                        .iter()
                        .filter(|r| !r.muted && r.unviewed > 0)
                        .chain(rows.iter().filter(|r| !r.muted && r.unviewed == 0))
                        .chain(rows.iter().filter(|r| r.muted));
                    for row in ordered {
                        if !query.is_empty() && !row.name.to_lowercase().contains(&query) {
                            continue;
                        }
                        match self.status_card(ui, row) {
                            FeedRowAction::Open => {
                                open = Some((row.author_jid.clone(), row.open_index));
                            }
                            FeedRowAction::ToggleMute => {
                                mute_toggle = Some(row.author_jid.clone());
                            }
                            FeedRowAction::None => {}
                        }
                    }
                });
            });
        if !rows.is_empty()
            && !query.is_empty()
            && rows.iter().all(|r| !r.name.to_lowercase().contains(&query))
        {
            // The section search matched no author: say
            // so under the cards instead of leaving the
            // Add card standing over silence.
            crate::empty_states::inline(
                ui,
                t,
                crate::empty_states::Pictogram::Search,
                &crate::i18n::t("search.no_results"),
            );
        } else if rows.is_empty() && self.session.live.as_ref().is_some_and(|s| s.syncing) {
            crate::widgets::loading_rows(ui, t, 4, 64.0, 24.0);
        } else if rows.is_empty() {
            crate::empty_states::inline(
                ui,
                t,
                crate::empty_states::Pictogram::Status,
                &crate::i18n::t("updates.empty"),
            );
        }
        self.open_status_create(create_media, create_text);
        if let Some(author) = mute_toggle {
            let muted = !self.panels.updates.status_muted.contains(&author);
            self.set_status_muted(&author, muted);
        }
        if let Some((author, index)) = open {
            self.open_status_viewer(Some(author), false, index);
        }
    }

    /// One author card in the portrait Status row: the
    /// author's newest status as the cover, the ringed
    /// avatar near the top (the accent ring while anything
    /// is unviewed, the faint ring once viewed, the feed
    /// rows' split), and the author's name at the bottom.
    /// Clicking opens the viewer at the row's open index;
    /// the context menu carries the feed row's mute toggle.
    fn status_card(&mut self, ui: &mut egui::Ui, row: &FeedRow) -> FeedRowAction {
        let t = self.tokens();
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(STATUS_CARD_W, STATUS_CARD_H), Sense::click());
        let entry = self
            .panels
            .updates
            .feed
            .iter()
            .filter(|e| e.status.author_jid == row.author_jid)
            .max_by_key(|e| e.status.timestamp)
            .cloned();
        let dark_cover = match &entry {
            Some(entry) => self.status_card_cover(ui, entry, rect),
            None => {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(STATUS_CARD_RADIUS as u8),
                    rgb(t.bg_panel_alt),
                );
                false
            }
        };
        let author_photo =
            self.member_avatar_state(ui.ctx(), &row.author_jid.clone(), &row.name.clone());
        let painter = ui.painter().with_clip_rect(rect);
        let center = Pos2::new(rect.center().x, rect.top() + 44.0);
        paint_status_ring(
            &painter,
            t,
            center,
            STATUS_CARD_AVATAR_R + 3.0,
            2.5,
            &row.segments,
            row.muted,
        );
        crate::widgets::paint_avatar_state(
            &painter,
            center,
            STATUS_CARD_AVATAR_R,
            &row.name,
            false,
            (crate::live::jid_id(&row.author_jid) & 0xff) as u8,
            author_photo,
        );
        let name_color = if dark_cover { egui::Color32::WHITE } else { rgb(t.text_primary) };
        let galley = painter.layout(
            row.name.clone(),
            crate::theme::semibold(tokens::status::META_SIZE),
            name_color,
            rect.width() - 16.0,
        );
        painter.galley(
            Pos2::new(rect.left() + 8.0, rect.bottom() - 8.0 - galley.size().y),
            galley,
            name_color,
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row.name.clone()));
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(0.75),
                CornerRadius::same(STATUS_CARD_RADIUS as u8),
                egui::Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        let mut action = FeedRowAction::None;
        resp.context_menu(|ui| {
            let label = crate::i18n::t(if row.muted { "updates.unmute" } else { "updates.mute" });
            let icon =
                if row.muted { crate::icons::Icon::Bell } else { crate::icons::Icon::BellOff };
            if crate::widgets::menu_item_icon(ui, t, Some(icon), &label, None).clicked() {
                action = FeedRowAction::ToggleMute;
                ui.close();
            }
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            action = FeedRowAction::Open;
        }
        action
    }

    /// The cached poster texture for my newest status,
    /// when one is already decoded: the card paints from
    /// it without touching the entry's media bytes at all,
    /// so a video post's whole file is never copied to
    /// paint a poster that already exists.
    fn my_status_cover_cached(&self) -> Option<egui::TextureHandle> {
        let entry = self.panels.updates.mine.last()?;
        let vid = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &entry.status.id);
        self.media.textures.get(&vid).cloned()
    }

    /// My own card in the portrait Status row: my newest
    /// status as the cover, my avatar near the top, and the
    /// My status label at the bottom. Returns whether the
    /// card was clicked (the caller opens the viewer).
    fn my_status_card(&mut self, ui: &mut egui::Ui) -> bool {
        let t = self.tokens();
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(STATUS_CARD_W, STATUS_CARD_H), Sense::click());
        // The cached poster first: my newest status may
        // carry a whole video file in `local_bytes`, and
        // cloning the entry to paint the card copied that
        // file on every frame even when the poster texture
        // was already cached. On a hit the card paints from
        // the texture alone; only a miss takes the cloned
        // path, and the miss decodes (and caches) the
        // thumbnail on the first frame, so the steady state
        // copies nothing.
        let dark_cover = match self.my_status_cover_cached() {
            Some(tex) => {
                paint_cover_image(ui, &tex, rect);
                paint_card_scrim(ui.painter(), rect);
                true
            }
            None => {
                let entry = self.panels.updates.mine.last().cloned();
                match &entry {
                    Some(entry) => self.status_card_cover(ui, entry, rect),
                    None => {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(STATUS_CARD_RADIUS as u8),
                            rgb(t.bg_panel_alt),
                        );
                        false
                    }
                }
            }
        };
        let painter = ui.painter().with_clip_rect(rect);
        let center = Pos2::new(rect.center().x, rect.top() + 44.0);
        // The ring: one accent arc per own status, the card's
        // version of the My Status row's ring.
        let segments = vec![false; self.panels.updates.mine.len()];
        paint_status_ring(&painter, t, center, STATUS_CARD_AVATAR_R + 3.0, 2.5, &segments, false);
        crate::profile::paint_my_avatar_disc(
            &painter,
            center,
            STATUS_CARD_AVATAR_R,
            &self.panels.my_profile,
            t,
        );
        let label_color = if dark_cover { egui::Color32::WHITE } else { rgb(t.text_primary) };
        let galley = painter.layout(
            crate::i18n::t("updates.my_status"),
            crate::theme::semibold(tokens::status::META_SIZE),
            label_color,
            rect.width() - 16.0,
        );
        painter.galley(
            Pos2::new(rect.left() + 8.0, rect.bottom() - 8.0 - galley.size().y),
            galley,
            label_color,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("updates.my_status"))
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(0.75),
                CornerRadius::same(STATUS_CARD_RADIUS as u8),
                egui::Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// The Add status card that leads the portrait Status
    /// row: my avatar with the add badge (the My Status
    /// row's badge construction) on the panel step, and the
    /// Add status label at the bottom. The card opens the
    /// shared create menu; the picks land in the flags.
    fn add_status_card(&mut self, ui: &mut egui::Ui, media: &mut bool, composer: &mut bool) {
        let t = self.tokens();
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(STATUS_CARD_W, STATUS_CARD_H), Sense::click());
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            CornerRadius::same(STATUS_CARD_RADIUS as u8),
            rgb(t.bg_panel_alt),
        );
        let center = Pos2::new(rect.center().x, rect.top() + 44.0);
        crate::profile::paint_my_avatar_disc(
            painter,
            center,
            STATUS_CARD_AVATAR_R,
            &self.panels.my_profile,
            t,
        );
        let badge_center = center + Vec2::new(15.0, 15.0);
        painter.circle_filled(badge_center, 10.5, rgb(t.bg_panel));
        painter.circle_filled(badge_center, 8.5, tokens::status::ADD_BADGE_DISC);
        crate::icons::draw(
            painter,
            crate::icons::Icon::Plus,
            badge_center,
            11.0,
            tokens::status::ADD_BADGE_GLYPH,
            tokens::status::ADD_BADGE_DISC,
        );
        let galley = painter.layout(
            crate::i18n::t("updates.add_status"),
            crate::theme::semibold(tokens::status::META_SIZE),
            rgb(t.text_primary),
            rect.width() - 16.0,
        );
        painter.galley(
            Pos2::new(rect.left() + 8.0, rect.bottom() - 8.0 - galley.size().y),
            galley,
            rgb(t.text_primary),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                crate::i18n::t("updates.add_status"),
            )
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(0.75),
                CornerRadius::same(STATUS_CARD_RADIUS as u8),
                egui::Stroke::new(1.5, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        status_create_menu(t, &resp, media, composer);
    }

    /// Paints one status card's cover into `rect` and
    /// reports whether the cover is dark (a photo, a video
    /// frame, or a coloured text background), which decides
    /// the label colour over it. A media status whose bytes
    /// have not landed gets the plain panel step: there is
    /// no stock imagery to invent a cover from.
    fn status_card_cover(
        &mut self,
        ui: &mut egui::Ui,
        entry: &StatusEntry,
        rect: egui::Rect,
    ) -> bool {
        let t = self.tokens();
        let status = &entry.status;
        if let Some(tex) = self.status_cover_texture(ui, entry) {
            let painter = ui.painter();
            paint_cover_image(ui, &tex, rect);
            paint_card_scrim(painter, rect);
            return true;
        }
        if status.kind == backend::LiveMessageKind::Text {
            let argb = status.background_argb.unwrap_or(TEXT_STATUS_BACKGROUND_ARGB);
            let painter = ui.painter().with_clip_rect(rect);
            painter.rect_filled(
                rect,
                CornerRadius::same(STATUS_CARD_RADIUS as u8),
                argb_color(argb),
            );
            if !status.body.is_empty() {
                let galley = painter.layout(
                    status.body.clone(),
                    crate::theme::medium(tokens::status::META_SIZE),
                    egui::Color32::WHITE,
                    rect.width() - 20.0,
                );
                let pos = Pos2::new(
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y - galley.size().y / 2.0 + 18.0,
                );
                painter.galley(pos, galley, egui::Color32::WHITE);
            }
            paint_card_scrim(&painter, rect);
            return true;
        }
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(STATUS_CARD_RADIUS as u8),
            rgb(t.bg_panel_alt),
        );
        false
    }

    /// The cover texture for one status: the decoded photo
    /// or video frame the status itself carries (its full
    /// media bytes when they are already local, else the
    /// embedded thumbnail), decoded into the shared texture
    /// map under the viewer's own id so either surface
    /// reuses it. A photo status with no bytes yet kicks
    /// the same fetch opening the viewer would, so the
    /// cover lands when the download does.
    fn status_cover_texture(
        &mut self,
        ui: &egui::Ui,
        entry: &StatusEntry,
    ) -> Option<egui::TextureHandle> {
        let status = &entry.status;
        let vid = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &status.id);
        if let Some(tex) = self.media.textures.get(&vid) {
            return Some(tex.clone());
        }
        // Each candidate is tried in turn, stopping at the
        // first that decodes: a video posted from this
        // device carries its video bytes in `local_bytes`,
        // which never decodes as a photo, so stopping at
        // the first candidate left the card posterless
        // even though the video thumbnail decodes fine.
        // An empty candidate decodes nothing and is
        // skipped without a wasted attempt.
        let candidates = [
            entry.local_bytes.as_deref(),
            status.photo_thumbnail.as_deref(),
            status.video_thumbnail.as_deref(),
        ];
        for bytes in candidates.into_iter().flatten().filter(|b| !b.is_empty()) {
            if let Some(tex) = crate::media::decode_photo(ui.ctx(), bytes) {
                self.media.textures.insert(vid, tex.clone());
                return Some(tex);
            }
        }
        if matches!(
            status.kind,
            backend::LiveMessageKind::Media { media: backend::MediaKind::Photo, .. }
        ) {
            self.ensure_status_photo_fetch(status);
        }
        None
    }

    /// Mutes or unmutes one status author. In a live session
    /// the account-level app-state action goes through the
    /// backend first, so the mute syncs to the user's other
    /// devices, and the local mirror (which re-files the
    /// author's row under Muted, or back) flips only once the
    /// command has left.
    pub(crate) fn set_status_muted(&mut self, author_jid: &str, muted: bool) {
        // Dispatch first: a dead channel leaves
        // the mirror alone.
        if self.session.live.is_some()
            && !self.send_backend_outcome(backend::BackendCommand::SetStatusMute {
                author_jid: author_jid.to_owned(),
                muted,
            })
        {
            return;
        }
        if muted {
            self.panels.updates.status_muted.insert(author_jid.to_owned());
        } else {
            self.panels.updates.status_muted.remove(author_jid);
        }
    }

    /// A status mute state landed from the account (the
    /// backend's `StatusMuteChanged`): the author was muted
    /// or unmuted on another device, or a full sync reported
    /// the standing state. The session mirror adopts it and
    /// nothing is sent back: the device that made the change
    /// already wrote the app-state action this report came
    /// from.
    pub(crate) fn apply_status_mute_changed(&mut self, author_jid: &str, muted: bool) {
        if muted {
            self.panels.updates.status_muted.insert(author_jid.to_owned());
        } else {
            self.panels.updates.status_muted.remove(author_jid);
        }
    }

    /// One feed row: the author's avatar (ringed while
    /// anything of theirs is unviewed, unless the author is
    /// muted), name, and the newest status's preview with its
    /// age. A click opens the viewer; the row's context menu
    /// carries the author's status mute toggle.
    fn feed_row(&mut self, ui: &mut egui::Ui, row: &FeedRow, now: i64) -> FeedRowAction {
        let t = self.tokens();
        // A feed row is a shared list row, on the shared grid.
        let lrow = crate::widgets::list_row_std(
            ui,
            t,
            ("status_row", row.author_jid.as_str()),
            false,
            Sense::click(),
        );
        let rect = lrow.rect;
        let author_photo =
            self.member_avatar_state(ui.ctx(), &row.author_jid.clone(), &row.name.clone());
        let painter = ui.painter();
        let avatar_center = lrow.avatar_center();
        // The ring: one arc per status in the author's run,
        // accent while unviewed, faint once viewed; a muted
        // author reads all faint. A viewed run still wears its
        // grey ring, like the reference client's rows (S11).
        paint_status_ring(
            painter,
            t,
            avatar_center,
            crate::widgets::AVATAR_R + 2.5,
            2.0,
            &row.segments,
            row.muted,
        );
        crate::widgets::paint_person_avatar_state(
            painter,
            avatar_center,
            crate::widgets::AVATAR_R,
            &row.name,
            (crate::live::jid_id(&row.author_jid) & 0xff) as u8,
            author_photo,
        );
        let text_left = lrow.text_left();
        painter.text(
            Pos2::new(text_left, rect.top() + crate::widgets::TITLE_DY),
            Align2::LEFT_CENTER,
            crate::widgets::ellipsize(
                ui,
                &row.name,
                crate::theme::medium(tokens::status::TITLE_SIZE),
                (rect.right() - 8.0 - text_left).max(0.0),
            ),
            crate::theme::medium(tokens::status::TITLE_SIZE),
            rgb(t.text_primary),
        );
        // The subtitle is the newest status's time alone: the
        // reference client's rows carry no content preview and
        // no "N updates" count (S11).
        let subtitle = status_age_label(now, row.latest);
        painter.text(
            Pos2::new(text_left, rect.top() + crate::widgets::SNIPPET_DY),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(tokens::TEXT_BODY2),
            rgb(t.text_secondary),
        );
        lrow.response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, row.name.clone()));
        let mut action = FeedRowAction::None;
        lrow.response.context_menu(|ui| {
            let label = crate::i18n::t(if row.muted { "updates.unmute" } else { "updates.mute" });
            let icon =
                if row.muted { crate::icons::Icon::Bell } else { crate::icons::Icon::BellOff };
            if crate::widgets::menu_item_icon(ui, t, Some(icon), &label, None).clicked() {
                action = FeedRowAction::ToggleMute;
                ui.close();
            }
        });
        if lrow.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            action = FeedRowAction::Open;
        }
        action
    }

    /// Whether the Updates tab carries its unviewed dot: any
    /// feed status not yet viewed whose author is not muted,
    /// the same split the feed rows draw (recent versus
    /// viewed, muted apart).
    pub(crate) fn updates_has_unviewed(&mut self) -> bool {
        // Only statuses inside their 24-hour lifetime count:
        // an expired entry can still sit in the feed until the
        // next prune, and it must not hold the dot lit for a
        // status the panel itself would no longer show.
        let horizon = self.status_now() - STATUS_LIFETIME_SECS;
        self.panels.updates.feed.iter().any(|entry| {
            entry.status.timestamp > horizon
                && !self.panels.updates.viewed.contains(&entry.status.id)
                && !self.panels.updates.status_muted.contains(&entry.status.author_jid)
        })
    }

    /// The feed grouped for display: one row per author,
    /// authors ordered by their newest status, newest first.
    /// One pass over the feed: an author index map replaces the
    /// per-entry scan of the rows built so far, and each
    /// author's run is collected during that same pass instead
    /// of rescanning the whole feed once per author. The panel
    /// rebuilds these rows every frame it paints, so the old
    /// shape cost authors times feed string comparisons plus a
    /// fresh run allocation per author per frame.
    fn feed_rows(&self) -> Vec<FeedRow> {
        let mut authors: Vec<FeedRow> = Vec::new();
        let mut runs: Vec<Vec<(i64, bool)>> = Vec::new();
        let mut index: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for entry in &self.panels.updates.feed {
            let status = &entry.status;
            let idx = match index.get(status.author_jid.as_str()) {
                Some(&i) => i,
                None => {
                    let i = authors.len();
                    index.insert(status.author_jid.as_str(), i);
                    authors.push(FeedRow {
                        author_jid: status.author_jid.clone(),
                        // An unnamed author shows the fallback
                        // person label: the full number for a
                        // number-addressed author, the masked
                        // identifier for a LID.
                        name: status.author_name.clone().unwrap_or_else(|| {
                            crate::live::fallback_person_label(&status.author_jid)
                        }),
                        segments: Vec::new(),
                        latest: 0,
                        count: 0,
                        unviewed: 0,
                        open_index: 0,
                        muted: self.panels.updates.status_muted.contains(&status.author_jid),
                    });
                    runs.push(Vec::new());
                    i
                }
            };
            let viewed = self.panels.updates.viewed.contains(&status.id);
            runs[idx].push((status.timestamp, viewed));
            let row = &mut authors[idx];
            row.count += 1;
            if !viewed {
                row.unviewed += 1;
            }
            if status.timestamp >= row.latest {
                row.latest = status.timestamp;
            }
        }
        // The viewer's open index is into the author's run
        // oldest first: the first unviewed position. The ring
        // segments come from the same ordered run: one viewed
        // flag per status, oldest first. The sort is stable,
        // so equal timestamps keep feed order as before.
        for (row, run) in authors.iter_mut().zip(&mut runs) {
            run.sort_by_key(|(timestamp, _)| *timestamp);
            row.open_index = run.iter().position(|(_, viewed)| !viewed).unwrap_or(0);
            row.segments = run.iter().map(|(_, viewed)| *viewed).collect();
        }
        authors.sort_by_key(|r| std::cmp::Reverse(r.latest));
        authors
    }

    /// The My Status row's subtitle: the newest own post's
    /// time, like the reference client's row ("Hari Ini Pukul
    /// 14.31"), or the add prompt before anything is posted.
    /// Never the post's content: the row carries no preview.
    pub(crate) fn my_status_subtitle(&self, now: i64) -> String {
        match self.panels.updates.mine.last() {
            Some(entry) => status_age_label(now, entry.status.timestamp),
            None => crate::i18n::t("updates.add_prompt"),
        }
    }

    /// The status timeline's "now": the newest status
    /// timestamp the session has seen, plus the real time
    /// elapsed since it was seen (the clock anchor in
    /// `UpdatesState`). In a live session the anchor tracks
    /// the wall clock through arrivals; in test mode the
    /// scripted timeline ages in its own era.
    pub(crate) fn status_now(&mut self) -> i64 {
        let newest = self
            .panels
            .updates
            .feed
            .iter()
            .chain(self.panels.updates.mine.iter())
            .map(|e| e.status.timestamp)
            .max()
            .unwrap_or(0);
        let instant = std::time::Instant::now();
        match self.panels.updates.clock_anchor {
            Some((anchor_ts, anchor_instant)) if newest <= anchor_ts => {
                anchor_ts + anchor_instant.elapsed().as_secs() as i64
            }
            _ => {
                if newest > 0 {
                    self.panels.updates.clock_anchor = Some((newest, instant));
                }
                newest
            }
        }
    }

    /// Drops statuses past their 24-hour lifetime, read on
    /// the status timeline's own clock.
    pub(crate) fn prune_statuses(&mut self) {
        let horizon = self.status_now() - STATUS_LIFETIME_SECS;
        if horizon <= 0 {
            return;
        }
        self.panels.updates.feed.retain(|e| e.status.timestamp > horizon);
        self.panels.updates.mine.retain(|e| e.status.timestamp > horizon);
        // The maps keyed by status protocol ID must not
        // outlive the statuses they describe: a pruned status
        // takes its viewed mark and its reaction actors with
        // it, or both maps grow by every status ever received.
        let live: std::collections::HashSet<&str> = self
            .panels
            .updates
            .feed
            .iter()
            .chain(self.panels.updates.mine.iter())
            .map(|e| e.status.id.as_str())
            .collect();
        self.panels.updates.viewed.retain(|id| live.contains(id.as_str()));
        self.panels.updates.reaction_actors.retain(|id, _| live.contains(id.as_str()));
        // The viewer lists belong to own statuses alone: a
        // pruned own status takes its list with it.
        let surviving: std::collections::HashSet<&str> =
            self.panels.updates.mine.iter().map(|e| e.status.id.as_str()).collect();
        self.panels.updates.status_viewers.retain(|id, _| surviving.contains(id.as_str()));
    }

    /// The Status privacy page, drilled into the Status
    /// panel from the header kebab's Status privacy item: the account's
    /// status audience as four radio choices, modeled on
    /// the reference client's status privacy screen.
    /// Picking an audience writes the account's
    /// status-privacy record through the backend at once,
    /// like the Settings page's editor (the same mirror and
    /// command); the selected list audience shows its live
    /// size with an Edit action opening the contact picker.
    /// Below the audience, the cross-post switches write
    /// the record's share-to-Facebook / share-to-Instagram
    /// flags. What the record cannot carry is not offered:
    /// it has no reshare switch, so this page has no Allow
    /// sharing row.
    fn status_privacy_page(&mut self, ui: &mut egui::Ui) {
        let t = self.tokens();
        let mut back = false;
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronLeft,
                28.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.label(
                RichText::new(crate::i18n::t("updates.status_privacy"))
                    .font(crate::theme::semibold(crate::theme::TEXT_TITLE)),
            );
        });
        if back {
            self.panels.updates.privacy_open = false;
            return;
        }
        ui.add_space(SP_3);
        ui.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_caption"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
        ui.add_space(SP_2);
        let current_mode = self.panels.updates.status_privacy_mode.clone();
        let current_list = self.panels.updates.status_privacy_list.clone();
        let mut change: Option<(String, Vec<String>)> = None;
        let mut open_picker: Option<String> = None;
        let excluded = self.panels.updates.status_privacy_list.len();
        for (value, key, icon, check_badge, glyph, subline) in
            status_audience_rows(excluded, self.status_audience_label())
        {
            let label = crate::i18n::t(key);
            match status_audience_row(
                ui,
                t,
                icon,
                check_badge,
                glyph,
                &label,
                subline.as_deref(),
                current_mode == value,
            ) {
                AudienceRowAction::Select => {
                    change = Some((value.to_owned(), current_list.clone()));
                }
                AudienceRowAction::OpenPicker => {
                    open_picker = Some(value.to_owned());
                }
                AudienceRowAction::None => {}
            }
        }
        if let Some((mode, jids)) = change {
            self.set_status_privacy(&mode, jids);
        }
        if let Some(mode) = open_picker {
            self.panels.updates.privacy_picker_draft =
                self.panels.updates.status_privacy_list.clone();
            self.panels.updates.privacy_picker = Some(mode);
        }
        ui.add_space(SP_2);
        if let Some((fb, ig)) = status_cross_post_rows(
            ui,
            t,
            self.panels.updates.status_share_fb,
            self.panels.updates.status_share_ig,
        ) {
            self.set_status_cross_post(fb, ig);
        }
        ui.add_space(SP_2);
        ui.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_footnote"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
    }

    /// The Status privacy contact picker: the checkbox list
    /// for one list audience, edited as a draft and written
    /// to the account record only on confirm, so backing
    /// out discards the edit. It is a sub-page of its own
    /// (opened by the Edit action on the Status privacy
    /// page in the Status panel, or on the Settings status
    /// page, which hosts it the same way), never an inline
    /// checklist on the page that names the audience. The
    /// choices are the people the Settings editor offers
    /// (see `App::privacy_contact_options`: DM partners plus
    /// saved contacts).
    pub(crate) fn status_privacy_picker(&mut self, ui: &mut egui::Ui, mode: &str) {
        let t = self.tokens();
        let title = match mode {
            "except" => crate::i18n::t("privacy.status_except"),
            "share_with" => crate::i18n::t("privacy.status_share_with"),
            _ => crate::i18n::t("privacy.status_close_friends"),
        };
        let mut back = false;
        let mut done = false;
        ui.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronLeft,
                28.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.label(RichText::new(title).font(crate::theme::semibold(crate::theme::TEXT_TITLE)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::Check,
                    28.0,
                    &crate::i18n::t("common.done"),
                    None,
                )
                .clicked()
                {
                    done = true;
                }
            });
        });
        if back {
            self.panels.updates.privacy_picker = None;
            self.panels.updates.privacy_picker_draft.clear();
            return;
        }
        if done {
            let draft = std::mem::take(&mut self.panels.updates.privacy_picker_draft);
            self.panels.updates.privacy_picker = None;
            self.set_status_privacy(mode, draft);
            return;
        }
        ui.add_space(SP_3);
        let contacts = self.privacy_contact_options();
        if contacts.is_empty() {
            empty(ui, t, Icon::Person, "updates.privacy_none", "updates.privacy_none_caption");
            return;
        }
        for (jid, name) in &contacts {
            let checked = self.panels.updates.privacy_picker_draft.contains(jid);
            if crate::widgets::checkbox_row(ui, t, checked, name) {
                if checked {
                    self.panels.updates.privacy_picker_draft.retain(|j| j != jid);
                } else {
                    self.panels.updates.privacy_picker_draft.push(jid.clone());
                }
            }
        }
    }

    /// Opens the viewer on one author's run. `author` is the
    /// feed author's JID; `mine` opens my own run instead.
    pub(crate) fn open_status_viewer(&mut self, author: Option<String>, mine: bool, index: usize) {
        let author_jid = if mine {
            self.panels
                .updates
                .mine
                .first()
                .map(|e| e.status.author_jid.clone())
                .unwrap_or_default()
        } else {
            author.unwrap_or_default()
        };
        self.panels.updates.viewer = Some(StatusViewer {
            author_jid,
            mine,
            index,
            reply: String::new(),
            error: None,
            deleting: false,
            dispatched: None,
            show_viewers: false,
            started_at: None,
            held_since: None,
        });
    }

    /// The author's run the viewer walks, oldest first.
    pub(crate) fn status_run(&self, viewer: &StatusViewer) -> Vec<StatusEntry> {
        let source: &Vec<StatusEntry> =
            if viewer.mine { &self.panels.updates.mine } else { &self.panels.updates.feed };
        let mut run: Vec<StatusEntry> = source
            .iter()
            .filter(|e| viewer.mine || e.status.author_jid == viewer.author_jid)
            .cloned()
            .collect();
        run.sort_by_key(|e| e.status.timestamp);
        run
    }
}

/// The recipient list one status audience mode computes from
/// the account's status contacts and the mode's JID list:
/// `contacts` takes every contact, `except` takes the contacts
/// minus the list, `share_with` takes exactly the list (in the
/// list's own order, duplicates dropped). An unknown mode is
/// the contacts audience, the protocol default. Both sides are
/// canonical person keys by the time they reach this compare:
/// the contacts are the saved set's canonical JIDs and the
/// caller canonicalizes the list, so the exact string compare
/// here compares person to person, never form to form.
fn status_audience(contacts: &[String], mode: &str, list: &[String]) -> Vec<String> {
    match mode {
        "except" => contacts.iter().filter(|j| !list.contains(j)).cloned().collect(),
        // Close friends is an inclusion list like the share
        // list: exactly the named people, nobody else.
        "share_with" | "close_friends" => {
            let mut out: Vec<String> = Vec::new();
            for jid in list {
                if !out.contains(jid) {
                    out.push(jid.clone());
                }
            }
            out
        }
        _ => contacts.to_vec(),
    }
}

/// One status's one-line preview: its text, its caption, or
/// the typed kind label it carries (a media post without a
/// caption previews as its kind's word).
fn status_preview(status: &backend::LiveStatus) -> String {
    let body = status.body.trim();
    if !body.is_empty() {
        return body.to_owned();
    }
    match &status.kind {
        backend::LiveMessageKind::Media { media, .. } => match media {
            backend::MediaKind::Photo => crate::i18n::t("updates.photo"),
            backend::MediaKind::Video => crate::i18n::t("updates.video"),
            backend::MediaKind::Voice | backend::MediaKind::Audio => {
                crate::i18n::t("updates.voice")
            }
            _ => crate::i18n::t("updates.media"),
        },
        backend::LiveMessageKind::Other(label) => label.clone(),
        _ => String::new(),
    }
}

/// One circular creation action on the Status empty state:
/// the 64 pt circle (`bg_search` fill) with its glyph,
/// the label beneath it, and the pointer-hand cursor. The
/// hover wash follows the empty-state circles' mix (toward
/// the primary text by the hover factor). Returns true on click.
fn share_oval(
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    id: &str,
    icon: crate::icons::Icon,
    label: &str,
    rect: egui::Rect,
) -> bool {
    let resp = ui.interact(rect, egui::Id::unique(("status_share_oval", id)), Sense::click());
    let hov = crate::anim::hover_factor(ui, ("status_share_oval_hov", id), resp.hovered());
    let fill = rgb(core::theme::mix(t.bg_search, t.text_primary, 0.07 * hov));
    ui.painter().circle_filled(rect.center(), rect.width() / 2.0, fill);
    crate::icons::draw(
        ui.painter(),
        icon,
        rect.center(),
        crate::icons::SIZE_MENU,
        rgb(t.text_primary),
        fill,
    );
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() + 12.0),
        Align2::CENTER_TOP,
        label,
        FontId::proportional(tokens::status::SHARE_OVAL_LABEL_SIZE),
        rgb(t.text_primary),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.to_owned()));
    if resp.has_focus() {
        ui.painter().circle_stroke(
            rect.center(),
            rect.width() / 2.0 - 0.75,
            egui::Stroke::new(1.5, rgb(t.accent)),
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A status's age in the form the reference client uses: the
/// local day's word with the clock time ("Today at 14:31",
/// "Yesterday at 23:42"), never a relative "N minutes ago".
/// A status never lives past 24 hours, so only today and
/// yesterday occur; anything older falls back to the clock
/// time alone. Day boundaries follow the same local grid
/// `live::fmt_time` uses.
fn status_age_label(now: i64, ts: i64) -> String {
    let time = crate::live::fmt_time(ts);
    match crate::live::local_day(ts) - crate::live::local_day(now) {
        0 => crate::i18n::tf("updates.age_today", "time", &time),
        -1 => crate::i18n::tf("updates.age_yesterday", "time", &time),
        _ => time,
    }
}

/// The status ring's segment angles: one arc per status in the
/// run, in run order, starting at the top and sweeping
/// clockwise, with a small gap between segments so a run of
/// several reads as several arcs, not one circle. Returns
/// (start_deg, sweep_deg) per segment; a lone status reads as
/// one near-full arc with its gap at the top, the native
/// ring's shape.
fn status_ring_segments(n: usize) -> Vec<(f32, f32)> {
    if n == 0 {
        return Vec::new();
    }
    let gap = if n == 1 { 8.0 } else { 6.0 };
    let sweep = 360.0 / n as f32 - gap;
    (0..n).map(|i| (-90.0 + gap / 2.0 + i as f32 * 360.0 / n as f32, sweep)).collect()
}

/// Paints the status ring: one arc per status in the run
/// (oldest first), accent while unviewed and faint once viewed;
/// a muted author reads all faint, like the reference client's
/// muted ring. The arcs are sampled polylines: egui paints
/// circles, not arcs, so the ring is built from points.
pub(crate) fn paint_status_ring(
    painter: &egui::Painter,
    t: core::theme::Tokens,
    center: Pos2,
    radius: f32,
    stroke: f32,
    viewed: &[bool],
    muted: bool,
) {
    for (i, (start, sweep)) in status_ring_segments(viewed.len()).iter().enumerate() {
        let color = if muted || viewed[i] { rgb(t.text_faint) } else { rgb(t.accent) };
        let steps = (sweep / 3.0).ceil().max(2.0) as usize;
        let points: Vec<Pos2> = (0..=steps)
            .map(|s| {
                let a = (start + sweep * s as f32 / steps as f32).to_radians();
                center + Vec2::new(a.cos() * radius, a.sin() * radius)
            })
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(stroke, color)));
    }
}

/// How long one viewer item plays before the viewer
/// advances on its own: the native viewer's five seconds
/// for text and photo statuses. A video status plays for
/// its own recorded length instead, so the advance never
/// cuts a video short.
pub(crate) const STATUS_VIEW_SECONDS: f64 = 5.0;

/// The playback length of one shown status, in seconds:
/// a video's own duration when the backend recorded one,
/// the fixed view length for everything else.
fn status_item_seconds(status: &backend::LiveStatus) -> f64 {
    match &status.kind {
        backend::LiveMessageKind::Media { media: backend::MediaKind::Video, seconds, .. }
            if *seconds > 0 =>
        {
            *seconds as f64
        }
        _ => STATUS_VIEW_SECONDS,
    }
}

/// The shown item's progress as a fraction of its playback
/// length, clamped to the segment: past items read full,
/// the shown item reads its elapsed share, later items
/// read empty.
fn status_progress(elapsed: f64, seconds: f64) -> f32 {
    if seconds <= 0.0 {
        return 1.0;
    }
    (elapsed / seconds).clamp(0.0, 1.0) as f32
}

/// Seconds until the status viewer's next wake: the progress
/// cadence while the item plays, so the segment fill moves
/// with the timer instead of freezing until the advance, and
/// never past the item's end, so the advance itself lands on
/// time. An item already at its end wakes at once.
/// Where a viewer step lands: the clamped next index, and
/// whether stepping back from the first item restarts it
/// instead (the native viewer's tap-back on the first
/// status replays it from the top of its segment).
fn viewer_step_target(index: usize, len: usize, step: i32) -> (usize, bool) {
    if step < 0 && index == 0 {
        return (0, true);
    }
    let next = (index as i32 + step).clamp(0, len.saturating_sub(1) as i32) as usize;
    (next, false)
}

fn status_wake_secs(elapsed: f64, seconds: f64) -> f64 {
    let cadence = crate::motion::STATUS_PROGRESS_REPAINT_MS as f64 / 1000.0;
    (seconds - elapsed).clamp(0.0, cadence)
}

/// Paints `tex` into `rect` covering it (centre-cropped)
/// with the status card's rounded corners, through the
/// image painter's own cover fit.
fn paint_cover_image(ui: &egui::Ui, tex: &egui::TextureHandle, rect: egui::Rect) {
    let size = tex.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    egui::Image::new((tex.id(), size))
        .uv(cover_uv(size.x / size.y, rect.width() / rect.height()))
        .corner_radius(CornerRadius::same(STATUS_CARD_RADIUS as u8))
        .paint_at(ui, rect);
}

/// The cover-fit UV rect: the centred sub-rectangle of a
/// texture with aspect `aspect` (width over height) that
/// fills a target of aspect `target` without distortion.
fn cover_uv(aspect: f32, target: f32) -> egui::Rect {
    if aspect > target {
        let w = target / aspect;
        egui::Rect::from_min_max(Pos2::new((1.0 - w) / 2.0, 0.0), Pos2::new((1.0 + w) / 2.0, 1.0))
    } else {
        let h = aspect / target;
        egui::Rect::from_min_max(Pos2::new(0.0, (1.0 - h) / 2.0), Pos2::new(1.0, (1.0 + h) / 2.0))
    }
}

/// The status card's bottom scrim: the flat translucent
/// strip the poster's name rests on over a photo or
/// coloured cover.
fn paint_card_scrim(painter: &egui::Painter, rect: egui::Rect) {
    let strip = egui::Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 46.0), rect.max);
    painter.rect_filled(
        strip,
        CornerRadius { nw: 0, ne: 0, sw: STATUS_CARD_RADIUS as u8, se: STATUS_CARD_RADIUS as u8 },
        egui::Color32::from_black_alpha(tokens::status::SCRIM_ALPHA),
    );
}

/// The egui color of a status's wire background (an ARGB
/// word), for the text stage.
fn argb_color(argb: u32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
    )
}

impl App {
    /// Records the first view of someone else's status: the
    /// local viewed mark lands (the UI shows the status as
    /// seen), and the view receipt goes to the author only
    /// when read receipts are on. The gate lives here, in the
    /// app, because the library downgrades read receipts to
    /// read-self only for newsletters and private chats and
    /// would send a full read receipt for a status broadcast;
    /// with receipts off nothing is sent, matching how
    /// WhatsApp suppresses status views in that configuration.
    /// The viewed set is the once-guard: a status already
    /// marked sends nothing again.
    pub(crate) fn mark_status_viewed(&mut self, status: &backend::LiveStatus) {
        if self.panels.updates.viewed.contains(&status.id) {
            return;
        }
        if self.session.live.is_some() && self.settings.read_receipts {
            // The viewed mark is spent only once the receipt
            // has left, so a failed dispatch can be retried on
            // a later opening instead of stranding the view.
            let dispatched = self.send_backend_outcome(backend::BackendCommand::MarkAsRead {
                chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
                sender_jid: Some(status.author_jid.clone()),
                message_ids: vec![status.id.clone()],
            });
            if !dispatched {
                return;
            }
        }
        self.panels.updates.viewed.insert(status.id.clone());
    }

    /// A receipt addressed to the status broadcast landed.
    /// The broadcast's receipts carry the surface's two view
    /// signals, and neither is answered: the reporting device
    /// already sent the author the only receipt there is.
    ///
    /// A read receipt names one of my statuses and its actor
    /// is the viewer (the library's status addressing puts
    /// the viewer in the sender slot and the author in the
    /// recipient slot): the viewer joins the status's
    /// "Viewed by" list, a repeat view refreshing the time
    /// instead of double-counting the person. A read-self
    /// receipt is my own view from another device: the named
    /// feed statuses count as viewed here too, so the feed
    /// files them under Viewed and opening one does not send
    /// the author a second receipt. Delivered and played
    /// receipts carry no status view signal and are ignored.
    pub(crate) fn apply_status_receipt(
        &mut self,
        message_ids: &[String],
        kind: backend::ReceiptKind,
        actor: Option<&str>,
        at: i64,
    ) {
        match kind {
            backend::ReceiptKind::ReadSelf => {
                for id in message_ids {
                    self.panels.updates.viewed.insert(id.clone());
                }
            }
            backend::ReceiptKind::Read => {
                let Some(actor) = actor else { return };
                for id in message_ids {
                    if !self.panels.updates.mine.iter().any(|e| &e.status.id == id) {
                        continue;
                    }
                    let viewers = self.panels.updates.status_viewers.entry(id.clone()).or_default();
                    if let Some(slot) = viewers.iter_mut().find(|(jid, _)| jid == actor) {
                        // A replayed receipt (history sync
                        // redelivery) can carry an older view
                        // time than the one already recorded:
                        // the latest time stands.
                        slot.1 = slot.1.max(at);
                    } else {
                        viewers.push((actor.to_owned(), at));
                    }
                }
            }
            _ => {}
        }
    }

    /// A status arrived (`StatusReceived`): someone in the
    /// audience posted, my own post was delivered back, or
    /// history sync redelivered one. Re-delivery of a status
    /// already held replaces it (keeping any local bytes of an
    /// own post); a new one joins its list, and expired ones
    /// are pruned on the way.
    pub(crate) fn apply_status_received(&mut self, status: backend::LiveStatus) {
        // A genuinely new status post from someone else earns
        // an OS popup when the Status notification toggle is
        // on. Re-delivery of a held status and history-sync
        // catch-up (stamped before this connection came up)
        // never pop up, the same discipline messages get.
        let is_new =
            !status.from_me && !self.panels.updates.feed.iter().any(|e| e.status.id == status.id);
        let history = self.session.live.as_ref().is_some_and(|s| {
            !s.fake && crate::notify::is_history(status.timestamp, s.connected_at)
        });
        let blocked = self.session.blocked_chats.contains(&crate::live::jid_id(&status.author_jid));
        if is_new
            && !history
            && crate::notify::should_notify_status(self.notify_settings(), status.from_me, blocked)
        {
            let settings = self.notify_settings();
            let title = status
                .author_name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| crate::i18n::t("notifications.status_title"));
            let body = if settings.preview && !status.body.trim().is_empty() {
                status.body.clone()
            } else {
                crate::i18n::t("notifications.status_body")
            };
            crate::notify::fire_os_notification(title, body, settings.sound);
        }
        let entry = StatusEntry { status, local_bytes: None };
        if entry.status.from_me {
            upsert_status(&mut self.panels.updates.mine, entry);
        } else {
            upsert_status(&mut self.panels.updates.feed, entry);
        }
        self.prune_statuses();
    }

    /// A text post landed (the backend's `StatusPosted`, or a
    /// demo-mode local post): the post joins My Status under
    /// its protocol ID and the composer closes; the post
    /// appearing in My Status is the whole confirmation. The
    /// matching `StatusReceived` echo, when it lands, replaces
    /// this entry by ID.
    pub(crate) fn apply_status_posted(&mut self, text: String, message_id: String) {
        // The post's own audience, recorded for its revoke.
        self.panels
            .updates
            .post_audiences
            .insert(message_id.clone(), self.panels.updates.last_audience.clone());
        let status = backend::LiveStatus {
            id: message_id,
            author_jid: String::new(),
            author_name: None,
            body: text,
            timestamp: self.status_now(),
            from_me: true,
            kind: backend::LiveMessageKind::Text,
            background_argb: Some(self.panels.updates.pending_bg_argb),
            reactions: Vec::new(),
            my_reaction: None,
            photo_ref: None,
            photo_thumbnail: None,
            video_ref: None,
            video_thumbnail: None,
            poster_ref: None,
            video_width: None,
            video_height: None,
        };
        upsert_status(&mut self.panels.updates.mine, StatusEntry { status, local_bytes: None });
        self.panels.updates.posting = false;
        self.panels.updates.composer_open = false;
        self.panels.updates.draft.clear();
        self.panels.updates.staged = None;
        self.panels.updates.error = None;
    }

    /// A media post landed (the backend's
    /// `StatusMediaPosted`): the post joins My Status carrying
    /// the bytes that were just posted (the only copy the
    /// session view can show until the post is redelivered
    /// with references), and the composer settles like a text
    /// post's.
    pub(crate) fn apply_status_media_posted(&mut self, status: backend::LiveStatus) {
        self.panels
            .updates
            .post_audiences
            .insert(status.id.clone(), self.panels.updates.last_audience.clone());
        let local_bytes = self.panels.updates.pending_media.take().map(|staged| staged.data);
        upsert_status(&mut self.panels.updates.mine, StatusEntry { status, local_bytes });
        self.panels.updates.posting = false;
        self.panels.updates.composer_open = false;
        self.panels.updates.draft.clear();
        self.panels.updates.staged = None;
        self.panels.updates.error = None;
    }

    /// A live status post failed (the backend's
    /// `StatusPostFailed`): the previous status state is kept,
    /// and the failure is shown inside the still-open composer
    /// instead of being dressed up as a success. A staged
    /// media file goes back to the composer so the post can be
    /// retried. The message passes through the display
    /// scrubber first, like every backend failure the app
    /// renders.
    pub(crate) fn apply_status_post_failed(&mut self, message: String) {
        let message = core::crash::scrub_for_display(&message);
        tracing::warn!("status post failed: {message}");
        self.panels.updates.posting = false;
        if let Some(staged) = self.panels.updates.pending_media.take() {
            if self.panels.updates.staged.is_none() {
                self.panels.updates.staged = Some(staged);
            }
        }
        self.panels.updates.error = Some(crate::live::human_error(&message));
    }

    /// A delete of one of my statuses landed (the backend's
    /// `StatusDeleted`): the post leaves My Status and the
    /// viewer's run follows; the disappearance is the whole
    /// confirmation.
    pub(crate) fn apply_status_deleted(&mut self, message_id: &str) {
        self.panels.updates.post_audiences.remove(message_id);
        self.panels.updates.mine.retain(|e| e.status.id != message_id);
        self.panels.updates.status_viewers.remove(message_id);
        if let Some(viewer) = &mut self.panels.updates.viewer {
            viewer.deleting = false;
            viewer.error = None;
        }
    }

    /// A delete failed (the backend's `StatusDeleteFailed`):
    /// the status stays, and the failure shows inside the
    /// viewer where the delete was attempted.
    pub(crate) fn apply_status_delete_failed(&mut self, message_id: &str, message: String) {
        let message = core::crash::scrub_for_display(&message);
        tracing::warn!("status delete failed for {message_id}: {message}");
        if let Some(viewer) = &mut self.panels.updates.viewer {
            viewer.deleting = false;
            viewer.error = Some(crate::live::human_error(&message));
        } else {
            self.shell.notice = Some(Notice::error(crate::live::human_error(&message)));
        }
    }

    /// A status was revoked (a `MessageRevoked` addressed to
    /// the broadcast): the author's delete, or my own delete
    /// landing from another device. The status leaves
    /// whichever list held it.
    pub(crate) fn apply_status_revoked(&mut self, message_id: &str) {
        self.panels.updates.feed.retain(|e| e.status.id != message_id);
        self.panels.updates.mine.retain(|e| e.status.id != message_id);
        self.panels.updates.viewed.remove(message_id);
        self.panels.updates.status_viewers.remove(message_id);
    }

    /// A reaction update addressed to the broadcast: it
    /// belongs to a status. My own reaction settles from it
    /// (the server has spoken); anyone else's updates the
    /// status's reaction summary through the per-actor map,
    /// the same accounting the chat path keeps.
    pub(crate) fn apply_status_reaction(&mut self, message_id: &str, actor: &str, emoji: &str) {
        if actor == "Me" {
            self.panels.updates.reaction_pending.remove(message_id);
            if let Some(entry) = self.find_status_mut(message_id) {
                entry.status.my_reaction =
                    if emoji.is_empty() { None } else { Some(emoji.to_owned()) };
            }
            return;
        }
        let actors = self.panels.updates.reaction_actors.entry(message_id.to_owned()).or_default();
        if emoji.is_empty() {
            actors.remove(actor);
        } else {
            actors.insert(actor.to_owned(), emoji.to_owned());
        }
        let counts = count_status_reactions(actors);
        if counts.is_empty() {
            self.panels.updates.reaction_actors.remove(message_id);
        }
        if let Some(entry) = self.find_status_mut(message_id) {
            entry.status.reactions = counts;
        }
    }

    /// A reaction to a status failed (a `ReactionFailed`
    /// addressed to the broadcast): my optimistic reaction
    /// rolls back to what it was, and the failure shows inside
    /// the viewer.
    pub(crate) fn apply_status_reaction_failed(&mut self, message_id: &str, message: &str) {
        let message = core::crash::scrub_for_display(message);
        tracing::warn!("status reaction failed: {message}");
        if let Some(previous) = self.panels.updates.reaction_pending.remove(message_id) {
            if let Some(entry) = self.find_status_mut(message_id) {
                entry.status.my_reaction = previous;
            }
        }
        if let Some(viewer) = &mut self.panels.updates.viewer {
            viewer.error = Some(crate::live::human_error(&message));
        }
    }

    /// Finds a status entry by protocol ID, in the feed first,
    /// then in My Status.
    fn find_status_mut(&mut self, message_id: &str) -> Option<&mut StatusEntry> {
        if let Some(entry) = self.panels.updates.feed.iter_mut().find(|e| e.status.id == message_id)
        {
            return Some(entry);
        }
        self.panels.updates.mine.iter_mut().find(|e| e.status.id == message_id)
    }

    /// The status composer's Post action. A staged media file
    /// posts as a media status; otherwise the draft posts as a
    /// text status. Returns nothing: the outcome lands in the
    /// state. In demo mode (no live session) the post is local
    /// state only, and the composer closes at once. With a
    /// session, the command goes to the backend with the
    /// audience its status privacy setting computes, the
    /// composer stays open in its posting state, and the
    /// result event settles it: the posted events close it, a
    /// failure keeps it open with the failure inside.
    /// Validation failures refuse in the modal and send
    /// nothing.
    pub(crate) fn post_my_status(&mut self) {
        if self.panels.updates.staged.is_some() {
            self.post_my_media_status();
            return;
        }
        let text = self.panels.updates.draft.trim().to_owned();
        if text.is_empty() {
            self.panels.updates.error = Some(crate::i18n::t("updates.empty_error"));
            return;
        }
        self.panels.updates.error = None;
        if self.session.live.is_some() {
            let recipients = self.status_recipients();
            if recipients.is_empty() {
                self.panels.updates.error = Some(crate::i18n::t("updates.no_recipients"));
                return;
            }
            self.panels.updates.last_audience = recipients.clone();
            self.panels.updates.posting = true;
            // The posting flag clears only in the backend's
            // answer handlers, so a dispatch failure must
            // clear it here: no answer can ever arrive for
            // a command that never left, and the composer
            // would stay disabled for the session.
            self.panels.updates.pending_bg_argb =
                crate::status_composer::composer_bg_argb(self.panels.updates.composer_bg);
            let dispatched = self.send_backend_outcome(backend::BackendCommand::PostTextStatus {
                text,
                recipients,
                privacy: self.status_post_privacy(),
                background_argb: self.panels.updates.pending_bg_argb,
                font: crate::status_composer::composer_font_value(
                    self.panels.updates.composer_font,
                ),
            });
            if !dispatched {
                self.panels.updates.posting = false;
            }
            return;
        }
        self.panels.updates.pending_bg_argb =
            crate::status_composer::composer_bg_argb(self.panels.updates.composer_bg);
        self.panels.updates.local_seq += 1;
        let id = format!("local-status-{}", self.panels.updates.local_seq);
        self.apply_status_posted(text, id);
    }

    /// The media half of the composer's Post action: the
    /// staged file goes out as a photo or video status with
    /// the draft as its caption.
    fn post_my_media_status(&mut self) {
        let Some(staged) = self.panels.updates.staged.take() else {
            return;
        };
        let caption = self.panels.updates.draft.trim().to_owned();
        self.panels.updates.error = None;
        if self.session.live.is_some() {
            let recipients = self.status_recipients();
            if recipients.is_empty() {
                self.panels.updates.error = Some(crate::i18n::t("updates.no_recipients"));
                self.panels.updates.staged = Some(staged);
                return;
            }
            self.panels.updates.last_audience = recipients.clone();
            self.panels.updates.posting = true;
            let command = backend::BackendCommand::PostMediaStatus {
                kind: staged.kind,
                data: staged.data.clone(),
                mime: staged.mime.clone(),
                caption,
                thumbnail: staged.thumbnail.clone(),
                seconds: staged.seconds,
                recipients,
                privacy: self.status_post_privacy(),
            };
            self.panels.updates.pending_media = Some(staged);
            let dispatched = self.send_backend_outcome(command);
            if !dispatched {
                // The media leg: same stranded
                // posting flag, and the staged file goes
                // back to the composer exactly as the
                // backend failure handler restores it.
                self.panels.updates.posting = false;
                if let Some(staged) = self.panels.updates.pending_media.take() {
                    if self.panels.updates.staged.is_none() {
                        self.panels.updates.staged = Some(staged);
                    }
                }
            }
            return;
        }
        // Demo mode: the post is local state, carrying its
        // bytes for the session view.
        self.panels.updates.local_seq += 1;
        let status = backend::LiveStatus {
            id: format!("local-status-{}", self.panels.updates.local_seq),
            author_jid: String::new(),
            author_name: None,
            body: caption.clone(),
            timestamp: self.status_now(),
            from_me: true,
            kind: backend::LiveMessageKind::Media {
                media: staged.kind,
                caption,
                seconds: staged.seconds,
                size_bytes: staged.data.len() as u64,
            },
            background_argb: None,
            reactions: Vec::new(),
            my_reaction: None,
            photo_ref: None,
            photo_thumbnail: if matches!(staged.kind, backend::MediaKind::Photo) {
                Some(staged.thumbnail.clone())
            } else {
                None
            },
            video_ref: None,
            video_thumbnail: if matches!(staged.kind, backend::MediaKind::Video) {
                Some(staged.thumbnail.clone())
            } else {
                None
            },
            poster_ref: None,
            video_width: None,
            video_height: None,
        };
        let local_bytes = staged.data;
        self.panels.updates.pending_media = None;
        upsert_status(
            &mut self.panels.updates.mine,
            StatusEntry { status, local_bytes: Some(local_bytes) },
        );
        self.panels.updates.posting = false;
        self.panels.updates.composer_open = false;
        self.panels.updates.draft.clear();
    }

    /// The account's status contacts: the saved contacts the
    /// backend surfaces from its identity book (history-sync
    /// inline contacts and contact updates), as the session's
    /// saved-contacts map holds them. Sorted, so the audience
    /// is deterministic. Empty without a session, or before
    /// the backend's first report lands.
    ///
    /// The base set is the backend's address book, not the
    /// chat list: the direct-chat list is no longer consulted,
    /// so a DM partner who is not a saved contact is never in
    /// the audience. A contact the phone has not synced into
    /// the book yet is missing, so the audience can only be
    /// narrower than the address book, never wider.
    fn status_contact_jids(&self) -> Vec<String> {
        let Some(session) = &self.session.live else {
            return Vec::new();
        };
        let mut jids: Vec<String> = session.saved_contacts.keys().cloned().collect();
        jids.sort();
        jids
    }

    /// The audience of a status post under the current status
    /// privacy setting: every status contact for `contacts`,
    /// the contacts minus the exception list for `except`, and
    /// exactly the named list for `share_with` and
    /// `close_friends`. The base set
    /// is the saved contacts the backend surfaces from its
    /// identity book (see [`Self::status_contact_jids`]); a
    /// contact the phone has not synced into the book yet is
    /// missing, so the audience can only be narrower than the
    /// address book, never wider. The library's send takes an
    /// explicit recipient list and does not filter it, so this
    /// computation is the enforcement at post time; the
    /// account-level record the Privacy page writes (see
    /// `BackendCommand::SetStatusPrivacy`) is what the phone
    /// and other devices apply to their own posts.
    ///
    /// The stored privacy list can carry any JID form (the
    /// phone may have written it, or a pick may have recorded
    /// a LID form), while the base set is keyed by canonical
    /// JID, so each list entry is resolved through the
    /// session's stored-JID resolution before the compare:
    /// the saved-contact form map first, then the retired
    /// forms a re-point left behind, so an entry recorded
    /// under a number the contact has since left still names
    /// that person. (The stored list itself is also followed
    /// at report and adoption time; this pass is the backstop
    /// that keeps the compare person-to-person whatever state
    /// the mirror is in.) An entry no resolution knows passes
    /// through unchanged. Without a session the list passes
    /// through as stored.
    fn status_recipients(&self) -> Vec<String> {
        let canonical_list: Vec<String> = match &self.session.live {
            Some(session) => self
                .panels
                .updates
                .status_privacy_list
                .iter()
                .map(|jid| session.resolve_stored_jid(jid))
                .collect(),
            None => self.panels.updates.status_privacy_list.clone(),
        };
        status_audience(
            &self.status_contact_jids(),
            &self.panels.updates.status_privacy_mode,
            &canonical_list,
        )
    }

    /// The post commands' privacy spelling for the current
    /// status privacy mode (the library's `status_setting`
    /// spellings). The library's per-post setting has no
    /// close-friends value: the allow list is its faithful
    /// form, because `status_recipients` already computes
    /// exactly the close-friends list as the audience.
    fn status_post_privacy(&self) -> String {
        match self.panels.updates.status_privacy_mode.as_str() {
            "except" => "denylist".to_owned(),
            "share_with" | "close_friends" => "allowlist".to_owned(),
            _ => "contacts".to_owned(),
        }
    }

    /// Deletes one of my own statuses (the confirm modal's
    /// decision). With a session the revoke fans out to the
    /// audience the posts used (or the current saved contacts
    /// when that list is gone); the result event settles it.
    /// In demo mode the post is local state and leaves at
    /// once.
    pub(crate) fn delete_my_status(&mut self, message_id: &str) {
        if self.session.live.is_none() {
            self.apply_status_deleted(message_id);
            return;
        }
        // The revoke fans out to the audience this post
        // itself used, not the most recent post's list.
        let recipients = match self.panels.updates.post_audiences.get(message_id) {
            Some(audience) if !audience.is_empty() => audience.clone(),
            _ if !self.panels.updates.last_audience.is_empty() => {
                self.panels.updates.last_audience.clone()
            }
            _ => self.status_recipients(),
        };
        if recipients.is_empty() {
            self.apply_status_delete_failed(message_id, crate::i18n::t("updates.no_recipients"));
            return;
        }
        let dispatched = self.send_backend_outcome(backend::BackendCommand::DeleteStatus {
            message_id: message_id.to_owned(),
            recipients,
        });
        if dispatched {
            if let Some(viewer) = &mut self.panels.updates.viewer {
                viewer.deleting = true;
                viewer.error = None;
            }
        }
    }

    /// Sends the viewer's reply to the shown status: a text
    /// message to the author's direct chat, quoting the status
    /// (the quote's home is the broadcast, so the quote
    /// carries it as its remote chat). The local echo lands in
    /// the author's conversation like a composer's send, so
    /// the reply is visible there afterwards.
    pub(crate) fn send_status_reply(&mut self) {
        let Some(viewer) = &self.panels.updates.viewer else {
            return;
        };
        let run = self.status_run(viewer);
        let Some(entry) = run.get(viewer.index.min(run.len().saturating_sub(1))) else {
            return;
        };
        let status = entry.status.clone();
        let text = viewer.reply.trim().to_owned();
        if text.is_empty() || status.from_me {
            return;
        }
        // Demo mode lands the same local echo with nothing
        // dispatched, like every other demo send; the early
        // return this replaces swallowed the typed reply
        // whole, with no echo, no save, and no explanation.
        let live = self.session.live.is_some();
        let quoted = backend::QuotedRef {
            message_id: status.id.clone(),
            sender_jid: Some(status.author_jid.clone()),
            excerpt: status.body.chars().take(200).collect(),
            remote_jid: Some(crate::live::STATUS_BROADCAST_JID.to_owned()),
        };
        let proto_id = backend::mint_message_id();
        let dispatched = live
            && self.send_backend_outcome(backend::BackendCommand::SendText {
                chat_jid: status.author_jid.clone(),
                send_id: Some(proto_id.clone()),
                body: text.clone(),
                mentions: Vec::new(),
                quoted: Some(quoted),
                ephemeral_secs: 0,
            });
        // The local echo, the composer's own pattern: a Sending
        // message in the author's conversation, filed under the
        // protocol ID minted here and archived at once, so a
        // quit before the confirmation lands cannot lose it.
        let chat_id = crate::live::jid_id(&status.author_jid);
        let now = crate::live::unix_now_secs() as i64;
        self.conversation.sent_counter += 1;
        let echo_id = crate::live::message_id(&status.author_jid, &proto_id);
        let mut echo = core::model::Message::mine(echo_id, text.clone(), "\u{2026}");
        // A live echo wears its dispatch state; a demo echo
        // wears the demo composer's settled state and the
        // demo clock's stamp.
        if live {
            echo.delivery = Some(if dispatched {
                core::model::Delivery::Sending
            } else {
                core::model::Delivery::Failed
            });
        } else {
            echo.delivery = Some(core::model::Delivery::Delivered);
            echo.time = self.demo_send_stamp().0;
        }
        echo.quoted_sender = status.author_name.clone();
        echo.quoted_body = Some(status.body.chars().take(200).collect());
        if live {
            self.session.protocol_ids.insert(echo_id, proto_id.clone());
        }
        if live {
            self.push_local_message(chat_id, now, echo);
        } else {
            // The demo landing, the demo composer's own
            // pattern: the echo joins the author's stored
            // messages (the sync below rebuilds the open
            // conversation from that store when it is this
            // chat). A status author with no chat yet gains
            // the direct chat a reply starts, the way the
            // real client opens one.
            match self.chatlist.chats.iter_mut().find(|c| c.id == chat_id) {
                Some(chat) => {
                    chat.messages.push(echo);
                    chat.sync_preview_from_last();
                }
                None => {
                    let title = status
                        .author_name
                        .clone()
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| {
                            status.author_jid.split('@').next().unwrap_or_default().to_owned()
                        });
                    let mut chat = core::model::Chat {
                        id: chat_id,
                        kind: core::model::ChatKind::Dm,
                        title,
                        subtitle: String::new(),
                        preview: String::new(),
                        preview_sender: None,
                        preview_mine: false,
                        preview_delivery: None,
                        preview_media: None,
                        time: String::new(),
                        unread: 0,
                        mentions: 0,
                        pinned: false,
                        muted: false,
                        mute_until: 0,
                        favorite: false,
                        avatar_seed: (chat_id.wrapping_mul(53) % 251) as u8,
                        verified: false,
                        meta_ai: false,
                        community: None,
                        archived: false,
                        locked: false,
                        ephemeral_secs: 0,
                        messages: vec![echo],
                    };
                    chat.sync_preview_from_last();
                    self.chatlist.chats.push(chat);
                }
            }
        }
        if let Some(session) = &mut self.session.live {
            if let Some(store) = &session.store {
                let mut archived = backend::LiveMessage::text(
                    proto_id,
                    status.author_jid.clone(),
                    None,
                    text,
                    now,
                    true,
                );
                archived.delivery = Some(if dispatched {
                    backend::DeliveryState::Sending
                } else {
                    backend::DeliveryState::Failed
                });
                archived.quoted_sender = status.author_name.clone();
                archived.quoted_body = Some(status.body.chars().take(200).collect());
                let _ = store.upsert_message(&archived, 0);
            }
        }
        if self.chatlist.selected_chat == chat_id {
            self.sync_conversation();
        }
        if let Some(viewer) = &mut self.panels.updates.viewer {
            viewer.reply.clear();
            viewer.error = None;
        }
    }

    /// Reacts to the shown status (or removes my reaction
    /// when the same emoji is tapped again): optimistic, with
    /// the previous reaction parked for the failure rollback.
    /// The reaction targets the status under the broadcast,
    /// with the author as its sender.
    pub(crate) fn react_to_status(&mut self, status: &backend::LiveStatus, emoji: &str) {
        if status.from_me {
            return;
        }
        let previous = status.my_reaction.clone();
        let next = if previous.as_deref() == Some(emoji) { "" } else { emoji };
        if self.session.live.is_some() {
            // Dispatch first: the optimistic write
            // and its rollback snapshot land only once the
            // command has left.
            if !self.send_backend_outcome(backend::BackendCommand::React {
                chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
                message_id: status.id.clone(),
                sender_jid: Some(status.author_jid.clone()),
                from_me: false,
                emoji: next.to_owned(),
            }) {
                return;
            }
            self.panels.updates.reaction_pending.insert(status.id.clone(), previous);
        }
        // In demo mode the write below is the whole action:
        // the reaction lands on the local status, like a
        // demo post. The early return this replaces made the
        // viewer's emoji row inert without a session.
        if let Some(entry) = self.find_status_mut(status.id.as_str()) {
            entry.status.my_reaction = if next.is_empty() { None } else { Some(next.to_owned()) };
        }
    }

    /// Starts the byte fetch for a status photo, unless its
    /// bytes are already here or a fetch is already running:
    /// the ordinary fetch command addressed to the broadcast,
    /// whose protocol cache holds the status payload like any
    /// received message's.
    pub(crate) fn ensure_status_photo_fetch(&mut self, status: &backend::LiveStatus) {
        let id = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &status.id);
        if self.media.photo_fetch.contains_key(&id) || self.session.live.is_none() {
            return;
        }
        let sent = self.send_backend_outcome(backend::BackendCommand::FetchPhoto {
            chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
            message_id: status.id.clone(),
            photo_ref: status.photo_ref.clone(),
        });
        self.media
            .photo_fetch
            .insert(id, if sent { PhotoFetchState::Loading } else { PhotoFetchState::Failed });
    }

    /// Starts the byte fetch for a status video, mirroring
    /// `ensure_video_fetch`'s bookkeeping with the broadcast
    /// addressing. A post made from this client has no
    /// reference to fetch by: its local bytes are seeded into
    /// the player's map instead.
    pub(crate) fn ensure_status_video_fetch(&mut self, entry: &StatusEntry) {
        let status = &entry.status;
        let id = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &status.id);
        if self.media.video_files.contains_key(&id)
            || self.media.video_bytes.contains_key(&id)
            || self.media.video_fetch.contains_key(&id)
            || self.session.live.is_none()
        {
            return;
        }
        if let Some(bytes) = &entry.local_bytes {
            self.media.video_bytes.insert(id, bytes.clone());
            return;
        }
        let sent = self.send_backend_outcome(backend::BackendCommand::FetchVideo {
            chat_jid: crate::live::STATUS_BROADCAST_JID.to_owned(),
            message_id: status.id.clone(),
            video_ref: status.video_ref.clone(),
            view_once: false,
        });
        self.media
            .video_fetch
            .insert(id, if sent { PhotoFetchState::Loading } else { PhotoFetchState::Failed });
    }

    /// Retries a failed status video fetch (the video stage's
    /// retry signal, dispatched against the status source
    /// instead of the open chat).
    pub(crate) fn retry_status_video_fetch(&mut self, entry: &StatusEntry) {
        let id = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &entry.status.id);
        if self.media.video_fetch.get(&id) == Some(&PhotoFetchState::Failed) {
            self.media.video_fetch.remove(&id);
        }
        self.ensure_status_video_fetch(entry);
    }
}

/// Counts a per-actor reaction map into the (emoji, count)
/// summary a status carries, in first-seen emoji order: the
/// chat path's accounting, for one status's actor map.
fn count_status_reactions(
    actors: &std::collections::HashMap<String, String>,
) -> Vec<(String, u32)> {
    let mut counts: Vec<(String, u32)> = Vec::new();
    for emoji in actors.values() {
        if let Some((_, count)) = counts.iter_mut().find(|(e, _)| e == emoji) {
            *count += 1;
        } else {
            counts.push((emoji.clone(), 1));
        }
    }
    counts
}

impl App {
    /// Opens the file picker for a status media post and
    /// stages the picked file in the composer: kind and MIME
    /// from the extension (the attach picker's rules), the
    /// JPEG thumbnail made here (the photo at preview
    /// fidelity, or the video's own first frame), and the
    /// video's duration probed with the app's demuxer. A file
    /// that is neither photo nor video, or cannot be read, is
    /// refused in the composer, named and with the reason.
    pub(crate) fn pick_status_media(&mut self) -> StatusPickOutcome {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(
                crate::i18n::t("attach.filter_media").as_str(),
                &["jpg", "jpeg", "png", "webp", "gif", "mp4", "mkv", "webm", "mov", "avi"],
            )
            .pick_file()
        else {
            return StatusPickOutcome::Cancelled;
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_owned());
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let kind = if ["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str()) {
            Some(backend::MediaKind::Photo)
        } else if ["mp4", "mkv", "webm", "mov", "avi"].contains(&ext.as_str()) {
            Some(backend::MediaKind::Video)
        } else {
            None
        };
        let Some(kind) = kind else {
            self.panels.updates.error = Some(crate::i18n::t("updates.media_kind_error"));
            return StatusPickOutcome::Refused;
        };
        let data = match std::fs::read(&path) {
            Ok(data) if !data.is_empty() => data,
            _ => {
                self.panels.updates.error = Some(crate::i18n::t("updates.media_read_error"));
                return StatusPickOutcome::Refused;
            }
        };
        let mime = match kind {
            backend::MediaKind::Photo => {
                format!("image/{}", if ext == "jpg" { "jpeg".to_owned() } else { ext.clone() })
            }
            _ => format!("video/{ext}"),
        };
        let (thumbnail, seconds) = match kind {
            backend::MediaKind::Photo => (crate::media::jpeg_thumbnail(&data), 0),
            _ => {
                let seconds = crate::video::demux(&data)
                    .map(|d| d.info.duration_secs.round() as u32)
                    .unwrap_or(0);
                (crate::media::video_poster_jpeg(&data).unwrap_or_default(), seconds)
            }
        };
        self.panels.updates.error = None;
        self.panels.updates.staged =
            Some(StagedStatusMedia { kind, name, data, mime, thumbnail, seconds });
        StatusPickOutcome::Staged
    }
}
impl App {
    /// The full-screen status composer. Drawn from the shell
    /// so it floats over whichever layout the Updates screen
    /// took; the exit phase fades the whole stage.
    pub(crate) fn draw_status_composer(&mut self, ctx: &egui::Context) {
        let Some(p) =
            crate::anim::popup_phase(ctx, "status_composer", self.panels.updates.composer_open)
        else {
            return;
        };
        let exiting = !self.panels.updates.composer_open;
        if exiting {
            ctx.data_mut(|d| {
                d.remove_temp::<bool>(egui::Id::unique("status_composer_focused"));
            });
        }
        let screen = ctx.content_rect();
        let mut post = false;
        let mut close = false;
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Escape peels one layer at a time: picker, then
            // privacy sheet, then emoji sheet, then composer.
            if self.panels.updates.composer_picker.is_some() {
                self.panels.updates.composer_picker = None;
                self.panels.updates.privacy_picker_draft.clear();
            } else if self.panels.updates.composer_privacy_open {
                self.panels.updates.composer_privacy_open = false;
            } else if self.panels.updates.composer_emoji_open {
                self.panels.updates.composer_emoji_open = false;
            } else {
                close = true;
            }
        }
        egui::Area::new(egui::Id::unique("status_composer"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let painter = ui.painter().clone();
                let media = self.panels.updates.staged.is_some();
                let stage = if media {
                    egui::Color32::BLACK
                } else {
                    crate::status_composer::argb_color(crate::status_composer::composer_bg_argb(
                        self.panels.updates.composer_bg,
                    ))
                };
                painter.rect_filled(screen, 0.0, stage);
                if media {
                    self.composer_media_stage(ui, screen);
                }
                ui.add_enabled_ui(!exiting && !self.panels.updates.posting, |ui| {
                    self.composer_top_bar(ui, screen, media, &mut close);
                    if media {
                        self.composer_caption(ui, screen);
                    } else {
                        self.composer_text_field(ui, screen);
                    }
                    self.composer_bottom_bar(ui, screen, &mut post);
                    self.composer_stage_notice(ui, screen);
                });
                if self.panels.updates.composer_emoji_open && !exiting {
                    self.composer_emoji_sheet(ui, screen);
                }
                if self.panels.updates.composer_privacy_open && !exiting {
                    self.composer_privacy_sheet(ui, screen);
                }
                if let Some(mode) = self.panels.updates.composer_picker.clone() {
                    if !exiting {
                        self.composer_contact_picker(ui, screen, &mode);
                    }
                }
            });
        if post {
            self.post_my_status();
        }
        if close {
            self.panels.updates.composer_open = false;
            self.panels.updates.composer_emoji_open = false;
            self.panels.updates.composer_privacy_open = false;
            self.panels.updates.composer_picker = None;
            self.panels.updates.error = None;
            self.panels.updates.staged = None;
        }
    }

    /// The stage top bar: close at the left; emoji, Aa
    /// and the palette at the right (Aa and palette are
    /// the text stage tools).
    fn composer_top_bar(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        media: bool,
        close: &mut bool,
    ) {
        let painter = ui.painter().clone();
        // Top bar: close left; emoji, Aa and the
        // palette right (Aa and palette are the
        // text stage's tools).
        if crate::status_composer::stage_icon_button(
            ui,
            "close",
            Pos2::new(screen.left() + 32.0, screen.top() + 32.0),
            crate::icons::Icon::X,
            &crate::i18n::t("common.close"),
        ) {
            *close = true;
        }
        let mut tool_x = screen.right() - 32.0;
        if !media {
            // The palette: a disc wearing the next
            // colour, ringed white.
            let center = Pos2::new(tool_x, screen.top() + 32.0);
            let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
            let resp =
                ui.interact(rect, egui::Id::unique("status_composer_palette"), Sense::click());
            let next =
                crate::status_composer::composer_bg_argb(self.panels.updates.composer_bg + 1);
            if resp.hovered() {
                painter.circle_filled(center, 20.0, tokens::status::TOOL_HOVER_WASH);
            }
            painter.circle_filled(center, 13.0, crate::status_composer::argb_color(next));
            painter.circle_stroke(center, 13.0, egui::Stroke::new(2.0, egui::Color32::WHITE));
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    crate::i18n::t("updates.background_color"),
                )
            });
            if resp.has_focus() {
                painter.circle_stroke(center, 20.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
            }
            let resp = resp.on_hover_text(crate::i18n::t("updates.background_color"));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.panels.updates.composer_bg = (self.panels.updates.composer_bg + 1)
                    % crate::status_composer::COMPOSER_BG_ARGB.len();
            }
            tool_x -= 52.0;
            // The Aa font cycle.
            let center = Pos2::new(tool_x, screen.top() + 32.0);
            let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
            let resp = ui.interact(rect, egui::Id::unique("status_composer_font"), Sense::click());
            if resp.hovered() {
                painter.circle_filled(center, 20.0, tokens::status::TOOL_HOVER_WASH);
            }
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "Aa",
                crate::status_composer::composer_font_id(self.panels.updates.composer_font, 19.0),
                egui::Color32::WHITE,
            );
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    crate::i18n::t("updates.font_style"),
                )
            });
            if resp.has_focus() {
                painter.circle_stroke(center, 20.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
            }
            let resp = resp.on_hover_text(crate::i18n::t("updates.font_style"));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.panels.updates.composer_font = (self.panels.updates.composer_font + 1)
                    % crate::status_composer::COMPOSER_FONTS.len();
            }
            tool_x -= 52.0;
        }
        if crate::status_composer::stage_icon_button(
            ui,
            "emoji",
            Pos2::new(tool_x, screen.top() + 32.0),
            crate::icons::Icon::Smile,
            &crate::i18n::t("updates.emoji"),
        ) {
            self.panels.updates.composer_emoji_open = !self.panels.updates.composer_emoji_open;
        }
    }

    /// The stage notice: the inline error pill, or the
    /// posting line while a post is in flight.
    fn composer_stage_notice(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let painter = ui.painter().clone();
        if let Some(error) = self.panels.updates.error.clone() {
            let galley = painter.layout_no_wrap(
                crate::widgets::ellipsize(
                    ui,
                    &error,
                    FontId::proportional(tokens::TEXT_LABEL),
                    (screen.width() - 76.0).max(80.0),
                ),
                FontId::proportional(tokens::TEXT_LABEL),
                egui::Color32::WHITE,
            );
            let rect = egui::Rect::from_center_size(
                Pos2::new(screen.center().x, screen.bottom() - 96.0),
                Vec2::new(galley.size().x + 28.0, 34.0),
            );
            painter.rect_filled(
                rect,
                CornerRadius::same(tokens::status::NOTICE_RADIUS),
                tokens::status::NOTICE_FILL,
            );
            painter.galley(
                Pos2::new(
                    rect.center().x - galley.size().x / 2.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                egui::Color32::WHITE,
            );
        }
        if self.panels.updates.posting {
            painter.text(
                Pos2::new(screen.center().x, screen.bottom() - 96.0),
                Align2::CENTER_CENTER,
                crate::i18n::t("updates.posting"),
                FontId::proportional(tokens::TEXT_LABEL),
                egui::Color32::WHITE,
            );
        }
    }

    /// The staged photo or video on the black stage: the
    /// decoded thumbnail fitted to the stage (the photo at
    /// preview fidelity, the video's first frame), a play
    /// glyph over a video, and the file chip with its remove
    /// action under the top bar.
    fn composer_media_stage(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let Some(staged) = self.panels.updates.staged.as_ref() else {
            return;
        };
        let key = format!("{}:{}", staged.name, staged.data.len());
        let cached = ui.ctx().data(|d| {
            d.get_temp::<(String, egui::TextureHandle)>(egui::Id::unique(
                "status_composer_staged_tex",
            ))
        });
        let tex = match cached {
            Some((k, tex)) if k == key => Some(tex),
            _ => {
                let bytes = if staged.thumbnail.is_empty() {
                    staged.data.clone()
                } else {
                    staged.thumbnail.clone()
                };
                let tex = crate::media::decode_photo(ui.ctx(), &bytes);
                if let Some(tex) = &tex {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            egui::Id::unique("status_composer_staged_tex"),
                            (key, tex.clone()),
                        );
                    });
                }
                tex
            }
        };
        if let Some(tex) = tex {
            let size = tex.size_vec2();
            if size.x > 0.0 && size.y > 0.0 {
                let scale = (screen.width() / size.x).min(screen.height() / size.y);
                let rect = egui::Rect::from_center_size(screen.center(), size * scale);
                egui::Image::new((tex.id(), size)).paint_at(ui, rect);
            }
        }
        if matches!(
            self.panels.updates.staged.as_ref().map(|s| s.kind),
            Some(backend::MediaKind::Video)
        ) {
            let painter = ui.painter();
            painter.circle_filled(screen.center(), 34.0, tokens::status::PLAY_DISC);
            crate::icons::draw(
                painter,
                crate::icons::Icon::Play,
                screen.center(),
                crate::icons::SIZE_LARGE,
                egui::Color32::WHITE,
                egui::Color32::TRANSPARENT,
            );
        }
    }

    /// The centred text field of the coloured stage: large
    /// white type in the Aa font, the WA hint while empty.
    fn composer_text_field(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let width = (screen.width() - 96.0).clamp(200.0, 680.0);
        let rect = egui::Rect::from_center_size(
            Pos2::new(screen.center().x, screen.center().y - 24.0),
            Vec2::new(width, 220.0),
        );
        let font =
            crate::status_composer::composer_font_id(self.panels.updates.composer_font, 32.0);
        let edit = egui::TextEdit::multiline(&mut self.panels.updates.draft)
            .id(egui::Id::unique("status_composer_text"))
            .frame(egui::Frame::NONE)
            .font(font)
            .text_color(egui::Color32::WHITE)
            .hint_text(
                RichText::new(crate::i18n::t("updates.composer_hint"))
                    .font(crate::status_composer::composer_font_id(
                        self.panels.updates.composer_font,
                        32.0,
                    ))
                    .color(tokens::status::COMPOSER_HINT),
            )
            .align(Align2::CENTER_CENTER)
            .desired_width(width)
            .desired_rows(4);
        let resp = ui.put(rect, edit);
        // The text stage opens ready to type, like the
        // native composer: focus lands once per open, so
        // later sheet searches keep their own focus.
        let focused_once = ui.ctx().data(|d| {
            d.get_temp::<bool>(egui::Id::unique("status_composer_focused")).unwrap_or(false)
        });
        if !focused_once {
            resp.request_focus();
            ui.ctx().data_mut(|d| {
                d.insert_temp(egui::Id::unique("status_composer_focused"), true);
            });
        }
    }

    /// The caption pill over the media stage, above the
    /// bottom bar: dark translucent, centred text.
    fn composer_caption(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let width = (screen.width() - 160.0).clamp(200.0, 560.0);
        let rect = egui::Rect::from_center_size(
            Pos2::new(screen.center().x, screen.bottom() - 118.0),
            Vec2::new(width, 46.0),
        );
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(tokens::status::CAPTION_PILL_RADIUS),
            tokens::status::CAPTION_FILL,
        );
        let inner = rect.shrink2(Vec2::new(20.0, 10.0));
        let edit = egui::TextEdit::singleline(&mut self.panels.updates.draft)
            .id(egui::Id::unique("status_composer_caption"))
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(tokens::status::PREVIEW_SIZE))
            .text_color(egui::Color32::WHITE)
            .hint_text(
                RichText::new(crate::i18n::t("updates.caption_hint"))
                    .color(tokens::status::CAPTION_HINT),
            )
            .align(Align2::CENTER_CENTER)
            .desired_width(inner.width());
        ui.put(inner, edit);
        // The staged file's chip: name and remove, under the
        // top bar at the left.
        let mut unstage = false;
        if let Some(staged) = self.panels.updates.staged.as_ref() {
            let label =
                format!("{} · {}", staged.name, crate::shell::video_size(staged.data.len() as u64));
            let label = crate::widgets::ellipsize(
                ui,
                &label,
                FontId::proportional(tokens::TEXT_LABEL),
                (screen.width() - 92.0).max(80.0),
            );
            let galley = ui.painter().layout_no_wrap(
                label,
                FontId::proportional(tokens::TEXT_LABEL),
                egui::Color32::WHITE,
            );
            let chip = egui::Rect::from_min_size(
                Pos2::new(screen.left() + 20.0, screen.top() + 68.0),
                Vec2::new(galley.size().x + 52.0, 32.0),
            );
            ui.painter().rect_filled(
                chip,
                CornerRadius::same(tokens::RADIUS_PANEL),
                tokens::status::CAPTION_FILL,
            );
            ui.painter().galley(
                Pos2::new(chip.left() + 14.0, chip.center().y - galley.size().y / 2.0),
                galley,
                egui::Color32::WHITE,
            );
            if crate::status_composer::stage_icon_button(
                ui,
                "unstage",
                Pos2::new(chip.right() - 18.0, chip.center().y),
                crate::icons::Icon::X,
                &crate::i18n::t("common.remove"),
            ) {
                unstage = true;
            }
        }
        if unstage {
            self.panels.updates.staged = None;
        }
    }

    /// The bottom bar: the audience pill at the left (opens
    /// the Status privacy sheet) and the green send FAB at
    /// the right, dimmed while there is nothing to post.
    fn composer_bottom_bar(&mut self, ui: &mut egui::Ui, screen: egui::Rect, post: &mut bool) {
        let t = self.tokens();
        let label = crate::status_composer::audience_pill_label(
            &self.panels.updates.status_privacy_mode,
            self.panels.updates.status_privacy_list.len(),
        );
        let galley = ui.painter().layout_no_wrap(
            label,
            FontId::proportional(tokens::TEXT_BODY2),
            egui::Color32::WHITE,
        );
        let pill = egui::Rect::from_min_size(
            Pos2::new(screen.left() + 20.0, screen.bottom() - 64.0),
            Vec2::new(galley.size().x + 64.0, 40.0),
        );
        let resp = ui.interact(pill, egui::Id::unique("status_composer_audience"), Sense::click());
        let wash = if resp.hovered() { 190 } else { 150 };
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(tokens::status::AUDIENCE_PILL_RADIUS),
            egui::Color32::from_black_alpha(wash),
        );
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Person,
            Pos2::new(pill.left() + 20.0, pill.center().y),
            crate::icons::SIZE_ROW,
            egui::Color32::WHITE,
            egui::Color32::TRANSPARENT,
        );
        ui.painter().galley(
            Pos2::new(pill.left() + 34.0, pill.center().y - galley.size().y / 2.0),
            galley,
            egui::Color32::WHITE,
        );
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::ChevronDown,
            Pos2::new(pill.right() - 18.0, pill.center().y),
            crate::icons::SIZE_ROW,
            egui::Color32::WHITE,
            egui::Color32::TRANSPARENT,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                format!(
                    "{}: {}",
                    crate::i18n::t("updates.audience"),
                    crate::status_composer::audience_pill_label(
                        &self.panels.updates.status_privacy_mode,
                        self.panels.updates.status_privacy_list.len(),
                    )
                ),
            )
        });
        if resp.has_focus() {
            ui.painter().rect_stroke(
                pill.shrink(0.75),
                CornerRadius::same(tokens::status::AUDIENCE_PILL_RADIUS),
                egui::Stroke::new(1.5, egui::Color32::WHITE),
                egui::StrokeKind::Inside,
            );
        }
        let resp = resp.on_hover_text(crate::i18n::t("updates.audience"));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.panels.updates.composer_privacy_open = true;
            self.panels.updates.composer_emoji_open = false;
        }
        // The send FAB.
        let ready =
            self.panels.updates.staged.is_some() || !self.panels.updates.draft.trim().is_empty();
        let center = Pos2::new(screen.right() - 48.0, screen.bottom() - 52.0);
        let rect = egui::Rect::from_center_size(center, Vec2::splat(56.0));
        let resp = ui.interact(rect, egui::Id::unique("status_composer_send"), Sense::click());
        let fill = if ready { rgb(t.accent) } else { rgb(t.accent).gamma_multiply(0.45) };
        ui.painter().circle_filled(center, 28.0, fill);
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Send,
            center,
            crate::icons::SIZE_CONTROL,
            egui::Color32::WHITE,
            fill,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ready,
                crate::i18n::t("updates.send_status"),
            )
        });
        if resp.has_focus() {
            ui.painter().circle_stroke(center, 31.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
        }
        let resp = resp.on_hover_text(crate::i18n::t("updates.send_status"));
        if ready && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *post = true;
        }
    }
}

impl App {
    /// The emoji picker sheet: a bottom panel with the
    /// search field, the category tabs and the grid. A pick
    /// inserts at the draft caret (text or caption) and joins the
    /// shared recents.
    pub(crate) fn composer_emoji_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        crate::emoji_font::poll_lazy_install(ui.ctx());
        let t = self.tokens();
        let height = 340.0_f32.min(screen.height() * 0.55);
        let sheet = egui::Rect::from_min_max(
            Pos2::new(screen.left(), screen.bottom() - height),
            screen.max,
        );
        ui.painter().rect_filled(
            sheet,
            CornerRadius { nw: 16, ne: 16, sw: 0, se: 0 },
            rgb(t.bg_panel),
        );
        let mut picked: Option<String> = None;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(sheet.shrink2(Vec2::new(16.0, 12.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        crate::widgets::search_pill(
            &mut child,
            t,
            egui::Id::unique("status_composer_emoji_search"),
            &crate::i18n::t("emoji.search_hint"),
            &crate::i18n::t("search.clear"),
            &mut self.panels.updates.composer_emoji_query,
        );
        child.add_space(8.0);
        self.composer_emoji_tabs(&mut child, t);
        child.add_space(4.0);
        let tab = self.panels.updates.composer_emoji_tab;
        let query = self.panels.updates.composer_emoji_query.trim().to_lowercase();
        let recents = self.conversation.picker.emoji_recents.clone();
        let any_match = query.is_empty()
            || crate::rich_ui::emoji::GROUPS.iter().any(|group| {
                group.emoji.iter().any(|entry| crate::rich_ui::emoji::matches(entry, &query))
            });
        if !any_match {
            child.label(
                RichText::new(crate::i18n::t("search.no_results")).color(rgb(t.text_secondary)),
            );
        }
        crate::widgets::show_scroll_area(
            &mut child,
            "status_composer_emoji_grid",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    if query.is_empty() && tab == 0 {
                        for emoji in recents.iter().take(crate::rich_ui::emoji::RECENT_CAP) {
                            if crate::status_composer_sheets::emoji_cell(ui, t, emoji) {
                                picked = Some(emoji.clone());
                            }
                        }
                    }
                    for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                        if query.is_empty() && idx != tab {
                            continue;
                        }
                        for entry in group.emoji {
                            if !query.is_empty() && !crate::rich_ui::emoji::matches(entry, &query) {
                                continue;
                            }
                            if crate::status_composer_sheets::emoji_cell(ui, t, entry.0) {
                                picked = Some(entry.0.to_owned());
                            }
                        }
                    }
                });
            },
        );
        if let Some(emoji) = picked {
            crate::rich_ui::emoji::note_used(&mut self.conversation.picker.emoji_recents, &emoji);
            // The draft field is the caption pill over staged
            // media and the centred field on a text status.
            let field = if self.panels.updates.staged.is_some() {
                egui::Id::unique("status_composer_caption")
            } else {
                egui::Id::unique("status_composer_text")
            };
            crate::rich_ui::emoji::insert_emoji_at_caret(
                child.ctx(),
                field,
                &mut self.panels.updates.draft,
                &emoji,
            );
        }
    }

    /// The Status privacy sheet over the composer: the radio
    /// audiences (contacts, except, only share with, close
    /// friends) with their Edit sublines, then the
    /// cross-post section with the Instagram story toggle.
    /// Writes go through the same setters as the panel page.
    pub(crate) fn composer_privacy_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let t = self.tokens();
        // The dim behind the sheet; a click on it closes.
        let dim =
            ui.interact(screen, egui::Id::unique("status_composer_privacy_dim"), Sense::click());
        ui.painter().rect_filled(screen, 0.0, tokens::status::SHEET_DIM);
        if dim.clicked() {
            self.panels.updates.composer_privacy_open = false;
            return;
        }
        let width = (screen.width() - 32.0).clamp(280.0, 460.0);
        // The sheet never outgrows the window: on a short
        // screen it clamps and its rows scroll, instead of
        // painting the cross-post toggle off screen.
        let height = 520.0_f32.min((screen.height() - 32.0).max(240.0));
        let sheet = egui::Rect::from_center_size(screen.center(), Vec2::new(width, height));
        ui.painter().rect_filled(sheet, CornerRadius::same(tokens::RADIUS_PANEL), rgb(t.bg_panel));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(sheet.shrink2(Vec2::new(20.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("updates.status_privacy"))
                    .font(crate::theme::semibold(tokens::status::HEADING_SIZE))
                    .color(rgb(t.text_primary)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    t,
                    crate::icons::Icon::X,
                    32.0,
                    &crate::i18n::t("common.close"),
                    None,
                )
                .clicked()
                {
                    self.panels.updates.composer_privacy_open = false;
                }
            });
        });
        child.add_space(6.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_caption"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
        child.add_space(8.0);
        crate::widgets::show_scroll_area(
            &mut child,
            "status_composer_privacy_rows",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            |ui| {
                self.composer_privacy_rows(ui, t);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(crate::i18n::t("privacy.status_cross_post_caption"))
                        .size(tokens::TEXT_BODY2)
                        .color(rgb(t.text_secondary)),
                );
                self.composer_instagram_row(ui, t);
                ui.add_space(8.0);
                ui.label(
                    RichText::new(crate::i18n::t("privacy.status_privacy_footnote"))
                        .size(tokens::TEXT_BODY2)
                        .color(rgb(t.text_secondary)),
                );
            },
        );
    }

    /// The exclusion / inclusion contact picker over the
    /// composer: title, search, the selected chips, the
    /// checkbox rows with avatars, and the footer with the
    /// selected count and the green confirm FAB. Confirm
    /// writes the audience; back discards the draft.
    pub(crate) fn composer_contact_picker(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        mode: &str,
    ) {
        let t = self.tokens();
        ui.painter().rect_filled(screen, 0.0, rgb(t.bg_panel));
        let title = match mode {
            "except" => crate::i18n::t("privacy.status_except"),
            "share_with" => crate::i18n::t("privacy.status_share_with"),
            _ => crate::i18n::t("privacy.status_close_friends"),
        };
        let contacts = self.privacy_contact_options();
        let mut back = false;
        let mut done = false;
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(screen.shrink2(Vec2::new(20.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            if crate::widgets::icon_button(
                ui,
                t,
                crate::icons::Icon::ChevronLeft,
                32.0,
                &crate::i18n::t("common.back"),
                None,
            )
            .clicked()
            {
                back = true;
            }
            ui.label(
                RichText::new(title)
                    .font(crate::theme::semibold(tokens::status::HEADING_SIZE))
                    .color(rgb(t.text_primary)),
            );
        });
        child.add_space(10.0);
        crate::widgets::search_pill(
            &mut child,
            t,
            egui::Id::unique("status_composer_picker_search"),
            &crate::i18n::t("updates.picker_search"),
            &crate::i18n::t("search.clear"),
            &mut self.panels.updates.composer_picker_query,
        );
        self.composer_picker_chips(&mut child, t, &contacts);
        let query = self.panels.updates.composer_picker_query.trim().to_lowercase();
        let footer_h = 84.0;
        let list_h = (child.available_height() - footer_h).max(80.0);
        if contacts.is_empty() {
            child.label(
                RichText::new(crate::i18n::t("updates.privacy_none")).color(rgb(t.text_secondary)),
            );
        } else if !query.is_empty()
            && !contacts.iter().any(|(_, name)| name.to_lowercase().contains(&query))
        {
            child.label(
                RichText::new(crate::i18n::t("search.no_results")).color(rgb(t.text_secondary)),
            );
        } else {
            crate::widgets::show_scroll_area(
                &mut child,
                "status_composer_picker_list",
                egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]),
                |ui| {
                    for (jid, name) in &contacts {
                        if !query.is_empty() && !name.to_lowercase().contains(&query) {
                            continue;
                        }
                        let checked = self.panels.updates.privacy_picker_draft.contains(jid);
                        if crate::status_composer_sheets::picker_contact_row(
                            self, ui, t, jid, name, checked,
                        ) {
                            if checked {
                                self.panels.updates.privacy_picker_draft.retain(|j| j != jid);
                            } else {
                                self.panels.updates.privacy_picker_draft.push(jid.clone());
                            }
                        }
                    }
                },
            );
        }
        if self.composer_picker_footer(ui, screen, t, footer_h) {
            done = true;
        }
        if back {
            self.panels.updates.composer_picker = None;
            self.panels.updates.privacy_picker_draft.clear();
        }
        if done {
            let draft = std::mem::take(&mut self.panels.updates.privacy_picker_draft);
            self.panels.updates.composer_picker = None;
            self.set_status_privacy(mode, draft);
        }
    }
    /// The emoji category tabs: one per group, the
    /// group first emoji as its glyph, the selected tab
    /// underlined in the accent.
    fn composer_emoji_tabs(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        // The category tabs: one per group, the group's first
        // emoji as its glyph, the selected tab underlined in
        // the accent.
        let tab = self.panels.updates.composer_emoji_tab;
        child.horizontal(|ui| {
            for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                let glyph = group.emoji.first().map(|e| e.0).unwrap_or("");
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(44.0, 36.0), Sense::click());
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional(tokens::status::EMOJI_TAB_SIZE),
                    rgb(t.text_primary),
                );
                if idx == tab {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            Pos2::new(rect.left() + 6.0, rect.bottom() - 3.0),
                            Vec2::new(rect.width() - 12.0, 3.0),
                        ),
                        CornerRadius::same(tokens::RADIUS_HAIRLINE),
                        rgb(t.accent),
                    );
                }
                resp.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Tab,
                        true,
                        idx == tab,
                        crate::i18n::t(group.label_key),
                    )
                });
                if resp.has_focus() {
                    ui.painter().rect_stroke(
                        rect.shrink(0.75),
                        CornerRadius::same(8),
                        egui::Stroke::new(1.5, rgb(t.accent)),
                        egui::StrokeKind::Inside,
                    );
                }
                let resp = resp.on_hover_text(crate::i18n::t(group.label_key));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.panels.updates.composer_emoji_tab = idx;
                }
            }
        });
    }

    /// The radio audience rows of the privacy sheet,
    /// with their Edit sublines opening the picker.
    fn composer_privacy_rows(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        let current_mode = self.panels.updates.status_privacy_mode.clone();
        let current_list = self.panels.updates.status_privacy_list.clone();
        let mut change: Option<(String, Vec<String>)> = None;
        let mut open_picker: Option<String> = None;
        let excluded = self.panels.updates.status_privacy_list.len();
        for (value, key, icon, check_badge, glyph, subline) in
            crate::updates::status_audience_rows(excluded, self.status_audience_label())
        {
            let label = crate::i18n::t(key);
            match crate::updates::status_audience_row(
                child,
                t,
                icon,
                check_badge,
                glyph,
                &label,
                subline.as_deref(),
                current_mode == value,
            ) {
                crate::updates::AudienceRowAction::Select => {
                    change = Some((value.to_owned(), current_list.clone()));
                }
                crate::updates::AudienceRowAction::OpenPicker => {
                    open_picker = Some(value.to_owned());
                }
                crate::updates::AudienceRowAction::None => {}
            }
        }
        if let Some((mode, jids)) = change {
            self.set_status_privacy(&mode, jids);
        }
        if let Some(mode) = open_picker {
            self.panels.updates.privacy_picker_draft =
                self.panels.updates.status_privacy_list.clone();
            self.panels.updates.composer_picker_query.clear();
            self.panels.updates.composer_picker = Some(mode);
        }
    }

    /// The Instagram story toggle row.
    fn composer_instagram_row(&mut self, child: &mut egui::Ui, t: core::theme::Tokens) {
        // The Instagram story toggle, the WA Web row.
        let on = self.panels.updates.status_share_ig;
        let (rect, resp) =
            child.allocate_exact_size(Vec2::new(child.available_width(), 52.0), Sense::click());
        child.painter().text(
            Pos2::new(rect.left() + 56.0, rect.center().y),
            Align2::LEFT_CENTER,
            crate::i18n::t("updates.instagram_story"),
            FontId::proportional(tokens::TEXT_BODY),
            rgb(t.text_primary),
        );
        let switch_rect = egui::Rect::from_center_size(
            Pos2::new(rect.right() - 32.0, rect.center().y),
            Vec2::new(44.0, 26.0),
        );
        crate::widgets::switch_hosted(
            child,
            switch_rect,
            t,
            on,
            resp.id,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Switch,
                true,
                on,
                crate::i18n::t("updates.instagram_story"),
            )
        });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.set_status_cross_post(None, Some(!on));
        }
    }

    /// The selected chips: avatar, name, remove cross.
    fn composer_picker_chips(
        &mut self,
        child: &mut egui::Ui,
        t: core::theme::Tokens,
        contacts: &[(String, String)],
    ) {
        // The selected chips: avatar, name, remove cross.
        let draft = self.panels.updates.privacy_picker_draft.clone();
        if !draft.is_empty() {
            child.add_space(10.0);
            let mut remove: Option<String> = None;
            child.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for jid in &draft {
                    let name = contacts
                        .iter()
                        .find(|(j, _)| j == jid)
                        .map(|(_, n)| n.clone())
                        .unwrap_or_else(|| crate::live::masked_identifier(jid));
                    let galley = ui.painter().layout_no_wrap(
                        name.clone(),
                        FontId::proportional(tokens::status::META_SIZE),
                        rgb(t.text_primary),
                    );
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(galley.size().x + 62.0, 34.0),
                        Sense::click(),
                    );
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(tokens::status::NAME_CHIP_RADIUS),
                        rgb(t.bg_search),
                    );
                    let photo = self.member_avatar_state(ui.ctx(), jid, &name);
                    crate::widgets::paint_person_avatar_state(
                        ui.painter(),
                        Pos2::new(rect.left() + 17.0, rect.center().y),
                        13.0,
                        &name,
                        (crate::live::jid_id(jid) & 0xff) as u8,
                        photo,
                    );
                    ui.painter().galley(
                        Pos2::new(rect.left() + 36.0, rect.center().y - galley.size().y / 2.0),
                        galley,
                        rgb(t.text_primary),
                    );
                    crate::icons::draw(
                        ui.painter(),
                        crate::icons::Icon::X,
                        Pos2::new(rect.right() - 14.0, rect.center().y),
                        12.0,
                        rgb(t.text_secondary),
                        rgb(t.bg_search),
                    );
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::Role::Button,
                            true,
                            format!("{}: {name}", crate::i18n::t("common.remove")),
                        )
                    });
                    if resp.has_focus() {
                        ui.painter().rect_stroke(
                            rect.shrink(0.75),
                            CornerRadius::same(tokens::status::NAME_CHIP_RADIUS),
                            egui::Stroke::new(1.5, rgb(t.accent)),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        remove = Some(jid.clone());
                    }
                }
            });
            if let Some(jid) = remove {
                self.panels.updates.privacy_picker_draft.retain(|j| j != &jid);
            }
        }
        child.add_space(10.0);
    }

    /// The picker footer: the selected count at the
    /// left, the green confirm FAB at the right.
    /// Returns the confirm click.
    fn composer_picker_footer(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        t: core::theme::Tokens,
        footer_h: f32,
    ) -> bool {
        let mut done = false;
        // The footer: the selected count at the left, the
        // green confirm FAB at the right.
        let footer = egui::Rect::from_min_max(
            Pos2::new(screen.left() + 20.0, screen.bottom() - footer_h),
            Pos2::new(screen.right() - 20.0, screen.bottom() - 16.0),
        );
        ui.painter().text(
            Pos2::new(footer.left(), footer.center().y),
            Align2::LEFT_CENTER,
            crate::i18n::tf(
                "updates.selected_count",
                "count",
                &self.panels.updates.privacy_picker_draft.len().to_string(),
            ),
            FontId::proportional(tokens::TEXT_BODY2),
            rgb(t.text_secondary),
        );
        let center = Pos2::new(footer.right() - 28.0, footer.center().y);
        let rect = egui::Rect::from_center_size(center, Vec2::splat(56.0));
        let resp =
            ui.interact(rect, egui::Id::unique("status_composer_picker_done"), Sense::click());
        ui.painter().circle_filled(center, 28.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            center,
            crate::icons::SIZE_CONTROL,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, crate::i18n::t("common.done"))
        });
        if resp.has_focus() {
            ui.painter().circle_stroke(center, 31.0, egui::Stroke::new(1.5, rgb(t.accent)));
        }
        let resp = resp.on_hover_text(crate::i18n::t("common.done"));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            done = true;
        }
        done
    }
}

impl App {
    /// The status viewer overlay: a full-screen dark stage in
    /// the media viewer's family. The header names the author
    /// over progress segments (one per status in the run), the
    /// stage presents the post (text on its own background, a
    /// photo fitted, a video through the shared video stage),
    /// and the bottom bar carries the run's actions: reply and
    /// quick reactions for someone else's status, delete for
    /// my own. Drawn from the shell.
    fn status_author_photo(
        &mut self,
        ctx: &egui::Context,
        viewer: &StatusViewer,
        status: &backend::LiveStatus,
    ) -> crate::widgets::AvatarPhoto {
        if viewer.mine {
            return crate::widgets::AvatarPhoto::Absent;
        }
        let name = status
            .author_name
            .clone()
            .unwrap_or_else(|| crate::live::fallback_person_label(&status.author_jid));
        self.member_avatar_state(ctx, &status.author_jid.clone(), &name)
    }

    pub(crate) fn draw_status_viewer(&mut self, ctx: &egui::Context) {
        // Snapshot the viewer state while open, like the other
        // popups: the exit animation outlives the state.
        if let Some(viewer) = &self.panels.updates.viewer {
            ctx.data_mut(|d| {
                d.insert_temp(egui::Id::unique("status_viewer_snap"), viewer.clone());
            });
        }
        let Some(p) =
            crate::anim::popup_phase(ctx, "status_viewer", self.panels.updates.viewer.is_some())
        else {
            return;
        };
        let exiting = self.panels.updates.viewer.is_none();
        let Some(viewer) =
            ctx.data(|d| d.get_temp::<StatusViewer>(egui::Id::unique("status_viewer_snap")))
        else {
            return;
        };
        let run = self.status_run(&viewer);
        if run.is_empty() {
            if !exiting {
                self.panels.updates.viewer = None;
            }
            return;
        }
        let index = viewer.index.min(run.len() - 1);
        let entry = run[index].clone();
        let status = entry.status.clone();
        // The shown own status's viewers, display-ready: the
        // session name for the JID when one is known, the
        // masked identifier otherwise (a feed row's discipline:
        // never the raw number).
        let status_viewers: Vec<(String, i64)> = if viewer.mine {
            self.panels
                .updates
                .status_viewers
                .get(&status.id)
                .map(|viewers| {
                    viewers
                        .iter()
                        .map(|(jid, at)| {
                            let name = self
                                .session
                                .live
                                .as_ref()
                                .and_then(|s| s.names_resolve(jid).map(str::to_owned))
                                .unwrap_or_else(|| crate::live::masked_identifier(jid));
                            (name, *at)
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        // The playback timer: the shown item advances on
        // its own once its length has played, like the
        // native viewer, and the segmented progress reads
        // the same elapsed value. The clock is the egui
        // frame clock, the one the rig drives. A pause (the
        // exit animation, a hold on the stage, the viewers
        // sheet, the header menu, the reply field) freezes
        // the elapsed reading and shifts the start forward
        // when it lifts, so a pause never eats the item's
        // time.
        let seconds = status_item_seconds(&status);
        let now_t = ctx.input(|i| i.time);
        let stage_held = ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::unique("status_viewer_stage_held")).unwrap_or(false)
        });
        let menu_open = ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::unique("status_viewer_menu_open")).unwrap_or(false)
        });
        let reply_focused = ctx.data(|d| {
            d.get_temp::<bool>(egui::Id::unique("status_viewer_reply_focus")).unwrap_or(false)
        });
        let paused = exiting || viewer.show_viewers || menu_open || reply_focused || stage_held;
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::unique("status_viewer_menu_open"), false);
        });
        let mut advance = false;
        let mut elapsed = 0.0f64;
        if let Some(live_viewer) = &mut self.panels.updates.viewer {
            if live_viewer.started_at.is_none() {
                live_viewer.started_at = Some(now_t);
            }
            if paused && live_viewer.held_since.is_none() {
                live_viewer.held_since = Some(now_t);
            }
            if !paused {
                if let Some(since) = live_viewer.held_since.take() {
                    let started = live_viewer.started_at.unwrap_or(now_t);
                    live_viewer.started_at = Some(started + (now_t - since).max(0.0));
                }
            }
            let started = live_viewer.started_at.unwrap_or(now_t);
            let end = live_viewer.held_since.unwrap_or(now_t);
            elapsed = (end - started).max(0.0);
            if !paused && elapsed >= seconds {
                advance = true;
            }
        }
        // The playing item wakes the loop on the progress
        // cadence: the segment fill moves with the timer
        // instead of freezing until the advance, and the wake
        // never lands past the item's end, so the advance
        // frame itself still arrives on time (without a wake
        // there the next item never paints and its timer
        // never starts). A pause asks for nothing: the pause
        // lift itself schedules the next frame.
        if !paused {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(status_wake_secs(
                elapsed, seconds,
            )));
        }
        let vid = crate::live::message_id(crate::live::STATUS_BROADCAST_JID, &status.id);
        let media = match &status.kind {
            backend::LiveMessageKind::Media { media, seconds, .. } => Some((*media, *seconds)),
            _ => None,
        };
        // Opening an item is what starts its media fetch, once
        // per item: a photo's bytes (or its local copy for an
        // own post), a video's route dispatch.
        if !exiting {
            if !viewer.mine {
                // The first open marks the status viewed and,
                // when read receipts are on, sends the view
                // receipt (see `mark_status_viewed`).
                self.mark_status_viewed(&status);
            }
            match media {
                Some((backend::MediaKind::Photo, _)) => {
                    if viewer.dispatched.as_deref() != Some(status.id.as_str()) {
                        if let Some(bytes) = &entry.local_bytes {
                            if !self.media.textures.contains_key(&vid) {
                                if let Some(tex) = crate::media::decode_photo(ctx, bytes) {
                                    self.media.textures.insert(vid, tex);
                                }
                            }
                        } else {
                            if !self.media.textures.contains_key(&vid) {
                                if let Some(thumb) = &status.photo_thumbnail {
                                    if let Some(tex) = crate::media::decode_photo(ctx, thumb) {
                                        self.media.textures.insert(vid, tex);
                                    }
                                }
                            }
                            self.ensure_status_photo_fetch(&status);
                        }
                        if let Some(live_viewer) = &mut self.panels.updates.viewer {
                            live_viewer.dispatched = Some(status.id.clone());
                        }
                    }
                }
                Some((backend::MediaKind::Video, seconds)) => match self.video_play_route(vid) {
                    crate::media::VideoPlayRoute::Idle => {
                        self.ensure_status_video_fetch(&entry);
                    }
                    crate::media::VideoPlayRoute::Ready => {
                        self.start_video_player(vid, seconds);
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        let screen = ctx.content_rect();
        let stage_w = (screen.width() - 32.0).clamp(200.0, 430.0);
        let stage_x = screen.center().x - stage_w / 2.0;
        // The footer is one row tall in both runs: the
        // reply pill with its reaction affordance on a feed
        // run, the viewers row on my own run. The viewers
        // list itself lives in a bottom sheet over the
        // stage, never inside this row.
        let bottom_h = 64.0;
        let header_rect = egui::Rect::from_min_size(
            Pos2::new(stage_x, screen.top() + 10.0),
            Vec2::new(stage_w, 62.0),
        );
        let stage_rect = egui::Rect::from_min_max(
            Pos2::new(stage_x, header_rect.bottom() + 8.0),
            Pos2::new(stage_x + stage_w, screen.bottom() - bottom_h - 10.0),
        );

        let author_photo = self.status_author_photo(ctx, &viewer, &status);
        let mut close = false;
        let mut step: i32 = 0;
        let mut retry_photo = false;
        // Escape peels one layer: the viewers sheet first,
        // then the reply field's focus (the field itself
        // surrenders it), then the viewer. The arrow keys
        // step the run only while nothing else owns them:
        // typing a reply moves its caret, and the viewers
        // sheet reads over a paused run.
        if !exiting && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if viewer.show_viewers {
                if let Some(live_viewer) = &mut self.panels.updates.viewer {
                    live_viewer.show_viewers = false;
                }
            } else if !reply_focused {
                close = true;
            }
        }
        if !exiting && !reply_focused && !viewer.show_viewers {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                step = -1;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                step = 1;
            }
        }
        egui::Area::new(egui::Id::unique("status_viewer"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                let painter = ui.painter().clone();
                painter.rect_filled(screen, 0.0, tokens::status::stage_scrim(p));
                // Progress segments: one per status in the
                // run. Played segments read full, the shown
                // segment fills with the timer's elapsed
                // share, later segments stay on the track.
                let seg_gap = 4.0;
                let seg_w = (stage_w - seg_gap * (run.len() as f32 - 1.0).max(0.0))
                    / run.len().max(1) as f32;
                let track = tokens::status::SEGMENT_TRACK;
                for i in 0..run.len() {
                    let seg = egui::Rect::from_min_size(
                        Pos2::new(stage_x + i as f32 * (seg_w + seg_gap), screen.top() + 10.0),
                        Vec2::new(seg_w, 3.0),
                    );
                    painter.rect_filled(seg, CornerRadius::same(tokens::RADIUS_HAIRLINE), track);
                    let frac = if i < index {
                        1.0
                    } else if i == index {
                        status_progress(elapsed, seconds)
                    } else {
                        0.0
                    };
                    if frac > 0.0 {
                        let filled = egui::Rect::from_min_size(
                            seg.min,
                            Vec2::new(seg.width() * frac, seg.height()),
                        );
                        painter.rect_filled(
                            filled,
                            CornerRadius::same(tokens::RADIUS_HAIRLINE),
                            crate::shell::VIEWER_TEXT,
                        );
                    }
                }
                // Header: the author's avatar and name, the
                // post's age, and the close control.
                let avatar_center =
                    Pos2::new(header_rect.left() + 20.0, header_rect.center().y + 4.0);
                let name = if viewer.mine {
                    crate::i18n::t("updates.my_status")
                } else {
                    status
                        .author_name
                        .clone()
                        .unwrap_or_else(|| crate::live::fallback_person_label(&status.author_jid))
                };
                if viewer.mine {
                    crate::profile::paint_my_avatar_disc(
                        &painter,
                        avatar_center,
                        18.0,
                        &self.panels.my_profile,
                        self.tokens(),
                    );
                } else {
                    crate::widgets::paint_person_avatar_state(
                        &painter,
                        avatar_center,
                        18.0,
                        &name,
                        (crate::live::jid_id(&status.author_jid) & 0xff) as u8,
                        author_photo,
                    );
                }
                painter.text(
                    Pos2::new(header_rect.left() + 48.0, header_rect.center().y - 4.0),
                    Align2::LEFT_CENTER,
                    name,
                    crate::theme::medium(tokens::TEXT_BODY),
                    crate::shell::VIEWER_TEXT,
                );
                painter.text(
                    Pos2::new(header_rect.left() + 48.0, header_rect.center().y + 14.0),
                    Align2::LEFT_CENTER,
                    status_age_label(self.status_now(), status.timestamp),
                    FontId::proportional(tokens::status::META_SIZE),
                    crate::shell::VIEWER_TEXT_SECONDARY,
                );
                // The header's controls (the kebab and the
                // close) are real widgets in their own area
                // below, so the kebab can carry its menu.

                // Stepping is the native viewer's invisible
                // tap zones: the stage's left third steps
                // back, the rest steps forward, and nothing
                // is painted for either. A press-and-hold on
                // the stage pauses the timer while it lasts.
                // This interact runs before the stage's own
                // painting so a failed photo's tap-to-retry
                // interact, registered during the painting,
                // keeps the click in that state.
                let photo_failed =
                    self.media.photo_fetch.get(&vid).is_some_and(|s| *s == PhotoFetchState::Failed);
                let stage_resp = ui.interact(
                    stage_rect,
                    egui::Id::unique("status_viewer_stage"),
                    Sense::click_and_drag(),
                );
                let held = stage_resp.is_pointer_button_down_on();
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::unique("status_viewer_stage_held"), held);
                });
                if stage_resp.clicked() && !exiting && !photo_failed && !viewer.show_viewers {
                    if let Some(pos) = stage_resp.interact_pointer_pos() {
                        step = if pos.x < stage_rect.left() + stage_rect.width() / 3.0 {
                            -1
                        } else {
                            1
                        };
                    }
                }

                // The stage itself, per kind.
                match &status.kind {
                    backend::LiveMessageKind::Text => {
                        let fill = status
                            .background_argb
                            .map(argb_color)
                            .unwrap_or_else(|| rgb(self.tokens().accent));
                        painter.rect_filled(
                            stage_rect,
                            CornerRadius::same(self.tokens().radius.small),
                            fill,
                        );
                        let mut slot = ui.new_child(
                            egui::UiBuilder::new().max_rect(stage_rect.shrink(24.0)).layout(
                                egui::Layout::centered_and_justified(egui::Direction::TopDown),
                            ),
                        );
                        slot.label(
                            RichText::new(&status.body)
                                .font(crate::theme::semibold(tokens::status::STAGE_TEXT_SIZE))
                                .color(egui::Color32::WHITE),
                        );
                    }
                    backend::LiveMessageKind::Media { media: kind, caption, seconds, .. } => {
                        match kind {
                            backend::MediaKind::Photo => {
                                self.paint_status_photo(ui, stage_rect, vid);
                                if self
                                    .media
                                    .photo_fetch
                                    .get(&vid)
                                    .is_some_and(|s| *s == PhotoFetchState::Failed)
                                {
                                    let resp = ui.interact(
                                        stage_rect,
                                        egui::Id::unique("status_photo_retry"),
                                        Sense::click(),
                                    );
                                    if resp.clicked() && !exiting {
                                        retry_photo = true;
                                    }
                                }
                            }
                            backend::MediaKind::Video => {
                                let route = self.video_play_route(vid);
                                let (_, retry) = self.paint_video_stage(
                                    ui, stage_rect, vid, false, *seconds, exiting, route, false,
                                );
                                if retry && !exiting {
                                    self.retry_status_video_fetch(&entry);
                                }
                            }
                            _ => {
                                self.paint_status_label(ui, stage_rect, &status);
                            }
                        }
                        if !caption.trim().is_empty() {
                            // The caption rests on a dark band
                            // across the stage foot, wrapped and
                            // centred like the native viewer, so
                            // it stays readable over a bright
                            // photo instead of ellipsizing to one
                            // line over the image itself.
                            let mut job = egui::text::LayoutJob {
                                halign: egui::Align::Center,
                                wrap: egui::text::TextWrapping {
                                    max_width: stage_w - 32.0,
                                    max_rows: 3,
                                    ..Default::default()
                                },
                                ..Default::default()
                            };
                            job.append(
                                caption.trim(),
                                0.0,
                                egui::text::TextFormat {
                                    font_id: FontId::proportional(tokens::TEXT_LABEL),
                                    color: crate::shell::VIEWER_TEXT,
                                    ..Default::default()
                                },
                            );
                            let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
                            let band_h = galley.size().y + 20.0;
                            let band = egui::Rect::from_min_max(
                                Pos2::new(stage_rect.left(), stage_rect.bottom() - band_h),
                                stage_rect.max,
                            );
                            let radius = self.tokens().radius.small;
                            painter.rect_filled(
                                band,
                                CornerRadius { nw: 0, ne: 0, sw: radius, se: radius },
                                tokens::status::CAPTION_FILL,
                            );
                            painter.galley(
                                Pos2::new(
                                    stage_rect.center().x - galley.size().x / 2.0,
                                    band.center().y - galley.size().y / 2.0,
                                ),
                                galley,
                                crate::shell::VIEWER_TEXT,
                            );
                        }
                    }
                    _ => {
                        self.paint_status_label(ui, stage_rect, &status);
                    }
                }
            });

        // The header's controls: the kebab with the run's
        // real actions and the close, as real widgets in
        // their own area over the backdrop. The kebab's
        // actions are the ones a backend path exists for:
        // mute or unmute the author on a feed run, delete
        // the status on my own run. There is no status
        // forward or share command in the backend, so the
        // menu invents none.
        let mut ask_delete = false;
        let mut toggle_mute = false;
        let author_muted = self.panels.updates.status_muted.contains(&status.author_jid);
        egui::Area::new(egui::Id::unique("status_viewer_header_actions"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(header_rect.right() - 84.0, header_rect.center().y - 16.0))
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                ui.add_enabled_ui(!exiting, |ui| {
                    ui.horizontal(|ui| {
                        let t = self.tokens();
                        let white = tokens::status::VIEWER_GLYPH;
                        let kebab = crate::widgets::icon_button_on(
                            ui,
                            t,
                            crate::icons::Icon::MoreVert,
                            32.0,
                            &crate::i18n::t("updates.viewer_menu"),
                            Some(white),
                            tokens::status::VIEWER_MENU_FILL,
                            tokens::status::VIEWER_MENU_HOVER,
                        );
                        crate::widgets::stock_menu_popup(
                            &kebab,
                            t,
                            Some(220.0),
                            crate::widgets::StockMenuFrame::Menu,
                            |ui| {
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(
                                        egui::Id::unique("status_viewer_menu_open"),
                                        true,
                                    );
                                });
                                if viewer.mine {
                                    if crate::widgets::menu_item_icon(
                                        ui,
                                        t,
                                        Some(crate::icons::Icon::Delete),
                                        &crate::i18n::t("updates.delete"),
                                        None,
                                    )
                                    .clicked()
                                    {
                                        ask_delete = true;
                                        ui.close();
                                    }
                                } else {
                                    let label = if author_muted {
                                        crate::i18n::t("updates.unmute")
                                    } else {
                                        crate::i18n::t("updates.mute")
                                    };
                                    if crate::widgets::menu_item_icon(
                                        ui,
                                        t,
                                        Some(crate::icons::Icon::BellOff),
                                        &label,
                                        None,
                                    )
                                    .clicked()
                                    {
                                        toggle_mute = true;
                                        ui.close();
                                    }
                                }
                            },
                        );
                        if crate::widgets::icon_button_on(
                            ui,
                            t,
                            crate::icons::Icon::X,
                            32.0,
                            &crate::i18n::t("common.close"),
                            Some(white),
                            tokens::status::VIEWER_MENU_FILL,
                            tokens::status::VIEWER_MENU_HOVER,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    });
                });
            });

        // The bottom bar: the run's actions, as real widgets
        // in their own area over the stage.
        let mut send_reply = false;
        let mut react: Option<String> = None;
        let mut toggle_viewers = false;
        egui::Area::new(egui::Id::unique("status_viewer_bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(stage_x, screen.bottom() - bottom_h - 4.0))
            .show(ctx, |ui| {
                if p < 0.999 {
                    ui.set_opacity(p);
                }
                ui.set_width(stage_w);
                ui.add_enabled_ui(!exiting, |ui| {
                    if let Some(error) = &viewer.error {
                        ui.label(
                            RichText::new(error.clone())
                                .size(tokens::TEXT_LABEL)
                                .color(rgb(self.tokens().danger)),
                        );
                        ui.add_space(SP_1);
                    }
                    if viewer.mine {
                        // The viewers row: who has seen this
                        // status, from the read receipts the
                        // broadcast addresses back to the
                        // author. The row opens the viewers
                        // bottom sheet; with no views yet it is
                        // the honest empty line and inert.
                        if viewer.deleting {
                            crate::widgets::loading_row(
                                ui,
                                &crate::i18n::t("updates.deleting"),
                                14.0,
                                self.tokens().text_secondary,
                            );
                        } else if status_viewers.is_empty() {
                            ui.label(
                                RichText::new(crate::i18n::t("updates.no_viewers"))
                                    .size(tokens::TEXT_LABEL)
                                    .color(crate::shell::VIEWER_TEXT_SECONDARY),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                let (rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                                crate::icons::draw(
                                    ui.painter(),
                                    crate::icons::Icon::Eye,
                                    rect.center(),
                                    16.0,
                                    crate::shell::VIEWER_TEXT,
                                    egui::Color32::TRANSPARENT,
                                );
                                let header = format!(
                                    "{}  {}",
                                    crate::i18n::t("updates.viewed_by"),
                                    status_viewers.len()
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(header)
                                                .size(tokens::status::META_SIZE)
                                                .color(crate::shell::VIEWER_TEXT),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    toggle_viewers = true;
                                }
                            });
                        }
                    } else {
                        // The native footer: one reply pill
                        // and one reaction affordance, resting
                        // on the backdrop with no card and no
                        // emoji strip. The heart is the
                        // reaction: a tap files the heart
                        // reaction on the real reaction path,
                        // a second tap takes it back.
                        ui.horizontal(|ui| {
                            let t = self.tokens();
                            let heart_active = status
                                .my_reaction
                                .as_deref()
                                .is_some_and(|e| e.starts_with('\u{2764}'));
                            let has_draft = self
                                .panels
                                .updates
                                .viewer
                                .as_ref()
                                .is_some_and(|v| !v.reply.trim().is_empty());
                            let field_w =
                                (stage_w - 52.0 - if has_draft { 40.0 } else { 0.0 }).max(80.0);
                            let mut focused = false;
                            if let Some(live_viewer) = &mut self.panels.updates.viewer {
                                let resp = crate::widgets::text_field(
                                    ui,
                                    t,
                                    &mut live_viewer.reply,
                                    &crate::i18n::t("updates.reply_hint"),
                                    field_w,
                                );
                                focused = resp.has_focus();
                            }
                            ui.ctx().data_mut(|d| {
                                d.insert_temp(
                                    egui::Id::unique("status_viewer_reply_focus"),
                                    focused,
                                );
                            });
                            let heart_fg = if heart_active {
                                Some(self.tokens().danger)
                            } else {
                                Some(tokens::status::VIEWER_GLYPH)
                            };
                            if crate::widgets::icon_button_on(
                                ui,
                                t,
                                crate::icons::Icon::Heart,
                                36.0,
                                &crate::i18n::t("updates.react"),
                                heart_fg,
                                tokens::status::VIEWER_MENU_FILL,
                                tokens::status::VIEWER_MENU_HOVER,
                            )
                            .clicked()
                            {
                                react = Some("\u{2764}\u{fe0f}".to_owned());
                            }
                            if has_draft
                                && crate::widgets::icon_button(
                                    ui,
                                    t,
                                    crate::icons::Icon::Send,
                                    30.0,
                                    &crate::i18n::t("updates.reply_send"),
                                    None,
                                )
                                .clicked()
                            {
                                send_reply = true;
                            }
                        });
                    }
                });
            });

        // The viewers bottom sheet (my runs only): the
        // full recorded list, uncapped, in its own surface
        // over the stage, opened from the footer's viewers
        // row and closed from its own header.
        if viewer.mine && viewer.show_viewers && !exiting {
            egui::Area::new(egui::Id::unique("status_viewer_sheet"))
                .order(egui::Order::Foreground)
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -8.0))
                .show(ctx, |ui| {
                    if p < 0.999 {
                        ui.set_opacity(p);
                    }
                    let frame = egui::Frame::new()
                        .fill(tokens::status::VIEWERS_SHEET_FILL)
                        .corner_radius(CornerRadius::same(self.tokens().radius.panel))
                        .inner_margin(Margin::symmetric(16, 12));
                    let _ = frame.show(ui, |ui| {
                        ui.set_width(stage_w - 32.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  {}",
                                    crate::i18n::t("updates.viewed_by"),
                                    status_viewers.len()
                                ))
                                .size(tokens::TEXT_BODY2)
                                .color(crate::shell::VIEWER_TEXT),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if crate::widgets::icon_button_on(
                                        ui,
                                        self.tokens(),
                                        crate::icons::Icon::X,
                                        28.0,
                                        &crate::i18n::t("common.close"),
                                        Some(tokens::status::VIEWER_GLYPH),
                                        tokens::status::VIEWER_MENU_FILL,
                                        tokens::status::VIEWER_MENU_HOVER,
                                    )
                                    .clicked()
                                    {
                                        toggle_viewers = true;
                                    }
                                },
                            );
                        });
                        if !status.reactions.is_empty() {
                            let summary = status
                                .reactions
                                .iter()
                                .map(|(emoji, count)| format!("{emoji} {count}"))
                                .collect::<Vec<_>>()
                                .join("   ");
                            ui.label(
                                RichText::new(summary)
                                    .size(tokens::TEXT_LABEL)
                                    .color(crate::shell::VIEWER_TEXT_SECONDARY),
                            );
                        }
                        ui.add_space(SP_1);
                        egui::ScrollArea::vertical()
                            .max_height(260.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for (name, at) in status_viewers.iter() {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(name)
                                                .size(tokens::status::META_SIZE)
                                                .color(crate::shell::VIEWER_TEXT),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(crate::live::fmt_time(*at))
                                                        .size(tokens::TEXT_LABEL)
                                                        .color(crate::shell::VIEWER_TEXT_SECONDARY),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(2.0);
                                }
                            });
                    });
                });
        }

        // Settle the frame's actions against the live state.
        if retry_photo {
            self.media.photo_fetch.remove(&vid);
            if let Some(live_viewer) = &mut self.panels.updates.viewer {
                live_viewer.dispatched = None;
            }
        }
        if send_reply {
            self.send_status_reply();
        }
        if let Some(emoji) = react {
            self.react_to_status(&status, &emoji);
        }
        if ask_delete {
            self.shell.ui_confirm =
                Some(crate::state::UiConfirm::DeleteStatus { message_id: status.id.clone() });
        }
        if toggle_viewers {
            if let Some(live_viewer) = &mut self.panels.updates.viewer {
                live_viewer.show_viewers = !live_viewer.show_viewers;
            }
        }
        if toggle_mute {
            self.set_status_muted(&status.author_jid, !author_muted);
        }
        if advance && step == 0 {
            // The timer played the item out: the next item
            // takes over, or the run ends and the viewer
            // closes, like the native viewer walking off
            // the end of a run.
            if index + 1 < run.len() {
                step = 1;
            } else {
                close = true;
            }
        }
        if step != 0 {
            if let Some(live_viewer) = &mut self.panels.updates.viewer {
                let (next, restart) = viewer_step_target(index, run.len(), step);
                if restart {
                    live_viewer.error = None;
                    live_viewer.started_at = None;
                    live_viewer.held_since = None;
                } else if next != live_viewer.index {
                    live_viewer.index = next;
                    live_viewer.dispatched = None;
                    live_viewer.error = None;
                    live_viewer.show_viewers = false;
                    live_viewer.started_at = None;
                    live_viewer.held_since = None;
                }
            }
        }
        if close {
            // A status video's player goes with the viewer,
            // like the photo viewer's close stops its player.
            if self.media.video_player.as_ref().is_some_and(|pl| pl.key == vid) {
                self.media.video_player = None;
            }
            self.panels.updates.viewer = None;
        }
    }

    /// Paints a photo status's stage: the photo fitted to the
    /// stage once its bytes are here, a loading block while
    /// they travel, and the honest failure line when they could not
    /// be fetched (clicking the stage retries).
    fn paint_status_photo(&mut self, ui: &mut egui::Ui, stage_rect: egui::Rect, vid: u64) {
        let painter = ui.painter().clone();
        if let Some(tex) = self.media.textures.get(&vid) {
            let aspect = tex.aspect_ratio();
            let size = if aspect.is_finite() && aspect > 0.05 {
                let w = stage_rect.width().min(stage_rect.height() * aspect);
                Vec2::new(w, w / aspect)
            } else {
                stage_rect.size()
            };
            let rect = egui::Rect::from_center_size(stage_rect.center(), size);
            crate::widgets::paint_rounded_image(
                &painter,
                tex.id(),
                rect,
                egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                CornerRadius::same(self.tokens().radius.small),
                egui::Color32::WHITE,
            );
            return;
        }
        painter.rect_filled(
            stage_rect,
            CornerRadius::same(self.tokens().radius.small),
            tokens::status::STAGE_FILL,
        );
        match self.media.photo_fetch.get(&vid) {
            Some(PhotoFetchState::Failed) => {
                painter.text(
                    stage_rect.center(),
                    Align2::CENTER_CENTER,
                    crate::i18n::t("updates.photo_failed"),
                    FontId::proportional(tokens::TEXT_LABEL),
                    crate::shell::VIEWER_TEXT_SECONDARY,
                );
            }
            _ => {
                let t = self.tokens();
                crate::widgets::paint_loading_block(
                    &painter,
                    stage_rect,
                    tokens::RADIUS_SMALL,
                    t,
                    (vid % 10) as usize,
                );
            }
        }
    }

    /// Paints a status kind the viewer cannot present as
    /// media (a voice status, an unsupported payload): the
    /// typed kind label it carries, centered, never a
    /// fabricated player.
    fn paint_status_label(
        &mut self,
        ui: &mut egui::Ui,
        stage_rect: egui::Rect,
        status: &backend::LiveStatus,
    ) {
        let painter = ui.painter().clone();
        painter.rect_filled(
            stage_rect,
            CornerRadius::same(self.tokens().radius.small),
            tokens::status::STAGE_FILL,
        );
        painter.text(
            stage_rect.center(),
            Align2::CENTER_CENTER,
            status_preview(status),
            crate::theme::medium(tokens::status::PREVIEW_SIZE),
            crate::shell::VIEWER_TEXT,
        );
    }
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;

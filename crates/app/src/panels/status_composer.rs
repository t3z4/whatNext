//! The full-screen status composer, in the WA Web shape:
//! a coloured stage for a text status (close at top left;
//! emoji, Aa font and palette at top right; the centred
//! "Type a status" field; the audience pill bottom left;
//! the green send FAB bottom right), the same stage in
//! black for a staged photo or video with its caption pill,
//! the emoji picker sheet (search plus category tabs), the
//! Status privacy sheet the audience pill opens (radio
//! audiences plus the Instagram story toggle), and that
//! sheet's contact picker (selected chips, checkbox rows,
//! footer with the green confirm FAB). Every control is
//! wired: palette and Aa ride the post command, emoji
//! insert into the draft, the audience writes the account
//! status-privacy record through the same setters the
//! panel page uses, and send posts through
//! `App::post_my_status`.

use crate::state::App;
use crate::theme::rgb;
use crate::tokens;
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, RichText, Sense, Vec2};

/// The text stage palette, in cycle order: the house green
/// first (the colour a text status wore before the palette
/// existed), then the WA Web family.
pub(crate) const COMPOSER_BG_ARGB: [u32; 8] = [
    0xFF00_A884, 0xFF02_7EB5, 0xFF8E_24AA, 0xFFE6_5100, 0xFFC2_185B, 0xFFB7_1C1C, 0xFF00_695C,
    0xFF37_474F,
];

/// The Aa cycle's protocol font values (extended-text
/// FontType numbering): system, system bold, script,
/// courier bold.
pub(crate) const COMPOSER_FONTS: [u8; 4] = [0, 3, 2, 7];

/// The ARGB word one palette index posts with.
pub(crate) fn composer_bg_argb(index: usize) -> u32 {
    COMPOSER_BG_ARGB[index % COMPOSER_BG_ARGB.len()]
}

/// The protocol font value one Aa index posts with.
pub(crate) fn composer_font_value(index: usize) -> u8 {
    COMPOSER_FONTS[index % COMPOSER_FONTS.len()]
}

/// The stage font one Aa index previews with: the bundled
/// families nearest the protocol fonts (bold, oblique for
/// the script, monospace for the courier).
fn composer_font_id(index: usize, size: f32) -> FontId {
    match composer_font_value(index) {
        3 => crate::theme::semibold(size),
        2 => FontId::new(size, egui::FontFamily::Name("oblique".into())),
        7 => FontId::monospace(size),
        _ => FontId::proportional(size),
    }
}

fn argb_color(argb: u32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((argb >> 16) & 0xff) as u8,
        ((argb >> 8) & 0xff) as u8,
        (argb & 0xff) as u8,
    )
}

/// One white stage icon button: a 44 pt hit disc, a soft
/// white hover wash, the glyph centred. Returns the click.
fn stage_icon_button(
    ui: &mut egui::Ui,
    id: &str,
    center: Pos2,
    icon: crate::icons::Icon,
    label: &str,
) -> bool {
    let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
    let resp = ui.interact(rect, egui::Id::unique(("status_composer_btn", id)), Sense::click());
    if resp.hovered() {
        ui.painter().circle_filled(
            center,
            20.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36),
        );
    }
    crate::icons::draw(
        ui.painter(),
        icon,
        center,
        crate::icons::SIZE_CONTROL,
        egui::Color32::WHITE,
        egui::Color32::TRANSPARENT,
    );
    resp.on_hover_text(label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The audience pill's label: the mode's own name, with the
/// list size for a list audience.
fn audience_pill_label(mode: &str, count: usize) -> String {
    match mode {
        "except" => format!("{} ({count})", crate::i18n::t("privacy.status_except")),
        "share_with" => format!("{} ({count})", crate::i18n::t("privacy.status_share_with")),
        "close_friends" => crate::i18n::t("privacy.status_close_friends"),
        _ => crate::i18n::t("privacy.status_contacts"),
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
                    argb_color(composer_bg_argb(self.panels.updates.composer_bg))
                };
                painter.rect_filled(screen, 0.0, stage);
                if media {
                    self.composer_media_stage(ui, screen);
                }
                ui.add_enabled_ui(!exiting && !self.panels.updates.posting, |ui| {
                    // Top bar: close left; emoji, Aa and the
                    // palette right (Aa and palette are the
                    // text stage's tools).
                    if stage_icon_button(
                        ui,
                        "close",
                        Pos2::new(screen.left() + 32.0, screen.top() + 32.0),
                        crate::icons::Icon::X,
                        &crate::i18n::t("common.close"),
                    ) {
                        close = true;
                    }
                    let mut tool_x = screen.right() - 32.0;
                    if !media {
                        // The palette: a disc wearing the next
                        // colour, ringed white.
                        let center = Pos2::new(tool_x, screen.top() + 32.0);
                        let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
                        let resp = ui.interact(
                            rect,
                            egui::Id::unique("status_composer_palette"),
                            Sense::click(),
                        );
                        let next = composer_bg_argb(self.panels.updates.composer_bg + 1);
                        painter.circle_filled(center, 13.0, argb_color(next));
                        painter.circle_stroke(
                            center,
                            13.0,
                            egui::Stroke::new(2.0, egui::Color32::WHITE),
                        );
                        resp.on_hover_text(crate::i18n::t("updates.background_color"));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.panels.updates.composer_bg =
                                (self.panels.updates.composer_bg + 1) % COMPOSER_BG_ARGB.len();
                        }
                        tool_x -= 52.0;
                        // The Aa font cycle.
                        let center = Pos2::new(tool_x, screen.top() + 32.0);
                        let rect = egui::Rect::from_center_size(center, Vec2::splat(44.0));
                        let resp = ui.interact(
                            rect,
                            egui::Id::unique("status_composer_font"),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            painter.circle_filled(
                                center,
                                20.0,
                                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                            );
                        }
                        painter.text(
                            center,
                            Align2::CENTER_CENTER,
                            "Aa",
                            composer_font_id(self.panels.updates.composer_font, 19.0),
                            egui::Color32::WHITE,
                        );
                        resp.on_hover_text(crate::i18n::t("updates.font_style"));
                        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            self.panels.updates.composer_font =
                                (self.panels.updates.composer_font + 1) % COMPOSER_FONTS.len();
                        }
                        tool_x -= 52.0;
                    }
                    if stage_icon_button(
                        ui,
                        "emoji",
                        Pos2::new(tool_x, screen.top() + 32.0),
                        crate::icons::Icon::Smile,
                        &crate::i18n::t("updates.emoji"),
                    ) {
                        self.panels.updates.composer_emoji_open =
                            !self.panels.updates.composer_emoji_open;
                    }
                    if media {
                        self.composer_caption(ui, screen);
                    } else {
                        self.composer_text_field(ui, screen);
                    }
                    self.composer_bottom_bar(ui, screen, &mut post);
                    if let Some(error) = self.panels.updates.error.clone() {
                        let galley = painter.layout_no_wrap(
                            error,
                            FontId::proportional(tokens::TEXT_LABEL),
                            egui::Color32::WHITE,
                        );
                        let rect = egui::Rect::from_center_size(
                            Pos2::new(screen.center().x, screen.bottom() - 96.0),
                            Vec2::new(galley.size().x + 28.0, 34.0),
                        );
                        painter.rect_filled(
                            rect,
                            CornerRadius::same(17),
                            egui::Color32::from_black_alpha(170),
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
            painter.circle_filled(
                screen.center(),
                34.0,
                egui::Color32::from_black_alpha(140),
            );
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
        let font = composer_font_id(self.panels.updates.composer_font, 32.0);
        let edit = egui::TextEdit::multiline(&mut self.panels.updates.draft)
            .id(egui::Id::unique("status_composer_text"))
            .frame(egui::Frame::NONE)
            .font(font)
            .text_color(egui::Color32::WHITE)
            .hint_text(
                RichText::new(crate::i18n::t("updates.composer_hint"))
                    .font(composer_font_id(self.panels.updates.composer_font, 32.0))
                    .color(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 200)),
            )
            .horizontal_align(egui::Align::Center)
            .desired_width(width)
            .desired_rows(4);
        ui.put(rect, edit);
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
            CornerRadius::same(23),
            egui::Color32::from_black_alpha(150),
        );
        let inner = rect.shrink2(Vec2::new(20.0, 10.0));
        let edit = egui::TextEdit::singleline(&mut self.panels.updates.draft)
            .id(egui::Id::unique("status_composer_caption"))
            .frame(egui::Frame::NONE)
            .font(FontId::proportional(15.0))
            .text_color(egui::Color32::WHITE)
            .hint_text(
                RichText::new(crate::i18n::t("updates.caption_hint"))
                    .color(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 170)),
            )
            .horizontal_align(egui::Align::Center)
            .desired_width(inner.width());
        ui.put(inner, edit);
        // The staged file's chip: name and remove, under the
        // top bar at the left.
        let mut unstage = false;
        if let Some(staged) = self.panels.updates.staged.as_ref() {
            let label = format!(
                "{} · {}",
                staged.name,
                crate::shell::video_size(staged.data.len() as u64)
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
                CornerRadius::same(16),
                egui::Color32::from_black_alpha(150),
            );
            ui.painter().galley(
                Pos2::new(chip.left() + 14.0, chip.center().y - galley.size().y / 2.0),
                galley,
                egui::Color32::WHITE,
            );
            if stage_icon_button(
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
        let label = audience_pill_label(
            &self.panels.updates.status_privacy_mode,
            self.panels.updates.status_privacy_list.len(),
        );
        let galley = ui.painter().layout_no_wrap(
            label,
            FontId::proportional(14.0),
            egui::Color32::WHITE,
        );
        let pill = egui::Rect::from_min_size(
            Pos2::new(screen.left() + 20.0, screen.bottom() - 64.0),
            Vec2::new(galley.size().x + 64.0, 40.0),
        );
        let resp = ui.interact(
            pill,
            egui::Id::unique("status_composer_audience"),
            Sense::click(),
        );
        let wash = if resp.hovered() { 190 } else { 150 };
        ui.painter().rect_filled(
            pill,
            CornerRadius::same(20),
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
        resp.on_hover_text(crate::i18n::t("updates.audience"));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.panels.updates.composer_privacy_open = true;
            self.panels.updates.composer_emoji_open = false;
        }
        // The send FAB.
        let ready = self.panels.updates.staged.is_some()
            || !self.panels.updates.draft.trim().is_empty();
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
        resp.on_hover_text(crate::i18n::t("updates.send_status"));
        if ready && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *post = true;
        }
    }

    /// The emoji picker sheet: a bottom panel with the
    /// search field, the category tabs and the grid. A pick
    /// appends to the draft (text or caption) and joins the
    /// shared recents.
    fn composer_emoji_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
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
            &mut self.panels.updates.composer_emoji_query,
        );
        child.add_space(8.0);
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
                    FontId::proportional(19.0),
                    rgb(t.text_primary),
                );
                if idx == tab {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            Pos2::new(rect.left() + 6.0, rect.bottom() - 3.0),
                            Vec2::new(rect.width() - 12.0, 3.0),
                        ),
                        CornerRadius::same(2),
                        rgb(t.accent),
                    );
                }
                resp.on_hover_text(crate::i18n::t(group.label_key));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.panels.updates.composer_emoji_tab = idx;
                }
            }
        });
        child.add_space(4.0);
        let query = self.panels.updates.composer_emoji_query.trim().to_lowercase();
        let recents = self.conversation.picker.emoji_recents.clone();
        crate::widgets::show_scroll_area(
            &mut child,
            "status_composer_emoji_grid",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                    if query.is_empty() && tab == 0 {
                        for emoji in recents.iter().take(crate::rich_ui::emoji::RECENT_CAP) {
                            if emoji_cell(ui, emoji) {
                                picked = Some(emoji.clone());
                            }
                        }
                    }
                    for (idx, group) in crate::rich_ui::emoji::GROUPS.iter().enumerate() {
                        if query.is_empty() && idx != tab {
                            continue;
                        }
                        for entry in group.emoji {
                            if !query.is_empty()
                                && !crate::rich_ui::emoji::matches(entry, &query)
                            {
                                continue;
                            }
                            if emoji_cell(ui, entry.0) {
                                picked = Some(entry.0.to_owned());
                            }
                        }
                    }
                });
            },
        );
        if let Some(emoji) = picked {
            crate::rich_ui::emoji::note_used(
                &mut self.conversation.picker.emoji_recents,
                &emoji,
            );
            self.panels.updates.draft.push_str(&emoji);
        }
    }

    /// The Status privacy sheet over the composer: the radio
    /// audiences (contacts, except, only share with, close
    /// friends) with their Edit sublines, then the
    /// cross-post section with the Instagram story toggle.
    /// Writes go through the same setters as the panel page.
    fn composer_privacy_sheet(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let t = self.tokens();
        // The dim behind the sheet; a click on it closes.
        let dim = ui.interact(
            screen,
            egui::Id::unique("status_composer_privacy_dim"),
            Sense::click(),
        );
        ui.painter()
            .rect_filled(screen, 0.0, egui::Color32::from_black_alpha(120));
        if dim.clicked() {
            self.panels.updates.composer_privacy_open = false;
            return;
        }
        let width = (screen.width() - 32.0).clamp(280.0, 460.0);
        let sheet = egui::Rect::from_center_size(screen.center(), Vec2::new(width, 520.0));
        ui.painter().rect_filled(sheet, CornerRadius::same(16), rgb(t.bg_panel));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(sheet.shrink2(Vec2::new(20.0, 16.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.horizontal(|ui| {
            ui.label(
                RichText::new(crate::i18n::t("updates.status_privacy"))
                    .font(crate::theme::semibold(19.0))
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
                &mut child,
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
        child.add_space(10.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_cross_post_caption"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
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
            &mut child,
            switch_rect,
            t,
            on,
            resp.id,
            resp.hovered(),
            resp.is_pointer_button_down_on(),
            resp.has_focus(),
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.set_status_cross_post(None, Some(!on));
        }
        child.add_space(8.0);
        child.label(
            RichText::new(crate::i18n::t("privacy.status_privacy_footnote"))
                .size(tokens::TEXT_BODY2)
                .color(rgb(t.text_secondary)),
        );
    }

    /// The exclusion / inclusion contact picker over the
    /// composer: title, search, the selected chips, the
    /// checkbox rows with avatars, and the footer with the
    /// selected count and the green confirm FAB. Confirm
    /// writes the audience; back discards the draft.
    fn composer_contact_picker(&mut self, ui: &mut egui::Ui, screen: egui::Rect, mode: &str) {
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
                    .font(crate::theme::semibold(19.0))
                    .color(rgb(t.text_primary)),
            );
        });
        child.add_space(10.0);
        crate::widgets::search_pill(
            &mut child,
            t,
            egui::Id::unique("status_composer_picker_search"),
            &crate::i18n::t("updates.picker_search"),
            &mut self.panels.updates.composer_picker_query,
        );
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
                        FontId::proportional(13.0),
                        rgb(t.text_primary),
                    );
                    let (rect, resp) = ui.allocate_exact_size(
                        Vec2::new(galley.size().x + 62.0, 34.0),
                        Sense::click(),
                    );
                    ui.painter().rect_filled(rect, CornerRadius::same(17), rgb(t.bg_search));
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
        let query = self.panels.updates.composer_picker_query.trim().to_lowercase();
        let footer_h = 84.0;
        let list_h = (child.available_height() - footer_h).max(80.0);
        if contacts.is_empty() {
            child.label(
                RichText::new(crate::i18n::t("updates.privacy_none"))
                    .color(rgb(t.text_secondary)),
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
                        if picker_contact_row(self, ui, t, jid, name, checked) {
                            if checked {
                                self.panels
                                    .updates
                                    .privacy_picker_draft
                                    .retain(|j| j != jid);
                            } else {
                                self.panels.updates.privacy_picker_draft.push(jid.clone());
                            }
                        }
                    }
                },
            );
        }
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
            FontId::proportional(14.0),
            rgb(t.text_secondary),
        );
        let center = Pos2::new(footer.right() - 28.0, footer.center().y);
        let rect = egui::Rect::from_center_size(center, Vec2::splat(56.0));
        let resp = ui.interact(rect, egui::Id::unique("status_composer_picker_done"), Sense::click());
        ui.painter().circle_filled(center, 28.0, rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            center,
            crate::icons::SIZE_CONTROL,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
        resp.on_hover_text(crate::i18n::t("common.done"));
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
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
}

/// One emoji grid cell.
fn emoji_cell(ui: &mut egui::Ui, emoji: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(8),
            egui::Color32::from_rgba_unmultiplied(128, 128, 128, 40),
        );
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        emoji,
        FontId::proportional(24.0),
        egui::Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// One picker contact row: avatar, name, and the checkbox
/// at the right edge (the WA picker anatomy). Returns the
/// click.
fn picker_contact_row(
    app: &mut App,
    ui: &mut egui::Ui,
    t: core::theme::Tokens,
    jid: &str,
    name: &str,
    checked: bool,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 56.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), rgb(t.bg_panel_alt));
    }
    let photo = app.member_avatar_state(ui.ctx(), jid, name);
    crate::widgets::paint_person_avatar_state(
        ui.painter(),
        Pos2::new(rect.left() + 24.0, rect.center().y),
        20.0,
        name,
        (crate::live::jid_id(jid) & 0xff) as u8,
        photo,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 56.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(15.0),
        rgb(t.text_primary),
    );
    let bx = egui::Rect::from_center_size(
        Pos2::new(rect.right() - 20.0, rect.center().y),
        Vec2::splat(20.0),
    );
    if checked {
        ui.painter().rect_filled(bx, CornerRadius::same(4), rgb(t.accent));
        crate::icons::draw(
            ui.painter(),
            crate::icons::Icon::Check,
            bx.center(),
            13.0,
            egui::Color32::WHITE,
            rgb(t.accent),
        );
    } else {
        ui.painter().rect_stroke(
            bx,
            CornerRadius::same(4),
            egui::Stroke::new(1.5, rgb(t.text_faint)),
            egui::StrokeKind::Inside,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_and_font_cycles_wrap() {
        assert_eq!(composer_bg_argb(0), 0xFF00_A884);
        assert_eq!(composer_bg_argb(COMPOSER_BG_ARGB.len()), composer_bg_argb(0));
        assert_eq!(composer_font_value(0), 0);
        assert_eq!(composer_font_value(COMPOSER_FONTS.len()), 0);
        let fonts: Vec<u8> = (0..COMPOSER_FONTS.len()).map(composer_font_value).collect();
        assert_eq!(fonts, vec![0, 3, 2, 7]);
    }
}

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
    0xFF00_A884,
    0xFF02_7EB5,
    0xFF8E_24AA,
    0xFFE6_5100,
    0xFFC2_185B,
    0xFFB7_1C1C,
    0xFF00_695C,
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
        if stage_icon_button(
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
    }

    /// The stage notice: the inline error pill, or the
    /// posting line while a post is in flight.
    fn composer_stage_notice(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let painter = ui.painter().clone();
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
            painter.circle_filled(screen.center(), 34.0, egui::Color32::from_black_alpha(140));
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
            let label =
                format!("{} · {}", staged.name, crate::shell::video_size(staged.data.len() as u64));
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
        let galley =
            ui.painter().layout_no_wrap(label, FontId::proportional(14.0), egui::Color32::WHITE);
        let pill = egui::Rect::from_min_size(
            Pos2::new(screen.left() + 20.0, screen.bottom() - 64.0),
            Vec2::new(galley.size().x + 64.0, 40.0),
        );
        let resp = ui.interact(pill, egui::Id::unique("status_composer_audience"), Sense::click());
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
        resp.on_hover_text(crate::i18n::t("updates.send_status"));
        if ready && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *post = true;
        }
    }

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

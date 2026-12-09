//! Business UI surfaces that are not part of a bigger
//! screen: the order details dialog. The dock's
//! business section and catalog live in `profile`, the quick
//! replies and own profile editor in `settings`, and the
//! labels surfaces in `labels`.

use crate::state::{App, OrderDialogState};
use crate::theme::{rgb, SP_1, SP_3};
use crate::tokens;
use eframe::egui::{self, RichText, Vec2};

/// The order status's display word for a wire spelling.
pub(crate) fn order_status_word(status: &str) -> Option<String> {
    match status {
        "INQUIRY" => Some(crate::i18n::t("business.order_status_inquiry")),
        "ACCEPTED" => Some(crate::i18n::t("business.order_status_accepted")),
        "DECLINED" => Some(crate::i18n::t("business.order_status_declined")),
        _ => None,
    }
}

/// The items line for an order summary: "1 item" or
/// "{count} items".
pub(crate) fn order_items_text(item_count: u32) -> String {
    if item_count == 1 {
        crate::i18n::t("business.order_one_item")
    } else {
        crate::i18n::tf("business.order_items", "count", &item_count.to_string())
    }
}

impl App {
    /// The order details dialog: the message's own summary
    /// first (items, total, status), then the fetched line
    /// items when they land. Opened from the order card in
    /// the conversation; the fetch runs through
    /// `live::business`.
    pub(crate) fn draw_order_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.panels.business.order_dialog else { return };
        let t = self.tokens();
        let summary_items = order_items_text(dialog.item_count);
        let summary_total = crate::live::format_money(dialog.total_amount_1000, &dialog.currency);
        let status_word = order_status_word(&dialog.status);
        let state = dialog.state.clone();
        let failed_report = match &state {
            OrderDialogState::Failed(message) => {
                Some(self.error_report_for(message, None, "business: order details"))
            }
            _ => None,
        };
        let mut close = false;
        let mut copy_report = false;
        let mut send_report = false;
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if crate::widgets::dialog_backdrop(ctx, "order_dialog", t, 1.0) {
            close = true;
        }
        egui::Area::new(egui::Id::unique("order_dialog"))
            .pivot(egui::Align2::CENTER_CENTER)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                crate::widgets::dialog_frame(t).show(ui, |ui| {
                    ui.set_width(crate::widgets::dialog_content_width(ctx));
                    crate::widgets::dialog_title(ui, &crate::i18n::t("business.order_details"));
                    ui.add_space(SP_1);
                    let mut summary = format!("{summary_items} · {summary_total}");
                    if let Some(word) = &status_word {
                        summary.push_str(" · ");
                        summary.push_str(word);
                    }
                    ui.label(
                        RichText::new(summary)
                            .size(tokens::TEXT_CAPTION)
                            .color(rgb(t.text_secondary)),
                    );
                    ui.add_space(SP_3);
                    match &state {
                        OrderDialogState::Loading => {
                            crate::widgets::loading_fields(ui, t, 3);
                        }
                        OrderDialogState::Failed(message) => {
                            ui.label(
                                RichText::new(message)
                                    .size(tokens::TEXT_CAPTION)
                                    .color(rgb(t.danger)),
                            );
                            let (c, r) = crate::crash_ui::error_action_row(ui, rgb(t.accent));
                            copy_report |= c;
                            send_report |= r;
                            if self.error_copied_fresh() {
                                ui.label(
                                    RichText::new(crate::i18n::t("error.copied"))
                                        .size(tokens::TEXT_CAPTION)
                                        .color(rgb(t.text_secondary)),
                                );
                            }
                        }
                        OrderDialogState::Loaded(order) => {
                            for item in &order.items {
                                ui.horizontal(|ui| {
                                    let name = item.name.clone().unwrap_or_default();
                                    let mut line = name;
                                    if let Some(qty) = item.quantity {
                                        if qty != 1 {
                                            line = format!("{line} × {qty}");
                                        }
                                    }
                                    ui.label(
                                        RichText::new(line)
                                            .size(tokens::rows::TITLE_SIZE)
                                            .color(rgb(t.text_primary)),
                                    );
                                    if let Some(price) = item.price_amount_1000 {
                                        let currency =
                                            item.price_currency.clone().unwrap_or_default();
                                        let qty = item.quantity.unwrap_or(1).max(1);
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(crate::live::format_money(
                                                        price.saturating_mul(qty),
                                                        &currency,
                                                    ))
                                                    .size(tokens::rows::TITLE_SIZE)
                                                    .color(rgb(t.text_secondary)),
                                                );
                                            },
                                        );
                                    }
                                });
                                for (vname, vvalue) in &item.variant {
                                    ui.label(
                                        RichText::new(format!("{vname}: {vvalue}"))
                                            .size(tokens::TEXT_CAPTION)
                                            .color(rgb(t.text_faint)),
                                    );
                                }
                                ui.add_space(SP_1);
                            }
                            if let Some(subtotal) = order.subtotal_amount_1000 {
                                total_row(
                                    ui,
                                    t,
                                    &crate::i18n::t("business.order_subtotal"),
                                    crate::live::format_money(
                                        subtotal,
                                        order.currency.as_deref().unwrap_or_default(),
                                    ),
                                    false,
                                );
                            }
                            if let Some(total) = order.total_amount_1000 {
                                total_row(
                                    ui,
                                    t,
                                    &crate::i18n::t("business.order_total"),
                                    crate::live::format_money(
                                        total,
                                        order.currency.as_deref().unwrap_or_default(),
                                    ),
                                    true,
                                );
                            }
                        }
                    }
                    ui.add_space(SP_3);
                    if crate::widgets::button(
                        ui,
                        t,
                        &crate::i18n::t("common.close"),
                        crate::widgets::Btn::Secondary,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
        if let Some(report) = &failed_report {
            if copy_report {
                ctx.copy_text(report.to_text());
                self.shell.error_copied_at = Some(std::time::Instant::now());
            } else if send_report {
                crate::crash_ui::open_or_copy_ctx(self, ctx, &report.issue_url());
            }
        }
        if close {
            self.panels.business.order_dialog = None;
        }
    }
}

/// One money row of the order dialog: label left, amount
/// right, the total in the stronger voice.
fn total_row(ui: &mut egui::Ui, t: core::theme::Tokens, label: &str, amount: String, strong: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(tokens::rows::TITLE_SIZE).color(if strong {
            rgb(t.text_primary)
        } else {
            rgb(t.text_secondary)
        }));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let text = RichText::new(amount).size(tokens::rows::TITLE_SIZE);
            ui.label(if strong {
                text.font(crate::theme::semibold(tokens::rows::TITLE_SIZE))
                    .color(rgb(t.text_primary))
            } else {
                text.color(rgb(t.text_secondary))
            });
        });
    });
}

//! App lock and the locked-chats folder gate: the rotary PIN
//! dial and the full-window unlock screen, ported from the
//! egui lock surfaces (`crates/app/src/lock_pin.rs` and
//! `lock_ui.rs`, owner direction 9 Dec 2026).
//!
//! The gate is a quiet centred column on the panel ground,
//! no card: the title, the prompt, the dial (digits on a
//! ticked ring in reading order from the top, the lock mark
//! at its centre, PIN progress as arc segments around the
//! mark that grow past the minimum length), Unlock, the
//! password fallback, and the honest note at the foot. The
//! code is a local gate only: it does not encrypt chats,
//! it never leaves this device, and no OS or biometric
//! unlock stands behind it in this build, so none is
//! offered. The verifier is `core::lockcode` (salted
//! iterated digest, constant-time compare); the entry
//! lives only in [`GateState`] and is wiped on every
//! submit, mode switch and close, and never logged: its
//! `Debug` is redacted whole.
//!
//! Stateless paint, like the deep modules: the shell owns
//! the [`GateState`], folds [`LockAction`] taps and typed
//! keys into it, and decides what a passing code opens.

use gpui::{canvas, div, point, prelude::*, px, AnyElement, Context, Div, FontWeight, PathBuilder};

use crate::a11y;
use crate::i18n::{self, Locale};
use crate::icons::{self, Icon};
use crate::theme::Theme;

/// Shortest code the gate accepts (egui `MIN_CODE_LEN`).
pub const MIN_CODE_LEN: usize = core::lockcode::MIN_CODE_LEN;
/// Longest PIN the dial entry holds; longer codes belong
/// to the password form (egui `pin_keyboard` cap).
pub const MAX_PIN_LEN: usize = 24;
/// Longest password entry held, a sanity bound only.
pub const MAX_PASSWORD_LEN: usize = 128;

/// What the standing gate guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GatePurpose {
    /// The whole window (launch and Lock now).
    App,
    /// The locked-chats folder, opened from its list row.
    Folder,
}

/// One tap on the gate or the dial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockAction {
    /// A dial digit.
    Digit(u8),
    /// Delete the last entry character.
    Delete,
    /// Clear the whole entry.
    Clear,
    /// Unlock (or Continue on a setup prompt).
    Submit,
    /// Swap dial and password entry.
    TogglePassword,
    /// Show or hide the password entry.
    ToggleReveal,
    /// Leave a folder gate without opening it. The app
    /// gate paints no cancel: the way out is the code.
    Cancel,
}

/// The standing gate: the entry being typed and how it
/// paints. The entry is the only plaintext copy and it
/// is wiped the moment it is spent.
pub struct GateState {
    /// What this gate guards.
    pub purpose: GatePurpose,
    entry: String,
    /// Password field instead of the dial.
    pub password_mode: bool,
    /// Password entry shown in plain text.
    pub reveal: bool,
    /// The last submit missed.
    pub error: bool,
    /// Failed submits since the gate opened.
    pub attempts: u32,
}

impl std::fmt::Debug for GateState {
    /// Redacted whole: the entry never rides a debug log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GateState")
            .field("purpose", &self.purpose)
            .field("entry_len", &self.entry.chars().count())
            .field("password_mode", &self.password_mode)
            .field("error", &self.error)
            .field("attempts", &self.attempts)
            .finish()
    }
}

impl GateState {
    /// A fresh gate for `purpose`, dial mode, empty entry.
    #[must_use]
    pub fn new(purpose: GatePurpose) -> Self {
        Self {
            purpose,
            entry: String::new(),
            password_mode: false,
            reveal: false,
            error: false,
            attempts: 0,
        }
    }

    /// Characters entered so far; the paint reads only
    /// this, never the entry.
    #[must_use]
    pub fn entry_len(&self) -> usize {
        self.entry.chars().count()
    }

    /// Whether Unlock stands armed.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.entry_len() >= MIN_CODE_LEN
    }

    /// The entry as the password field paints it: bullets
    /// unless revealed. Dial mode never paints it at all.
    #[must_use]
    pub fn masked_entry(&self) -> String {
        if self.reveal {
            self.entry.clone()
        } else {
            "\u{2022}".repeat(self.entry_len())
        }
    }

    /// Wipes the entry in place before dropping it, so
    /// the plaintext does not linger in freed memory
    /// longer than the submit that spent it.
    pub fn wipe_entry(&mut self) {
        wipe(&mut self.entry);
    }

    /// One dial digit; ignored past the PIN cap and in
    /// password mode, where typing owns the entry.
    pub fn push_digit(&mut self, digit: u8) {
        if !self.password_mode && digit <= 9 && self.entry_len() < MAX_PIN_LEN {
            self.entry.push(char::from(b'0' + digit));
            self.error = false;
        }
    }

    /// One typed character: digits in dial mode, any
    /// printable character in password mode.
    pub fn push_char(&mut self, ch: char) {
        if self.password_mode {
            if !ch.is_control() && self.entry_len() < MAX_PASSWORD_LEN {
                self.entry.push(ch);
                self.error = false;
            }
        } else if let Some(digit) = ch.to_digit(10) {
            self.push_digit(u8::try_from(digit).unwrap_or(0));
        }
    }

    /// Deletes the last entry character.
    pub fn delete(&mut self) {
        self.entry.pop();
    }

    /// Clears the entry (the dial's Clear control).
    pub fn clear(&mut self) {
        self.wipe_entry();
    }

    /// Swaps dial and password entry, wiping the entry
    /// and the error either way, the egui mode toggle.
    pub fn toggle_password(&mut self) {
        self.password_mode = !self.password_mode;
        self.reveal = false;
        self.wipe_entry();
        self.error = false;
    }

    /// Verifies the entry against `verifier` and wipes it
    /// whatever the answer. A miss counts the attempt and
    /// arms the error line; a hit resets both. No
    /// verifier is a miss, never an open gate.
    pub fn submit(&mut self, verifier: Option<&core::lockcode::LockCode>) -> bool {
        let ok = verifier.is_some_and(|code| code.verify(&self.entry));
        self.wipe_entry();
        if ok {
            self.error = false;
            self.attempts = 0;
        } else {
            self.error = true;
            self.attempts = self.attempts.saturating_add(1);
        }
        ok
    }

    /// Takes the entry for a setup stage (create and
    /// confirm compare two of these), wiping the gate's
    /// copy. The caller wipes the taken string the same
    /// way once the stage settles.
    pub fn take_entry(&mut self) -> String {
        std::mem::take(&mut self.entry)
    }
}

/// Wipes a taken setup entry the way [`GateState`] wipes
/// its own.
pub fn wipe(text: &mut String) {
    // Safe overwrite: same byte length, in place, then
    // clear. The crate forbids unsafe, and a best-effort
    // overwrite is all a managed string can promise.
    let zeros = "0".repeat(text.len());
    text.replace_range(.., &zeros);
    text.clear();
}

/// The angle of dial digit `index` (0 is "1", 9 is "0"):
/// reading order clockwise from the top of the ring.
fn dial_angle(index: usize) -> f32 {
    -std::f32::consts::FRAC_PI_2 + index as f32 * std::f32::consts::TAU / 10.0
}

/// The centre of dial digit `index` on a ring of `radius`
/// around a centre at (`cx`, `cy`).
fn dial_key_center(cx: f32, cy: f32, radius: f32, index: usize) -> (f32, f32) {
    let angle = dial_angle(index);
    (cx + angle.cos() * radius, cy + angle.sin() * radius)
}

/// How many arc seats the PIN progress shows: the minimum
/// code length, growing with the entry, so a longer PIN
/// visibly has more seats and the model never implies a
/// fixed four-digit code.
fn pin_arc_seats(entry_len: usize) -> usize {
    entry_len.max(MIN_CODE_LEN)
}

/// The rotary PIN dial at `diameter`: tick marks on the
/// outer ring, the ten digits as large discs on the ring,
/// the lock mark at the centre and the PIN progress as
/// arc segments around it, then Clear and backspace as
/// quiet controls under the dial. No digit is filled by
/// default: hover lifts the fill one step. The entry
/// itself never reaches the paint, only its length.
pub fn render_dial<T: 'static>(
    theme: Theme,
    entry_len: usize,
    diameter: f32,
    locale: Locale,
    focused_stop: Option<&str>,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, LockAction, &mut Context<T>) + Clone + 'static,
) -> Div {
    let diameter = diameter.clamp(220.0, 312.0);
    let key_r = (diameter * 0.105).clamp(26.0, 34.0);
    let ring_r = diameter / 2.0 - key_r - 10.0;
    let colors = theme.colors;
    let key_fill = if theme.is_dark() { colors.bg_panel_alt } else { colors.bg_tile };

    // The tick ring, the dial track and the progress arc
    // paint through one canvas under the digit discs:
    // minor ticks every 6 degrees, a longer tick at each
    // digit, all in the faint ink so the digits stay the
    // loudest thing on the ring.
    let ticks = canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _state, window, _cx| {
            let origin = bounds.origin;
            let center = point(origin.x + px(diameter / 2.0), origin.y + px(diameter / 2.0));
            let at = |angle: f32, radius: f32| {
                point(center.x + px(angle.cos() * radius), center.y + px(angle.sin() * radius))
            };
            let stroke = |window: &mut gpui::Window, width: f32, color, points: &[(f32, f32)]| {
                let mut builder = PathBuilder::stroke(px(width));
                for (index, (angle, radius)) in points.iter().enumerate() {
                    if index == 0 {
                        builder.move_to(at(*angle, *radius));
                    } else {
                        builder.line_to(at(*angle, *radius));
                    }
                }
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            };
            // The dial track.
            let track: Vec<(f32, f32)> =
                (0..=60).map(|step| (step as f32 * std::f32::consts::TAU / 60.0, ring_r)).collect();
            stroke(window, 1.0, colors.border.gpui(), &track);
            let tick_outer = diameter / 2.0 - 2.0;
            for step in 0..60 {
                let angle = step as f32 * std::f32::consts::TAU / 60.0;
                let major = step % 6 == 0;
                let len = if major { 9.0 } else { 5.0 };
                let color = if major { colors.text_faint } else { colors.border };
                stroke(
                    window,
                    if major { 1.6 } else { 1.0 },
                    color.gpui(),
                    &[(angle, tick_outer - len), (angle, tick_outer)],
                );
            }
            // PIN progress as arc segments around the
            // centre mark: one seat per digit the model
            // expects (at least the minimum), filled seats
            // in the accent, the rest on the border rung.
            // The arc shows progress, never the code.
            let seats = pin_arc_seats(entry_len);
            let arc_r = ring_r - key_r - 16.0;
            if arc_r > 30.0 {
                let gap = 0.14_f32;
                for seat in 0..seats {
                    let start = -std::f32::consts::FRAC_PI_2
                        + seat as f32 * std::f32::consts::TAU / seats as f32
                        + gap / 2.0;
                    let end = -std::f32::consts::FRAC_PI_2
                        + (seat + 1) as f32 * std::f32::consts::TAU / seats as f32
                        - gap / 2.0;
                    let filled = seat < entry_len;
                    let points: Vec<(f32, f32)> = (0..=10)
                        .map(|step| (start + (end - start) * step as f32 / 10.0, arc_r))
                        .collect();
                    stroke(
                        window,
                        if filled { 4.0 } else { 3.0 },
                        if filled { colors.accent } else { colors.border }.gpui(),
                        &points,
                    );
                }
            }
        },
    )
    .size(px(diameter))
    .flex_none();

    let mut dial = div()
        .relative()
        .size(px(diameter))
        .flex_none()
        .child(ticks)
        // The centre mark: the lock glyph on the accent
        // tint, naming whose door this is. The brand
        // texture the egui dial paints has no GPUI asset
        // yet, so the honest mark stands in.
        .child(
            div()
                .absolute()
                .left(px(diameter / 2.0 - 26.0))
                .top(px(diameter / 2.0 - 26.0))
                .size(px(52.0))
                .rounded_full()
                .bg(colors.chip_active.gpui())
                .flex()
                .items_center()
                .justify_center()
                .child(icons::element_resting(Icon::Lock, icons::SIZE_LARGE, colors.accent)),
        );
    const DIGITS: [u8; 10] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 0];
    for (index, digit) in DIGITS.into_iter().enumerate() {
        let (key_x, key_y) = dial_key_center(diameter / 2.0, diameter / 2.0, ring_r, index);
        let stop_id = format!("settings-app-lock-digit-{digit}");
        let focused = focused_stop == Some(stop_id.as_str());
        dial = dial.child(
            a11y::button(i18n::tf("app_lock.digit", locale, &[("digit", &digit.to_string())]))
                .apply(div().id(("app-lock-digit", index)))
                .absolute()
                .left(px(key_x - key_r))
                .top(px(key_y - key_r))
                .size(px(key_r * 2.0))
                .rounded_full()
                .bg(if focused { colors.bg_search } else { key_fill }.gpui())
                .border_1()
                .border_color(
                    if focused {
                        colors.focus_ring
                    } else {
                        colors.border.mix(colors.text_faint, 0.4)
                    }
                    .gpui(),
                )
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.headline1))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(digit.to_string())
                .on_click(cx.listener({
                    let on_action = on_action.clone();
                    move |this, _event, _window, cx| {
                        on_action(this, LockAction::Digit(digit), cx);
                    }
                })),
        );
    }

    // Clear and backspace under the dial, quiet and wide
    // apart: editing controls, not more digits.
    let edit_row = div()
        .w(px(diameter))
        .h(px(40.0))
        .flex()
        .items_center()
        .justify_between()
        .child(
            a11y::button(i18n::t("app_lock.clear", locale).to_owned())
                .apply(div().id("app-lock-clear"))
                .h(px(40.0))
                .px(px(theme.spacing.s4))
                .rounded(px(theme.radius.button_medium))
                .when(focused_stop == Some("settings-app-lock-clear"), |button| {
                    button.border_1().border_color(colors.focus_ring.gpui())
                })
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(i18n::t("app_lock.clear", locale))
                .on_click(cx.listener({
                    let on_action = on_action.clone();
                    move |this, _event, _window, cx| {
                        on_action(this, LockAction::Clear, cx);
                    }
                })),
        )
        .child(
            a11y::button(i18n::t("app_lock.delete_digit", locale).to_owned())
                .apply(div().id("app-lock-delete"))
                .w(px(56.0))
                .h(px(40.0))
                .rounded(px(theme.radius.button_medium))
                .when(focused_stop == Some("settings-app-lock-delete"), |button| {
                    button.border_1().border_color(colors.focus_ring.gpui())
                })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_search.gpui()))
                .child(icons::element_resting(
                    Icon::Backspace,
                    icons::SIZE_TAB,
                    colors.text_secondary,
                ))
                .on_click(cx.listener({
                    let on_action = on_action.clone();
                    move |this, _event, _window, cx| {
                        on_action(this, LockAction::Delete, cx);
                    }
                })),
        );

    div().flex().flex_col().items_center().gap(px(10.0)).child(dial).child(edit_row)
}

/// The lock primary action (Unlock / Continue): one pill
/// shape in both states, armed in the accent, empty on
/// the quiet tile rung, so the empty state never reads
/// as a washed-out version of the armed one.
pub fn render_primary<T: 'static>(
    theme: Theme,
    label: &'static str,
    ready: bool,
    width: f32,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, LockAction, &mut Context<T>) + Clone + 'static,
) -> AnyElement {
    let colors = theme.colors;
    let fill = if ready {
        colors.accent
    } else if theme.is_dark() {
        colors.bg_panel_alt
    } else {
        colors.bg_tile
    };
    div()
        .id("app-lock-submit")
        .w(px(width))
        .h(px(44.0))
        .rounded(px(theme.radius.button_medium))
        .bg(fill.gpui())
        .when(!ready, |button| {
            button.border_1().border_color(colors.border.mix(colors.text_faint, 0.4).gpui())
        })
        .flex()
        .items_center()
        .justify_center()
        .text_color(if ready { colors.on_accent } else { colors.text_secondary }.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .when(ready, |button| button.cursor_pointer())
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            if ready {
                on_action(this, LockAction::Submit, cx);
            }
        }))
        .into_any_element()
}

/// A quiet centred text action (the mode toggle, Cancel):
/// secondary ink, hover wash, no pill competing with the
/// primary action.
pub fn render_quiet<T: 'static>(
    theme: Theme,
    id: &'static str,
    label: &'static str,
    cx: &mut Context<T>,
    action: LockAction,
    on_action: impl Fn(&mut T, LockAction, &mut Context<T>) + Clone + 'static,
) -> AnyElement {
    let colors = theme.colors;
    div()
        .id(id)
        .h(px(30.0))
        .px(px(theme.spacing.s3))
        .rounded(px(theme.radius.small))
        .flex()
        .items_center()
        .justify_center()
        .text_color(colors.text_secondary.gpui())
        .text_size(px(theme.type_scale.body2))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(colors.bg_search.gpui()))
        .child(label)
        .on_click(cx.listener(move |this, _event, _window, cx| {
            on_action(this, action, cx);
        }))
        .into_any_element()
}

/// The masked password field: bullets (or the entry while
/// revealed) and the show/hide control. Typing reaches
/// the shell's key handler; this paints the standing
/// entry length and nothing the dial would not.
pub fn render_password_field<T: 'static>(
    theme: Theme,
    gate: &GateState,
    width: f32,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, LockAction, &mut Context<T>) + Clone + 'static,
) -> AnyElement {
    let colors = theme.colors;
    let shown = gate.masked_entry();
    div()
        .w(px(width))
        .h(px(44.0))
        .rounded(px(theme.radius.button_medium))
        .bg(colors.bg_search.gpui())
        .border_1()
        .border_color(colors.border.gpui())
        .flex()
        .items_center()
        .px(px(theme.spacing.s4))
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.body))
                .child(if shown.is_empty() {
                    i18n::t("app_lock.password", locale).to_owned()
                } else {
                    shown
                }),
        )
        .child(
            div()
                .id("app-lock-reveal")
                .px(px(theme.spacing.s2))
                .py(px(theme.spacing.s1))
                .rounded(px(theme.radius.small))
                .text_color(colors.accent.gpui())
                .text_size(px(theme.type_scale.body2))
                .cursor_pointer()
                .hover(|style| style.bg(colors.bg_panel_alt.gpui()))
                .child(if gate.reveal {
                    i18n::t("locked.hide_code", locale)
                } else {
                    i18n::t("locked.show_code", locale)
                })
                .on_click(cx.listener(move |this, _event, _window, cx| {
                    on_action(this, LockAction::ToggleReveal, cx);
                })),
        )
        .into_any_element()
}

/// The gate title and prompt in `locale`, the egui lock
/// surfaces' catalog rows: the app gate names the entry
/// kind, the folder gate speaks its one prompt line in
/// either mode. English literals stand only where the
/// catalog has no row yet.
fn gate_copy(
    purpose: GatePurpose,
    password_mode: bool,
    locale: Locale,
) -> (&'static str, &'static str) {
    let row =
        |key: &'static str, fallback: &'static str| i18n::try_t(key, locale).unwrap_or(fallback);
    match (purpose, password_mode) {
        (GatePurpose::App, false) => (
            row("app_lock.title", "App lock"),
            row("app_lock.enter_pin", "Enter your PIN to open whatNext"),
        ),
        (GatePurpose::App, true) => (
            row("app_lock.title", "App lock"),
            row("app_lock.enter_password", "Enter your password to open whatNext"),
        ),
        (GatePurpose::Folder, _) => (
            row("nav.locked", "Locked chats"),
            row("locked.prompt_body", "Enter your lock code to open locked chats."),
        ),
    }
}

/// One catalog row as a static label, English literal
/// only where the catalog has no row yet.
fn gate_label(key: &'static str, fallback: &'static str, locale: Locale) -> &'static str {
    i18n::try_t(key, locale).unwrap_or(fallback)
}

/// The full-window unlock screen for the standing gate.
/// The app gate paints no cancel and no biometric row:
/// no OS authentication backend stands in this build,
/// and a dead fingerprint row would promise one. Every
/// line speaks `locale`, the egui gate's rule; the dial
/// digits and clear control take it too.
pub fn render_gate<T: 'static>(
    theme: Theme,
    gate: &GateState,
    locale: Locale,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, LockAction, &mut Context<T>) + Clone + 'static,
) -> Div {
    let colors = theme.colors;
    let column_w = 312.0;
    let (title, prompt) = gate_copy(gate.purpose, gate.password_mode, locale);
    let error_line = if gate.error {
        i18n::tf("app_lock.wrong", locale, &[("count", &gate.attempts.to_string())])
    } else {
        String::new()
    };
    let mut column = div()
        .w(px(column_w))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(theme.spacing.s2))
        .child(
            div()
                .text_color(colors.text_primary.gpui())
                .text_size(px(theme.type_scale.headline1))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_color(colors.text_secondary.gpui())
                .text_size(px(theme.type_scale.body2))
                .child(prompt),
        )
        // The reserved error line: one line tall whether
        // or not a failure is showing, so the surface
        // holds its place.
        .child(
            div()
                .h(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(colors.danger.gpui())
                .text_size(px(theme.type_scale.caption))
                .child(error_line),
        );
    if gate.password_mode {
        column = column
            .child(
                div()
                    .size(px(52.0))
                    .rounded_full()
                    .bg(colors.chip_active.gpui())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icons::element_resting(Icon::Lock, icons::SIZE_LARGE, colors.accent)),
            )
            .child(render_password_field(theme, gate, column_w, locale, cx, on_action.clone()));
    } else {
        column = column.child(render_dial(
            theme,
            gate.entry_len(),
            column_w,
            locale,
            None,
            cx,
            on_action.clone(),
        ));
    }
    column = column
        .child(render_primary(
            theme,
            gate_label("locked.unlock", "Unlock", locale),
            gate.ready(),
            column_w,
            cx,
            on_action.clone(),
        ))
        .child(render_quiet(
            theme,
            "app-lock-mode-toggle",
            if gate.password_mode {
                gate_label("app_lock.use_pin", "Use PIN instead", locale)
            } else {
                gate_label("app_lock.use_password", "Use password instead", locale)
            },
            cx,
            LockAction::TogglePassword,
            on_action.clone(),
        ));
    if gate.purpose == GatePurpose::Folder {
        column = column.child(render_quiet(
            theme,
            "app-lock-cancel",
            gate_label("common.cancel", "Cancel", locale),
            cx,
            LockAction::Cancel,
            on_action.clone(),
        ));
    }
    column = column.child(
        div()
            .w(px(column_w))
            .text_color(colors.text_secondary.gpui())
            .text_size(px(theme.type_scale.caption))
            .child(gate_label(
                "app_lock.body",
                "This code only gates this window on this device. It does not \
                 encrypt your chats. Forgot it? Log out from your phone's \
                 linked devices to remove it.",
                locale,
            )),
    );
    div()
        .size_full()
        .bg(colors.bg_panel.gpui())
        .flex()
        .items_center()
        .justify_center()
        .child(column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dial_digits_ring_the_centre_in_reading_order() {
        // "1" at the top, then clockwise; every key on
        // the ring and none on the centre, where the
        // resting pointer would make it look selected.
        let (x, y) = dial_key_center(200.0, 200.0, 100.0, 0);
        assert!((x - 200.0).abs() < 0.01 && (y - 100.0).abs() < 0.01);
        for index in 0..10 {
            let (x, y) = dial_key_center(200.0, 200.0, 100.0, index);
            let distance = ((x - 200.0).powi(2) + (y - 200.0).powi(2)).sqrt();
            assert!((distance - 100.0).abs() < 0.01);
            assert!(distance > 60.0);
        }
        let (ax, ay) = dial_key_center(0.0, 0.0, 104.0, 0);
        let (bx, by) = dial_key_center(0.0, 0.0, 104.0, 1);
        assert!(((ax - bx).powi(2) + (ay - by).powi(2)).sqrt() > 60.0);
    }

    #[test]
    fn pin_arc_seats_grow_past_the_minimum() {
        assert_eq!(pin_arc_seats(0), MIN_CODE_LEN);
        assert_eq!(pin_arc_seats(3), MIN_CODE_LEN);
        assert_eq!(pin_arc_seats(4), 4);
        assert_eq!(pin_arc_seats(7), 7);
    }

    #[test]
    fn gate_copy_speaks_the_standing_locale() {
        // The egui gate reads every line from the catalog;
        // the GPUI gate hardcoded English, so an Indonesian
        // shell met an English lock screen. Title, prompt
        // and the action labels resolve in the locale, and
        // English keeps its standing words.
        assert_eq!(
            gate_copy(GatePurpose::App, false, Locale::En),
            ("App lock", "Enter your PIN to open whatNext")
        );
        assert_eq!(
            gate_copy(GatePurpose::App, false, Locale::Id),
            ("Kunci aplikasi", "Masukkan PIN untuk membuka whatNext")
        );
        assert_eq!(
            gate_copy(GatePurpose::App, true, Locale::Id).1,
            "Masukkan kata sandi untuk membuka whatNext"
        );
        assert_eq!(
            gate_copy(GatePurpose::Folder, true, Locale::Id),
            ("Chat terkunci", "Masukkan kode kunci Anda untuk membuka chat terkunci.")
        );
        assert_eq!(gate_label("locked.unlock", "Unlock", Locale::Id), "Buka kunci");
        assert_eq!(gate_label("common.cancel", "Cancel", Locale::Id), "Batal");
    }

    #[test]
    fn gate_entry_caps_wipes_and_counts_attempts() {
        let verifier = core::lockcode::LockCode::try_new("2468").expect("OS randomness");
        let mut gate = GateState::new(GatePurpose::App);
        for digit in [0, 0, 0, 0] {
            gate.push_digit(digit);
        }
        assert!(gate.ready());
        assert!(!gate.submit(Some(&verifier)), "a wrong code keeps the gate shut");
        assert_eq!(gate.attempts, 1);
        assert!(gate.error);
        assert_eq!(gate.entry_len(), 0, "the entry wipes on submit");
        for digit in [2, 4, 6, 8] {
            gate.push_digit(digit);
        }
        assert!(gate.submit(Some(&verifier)), "the right code opens the gate");
        assert_eq!(gate.attempts, 0);
        assert!(!gate.error);
        // No verifier never opens, however long the entry.
        for _ in 0..30 {
            gate.push_digit(1);
        }
        assert_eq!(gate.entry_len(), MAX_PIN_LEN, "the dial entry caps");
        assert!(!gate.submit(None));
        // Mode switch wipes; password typing takes text.
        gate.push_digit(1);
        gate.toggle_password();
        assert_eq!(gate.entry_len(), 0);
        gate.push_char('k');
        gate.push_char('7');
        assert_eq!(gate.masked_entry(), "\u{2022}\u{2022}");
        gate.reveal = true;
        assert_eq!(gate.masked_entry(), "k7");
        // Debug never carries the entry.
        assert!(!format!("{gate:?}").contains("k7"));
    }
}

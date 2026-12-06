# fix-w18: systemic menu width (COVERAGE A1-18)

Branch `t3z4/slicing-menu-width` off nightly `d41eb4f`.

## Captures

Genuine right-click captures (xdotool `click 3` / `click 1`, Xvfb
1440x900, openbox, `--demo --screen chats`, fresh HOME, UTC), same
framing and click coordinates for before (nightly) and after (this
branch). The files here are the full frames scaled to 50 percent
(720x450) for transfer; the widths below were measured on the
full-resolution frames.

| Menu | Before | After | How opened |
|---|---|---|---|
| Chat-row context menu | 608 pt wide (diff bbox vs the menu-less frame, shadow included); panel 600 pt | 219 pt (same diff method); panel 216 pt | right-click on the first chat row at (250, 252) |
| Conversation header menu | panel 244 pt (220 inner + 24 frame), unchanged | panel 244 pt, frame pixel-identical to before | click on the header kebab at (1419, 64) |
| Message context menu | panel 244 pt (220 inner + 24 frame), unchanged | panel 244 pt, frame pixel-identical to before | right-click on an outgoing bubble at (1240, 616) |

The 600 pt surfaces were the menus with no width in their
plumbing: every `Response::context_menu` menu (chat rows, label
rows, starred rows, channel rows, status rows) and the one
`Popup::menu` without a width (the channel find filter). Their
rows allocated `available_width()` inside an area whose offered
width is egui's `Spacing::default_area_size`, 600 pt. The two
hand-rolled menus above already carried an explicit 220 pt inner
width, so they measured native before and after; this fix keeps
them at the same rendered size while their rows now resolve
through the shared rule.

The riset-nui corpus (REPORT.md, WEB-STRUCTURE.md) records no
native menu widths; the target family is the native range for
these menus, roughly 200 to 280 pt total.

## The rule (crates/ui-kit/src/widgets/menus.rs)

- Every shared menu row (`menu_item_icon`, `menu_item_text`,
  `menu_item_danger`, `menu_item_stacked`, and their tinted/text
  variants) measures its label (and hint) through the painter's
  own layout and claims a content width: text rows 16 + label +
  16, icon rows 38 + label + 16 (plus the hint's width and gap
  when present), stacked rows 16 + widest of title/description
  + 16.
- The claimed width is clamped to 200..=256 pt for standard rows
  and 200..=400 pt for stacked rows (the list sheet's own width).
  A label past the cap truncates with an ellipsis at the row's
  edge instead of widening the menu.
- On egui's sizing pass (run when a popup opens) a row claims
  only that content width, so the popup sizes to its widest
  row. On a normal pass a row fills the width the popup settled
  on, so rows stay clickable and hover-filled edge to edge. In a
  fixed-width sheet a row fills the sheet's width as before. An
  unsized hand-rolled area (600 pt offer, no sizing pass) falls
  back to content width and shrinks around the rows.

## Exceptions

- The reaction picker is not a menu row surface: it keeps its
  own pill and 320 pt expanded grid widths.
- The list-picker sheet keeps its explicit 400 pt width; its
  stacked rows fill it (cap 400) and wrap as before.
- The menu-choice dialogs keep their explicit 280 pt width.
- Sheets with explicit widths (attach menu 230, call picker,
  contact picker, sticker pack) keep them; their rows fill the
  sheet width on a normal pass.
- The stock ComboBox popup (business hours day mode) does not
  use the shared rows and keeps egui's own sizing, tied to its
  field width.
- Submenu-style rows (the mute durations are plain rows in the
  chat-row menu; the header menu's mute row swaps the follow-up
  sheet) are ordinary rows under the rule; two-sided rows
  (label + hint, e.g. the contact picker's phone numbers) count
  both sides in their content width, so nothing clips.
- The two status-row context menus were the only menus not
  using the shared rows at all (a stock `ui.button` in a
  justified layout, also 600 pt wide); they now use
  `menu_item_text`, the shared text row.

## Gate

Box folk-upstash-60 (mint-herring-18825), cargo 1.93.1:
`cargo test --workspace --no-fail-fast` = 2275 passed, 3 failed:
`found_channel_card_truncates_a_long_name_before_the_verified_badge`
and `demo_sticker_files_as_a_sticker_bubble` (the two known hard
baseline failures) and
`theme_choice_round_trips_through_the_settings_document`, which
passes in isolation on this branch (1 passed) and is the known
full-suite flake. `cargo clippy -p ui-kit -p app --all-targets`
clean. `cargo fmt --all -- --check` reports 253 pre-existing
diff hunks on nightly with this box's newer rustfmt (toolchain
drift, recorded in docs/BOX-WORKFLOW.md); the touched files add
none (menus.rs was formatted with the box rustfmt).

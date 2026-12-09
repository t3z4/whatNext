# Accessibility

What whatNext does today for keyboard, contrast, motion and
text scaling, with the measured numbers behind each claim
and the gaps that remain. Ratios below were measured from
the shipped token tables in `crates/core/src/theme.rs` with
the WCAG relative-luminance formula on 9 December 2026; the
pairs the test suite pins live in
`crates/core/src/theme_tests.rs`.

## Keyboard and focus

Shared controls (buttons, list rows, menu rows, form
controls, dialpad keys) paint an accent focus ring when
they hold keyboard focus and report a localized label and
role through egui's widget info, which is what assistive
technology reads. Icon-only controls carry the same label
as a hover tooltip. Selection controls (theme cards, color
swatches) report their selected state, not just their name.

Popup menus answer the keyboard as one unit: ArrowDown and
ArrowUp enter from the trigger and wrap at both ends, Home
and End jump to the first and last row, Tab and Shift+Tab
cycle inside the open menu, Enter and Space activate the
focused row, and Escape closes the menu and returns focus
to the widget that held it when the menu opened. The chat
row menu answers the same keys and opens from the
focused chat row with the Menu key or Shift+F10;
ArrowRight on its Mute row opens the submenu flyout and
enters it, ArrowLeft or
Escape inside the flyout steps back to the Mute row, and
ArrowRight on the list row opens the list picker. In the
chat list, ArrowDown and ArrowUp walk the rows from a
focused row (ArrowDown also enters from the search field),
Home and End jump to the first and last chat, PageDown and
PageUp move a viewport at a time, and Enter or Space opens
the focused chat; walking past the painted rows scrolls
the target row into view. The Calls panel walks the same
way over its Favorites section and Recent log as one
list, entering from its search field, and the full
Favorites list answers the same keys. The Status feed
(My Status, Recent, Viewed and the Hidden row), the
Communities overview (the New community row, each
community header and its inline groups) and the Settings
panel (the avatar block and the menu rows, entering from
its search field) walk the same way. Escape closes one
layer per press: a menu, picker or dialog standing over the
conversation takes the press, and only a bare conversation
closes. The confirmation dialog opens with focus on its
safe action and returns focus to the widget that opened it
when it closes.

Hit targets follow the WCAG 2.5.8 AA floor of 24 pt. The
picker chip remove buttons, the password reveal toggle and
the search clear disc all meet it; most shared buttons are
40 pt. This is the AA floor, not the 44 pt AAA target, and
dense native rows keep their native geometry.

## Contrast

Primary and secondary text clear the WCAG AA 4.5:1 floor
on the panel, chat, search, chip and bubble surfaces in
both shipped schemes. Measured examples (dark / light):
primary text on panel 15.34 / 19.80, on the outgoing
bubble 8.36 / 17.86; secondary text on panel 7.12 / 5.74,
on the incoming bubble 6.03 / 5.74; danger text on panel
5.55 / 4.61. The read tick, a UI glyph, measures
4.59 / 3.62 on the outgoing bubble against the 3:1 UI
floor.

The Custom Theme page warns, with the measured ratio, when
a chosen color leaves a checked pair below 4.5:1. The
checked pairs are primary and secondary text on the
surface, primary text on the selected chip and on both
bubbles, badge text, text on the accent, and primary text
on each gradient stop. The gradient stops matter because
the outgoing bubble paints the gradient itself: the
example gradient leaves primary text at 3.93:1 on its pink
stop in the dark scheme and 3.47:1 on its purple stop in
the light scheme, which the warning now names. Every
directed accent choice passes all checked pairs on both
schemes, so a warning only appears when a hex override or
gradient actually breaks one.

Known contrast gaps, kept because the native palette is
pinned to WhatsApp's measured values: faint text
(timestamps and captions) measures 3.63 / 3.65 on the
panel and 1.98 / 3.29 on the outgoing bubble, below the
4.5:1 body floor; the light accent measures 2.77:1 on
the app ground, below the 3:1 UI floor; the light warning
yellow measures 1.86:1 on the panel and is only used as
an icon tone beside text, never as text itself.

## Motion

The Advanced Animations switch is the reduced-motion
control: off lands every spring run on its end state in
the same frame, rests the spinner, typing dots, recording
pulse, ringing ring and pin shake, and stops their
repaints. The contract is in [docs/MOTION.md](MOTION.md).
The operating system's reduced-motion preference is not
read yet; the in-app switch is the only input.

## Text scaling and truncation

There is no in-app zoom; scaling belongs to the operating
system, and the layout is built in points so OS display
scaling scales text and targets together. Long names
truncate with an ellipsis inside their row or chip instead
of pushing controls off screen, and the full name stays
available on hover where the surface truncates it.

## Not yet verified

No screen reader pass has been run against a packaged
build, so the widget-info labels above are implemented
and unit-visible but not yet confirmed end to end with
NVDA, VoiceOver or Orca. Tab order follows egui's widget
order per surface; arrow-key navigation exists in the
composer mention list, in popup menus, in the chat list
and in the Calls, Status, Communities and Settings
panels; other surfaces keep Tab order. In the emoji and
sticker pickers, ArrowDown from the search field enters
the grid at its first cell and the arrows then walk the
grid by column, clamping at its ends.

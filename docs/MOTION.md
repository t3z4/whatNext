# Motion

How whatNext moves, and why. The implementation lives in
`crates/ui-kit/src/motion.rs` (the spring runs, presets and
geometry morphs) and `crates/ui-kit/src/anim.rs` (the surface
helpers built on them). This document is the design contract
those modules implement.

## Philosophy

Motion explains spatial relationship. A surface morphs from
the thing that opened it (its anchor button, its row, its
previous geometry) toward its resting geometry, so the eye
tracks one object changing shape instead of one shape
vanishing and another appearing. Nothing fades in place as a
substitute for travel, and nothing moves on a linear ramp.

Every run is a damped spring evaluated in closed form from
its start value and velocity. That buys three properties a
fixed-duration tween cannot offer:

- Interruptibility. Closing a popup mid-entrance, reversing
  the profile dock mid-glide, or flipping a hover state
  retargets the spring from its current value and velocity.
  Direction changes keep their momentum instead of jumping
  or restarting from a dead stop.
- A soft landing. A spring decelerates into its seat with a
  long tail instead of stopping hard at a deadline, which is
  what made the previous tweens read as stiff.
- Frame-rate independence. The value at a time is exact at
  30, 60 or 144 Hz and after a dropped frame, because it is
  a function of absolute time, not an integration step.

Presets (`Spring::SNAPPY`, `GENTLE`, `SUBTLE_BOUNCE`, `EXIT`,
`HOVER`, `PRESS`) are tuned so each surface family settles
near the WhatsApp duration span it already used (the tokens
in `motion::dur`, sourced from WhatsApp Web's stylesheet):
menus and popups near 200 ms, modals and panel drills near
300 ms, exits shorter than entrances so closing feels
decisive. Selection seats (the rail disc, the bottom-bar
pill) use the subtle-bounce preset, whose small overshoot
reads as one object travelling between icons.

Repaint discipline: a running spring requests the next
display frame and nothing else. A timed wake
(`request_repaint_after`) caps a run below the refresh rate
and drifts against vsync, which steps the motion visibly;
the previous system did exactly that (50 ms wakes on panel
slides, 16 ms on popups), and
that pacing, more than any easing curve, was the stiffness.
When nothing is moving, nothing requests repaints. A run
counts as settled once its remaining travel is under a
tenth of a percent of its span, so a pixel-scale glide (the
dock width, a card width) stops repainting when the rest of
its travel is sub-point instead of chasing an absolute
thousandth-of-a-point error.

The Advanced Animations switch governs everything: off lands
every surface in its end state on the same frame, app-wide,
including popups and washes. Loading has no skeleton
screens or glimmer at all, like WhatsApp: a spinner
where native shows one, plain tile surfaces elsewhere,
content when ready. The switch is published into the
egui context once per frame; every helper reads it.

## Pointer contract

Cursor and tooltip behaviour is pinned in one place
(`theme::apply_visuals`), not left to egui defaults: plain
labels keep the arrow and do not drag-select, tooltips wait
for the pointer to rest half a second and then follow across
neighbouring controls inside a short grace window, rows keep
the arrow like native, buttons and links wear the pointing
hand (stock egui buttons included, through the visuals
interact cursor), and drag surfaces (the poll grip, the map, the photo
editor stage) wear the grab family for the whole drag.

## What deliberately does not move

WhatsApp itself cuts instantly in a few places, and so does
whatNext: switching chats, a message arriving or being sent,
a badge count changing. Animating those would be invention,
not parity. The call overlay also appears directly, as the
native call surface does; its controls use the shared hover
and press springs.

## Surface inventory

Audited 9 December 2026. "Before" is the mechanism found;
"now" is the spring treatment.

| Surface | Before | Now |
| --- | --- | --- |
| Menus, context menus, kebab popups | 200 ms bezier tween, 16 ms repaint timer | Snappy spring morph from the anchor, vsync repaint, interruptible exit |
| Dialogs and modals (confirm, update, theme, sticker pack, Share a thought family) | 300 ms bezier tween, 16 ms timer | Gentle spring, rise and fade together, interruptible |
| Account popup, bug center popup, location dialog, camera dialog, contact and label pickers, status composer and viewer, media viewer | Popup tween as above | Snappy spring morph from the anchor |
| Emoji and sticker picker | 200/150 ms tween at 20 fps repaint cap | Spring on the same spans, vsync repaint, interruptible retarget, underlay fades with the panel, clicks absorbed while exiting |
| Left-panel page drills (settings, profile, business, privacy sub-pages) | 300 ms slide at 20 fps repaint cap | Spring slide, vsync repaint, slight settle past the seat |
| Settings page crossfade | 180 ms tween at 20 fps cap | Spring, vsync repaint |
| Profile dock (drawer) width | egui value tween, dead-stop reversal | Spring glide, velocity-continuous reversal |
| Rail selection disc | Instant teleport between icons | Subtle-bounce morph in and out per seat |
| Bottom-bar selection pill | Instant teleport | Subtle-bounce morph |
| Toast snackbar | Slide-in tween, instant vanish on dismiss or expiry, width jump between notices | Spring in, morph-out exit, card width morphs between notices |
| Hover, press and press-scale washes | egui bool tweens, restart on flip | Hover and press springs, velocity-continuous flips; the WDS press dip on the app button, header circles, chips and icon-button washes; one chained wash fill for menu, radio, checkbox, list, rail, settings, profile, label and call rows (glass washes take the stronger of their hover and press alphas), so releasing a press or dragging off a held row never snaps, and selected rows, the selected rail disc and the selected bottom-bar pill step on hover and press like every other control, and the bottom tabs and floating action buttons wear the shared focus ring; text fields and the search pill wear a quiet hover ring under the pointer (the accent ring still owns focus), the password reveal eye and search clear disc wash, step and dip like the other icon controls, the video transport buttons wear the viewer stage button treatment with the seek knob holding its size through a scrub, and drag surfaces wear their drag cursors for the whole drag (poll grip, map pan and pin, photo editor crop, pen and element tools) |
| Switch thumb, composer mic/send swap | egui bool tweens | Snappy spring |
| Composer stack height, recording bar, scroll-to-bottom reveal | egui value tweens | Spring scalar |
| Skeleton glimmer | WA 1 s ease-in-out, repainted at 20 fps | Same WA glimmer, vsync repaint; static mid tone when animations are off |
| Typing indicator | Staggered sine wave, 33 ms timer | Unchanged (activity indicator, not a transition) |
| Recording bar, ringing-call ring, spinner | Recording bar froze after its entrance (no wake); ring repainted every display frame; spinner literals at the call site | All paced on named cadence tokens in `motion.rs`; the recording bar wakes while mounted so timer and levels stay live, the ring and spinner wake on a 50 ms cadence |
| Locate jump (search, starred) and scroll-to-bottom | Programmed scroll on local literals, highlight fade ignoring the Animations switch | One shared scroll travel; Animations off cuts straight to the target and the highlight wash rests steady with a single end wake |
| Chat open, message send and receive, badge counts | Instant, like native | Instant, like native |
| Call overlay, app lock screen | Instant appearance, shared washes | Instant appearance, shared spring washes; the code prompt popup morphs like other popups |

## Cost

A spring evaluation is one exponential and at most one
sine/cosine pair, cheaper than the cubic-bezier solve it
replaces. The probe in `motion.rs`
(`cargo test -p ui-kit motion_cost -- --ignored --nocapture`)
prints the measured per-evaluation cost of each. Surfaces
only evaluate while moving, and only request repaints while
moving, so an idle window pays nothing.

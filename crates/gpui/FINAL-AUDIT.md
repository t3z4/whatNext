# GPUI final audit protocol

Preparation document, written at batch 154 against `gpui`
head `ccd769859`. Checked parity stands at 94/110. The
sixteen open items are 18, 30, 35, 43, 58, 65, 83, 86,
90, 91, 92, 96, 97, 101, 109 and 110. This file is the
protocol for the final audit and the map from each open
item to the evidence that closes it. It checks nothing
by itself: an item is checked only in PARITY.md, only
when its closing evidence below exists and is recorded
there with the head it was proven on.

Companion files: PARITY.md is the ledger, DEVICE-TEST.md
is the owner device sitting (Windows first, then Fedora),
OWNER-CAPTURE.md is the native reference frame list, and
RELEASE.md is the rehearsal and promotion checklist.
This protocol does not replace any of them; it orders
them and names what each one can and cannot prove.

## Ground rules

- Live tests run against the owner's second number only,
  never any other number, on the separate `gpui` account
  slot. The shipping app is never unlinked to make room.
- Demo data is English, labelled, and reachable only
  behind the explicit `--demo` flag. No demo frame, demo
  roster, or fixture call stands in for a live proof.
- No status rises without evidence that matches its
  label. Static reading is UNVERIFIED. A pass claimed
  loosely moves parity less than a failure recorded
  plainly with a screenshot or recording.
- Every proof names its head SHA, its platform, and its
  limits. A pass on one operating system never checks
  the other operating system half of an item.
- Heavy work (build, test, gate, capture runs) runs on a
  worker box or the owner device, never on the
  coordinator VM. One combined check at the end of a
  repair batch, not one build per finding.
- Staging and main stay untouched until the owner orders
  promotion. Promotion is a pull request merge, never a
  cherry-pick.

## Phase 1: backend to frontend map, both directions

The audit starts from a complete map, not from the
surfaces that happen to look finished.

Forward direction, backend to frontend:

- Enumerate every command and event in the backend
  contract at the audit head (the batch 153 audit
  counted 157 commands; recount, do not reuse the
  number). For each one, name the live adapter path in
  `crates/gpui/src/live.rs`, the port surface in
  `crates/gpui/src/backend.rs`, and the screen or row
  that paints its result or dispatches it.
- Every contract command with no frontend path is a
  finding: either a surface is missing, or the command
  is deliberately unused and the map says why.
- Every backend event with no surface reaction is a
  finding of the same kind. Receipts, presence, typing,
  roster changes, and archive write-through each name
  the paint they move and the restart behaviour that
  proves they persisted.

Reverse direction, frontend to backend:

- Enumerate every control every surface paints: buttons,
  rows, menu entries, switches, pills, gestures. Each
  one names exactly one backing: a port dispatch, a
  navigation, a mode change, a local persisted
  preference, or an honest unavailable line that states
  the missing contract up front.
- A control whose only answer is a bare toast, a dead
  tap, or a spinner that never settles is a defect, not
  a gap. A disabled control that states its reason is
  an honest boundary; it is recorded as a gap beside
  the item, never counted as parity.
- Settings rows are audited against persistence: flip
  the lever, restart, read it back. A row that paints
  but does not round-trip is a defect.

The map itself is the deliverable of this phase: one
table, command or control on the left, backing and
evidence on the right, gaps named in place. Later
phases audit against this table, so a surface nobody
mapped cannot slip through as assumed.

## Phase 2: skeptical parallel audit

- Auditors are not the authors of the lanes they audit.
  Each lane gets an independent reader whose job is to
  falsify the standing verdict, not to confirm it.
- Lanes run in parallel over disjoint item sets, split
  by surface family (shell and chat list, conversation
  and composer, status and channels, communities and
  calls, business, settings and account, platform and
  primitives, live and archive, release). One writer per
  repair batch; auditors never edit the code they are
  judging in the same pass.
- Each auditor re-derives the verdict from the code at
  the audit head and the evidence in PARITY.md, then
  tries the counterexamples: empty state, error state,
  offline, long unbroken text, narrow window, light
  scheme, restart, a second account, a chat with no
  photo, a group with no admin rights.
- Findings are ranked by what the owner would see or
  feel: a wrong paint, a dead control, a lost message,
  a stutter. Style preference with no visible effect is
  not a finding.
- Every finding lands as one of: real defect (fix lane,
  before and after evidence), honest boundary (missing
  contract or asset, recorded beside the item), or not
  a defect (the counter-evidence is written down so the
  next auditor does not re-litigate it).
- The repair batch is reviewed backwards at roughly
  every 30 percent, fixed in a follow-up batch, and
  checked once at 100 percent on a worker box. No item
  rises on the repair author's word alone; the auditor
  who filed the finding, or another independent reader,
  confirms the fix against the same evidence shape that
  exposed it.

## Phase 3: 1:1 parity against the native reference

- Slicing is 1:1 WhatsApp native, no custom design
  where WhatsApp has a form. Where WhatsApp has no
  form, the surface says so and paints the honest
  boundary instead of inventing one.
- Each surface pairs against a frozen native frame at
  the same framing, scored with the anatomy gate:
  anatomy at most 2.00 percent, worst band at most
  4.00 percent, at least 90 percent of seats within
  2 pt and none over 4 pt, mask at most 50 percent of
  scope. Text content is masked; anatomy, seats, and
  tokens are what the gate judges, so demo language
  never blocks a surface and never excuses one.
- Variants are recorded separately from the checked
  core: desktop and mobile, light and dark, portrait
  single pane and two pane. A checked core with an open
  variant says so in PARITY.md; the variant closes only
  on its own paired frame, from OWNER-CAPTURE.md for
  phone and desktop native frames and from the device
  sitting captures for the app window itself.
- Icon seats are measured per path on the shared grid.
  A glyph with no lawful asset source is never traced
  or substituted with a nearer silhouette from another
  family; it waits for an asset drop and the item stays
  open (item 96 is the standing example).
- Before and after frames share one framing at full
  height. A screenshot taken at a different size or
  scroll position proves nothing about the change.

## Phase 4: no mock on the main path

- Default launch is the live shell. Demo data stands
  behind `--demo` alone: no environment variable opens
  it, no pairing screen links to it, and a build
  without the `whatsapp` feature refuses the live start
  on the failed-start panel instead of painting a fake
  session.
- Search the tree for fixture, fake, placeholder, dummy,
  sample, and TODO spellings on production paths. Every
  hit is either test-only, demo-only behind the flag,
  or a defect. Fixture-backed captures say so at their
  seed; none paints fixture data as a live account.
- No invented metrics, counts, testimonials, or
  placeholder copy as final. An empty state names its
  cause; a loading state is the one centred spinner
  with no skeleton rows pretending to be content.
- Unavailable is a first-class paint: where the
  contract, the asset, or the platform API does not
  exist, the surface states the limit in place, in
  English and Indonesian, over the native anatomy, with
  the recourse the contract does carry (block,
  unfollow, open on the phone) still reachable.

## Phase 5: performance under load

Measured on a real window with a named GPU adapter, and
on the data path with the shared fixtures. A software
adapter (llvmpipe, swrast) produces honest numbers that
prove nothing about a GPU; the adapter name stands
beside every cadence number or the number is discarded.

- Frame cadence: the opt-in frame probe
  (`WHATNEXT_GPUI_FRAME_PROBE_SECS=10`) on the demo
  build and on the linked build, full screen, recording
  frames, fps, interval median, p95, p99, max, viewport,
  and adapter. Items 18 and 91 close on this plus the
  scroll rows below, not on the probe alone.
- Scroll: the longest real chat list and one long
  conversation, fast, both directions, wheel and
  scrollbar drag, watching for stutter, blank rows, and
  late avatar pop-in past the loading disc.
- Data load: the 10,000 row fixture on both the GPUI
  side (`--bench`) and the egui side
  (`bench_10k` example), same fixture, asymmetry named
  where the two sides measure different things. Archive
  search, jump to date, and roster seed after restart
  run against a real archive, not an empty one.
- Startup, idle, memory: cold launch to first paint,
  roster paint from the slot archive after restart with
  no history replay wait, idle CPU with the window open
  and linked, and resident memory after the long scroll.
  Each number names the machine; a number without a
  machine is an anecdote.
- Load behaviour, not only speed: reconnect after
  sleep and wake, a burst of incoming messages while
  scrolled up, media download while typing, and a call
  while a download runs. The pass shape is that nothing
  is lost, duplicated, or reordered, and the window
  stays responsive through it.

## Phase 6: every platform

- Windows x86_64 first, because the owner is on Windows
  now: the full DEVICE-TEST.md Windows sitting, W1 to
  W18, on the release build with the `whatsapp` feature.
- Fedora second, same rows: Wayland first, then X11 if
  the machine offers it, fractional scaling, the Linux
  tray and notification backends, a second GPU adapter.
- Linux arm64 and macOS arm64 stand on the rehearsal
  workflow legs for build and packaging proof. Runtime
  proof is separate: item 92 names the Windows and
  macOS runtimes, and the macOS half stays open until a
  macOS runtime actually runs, whatever Windows and
  Fedora prove. No owner macOS device stands behind
  this protocol today, so that half is expected to be
  the last platform gap standing, and it is recorded
  as such rather than rounded away.
- Display scaling at 100, 125, and 150 percent, resize
  from full screen to the narrowest window and back, in
  dark and light, on each desktop platform the sitting
  covers.
- Accessibility on the operating system, not only in
  the facade: Narrator on Windows, Orca on Fedora,
  contrast themes and reduced motion on and off, focus
  order following the visual order (item 101).

## The sixteen open items and their closing evidence

Device and live items, closed or moved by the
DEVICE-TEST.md sitting:

| item | open core | closing evidence |
|---|---|---|
| 18 | GPU scroll and frame time; the 10,000 row bench is CPU proof only | W5 frame probe lines whole with the adapter named, plus W6 scroll pass on the longest real list and conversation; F2 repeats both on Fedora |
| 30 | IME composition proven in the composer core, never on a device | W8 with a real Windows input method (compose, move inside marked text, commit once, Esc cancels, send never fires mid-composition); F2/F3 with fcitx5 or ibus on Wayland and X11 |
| 35 | Recording surface and waveform stand, no device microphone has sent a note | W9: record with the real microphone, waveform moves, playback intelligible, note arrives and plays on the second number's phone |
| 65 | Call stage paints over the fixture; live media, camera, and OS audio unproven | W10: voice then video call with the second number, one minute each, mute and camera toggles settle, ending returns to the chat |
| 86 | Pair code tiles and passkey gate paint and dispatch; no live event proven | W13 on a fresh slot state without unlinking the daily slot, recording what the phone accepted; skipped rather than unlinking anything in daily use, and a skip keeps the item open |
| 90 | Tray, notification planner, deep link, and autostart tested; close-to-tray residence off for want of a window hide API, Windows and macOS tray runtime unproven | W11 and W12 record exactly what minimise, close, notification click, and autostart do on Windows; F5 repeats under the Fedora desktop; a residence gap found here is a fix lane, not a wording change |
| 91 | Every shot is a CPU headless raster; no GPU frame time, startup, or idle CPU measured | W5 probe plus W7 animation cadence and W15 scaling, with adapter, startup, and idle numbers from phase 5 recorded beside them |
| 92 | Windows and macOS backends and packaging stand in tree; neither runtime proven on its OS | The Windows sitting as a whole closes the Windows half; the macOS half closes only on a real macOS run and stays open until then |
| 97 | Avatar facade and photo states tested, poll voter seat included; no live profile photo end to end, tint slot assignment unproven against native | W4: every seat paints the landed photo (chat list, header, group sender, poll voter, own settings photo), no-photo contacts paint the tinted silhouette, no seat flashes a silhouette while its photo loads; tint assignment checked against the native frame where one stands |
| 101 | Roles, labels, focus registry, animations gate, increase contrast, and system preference detection wired and tested; no screen reader run or full focus order audit | W14 Narrator through chat list, conversation, and settings, contrast and reduced motion followed or the gap recorded; F6 Orca repeat |

Contract and asset items, which no device sitting
closes. A screenshot records their standing, nothing
more:

| item | open core | closing evidence |
|---|---|---|
| 43 | Five account doors (security notifications, two-step, change number, account info, delete account) end at phone-managed unavailable lines; no backend contract exists | A contract for each door in the port, the live adapter dispatch with settlement tested, and a live run against the second number; OWNER-CAPTURE account frames close only the anatomy half meanwhile |
| 58 | No channel report in the contract, the vendored protocol library, or any pinned MEX operation; the page paints its honest notice with block and unfollow recourse | A filing operation that exists upstream or in the contract, wired with settlement and rollback tested, then filed live against a channel the owner can report; guessing an undocumented encoding is not evidence |
| 83 | Orders read live; order placement stands behind an undocumented products string, status updates and payments have no operation at all | Documented or upstream-wrapped operations for placement, status update, and payments, wired and settled in test, then exercised live; the cart and payments pages keep stating the limit until then |
| 96 | Updates tail and resting communities outline phone forms have no repo or frozen asset; full icon set has no per-icon native diff | An asset drop carrying both forms in the native family, seats measured per path in both states and schemes, plus the per-icon diff against native frames; tracing or substituting another family's glyph never closes it |

Release items, closed last and only in order:

| item | open core | closing evidence |
|---|---|---|
| 109 | Daily use without falling back to the egui app; GPU window, device IME, device microphone, and release assets still open | W18: the GPUI build as the only client for a full day, every fallback written down with its reason, an empty list being the result; plus W2 restart, W3 send and receive, and W17 sleep and wake on the same head |
| 110 | The GPUI workflow is a manual rehearsal lane that publishes nothing; no verified release assets stand, egui v0.2.0 is the usable fallback | The RELEASE.md rehearsal dispatch run whole (`platform` input `all`, four legs green), artifacts downloaded and `SHA256SUMS` verified as downloaded, run URL, ref, and head recorded in PARITY.md, with the unsigned and unrehearsed-format limits stated beside the result |

## After 110: promotion, release, replacing egui

110 checked is not shipped. The order after the last
item closes:

1. Freeze. The head that closed 110 is recorded, the
   final audit map and findings are closed or recorded
   as honest boundaries, and docs are brought current in
   the same change set (see the stale list below).
   Nothing new enters the promotion change set after
   the freeze except a defect the audit itself exposed.
2. Owner orders promotion. Staging and main move only
   on that order, by pull request merge from `gpui`,
   never by cherry-pick, and the tree on the target
   branch is verified to actually contain the frozen
   head after the merge.
3. Promotion change set, one deliberate swap per
   RELEASE.md: the GPUI binary takes the `whatnext`
   name and exactly one crate builds the product name;
   `crates/gpui` becomes a default workspace member and
   the egui crate leaves the default set in the same
   change; every release build points at the GPUI crate
   with `--features whatsapp`, including the Linux PGO
   script retrained and re-measured for the GPUI binary;
   the rehearsal workflow retires or folds into the tag
   workflow so two release lanes cannot drift.
4. Packaging and updater continuity under the shipping
   names: Linux binary, RPM, .deb, and AppImage, the
   Windows installer, the macOS binary, bundle, and DMG,
   desktop entry, icons, and license texts, with the
   .deb Depends list re-measured against the GPUI binary
   and signing and notarization named as limits until
   they are rehearsed. Asset names stay byte-identical
   to what installed clients resolve, legacy aliases
   included, until their retirement is its own decision.
5. Account and archive migration, decided by the owner
   before the swap ships: adopt the egui slots and
   archive in place, copy them into GPUI slots, or
   document a fresh pairing, with a tested upgrade from
   a real egui data directory for the chosen path.
   Nobody re-pairs or loses history by surprise.
6. Release. The release rehearsal passes on the GPUI
   binary under the canonical names, then a version tag
   builds all four platforms, the published
   `SHA256SUMS` and its signature verify against the
   downloaded assets, and an update from the last egui
   release to the first GPUI release is proven end to
   end before the release is announced.
7. Replacing egui in daily use. The GPUI build becomes
   the only client; the egui build stays installable as
   the fallback until the first GPUI release has run
   daily without a fallback entry, then the egui crate
   is retired in its own change with the docs saying so.
   README status, install and development docs, and the
   release notes say GPUI ships, with known limits
   named, in the same change as the swap, never before
   it and never after it.

Until step 7, the honest sentence stands: the GPUI
rewrite is not shipped yet and is not what the
installers contain.

## Stale documentation found while preparing this file

Checked at head `ccd769859` against PARITY.md through
batch 153. The REWRITE.md, README.md, and batch label
entries below are fixed in the same change that lands
this file; the ARCHITECTURE.md entry remains for the
next change that touches it, or the freeze change set at
the latest. Stale docs are a defect, not a footnote.

- `crates/gpui/REWRITE.md` still states the plan at
  batch 30: item 7 says 310 headless shots stand with
  no native pair yet and live QR pairing is still owed.
  Both are stale: anatomy pairs stand behind the
  checked items and QR pairing is proven live in the
  ledger. Its opening line also promises a match at
  pixel level, where the adopted gate is the anatomy
  gate above. Rewrite the state section to the batch
  152 recount or retire the file into this protocol.
  Fixed in this change: state now reads batch 154.
- `crates/gpui/README.md` closing paragraphs say live
  QR pairing, roster, receipt, and restart proof stand
  UNVERIFIED, that no native-reference pair stands
  behind the shots, and that no surface stands proven
  1:1. The ledger records the opposite for the checked
  core: pairing with a 193 chat roster, receipts on the
  wire, archive restart seed, and 94 items checked on
  anatomy plus backing. The GPU window and live wire
  limits in the same paragraphs are still true and must
  survive the correction. Fixed in this change, with the
  GPU and live wire limits kept.
- `crates/gpui/ARCHITECTURE.md` module list names about
  a dozen modules; the crate now carries many more
  (business, calls, channels, communities, settings,
  avatar, icons, accessibility, i18n, platform, desktop,
  storage, update, voice, media, search, new chat, photo
  editor, custom theme, app lock, and others), and its
  batch rule (10 to 20 commits, pause, merge) predates
  the current production method of large batches with a
  backward review and one combined check. Refresh both
  lists from the tree at the audit head.
- `crates/gpui/PARITY.md` verdict table still frames
  itself as summarising the log through batch 57 and
  the lanes after it, while the count it carries is the
  batch 152 recount. The numbers are current; the
  framing sentence is not. Fixed in this change.
- `crates/gpui/DEVICE-TEST.md` and
  `crates/gpui/OWNER-CAPTURE.md` both date their counts
  to batch 152. The count is unchanged after batch 153,
  so this is a label refresh, not a correction, and it
  should ride with the next edit to either file rather
  than a change of its own. Label refreshed to batch
  154 in this change.
- Root `README.md` and `crates/gpui/RELEASE.md` were
  checked and stand current: both say plainly that the
  GPUI app is not shipped and the installers contain
  the egui app, which remains true until step 7 above.

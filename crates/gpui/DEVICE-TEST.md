# Owner device test checklist

One sitting per operating system, owner device only. This
checklist is the device stage for the GPUI rewrite: the
proofs no worker box can stand, because each one needs a
real window, a real GPU, a real microphone, an OS input
method, an OS tray, or a live linked account. Checked
parity stands at 94/110 after batch 154 (the batch 152
recount, unchanged through batch 153). The sixteen open
items are 18, 30, 35, 43, 58, 65, 83, 86, 90, 91, 92, 96,
97, 101, 109 and 110, and this sitting speaks to most of
them, never to all of them:

- Device and live items this checklist can close or move:
  18 (GPU scroll), 30 (IME), 35 (microphone), 65 (live
  call media), 86 (pair code and passkey), 90 (tray and
  notifications), 91 (GPU window), 92 (Windows runtime
  half), 97 (live profile photo) and 101 (accessibility
  on the OS).
- Items no device sitting closes: 43 (account doors with
  no backend command), 58 (channel report with no
  contract), 83 (order placement and payments with no
  contract) and 96 (the updates tail and resting
  communities outline phone icon forms, which have no
  asset in the repo; tracing them is not slicing). A
  screenshot can record their standing, nothing more.
- Release items 109 (daily use replacing the egui app)
  and 110 (verified release assets) close only after the
  device results land and the rehearsal dispatch in
  RELEASE.md runs; this checklist feeds both, it is not
  either one.
- Item 92 also names the macOS runtime. No owner macOS
  device stands behind this checklist, so that half stays
  open whatever Windows and Fedora prove.

Native reference frames are a separate list:
OWNER-CAPTURE.md. Take those in the same week if possible,
but do not mix the two folders.

## Rules for every sitting

- Live tests run against the owner's second number only,
  never any other number. The GPUI build pairs on its own
  `gpui` account slot, separate from the shipping app's
  slot; do not unlink the shipping app to make room.
- Record before starting: the branch and head SHA under
  test, the OS name and build, the display size, scale
  percent and refresh rate, and the GPU adapter name the
  OS reports. A frame cadence number without the adapter
  name proves nothing about a GPU.
- A test passes only on what the window actually did.
  Write the failure down as seen, with a screenshot or a
  screen recording where the row asks for one; a failure
  recorded plainly moves parity further than a pass
  claimed loosely.
- Demo data is for the frame probe and layout rows only.
  Every live row runs the linked build below, and no demo
  frame stands in for a live proof.

## Windows first

The owner is on Windows now, so this pass runs first and
the Fedora pass repeats the same rows later.

### Prerequisites, once

- Rust stable through rustup, with the MSVC toolchain:
  `rustup default stable-x86_64-pc-windows-msvc`.
- Visual Studio Build Tools with the "Desktop development
  with C++" workload.
- CMake and Strawberry Perl on PATH
  (`winget install Kitware.CMake`,
  `winget install StrawberryPerl.StrawberryPerl`).
- OpenSSL from vcpkg, because the release profile builds
  SQLCipher against it, the same setup the release
  workflow uses:

```powershell
vcpkg install openssl:x64-windows
$dir = "$env:VCPKG_INSTALLATION_ROOT\installed\x64-windows"
$env:OPENSSL_DIR = $dir
$env:OPENSSL_LIB_DIR = "$dir\lib"
$env:OPENSSL_INCLUDE_DIR = "$dir\include"
```

`docs/DEVELOPMENT.md` at the repo root carries the same
list with the doctor script that names a missing piece.

### Build and run

From the repo root, in the shell that holds the OpenSSL
variables above:

```powershell
cargo run --release -p gpui-app --features whatsapp
```

The first build takes a while; that wait is not a test
result. The window opens on the connect screen until the
`gpui` slot links. For the demo rows only:

```powershell
cargo run --release -p gpui-app -- --demo
$env:WHATNEXT_GPUI_FRAME_PROBE_SECS = "10"
cargo run --release -p gpui-app -- --demo
```

### Windows rows

| id | test | pass looks like | opens item |
|---|---|---|---|
| W1 | Cold launch, then pair by QR from the second number's phone | Connect screen paints, QR scans, roster loads, chat list paints with real names and photos | 86, 92, 97 |
| W2 | Restart the app after pairing | Roster paints from the slot archive with no new QR and no history replay wait | 92, 109 |
| W3 | Send and receive one text, one photo and one reply with the second number | Each lands both ways, ticks advance to delivered and read | 92, 109 |
| W4 | Profile photos end to end: chat list, conversation header, group sender seat, poll voter row after View votes, own photo in settings | Every seat paints the landed photo; a contact with no photo paints the tinted silhouette; no seat flashes a silhouette while its photo loads | 97 |
| W5 | Frame probe on the demo build, 10 seconds, window at full screen | `frame_probe_*` lines print; record frames, fps, interval median, p95, p99, max, viewport and the adapter name | 18, 91, 92 |
| W6 | Scroll the longest real chat list and one long conversation, fast, both directions, mouse wheel and scrollbar drag | No visible stutter, blank rows or late avatar pop-in past the loading disc | 18, 91 |
| W7 | Animations: open and close a chat, the drawer, a dialog and the emoji picker, several times | Motion runs at display cadence with no hitch on the first open | 91, 101 |
| W8 | IME composition in the composer with a real input method (for example Microsoft Pinyin or Japanese IME): compose, move inside the marked text, commit, cancel with Esc | Marked text paints underlined in place, commit lands once, cancel leaves nothing, the send button never fires mid-composition | 30 |
| W9 | Record a voice note with the real microphone, play it back, send it to the second number | Waveform moves while recording, playback is intelligible, the note arrives and plays on the phone | 35 |
| W10 | Voice call then video call with the second number, one minute each, mute and camera toggles | Audio both ways, video both ways, toggles settle, ending the call returns to the chat | 65 |
| W11 | Tray and notifications: minimise, close the window, receive a message from the second number, click the notification | Record exactly what happens at each step, including whether close keeps the app resident; the notification opens the right chat | 90 |
| W12 | Autostart: enable it in settings, sign out and back in | The app starts once, on the linked slot, with no second window | 90, 92 |
| W13 | Pair code path on a fresh slot state if one is available without unlinking the daily slot, and the passkey gate if the account offers it | Record what the phone accepted; skip rather than unlink anything in daily use | 86 |
| W14 | Accessibility: Narrator through the chat list, one conversation and settings; Windows contrast themes and reduced motion on and off | Every stop reads a name and state, focus order follows the visual order, the app follows the OS choices or the gap is recorded plainly | 101 |
| W15 | Display scaling at 100, 125 and 150 percent, resize from full screen to the narrowest window and back | No clipped rows, doubled text or layout jump at any scale; the narrow window takes the single pane form | 91, 92 |
| W16 | Capture the app window at desktop size in dark and in light, chat list plus open conversation, then the narrow window in both schemes | Four original PNGs, named `device-windows-desktop-{dark,light}.png` and `device-windows-narrow-{dark,light}.png` | variant record for 96, 97, 98, 99 |
| W17 | Sleep the machine for five minutes with the app open, wake it, send a message | The session reconnects by itself and the message lands | 90, 109 |
| W18 | Use the GPUI build as the only client for the rest of the day | Every fall back to the shipping app is written down with its reason; an empty list is the result item 109 needs | 109 |

## Fedora pass

Same rows, second sitting. The point of repeating them is
the platform half: Wayland against X11, fractional
scaling, the Linux tray and notification backends, and a
second GPU adapter.

### Prerequisites, once

```bash
sudo dnf install -y gcc gcc-c++ make cmake perl clang clang-devel \
  alsa-lib-devel pipewire-devel libxkbcommon-devel \
  libxkbcommon-x11-devel wayland-devel mesa-libGL-devel \
  gtk3-devel opus-devel pkgconf-pkg-config systemd-devel \
  openssl-devel
```

Rust stable through rustup, the same toolchain file the
repo carries. `docs/DEVELOPMENT.md` names the doctor
script for a build that fails on a new machine.

### Build and run

```bash
cargo run --release -p gpui-app --features whatsapp
WHATNEXT_GPUI_FRAME_PROBE_SECS=10 cargo run --release -p gpui-app -- --demo
```

### Fedora rows

| id | test | pass looks like | opens item |
|---|---|---|---|
| F1 | Launch and pair on the `gpui` slot, then restart | Same pass shape as W1 and W2 on this OS | 86, 92, 97 |
| F2 | The full W3 to W10 set: messages, photos, frame probe, scroll, animations, IME (fcitx5 or ibus), voice note, calls | Same pass shape per row; record the adapter name beside the probe lines, and say plainly if it reads llvmpipe or swrast, which proves no GPU claim | 18, 30, 35, 65, 91, 97 |
| F3 | Wayland session first, then an X11 session if the machine offers one: launch, resize, IME, tray, notifications in each | Record which session each result came from; a row that only passes on one session says so | 30, 90, 92 |
| F4 | Fractional scaling at 125 and 150 percent on Wayland, then 100 percent | Text stays sharp, no clipped rows, the window keeps its logical size across the change | 91, 92 |
| F5 | Tray and notifications under the desktop in use, close and minimise, message from the second number, click through | Same record shape as W11, naming the desktop environment | 90 |
| F6 | Accessibility: Orca through the chat list and one conversation, system contrast and reduced motion settings | Same pass shape as W14, or the gap recorded plainly | 101 |
| F7 | Capture the app window at desktop size in dark and light, then narrow in both | Four original PNGs, named `device-fedora-desktop-{dark,light}.png` and `device-fedora-narrow-{dark,light}.png` | variant record for 96, 97, 98, 99 |
| F8 | Suspend and resume with the app open, then send | Same pass shape as W17 | 90, 109 |

## Recording the results

Send back one table per sitting, plus the capture files
as originals. A row with no result reads `not run` with
the reason, never a blank.

```text
head: <branch> <sha>
os: <name and build>  session: <Windows / Wayland / X11>
display: <size> at <scale> percent, <refresh> Hz
adapter: <GPU adapter name as the OS reports it>

id  result        evidence
W1  pass          roster of N chats painted, photo seats filled
W5  pass          frame_probe lines pasted whole
W8  fail          marked text lost on Esc, recording attached
...
```

Each result lands in PARITY.md against its item before
any item is checked. A pass on one OS never checks the
other OS half of an item, and the macOS half of item 92
stays open until a macOS runtime actually runs.

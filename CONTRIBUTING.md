# Contributing to whatNext

Thank you for helping build whatNext. This guide explains how to set up
the project, run the checks, and open a pull request that is easy to
review.

By contributing, you agree that your work is licensed under the
project's MIT license (see [`LICENSE`](LICENSE)).

---

## 1. Module map

The workspace splits the client side from the frontend. The rule that
keeps the split clean: the UI crate never talks to the protocol library,
and the client crates never draw anything.

### Client side

| Crate | Role |
|---|---|
| `crates/core` | Pure logic, no GUI: data model, theme tokens, credentials, crash reports, rich-message reducers, update logic, debug redaction. |
| `crates/backend` | The `Backend` trait plus the event/command protocol, the real WhatsApp backend, a deterministic fake backend for tests and screenshots, QR encoding, audio, and the panic-containing supervisor. |
| `crates/store` | The app's own chat archive on SQLite, with versioned migrations. |
| `crates/spell` | Composer spell checking shared by both shells: the Hunspell engine wrapper plus the bundled English and Indonesian dictionaries. |
| `crates/video` | Received-video playback shared by both shells: the MP4 demuxer, OpenH264 decode and the worker player. |
| `crates/camera` | Camera capture for video calls, one module per platform behind a single `Camera` API. |
| `crates/macos-url` | macOS delivery of clicked `whatNext://` links to the running app (Apple Events; macOS does not pass them in argv). |
| `crates/features/*` | One crate per native feature: `stickers`. Every feature is compiled in and always present; there is no plugin system and there are no feature switches. Quick replies are not a feature crate: the synced set lives in the store (`crates/store/src/chats.rs`) and is applied by the live business sync and the composer. |

### Frontend

| Path | Role |
|---|---|
| `crates/app` | The egui application; ships the `whatNext` binary. A thin shell over `core`: screens, live session wiring, demo data. |
| `crates/ui-kit` | Pure drawing: widgets, icons, fonts, and theme helpers shared by the app's surfaces, plus the vendored chat doodle tiles both shells paint. It never sees app state or the backend. |
| `crates/gpui` | The GPUI rewrite of the interface, surface by surface behind the same backend and store contracts; parity standing lives in `crates/gpui/PARITY.md`. |
| `crates/app/src/conversation/` | The open conversation: `composer.rs` (input row, send path) and `stream.rs` (day chips, unread divider, scrolling). |
| `crates/app/src/rich_ui/` | Rich message surfaces: `pickers.rs`, `menus.rs`, `poll.rs`. |
| `crates/app/src/settings/` | One module per Settings category; the panel search filters the panel rows only. |

Feature status and known limits are listed in
[`docs/FEATURE-MATRIX.md`](docs/FEATURE-MATRIX.md), and the system
design is described in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).
[`docs/FEATURE-DEV.md`](docs/FEATURE-DEV.md) walks through how a
protocol-visible feature is built layer by layer, with worked examples
from this tree. `scripts/new-feature-checklist.sh <domain>` prints a
checklist for one domain.

## 2. Ground rules

- Be kind and constructive, see [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md).
- One pull request = one intention. Unrelated changes go in separate PRs.
- Every pull request description states **what** changed, **why**, and
  **how it was tested**. UI or design changes include **before and
  after screenshots** so reviewers can see the effect without building
  the change first; a UI PR without them is sent back unreviewed.
- `main` must always build. No direct pushes to `main` or
  `staging`; work flows from short-lived work branches to
  `staging` by pull request, and `staging` is promoted to
  `main` by pull request (see section 8).

## 3. Development setup

One command sets up the environment on each platform:

```bash
git clone https://github.com/t3z4/whatNext
cd whatNext
scripts/setup.sh                   # Linux and macOS (setup.ps1 on Windows)
cargo run -p app                   # the real client (live; links or reconnects an account)
cargo run -p app -- --demo         # offline demo mode with sample data
cargo run -p app -- --live --fake-backend --fake-linked   # scripted live mode
```

Setup installs the system packages below, adds the rustfmt and
clippy components, and ends with a doctor pass;
`scripts/setup.sh --doctor` re-checks the environment any time and
names what is missing before the first compile error does. The
full guide (per-distro tables for Debian/Ubuntu, Fedora/RPM, and
Arch, the fast iteration loop, and the toolchain notes) is
[`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md).

Rust: stable via rustup. The workspace MSRV is 1.85 (declared in the
workspace `Cargo.toml`), but the `app` crate's floor is 1.89
(`crates/app/Cargo.toml`, for `File::try_lock`): on Rust 1.85 to
1.88 the library crates build and the app does not. Development
happens on the current stable.
System packages per OS:

### Linux (Debian/Ubuntu)

```bash
sudo apt-get install -y build-essential cmake perl clang \
  libclang-dev libasound2-dev libpipewire-0.3-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libgl1-mesa-dev libgtk-3-dev libopus-dev pkg-config \
  libudev-dev libssl-dev
```

(The `libclang`/`cmake`/`perl` set is for the protocol library's
native dependencies; the rest is the usual egui/winit set, and
`libopus` encodes voice notes. `libssl-dev` is for SQLCipher and
`libudev-dev` for the hidapi build script; the workflow runner
images preinstall both, a bare machine does not have them.)

### Windows

- Visual Studio Build Tools (Desktop development with C++).
- CMake and Perl (e.g. via `winget install Kitware.CMake` and
  Strawberry Perl) on PATH, the protocol library's native deps need
  them.
- Then `cargo run -p app` from a developer prompt.

The MSVC build above is the release path; its OpenSSL comes from
vcpkg (see the release workflow). A compile-only cross-check of
the Windows target from a Linux host uses the GNU target instead:

```bash
sudo apt-get install -y gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 perl
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc
export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++
cargo check --workspace --target x86_64-pc-windows-gnu
```

There is no system OpenSSL for that target on a Linux host, so
`crates/store` vendors the OpenSSL its SQLCipher build needs for
`cfg(all(windows, target_env = "gnu"))` only; the Linux build and
the MSVC release build are unaffected.

### macOS

```bash
xcode-select --install
brew install cmake perl
cargo run -p app
```

Crate names in this repo are short on purpose:
`core`, `backend`, `store`, `app` (the binary is `whatNext`).

## 4. The checks

Run the checks locally before opening a pull request. CI
(`.github/workflows/ci.yml`) runs the same checks, scoped to the
packages a pull request affects:

- A pull request to `staging` or `main` runs the fast gate:
  formatting, clippy (with `cargo check` in the same job), and
  tests for the affected packages (changed crates plus their
  workspace dependents, selected by
  `scripts/ci/affected-packages.py`; shared ground outside
  `crates/` falls back to the whole workspace). A static job
  checks the module fences in change mode against the pull
  request base (only violations the change itself introduces
  fail it, inherited drift is printed in full), locale
  catalogs, documentation consistency, and that the workflows
  and the local scripts still agree. A documentation only pull
  request runs only the static job.
- Pushes to `main` and version tags run the full matrix:
  workspace-wide clippy and tests, the standalone feature
  combinations, and the Windows, macOS, and ARM test jobs. A
  documentation only push to `main` skips that matrix by path
  filter; a tag always runs it in full. A push to `staging`
  runs the fast gate scoped to the packages that push changed.
- CI does not build the release app. Release builds come only from a
  version tag, through `.github/workflows/build.yml` (section 8),
  so a pull request or a push to `main` produces no artifacts.
- A final `gate` job depends on every other job and is the single
  required check. A new push cancels the superseded run
  for the same pull request or branch push.

The local equivalent, run workspace-wide:

```bash
scripts/check-change.sh --fences-only # module boundary checks for your change
scripts/check-modules.sh              # full audit: boundaries, locales, icons, docs
scripts/check-locales.sh              # locale catalogs
scripts/check-docs.sh                 # documentation consistency
scripts/check-version.sh              # version repeats agree everywhere
scripts/check-icons.sh                # icon pipeline
scripts/check-no-evidence.sh          # no tracked evidence tree
scripts/ci/gate.sh --with-check --skip-release
                                      # format, check, clippy, tests
scripts/ci/feature-matrix.sh          # standalone feature combinations
scripts/check-ci-parity.sh            # workflows and local scripts still agree
```

The local gate legs are workspace-wide and `--locked`, so a
stale lockfile fails instead of silently re-resolving; on a
pull request CI runs the same legs scoped to the affected
packages, and on a push to `main` or a version tag it runs
them workspace-wide. Those legs correspond to:

```bash
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
```

Running `scripts/ci/gate.sh` with no flags also builds the release
app (`cargo build --release -p app`) after the tests, as a local
proof. That build is optional before a pull request; CI never runs
it.

For the full test suite, prefer the repository runner over a bare
`cargo test --workspace`:

```bash
scripts/test-app.sh
```

It runs the non-app suites directly and the app suite in
fresh-process chunks, then re-runs any failure in isolation so a
genuine failure is easy to tell apart from a flaky or
resource-starved run. See `docs/TESTING.md` for details.

The standalone checks in `scripts/ci/feature-matrix.sh` matter
because the workspace build unifies features through the `app`
crate. Without them, a broken standalone combination (for example
the backend without its `calls` feature) could pass unnoticed, and
the `store` crate would never be resolved on its own.

Changes land one pull request at a time into `staging`,
gated by the CI matrix above, and collect there until a
promotion pull request carries them to `main`. Contributors
run this section's checks locally; CI is the shared gate on
the pull request. (The maintainer may run the same checks on
separate build infrastructure, but that is maintainer
infrastructure, not a contributor step, and it never changes
gate scope or verdict.)

### Checking your change before pushing

Before pushing, run the preflight:

```bash
scripts/check-change.sh --base "$(git merge-base HEAD origin/staging)"
```

Its boundary-check leg mirrors the change-scoped checks in
CI's `static` job, run against the change's merge-base with
`origin/staging` as above (pass another `--base <ref>` only
for a change based elsewhere). It also runs clippy and the
standalone feature combinations (`backend` default, `calls`,
and no-default-features, plus `store`) locally. CI's separate
`feature-matrix` job is not a pull request leg; it runs on
pushes to `main`, on version tags, and on manual dispatch.
Only problems your change introduces fail the run;
pre-existing findings from the base are reported separately
so they stay visible without blocking your work. With
`--full`, or on a checkout with no change to isolate, every
check applies to the tree itself. For a quick iteration loop,
run only the boundary checks:

```bash
scripts/check-change.sh --fences-only --base "$(git merge-base HEAD origin/staging)"
```

For a change that touches a platform seam (see MODULES.md,
"Platform seam": the tray modules or the camera crate), add
`--platform`. It cross-checks the camera crate for the Windows GNU
and macOS targets, and reports a workspace-wide Windows GNU
cross-check. Install the targets first with
`rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin`.

Each boundary violation message names the rule, the measured size,
the limit, and the step that resolves it.
`scripts/check-modules.sh --headroom` lists the files and functions
closest to their limits, which is useful before starting a larger
change.

An optional pre-push hook template lives at
`scripts/hooks/pre-push`; it runs the boundary checks for your
change. It is opt-in: copy it to `.git/hooks/pre-push` and make it
executable to use it, and delete the copy to stop.

Please wait for a green CI run before asking for review: a PR
with a red check is not reviewed until it is green. Run the gate
locally before pushing; it is the full gate sequence above,
so a cold run takes a while, and it still saves a
round-trip. While iterating, use the fast loop in
docs/DEVELOPMENT.md (`scripts/dev.sh`); before opening the
pull request, run the checks above in the default target
directory.

Workflow triggers are the staging flow, nothing else. The CI
workflow (`.github/workflows/ci.yml`) runs the fast
affected-packages gate on every pull request to `staging` or
`main` and on every push to `staging`
(`changes`, `fmt`, `clippy` with `check` inside it, `tests`,
and `static`, all under the final `gate` job; a docs-only
pull request runs only `static`), and the full matrix
(workspace-wide legs, `feature-matrix`, and the Windows,
macOS, and ARM test jobs) on pushes to `main` and on `v*`
version tags. A docs-only branch push skips CI by path
filter (its pull request already ran the static leg); a tag
always runs in full. A new push cancels the superseded run
for the same pull request or branch. A manual `workflow_dispatch` run of the
full matrix stays available as a control run. The Build workflow
(`.github/workflows/build.yml`) builds the release app only
from a version tag: it runs on pushes of `v*` tags, and can be
run manually with an existing version tag as its input. Pushes
to `main` never build the app, and there is no nightly or beta
channel.

## 5. Review standards

A pull request is ready for review when:

- every check in section 4 is green, locally and in CI,
- behavior changes are covered by tests, and a bug fix carries a
  regression test when the bug is testable at all,
- the diff does one thing; unrelated cleanup, refactors, and formatting
  churn belong in their own PRs,
- UI or design changes carry before and after screenshots (section 2).

Reviewers check the same list, plus the code standards in section 6.
If an item is missing, the reviewer names it so it can be addressed
on the branch before merging.

## 6. Code standards

### The whatNext house style

The project writes code in one voice. The rules below are the
style; the subsections after them are the enforcement details.

- **Formatting.** `rustfmt` with the repo's `rustfmt.toml`
  (edition 2021, `max_width = 100`, `use_small_heuristics =
  "Max"`) is the whole formatting contract. Nobody hand-formats.
- **Naming.** Crates are named by role (`core`, `backend`,
  `store`, `app`, feature crates by feature). Product-scoped
  identifiers carry the product prefix in lowercase:
  `whatNext` for the binary, the app id, file names, and temp
  directories; `WHATNEXT_` for environment variables;
  `whatNext_` for cfg flags and font family names. Types are
  named for the domain thing, never for the layer they sit in.
- **Modules.** One module, one job. A crate's root doc comment
  opens with the crate's one-line job, then the rules a reader
  needs before touching anything. A file that grows a second
  job splits before it grows a third.
- **Errors.** Typed error enums with human `Display` text in
  library crates; `?` with context to move them; free-form
  strings only at the display boundary. A failure that must not
  lose data is an error value, never a panic and never a silent
  default.
- **Comment voice.** Comments state the constraint or the
  reason, in the present tense, as briefly as the fact allows.
  They never narrate the change that introduced them, never
  address the reader's future self, and never reference other
  projects. A comment that restates the code is deleted, not
  kept for comfort.
- **Text.** English everywhere in the repo. No em dash in any
  repository text: code, comments, docs, commit messages, and
  user-facing strings.

### Rust

- Edition 2021. The toolchain floats on stable
  (`rust-toolchain.toml` tracks the stable channel, and CI installs
  stable the same way); docs/DEVELOPMENT.md explains why it is not
  pinned. The floor is MSRV 1.85, declared in the workspace
  `Cargo.toml` and inherited by every crate except `app`,
  whose floor is 1.89 (`crates/app/Cargo.toml`); do not rely
  on language or std features newer than the floor of the crate
  you are editing.
- `rustfmt` output is the only acceptable formatting. No manual exceptions.
- Clippy must be warning-free. Any `#[allow(...)]` needs a one-line reason
  comment next to it.
- No em dash in any repository text: code, comments, docs, commit
  messages, and user-facing strings. Use a comma, a colon, or a
  separate sentence instead.
- **`unsafe` is forbidden** in the whole workspace
  (`#![forbid(unsafe_code)]`). If you believe you truly need it, open an
  issue with the design first, instead of a PR.
- No `unwrap()` / `expect()` on anything that can fail because of user
  input, files, or the network. Use `?` with context. `unwrap()` in tests
  and on proven invariants (with a comment) is fine.
- Libraries return typed errors (hand-rolled enums with human `Display`
  text); free-form strings stay at the display boundary only.
- Logging goes through `tracing` and must never include message contents
  or phone numbers, at any level.
- No global mutable state. State is owned by an explicit struct.

### egui / UI

- `update()` functions only: read state, draw, emit an intent
  (command/event). Business logic lives in `core`, never in a
  draw function.
- Colors, fonts, and spacing come **only** from theme tokens
  (`core::theme`). A literal `Color32::from_rgb(...)` outside the
  theme module fails review.
- Durations and easings come only from `app::motion`; no ad-hoc
  animation constants.
- Repeated widgets (chat row, message bubble) are pure functions of
  `(model, theme)`.
- egui widget IDs must be derived from stable data IDs, not loop indices.
- Every new screen must be reachable in demo mode and selectable via
  `--screen <name>` so screenshots stay reproducible.

### Tests

- Pure logic lives in `core` precisely so it can be unit-tested
  without a window. New logic ships with tests in the same PR.
- A bug fix ships with a test that fails before the fix, when the bug is
  testable at all.

## 7. Design notes for surface changes

Before changing any of the surfaces below, open an issue (or a draft PR)
with a short design note: the problem, the proposal, alternatives
considered, the compatibility impact, and the migration path.

- the `Backend` trait or its event/command surface,
- a theme token (add or remove),
- the persisted data model (archive schema, settings format),
- a new Settings panel row (its title and subtitle are locale keys:
  the English keys in the owning locale file, and the Indonesian
  keys in the matching `crates/app/locales/id/` file for the
  domains that carry a translation).

Everything else is a normal PR.

## 8. Commits, branches, releases

### Commit messages

Every commit uses Conventional Commits, no exceptions:

```
type(scope): subject
```

- Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`,
  `build`, `ci`, `chore`, `refine`, `improve`.
- Scope: the crate or area (`core`, `app`, `backend`, `store`,
  `features`, `ci`, `docs`). Optional for small changes.
- Subject: natural English, imperative mood, lowercase, no trailing
  period, no em dash, about 72 characters at most. Add a body when the
  reason is not obvious from the subject.
- Examples: `feat(backend): wire the chat-actions, group and media surface`,
  `fix(backend): queue supervisor commands instead of dropping them`,
  `feat(app): motion settings, micro-animations and localization`,
  `docs: fix contributor guide references and changelog structure`.
- Check your subjects before pushing with
  `scripts/check-commits.sh origin/staging..HEAD`. CI runs
  the same check over the pull request range (merge commits
  excluded), and the maintainer verifies subjects again at
  review.

### Branches and releases

The staging flow: short-lived work branches merge into
`staging` by pull request, collect there, and reach `main`
only through a promotion pull request. `main` and `staging`
are the long-lived branches. There is no automatic promotion.

- `main` is always releasable and receives no direct feature
  work and no direct pushes; neither does `staging`.
- Branch short-lived work branches off `staging`
  (`<type>/<slug>`, for example `feat/chat-search` or
  `fix/live-panic-paths`) and open a pull request back to
  `staging`. One pull request per job.
- A pull request merges only when the required CI checks are green
  and the review is complete. Resolve conflicts on your branch
  first; a conflicting or failing pull request does not merge, and
  `staging` stays untouched. If the gate fails because of the
  pull request's own changes, the pull request does not merge
  and the base stays untouched.
- Merge pull requests with a merge commit. Rebase your branch onto
  `staging` to resolve conflicts before merging, and delete the
  merged branch. Never cherry-pick
  commits onto `staging` or `main`, and never replay commits selectively:
  cherry-picking silently drops commits.
- Releases are tags on `main`, named `v<version>`. Pushing a
  tag runs the Build workflow, which builds all three platforms
  (`linux-x86_64`, `windows-x86_64`, `macos-arm64`) and publishes
  the GitHub Release with the staged assets and signed
  checksums. The same workflow can be run manually from the
  Actions tab with an existing tag as input, for example to
  rebuild a failed release. The version of each release is
  decided at release time by the scope of its changes.
- That is the whole flow: branch off `staging`, pull request
  to `staging`, required CI green, review, merge, delete the
  branch; promote `staging` to `main` by pull request; tag
  `main` to release. No other long-lived branch and no other
  build trigger exists.
- Dependency updates arrive through Dependabot
  (`.github/dependabot.yml`): weekly, targeting `staging`,
  Cargo minor and patch updates grouped into one pull
  request, major updates, security fixes, and GitHub Actions
  updates each on their own. A Dependabot pull request merges
  by the same gate and review as any other change; the pinned
  `whatsapp-rust` git revision moves only in a deliberate
  change of its own.
- SemVer: major for breaking change, minor for features,
  patch for fixes. The workspace version in `Cargo.toml` is
  the source of truth, and a bump moves every repeat of it
  (lockfile, packaging metadata, install guide, changelog,
  release notes) in the same change;
  `scripts/check-version.sh` proves the repeats agree, and a
  release tag must name the same version. Release notes live
  in `docs/releases/v<version>.md`:
  short, one `+ ...` line per change, no prose sections. The
  matching CHANGELOG.md section carries the same changes in
  prose form.

## 9. Running the app and test tools

```sh
whatNext                 # the real client: link an account (QR or pairing code)
whatNext --demo          # offline demo mode with sample data
whatNext --debug         # structured logs (banner and inspector are debug-build only)
whatNext --theme dark    # color scheme: dark, light, or auto
```

The retired `--seed <value>` flag is still accepted and ignored,
for the QA scripts that pass it; appearance is theme-based now
and there is no seed system.

Demo mode never touches the network. The debug banner and
inspector, the demo portrait fixtures and the profiling
harness compile into debug and test builds only; the release
binary carries none of them, so a release `--debug` run
writes structured logs and nothing else, and release demo
mode paints default avatars. Live mode stores its session
and archive under the OS data directory (the exact paths are listed
in Settings > Data & Storage).

### Screenshots

UI and design changes carry before and after screenshots (section 2).
Capture them with the screenshot rig, not by hand: it builds the app,
runs it headless under Xvfb at the fixed 1440x900 viewport with the
demo dataset or the fake backend and a fresh temporary data home,
and writes named PNGs to `screenshots/local/`.

```sh
scripts/shots.sh --list                 # the scenario catalog
scripts/shots.sh chats                  # one named scenario
scripts/shots.sh --pair --base main --candidate HEAD chats
```

The full method, the determinism rules, and the scenario catalog
(which covers every QA hook in the Args parser and fails its
`--check-catalog` when a new hook lands without an entry) live in
[`docs/SCREENSHOTS.md`](docs/SCREENSHOTS.md).

For device tests there is a headless pairing harness in the backend
crate. It requests a pairing code for a phone number and prints the
library's log lines through the same redaction the app applies to its
own logs, which makes connection problems readable without the GUI:

```sh
cargo run --release -p backend --example pair_harness -- <phone, international format, digits only>
```

Enter the printed code on the phone under WhatsApp > Settings >
Linked devices within about three minutes; the harness reports the
connection events as they arrive.

## Translations

User-facing strings live in locale files. English is the source
locale; Indonesian is complete at 1,477 keys, at parity with
English in every domain (the coverage details are in
`docs/I18N.md`). The UI language follows the system locale by
default, and Settings, Advanced, App language can override it
to English or Bahasa Indonesia. Adding a new language means
adding a `crates/app/locales/<code>/` directory and registering
its files in the loader lists in `crates/app/src/i18n.rs`; see
`docs/I18N.md` for the layout and the key rules.

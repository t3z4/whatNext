# CI parity and the release rehearsal

This document is the map between what CI runs, what a developer
runs locally, and what the release rehearsal runs. The rule it
records: there is one definition of each gate leg, in a script
under `scripts/ci/`, and the workflows call those scripts. The
checker `scripts/check-ci-parity.sh` proves the map below is
still true; run it after touching any workflow or gate script.

## The parity map

| CI job (file) | Shared script | Local command |
|---|---|---|
| changes (`.github/workflows/ci.yml`) | `scripts/ci/affected-packages.py` | same, against the merge-base with `main` |
| fmt, clippy, check, tests (`.github/workflows/ci.yml`) | none, the cargo commands of `scripts/ci/gate.sh` plus its `--with-check` leg, scoped to the affected packages on a pull request and workspace-wide on a push to `main` or a tag, skipped for docs-only changes; check shares the clippy job | `scripts/ci/gate.sh --with-check --skip-release` (whole workspace) |
| static: fences, locales, docs (`.github/workflows/ci.yml`) | `scripts/check-change.sh --fences-only --base <base>`, `scripts/check-locales.sh`, `scripts/check-docs.sh`, `scripts/check-ci-parity.sh` | same, fences against the merge-base with `main` |
| gate (`.github/workflows/ci.yml`) | needs every leg above | n/a, the single required check |
| feature-matrix (`.github/workflows/ci.yml`, full suite only) | `scripts/ci/feature-matrix.sh` | `scripts/ci/feature-matrix.sh` |
| clippy, tests, feature-matrix, linux-arm deps (`.github/workflows/ci.yml`) | `scripts/ci/linux-deps.sh` | `scripts/ci/linux-deps.sh` |
| windows, macos, windows-arm (`.github/workflows/ci.yml`) | none (see gaps) | `scripts/ci/gate.sh` on the matching host |
| Linux deps, release flavor (`.github/workflows/build.yml`) | `scripts/ci/linux-deps.sh --release` | same |
| binary-name guard, all three build jobs (`.github/workflows/build.yml`) | `scripts/ci/verify-binary-name.sh` | same |
| Linux packaging (`.github/workflows/build.yml`) | `scripts/ci/package-linux.sh` (AppImage leg: `scripts/ci/package-appimage.sh`) | same, or via the rehearsal |
| Windows packaging (`.github/workflows/build.yml`) | `scripts/ci/package-windows.ps1` (mirror, not yet called) | read-only rehearsal by eye |
| macOS packaging (`.github/workflows/build.yml`) | `packaging/macos/assemble-app.sh`, `packaging/macos/make-dmg.sh` | same scripts on a Mac |
| release staging and signing (`.github/workflows/build.yml`) | asset order in `scripts/ci/release-assets.txt` | `scripts/release-rehearsal.sh` |

The CI fmt, clippy, check, and tests jobs run the legs of
`scripts/ci/gate.sh --with-check --skip-release`: the format
check, clippy with warnings denied and the check leg inside
the clippy job, and the tests. On a pull request the clippy,
check, and tests legs cover the affected packages only; on a
push to `main` or a version tag they cover the whole
workspace, and the feature-matrix and platform test jobs run
only there, never on a pull request. The release build of the
app is not a CI leg; it happens only from a version tag in
the Build workflow. Running the gate script with no flags
locally adds that release leg as a local proof. `scripts/ci/feature-matrix.sh` runs the standalone
resolves: backend with default features, backend with the
calls feature, backend with no default features, the store
crate on its own, and clippy over the backend and store
standalone resolves. The change preflight
(`scripts/check-change.sh`) runs the fences and the same cargo
legs against a change's merge-base; the parity checker also
verifies that every leg in the preflight's `CARGO_LEGS` list
appears in one of the two gate scripts, so the preflight
cannot invent a leg CI does not run. The preflight's opt-in
`--platform` cross-check legs (camera for
`x86_64-pc-windows-gnu` and `aarch64-apple-darwin`, plus the
report-only workspace windows-gnu leg) are local-only: CI
runs no cross-target leg, so the parity checker freezes that
leg set to the documented one instead of subset-checking it.
The release job publishes one `assets` array through both
`gh release create` and the existing-release
`gh release upload --clobber` path; the parity checker
verifies the array order against
`scripts/ci/release-assets.txt` plus `SHA256SUMS` and
`SHA256SUMS.sig`, and that both publish paths use the array.

For the test leg, the repo runner (`scripts/test-app.sh`, see
`docs/TESTING.md`) remains the recommended local shape on
constrained boxes: it runs the same workspace test suite in
fresh-process chunks and classifies failures. CI runs the plain
workspace test command inside `scripts/ci/gate.sh`; the suite
is the same, only the process shape differs, and that
difference is the documented one in `docs/TESTING.md`.

## Gaps found on the base tree, and what closed them

Measured against the tree this work branched from:

1. The local gate in CONTRIBUTING.md section 4 and the CI
   linux job had drifted in both directions. The local gate
   listed a workspace check leg CI never ran; CI ran a release
   build the local gate never listed. The local gate is now
   `scripts/ci/gate.sh`, which the CI job calls verbatim. The
   workspace check leg survives as the explicit opt-in
   `scripts/ci/gate.sh --with-check`, labelled a local-only
   leg: clippy with all targets already type checks the same
   targets, so CI does not need both, and the parity checker
   records the leg as known rather than letting it drift.
2. The local gate omitted three legs CI ran in the
   feature-matrix job: backend with no default features, the
   store standalone resolve, and clippy on the standalone
   resolves. Section 4 now names `scripts/ci/feature-matrix.sh`
   as part of the gate, and the script is the job's steps.
3. The local gate block omitted the module fences entirely,
   although CI has a fences job. Section 4 now lists the fences
   as the first gate leg.
4. The Linux system dependency lists existed in four places
   (the CI jobs, the release workflow, plus the documented
   list in CONTRIBUTING.md section 3) and
   had already drifted: the documented local list requires
   `pkg-config`, `libudev-dev`, and `libssl-dev`, which no
   workflow installed; the workflows only worked because the
   runner images preinstall them. There is now one list, in
   `scripts/ci/linux-deps.sh`, which every Linux job calls;
   the release flavor adds the packaging tools via `--release`.
5. The binary-name guard was copy-pasted into all three build
   jobs. It is now `scripts/ci/verify-binary-name.sh`, called
   by all three.
6. The Linux packaging step existed only as workflow YAML.
   It is now `scripts/ci/package-linux.sh`, called by the
   workflow and runnable locally (and through the rehearsal).
7. The release staging order existed only inside the release
   job's shell. It is now written down in
   `scripts/ci/release-assets.txt`; the parity checker extracts
   the order from the workflow on every run and fails if the
   two ever differ.

## Intentional gaps (recorded, not drift)

- The triggers are the trunk flow and nothing else: CI runs
  the fast affected-packages gate on pull requests to `main`
  (docs-only changes run only the static leg) and the full
  matrix on pushes to `main`, on version tags, and on manual
  dispatch; docs-only pushes to `main` skip the full matrix
  by path filter, tags always run it in full, and a new push
  cancels the superseded pull request or main run. The Build
  workflow runs only on version tags and on manual runs
  naming an existing tag, so the release app builds only
  from a version tag. There is no nightly workflow. No parity
  work may widen a trigger; the parity checker fails if a
  trigger block changes shape.
- Every CI leg is required, including windows and macos
  clippy with warnings denied; there is no informational leg.
  The ARM CI jobs run no format, check, or clippy leg; the
  x86_64 fmt, check, and clippy jobs own those legs. The
  final `gate` job needs every leg and is the single check
  to require for `main`.
- The fences leg is change-scoped in CI, through the same
  preflight a developer runs: only new, worsened, or
  ratchet-loosening violations against the pull request base
  fail the job, and inherited drift is printed in full. The
  plain full-tree fence audit stays a local report until the
  inherited drift is paid down. A manual CI run compares
  against `main`.
- `scripts/ci/package-windows.ps1` mirrors the Windows
  packaging and signing steps but the workflow does not call
  it yet: no Windows runner is available in the local or box
  workflow to prove the moved steps end to end, and an
  unproven change to the release path is worse than a
  documented mirror. The parity checker prints this as a
  warning on every run so it cannot be forgotten.
- The macOS signing and notarizing steps stay inline in the
  Build workflow: they are bound to runner secrets and the
  macOS runner keychain, so they cannot be rehearsed locally.
  The unsigned packaging path (app bundle and DMG assembly)
  is already script-based and is rehearsable on a Mac.
- The preflight's `--platform` cross-check legs stay
  local-only: CI has no windows-gnu or darwin cross-target
  leg to mirror them in, so the parity checker records the
  gap as a warning and freezes the leg set instead.
- The release job's staging and publishing steps stay inline
  in the Build workflow, because publishing is exactly what
  must never become a local script. What is shared is the
  shape: the asset list and order, the checksum generation,
  the signing commands, and the verification checks, all of
  which the rehearsal runs locally.

## The release rehearsal

`scripts/release-rehearsal.sh` rehearses the stable release
flow on the machine that runs it, with a throwaway key,
stopping before anything real:

```bash
scripts/release-rehearsal.sh --dry-run   # plan and prerequisites only
scripts/release-rehearsal.sh             # full rehearsal, host platform
scripts/release-rehearsal.sh --package   # x86_64 Linux: also stage RPM and .deb
```

It builds the release binary (or stages one you name), stages
the asset set in the canonical order, generates `SHA256SUMS`,
generates a throwaway Ed25519 key and pins its public half in
the output directory, signs, and then runs the verifications
the workflow, the updater, and the installer each apply:
signature verification against the pinned (rehearsal) key, the
88 base64 character / 64 raw byte signature shape, checksum
verification of every staged file, and the installer's own
verification path. Two negative controls must fail for the
rehearsal to pass: a tampered `SHA256SUMS` and a signature
from a different key. The throwaway key is deleted when the
script exits, and the script first proves the throwaway
public key is not the pinned release pubkey. The output lands
in `rehearsal-out/` with a rehearsal report file.

Platform scope: the rehearsal covers the host leg. On Linux
x86_64 with `--package` it stages the full Linux asset subset
(binary, RPM, .deb, AppImage, installer script).
On Linux arm64 it stages an arm64 binary name; the release
set has no Linux arm64 asset, and the report says so. On macOS arm64 it stages the raw binary asset; the .app
and DMG legs use the packaging scripts the workflow calls and
need a Mac. The Windows leg cannot be rehearsed from this
script; its packaging mirror is
`scripts/ci/package-windows.ps1`.

The rehearsal is the pre-tag checklist: see
`packaging/RELEASE-SIGNING.md`.

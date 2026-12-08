# Release signing

Every release carries three assets besides the binaries:

- `SHA256SUMS`: one `sha256sum`-format line per binary.
- `SHA256SUMS.sig`: a base64 Ed25519 signature over the exact
  bytes of `SHA256SUMS`.
- The binaries themselves.

The app's updater refuses any release whose `SHA256SUMS.sig` is
missing or does not verify against the public key embedded in the
app (`RELEASE_SIGNING_PUBKEY` in `crates/core/src/update.rs`).
Checksums alone only prove a download was not corrupted in
transit; the signature is what proves the release came from the
maintainer.

There is one signing flow, for the one release channel: a
version tag on `main`.

## Releases: signed inside the Build workflow

A release (a `v*` tag, or a manual Build run naming an
existing tag) is signed by the release job of
`.github/workflows/build.yml` itself. The job stages the release
assets, generates `SHA256SUMS`, and signs it with the
`RELEASE_SIGNING_KEY` repository secret. Before signing, a guard
step derives the public key from the secret and refuses to
publish unless it matches the pubkey pinned in
`crates/core/src/update.rs`. After signing, the job verifies the
signature and enforces the signature shape the updater expects:
`SHA256SUMS.sig` is exactly 88 base64 characters decoding to
exactly 64 raw bytes. The job then publishes the release; it
refuses to overwrite an existing one.

So for a release there is nothing to sign by hand and no
offline step after publication. The trust path is: the secret
lives only in the repository's secret store, the workflow checks
it against the pinned pubkey before it signs, and the app checks
every downloaded release against the same pinned pubkey.

## Before tagging: the release rehearsal

The flow above is rehearsable end to end, locally,
with a throwaway key and no tag, no release, and no dispatch:

```sh
scripts/release-rehearsal.sh --dry-run   # plan and prerequisites only
scripts/release-rehearsal.sh             # full rehearsal, host platform
```

The rehearsal builds the release binary for the host
platform, stages the asset set in the canonical order
(`scripts/ci/release-assets.txt`, the order the release job
publishes in), generates `SHA256SUMS`, signs it with a
throwaway Ed25519 key generated for the run and deleted when
the script exits, and runs the same verifications the
workflow and the updater apply: the signature verifies
against the rehearsal-pinned public key, `SHA256SUMS.sig`
is exactly 88 base64 characters decoding to exactly 64 raw
bytes, every staged checksum matches, and the verification
path `install.sh` runs passes against the staged set. Two
negative controls (a tampered `SHA256SUMS`, a signature from
a different key) must both be refused or the rehearsal
fails. The script proves the throwaway public key is not
the pinned release pubkey before it signs anything. The
platform scope and the full parity map are in
`docs/CI-PARITY.md`.

Pre-tag checklist. Do not tag a release until every
box is ticked:

- [ ] `scripts/release-rehearsal.sh` finished green on a
  current checkout of the branch that will be tagged, and
  its rehearsal report is kept with the release
  evidence.
- [ ] `scripts/check-ci-parity.sh` is green, so the workflow
  that will run is the gate that was rehearsed.
- [ ] The release notes file for the tag exists (the
  workflow uses it when present).
- [ ] The tag is a well-formed version tag matching the
  workspace version.

## The key

The private key is an Ed25519 key. It backs the release flow
as the `RELEASE_SIGNING_KEY` secret, and the maintainer keeps
the offline copy for key rotation. It is
never committed and never uploaded anywhere else. Losing it
means updates can no longer be signed (a new key requires a new
app release carrying the new public key); leaking it means
anyone can sign updates, so keep an offline backup and treat it
like a password.

Generate a replacement key pair (only when rotating):

```sh
openssl genpkey -algorithm ED25519 -out whatNext-release-ed25519.pem
openssl pkey -in whatNext-release-ed25519.pem -pubout -out whatNext-release-ed25519.pub.pem
# Raw 32-byte public key for RELEASE_SIGNING_PUBKEY:
openssl pkey -in whatNext-release-ed25519.pem -pubout -outform DER | tail -c 32
```

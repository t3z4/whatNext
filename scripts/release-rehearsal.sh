#!/bin/sh
# Release rehearsal: the full stable-release flow, end to end,
# on this machine, with a throwaway signing key, stopping
# before anything real. See packaging/RELEASE-SIGNING.md (the
# rehearsal is its pre-tag checklist) and docs/CI-PARITY.md.
#
# What it does:
#   1. Builds the release binary for the host platform (or
#      stages a binary you name), optionally runs the shared
#      Linux packaging script on x86_64 Linux.
#   2. Stages the asset set in the canonical order of
#      scripts/ci/release-assets.txt (the same order the
#      release job of the Build workflow publishes in).
#   3. Generates SHA256SUMS over the staged set.
#   4. Generates a throwaway Ed25519 key, pins its public half
#      in the output directory, and signs SHA256SUMS with it.
#      The key lives in a temporary directory and is deleted
#      when the script exits; it is never the real key, and the
#      script proves that by comparing the derived public key
#      against the pubkey pinned in the app and refusing to
#      continue if they ever matched.
#   5. Runs the same verifications the workflow and the
#      installer apply: signature verifies against the pinned
#      (rehearsal) key, the signature file is exactly 88 base64
#      characters decoding to exactly 64 raw bytes, every
#      checksum in SHA256SUMS matches its file, and the
#      installer's verification path (public key PEM, base64
#      decode, openssl verify, per-file hash lookup) succeeds
#      against the staged set.
#   6. Runs two negative controls: a tampered SHA256SUMS must
#      fail verification, and a signature from a different key
#      must fail verification. A rehearsal whose checks cannot
#      fail proves nothing, so either control passing fails
#      the rehearsal.
#
# What it never does: create or move a tag, publish or modify
# a release, dispatch a workflow, or read the real signing
# secret. The parity checker (scripts/check-ci-parity.sh)
# enforces that mechanically on this file.
#
# Usage:
#   scripts/release-rehearsal.sh [--dry-run] [--package]
#       [--binary <path>] [--out <dir>] [--skip-build]
#   --dry-run     print the plan and check prerequisites, then
#                 stop before building or signing anything.
#   --package     on x86_64 Linux, also run the shared Linux
#                 packaging script and stage the RPM, .deb,
#                 and AppImage.
#   --binary P    stage this binary instead of building one.
#   --skip-build  stage target/release/whatNext as it stands.
#   --out DIR     output directory (default rehearsal-out/,
#                 which is gitignored).
set -eu
cd "$(dirname "$0")/.."

dry_run=0
do_package=0
skip_build=0
binary=""
out="rehearsal-out"
while [ $# -gt 0 ]; do
    case "$1" in
        --dry-run) dry_run=1; shift ;;
        --package) do_package=1; shift ;;
        --skip-build) skip_build=1; shift ;;
        --binary) binary="$2"; shift 2 ;;
        --out) out="$2"; shift 2 ;;
        *) echo "unknown argument: $1" >&2; exit 2 ;;
    esac
done

os="$(uname -s)"
arch="$(uname -m)"
case "$os/$arch" in
    Linux/x86_64) host_asset="whatNext-linux-x86_64" ;;
    Linux/aarch64|Linux/arm64) host_asset="whatNext-linux-arm64" ;;
    Darwin/arm64) host_asset="whatNext-macos-arm64" ;;
    *)
        echo "rehearsal: no release asset is defined for $os/$arch;" >&2
        echo "the stable set is Linux x86_64, Windows x86_64, and macOS arm64," >&2
        echo "and this script covers the Linux and macOS host legs." >&2
        exit 2
        ;;
esac
version="$(grep -m1 '^version = ' Cargo.toml | sed 's/.*\"\(.*\)\".*/\1/')"

echo "release rehearsal: version $version, host $os/$arch, asset $host_asset"
echo "output directory: $out"
for tool in cargo openssl python3 sha256sum base64; do
    command -v "$tool" >/dev/null 2>&1 || { echo "missing prerequisite: $tool" >&2; exit 2; }
done
scripts/ci/verify-binary-name.sh

if [ "$dry_run" -eq 1 ]; then
    echo "dry run: prerequisites ok. Plan:"
    echo "  1. build the release binary (cargo build --release -p app)"
    if [ "$do_package" -eq 1 ]; then
        echo "  2. package it (scripts/ci/package-linux.sh)"
    else
        echo "  2. package it (skipped without --package)"
    fi
    echo "  3. stage the asset set in release-assets.txt order"
    echo "  4. generate SHA256SUMS over the staged set"
    echo "  5. generate a throwaway Ed25519 key, pin its public half, sign"
    echo "  6. verify signature, 88/64 shape, checksums, installer path"
    echo "  7. negative controls: tampered sums, wrong key"
    echo "  8. write REHEARSAL-REPORT.md and delete the throwaway key"
    echo "dry run: stopping here, as designed. Nothing was built or signed."
    exit 0
fi

# --- build -----------------------------------------------------

if [ -n "$binary" ]; then
    echo "staging the named binary: $binary"
    [ -f "$binary" ] || { echo "binary not found: $binary" >&2; exit 2; }
elif [ "$skip_build" -eq 1 ]; then
    binary="target/release/whatNext"
    [ -f "$binary" ] || { echo "no built binary at $binary; build first or drop --skip-build" >&2; exit 2; }
else
    echo "building the release binary (this is the slow step)"
    cargo build --release -p app
    binary="target/release/whatNext"
fi

staged=""
if [ "$do_package" -eq 1 ]; then
    if [ "$os/$arch" != "Linux/x86_64" ]; then
        echo "--package is only defined for Linux x86_64 (the packaging script builds an x86_64 RPM)" >&2
        exit 2
    fi
    [ "$binary" = "target/release/whatNext" ] || {
        echo "--package needs the packaged tree layout: drop --binary" >&2; exit 2; }
    scripts/ci/package-linux.sh
fi

# --- stage -------------------------------------------------------

rm -rf "$out"
mkdir -p "$out/release"
install -m 0755 "$binary" "$out/release/$host_asset"
cp install.sh "$out/release/install.sh"
# The dictionary license texts are not staged: they are not
# release assets. They ship inside the packages (the .deb and
# RPM license directories, the Windows installer, and the
# .app bundle Resources).
if [ "$do_package" -eq 1 ]; then
    cp dist/whatNext-linux-x86_64.rpm "$out/release/"
    cp "dist/whatnext_${version}_amd64.deb" "$out/release/"
    cp dist/whatNext-linux-x86_64.AppImage "$out/release/"
fi

# SHA256SUMS in the canonical order, restricted to staged files.
sums_order=""
while IFS= read -r name; do
    name="$(printf '%s' "$name" | sed "s/@VERSION@/$version/")"
    case "$name" in
        whatNext-linux-x86_64)
            # The Linux binary slot in the canonical order:
            # on an arm64 host the nightly-style arm64 asset
            # takes this slot (the stable set has no Linux
            # arm64 asset; see the report note).
            if [ "$host_asset" = "whatNext-linux-arm64" ]; then
                sums_order="$sums_order $host_asset"
            elif [ -f "$out/release/$name" ]; then
                sums_order="$sums_order $name"
            fi ;;
        whatNext-linux-x86_64.rpm|whatnext_*_amd64.deb|whatNext-linux-x86_64.AppImage)
            [ -f "$out/release/$name" ] && sums_order="$sums_order $name" ;;
        whatNext-Setup.exe|whatNext-macos-arm64*)
            : "not staged on this host" ;;
        *)
            sums_order="$sums_order $name" ;;
    esac
done < scripts/ci/release-assets.txt
# shellcheck disable=SC2086
(cd "$out/release" && sha256sum $sums_order > SHA256SUMS)
echo "staged asset set:"
cat "$out/release/SHA256SUMS"

# --- throwaway key, pinned for this rehearsal --------------------

keydir="$(mktemp -d)"
trap 'rm -rf "$keydir"' EXIT INT TERM
openssl genpkey -algorithm ED25519 -out "$keydir/rehearsal.pem" 2>/dev/null
chmod 600 "$keydir/rehearsal.pem"
derived="$(openssl pkey -in "$keydir/rehearsal.pem" -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n')"
printf '%s\n' "$derived" > "$out/rehearsal-pubkey.hex"
pinned="$(python3 -c "import re; s = open('crates/core/src/update.rs').read(); m = re.search(r'RELEASE_SIGNING_PUBKEY: \[u8; 32\] = \[(.*?)\];', s, re.S); print(''.join('%02x' % int(x) for x in re.findall(r'\d+', m.group(1))))")"
if [ "$pinned" = "$derived" ]; then
    echo "refusing to continue: the throwaway key matches the pinned release pubkey" >&2
    exit 1
fi
echo "throwaway key generated; its public half does not match the pinned release pubkey (as required)"

# --- sign and verify, the workflow's checks ----------------------

openssl pkeyutl -sign -inkey "$keydir/rehearsal.pem" -rawin \
    -in "$out/release/SHA256SUMS" -out "$keydir/sig.bin"
openssl pkey -in "$keydir/rehearsal.pem" -pubout -out "$keydir/rehearsal.pub.pem" 2>/dev/null
openssl pkeyutl -verify -pubin -inkey "$keydir/rehearsal.pub.pem" -rawin \
    -in "$out/release/SHA256SUMS" -sigfile "$keydir/sig.bin"
base64 -w0 "$keydir/sig.bin" > "$out/release/SHA256SUMS.sig"
test "$(wc -c < "$out/release/SHA256SUMS.sig")" -eq 88
test "$(base64 -d "$out/release/SHA256SUMS.sig" | wc -c)" -eq 64
echo "signature verifies against the rehearsal-pinned key; shape is 88 base64 chars / 64 raw bytes"

(cd "$out/release" && sha256sum -c SHA256SUMS)
echo "every staged checksum matches its file"

# --- the installer's verification path ---------------------------
# The same commands install.sh runs: a PEM of the verifying
# key, base64 decode of the signature, openssl verify, then
# the per-file hash lookup with its format tolerances.

cp "$keydir/rehearsal.pub.pem" "$keydir/release.pub.pem"
base64 -d "$out/release/SHA256SUMS.sig" > "$keydir/SHA256SUMS.sig.bin"
openssl pkeyutl -verify -pubin -inkey "$keydir/release.pub.pem" -rawin \
    -in "$out/release/SHA256SUMS" -sigfile "$keydir/SHA256SUMS.sig.bin" >/dev/null 2>&1 \
    || { echo "installer-path verification failed" >&2; exit 1; }
expected=$(tr -d '\r' < "$out/release/SHA256SUMS" | awk -v f="$host_asset" '{ n = $2; sub(/^\*/, "", n); if (n == f) { print tolower($1); exit } }')
actual=$(sha256sum "$out/release/$host_asset" | awk '{ print $1 }')
[ -n "$expected" ] && [ "$actual" = "$expected" ] \
    || { echo "installer-path hash lookup failed for $host_asset" >&2; exit 1; }
echo "installer verification path passes against the staged set"

# --- negative controls ---------------------------------------------

cp "$out/release/SHA256SUMS" "$keydir/tampered"
printf 'x' >> "$keydir/tampered"
if openssl pkeyutl -verify -pubin -inkey "$keydir/rehearsal.pub.pem" -rawin \
        -in "$keydir/tampered" -sigfile "$keydir/sig.bin" >/dev/null 2>&1; then
    echo "negative control failed: a tampered SHA256SUMS verified" >&2
    exit 1
fi
openssl genpkey -algorithm ED25519 -out "$keydir/other.pem" 2>/dev/null
openssl pkeyutl -sign -inkey "$keydir/other.pem" -rawin \
    -in "$out/release/SHA256SUMS" -out "$keydir/other-sig.bin"
if openssl pkeyutl -verify -pubin -inkey "$keydir/rehearsal.pub.pem" -rawin \
        -in "$out/release/SHA256SUMS" -sigfile "$keydir/other-sig.bin" >/dev/null 2>&1; then
    echo "negative control failed: a signature from a different key verified" >&2
    exit 1
fi
echo "negative controls pass: tampered sums and a wrong-key signature are both refused"

# --- report ----------------------------------------------------------

{
    echo "# Release rehearsal report"
    echo ""
    echo "- Host: $os/$arch"
    echo "- Workspace version: $version"
    echo "- Host asset: $host_asset"
    echo "- Packaged (RPM, .deb, and AppImage staged): $do_package"
    echo "- Throwaway pubkey (hex, raw 32 bytes): $derived"
    echo "- Pinned release pubkey differs from the throwaway key: yes (checked)"
    echo "- Signature verifies against the rehearsal-pinned key: yes"
    echo "- SHA256SUMS.sig shape: 88 base64 characters, 64 raw bytes"
    echo "- All staged checksums verify: yes"
    echo "- Installer verification path: passes"
    echo "- Negative controls: tampered sums refused, wrong-key signature refused"
    echo "- The throwaway private key was deleted when the script exited."
    echo "- Nothing was tagged, published, or dispatched by this rehearsal."
    if [ "$host_asset" = "whatNext-linux-arm64" ]; then
        echo "- Note: the stable release set has no Linux arm64 asset;"
        echo "  this host leg rehearses the nightly-style Linux arm64"
        echo "  asset name, and the canonical stable order is still"
        echo "  the order SHA256SUMS was generated in."
    fi
} > "$out/REHEARSAL-REPORT.md"
cat "$out/REHEARSAL-REPORT.md"
echo "rehearsal: ok"

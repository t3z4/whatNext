#!/bin/sh
# Linux AppImage packaging: wraps the release binary in an
# AppDir (binary, desktop entry, icon, dictionary license
# texts) and packs it with appimagetool. Called by
# scripts/ci/package-linux.sh in the linux-x86_64 job of
# .github/workflows/build.yml, and runnable on its own for a
# local or box rehearsal of just the AppImage leg.
#
# Usage: scripts/ci/package-appimage.sh [binary] [output]
# Defaults: target/release/whatNext and
# dist/whatNext-linux-x86_64.AppImage. The output name is the
# release asset name; on a non-x86_64 host the packed runtime
# and binary are that host's architecture, so a rehearsal
# there proves the packaging shape, not the shipped bytes.
#
# appimagetool is pinned to a tagged release and verified by
# SHA-256 before it runs: it is a downloaded executable on
# the release builder, so a substituted or corrupted copy
# must fail the build, never pack the release. Set
# APPIMAGETOOL to a local appimagetool path to skip the
# download (offline maintainer runs); the pinned download is
# the default and what CI uses.
set -eu
cd "$(dirname "$0")/../.."

binary="${1:-target/release/whatNext}"
out="${2:-dist/whatNext-linux-x86_64.AppImage}"
[ -f "$binary" ] || { echo "package-appimage: binary not found: $binary" >&2; exit 1; }

arch="$(uname -m)"
case "$arch" in
    x86_64)
        tool_sha256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0" ;;
    aarch64)
        tool_sha256="f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158" ;;
    *)
        echo "package-appimage: no pinned appimagetool for $arch" >&2
        exit 1 ;;
esac

workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT INT TERM

if [ -n "${APPIMAGETOOL:-}" ]; then
    tool="$APPIMAGETOOL"
    [ -x "$tool" ] || { echo "package-appimage: APPIMAGETOOL is not executable: $tool" >&2; exit 1; }
    echo "package-appimage: using APPIMAGETOOL=$tool (pinned download skipped)"
else
    tool="$workdir/appimagetool-$arch.AppImage"
    url="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage"
    echo "package-appimage: downloading appimagetool 1.9.1 ($arch)"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL -o "$tool" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q -O "$tool" "$url"
    else
        echo "package-appimage: curl or wget is required to fetch appimagetool" >&2
        exit 1
    fi
    actual="$(sha256sum "$tool" | awk '{ print $1 }')"
    if [ "$actual" != "$tool_sha256" ]; then
        echo "package-appimage: appimagetool sha256 mismatch: got $actual, pinned $tool_sha256; refusing to run it" >&2
        exit 1
    fi
    chmod +x "$tool"
    echo "package-appimage: appimagetool sha256 verified against the pin"
fi

# The AppDir layout mirrors the RPM and .deb install tree:
# usr/bin/whatNext, the desktop entry, the hicolor icon, and
# the dictionary license texts (they ship inside every
# package, never as loose release files). AppRun, the
# top-level desktop entry, and the top-level icon are the
# three files appimagetool requires at the AppDir root.
appdir="$workdir/whatNext.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/512x512/apps" \
    "$appdir/usr/share/licenses/whatNext/dicts"
install -m 0755 "$binary" "$appdir/usr/bin/whatNext"
install -m 0644 packaging/whatNext.desktop \
    "$appdir/usr/share/applications/whatNext.desktop"
install -m 0644 packaging/whatNext.desktop "$appdir/whatNext.desktop"
install -m 0644 packaging/icons/whatNext-plate-512.png \
    "$appdir/usr/share/icons/hicolor/512x512/apps/whatNext.png"
install -m 0644 packaging/icons/whatNext-plate-512.png "$appdir/whatNext.png"
ln -s whatNext.png "$appdir/.DirIcon"
for f in NOTICE.md README-en_US.txt LICENSE-id_ID; do
    install -m 0644 "crates/app/assets/dicts/$f" \
        "$appdir/usr/share/licenses/whatNext/dicts/$f"
done
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
# AppImage entry point: run the bundled binary with the
# arguments the desktop entry or the shell passed through.
here="$(dirname "$(readlink -f "$0")")"
exec "$here/usr/bin/whatNext" "$@"
EOF
chmod +x "$appdir/AppRun"

mkdir -p "$(dirname "$out")"
# --appimage-extract-and-run: appimagetool is itself an
# AppImage, and the runners and boxes that pack the release
# have no FUSE mount to give it. ARCH tells it which runtime
# to embed; it must match the binary inside.
ARCH="$arch" "$tool" --appimage-extract-and-run "$appdir" "$out"
chmod +x "$out"
ls -la "$out"

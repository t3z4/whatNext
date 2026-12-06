#!/bin/sh
# Guard shared by the three build jobs in
# .github/workflows/build.yml: refuse a checkout whose app
# crate builds a differently named binary, up front, instead of
# failing obscurely on a missing target/release/whatNext during
# packaging. A dispatch checks out a tag's tree while the
# workflow file comes from the default branch, so the tree under
# test is not guaranteed to be this project's tree.
set -eu
cd "$(dirname "$0")/../.."

bin_name="$(awk '/^\[\[bin\]\]/{in_bin=1; next} /^\[/{in_bin=0} in_bin && /^name = /{gsub(/"/, "", $3); print $3; exit}' crates/app/Cargo.toml)"
if [ -z "$bin_name" ]; then
    bin_name="$(grep -m1 '^name = ' crates/app/Cargo.toml | sed 's/.*\"\(.*\)\".*/\1/')"
fi
if [ "$bin_name" != "whatNext" ]; then
    echo "refusing to build this checkout: its app crate builds a binary named '$bin_name', but this workflow packages 'whatNext'." >&2
    echo "This workflow only packages the whatNext binary." >&2
    exit 1
fi
echo "checkout builds the whatNext binary"

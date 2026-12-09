# Shared compile cache for gate boxes. Sourced (not executed) by the
# gate shard scripts and scripts/box-gate.sh's on-box runner:
#
#   . scripts/gate-cache.sh
#   gate_cache_enable "$OUT" || exit 2
#   ... cargo legs ...
#   gate_cache_report "$OUT"
#
# What it does: puts sccache in front of rustc (RUSTC_WRAPPER) so
# every gate box reuses compiled dependencies instead of rebuilding
# them per shard. sccache keys entries by compiler version, flags,
# and input hashes, so a cache hit is byte-identical to recompiling;
# the cache can only change wall time, never a verdict.
#
# Sharing across boxes needs a remote backend, configured by the
# operator in ~/gate-cache.env on each box (never in this repo, it
# holds credentials). Any one of these sccache backends works; the
# file is plain KEY=value lines and only the allowlisted keys below
# are read, so a stray line cannot smuggle shell into the gate:
#
#   SCCACHE_BUCKET=<bucket>            # S3 or S3-compatible
#   SCCACHE_ENDPOINT=<host>            # optional, S3-compatible
#   SCCACHE_REGION=<region>
#   AWS_ACCESS_KEY_ID=... AWS_SECRET_ACCESS_KEY=...
#   SCCACHE_WEBDAV_ENDPOINT=<url> SCCACHE_WEBDAV_USERNAME=...
#   SCCACHE_WEBDAV_PASSWORD=...
#   SCCACHE_REDIS=<redis url>
#   SCCACHE_GCS_BUCKET=<bucket> SCCACHE_GCS_KEY_PATH=<path>
#
# With no remote backend configured the cache is a capped local disk
# cache on the box: still shared across runs and shards on that box,
# just not across boxes. The mode is recorded in the evidence
# (cache-mode.txt) either way, so a slow gate says why.
#
# Fail-closed: a remote backend configured but sccache missing or
# unable to start aborts the shard before it compiles anything. A
# silently uncached run would hide a broken cache behind a green
# gate and the next batch would pay full price again.
#
# Cache namespacing: SCCACHE_S3_KEY_PREFIX / the local cache dir are
# suffixed with the rustc version and host target, so boxes on
# different toolchains never read each other's entries even if the
# operator points them at one bucket.

gate_cache_enable() {
    _gc_out="$1"
    mkdir -p "$_gc_out"
    _gc_env="$HOME/gate-cache.env"
    _gc_remote=""
    if [ -f "$_gc_env" ]; then
        # Allowlist parse: KEY=value, no eval, no sourcing.
        while IFS='=' read -r _gc_key _gc_value; do
            case "$_gc_key" in
                SCCACHE_BUCKET|SCCACHE_ENDPOINT|SCCACHE_REGION|\
                SCCACHE_S3_KEY_PREFIX|SCCACHE_S3_USE_SSL|\
                SCCACHE_WEBDAV_ENDPOINT|\
                SCCACHE_WEBDAV_USERNAME|SCCACHE_WEBDAV_PASSWORD|\
                SCCACHE_REDIS|SCCACHE_GCS_BUCKET|SCCACHE_GCS_KEY_PATH|\
                SCCACHE_GCS_RW_MODE|\
                AWS_ACCESS_KEY_ID|AWS_SECRET_ACCESS_KEY|\
                AWS_SESSION_TOKEN)
                    export "$_gc_key=$_gc_value"
                    case "$_gc_key" in
                        SCCACHE_BUCKET) _gc_remote="s3" ;;
                        SCCACHE_WEBDAV_ENDPOINT) _gc_remote="webdav" ;;
                        SCCACHE_REDIS) _gc_remote="redis" ;;
                        SCCACHE_GCS_BUCKET) _gc_remote="gcs" ;;
                    esac
                    ;;
            esac
        done < "$_gc_env"
    fi
    _gc_rustc="$(rustc --version 2>/dev/null | tr ' /' '__')"
    _gc_target="$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')"
    _gc_ns="whatnext-gate/${_gc_rustc:-unknown}/${_gc_target:-unknown}"
    if [ -n "${SCCACHE_BUCKET:-}" ] && [ -z "${SCCACHE_S3_KEY_PREFIX:-}" ]; then
        SCCACHE_S3_KEY_PREFIX="$_gc_ns"
        export SCCACHE_S3_KEY_PREFIX
    fi
    if ! command -v sccache >/dev/null 2>&1; then
        if [ -n "$_gc_remote" ]; then
            echo "gate cache: remote backend $_gc_remote configured" \
                 "but sccache is not installed; aborting" >&2
            echo "remote-$_gc_remote-missing-sccache" > "$_gc_out/cache-mode.txt"
            return 2
        fi
        echo "off-no-sccache" > "$_gc_out/cache-mode.txt"
        return 0
    fi
    if [ -z "$_gc_remote" ]; then
        SCCACHE_DIR="$HOME/.cache/sccache-gate/${_gc_rustc:-unknown}-${_gc_target:-unknown}"
        SCCACHE_CACHE_SIZE="${SCCACHE_CACHE_SIZE:-8G}"
        export SCCACHE_DIR SCCACHE_CACHE_SIZE
        mkdir -p "$SCCACHE_DIR"
    fi
    # Incremental compilation and sccache fight; the gate wants the
    # cache, and incremental artifacts are per-checkout anyway.
    CARGO_INCREMENTAL=0
    RUSTC_WRAPPER=sccache
    export CARGO_INCREMENTAL RUSTC_WRAPPER
    # Restart the server so it picks up this run's backend config:
    # a server left over from an earlier run would silently keep
    # the old (possibly local-only) configuration.
    sccache --stop-server >/dev/null 2>&1 || true
    if ! sccache --start-server >/dev/null 2>&1; then
        if ! sccache --show-stats >/dev/null 2>&1; then
            echo "gate cache: sccache server did not start; aborting" >&2
            echo "broken" > "$_gc_out/cache-mode.txt"
            return 2
        fi
    fi
    if [ -n "$_gc_remote" ]; then
        if sccache --show-stats 2>/dev/null | grep -qi "read.only"; then
            echo "gate cache: remote backend $_gc_remote is read-only;" \
                 "aborting" >&2
            echo "remote-$_gc_remote-read-only" > "$_gc_out/cache-mode.txt"
            return 2
        fi
        echo "remote-$_gc_remote" > "$_gc_out/cache-mode.txt"
    else
        echo "local" > "$_gc_out/cache-mode.txt"
    fi
    sccache --show-stats > "$_gc_out/cache-stats-before.txt" 2>&1 || true
    return 0
}

gate_cache_report() {
    _gc_out="$1"
    if command -v sccache >/dev/null 2>&1 && [ -n "${RUSTC_WRAPPER:-}" ]; then
        sccache --show-stats > "$_gc_out/cache-stats.txt" 2>&1 || true
    fi
}

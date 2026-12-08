#!/bin/sh
# Print the feature vertical-slice checklist (docs/FEATURE-DEV.md)
# with a domain name substituted, plus the files that domain
# already has in each layer. Print-only: this script generates
# no code and edits no files.
# Usage: scripts/new-feature-checklist.sh <domain>
# Example domains: chats, messages, business, groups, calls,
# channels, profile, status
set -eu
cd "$(dirname "$0")/.."

if [ $# -ne 1 ]; then
    echo "usage: scripts/new-feature-checklist.sh <domain>" >&2
    exit 2
fi
domain="$1"

list_existing() {
    # Print each path that exists, indented, or a none-yet line.
    found=0
    for path in "$@"; do
        if [ -e "$path" ]; then
            echo "    exists: $path"
            found=1
        fi
    done
    if [ "$found" -eq 0 ]; then
        echo "    none yet for this domain"
    fi
}

cat <<EOF
Feature checklist for domain: $domain
Full playbook: docs/FEATURE-DEV.md (MODULES.md wins on conflict)

Lane
  [ ] One branch off main for this job alone
  [ ] Regression test first for a behavioral fix (red, then green)
  [ ] scripts/check-change.sh, then the full gate on a box
      (scripts/box-gate.sh; docs/BOX-WORKFLOW.md)
  [ ] Evidence: gate bundle totals, inventory hash, exact HEAD
  [ ] Pull request to main (.github/pull_request_template.md)
  [ ] Required CI matrix green on the pull request
  [ ] Merge to main by pull request, branch deleted after merge

1. Contract (crates/backend/src/contract/)
  [ ] Command variant in commands.rs, answering event in
      events.rs, shared payload types in types.rs
EOF
list_existing \
    "crates/backend/src/contract/commands.rs" \
    "crates/backend/src/contract/events.rs" \
    "crates/backend/src/contract/types.rs"

cat <<EOF

2. Real backend handler (crates/backend/src/whatsapp/)
  [ ] Claimed by a try_handle function in the dispatch chain
      (session/dispatch.rs and its per-domain dispatch files)
  [ ] Protocol translation in translate/, one file per domain
EOF
list_existing \
    "crates/backend/src/whatsapp/$domain.rs" \
    "crates/backend/src/whatsapp/session/dispatch_$domain.rs" \
    "crates/backend/src/whatsapp/translate/$domain.rs"

cat <<EOF

3. Fake backend handler (crates/backend/src/fake/)
  [ ] Same command implemented on the fake, fixtures named
      fixture_ or scripted_, fail-once injection honored
EOF
list_existing "crates/backend/src/fake/$domain.rs"

cat <<EOF

4. App adoption (crates/app/src/live/)
  [ ] Command sent from the owning live module, event applied
      in live/events/, optimistic update paired with rollback
EOF
list_existing \
    "crates/app/src/live/$domain.rs" \
    "crates/app/src/live/events/$domain.rs"

cat <<EOF

5. UI surface and state
  [ ] Surface in its owning module (panels/, chatlist/,
      conversation/, rich_ui/, settings/; pure drawing in
      crates/ui-kit), colors and spacing from theme tokens only
  [ ] New state in the owning partition under
      crates/app/src/state/; a new field needs the statefield
      manifest line the preflight prints, approved in review
  [ ] Reachable in demo mode, selectable with --screen <name>
EOF
list_existing \
    "crates/app/src/state/$domain.rs" \
    "crates/app/src/panels/$domain.rs"

cat <<EOF

6. Locale keys
  [ ] Every new string a key in the owning domain file under
      crates/app/locales/, first segment matching the file;
      Indonesian mirror under crates/app/locales/id/ where
      docs/I18N.md requires it
EOF
list_existing "crates/app/locales/$domain.toml"

cat <<EOF

7. Store (only if the feature persists)
  [ ] Schema change as the next ladder step in
      crates/store/src/schema.rs plus the SCHEMA_VERSION bump
      in crates/store/src/lib.rs, in the same change

8. Tests per layer
  [ ] Contract test in crates/backend/tests/contract.rs style
  [ ] Fake and translate unit tests beside the code
  [ ] App test for the event application and its rollback;
      the new name shows in the test inventory diff

9. Feature matrix
  [ ] Row added or updated in docs/FEATURE-MATRIX.md, citing
      the real test names from step 8, limits stated honestly

10. Demo and screenshots
  [ ] Reachable with: cargo run -p app -- --demo
  [ ] UI change: before and after screenshots at identical
      framing (--screen <name> and the QA flags in
      crates/app/src/state/args.rs)

Docs truth
  [ ] Every doc the change makes stale updated in the same
      commit; scripts/check-docs.py green
EOF

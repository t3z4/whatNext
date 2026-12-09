#!/usr/bin/env python3
"""Token fence for the whatNext workspace (wave 0.5.0, T1 / ).

Fails when a MIGRATED surface carries a hard-coded UI structure
literal again: a numeric corner radius, an all-numeric color, or
a numeric font size. Values belong in `crates/ui-kit/src/tokens.rs`
or `crates/app/src/tokens.rs`, never as literals at call sites.

Scanned files: the surfaces migrated so far (see MIGRATED below):
the T1 set plus the business profile, bubble card, debug overlay
and ui-kit widget surfaces. The set only grows as more surfaces
migrate; the allowlist only ever shrinks (ratchet rule, same as
the module fences).

What counts as a literal (all numeric, in non-test code):
  CornerRadius::same(<int>) / .corner_radius(<int>)
  Color32::from_rgb(<int>, <int>, <int>) (decimal or hex)
  Color32::from_rgba_unmultiplied(<int>, <int>, <int>, <int>)
  Color32::from_rgba_unmultiplied_const(<int>, ...)
  Rgb(<int>, <int>, <int>) (decimal; hex Rgb stays the
  connect-shell palette home's spelling)
  Color32::from_gray(<int>) / from_black_alpha(<int>) /
  from_white_alpha(<int>)
  FontId::proportional(<num>) / FontId::monospace(<num>) /
  FontId::new(<num>, ...)
  semibold(<num>) / medium(<num>)
  RichText .size(<num>)

What is NOT flagged (deliberate):
  derivations off a token color, e.g.
  `from_rgba_unmultiplied(c.r(), c.g(), c.b(), 100)`;
  computed radii, e.g. `CornerRadius::same((h / 2.0) as u8)`;
  test modules (`#[cfg(test)]` / `mod tests` / `mod *_tests`);
  Margin / add_space / set_width numerics (positional geometry,
  not structure values; the spacing migration in T2 owns them).

Allowlist: scripts/token-fence-allowlist.txt, one `path:line`
per line (comments start with `#`). Empty today: zero
remaining literals in the migrated files.

Usage:
  scripts/check-tokens.py           scan the migrated set
  scripts/check-tokens.py --list    print the migrated file set
Exit code 0 means the fence holds.
"""

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ALLOWLIST_PATH = ROOT / "scripts" / "token-fence-allowlist.txt"

MIGRATED = [
    "crates/app/src/shell/viewer.rs",
    "crates/app/src/shell/viewer_helpers.rs",
    "crates/app/src/chatlist/mod.rs",
    "crates/app/src/chatlist/rows.rs",
    "crates/app/src/chatlist/filters.rs",
    "crates/app/src/panels/status.rs",
    "crates/app/src/panels/communities.rs",
    "crates/app/src/panels/community_query.rs",
    "crates/app/src/panels/channels.rs",
    "crates/app/src/connect.rs",
    "crates/app/src/connect_shell.rs",
    "crates/app/src/settings/privacy.rs",
    "crates/app/src/settings/notifications.rs",
    "crates/app/src/settings/help.rs",
    "crates/app/src/settings/advanced.rs",
    "crates/app/src/settings/blocked.rs",
    "crates/app/src/empty_states.rs",
    "crates/app/src/labels.rs",
    "crates/app/src/business.rs",
    "crates/app/src/panels/starred.rs",
    "crates/app/src/profile/dock.rs",
    "crates/app/src/profile/panel/dock_parts.rs",
    "crates/app/src/profile/panel/dock_group.rs",
    "crates/app/src/profile/gallery.rs",
    "crates/app/src/profile/disappearing.rs",
    "crates/app/src/profile/channel_dock.rs",
    "crates/app/src/profile/contact.rs",
    "crates/app/src/profile/members.rs",
    "crates/app/src/rich_ui/menus.rs",
    "crates/app/src/rich_ui/pickers.rs",
    "crates/app/src/rich_ui/mod.rs",
    "crates/app/src/rich_ui/group_create.rs",
    "crates/app/src/rich_ui/group_join.rs",
    "crates/app/src/rich_ui/menus/new_chat.rs",
    "crates/app/src/rich_ui/sticker_pack.rs",
    "crates/app/src/rich_ui/location_footer.rs",
    "crates/app/src/panels/calls_link_join.rs",
    "crates/app/src/panels/calls_favorites.rs",
    "crates/app/src/update/dialog.rs",
    "crates/app/src/doc_preview.rs",
    "crates/app/src/panels/channel_admin.rs",
    "crates/app/src/panels/community_create.rs",
    "crates/app/src/settings/shell.rs",
    "crates/app/src/settings/custom_theme.rs",
    "crates/app/src/lock_ui.rs",
    "crates/app/src/lock_pin.rs",
    "crates/app/src/shell/mod.rs",
    "crates/app/src/connect_passkey.rs",
    "crates/app/src/profile/own_business.rs",
    "crates/app/src/profile/business.rs",
    "crates/app/src/conversation/bubble/paint_cards.rs",
    "crates/app/src/conversation/bubble/measure.rs",
    "crates/app/src/conversation/bubble/media.rs",
    "crates/app/src/debug_ui.rs",
    "crates/ui-kit/src/widgets/menus.rs",
    "crates/ui-kit/src/widgets/inputs.rs",
    "crates/ui-kit/src/widgets/dialpad.rs",
    "crates/ui-kit/src/widgets/buttons.rs",
    "crates/ui-kit/src/widgets/dialog.rs",
    "crates/ui-kit/src/widgets/list_row.rs",
    "crates/ui-kit/src/widgets/indicators.rs",
]

PATTERNS = [
    ("radius literal", re.compile(r"CornerRadius::same\(\s*\d")),
    ("radius literal", re.compile(r"\.corner_radius\(\s*\d")),
    ("radius literal", re.compile(r"\.corner_radius\(CornerRadius::same\(\d")),
    (
        "color literal",
        re.compile(r"Color32::from_rgb\(\s*(?:0x[0-9A-Fa-f]+|\d+)\s*,\s*(?:0x[0-9A-Fa-f]+|\d+)\s*,\s*(?:0x[0-9A-Fa-f]+|\d+)\s*\)"),
    ),
    (
        "color literal",
        re.compile(r"Color32::from_rgba_unmultiplied_const\(\s*(?:0x[0-9A-Fa-f]+|\d+)\s*,"),
    ),
    ("color literal", re.compile(r"\bRgb\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*\)")),
    (
        "color literal",
        re.compile(r"Color32::from_rgba_unmultiplied\(\s*\d+\s*,\s*\d+\s*,\s*\d+\s*,\s*\d+\s*\)"),
    ),
    ("color literal", re.compile(r"Color32::from_gray\(\s*\d")),
    ("color literal", re.compile(r"Color32::from_black_alpha\(\s*\d")),
    ("color literal", re.compile(r"Color32::from_white_alpha\(\s*\d")),
    ("font-size literal", re.compile(r"FontId::(?:proportional|monospace|new)\(\s*\d")),
    ("font-size literal", re.compile(r"(?:semibold|medium)\(\s*\d")),
    ("font-size literal", re.compile(r"\.size\(\s*\d")),
]

TEST_MOD_RE = re.compile(r"^\s*(?:#\[cfg\(test\)\]\s*)?mod\s+\w*tests?\b")


def strip_test_modules(lines):
    """Return (line_no, text) pairs with #[cfg(test)] / test modules
    removed, by brace matching from the `mod ...tests` line."""
    out = []
    i = 0
    n = len(lines)
    while i < n:
        line = lines[i]
        if TEST_MOD_RE.match(line) and "{" in line:
            depth = 0
            while i < n:
                depth += lines[i].count("{") - lines[i].count("}")
                i += 1
                if depth <= 0:
                    break
            continue
        out.append((i + 1, line))
        i += 1
    return out


def load_allowlist():
    allowed = set()
    if ALLOWLIST_PATH.exists():
        for raw in ALLOWLIST_PATH.read_text().splitlines():
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            allowed.add(line)
    return allowed


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "--list":
        print("\n".join(MIGRATED))
        return 0
    allowed = load_allowlist()
    violations = []
    for rel in MIGRATED:
        path = ROOT / rel
        if not path.exists():
            violations.append(f"{rel}: migrated file missing from the tree")
            continue
        lines = path.read_text().splitlines()
        for lineno, text in strip_test_modules(lines):
            if text.strip().startswith("//"):
                continue
            for kind, pattern in PATTERNS:
                if pattern.search(text):
                    key = f"{rel}:{lineno}"
                    if key in allowed:
                        continue
                    violations.append(f"{key}: {kind}: {text.strip()[:100]}")
    if violations:
        print("token fence: hard-coded UI literals in migrated surfaces:")
        for v in violations:
            print(f"  {v}")
        print("move the value to crates/app/src/tokens.rs (or ui-kit/src/tokens.rs)")
        return 1
    print(f"token fence: clean ({len(MIGRATED)} migrated files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())

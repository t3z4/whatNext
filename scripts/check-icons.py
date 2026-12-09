#!/usr/bin/env python3
"""Icon pipeline fences for the whatNext workspace (DX-11).

The icon registries used to live twice: the Python font
generators in packaging/ carried one table and the Rust
renderer in crates/ui-kit/src/icons.rs carried another, and
nothing checked that they, the SVG sources, and the committed
fonts still agreed. This checker is the drift gate. It is
stdlib-only and offline: no fonttools, no network, no font
rebuild.

Single sources, and what is checked against them:

  - WDS icons: the SLOTS table in packaging/wds-icons.py is
    the source. It emits the generated Rust table in
    crates/ui-kit/src/icons/generated.rs, which the renderer's
    `wds_glyph()` consumes. The checker verifies the generated
    table matches SLOTS exactly (variant, codepoint, resting
    and filled SVG stems), that every named SVG exists in
    packaging/wds/, and that both committed WDS fonts carry
    exactly the slot codepoints in their cmap.
  - Material icons: the `glyph()` table in icons.rs is the
    source (packaging/material-icons.py already verifies its
    built fonts against it). The checker verifies every Icon
    enum variant has a glyph arm, that a codepoint shared by
    two variants is shared under the same Material name (the
    intentional aliases: Videocam/Video, ChatLines/ChatPlus,
    and the WDS-routed variants' placeholder arms), that each
    arm's Material name is among the generator's WANTED
    candidates for that variant, and that both committed
    Material fonts carry every renderer codepoint.
  - Font-only glyphs: the Material generator subsets a few
    glyphs the renderer does not draw (FONT_ONLY_WANTED:
    Users, Contrast, Database, Menu). The committed Material
    fonts may therefore carry exactly that many codepoints
    beyond the renderer's set, no more. A new font-only entry
    in WANTED fails here until this list is updated in the
    same change, reviewed like a manifest change.
  - WDS-routed variants missing from WANTED is expected:
    ChatPlus, Channel, Communities, CalendarSearch and MetaAi
    are drawn from the WDS fonts, so the Material generator
    never subsets them. Any other variant missing from WANTED
    fails.

The committed fonts are read through their cmap (format 4),
head, hhea, hmtx, loca and glyf tables: codepoint coverage
plus each glyph's ink bounds against the shared icon grid
(unitsPerEm 960, ascent 1056, descent -96, advance 960).
Ink offsets from the em-box center are bounded, so a
regenerated font whose glyphs drift or rescale fails here
instead of reading off-center in discs and rows. Layout
glyphs keep their designed asymmetry (a play triangle, a
share arrow); the bound is a drift fence, not a demand
that every mark's ink center on the box. Avatar glyphs,
which the renderer centers on their ink, carry the
tighter bound.

Usage:
  check-icons.py              run all icon checks
  check-icons.py --only wds       WDS checks only
  check-icons.py --only material  Material checks only
  check-icons.py --only ink       glyph ink bounds only

Exit code 0 means every check holds. Counts are printed on
every run.
"""

import ast
import re
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS_RS = ROOT / "crates" / "ui-kit" / "src" / "icons.rs"
GENERATED_RS = ROOT / "crates" / "ui-kit" / "src" / "icons" / "generated.rs"
WDS_PY = ROOT / "packaging" / "wds-icons.py"
MATERIAL_PY = ROOT / "packaging" / "material-icons.py"
SVG_DIR = ROOT / "packaging" / "wds"
FONTS = ROOT / "crates" / "ui-kit" / "assets" / "fonts"

# WANTED entries the Material generator subsets but the
# renderer never draws (see the module docstring).
FONT_ONLY_WANTED = {"Users", "Contrast", "Database", "Menu"}


def literal_table(path, name):
    """Evaluate a top-level `NAME = <literal>` assignment."""
    tree = ast.parse(path.read_text())
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
            isinstance(t, ast.Name) and t.id == name for t in node.targets
        ):
            return ast.literal_eval(node.value)
    raise RuntimeError(f"{name} not found in {path}")


def parse_icons_rs():
    text = ICONS_RS.read_text()
    enum_body = re.search(r"pub enum Icon \{(.*?)\n\}", text, re.S).group(1)
    variants = re.findall(r"^\s+(\w+),", enum_body, re.M)
    glyph_body = re.search(
        r"pub fn glyph\(icon: Icon\) -> char \{(.*?)\n\}", text, re.S
    ).group(1)
    glyph = {}
    names = {}
    for line in glyph_body.splitlines():
        m = re.search(
            r"((?:Icon::\w+(?:\s*\|\s*)?)+)\s*=>\s*'\\u\{([0-9a-fA-F]+)\}'"
            r"(?:\s*,?\s*//\s*(\S+))?",
            line,
        )
        if not m:
            continue
        cp = int(m.group(2), 16)
        for variant in re.findall(r"Icon::(\w+)", m.group(1)):
            glyph[variant] = cp
            if m.group(3):
                names[variant] = m.group(3)
    return variants, glyph, names


def parse_generated():
    text = GENERATED_RS.read_text()
    out = []
    for variant, cp, rest, fill in re.findall(
        r'\(Icon::(\w+),\s*\'\\u\{([0-9a-fA-F]+)\}\',\s*"([^"]+)",\s*"([^"]+)"\)',
        text,
    ):
        out.append((variant, int(cp, 16), rest, fill))
    return out


def cmap_glyphs(path):
    """Codepoint to glyph id from a TTF's cmap (format 4 only)."""
    data = path.read_bytes()
    (num_tables,) = struct.unpack_from(">H", data, 4)
    cmap_off = None
    for i in range(num_tables):
        rec = 12 + i * 16
        if data[rec:rec + 4] == b"cmap":
            (cmap_off,) = struct.unpack_from(">I", data, rec + 8)
    if cmap_off is None:
        raise RuntimeError(f"no cmap table in {path}")
    (n_sub,) = struct.unpack_from(">H", data, cmap_off + 2)
    codepoints = {}
    for i in range(n_sub):
        rec = cmap_off + 4 + i * 8
        _, _, sub_off = struct.unpack_from(">HHI", data, rec)
        base = cmap_off + sub_off
        (fmt,) = struct.unpack_from(">H", data, base)
        if fmt != 4:
            continue
        (seg_count,) = struct.unpack_from(">H", data, base + 6)
        seg_count //= 2
        end_base = base + 14
        start_base = end_base + 2 * seg_count + 2
        delta_base = start_base + 2 * seg_count
        range_base = delta_base + 2 * seg_count
        for s in range(seg_count):
            (end,) = struct.unpack_from(">H", data, end_base + 2 * s)
            (start,) = struct.unpack_from(">H", data, start_base + 2 * s)
            (delta,) = struct.unpack_from(">h", data, delta_base + 2 * s)
            (roff,) = struct.unpack_from(">H", data, range_base + 2 * s)
            for cp in range(start, min(end, 0xFFFF) + 1):
                if roff == 0:
                    gid = (cp + delta) % 65536
                else:
                    glyph_index_off = range_base + 2 * s + roff + 2 * (cp - start)
                    (gid,) = struct.unpack_from(">H", data, glyph_index_off)
                    if gid:
                        gid = (gid + delta) % 65536
                if gid:
                    codepoints[cp] = gid
    return codepoints


def cmap_codepoints(path):
    return set(cmap_glyphs(path))


def font_tables(data):
    (num_tables,) = struct.unpack_from(">H", data, 4)
    tables = {}
    for i in range(num_tables):
        rec = 12 + i * 16
        tag = data[rec:rec + 4].decode("latin1")
        offset, length = struct.unpack_from(">II", data, rec + 8)
        tables[tag] = (offset, length)
    return tables


def glyph_ink(path):
    """(metrics, {codepoint: (advance, x_min, y_min, x_max, y_max)})
    read from the font's own tables, stdlib only."""
    data = path.read_bytes()
    tables = font_tables(data)
    head = tables["head"][0]
    (upem,) = struct.unpack_from(">H", data, head + 18)
    (loc_format,) = struct.unpack_from(">h", data, head + 50)
    hhea = tables["hhea"][0]
    ascent, descent = struct.unpack_from(">hh", data, hhea + 4)
    (h_metrics,) = struct.unpack_from(">H", data, hhea + 34)
    maxp = tables["maxp"][0]
    (num_glyphs,) = struct.unpack_from(">H", data, maxp + 4)
    loca = tables["loca"][0]
    offsets = []
    for gid in range(num_glyphs + 1):
        if loc_format == 0:
            (off,) = struct.unpack_from(">H", data, loca + gid * 2)
            offsets.append(off * 2)
        else:
            (off,) = struct.unpack_from(">I", data, loca + gid * 4)
            offsets.append(off)
    glyf = tables["glyf"][0]
    hmtx = tables["hmtx"][0]
    ink = {}
    for cp, gid in cmap_glyphs(path).items():
        metric = min(gid, h_metrics - 1)
        (advance,) = struct.unpack_from(">H", data, hmtx + metric * 4)
        if offsets[gid] == offsets[gid + 1]:
            ink[cp] = (advance, None, None, None, None)
            continue
        x_min, y_min, x_max, y_max = struct.unpack_from(
            ">hhhh", data, glyf + offsets[gid] + 2
        )
        ink[cp] = (advance, x_min, y_min, x_max, y_max)
    return (upem, ascent, descent), ink


# The glyphs avatar discs and the verified badge center on
# their ink (draw_centered_ink), by font and codepoint:
# Person, Group and Check from Material; Channel,
# Communities and MetaAi from WDS.
AVATAR_INK = {
    "material-symbols.ttf": {0xF0D3, 0xF233, 0xE668},
    "material-symbols-filled.ttf": {0xF0D3, 0xF233, 0xE668},
    "wds.ttf": {0xE002, 0xE003, 0xE006},
    "wds-filled.ttf": {0xE002, 0xE003, 0xE006},
}


def check_ink(problems):
    checked = 0
    worst_layout = (0.0, "")
    worst_avatar = (0.0, "")
    for font_name in (
        "material-symbols.ttf",
        "material-symbols-filled.ttf",
        "wds.ttf",
        "wds-filled.ttf",
    ):
        (upem, ascent, descent), ink = glyph_ink(FONTS / font_name)
        if (upem, ascent, descent) != (960, 1056, -96):
            problems.append(
                f"ICON INK {font_name}: grid upem/ascent/descent "
                f"{upem}/{ascent}/{descent}, expected 960/1056/-96; "
                "both icon families share one grid so egui centers "
                "them identically"
            )
            continue
        box_center_y = (ascent + descent) / 2
        for cp, (advance, x_min, y_min, x_max, y_max) in sorted(ink.items()):
            checked += 1
            if x_min is None:
                problems.append(
                    f"ICON INK {font_name} U+{cp:04X}: glyph has no ink"
                )
                continue
            if advance != upem:
                problems.append(
                    f"ICON INK {font_name} U+{cp:04X}: advance "
                    f"{advance}, expected the full em {upem}"
                )
            width = (x_max - x_min) / upem
            height = (y_max - y_min) / upem
            if width > 1.05 or height > 1.05:
                problems.append(
                    f"ICON INK {font_name} U+{cp:04X}: ink scale "
                    f"{width:.3f} x {height:.3f} em exceeds the grid"
                )
            off_x = abs((x_min + x_max) / 2 - advance / 2) / upem
            off_y = abs((y_min + y_max) / 2 - box_center_y) / upem
            offset = max(off_x, off_y)
            if cp in AVATAR_INK[font_name]:
                if offset > worst_avatar[0]:
                    worst_avatar = (offset, f"{font_name} U+{cp:04X}")
                if offset > 0.03:
                    problems.append(
                        f"ICON INK {font_name} U+{cp:04X}: avatar ink "
                        f"offset {offset:.3f} em from the box center; "
                        "the disc centring correction would have to "
                        "move the mark visibly"
                    )
            else:
                if offset > worst_layout[0]:
                    worst_layout = (offset, f"{font_name} U+{cp:04X}")
                if offset > 0.07:
                    problems.append(
                        f"ICON INK {font_name} U+{cp:04X}: ink offset "
                        f"{offset:.3f} em from the box center exceeds "
                        "the designed-asymmetry bound"
                    )
    return checked, worst_layout, worst_avatar


def check_wds(problems):
    slots = literal_table(WDS_PY, "SLOTS")
    generated = parse_generated()
    slot_rows = [(v, cp, rest, fill) for v, rest, fill, cp in slots]
    if generated != slot_rows:
        problems.append(
            "ICON WDS TABLE: crates/ui-kit/src/icons/generated.rs does "
            f"not match the SLOTS table in packaging/wds-icons.py: "
            f"generated {generated} vs slots {slot_rows}; regenerate "
            "with python3 packaging/wds-icons.py --write-table"
        )
    for variant, _cp, rest, fill in slot_rows:
        for stem in {rest, fill}:
            if not (SVG_DIR / f"{stem}.svg").exists():
                problems.append(
                    f"ICON WDS SOURCE {variant}: packaging/wds/{stem}.svg "
                    "named in SLOTS does not exist"
                )
    expected = {cp for _, cp, _, _ in slot_rows}
    for font_name in ("wds.ttf", "wds-filled.ttf"):
        cmap = cmap_codepoints(FONTS / font_name)
        if cmap != expected:
            problems.append(
                f"ICON WDS FONT {font_name}: cmap "
                f"{sorted(hex(c) for c in cmap)} != the SLOTS codepoints "
                f"{sorted(hex(c) for c in expected)}; rebuild with "
                "python3 packaging/wds-icons.py"
            )
    return len(slot_rows)


def check_material(problems):
    variants, glyph, names = parse_icons_rs()
    wanted = dict(literal_table(MATERIAL_PY, "WANTED"))
    wds_variants = {v for v, _, _, _ in parse_generated()}

    for variant in variants:
        if variant not in glyph:
            problems.append(
                f"ICON MATERIAL {variant}: enum variant has no glyph() "
                "arm in crates/ui-kit/src/icons.rs"
            )
    for variant in glyph:
        if variant not in variants:
            problems.append(
                f"ICON MATERIAL {variant}: glyph() arm for a variant "
                "that is not in the Icon enum"
            )
    # Shared codepoints are aliases only under one Material name.
    by_cp = {}
    for variant, cp in glyph.items():
        by_cp.setdefault(cp, []).append(variant)
    for cp, vs in sorted(by_cp.items()):
        if len(vs) > 1:
            shared_names = {names.get(v) for v in vs}
            if len(shared_names) != 1:
                problems.append(
                    f"ICON MATERIAL U+{cp:04X}: shared by {sorted(vs)} "
                    f"under different Material names {sorted(str(n) for n in shared_names)}; "
                    "a shared codepoint must be one glyph drawn for "
                    "several variants"
                )
    for variant, cp in sorted(glyph.items()):
        if variant in wanted:
            if names.get(variant) is not None and names[variant] not in wanted[variant]:
                problems.append(
                    f"ICON MATERIAL {variant}: glyph() names "
                    f"{names[variant]}, not among the WANTED candidates "
                    f"{wanted[variant]} in packaging/material-icons.py"
                )
        elif variant not in wds_variants:
            problems.append(
                f"ICON MATERIAL {variant}: not in the WANTED table in "
                "packaging/material-icons.py and not WDS-routed; the "
                "Material fonts would not subset its glyph"
            )
    extra_wanted = set(wanted) - set(variants)
    if extra_wanted != FONT_ONLY_WANTED:
        problems.append(
            f"ICON MATERIAL WANTED: entries not in the Icon enum are "
            f"{sorted(extra_wanted)}, expected the reviewed font-only "
            f"set {sorted(FONT_ONLY_WANTED)}; update FONT_ONLY_WANTED "
            "in scripts/check-icons.py in the same change"
        )
    expected = set(glyph.values())
    for font_name in ("material-symbols.ttf", "material-symbols-filled.ttf"):
        cmap = cmap_codepoints(FONTS / font_name)
        missing = expected - cmap
        if missing:
            problems.append(
                f"ICON MATERIAL FONT {font_name}: renderer codepoints "
                f"missing from the font cmap: "
                f"{sorted(hex(c) for c in missing)}; rebuild with "
                "python3 packaging/material-icons.py"
            )
        extras = cmap - expected
        if len(extras) != len(FONT_ONLY_WANTED):
            problems.append(
                f"ICON MATERIAL FONT {font_name}: carries "
                f"{len(extras)} codepoints beyond the renderer's set "
                f"({sorted(hex(c) for c in extras)}), expected exactly "
                f"{len(FONT_ONLY_WANTED)} (the font-only WANTED entries)"
            )
    return len(variants), len(expected)


def main(argv):
    only = None
    if "--only" in argv:
        only = argv[argv.index("--only") + 1]
    problems = []
    if only in (None, "wds"):
        n = check_wds(problems)
        print(f"wds icons: {n} slots checked against SLOTS, the SVG "
              "sources and both WDS fonts")
    if only in (None, "ink"):
        n, layout, avatar = check_ink(problems)
        print(f"icon ink: {n} glyphs measured against the shared grid; "
              f"largest layout offset {layout[0]:.3f} em ({layout[1]}), "
              f"largest avatar offset {avatar[0]:.3f} em ({avatar[1]})")
    if only in (None, "material"):
        n, cps = check_material(problems)
        print(f"material icons: {n} variants, {cps} renderer codepoints "
              "checked against WANTED and both Material fonts")
    if problems:
        print("ICON CHECKS FAILED:")
        for p in problems:
            print(f"  - {p}")
        return 1
    print("icon checks: all checks pass")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

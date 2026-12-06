#!/usr/bin/env python3
"""Locale catalog fences for the whatNext workspace (DX-11).

The module fences (scripts/check_modules.py) already own the
locale domain split: which files exist, which domain each key
belongs to, and that no key is defined twice in English. This
checker owns the reference integrity the fences cannot see:

  1. Every literal key passed to `t(` / `tf(` / `t_in(` in
     crates/app/src exists in the merged English catalog. A
     typo'd key would otherwise ship as a raw-key label, because
     the lookup falls back to the key itself.
  2. Every literal passed to the two helpers that take a raw
     key and look it up themselves (`section_label` in the
     status panel, `identity_circle_button` in the business
     profile) exists in the English catalog. A broader
     key-shaped-literal scan is not possible: the settings
     document's field names share the dotted shape
     (`account.name`, `chats.theme`) and are a different
     namespace, so rule 2 stays scoped to the known helpers;
     extend KEY_HELPERS when a new one appears.
  3. Every English key is referenced: by a literal anywhere in
     crates/app/src (call sites and the i18n tests' key lists
     both count), or by the reviewed dynamic pattern list
     below. Unreferenced keys are orphans and fail.
  4. The files on disk are exactly the files the loader merges
     (the EN_FILES / ID_FILES tables in crates/app/src/i18n.rs),
     so a catalog file the loader never reads cannot drift in
     unnoticed.
  5. Indonesian integrity, mirroring the i18n.rs tests: every
     Indonesian key exists in English with the same
     placeholders, the primary domains (common, chatlist,
     settings) are complete, and the primary prefix sets of the
     mixed domains are complete. See docs/I18N.md.

Dynamic keys: the only keys the code builds at run time are
`time.month_<n>` (n = 1..12) and `time.weekday_<n>` (n = 0..6),
via `month_name` / `weekday_name` in i18n.rs and one direct
`time.weekday_{n}` format in the conversation search panel.
They are enumerated in DYNAMIC_KEYS below; adding another
dynamic construction means extending that list in the same
change, reviewed like a manifest change.

One literal is exempt from rule 1 on purpose: `no.such.key` is
the i18n test's deliberate unknown key, proving that unknown
keys surface as themselves. It is listed in KNOWN_NON_KEYS.

Usage:
  check-locales.py            run all locale checks
  check-locales.py --counts   print the catalog counts only

Exit code 0 means every check holds. The counts report is
printed on every run: English and Indonesian totals per domain
file, so coverage drift is visible in the fences output.
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP_SRC = ROOT / "crates" / "app" / "src"
LOCALES = ROOT / "crates" / "app" / "locales"
I18N_RS = APP_SRC / "i18n.rs"

# Keys built by format! at run time (see the module docstring).
DYNAMIC_KEYS = {f"time.month_{n}" for n in range(1, 13)} | {
    f"time.weekday_{n}" for n in range(7)
}

# Literals that look like lookups but are not keys (see above).
KNOWN_NON_KEYS = {"no.such.key"}

# Indonesian completeness, mirroring the i18n.rs tests
# (indonesian_primary_domains_are_complete and
# indonesian_primary_prefixes_are_complete). Keep the two in
# step: the tests are the runtime proof, this list is the
# fence-side copy the DX-11 checker enforces before tests run.
ID_COMPLETE_DOMAINS = ("common", "chatlist", "settings")
ID_PRIMARY_PREFIXES = {
    "shell": ("nav.", "sync.", "account.", "lockscreen.", "shortcuts."),
    "conversation": ("conversation.", "menu.", "chat."),
    "panels": ("empty.", "groups.", "group."),
}
ID_PRIMARY_EXTRA = {
    "panels": {"starred.empty", "channels.empty", "communities.empty", "updates.empty"},
}

LOOKUP_RE = re.compile(r'\b(?:t|tf)\(\s*"([a-z0-9_.]+)"')
T_IN_RE = re.compile(r'\bt_in\(\s*[^,]+,\s*"([a-z0-9_.]+)"')
# Helpers that receive a raw locale key and look it up
# themselves; their literal arguments are lookups too (rule 2).
KEY_HELPERS = (
    re.compile(r'\bsection_label\(\s*ui,\s*t,\s*"([a-z0-9_.]+)"'),
    re.compile(r'\bidentity_circle_button\([^)]*?,\s*"([a-z0-9_.]+)"\s*,'),
)
PLACEHOLDER_RE = re.compile(r"\{[^}]*\}")


def load_catalog(files):
    """Merge (domain, path) catalog files; report duplicates."""
    merged = {}
    problems = []
    per_domain = {}
    for domain, path in files:
        with path.open("rb") as fh:
            table = tomllib.load(fh)
        per_domain[domain] = len(table)
        for key, value in table.items():
            if key in merged:
                problems.append(
                    f"LOCALE DUPLICATE {key}: defined more than once "
                    "across the catalog files; the loader merge "
                    "would shadow"
                )
            if not isinstance(value, str) or not value:
                problems.append(f"LOCALE VALUE {key}: empty or not a string")
            merged[key] = value
    return merged, per_domain, problems


def loader_files():
    """The (locale, domain, path) files i18n.rs merges, parsed
    from its EN_FILES / ID_FILES include_str! tables."""
    text = I18N_RS.read_text()
    out = []
    for const_name, prefix in (("EN_FILES", ""), ("ID_FILES", "id")):
        m = re.search(rf"const {const_name}[^=]*=\s*&\[([^\]]*)\]", text, re.S)
        if m is None:
            return None
        for domain, rel in re.findall(
            r'\("(\w+)",\s*include_str!\("\.\./locales/([^"]+)"\)\)', m.group(1)
        ):
            out.append((prefix or "en", domain, LOCALES / rel))
    return out


def placeholders(value):
    return sorted(PLACEHOLDER_RE.findall(value))


def run_checks():
    problems = []

    listed = loader_files()
    if listed is None:
        return ["LOCALE LOADER: EN_FILES / ID_FILES not parseable in i18n.rs"]
    on_disk = set()
    for path in sorted(LOCALES.rglob("*.toml")):
        on_disk.add(path)
    listed_paths = {path for _, _, path in listed}
    for path in sorted(on_disk - listed_paths):
        problems.append(
            f"LOCALE FILE {path.relative_to(ROOT)}: on disk but never "
            "merged by the loader (not in EN_FILES / ID_FILES in i18n.rs)"
        )
    for path in sorted(listed_paths - on_disk):
        problems.append(
            f"LOCALE FILE {path.relative_to(ROOT)}: merged by the loader "
            "but missing on disk"
        )

    en_files = [(d, p) for loc, d, p in listed if loc == "en"]
    id_files = [(d, p) for loc, d, p in listed if loc == "id"]
    en, en_counts, en_problems = load_catalog(en_files)
    idmap, id_counts, id_problems = load_catalog(id_files)
    problems += en_problems + id_problems

    sources = {}
    for path in sorted(APP_SRC.rglob("*.rs")):
        sources[path] = path.read_text(errors="ignore")
    all_text = "\n".join(sources.values())

    # Rule 1: literal lookups resolve.
    looked_up = set()
    for text in sources.values():
        looked_up |= set(LOOKUP_RE.findall(text))
        looked_up |= set(T_IN_RE.findall(text))
    for key in sorted(looked_up - set(en) - KNOWN_NON_KEYS):
        problems.append(
            f"LOCALE MISSING {key}: passed to t/tf/t_in in crates/app/src "
            "but not defined in the English catalog; the lookup would "
            "render the raw key"
        )

    # Rule 2: literals handed to the key-taking helpers resolve.
    for text in sources.values():
        for helper_re in KEY_HELPERS:
            for literal in helper_re.findall(text):
                if literal not in en:
                    problems.append(
                        f"LOCALE MISSING {literal}: passed to a key-taking "
                        "helper in crates/app/src but not defined in the "
                        "English catalog"
                    )
    problems = sorted(set(problems))

    # Rule 3: no orphans.
    for key in sorted(en):
        if key in DYNAMIC_KEYS:
            continue
        if f'"{key}"' not in all_text:
            problems.append(
                f"LOCALE ORPHAN {key}: defined in the English catalog "
                "but referenced nowhere in crates/app/src (no literal, "
                "not a reviewed dynamic key); remove it or wire it up"
            )

    # Rule 5: Indonesian integrity.
    for key, value in sorted(idmap.items()):
        if key not in en:
            problems.append(
                f"LOCALE ID-ONLY {key}: translated but has no English source"
            )
        elif placeholders(value) != placeholders(en[key]):
            problems.append(
                f"LOCALE PLACEHOLDERS {key}: id placeholders "
                f"{placeholders(value)} != en {placeholders(en[key])}"
            )
    en_by_domain = {}
    for domain, path in en_files:
        with path.open("rb") as fh:
            en_by_domain[domain] = tomllib.load(fh)
    id_by_domain = {}
    for domain, path in id_files:
        with path.open("rb") as fh:
            id_by_domain[domain] = tomllib.load(fh)
    for domain in ID_COMPLETE_DOMAINS:
        missing = sorted(set(en_by_domain.get(domain, {})) - set(id_by_domain.get(domain, {})))
        if missing:
            problems.append(
                f"LOCALE ID INCOMPLETE {domain}: primary domain misses "
                f"{missing}; the primary surfaces must stay fully translated"
            )
    for domain, prefixes in ID_PRIMARY_PREFIXES.items():
        extra = ID_PRIMARY_EXTRA.get(domain, set())
        have = id_by_domain.get(domain, {})
        missing = [
            key
            for key in en_by_domain.get(domain, {})
            if (key.startswith(prefixes) or key in extra) and key not in have
        ]
        if missing:
            problems.append(
                f"LOCALE ID INCOMPLETE {domain}: primary keys miss "
                f"{sorted(missing)}"
            )

    counts = (en_counts, id_counts, len(en), len(idmap), len(looked_up))
    return problems, counts


def print_counts(counts):
    en_counts, id_counts, en_total, id_total, looked_up = counts
    print("locale counts:")
    for domain in sorted(set(en_counts) | set(id_counts)):
        print(f"  {domain:<14} en {en_counts.get(domain, 0):>4}  id {id_counts.get(domain, 0):>4}")
    print(f"  {'total':<14} en {en_total:>4}  id {id_total:>4}")
    print(f"  literal t/tf/t_in keys referenced: {looked_up}")


def main(argv):
    result = run_checks()
    if isinstance(result, list):
        problems, counts = result, None
    else:
        problems, counts = result
    if counts is not None:
        print_counts(counts)
    if "--counts" in argv:
        return 0 if not problems else 1
    if problems:
        print("LOCALE CHECKS FAILED:")
        for p in problems:
            print(f"  - {p}")
        return 1
    print("locale checks: all checks pass")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

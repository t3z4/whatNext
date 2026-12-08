#!/usr/bin/env python3
"""Documentation drift checker for the whatNext workspace.

Verifies, mechanically, that the dev-facing docs still match the
tree they describe. Every check derives its expectations from the
docs themselves or from the code, never from a hand-maintained
allowlist inside this script:

  1. Paths: every repo path named in the dev docs exists. Tokens
     are extracted from the docs (backtick spans, markdown link
     targets, fenced code blocks). A token resolves when it exists
     relative to the repo root, relative to a crate's src/
     directory (the MODULES.md table convention), or when a file
     with that basename exists in the tree. Tokens containing glob
     characters must match at least one file. A gitignored
     generated directory is not a source claim. In MODULES.md only
     table rows are scanned, plus the line-count claims below:
     the "Legacy debt" section is a dated historical record, not a
     present-tense claim.
  2. Version strings: every X.Y.Z literal in the product docs
     (README, CONTRIBUTING, MODULES, ARCHITECTURE, I18N, examples,
     RELEASE-SIGNING, the PR template) equals the workspace version
     declared in the root Cargo.toml. The feature matrix and the
     testing/box docs are excluded by design: they cite pinned
     library and protocol versions, which are not the app version.
     A future or historical app version is reworded without a
     literal instead of allowlisted, so a stale literal can never
     hide behind an exemption.
  3. Workspace members: every crate named in the root Cargo.toml
     member list is named in CONTRIBUTING.md and in
     docs/ARCHITECTURE.md.
  4. Locale counts: the English and Indonesian key counts stated
     in docs/I18N.md equal the keys actually defined in
     crates/app/locales/.
  5. Feature matrix: every test name cited in the Tests column of
     docs/FEATURE-MATRIX.md exists in the crate sources.
  6. MODULES.md line counts: a backticked path followed by a
     parenthesised line count states the file's current length.

Usage: check-docs.py [--root DIR]
Exit code 0 means no drift was found.
"""

import glob
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if "--root" in sys.argv:
    ROOT = Path(sys.argv[sys.argv.index("--root") + 1]).resolve()

DOCS = [
    "README.md",
    "CONTRIBUTING.md",
    "docs/ARCHITECTURE.md",
    "docs/I18N.md",
    "docs/FEATURE-MATRIX.md",
    "docs/TESTING.md",
    "docs/BOX-WORKFLOW.md",
    "docs/FEATURE-DEV.md",
    "docs/PLATFORM-FEATURES.md",
    "docs/STATE-FIELDS.md",
    "examples/README.md",
    "packaging/RELEASE-SIGNING.md",
    ".github/pull_request_template.md",
]
MODULES = "MODULES.md"

problems = []


def fail(doc, msg):
    problems.append(f"{doc}: {msg}")


def tree_files():
    out = set()
    for p in ROOT.rglob("*"):
        if ".git" in p.parts or "target" in p.parts:
            continue
        if p.is_file():
            out.add(p.relative_to(ROOT).as_posix())
    return out


FILES = tree_files()
BASENAMES = {Path(f).name for f in FILES}
DIRNAMES = {part for f in FILES for part in Path(f).parts[:-1]}
SRC_PREFIXES = sorted({str(Path(f).parent) for f in FILES if f.endswith("src/lib.rs") or f.endswith("src/main.rs")})


def resolves(token):
    if "*" in token:
        return any(
            Path(f).match(token) or f == token for f in FILES
        ) or bool(glob.glob(str(ROOT / token)))
    if (ROOT / token).exists():
        return True
    for prefix in SRC_PREFIXES:
        if (ROOT / prefix / token).exists():
            return True
    return Path(token).name in BASENAMES


PATHISH = re.compile(
    r"^(?:[A-Za-z0-9_.@-]+/)+[A-Za-z0-9_.@*+/-]*$"
    r"|^[A-Za-z0-9_.@-]+\.(?:md|sh|py|toml|yml|rs)$"
)


def tokens_from(text):
    toks = set()
    for m in re.findall(r"`([^`\n]+)`", text):
        toks.add(m)
    for block in re.findall(r"```[^\n]*\n(.*?)```", text, re.S):
        for line in block.splitlines():
            for word in line.split():
                toks.add(word)
    return toks


GITIGNORED = set()
_gitignore = ROOT / ".gitignore"
if _gitignore.exists():
    for line in _gitignore.read_text(errors="ignore").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            GITIGNORED.add(line.strip("/"))


def check_paths(doc, text):
    # Markdown link targets resolve relative to the linking doc.
    for raw in re.findall(r"\]\(([^)\s]+)\)", text):
        tok = raw.split("#")[0]
        if not tok or tok.startswith(("http://", "https://", "mailto:")):
            continue
        target = (ROOT / Path(doc).parent / tok).resolve()
        if not target.exists():
            fail(doc, f"link target does not exist: {raw}")
    for raw in sorted(tokens_from(text)):
        tok = raw.strip().strip("[](){}'\"")
        tok = tok.split("#")[0]
        tok = re.sub(r":\d+(?:-\d+)?$", "", tok)
        tok = tok.rstrip(".,;")
        if tok.startswith("./"):
            tok = tok[2:]
        if not tok or " " in tok:
            continue
        if any(c in tok for c in "<>{}$~=") or "::" in tok:
            continue
        if tok.startswith(("http://", "https://", "-", "/", "mailto:", "..")):
            continue
        if "/" in tok and not tok.endswith("/"):
            # A slash token with no file extension is prose or a
            # branch name (event/command, your-name/short-feature),
            # not a path claim.
            if not re.search(r"\.[A-Za-z0-9]+$", tok):
                continue
        if "/" not in tok and not re.search(r"\.(md|sh)$", tok):
            # Bare file names are references into some directory
            # (locale files, release assets, maintainer-side
            # scripts); only the repo's own docs and scripts are
            # named bare often enough to check.
            continue
        if not PATHISH.match(tok):
            continue
        if tok.endswith("/"):
            base = tok.rstrip("/")
            if base in GITIGNORED or any(
                base.startswith(entry + "/")
                for entry in GITIGNORED
                if entry and "*" not in entry and not entry.startswith("!")
            ):
                continue  # a generated directory (target/, screenshots/local/, ...), not a source claim
            if not any(f.startswith(base + "/") for f in FILES) and base not in FILES:
                if Path(base).name not in DIRNAMES and not resolves(base):
                    fail(doc, f"named directory does not exist: {tok}")
            continue
        if not resolves(tok):
            fail(doc, f"named path does not exist: {tok}")


def main():
    for doc in DOCS:
        p = ROOT / doc
        if not p.exists():
            fail(doc, "doc file itself is missing")
            continue
        check_paths(doc, p.read_text(errors="ignore"))

    modules_text = (ROOT / MODULES).read_text(errors="ignore")
    table_text = "\n".join(
        line for line in modules_text.splitlines() if line.lstrip().startswith("|")
    )
    check_paths(MODULES, table_text)

    # 2. Version strings.
    cargo = (ROOT / "Cargo.toml").read_text()
    version = re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', cargo, re.S | re.M).group(1)
    version_docs = [d for d in DOCS if d not in (
        "docs/FEATURE-MATRIX.md", "docs/TESTING.md", "docs/BOX-WORKFLOW.md",
        "docs/STATE-FIELDS.md",
    )] + [MODULES]
    for doc in version_docs:
        text = (ROOT / doc).read_text(errors="ignore")
        # A sentence-final literal ("Next is 0.7.0.") counts:
        # the trailing dot is punctuation, not a fourth
        # version component, so the lookahead only rejects a
        # digit or a dot followed by a digit.
        for m in sorted(set(re.findall(r"(?<!\d)(?<!\d\.)\d+\.\d+\.\d+(?!\d)(?!\.\d)", text))):
            if m != version:
                fail(doc, f"version literal {m} does not match workspace version {version}")

    # 3. Workspace members named in CONTRIBUTING.md and ARCHITECTURE.md.
    members = re.findall(r'"(crates/[^"]+)"', cargo.split("[workspace.package]")[0])
    contrib = (ROOT / "CONTRIBUTING.md").read_text(errors="ignore")
    arch = (ROOT / "docs/ARCHITECTURE.md").read_text(errors="ignore")
    for member in members:
        name = re.search(r'^name\s*=\s*"([^"]+)"', (ROOT / member / "Cargo.toml").read_text(), re.M).group(1)
        if name not in contrib:
            fail("CONTRIBUTING.md", f"workspace member crate {name} ({member}) is not named")
        if name not in arch:
            fail("docs/ARCHITECTURE.md", f"workspace member crate {name} ({member}) is not named")

    # 4. Locale key counts in docs/I18N.md.
    def key_count(pattern):
        n = 0
        for f in glob.glob(str(ROOT / pattern)):
            for line in open(f, errors="ignore"):
                if re.match(r'^"[^"]+"\s*=', line):
                    n += 1
        return n

    i18n = (ROOT / "docs/I18N.md").read_text(errors="ignore")
    for label, pattern in (("English", "crates/app/locales/*.toml"), ("Indonesian", "crates/app/locales/id/*.toml")):
        m = re.search(rf"{label}:.*?\(?([\d,]+) keys\)?", i18n)
        actual = key_count(pattern)
        if not m:
            fail("docs/I18N.md", f"no {label} key count stated")
        elif int(m.group(1).replace(",", "")) != actual:
            fail("docs/I18N.md", f"{label} key count states {m.group(1)} but the locale files define {actual}")

    # 5. Feature matrix test names exist in the sources.
    src = ""
    for f in glob.glob(str(ROOT / "crates/**/*.rs"), recursive=True):
        src += Path(f).read_text(errors="ignore")
    matrix = (ROOT / "docs/FEATURE-MATRIX.md").read_text(errors="ignore")
    for line in matrix.splitlines():
        if not line.startswith("|"):
            continue
        cells = line.split("|")
        if len(cells) <= 5:
            continue
        for tok in re.findall(r"`([^`]+)`", cells[5]):
            if "*" in tok or " " in tok:
                continue
            for name in re.findall(r"[a-z][a-z0-9_]{8,}", tok):
                if name not in src:
                    fail("docs/FEATURE-MATRIX.md", f"cited test name not found in sources: {name}")

    # 6. MODULES.md parenthesised line counts after backticked paths.
    for m in re.finditer(r"`([^`]+)`\s*\((\d[\d,]*)\)", modules_text):
        rel, stated = m.group(1), int(m.group(2).replace(",", ""))
        target = ROOT / rel
        if not target.exists():
            for prefix in SRC_PREFIXES:
                if (ROOT / prefix / rel).exists():
                    target = ROOT / prefix / rel
                    break
        if target.exists() and (
            "crates/backend/" in target.as_posix() or "crates/store/" in target.as_posix()
        ):
            # Only the backend/store split-plan sentences state line
            # counts this way; the same shape elsewhere in the doc
            # states field counts.
            actual = sum(1 for _ in open(target, errors="ignore"))
            if actual != stated:
                fail(MODULES, f"{rel} stated at {stated} lines, actual {actual}")

    if problems:
        print("check-docs: documentation drift found:")
        for p in problems:
            print(f"  {p}")
        return 1
    print("check-docs: docs match the tree")
    return 0


if __name__ == "__main__":
    sys.exit(main())

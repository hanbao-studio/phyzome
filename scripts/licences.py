#!/usr/bin/env python3
"""Check that every dependency's licence allows PHYZOME's (MIT OR Apache-2.0, at your option),
and write THIRD-PARTY-LICENSES, the notices that go with the binaries.

Usage
  python3 scripts/licences.py check   check every package in Cargo.lock and
                                      that THIRD-PARTY-LICENSES is current
  python3 scripts/licences.py write   check, then (re)write THIRD-PARTY-LICENSES
  python3 scripts/licences.py rule    show the rule deciding sample expressions
                                      (a self-test: exit 1 if one is decided wrongly)

Both print a JSON report and exit 1 on any failure. Standard library only. It
reads `cargo metadata --locked --offline` (every package in Cargo.lock, for
every target, with build and dev dependencies) and the package sources cargo
has already downloaded; `cargo fetch --locked` downloads them. It makes no
network call of its own (cargo runs offline).

The rule
  PHYZOME is distributed under MIT OR Apache-2.0, at your option. A
  dependency is acceptable when its licence lets its code be combined into
  a program distributed under either of those, in source and binary form,
  with no condition beyond keeping notices. The licences that do, by SPDX
  identifier: MIT, MIT-0, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib,
  0BSD, BSL-1.0, Unlicense, CC0-1.0, Unicode-3.0 and Unicode-DFS-2016; and
  `Apache-2.0 WITH LLVM-exception` (the exception only removes conditions).
  - `A OR B`: acceptable when at least one side is. The side elected for the
    notices is the first acceptable one in the order of the list above, so
    MIT is preferred.
  - `A AND B`: acceptable only when both sides are.
  - `A WITH E`: acceptable only for the exceptions listed (LLVM-exception).
  - Parentheses group as SPDX says; `/` (an old Cargo spelling) means OR.
  - Anything else fails: a copyleft licence offered with no acceptable
    alternative, an identifier not in the list (including a misspelt or
    non-SPDX one, or a `LicenseRef-`), a missing `license` field (even with a
    `license-file`: such a licence needs a person's review, then an entry in
    REVIEWED below with the reason), or an expression that does not parse.

THIRD-PARTY-LICENSES lists each package, its version, its licence expression,
the licence elected, whether its code is in the Linux and Mac binaries (normal
dependencies, proc macros excluded, from `cargo tree`), and then every licence
or notice file in its source (LICENSE*, LICENCE*, COPYING*, COPYRIGHT*,
NOTICE*, UNLICENSE*), each distinct text once, with the packages it belongs to.
A package whose source has no such file is said so, with its licence
expression and repository; for a licence whose standard text needs no
copyright line (the Unlicense, Apache-2.0), the same text from another package
is pointed to. The file holds no date or path, so the same Cargo.lock writes
the same bytes.
"""

import hashlib
import json
import os
import re
import subprocess
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(REPO, "THIRD-PARTY-LICENSES")
TARGETS = {"linux": "x86_64-unknown-linux-gnu", "mac": "aarch64-apple-darwin"}
# In order of preference when an OR offers several.
ACCEPTED = [
    "MIT", "Apache-2.0", "MIT-0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib",
    "0BSD", "BSL-1.0", "Unlicense", "CC0-1.0", "Unicode-3.0", "Unicode-DFS-2016",
]
EXCEPTIONS = {"Apache-2.0": {"LLVM-exception"}}
# Packages whose licence a person reviewed outside the rule above, with why.
# Empty: every package today passes the rule as written.
REVIEWED = {}
# Standard texts that carry no copyright line, so another package's copy can
# stand for a package that ships none.
STANDARD = {"Unlicense", "Apache-2.0"}
NOTICE_FILE = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice|unlicense)")


class Bad(Exception):
    pass


def cargo(*args):
    p = subprocess.run([os.environ.get("CARGO") or "cargo", *args], cwd=REPO, capture_output=True, text=True)
    if p.returncode:
        raise Bad(f"cargo {' '.join(args)}: {p.stderr.strip()[-800:]}")
    return p.stdout


def tokens(expr):
    out = []
    for t in re.findall(r"\(|\)|[^\s()]+", expr.replace("/", " OR ")):
        out.append(t)
    return out


def parse(expr):
    """An SPDX expression as a tree: ("id", name, exception), ("or", a, b),
    ("and", a, b). OR binds looser than AND, AND looser than WITH."""
    toks = tokens(expr)
    pos = [0]

    def peek():
        return toks[pos[0]] if pos[0] < len(toks) else None

    def take():
        t = peek()
        pos[0] += 1
        return t

    def atom():
        t = take()
        if t == "(":
            node = disjunction()
            if take() != ")":
                raise Bad(f"unbalanced parentheses in {expr!r}")
            return node
        if t is None or t in (")", "OR", "AND", "WITH"):
            raise Bad(f"cannot parse {expr!r}")
        exception = None
        if peek() == "WITH":
            take()
            exception = take()
            if exception is None or exception in ("(", ")", "OR", "AND"):
                raise Bad(f"WITH without an exception in {expr!r}")
        return ("id", t, exception)

    def conjunction():
        node = atom()
        while peek() == "AND":
            take()
            node = ("and", node, atom())
        return node

    def disjunction():
        node = conjunction()
        while peek() == "OR":
            take()
            node = ("or", node, conjunction())
        return node

    tree = disjunction()
    if peek() is not None:
        raise Bad(f"unexpected {peek()!r} in {expr!r}")
    return tree


def show(node):
    if node[0] == "id":
        return node[1] + (f" WITH {node[2]}" if node[2] else "")
    return f"({show(node[1])} {node[0].upper()} {show(node[2])})"


def elect(node):
    """The acceptable choice as a list of licences that all apply (several
    for AND), or None; the reason when None."""
    kind = node[0]
    if kind == "id":
        name, exception = node[1], node[2]
        if name not in ACCEPTED:
            return None, f"{name} is not an accepted licence"
        if exception and exception not in EXCEPTIONS.get(name, set()):
            return None, f"{name} WITH {exception} is not an accepted exception"
        return [show(node)], None
    if kind == "and":
        a, why_a = elect(node[1])
        b, why_b = elect(node[2])
        if a is None or b is None:
            return None, why_a or why_b
        return a + b, None
    a, why_a = elect(node[1])
    b, why_b = elect(node[2])
    options = [x for x in (a, b) if x is not None]
    if not options:
        return None, f"no side of an OR is accepted ({why_a}; {why_b})"

    def rank(choice):
        return max(ACCEPTED.index(c.split(" WITH ")[0]) for c in choice)

    return min(options, key=rank), None


def in_binaries():
    """Package (name, version) -> the shipped targets whose binary links it."""
    found = {}
    for label, target in TARGETS.items():
        text = cargo("tree", "--locked", "--offline", "--target", target, "-e", "normal,no-proc-macro",
                     "--prefix", "none", "--format", "{p}")
        for line in text.splitlines():
            m = re.match(r"^(\S+) v(\S+)", line)
            if m:
                found.setdefault((m.group(1), m.group(2)), set()).add(label)
    return found


def notice_files(directory):
    return sorted(f for f in os.listdir(directory)
                  if NOTICE_FILE.match(f) and os.path.isfile(os.path.join(directory, f)))


def study():
    meta = json.loads(cargo("metadata", "--locked", "--offline", "--format-version", "1"))
    members = set(meta["workspace_members"])
    linked = in_binaries()
    packages, problems = [], []
    for p in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        if p["id"] in members:
            continue
        name, version, expr = p["name"], p["version"], p.get("license")
        entry = {"name": name, "version": version, "license": expr,
                 "repository": p.get("repository"), "in": sorted(linked.get((name, version), []))}
        if (name, version) in REVIEWED:
            entry["elected"], entry["reviewed"] = REVIEWED[(name, version)]
        elif not expr:
            problems.append(f"{name} {version}: no SPDX license field"
                            + (f" (license-file {p['license_file']})" if p.get("license_file") else ""))
            continue
        else:
            try:
                choice, why = elect(parse(expr))
            except Bad as e:
                choice, why = None, str(e)
            if choice is None:
                problems.append(f"{name} {version}: {expr!r}: {why}")
                continue
            entry["elected"] = " AND ".join(choice)
        directory = os.path.dirname(p["manifest_path"])
        if not os.path.isdir(directory):
            problems.append(f"{name} {version}: source not downloaded (run cargo fetch --locked)")
            continue
        entry["files"] = []
        for f in notice_files(directory):
            with open(os.path.join(directory, f), "rb") as fh:
                data = fh.read()
            text = data.decode("utf-8", errors="replace").replace("\r\n", "\n").strip("\n") + "\n"
            entry["files"].append((f, text))
        packages.append(entry)
    return packages, problems


def render(packages):
    texts = {}  # digest -> [text, [(package, file)]]
    for p in packages:
        for f, text in p["files"]:
            d = hashlib.sha256(text.encode()).hexdigest()
            texts.setdefault(d, [text, []])[1].append(f"{p['name']} {p['version']} {f}")
    order = list(texts)
    number = {d: i + 1 for i, d in enumerate(order)}
    standard = {}
    for p in packages:
        for f, text in p["files"]:
            up = f.upper()
            kind = ("Unlicense" if "UNLICENSE" in up else
                    "Apache-2.0" if ("APACHE" in up or up.endswith("_A2")) and "LLVM" not in up else None)
            if kind in STANDARD:
                standard.setdefault(kind, number[hashlib.sha256(text.encode()).hexdigest()])
    out = [
        "PHYZOME third-party licences",
        "============================",
        "",
        "PHYZOME itself is licensed under MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE).",
        "Its binaries contain code from the Rust packages below, each under its own",
        "licence. This file lists every package in Cargo.lock, the licence elected for",
        "it, whether its code is in the Linux and Mac binaries, and the licence and",
        "notice files found in its source. Written by scripts/licences.py; do not edit.",
        "It does not cover the Rust standard library and the packages it is built from,",
        "which the Rust toolchain links into every Rust program under their own licences.",
        "",
        "Packages",
        "--------",
        "",
    ]
    for p in packages:
        where = ", ".join(p["in"]) if p["in"] else "not in the released binaries (build tool, or other targets)"
        out.append(f"{p['name']} {p['version']}")
        out.append(f"  licence:  {p['license'] or '-'}")
        out.append(f"  elected:  {p['elected']}" + (f" (reviewed: {p['reviewed']})" if p.get("reviewed") else ""))
        out.append(f"  in:       {where}")
        if p["files"]:
            refs = [f"{f} (text {number[hashlib.sha256(t.encode()).hexdigest()]})" for f, t in p["files"]]
            out.append(f"  files:    {', '.join(refs)}")
        else:
            note = "no licence or notice file in its source"
            if p["elected"] in standard:
                note += f"; the standard {p['elected']} text is text {standard[p['elected']]}"
            if p.get("repository"):
                note += f"; source: {p['repository']}"
            out.append(f"  files:    {note}")
        out.append("")
    out += ["Licence and notice texts", "------------------------", ""]
    for d in order:
        text, owners = texts[d]
        out.append(f"=== text {number[d]}: {'; '.join(owners)}")
        out.append("")
        out.append(text.rstrip("\n"))
        out.append("")
    return "\n".join(out).rstrip("\n") + "\n"


# Sample expressions and whether the rule must accept them (and elect what).
SAMPLES = [
    ("MIT", "MIT"), ("Apache-2.0 OR MIT", "MIT"), ("MIT/Apache-2.0", "MIT"),
    ("Unlicense OR MIT", "MIT"), ("CC0-1.0 OR MIT-0 OR Apache-2.0", "Apache-2.0"),
    ("(MIT OR Apache-2.0) AND Unicode-3.0", "MIT AND Unicode-3.0"),
    ("Apache-2.0 WITH LLVM-exception", "Apache-2.0 WITH LLVM-exception"),
    ("MIT OR GPL-3.0-only", "MIT"), ("MIT OR Apache-2.0 OR LGPL-2.1-or-later", "MIT"),
    ("GPL-3.0-only", None), ("MIT AND GPL-2.0-or-later", None), ("LGPL-2.1-or-later", None),
    ("MPL-2.0", None), ("Apache-2.0 WITH Classpath-exception-2.0", None),
    ("LicenseRef-Proprietary", None), ("mit", None), ("(MIT", None), ("MIT OR", None), ("", None),
]


def rule():
    wrong, rows = [], []
    for expr, want in SAMPLES:
        try:
            choice, why = elect(parse(expr)) if expr else (None, "no license field")
        except Bad as e:
            choice, why = None, str(e)
        got = " AND ".join(choice) if choice else None
        rows.append({"expression": expr, "accepted": got is not None, "elected": got, "why": why})
        if got != want:
            wrong.append(expr)
    print(json.dumps({"ok": not wrong, "accepted_ids": ACCEPTED, "exceptions": {k: sorted(v) for k, v in EXCEPTIONS.items()},
                      "samples": rows, "decided_wrongly": wrong}, indent=2))
    sys.exit(1 if wrong else 0)


def main():
    if len(sys.argv) == 2 and sys.argv[1] == "rule":
        rule()
    if len(sys.argv) != 2 or sys.argv[1] not in ("check", "write"):
        print(__doc__, file=sys.stderr)
        sys.exit(2)
    report = {"ok": False, "file": "THIRD-PARTY-LICENSES"}
    try:
        packages, problems = study()
    except Bad as e:
        report["error"] = str(e)
        print(json.dumps(report, indent=2))
        sys.exit(1)
    report["packages"] = len(packages)
    report["in_linux_binary"] = sum("linux" in p["in"] for p in packages)
    report["in_mac_binary"] = sum("mac" in p["in"] for p in packages)
    report["licences"] = sorted({p["license"] for p in packages if p["license"]})
    report["elected"] = {e: sorted(p["name"] for p in packages if p["elected"] == e)
                         for e in sorted({p["elected"] for p in packages})}
    report["without_licence_file"] = [f"{p['name']} {p['version']}" for p in packages if not p["files"]]
    report["problems"] = problems
    text = render(packages) if not problems else None
    if sys.argv[1] == "write" and text is not None:
        with open(OUT, "w") as f:
            f.write(text)
    current = os.path.exists(OUT) and text is not None and open(OUT).read() == text
    report["file_current"] = current
    report["ok"] = not problems and current
    print(json.dumps(report, indent=2))
    sys.exit(0 if report["ok"] else 1)


if __name__ == "__main__":
    main()

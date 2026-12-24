#!/usr/bin/env python3
"""
CI Static Guardrails for Rattle-HW & AnTT (Steps 003, 018, 038):
- Enforces zero `extern` blocks in core legal verdict crates
- Detects Rattle parser pitfalls P-01, P-02, P-03
- Rejects unproven escape hatches (`admit`, `sorry`, `axiom`, `proved = False`, `?hole`)
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parent.parent

ERRORS: list[str] = []


def check_rt_file(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.split("//", 1)[0]
        # Zero-extern iron rule
        if re.search(r"\bextern\b", stripped):
            ERRORS.append(f"[ZERO-EXTERN] {path}:{lineno}: forbidden `extern` in core contract crate")
        # P-01: attribute before char literal in match arm
        if re.search(r"#\[[^\]]+\]\s*'[^']+'", stripped):
            ERRORS.append(f"[PARSER-P01] {path}:{lineno}: attribute before char literal in match arm")
        # P-02: trailing `spec` trait bound
        if re.search(r"[:+]\s*spec\s*[,>{]", stripped):
            ERRORS.append(f"[PARSER-P02] {path}:{lineno}: trailing `spec` trait bound triggers parser ambiguity")
        # P-03: `impl Copy` return type
        if re.search(r"->\s*impl\s+Copy\b", stripped):
            ERRORS.append(f"[PARSER-P03] {path}:{lineno}: `impl Copy` return type forbidden in Rattle-HW")
        # No heap allocators in synthesizable core
        if re.search(r"\b(Vec|Box|String|HashMap)\b", stripped):
            ERRORS.append(f"[RATTLE-HW] {path}:{lineno}: dynamic heap type forbidden in synthesizable subset")


def check_antt_file(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.split("--", 1)[0]
        if re.search(r"\b(admit|sorry|axiom)\b", stripped):
            ERRORS.append(f"[NO-ESCAPE] {path}:{lineno}: forbidden escape hatch (`admit`/`sorry`/`axiom`)")
        # Named holes `?foo` (excluding `get_elem?` which ends with `?`)
        if re.search(r"(?<![A-Za-z0-9_])\?[A-Za-z0-9_]*", stripped):
            ERRORS.append(f"[OPEN-HOLE] {path}:{lineno}: unresolved AnTT hole `?` found")


def check_bazel_file(path: Path) -> None:
    text = path.read_text(encoding="utf-8")
    for lineno, line in enumerate(text.splitlines(), start=1):
        stripped = line.split("#", 1)[0]
        if re.search(r"proved\s*=\s*False", stripped):
            ERRORS.append(f"[NO-UNPROVED] {path}:{lineno}: `proved = False` forbidden in verified crates")


def main() -> int:
    rt_dirs = [ROOT / "crates" / "legal_engine" / "src"]
    antt_dirs = [ROOT / "specs_antt" / "src", ROOT / "crates" / "legal_engine" / "specs", ROOT / "crates" / "legal_engine" / "proofs"]

    checked = 0
    for d in rt_dirs:
        if d.exists():
            for f in sorted(d.rglob("*.rt")):
                check_rt_file(f)
                checked += 1
    for d in antt_dirs:
        if d.exists():
            for f in sorted(d.rglob("*.antt")):
                check_antt_file(f)
                checked += 1
    for b in sorted((ROOT / "crates").rglob("BUILD.bazel")) if (ROOT / "crates").exists() else []:
        check_bazel_file(b)
        checked += 1

    if ERRORS:
        print(f"CI STATIC GATES FAILED ({len(ERRORS)} violations across {checked} files):")
        for e in ERRORS:
            print("  -", e)
        return 1
    print(f"CI STATIC GATES PASSED ({checked} files audited, 0 violations).")
    return 0


if __name__ == "__main__":
    sys.exit(main())

#!/usr/bin/env python3
"""Semantic Versioning bumper for PH (Rust).

Usage:
  python3 scripts/bump-version.py <patch|minor|major|auto> [--dry-run]
"""

from __future__ import annotations

import datetime as dt
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO_TOML = ROOT / "Cargo.toml"
CHANGELOG = ROOT / "CHANGELOG.md"


def git_output(args: list[str]) -> str:
    res = subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)
    return res.stdout.strip() if res.returncode == 0 else ""


def read_cargo_version() -> tuple[int, int, int]:
    text = CARGO_TOML.read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"(\d+)\.(\d+)\.(\d+)"', text, re.MULTILINE)
    if not m:
        raise RuntimeError("Could not find SemVer version in Cargo.toml")
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def detect_bump_from_commits() -> str:
    last_tag = git_output(["describe", "--tags", "--abbrev=0"])
    rev_range = f"{last_tag}..HEAD" if last_tag else "HEAD"
    log = git_output(["log", rev_range, "--format=%s%n%b"])
    if re.search(r"BREAKING CHANGE|^[a-z]+(\([^)]+\))?!:", log, re.MULTILINE):
        return "major"
    if re.search(r"^feat(\([^)]+\))?:", log, re.MULTILINE):
        return "minor"
    return "patch"


def collect_commit_bullets() -> list[str]:
    last_tag = git_output(["describe", "--tags", "--abbrev=0"])
    rev_range = f"{last_tag}..HEAD" if last_tag else "HEAD~20..HEAD"
    log = git_output(["log", rev_range, "--oneline", "--no-merges"])
    return [f"* {line}" for line in log.splitlines() if line.strip()]


def bump_tuple(ver: tuple[int, int, int], part: str) -> tuple[int, int, int]:
    major, minor, patch = ver
    if part == "major":
        return major + 1, 0, 0
    if part == "minor":
        return major, minor + 1, 0
    if part == "patch":
        return major, minor, patch + 1
    raise ValueError(f"Unknown bump kind: {part}")


def main() -> int:
    args = sys.argv[1:]
    if not args or args[0] not in {"patch", "minor", "major", "auto"}:
        print(
            "Usage: python3 scripts/bump-version.py <patch|minor|major|auto> [--dry-run]",
            file=sys.stderr,
        )
        return 1

    dry_run = "--dry-run" in args
    part = detect_bump_from_commits() if args[0] == "auto" else args[0]
    current = read_cargo_version()
    nxt = bump_tuple(current, part)
    old_str = f"{current[0]}.{current[1]}.{current[2]}"
    new_str = f"{nxt[0]}.{nxt[1]}.{nxt[2]}"
    today = dt.date.today().isoformat()

    print(f"SemVer bump ({part}): {old_str} -> {new_str}")
    if dry_run:
        print("[dry-run] No files modified.")
        return 0

    cargo_text = CARGO_TOML.read_text(encoding="utf-8")
    updated_cargo = re.sub(
        r'^(version\s*=\s*")\d+\.\d+\.\d+(")',
        rf"\g<1>{new_str}\g<2>",
        cargo_text,
        count=1,
        flags=re.MULTILINE,
    )
    CARGO_TOML.write_text(updated_cargo, encoding="utf-8")

    bullets = collect_commit_bullets() or [f"* release v{new_str}"]
    entry = f"## [{new_str}] ({today})\n\n" + "\n".join(bullets) + "\n\n"
    existing_cl = CHANGELOG.read_text(encoding="utf-8") if CHANGELOG.exists() else ""
    CHANGELOG.write_text(entry + existing_cl, encoding="utf-8")

    subprocess.run(["cargo", "check", "--quiet"], cwd=str(ROOT), check=False)
    print(f"Updated Cargo.toml, Cargo.lock, and CHANGELOG.md to {new_str}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

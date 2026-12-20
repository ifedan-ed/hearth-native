"""Check all native build-copy revisions against the private word list.

Gitleaks independently scans the full history. Check every commit, path
and distinct file here. Repeated trees and repeated files have identical
bytes, but every pathname for the same file still matters.
"""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile


PREVIEW = b"core/crates/talk/src/preview.rs"
# Exactly one line of the public-address test, with its quotes, indentation
# and line ending. This is the approved shared-address test case. Pin the
# line, not a whole file, a pattern, an address range or a revision.
SAMPLE = "2d5cf8b25b6e0b28487a5f7ce1b85596ee134eb9ddd4fcc9861cb5bdc0232adf"


def git(*args):
    return subprocess.check_output(["git", *args], stderr=subprocess.DEVNULL)


def matches(rules, text):
    # No pipeline, no early exit. A grep error is a failed check.
    p = subprocess.run(["grep", "-aiE", "-f", rules], input=text,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if p.returncode > 1 or p.returncode < 0:
        raise RuntimeError("word-list check failed")
    return p.returncode == 0


def approved_sample_only(rules, oid):
    lines = git("cat-file", "blob", oid).splitlines(keepends=True)
    retained = [line for line in lines if hashlib.sha256(line).hexdigest() != SAMPLE]
    return len(retained) + 1 == len(lines) and not matches(rules, b"".join(retained))


def inventory():
    revisions = git("log", "--all", "--no-show-signature", "--format=%H %T").splitlines()
    if not revisions:
        raise RuntimeError("empty history")
    paths = set()
    files = {}
    seen = set()
    for row in revisions:
        commit, tree = row.decode("ascii").split()
        if tree in seen:
            continue
        seen.add(tree)
        for record in git("ls-tree", "-rzt", tree).split(b"\0"):
            if not record:
                continue
            info, path = record.split(b"\t", 1)
            _, kind, oid = info.split()
            paths.add(path)
            if kind == b"blob":
                # If a file also occurred at any other path, it does not
                # qualify for a path-specific fixture allowance.
                if oid not in files or files[oid][1] == PREVIEW:
                    files[oid] = commit, path
            elif kind not in (b"tree", b"commit"):
                raise RuntimeError("unknown tree entry")
    print(f"Checked inventory of {len(revisions)} commits, {len(paths)} paths and {len(files)} distinct files")
    return paths, files


def check(rules):
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise RuntimeError("full history required")
    failed = False
    messages = git("log", "--all", "--no-show-signature", "--format=%an %ae %cn %ce%n%B")
    if matches(rules, messages):
        print("::error::A commit message or identity matches the word list")
        failed = True
    paths, files = inventory()
    if matches(rules, b"\n".join(sorted(paths))):
        print("::error::A file or folder path matches the word list")
        failed = True
    ids = list(files)
    for start in range(0, len(ids), 256):
        group = ids[start:start + 256]
        out = subprocess.run(["git", "grep", "--no-color", "-z", "-l", "-I", "-i", "-E",
                              "-f", rules, *group, "--"], capture_output=True)
        if out.returncode == 1 and not out.stderr and not out.stdout:
            continue
        if out.returncode or out.stderr or not out.stdout:
            raise RuntimeError("history search failed")
        for oid in out.stdout.rstrip(b"\0").split(b"\0"):
            if oid not in group:
                raise RuntimeError("unknown object in search output")
            commit, path = files[oid]
            if path == PREVIEW and approved_sample_only(rules, oid):
                continue
            print(f"::error::File matches the word list at {commit}, object {oid.decode('ascii')}")
            failed = True
    return int(failed)


def main():
    pattern = os.environ.pop("DENYLIST", "")
    if not pattern.strip():
        print("::error::Missing private word list")
        return 2
    try:
        # Keep the expression out of both command arguments and diagnostics.
        with tempfile.TemporaryDirectory() as work:
            rules = Path(work) / "rules"
            rules.write_text(pattern, encoding="utf-8")
            return check(rules)
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
        print("::error::History check did not complete")
        return 2


if __name__ == "__main__":
    sys.exit(main())

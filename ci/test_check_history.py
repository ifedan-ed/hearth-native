"""Exercise the native history check without any private configuration."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CHECK = Path(__file__).with_name("check_history.py").resolve()
PREVIEW = Path("core/crates/talk/src/preview.rs")
# Use the exact line the existing network-policy test uses. The history
# check knows its fingerprint independently, not this test's input.
SAMPLE = (CHECK.parent.parent / PREVIEW).read_bytes()
ADDRESS = next(line for line in SAMPLE.splitlines(keepends=True)
               if line.strip().startswith(b'"100.'))
PATTERN = ADDRESS.strip().strip(b'",').decode().replace(".", r"\.")


class History(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.git("init", "-q", "-b", "trunk")
        self.git("config", "user.name", "Maintainer")
        self.git("config", "user.email", "maintainer@example.org")
        self.save("a", b"first\n")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.root)

    def save(self, path, body, message="test"):
        path = self.root / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(body)
        self.git("add", "--all")
        self.git("commit", "-qm", message)

    def check(self, expected, pattern="violetword", cwd=None):
        env = dict(os.environ, DENYLIST=pattern)
        p = subprocess.run([sys.executable, "-I", str(CHECK)], cwd=cwd or self.root,
                           capture_output=True, env=env, text=True)
        self.assertEqual(p.returncode, expected, (p.stdout, p.stderr))
        self.assertNotIn("violetword", (p.stdout + p.stderr).lower())

    def test_exact_approved_line_only(self):
        self.save(PREVIEW, SAMPLE)
        self.check(0, PATTERN)
        self.save(PREVIEW, SAMPLE.replace(ADDRESS, ADDRESS.rstrip() + b" // extra\n"))
        self.check(1, PATTERN)

    def test_unrelated_match_in_same_file(self):
        self.save(PREVIEW, SAMPLE + b"VioletWord\n")
        self.check(1, PATTERN + "|violetword")

    def test_identical_blob_at_another_path(self):
        self.save(PREVIEW, SAMPLE)
        self.save("example.rs", SAMPLE)
        self.check(1, PATTERN)

    def test_archived_text(self):
        self.save("a", b"ViOletWord\n")
        self.save("a", b"clean\n")
        self.check(1)

    def test_path_after_rename(self):
        self.git("mv", "a", "violetword")
        self.git("commit", "-qm", "rename")
        self.check(1)

    def test_directory_and_unusual_filename(self):
        self.save("VIOLETword/a\nb\tc", b"first\n")
        self.check(1, "^violetword$")

    def test_only_on_another_ref(self):
        self.git("switch", "-qc", "experiment")
        self.save("other", b"VIOLETword")
        self.git("switch", "-q", "trunk")
        self.check(1)

    def test_old_identity(self):
        self.git("config", "user.name", "VioletWord")
        self.save("file", b"content")
        self.check(1)

    def test_message(self):
        self.save("b", b"content", "line one\n\nVIOLETword")
        self.check(1)

    def test_bad_rule_and_missing_input(self):
        self.check(2, "[")
        self.check(2, "")

    def test_shallow_history(self):
        self.save("other", b"clean")
        self.git("clone", "--quiet", "--depth=1", self.root.as_uri(), "short")
        self.check(2, cwd=self.root / "short")

    def test_missing_object(self):
        oid = self.git("rev-parse", "HEAD:a").decode().strip()
        (self.root / ".git/objects" / oid[:2] / oid[2:]).unlink()
        self.check(2)


if __name__ == "__main__":
    unittest.main()

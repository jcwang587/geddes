import unittest
from unittest.mock import patch

import release_notes as notes

TAG = "v1.2.3"
CHANGES = "### Changes\n\n- Fixed a parsing error."


class ReleaseNotesTests(unittest.TestCase):
    @patch("release_notes.subprocess.check_output")
    def test_release_status(self, releases):
        self.assertEqual(notes.release_flag("v1.3.0-beta.1"), "--prerelease")
        releases.assert_not_called()
        releases.return_value = ""
        self.assertEqual(notes.release_flag("v1.0.0"), "--latest=true")
        releases.return_value = "v1.2.10\nv1.2.0\n"
        self.assertEqual(notes.release_flag("v1.2.9"), "--latest=false")
        self.assertEqual(notes.release_flag("v1.3.0"), "--latest=true")

    def test_summary(self):
        for text in [
            CHANGES,
            CHANGES + "\n\n### Upgrade notes\n\n- Rename the option.",
        ]:
            self.assertEqual(notes.summary(f"## {TAG}\n\n{text}\n", TAG), text)
        for bad in [
            "",
            "## v1.2.2\n" + CHANGES,
            f"## {TAG}\n### Changes\n\n- ",
            f"## {TAG}\n{CHANGES}\n\n### Install\n\n- Duplicate section",
        ]:
            with self.assertRaises(ValueError):
                notes.summary(bad, TAG)

    def test_previous_uses_versions_and_skips_unrelated_previews(self):
        tags = [
            "v1.0.10",
            "v1.0.9",
            "v1.1.0-rc.1",
            "v1.2.3-beta.2",
            "v1.2.3-beta.10",
            "v1.2.3",
            "v2.0.0",
            "other",
        ]
        self.assertIsNone(notes.previous("v1.0.0", tags))
        self.assertEqual(notes.previous(TAG, tags), "v1.0.10")
        self.assertEqual(notes.previous("v1.2.3-alpha", tags), "v1.0.10")
        self.assertEqual(notes.previous("v1.2.3-rc.1", tags), "v1.2.3-beta.10")
        with self.assertRaises(ValueError):
            notes.version("v1.2.3/invalid")

    def test_render(self):
        files = {
            ".github/release-notes.md": f"## {TAG}\n\n{CHANGES}\n",
            "README.md": "",
            "Cargo.toml": '[package]\nname="lib"\nversion="1.2.3"\nrust-version="1.88"',
            "pyproject.toml": '[project]\nname="lib"\nrequires-python=">=3.11"',
            "node/package.json": '{"name":"@org/lib","version":"1.2.3","engines":{"node":">=20"}}',
        }

        def git(cmd, *args):
            if cmd == "tag":
                return "v1.2.2"
            if cmd == "ls-tree":
                return "\n".join(files)
            return files[args[0].split(":", 1)[1]]

        with (
            patch.object(notes, "git", git),
            patch.dict(notes.os.environ, GITHUB_REPOSITORY="example/lib"),
        ):
            self.assertEqual(
                notes.render(TAG, "abc"),
                CHANGES + "\n\n### Install\n\n"
                "```sh\ncargo add lib@=1.2.3\npython -m pip install lib==1.2.3\nnpm install @org/lib@1.2.3\n```\n\n"
                "Rust 1.88+ · Python 3.11+ · Node.js 20+\n\n"
                "[README](https://github.com/example/lib/blob/v1.2.3/README.md) · "
                "[Compare `v1.2.2...v1.2.3`](https://github.com/example/lib/compare/v1.2.2...v1.2.3)",
            )
            with self.assertRaises(ValueError):
                notes.install("v2.0.0", files.__getitem__)

    def test_pypi_versions(self):
        self.assertEqual(notes.python_version("v1.2.3-alpha"), "1.2.3a0")
        self.assertEqual(notes.python_version("v1.2.3-beta.2"), "1.2.3b2")
        self.assertEqual(notes.python_version("v1.2.3-rc.1"), "1.2.3rc1")

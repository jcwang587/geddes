import json
import unittest
from unittest.mock import patch

from publish_status import main, ready

REPO = "example/package"
TAG = "v1.2.0"
SHA = "a" * 40


def publisher(name, run_id, **changes):
    return {
        "id": run_id,
        "run_attempt": 2,
        "path": f".github/workflows/publish-{name}.yml",
        "repository": {"full_name": REPO},
        "head_repository": {"full_name": REPO},
        "event": "push",
        "head_branch": TAG,
        "head_sha": SHA,
        "status": "completed",
        "conclusion": "success",
        **changes,
    }


class PublishStatusTests(unittest.TestCase):
    def check_publishers(self, *npm, conclusion="success"):
        def api(command):
            self.assertEqual(command[:-1], ["gh", "api", "--paginate", "--slurp"])
            path = command[-1]
            root = f"repos/{REPO}/actions/runs"
            if path == f"{root}?head_sha={SHA}&status=success&per_page=100":
                first = [publisher("rust", 1), publisher("pypi", 2)]
                return json.dumps([{"workflow_runs": first}, {"workflow_runs": npm}])
            self.assertRegex(path, rf"^{root}/[1-4]/attempts/2/jobs\?per_page=100$")
            result = conclusion if "/3/" in path else "success"
            check = {"name": "check", "conclusion": "success"}
            publish = {"name": "publish", "conclusion": result}
            return json.dumps([{"jobs": [check]}, {"jobs": [publish]}])

        with patch("subprocess.check_output", side_effect=api):
            return ready(REPO, TAG, SHA)

    def test_all_publishers(self):
        self.assertTrue(self.check_publishers(publisher("npm", 3)))
        self.assertFalse(self.check_publishers())
        self.assertFalse(self.check_publishers(publisher("rust", 3)))

    def test_manual_check_and_recovery(self):
        manual = publisher("npm", 3, event="workflow_dispatch")
        self.assertFalse(self.check_publishers(manual, conclusion="skipped"))
        retry = publisher("npm", 4, event="workflow_dispatch")
        self.assertTrue(self.check_publishers(manual, retry, conclusion="skipped"))

    def test_wrong_source_or_unfinished_run(self):
        for change in (
            {"head_branch": "v1.1.0"},
            {"head_sha": "b" * 40},
            {"head_repository": {"full_name": "fork/package"}},
            {"repository": {"full_name": "another/package"}},
            {"status": "in_progress"},
            {"conclusion": "failure"},
            {"event": "pull_request"},
        ):
            with self.subTest(change=change):
                self.assertFalse(self.check_publishers(publisher("npm", 3, **change)))

    def test_invalid_run_id(self):
        with self.assertRaises(ValueError):
            self.check_publishers(publisher("npm", "3/other"))


class ReleaseTests(unittest.TestCase):
    @patch.dict("os.environ", GITHUB_REPOSITORY=REPO, RELEASE_TAG=TAG, PUBLISH_SHA=SHA)
    @patch("publish_status.git", return_value=SHA)
    @patch("publish_status.ready")
    @patch("publish_status.render", return_value="notes")
    @patch("publish_status.subprocess.run")
    def test_idempotent_and_bound_to_the_published_commit(
        self, run, render, check, git
    ):
        run.return_value.returncode = 0
        main()
        check.assert_not_called()

        run.return_value.returncode = 1
        check.return_value = False
        with patch("publish_status.time.sleep") as sleep:
            main()
            sleep.assert_called_once_with(10)
        render.assert_not_called()
        check.return_value = True
        with patch("publish_status.release_flag", return_value="--latest=false"):
            main()
        render.assert_called_once_with(TAG, SHA)
        self.assertEqual(
            run.call_args.args[0],
            [
                "gh",
                "release",
                "create",
                TAG,
                "--verify-tag",
                "--title",
                TAG,
                "--notes-file",
                "-",
                "--latest=false",
            ],
        )
        self.assertEqual(run.call_args.kwargs["input"], "notes")
        git.return_value = "b" * 40
        with self.assertRaises(SystemExit):
            main()

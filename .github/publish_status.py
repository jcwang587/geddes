"""Check the three registry publishers for a release tag and commit."""

import json
import os
import subprocess
import time
from urllib.parse import urlencode

from release_notes import git, render, version


def _items(endpoint, key):
    pages = subprocess.check_output(["gh", "api", "--paginate", "--slurp", endpoint])
    return (item for page in json.loads(pages) for item in page[key])


def ready(repo: str, tag: str, sha: str) -> bool:
    pending = {
        f".github/workflows/publish-{name}.yml" for name in ("rust", "pypi", "npm")
    }
    runs = f"repos/{repo}/actions/runs"
    query = urlencode({"head_sha": sha, "status": "success", "per_page": 100})
    for run in _items(f"{runs}?{query}", "workflow_runs"):
        if (
            run["path"] not in pending
            or run["event"] not in ("push", "workflow_dispatch")
            or run["repository"]["full_name"] != repo
            or (run["head_repository"] or {}).get("full_name") != repo
            or run["head_branch"] != tag
            or run["head_sha"] != sha
            or run["status"] != "completed"
            or run["conclusion"] != "success"
        ):
            continue

        # A successful manual check can skip publication. Inspect the exact attempt.
        run_id, attempt = int(run["id"]), int(run["run_attempt"])
        jobs = f"{runs}/{run_id}/attempts/{attempt}/jobs?per_page=100"
        if any(
            job["name"] == "publish" and job["conclusion"] == "success"
            for job in _items(jobs, "jobs")
        ):
            pending.remove(run["path"])
            if not pending:
                return True
    return False


def main():
    repo = os.environ["GITHUB_REPOSITORY"]
    tag = os.environ["RELEASE_TAG"]
    version(tag)
    sha = git("rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}")
    expected = os.environ.get("PUBLISH_SHA")
    if expected and sha != expected:
        raise SystemExit("Tag moved since publication")

    if subprocess.run(["gh", "release", "view", tag, "--json", "url"]).returncode == 0:
        print(f"Keeping existing release {tag}")
        return
    # A workflow_run event can arrive before the jobs API lists its result.
    for wait in (0, 10):
        if wait:
            time.sleep(wait)
        if ready(repo, tag, sha):
            break
    else:
        message = f"Waiting for successful crates.io, PyPI and npm jobs for {tag}"
        if not expected:
            raise SystemExit(message)
        print(message)
        return

    # Use the default branch's code. Only read data from the published commit.
    body = render(tag, sha)
    args = [
        "gh",
        "release",
        "create",
        tag,
        "--verify-tag",
        "--title",
        tag,
        "--notes-file",
        "-",
    ]
    if "-" in tag:
        args.append("--prerelease")
    subprocess.run(args, input=body, encoding="utf-8", check=True)


if __name__ == "__main__":
    main()

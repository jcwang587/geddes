"""Build GitHub release notes from a short summary and the package manifests."""

import argparse
import json
import os
import re
import subprocess
import tomllib
from pathlib import Path

TAG = re.compile(r"v(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)(?:\.(\d+))?)?")
DOCS = (
    ("README", "README.md"),
    ("Changelog", "CHANGELOG.md"),
    ("Third-party notices", "THIRD_PARTY_NOTICES.md"),
)


def git(*args):
    return subprocess.check_output(["git", *args], encoding="utf-8").strip()


def version(tag):
    match = TAG.fullmatch(tag)
    if not match:
        raise ValueError(f"Expected vX.Y.Z or an alpha, beta or rc tag, got {tag!r}")
    major, minor, patch, stage, number = match.groups()
    return (int(major), int(minor), int(patch), stage or "stable", int(number or 0))


def release_flag(tag):
    """Keep a delayed stable release from displacing a newer published version."""
    current = version(tag)
    if "-" in tag:
        return "--prerelease"
    published = subprocess.check_output(
        [
            "gh",
            "api",
            "--paginate",
            "repos/{owner}/{repo}/releases?per_page=100",
            "--jq",
            ".[] | select(.draft == false and .prerelease == false) | .tag_name",
        ],
        encoding="utf-8",
    )
    for other in published.splitlines():
        if TAG.fullmatch(other) and version(other) > current:
            return "--latest=false"
    return "--latest=true"


def previous(tag, tags):
    current = version(tag)
    candidates = {}
    for other in tags:
        if TAG.fullmatch(other):
            key = version(other)
            # Finals skip previews. A preview may follow one in its own series.
            if key < current and (
                key[3] == "stable"
                or (current[3] != "stable" and key[:3] == current[:3])
            ):
                candidates[key] = other
    return candidates[max(candidates)] if candidates else None


def summary(text, tag):
    header, _, body = text.strip().partition("\n")
    if header != f"## {tag}":
        raise ValueError(f"Update .github/release-notes.md for {tag}")
    sections = body.strip().split("\n\n### Upgrade notes\n\n")
    if len(sections) > 2 or not sections[0].startswith("### Changes\n\n"):
        raise ValueError("Expected Changes and optional Upgrade notes")
    sections[0] = sections[0].removeprefix("### Changes\n\n")
    for section in sections:
        if not re.fullmatch(r"- \S[^\n]*(?:\n- \S[^\n]*)*", section):
            raise ValueError("Use one nonempty bullet per line in each section")
    return body.strip()


def minimum(spec):
    if not re.fullmatch(r">=\d+(?:\.\d+)*", spec):
        raise ValueError(f"Expected a minimum version, got {spec!r}")
    return spec[2:] + "+"


def python_version(tag):
    major, minor, patch, stage, number = version(tag)
    suffix = {"alpha": "a", "beta": "b", "rc": "rc"}
    if stage == "stable":
        return tag[1:]
    return f"{major}.{minor}.{patch}{suffix[stage]}{number}"


def install(tag, read):
    crate = tomllib.loads(read("Cargo.toml"))["package"]
    project = tomllib.loads(read("pyproject.toml"))["project"]
    node = json.loads(read("node/package.json"))
    if tag[1:] != crate["version"] or tag[1:] != node["version"]:
        raise ValueError("Tag does not match package versions")
    commands = [
        f"cargo add {crate['name']}@={tag[1:]}",
        f"python -m pip install {project['name']}=={python_version(tag)}",
        f"npm install {node['name']}@{tag[1:]}",
    ]
    requirements = []
    if "rust-version" in crate:
        requirements.append(f"Rust {crate['rust-version']}+")
    requirements.append("Python " + minimum(project["requires-python"]))
    requirements.append("Node.js " + minimum(node["engines"]["node"]))
    return commands, requirements


def render(tag, commit=None):
    version(tag)

    def read(path):
        if commit:
            return git("show", f"{commit}:{path}")
        return Path(path).read_text(encoding="utf-8")

    changes = summary(read(".github/release-notes.md"), tag)
    commands, requirements = install(tag, read)
    files = git("ls-tree", "--name-only", commit).splitlines() if commit else None
    repo = os.environ.get("GITHUB_REPOSITORY", "jcwang587/geddes")
    url = f"https://github.com/{repo}"
    links = [
        f"[{label}]({url}/blob/{tag}/{path})"
        for label, path in DOCS
        if (path in files if files is not None else Path(path).is_file())
    ]
    prior = previous(tag, git("tag", "--merged", commit or "HEAD").splitlines())
    if prior:
        span = f"{prior}...{tag}"
        links.append(f"[Compare `{span}`]({url}/compare/{span})")
    else:
        links.append(f"[Commits `{tag}`]({url}/commits/{tag})")
    block = "```sh\n" + "\n".join(commands) + "\n```"
    return "\n\n".join(
        [changes, "### Install", block, " · ".join(requirements), " · ".join(links)]
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag", help="Version tag, for example v1.2.3")
    print(render(parser.parse_args().tag))

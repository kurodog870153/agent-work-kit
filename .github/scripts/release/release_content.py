"""Resolve release prose from committed metadata and validate PR source history."""

import re
import argparse
import json
import subprocess
import sys
from pathlib import Path


VERSION = re.compile(r"v?\d+\.\d+\.\d+(?:[-+][\w.-]+)?", re.I)
HEADING = re.compile(r"^## Release (Title|Description)\s*$", re.I | re.M)


def valid_title(value, tag):
    if not isinstance(value, str) or not value.strip() or "\n" in value or "\r" in value:
        raise ValueError("Release Title must be one nonempty line")
    title = value.strip()
    prefix = f"{tag} — "
    if not title.startswith(prefix):
        raise ValueError(f"Release Title must start with {prefix}")
    summary = title[len(prefix):].strip()
    if (not summary or VERSION.search(summary)
            or not re.search(r"[A-Za-z\u4e00-\u9fff]", summary)
            or re.fullmatch(r"(?:fix|feat|feature|bugfix|improvement|maintenance|misc|miscellaneous|summary|release|changes|update|chore|version)", summary, re.I)
            or re.match(r"^merge (?:pull request|branch)\b", summary, re.I)):
        raise ValueError(f"Release Title is not a meaningful feature summary: {title}")
    return title


def valid_description(value):
    if not isinstance(value, str) or not value.strip():
        raise ValueError("Release Description is empty")
    description = value.strip()
    if not re.search(r"[A-Za-z\u4e00-\u9fff]", description) or VERSION.fullmatch(description):
        raise ValueError("Release Description has no meaningful summary")
    if re.search(r"^## (What's Changed|Commit History|Full Changelog)\b", description, re.I | re.M):
        raise ValueError("Release Description must contain summary prose, not generated notes or commit history")
    return description


def metadata(root, tag):
    path = root / ".github/release-metadata" / f"{tag}.md"
    if not path.exists():
        return {}, None
    raw = path.read_text(encoding="utf-8")
    match = re.fullmatch(r"---\n(?:title: ([^\n]*)\n)?---\n(?:\n(.*))?", raw, re.S)
    if not match:
        raise ValueError(f"invalid release metadata format: {path}")
    fields = {}
    if match.group(1) is not None:
        fields["title"] = valid_title(match.group(1), tag)
    if match.group(2) is not None:
        fields["description"] = valid_description(match.group(2))
    if set(fields) != {"title", "description"}:
        raise ValueError(f"release metadata requires both Title and Description: {path}")
    return fields, str(path.relative_to(root))


def declarations(body, tag):
    body = body or ""
    found = list(HEADING.finditer(body))
    result = {}
    for index, match in enumerate(found):
        key = match.group(1).lower()
        if key in result:
            raise ValueError(f"duplicate PR Release {key} declaration")
        value = body[match.end():found[index + 1].start() if index + 1 < len(found) else len(body)].strip()
        result[key] = valid_title(value, tag) if key == "title" else valid_description(value)
    return result


def resolve(root, tag):
    chosen, path = metadata(root, tag)
    sources = {key: path for key in chosen}
    if path:
        return chosen, sources
    raise ValueError("Release Title and Description require committed metadata; PR fallback is not allowed")


def preflight_sources(root, repository, tag, pull, base_ref):
    from release_publication_checks import api, check_metadata_alignment, checked_git, published_baseline, related_pulls

    if pull.get("base", {}).get("ref") != "main":
        raise ValueError("release content PR must target main")
    pages = api(f"repos/{repository}/releases?per_page=100", "--paginate", "--slurp")
    published = [item for page in pages for item in page if not item["draft"] and not item["prerelease"]]
    check_metadata_alignment(root, tag, published)
    base_sha = checked_git(root, "rev-parse", base_ref)
    baseline_tag, _, _ = published_baseline(root, repository, base_sha)
    pulls = related_pulls(root, repository, base_sha, baseline_tag)
    if any(item["number"] == pull["number"] for item in pulls):
        raise ValueError("current PR is already included in the published release range")
    return resolve(root, tag)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[3])
    parser.add_argument("--repository", required=True)
    parser.add_argument("--pr-number", type=int, required=True)
    parser.add_argument("--base-ref", default="refs/remotes/origin/main")
    args = parser.parse_args()
    try:
        tag = "v" + (args.root / "VERSION").read_text(encoding="utf-8").strip()
        result = subprocess.run(["gh", "api", f"repos/{args.repository}/pulls/{args.pr_number}"],
                                check=True, capture_output=True, text=True)
        pull = json.loads(result.stdout)
        declarations(pull.get("body"), tag)
        preflight_sources(args.root, args.repository, tag, pull, args.base_ref)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"PR release content check failed: {error}", file=sys.stderr)
        return 1
    print(f"PR release content format is valid for {tag}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

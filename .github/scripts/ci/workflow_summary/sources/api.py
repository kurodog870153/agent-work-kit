import subprocess

from .records import Record, decode_json


def read_api(endpoint, *options):
    for _ in range(2):
        try:
            response = subprocess.run(
                ["gh", "api", *options, endpoint], capture_output=True, check=True, timeout=45,
            )
            return decode_json(response.stdout)
        except (OSError, ValueError, subprocess.SubprocessError):
            continue
    return None


def run_attempt(context):
    record = read_api(f"repos/{context.repository}/actions/runs/{context.run_id}/attempts/{context.attempt}")
    if isinstance(record, dict) and record.get("head_sha") in {context.commit, context.pr_head_sha} - {None}:
        return record
    return {}


def release_state(context, tag):
    pages = read_api(f"repos/{context.repository}/releases?per_page=100", "--paginate", "--slurp")
    if pages is None:
        return Record(issue="Source Access Failure")
    if not isinstance(pages, list) or not pages or any(not isinstance(page, list) for page in pages):
        return Record(issue="Invalid Evidence")
    releases = [release for page in pages for release in page]
    if any(not isinstance(item, dict) or not isinstance(item.get("tag_name"), str) for item in releases):
        return Record(issue="Invalid Evidence")
    matches = [item for item in releases if item["tag_name"] == tag]
    if not matches:
        # A read-only token may not list drafts. Absence from a successful
        # listing is observable, but not proof that no draft exists.
        return Record(data={"tag_name": tag, "listed": False})
    if len(matches) != 1:
        return Record(issue="Duplicate Evidence")
    if type(matches[0].get("draft")) is not bool:
        return Record(issue="Missing Required Field")
    return Record(data=matches[0])

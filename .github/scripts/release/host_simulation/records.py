"""Formal Work record queries and input shared by Host scenarios."""

from pathlib import Path

from .cli import check


def data_root(project_root):
    return Path(project_root) / ".work"


def discussion_draft(text):
    return dict(schema="work-discussion-create-request", id="disc-1",
                requests=[{"id": "request-1", "text": text}])


def get_record(work, root, group, id, fields="all", version=None):
    args = ["--project-root", root, "--ids", id, "--fields", fields]
    if version is not None:
        args += ["--version", str(version)]
    records = work.ok(group, "get", *args)
    check(isinstance(records, list) and len(records) == 1 and records[0]["id"] == id,
          f"{group}: expected exact record {id}: {records!r}")
    return records[0]


def list_ids(work, root, group, *filters):
    data = work.ok(group, "list", "--project-root", root, *filters)
    check(data["ids"] == sorted(set(data["ids"])), f"{group}: unstable record IDs")
    check(set(data) == {"ids"}, f"{group}: list returned fields beyond IDs")
    return data["ids"]

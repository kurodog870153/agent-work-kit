"""Representative Work transport and Host-owned temporary storage on the real filesystem."""

import json
import os
import stat
import subprocess
import tempfile
from pathlib import Path

from ..cli import check, request, typed_value
from ..evidence import scenario_evidence
from ..records import data_root, discussion_draft, get_record, list_ids
from .planning import PlanningPreview


def physical_path(root, target, *, directory):
    """Check each actual entry without following links. Only the final entry may be absent."""
    parts = target.relative_to(root).parts
    check(".." not in parts, f"temporary path escapes its root: {target}")
    entries = [root] + [root.joinpath(*parts[:end]) for end in range(1, len(parts) + 1)]
    for entry in entries:
        try:
            info = entry.lstat()
        except FileNotFoundError:
            if entry == target and entry != root:
                return
            raise
        reparse = getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        expected_type = stat.S_ISDIR if entry != target or directory else stat.S_ISREG
        check(not reparse and expected_type(info.st_mode), f"unsafe temporary path: {entry}")


def create_workspace(root):
    store = data_root(root)
    temporary = store / "tmp"
    for path in (store, temporary):
        physical_path(root, path, directory=True)
        path.mkdir(exist_ok=True)
    physical_path(root, temporary, directory=True)
    return Path(tempfile.mkdtemp(dir=temporary))


def owned_file(root, owned, workspace, path):
    temporary = data_root(root) / "tmp"
    check(workspace in owned and workspace.parent == temporary and path.parent == workspace,
          f"temporary path has unknown ownership: {path}")
    physical_path(root, path, directory=False)
    return path


def snapshot(directory):
    return {path.relative_to(directory): path.read_bytes() if path.is_file() else None
            for path in directory.rglob("*")}


def exercise_transport(work, scratch, evidence):
    start = len(work.calls)
    stdin_root = scratch / "stdin 專案"
    file_root = scratch / "file 專案"
    for root in (stdin_root, file_root):
        root.mkdir()
        check(not list_ids(work, root, "discussion") and not data_root(root).exists(),
              "read-only query initialized Work storage")

    draft = discussion_draft('  專案 café\r\n "quoted" \\ text  ')
    encoded = json.dumps(draft, ensure_ascii=False)
    scratch_entries = set(scratch.iterdir())
    work.ok("discussion", "create", "--project-root", stdin_root, "--request", "-", stdin=encoded)
    stdin_store = data_root(stdin_root)
    check(set(stdin_root.iterdir()) == {stdin_store}
          and {path.name for path in stdin_store.iterdir()} == {"records", "lock"}
          and set(scratch.iterdir()) == scratch_entries,
          "stdin created a Request file or temporary directory")

    workspace = create_workspace(file_root)
    other = create_workspace(file_root)
    owned = {workspace}
    check(workspace != other, "independent temporary directories collided")
    (other / "other.json").write_bytes(b"other Host")
    outside = file_root / "ordinary.txt"
    outside.write_bytes(b"ordinary project data")
    scattered = file_root / "round-old.json"
    scattered.write_bytes(b"legacy data")
    request_path = owned_file(file_root, owned, workspace, workspace / "請求 file.json")
    request_path.write_bytes(encoded.encode("utf-8"))
    conversion = owned_file(file_root, owned, workspace, workspace / "conversion.json")
    conversion.write_bytes(request_path.read_bytes())
    check(conversion.read_bytes().decode("utf-8") == encoded, "fallback changed request bytes")
    # The test observer captures the result, while the simulated Host must recover
    # through formal readback before it can use the captured response.
    result = work.raw("discussion", "create", "--project-root", file_root, "--request", request_path)
    response = owned_file(file_root, owned, workspace, workspace / "response.json")
    response.write_bytes(result.stdout)
    check(request_path.is_file(), "recovery request was lost before readback")
    file_record = get_record(work, file_root, "discussion", draft["id"], "requests")
    check(result.returncode == 0, "file fallback failed")
    typed_value(json.loads(response.read_bytes()), "data", "work-write-response")
    stdin_record = get_record(work, stdin_root, "discussion", draft["id"], "requests")
    check(file_record == stdin_record and file_record["version"] == 1
          and file_record["requests"] == draft["requests"], "transport changed record content or version")

    round_request = dict(schema="work-discussion-round-request", id=draft["id"],
                         expected_version=1, add_requests=[{"id": "request-2", "text": "Follow up"}])
    round_body = request(**round_request)
    retry_path = owned_file(file_root, owned, workspace, workspace / "round.json")
    retry_path.write_bytes(round_body.encode("utf-8"))
    for root, transport, body in ((stdin_root, "-", round_body), (file_root, retry_path, None)):
        args = ("discussion", "round", "--project-root", root, "--request", transport)
        work.ok(*args, stdin=body)
        before = snapshot(data_root(root) / "records")
        work.reject("version_conflict", *args, stdin=body)
        check(snapshot(data_root(root) / "records") == before, "stale request modified formal history")
        history = work.ok("discussion", "get", "--project-root", root, "--ids", draft["id"],
                          "--version", "all", "--fields", "requests")
        check([record["version"] for record in history] == [1, 2]
              and history[0]["requests"] == draft["requests"]
              and history[1]["requests"] == draft["requests"] + round_request["add_requests"],
              "unexpected history after stale request")
    check(retry_path.read_bytes() == round_body.encode("utf-8"), "failed request was lost")

    store = data_root(file_root)
    planner = PlanningPreview(work, file_root)
    draft_task = planner.make_task("temp-test-task", "Keep the saved plan", [
        dict(id=draft["id"], version=2, requirements=[], constraints=[], decisions=[]),
    ])
    preview = planner.save(dict(schema="work-task-preview-save-request", id="retained-plan",
                                drafts=[draft_task]))
    planner.review(preview)
    check((store / "preview-generation").is_file() and (store / "lock").is_file(),
          "CLI did not create its Preview generation and lock")
    # Model a leftover internal write file without changing an actual live write.
    with (store / "write.tmp").open("xb") as pending_write:
        pending_write.write(b"interrupted Work CLI write")
    for relative in ("preview/correction/sentinel.json", "log/task-1/sentinel.log"):
        sentinel = store / relative
        sentinel.parent.mkdir(parents=True)
        sentinel.write_bytes(b"retain")
    before = snapshot(file_root)
    expected = {path: value for path, value in before.items()
                if not path.is_relative_to(workspace.relative_to(file_root))}
    for path in (request_path, conversion, response, retry_path):
        owned_file(file_root, owned, workspace, path).unlink()
    physical_path(file_root, workspace, directory=True)
    workspace.rmdir()
    check(snapshot(file_root) == expected, "cleanup changed data outside its owned workspace")
    check(get_record(work, file_root, "discussion", draft["id"], "requests", 1) == file_record,
          "cleanup changed the pinned record")
    planner.review(preview)

    scenario_evidence(evidence, "work_temporary_storage", [
        "Use UTF-8 stdin by default, and exercise a file-only Host handoff inside a dedicated workspace.",
        "Model an unavailable write result, recover through formal readback, and retain a rejected request through inspection.",
        "Clean up the known workspace after confirmation.",
    ], work.calls[start:], [
        "Absent store remains absent on read and stdin creates only normal Store entries",
        "Unicode, escaped quotes, backslashes and CRLF survive stdin EOF and file input",
        "Both transports reject stale versions and preserve exact previously published history",
        "Cleanup preserves the shared root, other Host files, formal state, Previews, logs and CLI internals",
    ])


def rejects(operation, expected):
    try:
        operation()
    except AssertionError as error:
        check(expected in str(error), f"unexpected rejection: {error}")
    else:
        raise AssertionError(f"expected rejection: {expected}")


def directory_link(link, target, *, junction=False):
    if junction:
        subprocess.run(["cmd.exe", "/D", "/C", "mklink", "/J", str(link), str(target)],
                       check=True, capture_output=True, timeout=30)
    else:
        link.symlink_to(target, target_is_directory=True)


def reject_unsafe_paths(work, scratch, evidence):
    start = len(work.calls)
    root = scratch / "unsafe-project"
    target = scratch / "external"
    root.mkdir()
    target.mkdir()
    (target / "sentinel").write_bytes(b"external bytes")
    before = snapshot(target)
    store = data_root(root)
    temporary = store / "tmp"
    for parent in (store, temporary):
        parent.write_bytes(b"wrong type")
        rejects(lambda: create_workspace(root), "unsafe temporary path")
        check(parent.read_bytes() == b"wrong type", "wrong-type entry was modified")
        parent.unlink()
        junction = os.name == "nt"
        directory_link(parent, target, junction=junction)
        try:
            rejects(lambda: create_workspace(root), "unsafe temporary path")
            check(snapshot(target) == before, "unsafe parent changed external data")
        finally:
            parent.rmdir() if junction else parent.unlink()
        parent.mkdir()

    workspace = create_workspace(root)
    other = create_workspace(root)
    owned = {workspace}
    other_file = other / "other.json"
    other_file.write_bytes(b"another Host")
    rejects(lambda: owned_file(root, owned, other, other_file), "unknown ownership")
    rejects(lambda: owned_file(root, owned, workspace, workspace / ".." / "escaped"),
            "unknown ownership")
    rejects(lambda: physical_path(root, workspace / ".." / "escaped", directory=False),
            "escapes its root")
    workspace.rmdir()
    directory_link(workspace, target, junction=os.name == "nt")
    try:
        rejects(lambda: owned_file(root, owned, workspace, workspace / "sentinel"),
                "unsafe temporary path")
    finally:
        workspace.rmdir() if os.name == "nt" else workspace.unlink()
    workspace.mkdir()
    link = workspace / "linked-request.json"
    link.symlink_to(target / "sentinel")
    try:
        rejects(lambda: owned_file(root, owned, workspace, link), "unsafe temporary path")
        check(link.is_symlink(), "rejection removed the file link")
    finally:
        link.unlink()
    workspace.rmdir()
    check(snapshot(target) == before and other_file.read_bytes() == b"another Host"
          and set(root.iterdir()) == {store} and set(store.iterdir()) == {temporary}
          and set(temporary.iterdir()) == {other} and len(work.calls) == start,
          "unsafe operation changed external or unowned data, used a fallback, or called the CLI")
    check(not list_ids(work, root, "discussion"), "unsafe operation published a record")
    scenario_evidence(evidence, "work_temporary_storage_rejection", [
        "Exercise real unsafe entries and reject targets before issuing a Work write.",
    ], work.calls[start:], [
        "Wrong-type parents, links, Windows junctions, traversal and unknown ownership are rejected",
        "External bytes and other Host files are preserved, with no fallback or write invocation",
    ])

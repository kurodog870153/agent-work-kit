import json
import math
import re
from pathlib import Path
from platform import python_version

from .models.context import Context, WorkflowKind


def _sha(value):
    return value if isinstance(value, str) and re.fullmatch(r"[a-f0-9]{40}", value) else None


def read_terminal_needs(context, environ):
    if context.kind is WorkflowKind.CREDENTIALS:
        return {}
    try:
        needs = json.loads(environ.get("NEEDS_JSON", "{}"))
    except ValueError:
        return {}
    return needs if isinstance(needs, dict) else {}


def read_context(kind, environ):
    repository = environ["GITHUB_REPOSITORY"]
    run_id = int(environ["GITHUB_RUN_ID"])
    attempt = int(environ["GITHUB_RUN_ATTEMPT"])
    commit = _sha(environ.get("GITHUB_SHA"))
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repository, re.ASCII) or min(run_id, attempt) < 1 or commit is None:
        raise ValueError("Invalid workflow identity")

    credentials = kind is WorkflowKind.CREDENTIALS
    event = environ.get("GITHUB_EVENT_NAME")
    pull_request = {}
    payload = {}
    if (event in ("pull_request", "pull_request_target", "push") and environ.get("GITHUB_EVENT_PATH")):
        try:
            document = json.loads(Path(environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
            if isinstance(document, dict):
                payload = document
        except (OSError, ValueError):
            pass
    if event in ("pull_request", "pull_request_target") and isinstance(payload.get("pull_request"), dict):
        pull_request = payload["pull_request"]

    number = pull_request.get("number")
    head = pull_request.get("head")
    base = pull_request.get("base")
    base_sha = _sha(base.get("sha")) if isinstance(base, dict) else None
    baseline = base_sha if kind is WorkflowKind.PR else None
    if kind is WorkflowKind.PUBLISH and event == "push":
        before = payload.get("before")
        baseline = _sha(before) if before != "0" * 40 else None
    workspace = environ.get("GITHUB_WORKSPACE")
    root = Path(workspace).resolve() if workspace and not credentials and Path(workspace).is_absolute() else None
    started = None
    if credentials and environ.get("CREDENTIALS_STARTED"):
        try:
            candidate = float(environ["CREDENTIALS_STARTED"])
            if math.isfinite(candidate) and candidate >= 0:
                started = candidate
        except ValueError:
            pass

    return Context(
        kind, repository, run_id, attempt, commit, environ.get("GITHUB_REF"), event,
        Path(environ["GITHUB_STEP_SUMMARY"]), root,
        _sha(environ.get("WORKFLOW_SHA")) if credentials else None,
        number if type(number) is int and number > 0 else None,
        _sha(head.get("sha")) if isinstance(head, dict) else None,
        base_sha, baseline,
        environ.get("CREDENTIALS_RESULT") if credentials else None, started,
        head.get("ref") if isinstance(head, dict) and isinstance(head.get("ref"), str) else None,
        base.get("ref") if isinstance(base, dict) and isinstance(base.get("ref"), str) else None,
        python_version=python_version(),
    )

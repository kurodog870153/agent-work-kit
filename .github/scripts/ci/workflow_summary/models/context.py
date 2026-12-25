from dataclasses import dataclass
from enum import Enum
from pathlib import Path


class WorkflowKind(str, Enum):
    BRANCH = "branch"
    PR = "pr"
    PUBLISH = "publish"
    CREDENTIALS = "credentials"


@dataclass(frozen=True)
class Context:
    kind: WorkflowKind
    repository: str
    run_id: int
    attempt: int
    commit: str
    ref: str | None
    event: str | None
    summary_path: Path
    repository_root: Path | None
    trusted_sha: str | None
    pr_number: int | None
    pr_head_sha: str | None
    pr_base_sha: str | None
    version_baseline_sha: str | None
    credentials_result: str | None
    credentials_started: float | None
    pr_head_branch: str | None = None
    pr_base_branch: str | None = None
    python_version: str | None = None

import re
import subprocess
from pathlib import PurePosixPath

from .records import Record


WORKSPACE_MANIFEST = "cli/Cargo.toml"
HISTORICAL_MANIFEST = "rust/Cargo.toml"


def read_workspace_manifest(context, *, baseline=False):
    commit = context.version_baseline_sha if baseline else context.commit
    if context.repository_root is None or commit is None or not re.fullmatch(r"[a-f0-9]{40}", commit):
        return Record(issue="Identity Mismatch")
    try:
        result = subprocess.run(
            ["git", "ls-tree", "--full-tree", "-z", f"{commit}^{{commit}}", "--",
             WORKSPACE_MANIFEST, HISTORICAL_MANIFEST],
            cwd=context.repository_root, capture_output=True, check=True, timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return Record(issue="Source Access Failure")
    paths = {}
    for entry in result.stdout.split(b"\0"):
        if entry:
            metadata, separator, path = entry.partition(b"\t")
            if not separator:
                return Record(issue="Invalid Evidence")
            paths[path] = metadata.split(b" ", 1)[0]
    current = WORKSPACE_MANIFEST.encode() in paths
    historical = HISTORICAL_MANIFEST.encode() in paths
    if historical and (current or not baseline):
        return Record(issue="Conflicting Evidence" if current else "Missing Required Field")
    if not current and not historical:
        return Record(issue="Missing Required Field")
    path = WORKSPACE_MANIFEST if current else HISTORICAL_MANIFEST
    if paths[path.encode()] not in (b"100644", b"100755"):
        return Record(issue="Invalid Evidence")
    return read_commit_text(context, path, baseline=baseline)


def read_commit_text(context, filename, *, baseline=False):
    commit = context.version_baseline_sha if baseline else context.commit
    path = PurePosixPath(filename)
    if (context.repository_root is None or commit is None or not re.fullmatch(r"[a-f0-9]{40}", commit)
            or not path.parts or path.is_absolute() or ".." in path.parts or ":" in filename or "\\" in filename):
        return Record(issue="Identity Mismatch")
    try:
        result = subprocess.run(
            ["git", "show", f"{commit}:{path.as_posix()}"],
            cwd=context.repository_root, capture_output=True, check=True, timeout=15,
        )
        return Record(data=result.stdout.decode("utf-8"))
    except ValueError:
        return Record(issue="Invalid Evidence")
    except (OSError, subprocess.SubprocessError):
        return Record(issue="Source Access Failure")

import re
import subprocess
from pathlib import PurePosixPath

from .records import Record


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

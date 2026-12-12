"""Prepare pinned upstream dependencies and run the formal integrity check."""

import os
import re
import subprocess

import check


def main() -> None:
    modules = check.discover()
    subprocess.run(
        ["lake", "update"], cwd=check.ROOT, check=True,
        env={**os.environ, "MATHLIB_NO_CACHE_ON_UPDATE": "1"},
    )
    check.run("lake", "--version")
    check.run("lake", "env", "lean", "--version")
    for package in ("mathlib", "cslib"):
        check.run("git", "-C", str(check.ROOT / ".lake/packages" / package), "rev-parse", "HEAD")
    # Only request the official cache for directly imported Mathlib modules.
    # CSLib and uncached dependencies build from source; project outputs are cleaned.
    imports = set()
    for module in modules:
        source = check.ROOT.joinpath(*module.split(".")).with_suffix(".lean")
        imports.update(re.findall(
            r"\bimport\s+(?:all\s+)?(Mathlib\.[\w.]+)", check.code_only(source.read_text()),
        ))
    if imports:
        check.run("lake", "exe", "cache", "get", "--repo=leanprover-community/mathlib4",
                  "--cache-from=master", *sorted(imports))
    check.main()


if __name__ == "__main__":
    main()
